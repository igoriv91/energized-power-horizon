//! Fluids in items and blocks.
use mod_api::{
    FluidResource, FluidStack, Host, HostTransaction as _, ITEM_FLUIDS, ItemStack, Registrar,
    ServerHost, WorldFluid,
};

use crate::rules;
use crate::works::{Job, Shift, Works};

pub fn register(r: &mut dyn Registrar) {
    for name in ["dirty_water", "liquid_xp"] {
        r.declare_world_fluid(name, WorldFluid::default());
    }
}

/// What fillers and drainers move in a tick, and what that costs.
const RATE: i32 = 100;
const PRICE: i32 = 64;
const PROGRESS: &str = "recipe.progress";

pub fn resource(host: &dyn Host, fluid: &str) -> Option<FluidResource> {
    let key = host.fluid_key(fluid)?;
    Some(FluidResource::of(&FluidStack::new(key, 1)))
}

/// The one stack an item became: a bucket turns into another item, which a plain scratch place refuses.
fn whole(slots: Option<(Option<ItemStack>, Option<ItemStack>)>) -> Option<ItemStack> {
    match slots? {
        // What it turned into may land in either.
        (Some(stack), None) | (None, Some(stack)) => Some(stack),
        _ => None,
    }
}

/// Pours up to `most` of `fluid` into the item: the item as it is then, and how much went.
pub fn fill(
    host: &mut dyn ServerHost,
    stack: &ItemStack,
    fluid: &str,
    most: i32,
) -> Option<(ItemStack, i32)> {
    let most = u32::try_from(most).ok().filter(|&most| most > 0)?;
    // The game's own bucket can't be filled outside an inventory.
    if stack.item().id(host) == "minecraft:bucket" {
        let full = host.fluid_bucket(fluid).filter(|_| stack.count() == 1)?;
        return (most >= 1_000).then(|| (ItemStack::of(full), 1_000));
    }
    let fluid = resource(&*host, fluid)?;
    let done = host.transaction(|host, tx| {
        let place = host.scratch_slots(tx, stack.clone());
        let place = place.ok().flatten().ok_or(())?;
        let tanks = place.capability(host, &ITEM_FLUIDS).ok_or(())?;
        let went = tanks.insert_any(host, tx, &fluid, most);
        if went == 0 || went > most {
            return Err(());
        }
        let stack = whole(host.scratch_take_slots(tx, &place)).ok_or(())?;
        Ok((stack, went as i32))
    });
    done.ok()
}

/// Takes up to `most` out of the item: the item as it is then, and what came out.
pub fn empty(
    host: &mut dyn ServerHost,
    stack: &ItemStack,
    most: i32,
) -> Option<(ItemStack, (String, i32))> {
    let most = u32::try_from(most).ok().filter(|&most| most > 0)?;
    let done = host.transaction(|host, tx| {
        let place = host.scratch_slots(tx, stack.clone());
        let place = place.ok().flatten().ok_or(())?;
        let tanks = place.capability(host, &ITEM_FLUIDS).ok_or(())?;
        for at in 0..tanks.size(host) {
            let Some(fluid) = tanks.resource(host, at) else {
                continue;
            };
            let came = tanks.extract(host, tx, at, &fluid, most);
            if came == 0 || came > most {
                continue;
            }
            let key = fluid.to_stack(came).key().ok_or(())?;
            let name = key.id(host);
            let stack = whole(host.scratch_take_slots(tx, &place)).ok_or(())?;
            return Ok((stack, (name, came as i32)));
        }
        Err(())
    });
    done.ok()
}

/// What the item holds.
pub fn held(host: &mut dyn ServerHost, stack: &ItemStack) -> Option<String> {
    empty(host, stack, i32::MAX).map(|(_, (name, _))| name)
}

/// The fluid filler and drainer. A bucket only moves whole, so what is paid for piles up until it does.
pub struct Vessels {
    pub fills: bool,
}

impl Job for Vessels {
    fn tick(&self, shift: &mut Shift<'_>) {
        let Some(stack) = shift.items[0].clone() else {
            shift.set(PROGRESS, 0);
            return;
        };
        let due = shift.number(PROGRESS).min(1_000) + RATE;
        let price = shift.effects.price(PRICE);
        if !shift.on || shift.energy < price {
            return;
        }
        let there = shift.tanks[0].clone();
        let (most, all) = match &there {
            Some((_, has)) if self.fills => (due.min(*has), *has),
            None if self.fills => (0, 0),
            _ => {
                let has = there.as_ref().map_or(0, |tank| tank.1);
                let room = shift.works.tanks[0].room - has;
                (due.min(room), room)
            }
        };
        let moved = if self.fills {
            let name = there
                .as_ref()
                .map(|tank| tank.0.clone())
                .unwrap_or_default();
            fill(shift.host, &stack, &name, most).map(|(stack, went)| (stack, (name, went)))
        } else {
            empty(shift.host, &stack, most)
        };
        match moved {
            Some((_, (name, _))) if !self.fills && !shift.has_room(0, &name, 1) => {
                shift.set(PROGRESS, 0);
            }
            Some((stack, (name, went))) => {
                if self.fills {
                    shift.drain(0, went);
                } else {
                    shift.pour(0, &name, went);
                }
                shift.pay(price);
                shift.put(0, Some(stack));
                shift.set(PROGRESS, 0);
            }
            // Whether waiting will do is only known by trying a whole bucket.
            None if due <= 1_000 && all >= 1_000 && self.moves_whole(shift, &stack, &there) => {
                shift.pay(price);
                shift.set(PROGRESS, due);
            }
            None => shift.set(PROGRESS, 0),
        }
    }

    fn is_done(&self, host: &mut dyn ServerHost, stack: &ItemStack) -> bool {
        let Some(name) = held(host, stack) else {
            return !self.fills;
        };
        self.fills && fill(host, stack, &name, i32::MAX).is_none()
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("energy_consumption_per_tick.txt", rules::fe(PRICE))]
    }
}

impl Vessels {
    fn moves_whole(
        &self,
        shift: &mut Shift<'_>,
        stack: &ItemStack,
        there: &crate::works::Fluid,
    ) -> bool {
        match there {
            Some((name, _)) if self.fills => fill(shift.host, stack, name, 1_000).is_some(),
            _ => !self.fills && empty(shift.host, stack, 1_000).is_some(),
        }
    }
}
