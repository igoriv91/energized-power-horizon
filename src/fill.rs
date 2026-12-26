//! Moving items between slots, and laying out a recipe from a player's inventory.
use mod_api::{Host, ItemStack, PlayerRef, ServerHost};

use crate::recipes::Take;

/// The main inventory with the hotbar.
const POCKETS: usize = 36;

type Slots = Vec<Option<ItemStack>>;

pub fn most(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64).max(1)
}

/// What the input slots and the inventory hold after laying out a recipe, `sets` times when there is
/// enough, with no more than `most` in a slot. None when something is missing, or no room is left
/// for what was in the slots.
pub fn fill(
    host: &dyn Host,
    takes: &[Take],
    slots: &[Option<ItemStack>],
    pockets: &[Option<ItemStack>],
    [sets, limit]: [u32; 2],
    test: &dyn Fn(&Take, &ItemStack) -> bool,
) -> Option<(Slots, Slots)> {
    let mut pockets = pockets.to_vec();
    for stack in slots.iter().flatten() {
        if store(host, &mut pockets, stack.clone()).is_some() {
            return None;
        }
    }
    let mut laid = vec![None; slots.len()];
    for set in 0..sets.max(1) {
        let (mut next, mut left) = (laid.clone(), pockets.clone());
        // A mold lies there from the first set on.
        let mut takes = takes.iter().filter(|take| set == 0 || !take.kept);
        let done = takes.all(|take| {
            let Some(cell) = next.get_mut(take.slot) else {
                return false;
            };
            lay(host, take, cell, &mut left, limit, test)
        });
        if !done {
            return (set > 0).then_some((laid, pockets));
        }
        (laid, pockets) = (next, left);
    }
    Some((laid, pockets))
}

/// Moves one recipe's worth of an ingredient into its slot.
fn lay(
    host: &dyn Host,
    take: &Take,
    cell: &mut Option<ItemStack>,
    pockets: &mut [Option<ItemStack>],
    limit: u32,
    test: &dyn Fn(&Take, &ItemStack) -> bool,
) -> bool {
    // All of a set is of one kind of item, as it shares a slot: try the kinds one by one.
    let fits = |stack: &ItemStack| match cell.as_ref() {
        Some(there) => there.is_stackable_with(stack),
        None => test(take, stack),
    };
    let kinds: Vec<ItemStack> = pockets
        .iter()
        .flatten()
        .filter(|at| fits(at))
        .cloned()
        .collect();
    let there = cell.as_ref().map_or(0, ItemStack::count);
    for kind in kinds {
        let alike =
            |slot: &Option<ItemStack>| slot.as_ref().is_some_and(|at| at.is_stackable_with(&kind));
        let full = pockets.iter().filter(|slot| alike(slot));
        let held: u32 = full.flatten().map(ItemStack::count).sum();
        if held < take.count || there + take.count > most(host, &kind).min(limit) {
            continue;
        }
        let mut want = take.count;
        for slot in pockets.iter_mut().filter(|slot| alike(slot)) {
            let Some(stack) = slot.take() else { continue };
            let split = stack.split(want);
            *slot = split.remainder;
            if let Some(taken) = split.taken {
                want -= taken.count();
                put(cell, taken);
            }
            if want == 0 {
                return true;
            }
        }
    }
    false
}

/// Whether all of `more` fits on what is in the slot.
pub fn combines(host: &dyn Host, slot: Option<&ItemStack>, more: &ItemStack) -> bool {
    slot.is_none_or(|there| {
        there.is_stackable_with(more) && there.count() + more.count() <= most(host, more)
    })
}

/// Puts `more` in the slot; ask [`combines`] first.
pub fn put(slot: &mut Option<ItemStack>, more: ItemStack) {
    match slot {
        Some(there) => {
            let _ = there.grow(more.count());
        }
        None => *slot = Some(more),
    }
}

/// Puts `stack` in the slots, on alike stacks first. What didn't fit comes back.
pub fn store(
    host: &dyn Host,
    slots: &mut [Option<ItemStack>],
    stack: ItemStack,
) -> Option<ItemStack> {
    let most = most(host, &stack);
    let mut rest = Some(stack);
    for onto_others in [true, false] {
        for slot in slots.iter_mut() {
            let stack = rest.take()?;
            let there = slot.as_ref().map_or(0, ItemStack::count);
            let open = match slot {
                Some(other) => onto_others && other.is_stackable_with(&stack),
                None => !onto_others,
            };
            if !open || there >= most {
                rest = Some(stack);
                continue;
            }
            let split = stack.split(most - there);
            if let Some(taken) = split.taken {
                put(slot, taken);
            }
            rest = split.remainder;
        }
    }
    rest
}

/// A copy of a player's main inventory, to change and hand back.
pub struct Pockets {
    player: PlayerRef,
    before: Vec<Option<ItemStack>>,
    pub slots: Vec<Option<ItemStack>>,
}

impl Pockets {
    pub fn of(host: &dyn Host, player: PlayerRef) -> Option<Self> {
        let mut slots = vec![None; POCKETS];
        for (at, stack) in player.inventory_slots(host)? {
            if let Some(slot) = slots.get_mut(at as usize) {
                *slot = Some(stack);
            }
        }
        Some(Self {
            player,
            before: slots.clone(),
            slots,
        })
    }

    pub fn hand_back(self, host: &mut dyn ServerHost) {
        let changed = self.before.into_iter().zip(self.slots).enumerate();
        for (at, (before, now)) in changed {
            if before != now {
                let _ = self.player.set_inventory_slot(host, at as u32, now);
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use mod_api::prelude::*;
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, Ingredient, Tag};

    use super::*;

    pub fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = ["iron_ingot", "coal", "charcoal", "clay_ball", "bucket"];
        let ids = ids.map(|id| format!("minecraft:{id}"));
        for id in &ids {
            let most = if id.ends_with("bucket") { 1 } else { 64 };
            host.registries
                .item_component(id, "minecraft:max_stack_size", Tag::Int(most));
        }
        host.registries
            .resolve_items(ids.map(|id| Identifier::parse(&id).unwrap()))
            .unwrap();
        host
    }

    pub fn some(host: &FakeHost, id: &str, count: u32) -> Option<ItemStack> {
        let id = Identifier::parse(&format!("minecraft:{id}")).unwrap();
        let mut stack = ItemStack::of(host.item_key(&id).unwrap());
        stack.set_count(count).unwrap();
        Some(stack)
    }

    pub fn take(slot: usize, ids: &[&str], count: u32) -> Take {
        Take {
            slot,
            need: Ingredient::of(ids.iter().map(|id| format!("minecraft:{id}")).collect()),
            count,
            kept: false,
            shown: Vec::new(),
        }
    }

    fn counts(slots: &[Option<ItemStack>]) -> Vec<u32> {
        let count = |slot: &Option<ItemStack>| slot.as_ref().map_or(0, ItemStack::count);
        slots.iter().map(count).collect()
    }

    #[test]
    fn stacks_top_up_before_they_take_a_new_slot() {
        let host = host();
        let mut slots = [None, some(&host, "coal", 60), some(&host, "clay_ball", 1)];
        let rest = store(&host, &mut slots, some(&host, "coal", 10).unwrap());
        assert_eq!((rest, counts(&slots)), (None, vec![6, 64, 1]));
    }

    #[test]
    fn a_result_needs_room_for_all_of_it() {
        let host = host();
        let made = some(&host, "iron_ingot", 2).unwrap();
        assert!(combines(&host, None, &made));
        assert!(combines(
            &host,
            some(&host, "iron_ingot", 62).as_ref(),
            &made
        ));
        assert!(!combines(
            &host,
            some(&host, "iron_ingot", 63).as_ref(),
            &made
        ));
        assert!(!combines(&host, some(&host, "coal", 1).as_ref(), &made));
    }

    #[test]
    fn a_recipe_is_laid_out_from_the_inventory() {
        let host = host();
        let takes = [
            take(0, &["iron_ingot"], 1),
            take(1, &["charcoal", "coal"], 3),
        ];
        let test =
            |take: &Take, stack: &ItemStack| take.need.items.contains(&stack.item().id(&host));
        let lay = |slots: &[Option<ItemStack>], pockets: &[Option<ItemStack>], sets, limit| {
            let laid = fill(&host, &takes, slots, pockets, [sets, limit], &test)?;
            Some((counts(&laid.0), counts(&laid.1)))
        };
        let pockets = [
            some(&host, "charcoal", 2),
            some(&host, "coal", 2),
            some(&host, "iron_ingot", 5),
            some(&host, "coal", 5),
        ];
        // Charcoal is too little, and kinds don't mix in a slot.
        assert_eq!(
            lay(&[None, None], &pockets, 1, 64),
            Some((vec![1, 3], vec![2, 0, 4, 4]))
        );
        // As often as it goes.
        assert_eq!(
            lay(&[None, None], &pockets, 64, 64),
            Some((vec![2, 6], vec![2, 0, 3, 1]))
        );
        let mut press = [take(0, &["iron_ingot"], 2), take(1, &["bucket"], 1)];
        press[1].kept = true;
        let mold = [some(&host, "bucket", 1), some(&host, "iron_ingot", 5)];
        let laid = fill(&host, &press, &[None, None], &mold, [64, 64], &test).unwrap();
        assert_eq!(counts(&laid.0), [4, 1]);
        assert_eq!(lay(&[None, None], &pockets, 64, 2), None);
        assert_eq!(lay(&[None, None], &pockets[..2], 1, 64), None);
        // What lay there goes back first, and nothing is lost without room for it.
        let there = [some(&host, "clay_ball", 9), None];
        assert_eq!(lay(&there, &pockets, 1, 64), None);
    }
}
