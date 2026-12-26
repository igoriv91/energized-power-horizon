//! Item silos: one kind of item, many stacks of it, for hoppers and belts only.
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, CanPlaceItemEvent, ClientHost,
    HasAnalogOutputEvent, Host, ItemStack, LevelHost, MenuButtonEvent, ModContainer,
    PreRemoveSideEffectsEvent, Registrar, Screen, ScreenClickEvent, ScreenDrawV2Event, ScreenEvent,
    ScreenTooltipEvent, ServerHost,
};

use crate::nbt::{self, Compound, Tag, int, set};
use crate::{fill, gui, rules};

pub const CREATIVE: &str = "creative_item_silo";
/// Each silo and how many stacks it holds.
pub const SILOS: [(&str, i32); 6] = [
    ("item_silo_tiny", 50),
    ("item_silo_small", 100),
    ("item_silo_medium", 250),
    ("item_silo_large", 500),
    ("item_silo_giant", 1_000),
    (CREATIVE, 0),
];
/// What comes in, and what is ready to go out: the rest is a number.
const IN: usize = 0;
const OUT: usize = 1;
/// Stays while there is more: no face reaches it, so what the number counts is always known.
const KEPT: usize = 2;
const KIND: &str = "item";
const COUNT: &str = "count";
const MOST: &str = "stack_size";
const TOTAL: &str = "total";
const ROOM: &str = "room";
const SHOWN: [f32; 2] = [80.0, 35.0];

pub fn register(r: &mut dyn Registrar) {
    for (name, stacks) in SILOS {
        let block = r.block_key(&crate::id(name));
        r.block_part(block, Reads);
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        r.block_entity_part(&kind, Silo { name, stacks })
            .expect("a silo is this mod's block entity type");
        r.block_container(
            &block,
            ModContainer {
                slots: 3,
                faces: std::array::from_fn(|_| vec![IN, OUT]),
                inputs: vec![IN],
                outputs: vec![OUT],
                menu: Some(crate::id(name)),
            },
        );
    }
}

fn kind(host: &dyn Host, data: &Compound) -> Option<ItemStack> {
    match nbt::field(data, KIND)? {
        Tag::Compound(stack) => ItemStack::from_nbt(host, stack),
        _ => None,
    }
}

/// A block entity's own copy of `count` items.
fn some(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    let mut stack = stack.clone();
    (count > 0 && stack.set_count(count).is_ok()).then_some(stack)
}

struct Reads;

#[mod_api::horizon_part]
impl BlockPart for Reads {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = level.block_entity_data_at(pos).unwrap_or_default();
        event.output = rules::signal(int(&data, TOTAL), int(&data, ROOM));
    }
}

struct Silo {
    name: &'static str,
    stacks: i32,
}

impl Silo {
    fn is_endless(&self) -> bool {
        self.name == CREATIVE
    }
}

#[mod_api::horizon_part]
impl BlockPart for Silo {}

#[mod_api::horizon_part]
impl BlockEntityPart for Silo {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        if self.is_endless() || event.slot as usize != IN {
            return Some(false);
        }
        let items = &event.entity.items;
        let fits = |there: &ItemStack| there.is_stackable_with(event.stack);
        // While it is full, what came in stays in its place and nothing more fits.
        let same = items.iter().flatten().all(fits);
        let is_full = int(&event.entity.nbt, ROOM) > 0
            && int(&event.entity.nbt, TOTAL) >= int(&event.entity.nbt, ROOM);
        Some(same && !is_full)
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let entity = &mut *event.entity;
        if entity.items.len() < 3 {
            return;
        }
        let saved = kind(&*host, &entity.nbt);
        if self.is_endless() {
            let Some(saved) = saved else {
                if entity.items[OUT].take().is_some() {
                    *event.reply = BlockEntityTickReply::Changed;
                }
                return;
            };
            let most = fill::most(&*host, &saved);
            let is_same = entity.items[OUT]
                .as_ref()
                .is_some_and(|out| out.count() == most && out.is_stackable_with(&saved));
            if !is_same {
                entity.items[OUT] = some(&saved, most);
                *event.reply = BlockEntityTickReply::Changed;
            }
            return;
        }
        let now = entity.items[OUT]
            .clone()
            .or_else(|| entity.items[KEPT].clone())
            .or_else(|| entity.items[IN].clone());
        let Some(now) = now else {
            return;
        };
        let most = fill::most(&*host, &now);
        let room = self.stacks.saturating_mul(most as i32);
        let count = |stack: &Option<ItemStack>| stack.as_ref().map_or(0, |stack| stack.count());
        let kept = int(&entity.nbt, COUNT);
        let held = count(&entity.items[KEPT]);
        let mut total = kept + (held + count(&entity.items[OUT])) as i32;
        let more = match &entity.items[IN] {
            Some(more) if total == 0 || more.is_stackable_with(&now) => {
                (more.count() as i32).min(room - total).max(0)
            }
            _ => 0,
        };
        let now = if total == 0 && more > 0 {
            entity.items[IN].clone().unwrap_or(now)
        } else {
            now
        };
        total += more;
        let out = (total as u32).min(most);
        let stays = (total as u32 - out).min(most);
        let left = total - (out + stays) as i32;
        let same = more == 0 && [count(&entity.items[OUT]), held] == [out, stays] && kept == left;
        if same && int(&entity.nbt, TOTAL) == total && int(&entity.nbt, ROOM) == room {
            return;
        }
        if more > 0 {
            let rest = count(&entity.items[IN]) - more as u32;
            entity.items[IN] = entity.items[IN].take().and_then(|stack| some(&stack, rest));
        }
        entity.items[OUT] = some(&now, out);
        entity.items[KEPT] = some(&now, stays);
        set(&mut entity.nbt, MOST, most as i32);
        set(&mut entity.nbt, COUNT, left);
        set(&mut entity.nbt, TOTAL, total);
        set(&mut entity.nbt, ROOM, room);
        let tag = if total > 0 {
            some(&now, 1).and_then(|one| one.to_nbt(&*host))
        } else {
            None
        };
        entity
            .nbt
            .insert(KIND.into(), Tag::Compound(tag.unwrap_or_default()));
        entity.data = vec![total, room];
        *event.reply = BlockEntityTickReply::Changed;
        if saved.is_none() || total == 0 {
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(value) = nbt::field(&event.entity.nbt, KIND) {
            tag.insert(KIND.into(), value.clone());
        }
        Some(tag)
    }

    /// The slots drop by themselves; this is what is only a number.
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn mod_api::LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        if self.is_endless() {
            event.drops.clear();
            return;
        }
        let Some(kind) = event.entity.items.get(KEPT).cloned().flatten() else {
            return;
        };
        let most = int(&event.entity.nbt, MOST).max(1).unsigned_abs();
        let mut left = int(&event.entity.nbt, COUNT).max(0).unsigned_abs();
        while left > 0 {
            let part = left.min(most);
            event.drops.extend(some(&kind, part));
            left -= part;
        }
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if !self.is_endless() || event.context.id != 0 {
            return;
        }
        let tag = event.carried.as_ref();
        let tag = tag.and_then(|stack| some(stack, 1)?.to_nbt(&*host));
        event
            .entity
            .nbt
            .insert(KIND.into(), Tag::Compound(tag.unwrap_or_default()));
        event.entity.items = vec![None; 3];
        host.block_entity_sync(event.context.pos);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(vec![None; 3]))
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        gui::see(event.pos);
        gui::background(host, event.draw, event.origin, "generic_1x1", self.name);
        if let Some(stack) = known(host, event.pos) {
            gui::item(event.draw, event.origin, &stack, SHOWN);
        }
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if !gui::over(event.at, SHOWN, [16.0; 2]) {
            return;
        }
        if let Some(stack) = known(host, gui::seen()) {
            event.lines.push(host.hover_name(&stack));
        }
        if !self.is_endless() {
            let number = |at: usize| event.data.get(at).copied().unwrap_or(0);
            let words = [number(0), number(1)].map(rules::grouped);
            let line = gui::tip(host, "item_silo.amount", &[&words[0], &words[1]]);
            event.lines.push(line);
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        (self.is_endless() && gui::over(event.at, SHOWN, [16.0; 2])).then_some(0)
    }
}

fn known(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> Option<ItemStack> {
    let level = host.level(host.dimension())?;
    let data = host.block_entity(level, pos?)?.data(host)?;
    kind(host, &data)
}
