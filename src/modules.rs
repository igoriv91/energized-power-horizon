//! The upgrade modules: what each does, and what the ones in a machine come to together.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use mod_api::{Host, ItemKey, ItemStack};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Speed,
    Efficiency,
    Capacity,
    Production,
    Duration,
    Range,
    Depth,
    Reach,
    Moon,
    Ejector,
    Pulling,
    Energizing,
    Furnace,
    Xp,
}

pub struct Module {
    pub kind: Kind,
    /// Its items are `<name>_upgrade_module_<tier>`.
    name: &'static str,
    /// The end of the lang keys of its slot and its first number.
    pub slot: &'static str,
    pub key: &'static str,
    pub values: &'static [f64],
    /// A second number, for the modules that have one.
    pub more: Option<(&'static str, &'static [f64])>,
}

const fn module(
    kind: Kind,
    name: &'static str,
    keys: [&'static str; 2],
    values: &'static [f64],
) -> Module {
    Module {
        kind,
        name,
        slot: keys[0],
        key: keys[1],
        values,
        more: None,
    }
}

const SPEED: &[f64] = &[1.2, 1.5, 2.0, 3.5, 6.0, 10.0, 20.0, 40.0];
const CAPACITY: &[f64] = &[1.5, 2.5, 4.0, 7.5, 10.0, 20.0, 40.0, 80.0];
/// Items in a tick. The last two tiers are not in the documents.
const ITEMS: &[f64] = &[0.05, 0.25, 1.0, 4.0, 8.0, 16.0, 32.0, 64.0];
/// The last duration module works without end, at this price in a tick.
pub const ENDLESS: i32 = 131_072;

pub const MODULES: [Module; 14] = [
    Module {
        more: Some((
            "energy_consumption",
            &[1.4, 2.0, 2.5, 5.0, 10.0, 20.0, 40.0, 80.0],
        )),
        ..module(Kind::Speed, "speed", ["speed", "speed"], SPEED)
    },
    module(
        Kind::Efficiency,
        "energy_efficiency",
        ["energy_consumption", "energy_consumption"],
        &[0.9, 0.75, 0.6, 0.4, 0.2, 0.1, 0.05, 0.2],
    ),
    Module {
        more: Some(("energy_transfer_rate", CAPACITY)),
        ..module(
            Kind::Capacity,
            "energy_capacity",
            ["energy_capacity", "energy_capacity"],
            CAPACITY,
        )
    },
    module(
        Kind::Production,
        "energy_production",
        ["energy_production", "energy_production"],
        &[1.05, 1.15, 1.25, 1.4, 1.6, 1.8, 2.0, 2.5],
    ),
    module(
        Kind::Duration,
        "duration",
        ["duration", "duration"],
        &[4.0, 10.0, 20.0, 50.0, 100.0, 0.0],
    ),
    module(Kind::Range, "range", ["range", "range"], &[1.25, 1.5, 1.75]),
    module(
        Kind::Depth,
        "extraction_depth",
        ["extraction_depth", "extraction_depth"],
        &[16.0, 32.0, 64.0, 128.0, 192.0, 320.0],
    ),
    module(
        Kind::Reach,
        "extraction_range",
        ["extraction_range", "extraction_range"],
        &[1.25, 1.5, 2.0, 2.5, 3.0, 5.0],
    ),
    module(
        Kind::Moon,
        "moon_light",
        ["moon_light", "moon_light"],
        &[0.125, 0.33, 0.66, 0.85, 1.0],
    ),
    module(
        Kind::Ejector,
        "item_ejector",
        ["item_ejector", "item_ejector"],
        ITEMS,
    ),
    module(
        Kind::Pulling,
        "item_pulling",
        ["item_pulling", "item_pulling"],
        ITEMS,
    ),
    // Not in the documents: as fast as the speed modules of the same tier.
    module(
        Kind::Energizing,
        "energizing_speed",
        ["energizing_speed", "energizing_speed"],
        SPEED,
    ),
    module(Kind::Furnace, "", ["furnace_mode", "furnace_mode"], &[]),
    // Not in the documents.
    module(
        Kind::Xp,
        "xp_extraction",
        ["xp_yield", "xp_yield"],
        &[0.25, 0.4, 0.55, 0.7, 0.85, 1.0, 1.5, 2.0],
    ),
];

/// The furnace modules, which have names of their own.
pub const FURNACES: [&str; 2] = ["blast_furnace_upgrade_module", "smoker_upgrade_module"];

pub fn of(kind: Kind) -> &'static Module {
    MODULES
        .iter()
        .find(|module| module.kind == kind)
        .expect("every kind is listed")
}

/// What an item of this mod is as a module: its kind and its tier from 0.
pub fn parse(name: &str) -> Option<(Kind, usize)> {
    if let Some(tier) = FURNACES.iter().position(|&furnace| furnace == name) {
        return Some((Kind::Furnace, tier));
    }
    let (name, tier) = name.split_once("_upgrade_module_")?;
    let tier = tier.parse::<usize>().ok()?.checked_sub(1)?;
    let module = MODULES.iter().find(|module| module.name == name)?;
    (tier < module.values.len()).then_some((module.kind, tier))
}

/// Every module's item name.
pub fn names() -> impl Iterator<Item = (String, Kind, usize)> {
    let tiers = MODULES.iter().flat_map(|module| {
        (0..module.values.len()).map(move |tier| {
            let name = format!("{}_upgrade_module_{}", module.name, tier + 1);
            (name, module.kind, tier)
        })
    });
    let furnaces = FURNACES.iter().enumerate();
    tiers.chain(furnaces.map(|(tier, name)| ((*name).to_owned(), Kind::Furnace, tier)))
}

type Known = HashMap<ItemKey, Option<(Kind, usize)>>;
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

pub fn clear() {
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub fn read(host: &dyn Host, stack: &ItemStack) -> Option<(Kind, usize)> {
    let item = stack.item();
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&module) = known().get_or_insert_default().get(&item) {
        return module;
    }
    let id = item.id(host);
    let name = id
        .strip_prefix(crate::MOD)
        .and_then(|id| id.strip_prefix(':'));
    let module = name.and_then(parse);
    known().get_or_insert_default().insert(item, module);
    module
}

/// What the modules in a machine come to: factors of 1 and additions of 0 without any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub speed: f64,
    pub price: f64,
    pub capacity: f64,
    pub production: f64,
    pub duration: f64,
    pub endless: bool,
    pub range: f64,
    pub depth: f64,
    pub reach: f64,
    pub moon: f64,
    pub ejects: f64,
    pub pulls: f64,
    /// The furnace module, counted from 1.
    pub furnace: usize,
    pub xp: f64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            speed: 1.0,
            price: 1.0,
            capacity: 1.0,
            production: 1.0,
            duration: 1.0,
            endless: false,
            range: 1.0,
            depth: 0.0,
            reach: 1.0,
            moon: 0.0,
            ejects: 0.0,
            pulls: 0.0,
            furnace: 0,
            xp: 0.0,
        }
    }
}

impl Effects {
    pub fn add(&mut self, kind: Kind, tier: usize) {
        let module = of(kind);
        let value = module.values.get(tier).copied().unwrap_or(0.0);
        let more = module
            .more
            .and_then(|(_, values)| values.get(tier).copied());
        match kind {
            Kind::Speed => {
                self.speed *= value;
                self.price *= more.unwrap_or(1.0);
            }
            Kind::Energizing => {
                self.speed *= value;
                self.price *= value;
            }
            Kind::Efficiency => self.price *= value,
            Kind::Capacity => self.capacity *= value,
            Kind::Production => self.production *= value,
            Kind::Duration if value > 0.0 => self.duration *= value,
            Kind::Duration => self.endless = true,
            Kind::Range => self.range *= value,
            Kind::Depth => self.depth += value,
            Kind::Reach => self.reach *= value,
            Kind::Moon => self.moon += value,
            Kind::Ejector => self.ejects += value,
            Kind::Pulling => self.pulls += value,
            Kind::Furnace => self.furnace = tier + 1,
            Kind::Xp => self.xp += value,
        }
    }

    pub fn of(host: &dyn Host, stacks: &[Option<ItemStack>]) -> Self {
        let mut effects = Self::default();
        for stack in stacks.iter().flatten() {
            if let Some((kind, tier)) = read(host, stack) {
                effects.add(kind, tier);
            }
        }
        effects
    }

    /// How long something of `ticks` takes.
    pub fn ticks(&self, ticks: i32) -> i32 {
        ((f64::from(ticks) / self.speed).ceil() as i32).max(1)
    }

    /// What a tick at `price` costs.
    pub fn price(&self, price: i32) -> i32 {
        if price <= 0 {
            return 0;
        }
        ((f64::from(price) * self.price).ceil() as i32).max(1)
    }

    /// A capacity or a rate, which grow alike.
    pub fn room(&self, room: i32) -> i32 {
        (f64::from(room) * self.capacity) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_read_as_their_module() {
        assert_eq!(parse("speed_upgrade_module_8"), Some((Kind::Speed, 7)));
        assert_eq!(
            parse("duration_upgrade_module_6"),
            Some((Kind::Duration, 5))
        );
        assert_eq!(parse("smoker_upgrade_module"), Some((Kind::Furnace, 1)));
        for name in [
            "speed_upgrade_module_9",
            "speed_upgrade_module_0",
            "basic_upgrade_module",
            "coal_upgrade_module_1",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
        for (name, kind, tier) in names() {
            assert_eq!(parse(&name), Some((kind, tier)));
            let file = format!("data/energizedpower/horizon/item/{name}.json");
            assert!(std::path::Path::new(&file).exists(), "{name}");
        }
    }

    #[test]
    fn modules_add_up() {
        let mut effects = Effects::default();
        assert_eq!(
            [effects.ticks(100), effects.price(8), effects.price(0)],
            [100, 8, 0]
        );
        effects.add(Kind::Speed, 2);
        effects.add(Kind::Speed, 2);
        assert_eq!([effects.ticks(100), effects.price(8)], [25, 50]);
        effects.add(Kind::Efficiency, 5);
        assert_eq!(effects.price(8), 5);
        effects.add(Kind::Speed, 7);
        assert_eq!(effects.ticks(100), 1);
        effects.add(Kind::Capacity, 7);
        assert_eq!(effects.room(2_048), 163_840);
        effects.add(Kind::Duration, 5);
        assert!(effects.endless && effects.duration == 1.0);
    }
}
