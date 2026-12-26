//! The charger, which also energizes copper, and the uncharger.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    CanPlaceItemEvent, ClientHost, Host, MenuPart, MenuSlotRulesEvent, ModContainer, Registrar,
    Screen, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::accept::{self, What};
use crate::nbt::{int, set};
use crate::recipes::{Side, book};
use crate::{energy, gui, rules, storage};

const CAPACITY: i32 = 8_192;
const RATE: i32 = 512;
const METER: [f32; 2] = [8.0, 17.0];
const SLOT: [f32; 2] = [80.0, 35.0];
/// What the recipe in the works has taken.
const PROGRESS: &str = "recipe.progress";

pub fn register(r: &mut dyn Registrar) {
    for (name, charges) in [("charger", true), ("uncharger", false)] {
        let block = r.block_key(&crate::id(name));
        r.block_part(block, storage::Facing);
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        r.block_entity_part(&kind, Charger { name, charges })
            .expect("a charger is this mod's block entity type");
        r.menu_part(&crate::id(name), One { charges });
        r.block_container(
            &block,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![],
                menu: Some(crate::id(name)),
            },
        );
        let [into, out] = if charges { [RATE, 0] } else { [0, RATE] };
        r.block_energy(&block, energy::buffer(CAPACITY, into, out));
    }
}

fn what(charges: bool) -> What {
    if charges { What::Charge } else { What::Cell }
}

/// The slot holds one item.
struct One {
    charges: bool,
}

#[mod_api::horizon_part]
impl MenuPart for One {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == mod_api::MenuContainer::Main {
            event.max_stack = 1;
            event.may_place = accept::takes(host, Side::Client, what(self.charges), event.stack);
        }
    }
}

struct Charger {
    name: &'static str,
    charges: bool,
}

#[mod_api::horizon_part]
impl BlockPart for Charger {}

#[mod_api::horizon_part]
impl BlockEntityPart for Charger {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let empty = event.entity.items.first().is_some_and(Option::is_none);
        Some(empty && accept::ask(what(self.charges), event.stack))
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
        let before = [int(nbt, energy::KEY), int(nbt, PROGRESS)];
        let [mut now, mut progress] = before;
        // What the item still wants, or for the uncharger still has.
        let mut left = 0;
        let mut item = None;
        if let Some(stack) = &event.entity.items[0] {
            if energy::is_cell(host, stack) {
                progress = 0;
                let most = if self.charges { now } else { CAPACITY - now };
                let moved = energy::exchange(host, stack, most.min(RATE), self.charges);
                if let Some((stack, moved)) = moved {
                    now += if self.charges { -moved } else { moved };
                    item = Some(stack);
                }
                let level = energy::level_of(host, item.as_ref().unwrap_or(stack));
                left = level.map_or(0, |(has, full)| if self.charges { full - has } else { has });
            } else if self.charges
                && let Some(charge) = book(host, Side::Server).charge(host, stack)
            {
                // A stack put there by other means is done as one, at the price of all of it.
                let price = charge.energy.saturating_mul(stack.count() as i32);
                let paid = now.min(RATE).min(price - progress).max(0);
                now -= paid;
                progress += paid;
                left = price - progress;
                if left <= 0 {
                    let mut made = charge.result.clone();
                    let _ = made.set_count(made.count() * stack.count());
                    item = Some(made);
                    progress = 0;
                }
            } else {
                progress = 0;
            }
        } else {
            progress = 0;
        }
        if !self.charges {
            now -= energy::push(host, level, event.pos, now.min(RATE));
        }
        let after = [now, progress];
        let data = [now, left].map(rules::split).concat();
        if item.is_some() || after != before || event.entity.data != data {
            if item.is_some() {
                event.entity.items[0] = item;
            }
            set(&mut event.entity.nbt, energy::KEY, now);
            set(&mut event.entity.nbt, PROGRESS, progress);
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![Some(SLOT)]))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        gui::background(host, event.draw, event.origin, self.name, self.name);
        gui::meter(
            event.draw,
            event.origin,
            METER,
            rules::join(event.data, 0),
            CAPACITY,
        );
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let energy = rules::join(event.data, 0);
        let Some(line) = gui::meter_line(host, event.at, METER, energy, CAPACITY) else {
            return;
        };
        event.lines.push(line);
        let left = rules::join(event.data, 2);
        if left > 0 {
            let key = format!("{}.item_energy_left.txt", self.name);
            event.lines.push(gui::tip(host, &key, &[&rules::fe(left)]));
        }
    }
}
