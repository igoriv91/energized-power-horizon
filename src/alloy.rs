//! The alloy furnace: up to three ingredients and furnace fuel, no energy.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    CanPlaceItemEvent, ClientHost, Host, Ingredient, ItemStack, MenuPart, MenuSlotRulesEvent,
    ModContainer, Registrar, Screen, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::accept::{self, What};
use crate::nbt::{int, set};
use crate::recipes::{self, Alloy, Side, book};
use crate::{generator, gui, later, rules, storage};

pub const NAME: &str = "alloy_furnace";
const INPUTS: usize = 3;
const FUEL: usize = 3;
const OUT: usize = 4;
/// Of the original's second result, which no recipe has yet.
const EXTRA: usize = 5;
const SLOTS: [[f32; 2]; 6] = [
    [14.0, 20.0],
    [35.0, 17.0],
    [56.0, 20.0],
    [35.0, 53.0],
    [116.0, 35.0],
    [143.0, 35.0],
];
const FLAMES: [f32; 2] = [36.0, 37.0];
const ARROW: [f32; 2] = [80.0, 34.0];
const BURNS: &str = "litDuration";
const FULL: &str = "maxLitDuration";
const PROGRESS: &str = "recipe.progress";
const TICKS: &str = "recipe.max_progress";

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(&crate::id(NAME));
    r.block_part(block, storage::Facing);
    let kind = r.block_entity_type(NAME).blocks(&[NAME]).build();
    r.block_entity_part(&kind, Furnace)
        .expect("the furnace is this mod's block entity type");
    r.menu_part(&crate::id(NAME), Slots);
    // By direction: down, up, north, south, west, east.
    let faces = std::array::from_fn(|face| match face {
        0 => vec![OUT, EXTRA],
        1 => vec![0, 1, 2],
        _ => vec![FUEL],
    });
    let container = ModContainer {
        slots: SLOTS.len(),
        faces,
        inputs: vec![0, 1, 2, FUEL],
        outputs: vec![OUT, EXTRA],
        menu: Some(crate::id(NAME)),
    };
    r.block_container(&block, container);
}

pub fn is_ingredient(host: &dyn Host, side: Side, stack: &ItemStack) -> bool {
    let book = book(host, side);
    let mut needs = book.alloys.iter().flat_map(|alloy| &alloy.needs);
    needs.any(|(need, _)| need.test(host, stack))
}

fn slot_takes(slot: usize) -> Option<What> {
    match slot {
        0..INPUTS => Some(What::Alloy),
        FUEL => Some(What::Fuel),
        _ => None,
    }
}

struct Slots;

#[mod_api::horizon_part]
impl MenuPart for Slots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == mod_api::MenuContainer::Main {
            let what = slot_takes(event.slot);
            event.may_place =
                what.is_some_and(|what| accept::takes(host, Side::Client, what, event.stack));
        }
    }
}

/// How many each input slot gives for `alloy`, when they hold just what it asks for.
fn cost(
    alloy: &Alloy,
    items: &[Option<ItemStack>],
    test: &dyn Fn(&Ingredient, &ItemStack) -> bool,
) -> Option<[u32; INPUTS]> {
    let there: Vec<usize> = (0..INPUTS).filter(|&slot| items[slot].is_some()).collect();
    let fits = |thing: usize, need: usize| {
        let (need, count) = &alloy.needs[need];
        items[there[thing]]
            .as_ref()
            .is_some_and(|stack| stack.count() >= *count && test(need, stack))
    };
    let pairs = rules::pairs(there.len(), alloy.needs.len(), &fits)?;
    let mut cost = [0; INPUTS];
    for (slot, need) in there.into_iter().zip(pairs) {
        cost[slot] = alloy.needs[need].1;
    }
    Some(cost)
}

fn has_room(host: &dyn Host, slot: Option<&ItemStack>, made: &ItemStack) -> bool {
    let most = host.max_stack_size(made.item()).unwrap_or(64);
    slot.is_none_or(|there| there.is_stackable_with(made) && there.count() + made.count() <= most)
}

struct Furnace;

#[mod_api::horizon_part]
impl BlockPart for Furnace {}

#[mod_api::horizon_part]
impl BlockEntityPart for Furnace {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let what = slot_takes(event.slot as usize);
        Some(what.is_some_and(|what| accept::ask(what, event.stack)))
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
        let before = [BURNS, FULL, PROGRESS, TICKS].map(|key| int(nbt, key));
        let [mut burns, mut full, mut progress, mut ticks] = before;
        let mut items = event.entity.items.clone();
        let mut moved = false;
        burns = (burns - 1).max(0);
        let book = book(host, Side::Server);
        let found = if items[..INPUTS].iter().any(Option::is_some) {
            let mut alloys = book.alloys.iter();
            alloys.find_map(|alloy| {
                Some((
                    alloy,
                    cost(alloy, &items, &|need, stack| need.test(host, stack))?,
                ))
            })
        } else {
            None
        };
        let found = found.filter(|(alloy, _)| has_room(host, items[OUT].as_ref(), &alloy.result));
        if let Some((alloy, cost)) = found {
            ticks = alloy.ticks;
            if burns == 0
                && let Some(fuel) = generator::light(host, &mut items[FUEL])
            {
                (burns, full, moved) = (fuel, fuel, true);
            }
            if burns > 0 {
                progress += 1;
            } else {
                // Cools down as a furnace does.
                progress = (progress - 2).max(0);
            }
            if progress >= ticks {
                progress = 0;
                moved = true;
                for (slot, count) in cost.into_iter().enumerate().filter(|&(_, count)| count > 0) {
                    items[slot] = items[slot]
                        .take()
                        .and_then(|stack| stack.split(count).remainder);
                }
                match &mut items[OUT] {
                    Some(there) => {
                        let _ = there.grow(alloy.result.count());
                    }
                    none => *none = Some(alloy.result.clone()),
                }
            }
        } else {
            progress = 0;
        }
        later::set(host, level, event.pos, "working", burns > 0);
        let after = [burns, full, progress, ticks];
        let data = after.map(rules::split).concat();
        if moved || after != before || event.entity.data != data {
            for (key, number) in [BURNS, FULL, PROGRESS, TICKS].into_iter().zip(after) {
                set(&mut event.entity.nbt, key, number);
            }
            if moved {
                event.entity.items = items;
            }
            event.entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(SLOTS.map(Some).to_vec()))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let origin = event.origin;
        gui::background(host, event.draw, origin, NAME, NAME);
        let [burns, full, progress, ticks] = [0, 2, 4, 6].map(|at| rules::join(event.data, at));
        gui::flames(event.draw, origin, FLAMES, burns, full);
        gui::arrow(event.draw, origin, ARROW, progress, ticks);
    }

    /// The arrow lists what can be made: recipe viewers don't know this furnace yet.
    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if !gui::over(event.at, ARROW, [24.0, 17.0]) {
            return;
        }
        for alloy in &book(host, Side::Client).alloys {
            let named =
                |count: u32, stack: &ItemStack| format!("{count}x {}", host.hover_name(stack));
            event.lines.push(named(alloy.result.count(), &alloy.result));
            let needs = alloy
                .needs
                .iter()
                .filter_map(|(need, count)| Some(named(*count, &recipes::example(host, need)?)));
            let needs: Vec<String> = needs.collect();
            event.lines.push(format!("§7  {}", needs.join(" + ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use mod_api::prelude::*;
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, Tag};

    use super::*;

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [
            "minecraft:iron_ingot",
            "minecraft:coal",
            "minecraft:charcoal",
        ];
        for id in ids {
            host.registries
                .item_component(id, "minecraft:max_stack_size", Tag::Int(64));
        }
        host.registries
            .resolve_items(ids.map(|id| Identifier::parse(id).unwrap()))
            .unwrap();
        host
    }

    fn some(host: &FakeHost, id: &str, count: u32) -> Option<ItemStack> {
        let id = Identifier::parse(&format!("minecraft:{id}")).unwrap();
        let mut stack = ItemStack::of(host.item_key(&id).unwrap());
        stack.set_count(count).unwrap();
        Some(stack)
    }

    #[test]
    fn steel_takes_its_items_from_any_slot() {
        let host = host();
        let of =
            |ids: &[&str]| Ingredient::of(ids.iter().map(|id| format!("minecraft:{id}")).collect());
        let steel = Alloy {
            id: "test:steel".into(),
            needs: vec![(of(&["iron_ingot"]), 1), (of(&["coal", "charcoal"]), 3)],
            ticks: 350,
            result: some(&host, "iron_ingot", 1).unwrap(),
        };
        let [iron, coal] = [some(&host, "iron_ingot", 5), some(&host, "charcoal", 3)];
        let cost = |items: [&Option<ItemStack>; 3]| {
            let test =
                |need: &Ingredient, stack: &ItemStack| need.items.contains(&stack.item().id(&host));
            super::cost(&steel, &items.map(Clone::clone), &test)
        };
        assert_eq!(cost([&iron, &coal, &None]), Some([1, 3, 0]));
        assert_eq!(cost([&coal, &None, &iron]), Some([3, 0, 1]));
        // Too little coal, something missing, or something more.
        assert_eq!(cost([&iron, &some(&host, "coal", 2), &None]), None);
        assert_eq!(cost([&iron, &None, &None]), None);
        assert_eq!(cost([&iron, &coal, &coal]), None);
    }

    #[test]
    fn a_full_result_slot_stops_it() {
        let host = host();
        let made = some(&host, "iron_ingot", 1).unwrap();
        assert!(has_room(&host, None, &made));
        assert!(has_room(
            &host,
            some(&host, "iron_ingot", 63).as_ref(),
            &made
        ));
        assert!(!has_room(
            &host,
            some(&host, "iron_ingot", 64).as_ref(),
            &made
        ));
        assert!(!has_room(&host, some(&host, "coal", 1).as_ref(), &made));
    }
}
