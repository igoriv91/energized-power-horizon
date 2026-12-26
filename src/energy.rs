//! Energy in blocks and items.
use mod_api::{
    Component, Direction, ENERGY, Host, HostTransaction, ITEM_ENERGY, ItemStack, LevelRef,
    ModContainer, ModEnergyBuffer, ServerHost,
};

use crate::nbt::Tag;

/// Where a block entity keeps its energy, as the game's own buffer does.
pub const KEY: &str = "energy";
pub const COMPONENT: &str = "energizedpower:energy";

/// The energy in an item.
pub struct Held;

impl Component for Held {
    type Value = i32;
    fn id(&self) -> &str {
        COMPONENT
    }
    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(energy) => Some(*energy),
            _ => None,
        }
    }
    fn encode(&self, energy: i32) -> Tag {
        Tag::Int(energy)
    }
}

pub fn buffer(capacity: i32, max_insert: i32, max_extract: i32) -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity,
        max_insert,
        max_extract,
        insert_faces: [max_insert > 0; 6],
        extract_faces: [max_extract > 0; 6],
    }
}

/// A menu without items: its one slot is hidden and takes nothing.
pub fn no_items(menu: &str) -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![]),
        inputs: vec![],
        outputs: vec![],
        menu: Some(crate::id(menu)),
    }
}

pub fn beside(pos: [i32; 3], way: Direction) -> [i32; 3] {
    let step = way.normal();
    std::array::from_fn(|axis| pos[axis] + step[axis])
}

/// Hands up to `most` to the blocks around, one after the other. How much went.
pub fn push(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], most: i32) -> i32 {
    let mut left = most.max(0);
    for way in Direction::ALL {
        if left == 0 {
            break;
        }
        let to = beside(pos, way);
        let Some(energy) = level.capability(host, &ENERGY, to, Some(way.opposite())) else {
            continue;
        };
        let went =
            host.transaction(|host, tx| Ok::<_, ()>(energy.insert(host, tx, left.unsigned_abs())));
        left -= went.map_or(0, |went| went.min(left.unsigned_abs()) as i32);
    }
    most.max(0) - left
}

/// Whether the item holds energy at all, this mod's or another's.
pub fn is_cell(host: &dyn Host, stack: &ItemStack) -> bool {
    ITEM_ENERGY.covers(host, stack.item())
}

/// How full the item is and how much it holds.
pub fn level_of(host: &mut dyn ServerHost, stack: &ItemStack) -> Option<(i32, i32)> {
    let short = |number: u32| i32::try_from(number).unwrap_or(i32::MAX);
    let read = host.transaction(|host, tx| {
        let place = host
            .scratch_stack(tx, stack.clone())
            .ok()
            .flatten()
            .ok_or(None)?;
        let energy = place.capability(host, &ITEM_ENERGY).ok_or(None)?;
        let read = (short(energy.amount(host)), short(energy.capacity(host)));
        // Only a look: the scratch stack goes with the transaction.
        Err::<(), _>(Some(read))
    });
    read.err().flatten()
}

/// Moves up to `most` into the item, or out of it. The item as it is then, and how much moved.
pub fn exchange(
    host: &mut dyn ServerHost,
    stack: &ItemStack,
    most: i32,
    fill: bool,
) -> Option<(ItemStack, i32)> {
    let most = u32::try_from(most).ok().filter(|&most| most > 0)?;
    let done = host.transaction(|host, tx| {
        let place = host
            .scratch_stack(tx, stack.clone())
            .ok()
            .flatten()
            .ok_or(())?;
        let energy = place.capability(host, &ITEM_ENERGY).ok_or(())?;
        let moved = if fill {
            energy.insert(host, tx, most)
        } else {
            energy.extract(host, tx, most)
        };
        if moved == 0 || moved > most {
            return Err(());
        }
        let stack = host.scratch_take(tx, &place).ok_or(())?;
        Ok((stack, moved as i32))
    });
    done.ok()
}
