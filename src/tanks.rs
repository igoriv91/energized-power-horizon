//! Fluid tanks. Theirs is a handler of their own, as each has a filter players set.
use std::sync::{Mutex, PoisonError};

use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityRef, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockPart, CanPlaceItemEvent, ClientHost, FLUIDS, FluidBoxOptions, FluidResource, FluidStack,
    HasAnalogOutputEvent, Host, InteractionResult, LevelHost, MenuButtonEvent, Registrar,
    ResourceHandler, Screen, ScreenClickEvent, ScreenDrawV2Event, ScreenEvent, ScreenTooltipEvent,
    ServerHost, Transaction, UseItemOnEvent, fluid_util,
};

use crate::nbt::{self, Compound};
use crate::storage::Facing;
use crate::{energy, fluids, gui, rules, works};

pub const CREATIVE: &str = "creative_fluid_tank";
/// Each tank and what it holds.
pub const TANKS: [(&str, i32); 4] = [
    ("fluid_tank_small", 8_000),
    ("fluid_tank_medium", 32_000),
    ("fluid_tank_large", 128_000),
    (CREATIVE, i32::MAX),
];
const FILTER: &str = "fluid_filter";
const IGNORE: &str = "ignore_nbt";
const PLACE: [f32; 4] = [80.0, 17.0, 16.0, 52.0];
const WIDE: [f32; 4] = [47.0, 16.0, 82.0, 54.0];
const BOX: [f32; 2] = [158.0, 16.0];
const FILTER_AT: [f32; 2] = [152.0, 35.0];
const FILTER_BUTTON: i32 = 0;
const IGNORE_BUTTON: i32 = 1;

/// The menu's numbers, between ticks also what the tank holds: the amount, the fluid and the filter,
/// both as numbers of [`name`], and the switch.
const AMOUNT: u32 = 0;
const FLUID: u32 = 1;
const DATA: usize = 4;

static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A number for a fluid, good while the game runs: 0 is none.
fn number(name: &str) -> i32 {
    if name.is_empty() || name == "minecraft:empty" {
        return 0;
    }
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let at = names.iter().position(|known| known == name);
    let at = at.unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len() - 1
    });
    at as i32 + 1
}

fn name(number: i32) -> Option<String> {
    let names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let at = usize::try_from(number).ok()?.checked_sub(1)?;
    names.get(at).cloned()
}

pub fn register(r: &mut dyn Registrar) {
    for (block_name, room) in TANKS {
        let block = r.block_key(&crate::id(block_name));
        r.block_part(block, Facing);
        r.block_part(block, Pours);
        let kind = r
            .block_entity_type(block_name)
            .blocks(&[block_name])
            .build();
        r.block_entity_part(
            &kind,
            Vat {
                name: block_name,
                room,
            },
        )
        .expect("a tank is this mod's block entity type");
        r.block_container(&block, energy::no_items(block_name));
        r.block_capability(&FLUIDS, &block, move |host, _, _, entity| {
            let entity = entity?;
            let ready = entity.data_slots(host)?.len() >= DATA;
            ready.then(|| {
                Box::new(Store {
                    entity,
                    room,
                    endless: block_name == CREATIVE,
                }) as Box<dyn ResourceHandler<FluidResource>>
            })
        });
    }
}

/// A tank between its ticks.
struct Store {
    entity: BlockEntityRef,
    room: i32,
    endless: bool,
}

impl Store {
    fn numbers(&self, host: &dyn Host) -> [i32; DATA] {
        let data = self.entity.data_slots(host).unwrap_or_default();
        std::array::from_fn(|at| data.get(at).copied().unwrap_or(0))
    }

    fn write(&self, host: &mut dyn ServerHost, slot: u32, value: i32) -> bool {
        self.entity.set_data_slot(host, slot, value) == Ok(true)
    }

    fn fits(&self, host: &dyn Host, resource: &FluidResource) -> bool {
        let stack = resource.to_stack(1);
        let Some(key) = stack.key().filter(|_| !stack.has_components()) else {
            return false;
        };
        let filter = self.numbers(host)[2];
        filter == 0 || name(filter).is_some_and(|filter| filter == key.id(host))
    }
}

impl ResourceHandler<FluidResource> for Store {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let fluid = self.numbers(host)[FLUID as usize];
        fluids::resource(&*host, &name(fluid).filter(|_| index == 0)?)
    }

    fn amount(&self, host: &mut dyn ServerHost, _: usize) -> u32 {
        self.numbers(host)[AMOUNT as usize].max(0).unsigned_abs()
    }

    fn capacity(&self, host: &mut dyn ServerHost, _: usize, resource: &FluidResource) -> u32 {
        if self.fits(host, resource) {
            self.room.unsigned_abs()
        } else {
            0
        }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        most: u32,
    ) -> u32 {
        let [amount, fluid, ..] = self.numbers(host);
        let Some(key) = resource.to_stack(1).key() else {
            return 0;
        };
        let new = number(&key.id(host));
        if index != 0 || !self.fits(host, resource) || (amount > 0 && fluid != new) {
            return 0;
        }
        if self.endless {
            return if amount > 0 { most } else { 0 };
        }
        let went = most.min((self.room - amount).max(0).unsigned_abs());
        if went == 0
            || (fluid != new && !self.write(host, FLUID, new))
            || !self.write(host, AMOUNT, amount + went as i32)
        {
            return 0;
        }
        went
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        index: usize,
        resource: &FluidResource,
        most: u32,
    ) -> u32 {
        let amount = self.numbers(host)[AMOUNT as usize];
        let held = self.resource(host, index);
        if held.as_ref() != Some(resource) || amount <= 0 {
            return 0;
        }
        if self.endless {
            return most;
        }
        let went = most.min(amount.unsigned_abs());
        let left = amount - went as i32;
        if went == 0
            || !self.write(host, AMOUNT, left)
            || (left == 0 && !self.write(host, FLUID, 0))
        {
            return 0;
        }
        went
    }
}

/// Buckets and the like, and comparators.
struct Pours;

#[mod_api::horizon_part]
impl BlockPart for Pours {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = level.block_entity_data_at(pos).unwrap_or_default();
        event.output = nbt::int(&data, "signal").clamp(0, 15);
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.entity().level(host)?;
        let moved = fluid_util::interact_with_fluid_handler(
            host, player, click.hand, level, click.pos, None,
        );
        moved.then_some(InteractionResult::SuccessServer)
    }
}

struct Vat {
    name: &'static str,
    room: i32,
}

impl Vat {
    fn is_endless(&self) -> bool {
        self.name == CREATIVE
    }

    fn place(&self) -> [f32; 4] {
        if self.is_endless() { WIDE } else { PLACE }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Vat {}

/// The names of the fluid and the filter, as this player's game knows them.
fn known(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> (Option<String>, Option<String>) {
    let data = pos.and_then(|pos| {
        let level = host.level(host.dimension())?;
        host.block_entity(level, pos)?.data(host)
    });
    let data = data.unwrap_or_default();
    let fluid = works::read_tanks(&data, 1).remove(0).map(|tank| tank.0);
    let filter = nbt::text(&data, FILTER).filter(|filter| !filter.is_empty());
    (fluid, filter)
}

#[mod_api::horizon_part]
impl BlockEntityPart for Vat {
    fn can_place_item(&self, _: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let entity = &mut *event.entity;
        let saved = works::read_tanks(&entity.nbt, 1).remove(0);
        let filter = number(&nbt::text(&entity.nbt, FILTER).unwrap_or_default());
        let ignores = nbt::int(&entity.nbt, IGNORE);
        let now = if entity.data.len() >= DATA {
            let amount = entity.data[AMOUNT as usize];
            name(entity.data[FLUID as usize])
                .filter(|_| amount > 0)
                .map(|fluid| (fluid, amount))
        } else {
            saved.clone()
        };
        let data = match &now {
            Some((fluid, amount)) => vec![*amount, number(fluid), filter, ignores],
            None => vec![0, 0, filter, ignores],
        };
        if entity.data == data && now == saved {
            return;
        }
        *event.reply = BlockEntityTickReply::Changed;
        entity.data = data;
        // Players see the level in steps, and are told of those only.
        let step = |tank: &works::Fluid| tank.as_ref().map(|tank| self.step(tank.1));
        let kind = |tank: &works::Fluid| tank.as_ref().map(|tank| tank.0.clone());
        let seen = step(&now) != step(&saved) || kind(&now) != kind(&saved);
        let amount = now.as_ref().map_or(0, |tank| tank.1);
        nbt::set(&mut entity.nbt, "signal", rules::signal(amount, self.room));
        works::write_tanks(&mut entity.nbt, &[now]);
        if seen {
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in ["fluids", FILTER] {
            if let Some(value) = nbt::field(&event.entity.nbt, key) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((fluid, amount)) = works::read_tanks(&event.entity.nbt, 1).remove(0) else {
            return;
        };
        let Some(key) = host.fluid_key(&fluid) else {
            return;
        };
        let high = 1.0 / 16.0 + 14.0 / 16.0 * self.step(amount) as f32 / STEPS as f32;
        let [low, far] = [1.02 / 16.0, 14.98 / 16.0];
        let _ = event.draw.fluid_box(
            &FluidStack::new(key, 1_000),
            [low, low, low, far, high.max(low + 0.01), far],
            FluidBoxOptions::new(false, 0.0),
        );
        event.draw.keep();
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let entity = &mut *event.entity;
        let nbt = &mut entity.nbt;
        match event.context.id {
            FILTER_BUTTON => {
                let held = event.carried.clone();
                let fluid = held.as_ref().and_then(|stack| fluids::held(host, stack));
                if held.is_some() && fluid.is_none() {
                    return;
                }
                if self.is_endless() {
                    let tank = fluid.map(|fluid| (fluid, self.room));
                    entity.data = match &tank {
                        Some((fluid, room)) => vec![*room, number(fluid), 0, 0],
                        None => vec![0; DATA],
                    };
                    works::write_tanks(nbt, &[tank]);
                } else {
                    let fluid = fluid.unwrap_or_default();
                    nbt.insert(FILTER.into(), nbt::Tag::String(fluid.as_str().into()));
                }
                host.block_entity_sync(event.context.pos);
            }
            IGNORE_BUTTON if !self.is_endless() => {
                let on = nbt::int(nbt, IGNORE);
                nbt::set(nbt, IGNORE, i32::from(on == 0));
            }
            _ => {}
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![None]))
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        gui::see(event.pos);
        let sheet = if self.is_endless() {
            CREATIVE
        } else {
            "fluid_tank"
        };
        gui::background(host, event.draw, event.origin, sheet, self.name);
        let (fluid, filter) = known(host, event.pos);
        let amount = event.data.first().copied().unwrap_or(0);
        gui::fluid_in(
            event.draw,
            event.origin,
            self.place(),
            fluid.as_deref(),
            amount,
            self.room,
        );
        if self.is_endless() {
            return;
        }
        let [x, y] = FILTER_AT;
        gui::fluid_in(
            event.draw,
            event.origin,
            [x, y, 16.0, 16.0],
            filter.as_deref(),
            1,
            1,
        );
        if event.data.get(3).is_some_and(|&on| on != 0) {
            gui::tick_mark(event.draw, event.origin, BOX);
        }
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let (fluid, filter) = known(host, gui::seen());
        let [x, y, width, height] = self.place();
        let at = event.at;
        if gui::over(at, [x, y], [width, height]) {
            if let Some(fluid) = &fluid {
                event.lines.push(host.fluid_name(fluid));
            }
            if self.is_endless() {
                event.lines.push("∞".into());
                return;
            }
            let amount = event.data.first().copied().unwrap_or(0);
            let words = [rules::bucket(amount), rules::bucket(self.room)];
            let key = "fluid_meter.content_amount.txt";
            event
                .lines
                .push(gui::tip(host, key, &[&words[0], &words[1]]));
        } else if self.is_endless() {
        } else if gui::over(at, FILTER_AT, [16.0; 2]) {
            let key = "fluid_tanks.fluid_filter";
            event.lines.push(match &filter {
                Some(filter) => {
                    let name = host.fluid_name(filter);
                    gui::tip(host, &format!("{key}.filter_set"), &[&name])
                }
                None => gui::tip(host, &format!("{key}.no_filter_set"), &[]),
            });
            for line in ["txt.1", "txt.2"] {
                event
                    .lines
                    .push(gui::tip(host, &format!("{key}.{line}"), &[]));
            }
        } else if gui::over(at, BOX, [11.0; 2]) {
            event
                .lines
                .push(gui::tip(host, "fluid_tanks.cbx.ignore_nbt", &[]));
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if self.is_endless() {
            let [x, y, width, height] = WIDE;
            return gui::over(event.at, [x, y], [width, height]).then_some(FILTER_BUTTON);
        }
        if gui::over(event.at, FILTER_AT, [16.0; 2]) {
            return Some(FILTER_BUTTON);
        }
        gui::over(event.at, BOX, [11.0; 2]).then_some(IGNORE_BUTTON)
    }
}

const STEPS: i32 = 28;

impl Vat {
    /// How high the fluid stands, in steps: some is never none.
    fn step(&self, amount: i32) -> i32 {
        (i64::from(amount) * i64::from(STEPS) / i64::from(self.room)).clamp(1, STEPS.into()) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluids_keep_their_number() {
        let [water, lava] = ["minecraft:water", "minecraft:lava"].map(number);
        assert_ne!(water, lava);
        assert_eq!(number("minecraft:water"), water);
        assert_eq!(name(lava).as_deref(), Some("minecraft:lava"));
        assert_eq!((number("minecraft:empty"), name(0)), (0, None));
    }
}
