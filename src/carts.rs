//! Minecarts with a battery box, and the blocks that charge and uncharge them. The carts are the game's
//! own, marked by an attachment: a mod can't add a cart that keeps to the rails.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockState, ENTITY_ENERGY, EnergyHandler,
    EntityRef, Holder, Host, HostBlockStates as _, HostSide, HostTransaction as _, Identifier,
    InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack, LevelRef, Registrar,
    ServerHost, Transaction, UseOnEvent,
};

use crate::energy::beside;
use crate::modules::Kind::Capacity;
use crate::nbt::{Compound, int, set};
use crate::power::way_of;
use crate::rules;
use crate::works::{Job, Shift, Works, sheet};

const CART: &str = "minecraft:minecart";

/// Each cart: its item, the block it shows, what it holds and moves in a tick.
const CARTS: [(&str, &str, i32, i32); 3] = [
    ("battery_box_minecart", "battery_box", 65_536, 512),
    (
        "advanced_battery_box_minecart",
        "advanced_battery_box",
        8_388_608,
        65_536,
    ),
    // Not in the documents.
    (
        "elite_battery_box_minecart",
        "elite_battery_box",
        1_073_741_824,
        33_554_432,
    ),
];

const fn station(name: &'static str, capacity: i32, rate: i32, charges: bool) -> Works {
    Works {
        name,
        sheet: sheet("generic_energy"),
        capacity,
        into: if charges { rate } else { 0 },
        out: if charges { 0 } else { rate },
        slots: &[],
        tanks: &[],
        modules: &[Capacity],
        job: if charges {
            &Station { charges: true }
        } else {
            &Station { charges: false }
        },
    }
}

pub static STATIONS: [Works; 6] = [
    station("minecart_charger", 16_384, 512, true),
    station("minecart_uncharger", 16_384, 512, false),
    station("advanced_minecart_charger", 524_288, 65_536, true),
    station("advanced_minecart_uncharger", 524_288, 65_536, false),
    // Not in the documents.
    station("elite_minecart_charger", 67_108_864, 8_388_608, true),
    station("elite_minecart_uncharger", 67_108_864, 8_388_608, false),
];

/// Which cart it is and its energy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Load {
    tier: usize,
    energy: i32,
}

static LOAD: AttachmentType<Load> = AttachmentType {
    namespace: "energizedpower",
    name: "battery_cart",
    default: Load::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

fn encode(load: &Load) -> Result<Compound, AttachmentError> {
    let mut data = Compound::new();
    set(&mut data, "tier", load.tier as i32);
    set(&mut data, "energy", load.energy);
    Ok(data)
}

fn decode(data: &Compound) -> Result<Load, AttachmentError> {
    let tier = int(data, "tier").clamp(0, CARTS.len() as i32 - 1) as usize;
    let energy = int(data, "energy").clamp(0, CARTS[tier].2);
    Ok(Load { tier, energy })
}

fn load(host: &mut dyn ServerHost, cart: u32) -> Option<Load> {
    LOAD.get_existing(host, Holder::Entity(cart)).ok()?
}

pub fn register(r: &mut dyn Registrar) {
    for (tier, (name, ..)) in CARTS.iter().enumerate() {
        let item = r.item_key(&crate::id(name));
        r.item_part(item, Cart { tier });
    }
    r.entity_capability(&ENTITY_ENERGY, CART, |host, cart, _| {
        load(host, cart.id())?;
        Some(Box::new(Battery(cart)) as Box<dyn EnergyHandler>)
    });
}

/// The energy of a cart.
struct Battery(EntityRef);

impl Battery {
    fn load(&self, host: &mut dyn ServerHost) -> Load {
        load(host, self.0.id()).unwrap_or_default()
    }

    fn write(&self, host: &mut dyn ServerHost, load: Load) -> bool {
        LOAD.set(host, Holder::Entity(self.0.id()), load).is_ok()
    }
}

impl EnergyHandler for Battery {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.load(host).energy.unsigned_abs()
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        CARTS[self.load(host).tier].2.unsigned_abs()
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, most: u32) -> u32 {
        let mut load = self.load(host);
        let (_, _, full, rate) = CARTS[load.tier];
        let went = most
            .min(rate.unsigned_abs())
            .min((full - load.energy).max(0).unsigned_abs());
        load.energy += went as i32;
        if went > 0 && self.write(host, load) {
            went
        } else {
            0
        }
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, most: u32) -> u32 {
        let mut load = self.load(host);
        let rate = CARTS[load.tier].3;
        let went = most
            .min(rate.unsigned_abs())
            .min(load.energy.unsigned_abs());
        load.energy -= went as i32;
        if went > 0 && self.write(host, load) {
            went
        } else {
            0
        }
    }
}

struct Station {
    charges: bool,
}

const SIGNAL: &str = "cart_signal";

impl Job for Station {
    fn tilts(&self) -> bool {
        true
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let facing = shift.level.block_property(shift.host, shift.pos, "facing");
        let cart = facing.and_then(|facing| way_of(&facing)).and_then(|way| {
            let at = beside(shift.pos, way).map(f64::from);
            let near = shift
                .level
                .entities_in(shift.host, at, at.map(|side| side + 1.0));
            let mut near = near.unwrap_or_default().into_iter();
            near.find_map(|cart| Some((cart, load(shift.host, cart.id())?)))
        });
        let Some((cart, load)) = cart else {
            shift.set(SIGNAL, 0);
            return;
        };
        if shift.on {
            let (_, _, full, rate) = CARTS[load.tier];
            let battery = Battery(cart);
            let mut load = load;
            let went = if self.charges {
                let most = shift.energy.min(shift.into).min(rate);
                most.min(full - load.energy).max(0)
            } else {
                let most = load.energy.min(shift.out).min(rate);
                -most.min(shift.capacity - shift.energy).max(0)
            };
            load.energy += went;
            if went != 0 && battery.write(shift.host, load) {
                shift.energy -= went;
            }
        }
        let full = CARTS[load.tier].2;
        shift.set(SIGNAL, rules::signal(load.energy, full));
        if !self.charges {
            shift.push();
        }
    }

    /// Comparators read the cart.
    fn signal(&self, shift: &Shift<'_>) -> Option<i32> {
        Some(shift.number(SIGNAL))
    }
}

/// The item that puts a cart on rails.
struct Cart {
    tier: usize,
}

fn display(host: &dyn ServerHost, tier: usize) -> Option<BlockState> {
    let block = host.block_key(&crate::id(CARTS[tier].1))?;
    BlockState::of(&host.block_states(), block, &[]).ok()
}

#[mod_api::horizon_part]
impl ItemPart for Cart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let is_rail = |host: &dyn Host, level: LevelRef| {
            let block = level.block(host, event.pos);
            block.is_some_and(|block| host.block_in_tag(block, "minecraft:rails") == Some(true))
        };
        let host = match host {
            HostSide::Client(host) => {
                let level = host.level(host.dimension())?;
                return is_rail(host, level).then_some(InteractionResult::Success);
            }
            HostSide::Server(host) => host,
        };
        let player = host.player(event.player)?;
        let level = player.entity().level(host)?;
        if !is_rail(host, level) {
            return None;
        }
        let [x, y, z] = event.pos.map(f64::from);
        let shape = level.block_property(host, event.pos, "shape");
        let slope = shape.is_some_and(|shape| shape.starts_with("ascending"));
        let at = [x + 0.5, y + if slope { 0.5625 } else { 0.0625 }, z + 0.5];
        let dimension = level.dimension().id(host)?;
        let cart = host.summon(&dimension, CART, at, Compound::new())?;
        let load = Load {
            tier: self.tier,
            energy: 0,
        };
        let _ = LOAD.set(host, Holder::Entity(cart), load);
        seen(|seen| seen.carts.insert(cart, self.tier));
        dress(host, cart, self.tier);
        if player.is_creative(host) != Some(true) {
            let place = ItemPlace::PlayerHand {
                player: event.player,
                hand: event.hand,
            };
            let item = ItemResource::of(event.stack);
            let _ = host.transaction(|host, tx| match place.extract(host, tx, &item, 1) {
                1 => Ok(()),
                _ => Err(()),
            });
        }
        Some(InteractionResult::SuccessServer)
    }
}

fn dress(host: &mut dyn ServerHost, cart: u32, tier: usize) {
    let block = display(host, tier);
    let entity = host.entity(cart);
    if let Some(cart) = entity.and_then(|entity| host.minecart(entity)) {
        cart.set_custom_display_block(host, block);
    }
}

/// The carts in the world, and in the last ticks those that broke and the plain carts that dropped: what
/// a broken one drops is told before or after it goes.
#[derive(Default)]
struct Seen {
    carts: HashMap<u32, usize>,
    broken: Vec<(usize, u8)>,
    drops: Vec<(u32, u8)>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

fn seen<T>(change: impl FnOnce(&mut Seen) -> T) -> T {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    change(seen.get_or_insert_default())
}

pub fn clear() {
    seen(|seen| *seen = Seen::default());
}

/// Whether the entity is one of the carts.
pub fn is_one(host: &mut dyn ServerHost, cart: u32) -> bool {
    load(host, cart).is_some()
}

/// An entity came into a level: a cart from its chunk, or what a broken one drops.
pub fn joined(host: &mut dyn ServerHost, entity: u32, kind: &str) {
    if kind == CART {
        if let Some(load) = load(host, entity) {
            seen(|seen| seen.carts.insert(entity, load.tier));
        }
        return;
    }
    if kind != "minecraft:item" || seen(|seen| seen.carts.is_empty() && seen.broken.is_empty()) {
        return;
    }
    let dropped = ItemPlace::ItemEntity { id: entity }.stack(host);
    if dropped.is_some_and(|stack| stack.item().id(host) == CART) {
        seen(|seen| seen.drops.push((entity, 0)));
    }
}

/// Turns the plain carts that broken ones dropped into theirs: once a tick.
pub fn settle(host: &mut dyn ServerHost) {
    let pairs = seen(|seen| {
        let many = seen.broken.len().min(seen.drops.len());
        let broken: Vec<_> = seen.broken.drain(..many).collect();
        let drops: Vec<_> = seen.drops.drain(..many).collect();
        seen.broken.iter_mut().for_each(|(_, age)| *age += 1);
        seen.broken.retain(|(_, age)| *age < 3);
        seen.drops.iter_mut().for_each(|(_, age)| *age += 1);
        seen.drops.retain(|(_, age)| *age < 3);
        broken.into_iter().zip(drops)
    });
    for ((tier, _), (drop, _)) in pairs {
        let item = Identifier::parse(&crate::id(CARTS[tier].0)).ok();
        let Some(item) = item.and_then(|id| host.item_key(&id)) else {
            continue;
        };
        let item = ItemResource::of(&ItemStack::of(item));
        let place = ItemPlace::ItemEntity { id: drop };
        let _ = host.transaction(|host, tx| match place.exchange(host, tx, &item, 1) {
            1 => Ok(()),
            _ => Err(()),
        });
    }
}

pub fn left(cart: u32, destroyed: bool) {
    seen(|seen| {
        if let Some(tier) = seen.carts.remove(&cart)
            && destroyed
        {
            seen.broken.push((tier, 0));
        }
    });
}
