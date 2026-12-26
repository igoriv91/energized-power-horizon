//! Solar panels and the coal engine.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    CanPlaceItemEvent, ClientHost, Host, ItemStack, MenuPart, MenuSlotRulesEvent, ModContainer,
    Registrar, Screen, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::accept::{self, What};
use crate::nbt::{int, set};
use crate::recipes::Side;
use crate::{energy, gui, later, rules, storage};

#[derive(Clone, Copy)]
pub struct Panel {
    pub name: &'static str,
    pub capacity: i32,
    rate: i32,
    pub peak: i32,
}

const fn panel(name: &'static str, capacity: i32, rate: i32, peak: i32) -> Panel {
    Panel {
        name,
        capacity,
        rate,
        peak,
    }
}

pub const PANELS: [Panel; 7] = [
    panel("solar_panel_1", 80, 8, 2),
    panel("solar_panel_2", 640, 64, 16),
    panel("solar_panel_3", 5_120, 512, 128),
    panel("solar_panel_4", 81_920, 8_192, 2_048),
    panel("solar_panel_5", 327_680, 131_072, 16_384),
    panel("solar_panel_6", 1_048_576, 524_288, 131_072),
    panel("solar_panel_7", 4_194_304, 2_097_152, 524_288),
];

pub const ENGINE: &str = "coal_engine";
const CAPACITY: i32 = 2_048;
const RATE: i32 = 256;
const METER: [f32; 2] = [8.0, 17.0];
const FUEL: [f32; 2] = [80.0, 44.0];
const FLAMES: [f32; 2] = [81.0, 28.0];
const LEFT: &str = "recipe.energy_production_left";
const TOTAL: &str = "recipe.max_progress";

pub fn register(r: &mut dyn Registrar) {
    for panel in PANELS {
        let block = r.block_key(&crate::id(panel.name));
        let kind = r
            .block_entity_type(panel.name)
            .blocks(&[panel.name])
            .build();
        r.block_entity_part(&kind, panel)
            .expect("a panel is this mod's block entity type");
        r.block_container(&block, energy::no_items("energy_block"));
        r.block_energy(&block, energy::buffer(panel.capacity, 0, panel.rate));
    }
    let block = r.block_key(&crate::id(ENGINE));
    r.block_part(block, storage::Facing);
    let kind = r.block_entity_type(ENGINE).blocks(&[ENGINE]).build();
    r.block_entity_part(&kind, Engine)
        .expect("the engine is this mod's block entity type");
    r.menu_part(&crate::id(ENGINE), FuelOnly);
    r.block_container(
        &block,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![],
            menu: Some(crate::id(ENGINE)),
        },
    );
    r.block_energy(&block, energy::buffer(CAPACITY, 0, RATE));
}

#[mod_api::horizon_part]
impl BlockPart for Panel {}

#[mod_api::horizon_part]
impl BlockEntityPart for Panel {
    fn can_place_item(&self, _: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let [x, y, z] = event.pos;
        let before = int(&event.entity.nbt, energy::KEY);
        let mut now = before;
        if now < self.capacity && level.can_see_sky(host, [x, y + 1, z]) == Some(true) {
            let time = level.day_time(host).unwrap_or(0);
            let rain = level.is_raining(host) == Some(true);
            let thunder = level.is_thundering(host) == Some(true);
            now += rules::sunlight(self.peak, time, rain, thunder).min(self.capacity - now);
        }
        now -= energy::push(host, level, event.pos, now.min(self.rate));
        let data = rules::split(now).to_vec();
        if now != before || event.entity.data != data {
            set(&mut event.entity.nbt, energy::KEY, now);
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![None]))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        storage::draw_meter(host, event, self.name, self.capacity);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, 0);
        event.lines.extend(gui::meter_line(
            host,
            event.at,
            storage::METER,
            energy,
            self.capacity,
        ));
    }
}

struct FuelOnly;

#[mod_api::horizon_part]
impl MenuPart for FuelOnly {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == mod_api::MenuContainer::Main {
            event.may_place = accept::takes(host, Side::Client, What::Fuel, event.stack);
        }
    }
}

/// Takes one fuel out of the slot, leaving its bucket. How long it burns.
pub fn light(host: &dyn Host, slot: &mut Option<ItemStack>) -> Option<i32> {
    let fuel = slot.as_ref()?;
    let ticks = host
        .item_burn_time(fuel.item())
        .filter(|&ticks| ticks > 0)?;
    let left = host.item_crafting_remainder(fuel);
    if fuel.count() == 1 {
        *slot = left;
    } else if left.is_none() {
        *slot = slot.take()?.split(1).remainder;
    } else {
        // A stack that leaves something has no slot for it.
        return None;
    }
    Some(ticks)
}

struct Engine;

#[mod_api::horizon_part]
impl BlockPart for Engine {}

#[mod_api::horizon_part]
impl BlockEntityPart for Engine {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(accept::ask(What::Fuel, event.stack))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let nbt = &event.entity.nbt;
        let before = [int(nbt, energy::KEY), int(nbt, LEFT), int(nbt, TOTAL)];
        let [mut now, mut left, mut total] = before;
        if left <= 0 && now < CAPACITY && event.entity.items[0].is_some() {
            let mut slot = event.entity.items[0].clone();
            if let Some(ticks) = light(host, &mut slot) {
                event.entity.items[0] = slot;
                (left, total) = (ticks, ticks);
            }
        }
        let made = rules::burn(left, now, CAPACITY);
        left -= made;
        now += made;
        now -= energy::push(host, level, event.pos, now.min(RATE));
        later::set(host, level, event.pos, "working", left > 0);
        let after = [now, left, total];
        let data = after.map(rules::split).concat();
        if after != before || event.entity.data != data {
            for (key, number) in [energy::KEY, LEFT, TOTAL].into_iter().zip(after) {
                set(&mut event.entity.nbt, key, number);
            }
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![Some(FUEL)]))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let origin = event.origin;
        gui::background(host, event.draw, origin, ENGINE, ENGINE);
        gui::meter(
            event.draw,
            origin,
            METER,
            rules::join(event.data, 0),
            CAPACITY,
        );
        let [left, total] = [2, 4].map(|at| rules::join(event.data, at));
        gui::flames(event.draw, origin, FLAMES, left, total);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, 0);
        event
            .lines
            .extend(gui::meter_line(host, event.at, METER, energy, CAPACITY));
        let left = rules::join(event.data, 2);
        if left > 0 && gui::over(event.at, FLAMES, [14.0; 2]) {
            event
                .lines
                .push(gui::tip(host, "coal_engine.txt", &[&rules::fe(left)]));
        }
    }
}
