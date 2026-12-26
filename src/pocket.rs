//! Items that hold others or work in the inventory: the charger, the coal engine, and the container
//! of the pocket teleporter.
use mod_api::{
    ClientHost, Component, Host, HostSide, HostTransaction as _, ITEM_ENERGY, ITEM_ITEMS,
    InteractionResult, InventoryTickEvent, ItemPart, ItemPlace, ItemStack, MenuContainer, MenuPart,
    MenuReplace, MenuScreenDrawEvent, MenuScreenEvent, MenuSlotPlace, MenuSlotRulesEvent,
    PlayerRef, Registrar, Screen, ServerHost, Tag, Text, TooltipEvent, UseItemEvent,
};

use crate::accept::{self, What};
use crate::energy::{self, Held};
use crate::items::{self, GRAY, held};
use crate::nbt::{Compound, int, set};
use crate::recipes::Side;
use crate::works::Sheet;
use crate::{devices, gui, rules, teleport};

pub const CHARGER: &str = "inventory_charger";
pub const ENGINE: &str = "inventory_coal_engine";
pub const COMPONENTS: [&str; 1] = [BURN];
const BURN: &str = "energizedpower:coal_engine";
/// What the coal engine holds and gives in a tick.
pub const CAPACITY: i32 = 2_048;
pub const RATE: i32 = 256;

/// The items with slots, and what goes in them.
const HOLDERS: [(&str, u32, What, &str); 2] = [
    (CHARGER, 3, What::Cell, "generic_1x3"),
    (
        teleport::POCKET,
        1,
        What::Is("energizedpower:teleporter_matrix"),
        teleport::POCKET,
    ),
];

pub fn register(r: &mut dyn Registrar) {
    for (name, slots, what, sheet) in HOLDERS {
        let id = crate::id(name);
        let item = r.item_key(&id);
        r.item_container(&item, move |_: &dyn Host| Some(slots));
        r.menu_part(
            &id,
            Bag {
                name,
                slots,
                what,
                sheet,
            },
        );
    }
    let item = r.item_key(&crate::id(CHARGER));
    r.item_part(item, Charger);
    let item = r.item_key(&crate::id(ENGINE));
    r.item_part(item, Engine);
}

/// Opens what the item in the player's hand holds.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    let id = crate::id(name);
    let hands = [mod_api::Hand::Main, mod_api::Hand::Off];
    let hand = hands.into_iter().find(|&hand| {
        let place = ItemPlace::PlayerHand {
            player: player.uuid(),
            hand,
        };
        let there = place.stack(host);
        there.is_some_and(|stack| stack.item().id(host) == id)
    });
    let menus = host.menu_keys();
    let menu = menus.into_iter().find(|&menu| menu.id(host) == id);
    let Some((hand, menu)) = hand.zip(menu) else {
        return;
    };
    let slots = HOLDERS.iter().find(|(holder, ..)| *holder == name);
    let slots = slots.map_or(0, |(_, slots, ..)| *slots as usize);
    let title = Text::translate(format!("item.energizedpower.{name}"), Vec::new());
    let opened = player.open_mod_menu(host, menu, title, Vec::new(), None, MenuReplace::CloseFirst);
    if let Ok(Some(window)) = opened {
        let places = (0..slots).map(|slot| MenuSlotPlace::HeldItem { hand, slot });
        let _ = player.back_mod_menu_slots(host, window, places.collect());
    }
}

/// Opens a menu that has no slots.
pub fn show(host: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    let id = crate::id(name);
    let menus = host.menu_keys();
    if let Some(menu) = menus.into_iter().find(|&menu| menu.id(host) == id) {
        let title = Text::translate(format!("item.energizedpower.{name}"), Vec::new());
        let how = MenuReplace::CloseFirst;
        let _ = player.open_mod_menu(host, menu, title, Vec::new(), None, how);
    }
}

/// What the item at the place holds, slot by slot.
pub fn contents(host: &mut dyn ServerHost, place: &ItemPlace) -> Vec<Option<ItemStack>> {
    let Some(items) = place.capability(host, &ITEM_ITEMS) else {
        return Vec::new();
    };
    (0..items.size(host))
        .map(|slot| {
            let count = items.amount(host, slot);
            let mut stack = items.resource(host, slot)?.as_stack().clone();
            stack.set_count(count).is_ok().then_some(stack)
        })
        .collect()
}

struct Bag {
    name: &'static str,
    slots: u32,
    what: What,
    sheet: &'static str,
}

impl Bag {
    fn at(&self, slot: u32) -> [f32; 2] {
        let first = 80.0 - 9.0 * (self.slots - 1) as f32;
        [first + 18.0 * slot as f32, 35.0]
    }
}

#[mod_api::horizon_part]
impl MenuPart for Bag {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main {
            event.may_place = accept::takes(host, Side::Client, self.what, event.stack);
            event.max_stack = 1;
        }
    }

    fn menu_screen(&self, _: &dyn ClientHost, _: &mut MenuScreenEvent<'_>) -> Option<Screen> {
        let slots = (0..self.slots).map(|slot| Some(self.at(slot)));
        Some(gui::screen(slots.collect()))
    }

    fn menu_screen_draw(&self, host: &dyn ClientHost, event: &mut MenuScreenDrawEvent<'_>) {
        let sheet = Sheet {
            name: self.sheet,
            size: gui::SIZE,
            inventory: [8.0, 84.0],
        };
        let title = format!("item.energizedpower.{}", self.name);
        gui::titled(host, event.draw, event.origin, sheet, &title);
    }
}

struct Charger;

#[mod_api::horizon_part]
impl ItemPart for Charger {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        open(host, player, CHARGER);
        Some(InteractionResult::SuccessServer)
    }

    /// Hands the energy of its batteries to the rest of the inventory.
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let bag = ItemPlace::PlayerSlot {
            player: player.uuid(),
            slot: event.slot,
        };
        let inside = contents(host, &bag);
        if inside
            .iter()
            .flatten()
            .all(|stack| held(stack) == 0 && !is_endless(host, stack))
        {
            return;
        }
        let cells = cells(host, player);
        for slot in 0..inside.len() {
            let battery = ItemPlace::Nested {
                parent: Box::new(bag.clone()),
                slot,
            };
            for &to in &cells {
                let to = ItemPlace::PlayerSlot {
                    player: player.uuid(),
                    slot: to,
                };
                give(host, &battery, &to);
            }
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let lines = [("inventory_charger.txt.shift.1", String::new())];
        items::detail(host, event, &lines);
    }
}

fn is_endless(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == crate::id(items::CREATIVE_BATTERY)
}

/// Where a player carries things that could be charged.
fn cells(host: &dyn ServerHost, player: PlayerRef) -> Vec<i32> {
    let slots = player.inventory_slots(host).unwrap_or_default();
    let slots = slots
        .into_iter()
        .filter(|(_, stack)| energy::is_cell(host, stack) && !is_endless(host, stack));
    slots
        .filter_map(|(slot, _)| devices::player_slot(slot))
        .collect()
}

/// Moves all the energy it can from one item to another.
fn give(host: &mut dyn ServerHost, from: &ItemPlace, to: &ItemPlace) {
    let (Some(source), Some(sink)) = (
        from.capability(host, &ITEM_ENERGY),
        to.capability(host, &ITEM_ENERGY),
    ) else {
        return;
    };
    let _ = host.transaction(|host, tx| {
        // Tried first: a battery gives no more than fits.
        let most = host
            .transaction(|host, tx| Err::<(), _>(sink.insert(host, tx, u32::MAX)))
            .err()
            .unwrap_or(0);
        if most == 0 {
            return Err(());
        }
        let out = source.extract(host, tx, most);
        if out == 0 || sink.insert(host, tx, out) != out {
            return Err(());
        }
        Ok(())
    });
}

/// How the engine is doing: whether it is on, and what is left of the fuel in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Burn {
    active: bool,
    left: i32,
    /// Whether it made energy in its last tick.
    working: bool,
}

struct Burning;

impl Component for Burning {
    type Value = Burn;
    fn id(&self) -> &str {
        BURN
    }
    fn decode(&self, value: &Tag) -> Option<Burn> {
        let Tag::Compound(value) = value else {
            return None;
        };
        Some(Burn {
            active: int(value, "active") != 0,
            left: int(value, "left").max(0),
            working: int(value, "working") != 0,
        })
    }
    fn encode(&self, burn: Burn) -> Tag {
        let mut value = Compound::new();
        set(&mut value, "active", burn.active.into());
        set(&mut value, "left", burn.left);
        set(&mut value, "working", burn.working.into());
        Tag::Compound(value)
    }
}

/// The two pictures its model knows besides the plain one.
pub fn shows(property: &str, stack: &ItemStack) -> Option<bool> {
    let burn = || stack.get(&Burning).unwrap_or_default();
    match property {
        "energizedpower:active" => Some(burn().active),
        "energizedpower:working" => Some(burn().working),
        _ => None,
    }
}

struct Engine;

#[mod_api::horizon_part]
impl ItemPart for Engine {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let place = ItemPlace::PlayerHand {
            player: event.player,
            hand: event.hand,
        };
        let mut burn = event.stack.get(&Burning).unwrap_or_default();
        burn.active = !burn.active;
        burn.working &= burn.active;
        items::change(host, &place, |stack| {
            let _ = stack.set(&Burning, burn);
        });
        Some(InteractionResult::SuccessServer)
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.acting_player() else {
            return;
        };
        let was = event.stack.get(&Burning).unwrap_or_default();
        let had = held(event.stack);
        if !was.active && had == 0 {
            return;
        }
        let place = ItemPlace::PlayerSlot {
            player: player.uuid(),
            slot: event.slot,
        };
        let (mut burn, mut energy) = (was, had);
        if burn.active {
            if burn.left == 0 && energy < CAPACITY {
                burn.left = fuel(host, player);
            }
            // As the block: a fuel gives its energy at the engine's own pace.
            let made = rules::burn(burn.left, rules::COAL_ENGINE, energy, CAPACITY);
            burn.left -= made;
            energy += made;
            burn.working = made > 0;
        }
        for slot in cells(host, player) {
            if energy > 0 && slot != event.slot {
                energy -= devices::charge(host, player.uuid(), slot, energy.min(RATE));
            }
        }
        if burn != was || energy != had {
            items::change(host, &place, |stack| {
                let _ = stack.set(&Burning, burn);
                let _ = stack.set(&Held, energy);
            });
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let burn = event.stack.get(&Burning).unwrap_or_default();
        let tip = |key: &str, words: &[&str]| gui::tip(host, &format!("{ENGINE}.{key}"), words);
        let word = if burn.active {
            "activated"
        } else {
            "deactivated"
        };
        let line = tip("status", &[]) + &tip(&format!("status.{word}"), &[]);
        event.lines.push((Text::literal(line), GRAY));
        if burn.left > 0 {
            let left = rules::fe(burn.left);
            let line = tip("txt.shift.energy_production_left", &[&left]);
            event.lines.push((Text::literal(line), GRAY));
        }
        items::detail(
            host,
            event,
            &[
                ("inventory_coal_engine.txt.shift.1", String::new()),
                ("inventory_coal_engine.txt.shift.2", String::new()),
            ],
        );
    }
}

/// Takes one piece of fuel from the inventory, not from the hotbar: the energy in it.
fn fuel(host: &mut dyn ServerHost, player: PlayerRef) -> i32 {
    let slots = player.inventory_slots(host).unwrap_or_default();
    for (slot, stack) in slots.into_iter().filter(|(slot, _)| (9..36).contains(slot)) {
        let ticks = host.item_burn_time(stack.item()).unwrap_or(0);
        if ticks <= 0 {
            continue;
        }
        let split = stack.split(1);
        let mut left = split.remainder;
        let rest = split
            .taken
            .and_then(|one| host.item_crafting_remainder(&one));
        if let Some(rest) = rest {
            // A bucket goes where the lava was; of a stack it could not.
            if left.is_some() {
                continue;
            }
            left = Some(rest);
        }
        if player.set_inventory_slot(host, slot, left).is_ok() {
            return ticks;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_keeps_its_fire() {
        let burn = Burn {
            active: true,
            left: 160_000,
            working: true,
        };
        assert_eq!(Burning.decode(&Burning.encode(burn)), Some(burn));
    }
}
