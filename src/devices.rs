//! Blocks that use or catch energy to act on the world: the block placer, the charging station, the
//! lightning generator, and the controllers of weather and time.
use std::sync::{Mutex, MutexGuard, PoisonError};

use mod_api::{
    ClientHost, Direction, DrawContext, HostTransaction as _, ITEM_ENERGY, InteractionResult,
    ItemPlace, ItemStack, LevelRef, MenuButtonEvent, ServerHost,
};

use crate::accept::What;
use crate::energy::{self, beside};
use crate::modules;
use crate::modules::Kind::{Capacity, Duration, Efficiency, Pulling, Range, Speed};
use crate::works::{FIRST_BUTTON, Job, Look, METER, Role, Shift, Works, sheet, slot};
use crate::{gui, later, nbt, power, rules};

const PROGRESS: &str = "recipe.progress";
const PLACER: &str = "block_placer";
const WEATHER: &str = "weather_controller";
const TIME: &str = "time_controller";
const BOX: [f32; 2] = [158.0, 16.0];
const CONTROL: i32 = 8_388_608;

const fn device(name: &'static str, sheet_name: &'static str, job: &'static dyn Job) -> Works {
    Works {
        name,
        sheet: sheet(sheet_name),
        capacity: 0,
        into: 0,
        out: 0,
        slots: &[],
        tanks: &[],
        modules: &[],
        job,
    }
}

pub static DEVICES: [Works; 5] = [
    Works {
        capacity: 2_048,
        into: 128,
        slots: &[slot(80.0, 35.0, Role::Takes(What::Any))],
        modules: &[Speed, Efficiency, Capacity, Pulling],
        ..device(PLACER, PLACER, &Placer)
    },
    Works {
        capacity: 262_144,
        into: 16_384,
        modules: &[Capacity, Range],
        ..device("charging_station", "generic_energy", &Station)
    },
    Works {
        capacity: BOLT,
        out: 65_536,
        modules: &[Capacity],
        ..device("lightning_generator", "generic_energy", &Catcher)
    },
    Works {
        capacity: CONTROL,
        into: 32_768,
        modules: &[Duration],
        ..device(WEATHER, WEATHER, &Weather)
    },
    Works {
        capacity: CONTROL,
        into: 32_768,
        ..device(TIME, TIME, &Time)
    },
];

struct Placer;
const INVERSE: &str = "inverse_rotation";
const PLACE_PRICE: i32 = 32;
const PLACE_TICKS: i32 = 20;

impl Job for Placer {
    fn tilts(&self) -> bool {
        true
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let ticks = shift.effects.ticks(PLACE_TICKS);
        let price = shift.effects.price(PLACE_PRICE);
        let inverse = shift.number(INVERSE);
        let mut done = shift.number(PROGRESS);
        let facing = shift.level.block_property(shift.host, shift.pos, "facing");
        let facing = facing.and_then(|facing| power::way_of(&facing));
        let (Some(facing), Some(stack)) = (facing, shift.items[0].clone()) else {
            shift.set(PROGRESS, 0);
            shift.show.extend([0, ticks, inverse, 0]);
            return;
        };
        let to = beside(shift.pos, facing);
        let is_free = shift.level.is_loaded(shift.host, to)
            && shift
                .level
                .block(shift.host, to)
                .is_some_and(|block| block.id(shift.host).ends_with("air"));
        if !is_free {
            done = 0;
        } else if shift.on && shift.pay(price) {
            done += 1;
            if done >= ticks {
                done = 0;
                let side = if inverse != 0 {
                    facing
                } else {
                    facing.opposite()
                };
                if place(shift.host, shift.level, to, &stack, side) {
                    let left = stack.split(1).remainder;
                    shift.put(0, left);
                }
            }
        }
        shift.set(PROGRESS, done);
        let left = if is_free { (ticks - done) * price } else { 0 };
        shift.show.extend([done, ticks, inverse, left]);
    }

    fn draw(&self, _: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        if look.number(2) != 0 {
            gui::tick_mark(draw, look.origin, BOX);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        if gui::over(at, BOX, [11.0; 2]) {
            return vec![gui::tip(host, "block_placer.cbx.inverse_rotation", &[])];
        }
        if gui::over(at, METER, gui::METER) && look.number(3) > 0 {
            let left = rules::fe(look.number(3));
            return vec![gui::tip(
                host,
                "block_placer.block_energy_left.txt",
                &[&left],
            )];
        }
        Vec::new()
    }

    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, at: [f32; 2], _: bool) -> Option<i32> {
        gui::over(at, BOX, [11.0; 2]).then_some(FIRST_BUTTON)
    }

    fn button(&self, _: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, _: &'static Works) {
        if event.context.id == FIRST_BUTTON {
            let on = nbt::int(&event.entity.nbt, INVERSE);
            nbt::set(&mut event.entity.nbt, INVERSE, i32::from(on == 0));
        }
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("energy_consumption_per_tick.txt", rules::fe(PLACE_PRICE))]
    }
}

/// Uses the item there as a player would: whether it did something.
fn place(
    host: &mut dyn ServerHost,
    level: LevelRef,
    to: [i32; 3],
    stack: &ItemStack,
    side: Direction,
) -> bool {
    let mut one = stack.clone();
    if one.set_count(1).is_err() {
        return false;
    }
    matches!(
        level.use_item_on_block(host, to, one, side),
        Ok(InteractionResult::Success
            | InteractionResult::SuccessServer
            | InteractionResult::Consume)
    )
}

struct Station;
const NEAR: f64 = 7.0;

impl Job for Station {
    fn tick(&self, shift: &mut Shift<'_>) {
        let mut worked = false;
        if shift.on && shift.energy > 0 {
            let far = NEAR * shift.effects.range;
            let middle = shift.pos.map(|side| f64::from(side) + 0.5);
            let mut most = shift.energy.min(shift.into);
            for player in shift.host.players().server_players() {
                let entity = player.entity();
                if entity.level(shift.host) != Some(shift.level)
                    || player.is_spectator(shift.host) == Some(true)
                {
                    continue;
                }
                let Some(at) = entity.position(shift.host) else {
                    continue;
                };
                let apart: f64 = (0..3).map(|axis| (at[axis] - middle[axis]).powi(2)).sum();
                if apart > far * far {
                    continue;
                }
                let slots = player.inventory_slots(shift.host).unwrap_or_default();
                for (slot, stack) in slots {
                    if most > 0
                        && energy::is_cell(&*shift.host, &stack)
                        && let Some(slot) = player_slot(slot)
                    {
                        let went = charge(shift.host, player.uuid(), slot, most);
                        most -= went;
                        shift.energy -= went;
                        worked |= went > 0;
                    }
                }
            }
        }
        shift.working(worked);
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("charging_station.txt.shift.1", String::new())]
    }
}

/// The number a place has for a slot of the inventory: armour and the off hand have others there.
pub fn player_slot(slot: u32) -> Option<i32> {
    match slot {
        0..=35 => Some(slot as i32),
        36..=39 => Some(slot as i32 + 64),
        40 => Some(-106),
        _ => None,
    }
}

/// Charges what a player has in a slot of the inventory: how much went in.
pub fn charge(host: &mut dyn ServerHost, player: u128, slot: i32, most: i32) -> i32 {
    let place = ItemPlace::PlayerSlot { player, slot };
    let Some(energy) = place.capability(host, &ITEM_ENERGY) else {
        return 0;
    };
    let went = host
        .transaction(|host, tx| Ok::<_, ()>(energy.insert(host, tx, most.max(0).unsigned_abs())));
    went.map_or(0, |went| (went as i32).min(most))
}

struct Catcher;
/// What a bolt brings.
const BOLT: i32 = 1_000_000;
const HIT: &str = "hit_by_lightning_bolt";
const LIT: &str = "lit_for";

/// Where lightning struck, in whichever dimension, and the ticks since: a bolt may come before or after
/// the block entities of its tick.
static STRIKES: Mutex<Vec<(LevelRef, [i32; 3], u8)>> = Mutex::new(Vec::new());

fn strikes() -> MutexGuard<'static, Vec<(LevelRef, [i32; 3], u8)>> {
    STRIKES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn struck(level: LevelRef, pos: [i32; 3]) {
    strikes().push((level, pos, 0));
}

/// Forgets the strikes no generator took.
pub fn calm() {
    strikes().retain_mut(|(.., age)| {
        *age += 1;
        *age < 3
    });
}

pub fn clear() {
    strikes().clear();
}

impl Job for Catcher {
    fn tick(&self, shift: &mut Shift<'_>) {
        let [x, y, z] = shift.pos;
        let hits = {
            let mut strikes = strikes();
            let all = strikes.len();
            strikes.retain(|&(level, [at, high, along], _)| {
                level != shift.level || [at, along] != [x, z] || !(1..=2).contains(&(high - y))
            });
            all - strikes.len()
        };
        if hits > 0 {
            let rod = shift.level.block(shift.host, [x, y + 1, z]);
            if rod.is_some_and(|rod| rod.id(shift.host).ends_with("lightning_rod")) {
                shift.energy = shift
                    .energy
                    .saturating_add(BOLT.saturating_mul(hits as i32))
                    .min(shift.capacity);
                shift.set(LIT, 8);
            }
        }
        let lit = shift.number(LIT);
        later::set(&*shift.host, shift.level, shift.pos, HIT, lit > 0);
        shift.set(LIT, (lit - 1).max(0));
        shift.push();
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![
            ("lightning_generator.txt.shift.1", rules::fe(BOLT)),
            ("lightning_generator.txt.shift.2", String::new()),
        ]
    }
}

/// The strongest redstone signal a block gets.
pub fn power_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let signals = Direction::ALL.map(|way| level.signal(host, beside(pos, way), way));
    signals.into_iter().flatten().max().unwrap_or(0)
}

/// The redstone signal, when it is another than in the last tick.
fn new_signal(shift: &mut Shift<'_>) -> Option<i32> {
    const LAST: &str = "last_signal";
    let now = power_at(&*shift.host, shift.level, shift.pos);
    let last = shift.number(LAST);
    shift.set(LAST, now);
    (now != last && now > 0).then_some(now)
}

struct Weather;
/// How long the weather stays, in ticks.
const LASTS: i32 = 19_200;
/// What the endless module holds: none, or the chosen button plus one.
const HOLDS: &str = "selected_weather";
const ASKED: &str = "asked";
const SKIES: [&str; 3] = ["clear", "rain", "thunder"];
const SKY_BUTTONS: [f32; 3] = [52.0, 88.0, 124.0];

impl Job for Weather {
    fn tick(&self, shift: &mut Shift<'_>) {
        let asked = match new_signal(shift) {
            Some(15) => 1,
            Some(14) => 2,
            Some(13) => 3,
            Some(_) => {
                shift.set(HOLDS, 0);
                0
            }
            None => shift.number(ASKED),
        };
        shift.set(ASKED, 0);
        let mut holds = shift.number(HOLDS);
        if shift.effects.endless {
            if asked > 0 {
                holds = if holds == asked { 0 } else { asked };
            }
            if holds > 0 {
                if shift.pay(modules::ENDLESS) {
                    let now = shift.level.game_time(shift.host).unwrap_or(0);
                    if asked > 0 || now % 100 == 0 {
                        turn_sky(shift, holds, 1_200);
                    }
                } else {
                    holds = 0;
                }
            }
        } else {
            holds = 0;
            if asked > 0 && shift.pay(CONTROL) {
                let lasts = (f64::from(LASTS) * shift.effects.duration) as i32;
                turn_sky(shift, asked, lasts);
            }
        }
        shift.set(HOLDS, holds);
        shift.show.push(holds);
    }

    fn draw(&self, _: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        let nth = look.number(0) as usize;
        if (1..=SKIES.len()).contains(&nth) {
            let from = [56.0, 192.0 + 18.0 * (nth - 1) as f32, 18.0, 18.0];
            gui::sprite(draw, look.origin, from, [SKY_BUTTONS[nth - 1], 34.0]);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, _: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let nth = button_at(&SKY_BUTTONS, at);
        nth.map(|nth| gui::tip(host, &format!("weather_controller.btn.{}", SKIES[nth]), &[]))
            .into_iter()
            .collect()
    }

    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, at: [f32; 2], _: bool) -> Option<i32> {
        Some(FIRST_BUTTON + button_at(&SKY_BUTTONS, at)? as i32)
    }

    fn button(&self, _: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, _: &'static Works) {
        let nth = event.context.id - FIRST_BUTTON;
        if (0..SKIES.len() as i32).contains(&nth) {
            nbt::set(&mut event.entity.nbt, ASKED, nth + 1);
        }
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        Vec::new()
    }
}

fn button_at(row: &[f32], at: [f32; 2]) -> Option<usize> {
    row.iter()
        .position(|&x| gui::over(at, [x, 34.0], [18.0; 2]))
}

fn turn_sky(shift: &mut Shift<'_>, sky: i32, ticks: i32) {
    let (clear, wet) = if sky == 1 { (ticks, 0) } else { (0, ticks) };
    shift
        .level
        .set_weather(shift.host, clear, wet, sky > 1, sky > 2);
}

struct Time;
const HOURS: [(&str, i64); 4] = [
    ("day", 1_000),
    ("noon", 6_000),
    ("night", 13_000),
    ("midnight", 18_000),
];
const HOUR_BUTTONS: [f32; 4] = [34.0, 70.0, 106.0, 142.0];
const DAY: i64 = 24_000;

impl Job for Time {
    fn tick(&self, shift: &mut Shift<'_>) {
        let asked = shift.number(ASKED);
        shift.set(ASKED, 0);
        let hour = match new_signal(shift) {
            Some(signal) => Some(i64::from(signal - 1) * DAY / 15),
            None => usize::try_from(asked - 1)
                .ok()
                .and_then(|nth| Some(HOURS.get(nth)?.1)),
        };
        if let Some(hour) = hour
            && let Some(now) = shift.level.day_time(shift.host)
            && shift.pay(CONTROL)
        {
            let level = shift.level;
            level.set_clock_time(shift.host, later_today(now, hour));
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, _: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let nth = button_at(&HOUR_BUTTONS, at);
        nth.map(|nth| gui::tip(host, &format!("time_controller.btn.{}", HOURS[nth].0), &[]))
            .into_iter()
            .collect()
    }

    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, at: [f32; 2], _: bool) -> Option<i32> {
        Some(FIRST_BUTTON + button_at(&HOUR_BUTTONS, at)? as i32)
    }

    fn button(&self, _: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>, _: &'static Works) {
        let nth = event.context.id - FIRST_BUTTON;
        if (0..HOURS.len() as i32).contains(&nth) {
            nbt::set(&mut event.entity.nbt, ASKED, nth + 1);
        }
    }
}

/// The next time it is that hour: time never goes back.
fn later_today(now: i64, hour: i64) -> i64 {
    now + (hour - now).rem_euclid(DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_only_goes_on() {
        assert_eq!(later_today(0, 1_000), 1_000);
        assert_eq!(later_today(6_000, 1_000), 25_000);
        assert_eq!(later_today(49_000, 18_000), 66_000);
    }
}
