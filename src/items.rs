//! Batteries, the energy analyzer, hammers and cutters, and cutting wool into cable insulators.
use mod_api::{
    BlockKey, ClientHost, ComponentId, CraftingRemainderEvent, DispenseItemEvent, Dispensed,
    ENERGY, EquipmentSlot, Hand, Host, HostSide, HostTransaction, ITEM_ENERGY, InteractionResult,
    ItemBarEvent, ItemComponentEnergy, ItemKey, ItemPart, ItemPlace, ItemStack, LevelRef,
    OnItemUseFirstEvent, PlayerRef, Registrar, ServerHost, Text, TooltipEvent, UseOnEvent,
};

use crate::cable::CABLES;
use crate::energy::{self, Held};
use crate::generator::PANELS;
use crate::storage::{BOXES, CREATIVE};
use crate::{gui, rules};

/// Each battery, what it holds and what it moves in a tick.
const BATTERIES: [(&str, i32, i32); 8] = [
    ("battery_1", 256, 2),
    ("battery_2", 1_024, 8),
    ("battery_3", 2_048, 32),
    ("battery_4", 8_192, 128),
    ("battery_5", 16_384, 512),
    ("battery_6", 65_536, 2_048),
    ("battery_7", 262_144, 8_192),
    ("battery_8", 1_048_576, 32_768),
];
const ANALYZER: (&str, i32, i32) = ("energy_analyzer", 2_048, 32);
const PER_USE: i32 = 8;
const TOOLS: [&str; 8] = [
    "wooden_hammer",
    "stone_hammer",
    "copper_hammer",
    "iron_hammer",
    "golden_hammer",
    "diamond_hammer",
    "netherite_hammer",
    "cutter",
];
/// How many insulators a block of wool makes.
const INSULATORS: u32 = 18;
const GRAY: u32 = 0xAAAA_AAFF;
const BAR: u32 = 0x00FF_0000;

pub fn register(r: &mut dyn Registrar) {
    for (name, capacity, rate) in BATTERIES.into_iter().chain([ANALYZER]) {
        let analyzer = name == ANALYZER.0;
        let id = crate::id(name);
        let item = r.item_key(&id);
        r.item_part(
            item,
            Cell {
                capacity,
                rate,
                analyzer,
            },
        );
        let component = ComponentId::new(energy::COMPONENT).expect("a valid name");
        let [most, into] = [capacity, rate].map(i32::unsigned_abs);
        // The analyzer uses its energy itself.
        let out = if analyzer { 0 } else { into };
        r.item_capability(&ITEM_ENERGY, &id, move |_, place| {
            Some(Box::new(ItemComponentEnergy::new(
                place.clone(),
                component.clone(),
                most,
                into,
                out,
            )))
        });
    }
    for name in TOOLS {
        let item = r.item_key(&crate::id(name));
        r.item_part(item, Tool);
    }
    let shears = r.item_key("minecraft:shears");
    let insulator = r.item_key(&crate::id("cable_insulator"));
    r.item_part(shears, Shears { insulator });
    for (name, rate) in CABLES {
        let item = r.item_key(&crate::id(name));
        r.item_part(item, Lines(vec![("cable.txt.shift.1", Some(rate))]));
    }
    for panel in PANELS {
        let item = r.item_key(&crate::id(panel.name));
        let lines = vec![
            ("capacity.txt", Some(panel.capacity)),
            ("solar_panel.txt.shift.1", Some(panel.peak)),
            ("solar_panel.txt.shift.2", None),
        ];
        r.item_part(item, Lines(lines));
    }
    for (name, capacity, rate) in BOXES.into_iter().filter(|(name, ..)| *name != CREATIVE) {
        let item = r.item_key(&crate::id(name));
        r.item_part(
            item,
            Lines(vec![
                ("capacity.txt", Some(capacity)),
                ("transfer_rate.txt", Some(rate)),
            ]),
        );
    }
    let item = r.item_key(&crate::id("charger"));
    r.item_part(item, Lines(vec![("chargers.txt.shift.1", None)]));
    let item = r.item_key(&crate::id("cable_insulator"));
    r.item_part(item, Lines(vec![("cable_insulator.txt.shift.1", None)]));
}

/// Lines a tooltip shows while Shift is held.
struct Lines(Vec<(&'static str, Option<i32>)>);

fn detail(host: &dyn ClientHost, event: &mut TooltipEvent<'_>, lines: &[(&str, Option<i32>)]) {
    if !host.modifiers().shift() {
        event.lines.push((
            Text::literal(gui::tip(host, "shift_details.txt", &[])),
            GRAY,
        ));
        return;
    }
    for (key, number) in lines {
        let number = number.map(rules::fe).unwrap_or_default();
        event
            .lines
            .push((Text::literal(gui::tip(host, key, &[&number])), GRAY));
    }
}

#[mod_api::horizon_part]
impl ItemPart for Lines {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        detail(host, event, &self.0);
    }
}

/// An item that holds energy.
struct Cell {
    capacity: i32,
    rate: i32,
    analyzer: bool,
}

fn held(stack: &ItemStack) -> i32 {
    stack.get(&Held).unwrap_or(0).max(0)
}

#[mod_api::horizon_part]
impl ItemPart for Cell {
    fn item_bar(&self, _: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        *event.bar = Some((rules::bar(held(event.stack), self.capacity, 13) as i32, BAR));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let words = [rules::fe(held(event.stack)), rules::fe(self.capacity)];
        let line = gui::tip(host, "energy_meter.content.txt", &[&words[0], &words[1]]);
        event.lines.push((Text::literal(line), GRAY));
        if self.analyzer {
            detail(
                host,
                event,
                &[
                    ("energy_analyzer.txt.shift.1", None),
                    ("energy_analyzer.txt.shift.2", Some(PER_USE)),
                ],
            );
        } else {
            detail(host, event, &[("battery.txt.shift.1", Some(self.rate))]);
        }
    }

    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        if !self.analyzer {
            return None;
        }
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.entity().level(host)?;
        let say = |host: &mut dyn ServerHost, key: &str, words: &[String]| {
            let words = words
                .iter()
                .map(|word| Text::literal(word.as_str()))
                .collect();
            let key = format!("txt.energizedpower.energy_analyzer.{key}");
            let _ = player.tell(host, Text::translate(key, words));
        };
        let has = held(event.stack);
        if has < PER_USE {
            say(host, "no_energy_left", &[rules::fe(PER_USE)]);
            return Some(InteractionResult::SuccessServer);
        }
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        let _ = host.transaction(|host, tx| {
            let paid = place.edit(host, tx, |stack| {
                let _ = stack.set(&Held, has - PER_USE);
            });
            if paid { Ok(()) } else { Err(()) }
        });
        let side = mod_api::Direction::ALL
            .into_iter()
            .find(|way| way.normal() == click.hit.face);
        if host.block_entity(level, click.pos).is_none() {
            say(host, "no_block_entity", &[]);
            return Some(InteractionResult::SuccessServer);
        }
        let Some(energy) = level.capability(host, &ENERGY, click.pos, side) else {
            say(host, "no_energy_block", &[]);
            return Some(InteractionResult::SuccessServer);
        };
        let numbers = [energy.amount(host), energy.capacity(host)];
        let numbers = numbers.map(|number| rules::fe(i32::try_from(number).unwrap_or(i32::MAX)));
        say(host, "energy_output", &numbers);
        // Tried and undone.
        let gives = host
            .transaction(|host, tx| Err::<(), _>(energy.extract(host, tx, u32::MAX)))
            .err();
        let takes = host
            .transaction(|host, tx| Err::<(), _>(energy.insert(host, tx, u32::MAX)))
            .err();
        if gives.is_some_and(|gives| gives > 0) {
            say(host, "energy_can_extract", &[]);
        }
        if takes.is_some_and(|takes| takes > 0) {
            say(host, "energy_can_receive", &[]);
        }
        Some(InteractionResult::SuccessServer)
    }
}

/// Comes back from crafting, worn by one.
struct Tool;

#[mod_api::horizon_part]
impl ItemPart for Tool {
    fn crafting_remainder(&self, host: &dyn Host, event: &mut CraftingRemainderEvent<'_>) {
        let mut stack = event.stack.clone();
        let worn = stack.damage() + 1;
        let most = host.max_damage(stack.item()).unwrap_or(0);
        *event.remainder = (worn < most).then(|| {
            let _ = stack.set_count(1);
            stack.set_damage(worn);
            stack
        });
    }
}

/// Cuts a block of wool into cable insulators.
struct Shears {
    insulator: ItemKey,
}

impl Shears {
    fn is_wool(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        let block: Option<BlockKey> = level.block(host, pos);
        block.is_some_and(|block| host.block_in_tag(block, "minecraft:wool") == Some(true))
    }

    fn cut(&self, host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
        if !Self::is_wool(host, level, pos)
            || !matches!(
                level.destroy_block(host, pos, false, None, false),
                Ok(Some(_))
            )
        {
            return false;
        }
        let mut made = ItemStack::of(self.insulator);
        let _ = made.set_count(INSULATORS);
        let [x, y, z] = pos.map(|side| f64::from(side) + 0.5);
        let _ = level.spawn_item(host, x, y, z, made, 10);
        true
    }
}

#[mod_api::horizon_part]
impl ItemPart for Shears {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let host = match host {
            HostSide::Client(host) => {
                let level = host.level(host.dimension())?;
                return Self::is_wool(host, level, event.pos).then_some(InteractionResult::Success);
            }
            HostSide::Server(host) => host,
        };
        let player: PlayerRef = host.player(event.player)?;
        let level = player.entity().level(host)?;
        if !player.may_build(host).unwrap_or(false) || !self.cut(host, level, event.pos) {
            return None;
        }
        let slot = if event.hand == Hand::Main {
            EquipmentSlot::MainHand
        } else {
            EquipmentSlot::OffHand
        };
        if let Some(living) = host.living(player.entity()) {
            let _ = living.hurt_and_break(host, slot, 1);
        }
        Some(InteractionResult::SuccessServer)
    }

    fn dispense_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut DispenseItemEvent<'_>,
    ) -> Option<Dispensed> {
        let level = host.level(event.dimension)?;
        if !self.cut(host, level, energy::beside(event.pos, event.facing)) {
            return None;
        }
        let worn = event.stack.hurt_and_break(host, level, 1, None).ok()?;
        Some((worn, 1000))
    }
}
