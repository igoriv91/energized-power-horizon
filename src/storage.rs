//! Battery boxes.
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockPart, BlockState, CanPlaceItemEvent, ClientHost, ENERGY,
    HasAnalogOutputEvent, Host, HostTransaction as _, LevelHost, MenuButtonEvent, Registrar,
    Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
    StateForPlacementEvent,
};

use crate::{energy, gui, nbt, rules};

pub const CREATIVE: &str = "creative_battery_box";
/// Each battery box, what it holds and what it moves in a tick.
pub const BOXES: [(&str, i32, i32); 4] = [
    ("battery_box", 65_536, 2_048),
    ("advanced_battery_box", 8_388_608, 262_144),
    // Not in the documents.
    ("elite_battery_box", 1_073_741_824, 33_554_432),
    (CREATIVE, i32::MAX, i32::MAX),
];
pub const METER: [f32; 2] = [80.0, 17.0];

/// The creative box's switches: saved name, where on the screen, tooltip.
const SWITCHES: [(&str, [f32; 2], &str); 2] = [
    (
        "energy_production",
        [10.0, 28.0],
        "creative_battery_box.cbx.energy_production",
    ),
    (
        "energy_consumption",
        [10.0, 46.0],
        "creative_battery_box.cbx.energy_consumption",
    ),
];

pub fn register(r: &mut dyn Registrar) {
    for (name, capacity, rate) in BOXES {
        let block = r.block_key(&crate::id(name));
        r.block_part(block, Facing);
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        if name == CREATIVE {
            r.block_entity_part(&kind, Creative)
                .expect("the box is this mod's block entity type");
            r.block_container(&block, energy::no_items(CREATIVE));
            r.block_capability(&ENERGY, &block, |host, at, _, _| {
                let data = host.block_entity(at.level, at.pos)?.data(host)?;
                let on = |nth: usize| is_on(&data, nth);
                Some(Box::new(Endless {
                    gives: on(0),
                    takes: on(1),
                }))
            });
            continue;
        }
        r.block_part(block, Reads { capacity });
        r.block_entity_part(&kind, Meter { name, capacity })
            .expect("the box is this mod's block entity type");
        r.block_container(&block, energy::no_items("energy_block"));
        r.block_energy(&block, energy::buffer(capacity, rate, rate));
    }
}

/// Faces the player who places it.
pub struct Facing;

#[mod_api::horizon_part]
impl BlockPart for Facing {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = rules::facing(event.context.yaw);
        Some(Some(level.state_with_property(
            event.state,
            "facing",
            facing,
        )?))
    }
}

/// Tells comparators how full it is.
struct Reads {
    capacity: i32,
}

#[mod_api::horizon_part]
impl BlockPart for Reads {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = level.block_entity_data_at(pos).unwrap_or_default();
        event.output = rules::signal(nbt::int(&data, energy::KEY), self.capacity);
    }
}

/// A block that only shows how much energy it has.
struct Meter {
    name: &'static str,
    capacity: i32,
}

pub fn draw_meter(
    host: &dyn ClientHost,
    event: &mut ScreenDrawEvent<'_>,
    name: &str,
    capacity: i32,
) {
    gui::background(host, event.draw, event.origin, "generic_energy", name);
    gui::meter(
        event.draw,
        event.origin,
        METER,
        rules::join(event.data, 0),
        capacity,
    );
}

#[mod_api::horizon_part]
impl BlockPart for Meter {}

#[mod_api::horizon_part]
impl BlockEntityPart for Meter {
    fn can_place_item(&self, _: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let data = rules::split(nbt::int(&event.entity.nbt, energy::KEY)).to_vec();
        if event.entity.data != data {
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![None]))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        draw_meter(host, event, self.name, self.capacity);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, 0);
        event.lines.extend(gui::meter_line(
            host,
            event.at,
            METER,
            energy,
            self.capacity,
        ));
    }
}

/// Energy without end, in and out as the switches say.
struct Endless {
    gives: bool,
    takes: bool,
}

impl mod_api::EnergyHandler for Endless {
    fn amount(&self, _: &mut dyn ServerHost) -> u32 {
        if self.gives {
            i32::MAX.unsigned_abs()
        } else {
            0
        }
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        i32::MAX.unsigned_abs()
    }
    fn insert(&self, _: &mut dyn ServerHost, _: &mod_api::Transaction, most: u32) -> u32 {
        if self.takes { most } else { 0 }
    }
    fn extract(&self, _: &mut dyn ServerHost, _: &mod_api::Transaction, most: u32) -> u32 {
        if self.gives { most } else { 0 }
    }
}

/// Whether a switch is on: production is until it is turned off, consumption isn't.
fn is_on(data: &nbt::Compound, nth: usize) -> bool {
    nbt::int_or(data, SWITCHES[nth].0, i32::from(nth == 0)) != 0
}

struct Creative;

#[mod_api::horizon_part]
impl BlockPart for Creative {}

#[mod_api::horizon_part]
impl BlockEntityPart for Creative {
    fn can_place_item(&self, _: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let on = [0, 1].map(|nth| is_on(&event.entity.nbt, nth));
        if on[0]
            && let Some(level) = host.level(host.dimension())
        {
            for way in mod_api::Direction::ALL {
                let to = energy::beside(event.pos, way);
                if let Some(energy) = level.capability(host, &ENERGY, to, Some(way.opposite())) {
                    let _ = host.transaction(|host, tx| {
                        Ok::<_, ()>(energy.insert(host, tx, i32::MAX.unsigned_abs()))
                    });
                }
            }
        }
        let data = on.map(i32::from).to_vec();
        if event.entity.data != data {
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn menu_button(&self, _: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if let Some(nth) = usize::try_from(event.context.id)
            .ok()
            .filter(|&nth| nth < SWITCHES.len())
        {
            let on = is_on(&event.entity.nbt, nth);
            nbt::set(&mut event.entity.nbt, SWITCHES[nth].0, i32::from(!on));
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![None]))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        gui::background(host, event.draw, event.origin, CREATIVE, CREATIVE);
        for (nth, (_, at, text)) in SWITCHES.into_iter().enumerate() {
            if event.data.get(nth).is_some_and(|&on| on != 0) {
                gui::tick_mark(event.draw, event.origin, at);
            }
            let text = gui::tip(host, text, &[]);
            gui::label(event.draw, event.origin, &text, [at[0] + 15.0, at[1] + 2.0]);
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let on = |(_, at, _): &(&str, [f32; 2], &str)| gui::over(event.at, *at, [11.0; 2]);
        SWITCHES.iter().position(on).map(|nth| nth as i32)
    }
}
