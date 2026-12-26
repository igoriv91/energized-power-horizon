//! The recipes of every machine, read from the data packs once per load, in one shape: the machines,
//! hoppers and the lists beside the screens all go by it.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, Ingredient, ItemKey, ItemStack};

use crate::crafting::{self, Craft, Pattern};
use crate::{alloy, growth, machine, molds};

pub const CHARGER: &str = "charger";
/// The mod's recipe types, each named as the machine that makes them.
pub const TYPES: [&str; 20] = [
    CHARGER,
    alloy::NAME,
    "crusher",
    "pulverizer",
    "sawmill",
    "compressor",
    "metal_press",
    molds::NAME,
    "assembling_machine",
    "crystal_growth_chamber",
    "energizer",
    FILTRATION,
    FREEZER,
    "fluid_transposer",
    "stone_liquefier",
    SOLIDIFIER,
    "heat_generator",
    "thermal_generator",
    growth::NAME,
    growth::SOIL,
];
/// Of the plant growth chamber. Counted apart, as its recipes are no work of a machine.
pub const FERTILIZER: &str = "plant_growth_chamber_fertilizer";
/// The game's own kinds that machines use, which it does not send players by itself.
pub const FURNACE: [(&str, &str); 3] = [
    ("powered_furnace", "minecraft:smelting"),
    ("blast_furnace", "minecraft:blasting"),
    ("smoker", "minecraft:smoking"),
];
pub const CUTTER: &str = "auto_stonecutter";
pub const CUTTING: &str = "minecraft:stonecutting";
/// The pulverizer's recipes with the chances they have in the advanced one.
pub const FINE: &str = "advanced_pulverizer";
pub const FILTRATION: &str = "filtration_plant";
pub const FREEZER: &str = "fluid_freezer";
pub const SOLIDIFIER: &str = "stone_solidifier";
pub const WATER: &str = "minecraft:water";
pub const DIRTY: &str = "energizedpower:dirty_water";
/// More items than this fit a recipe's need: the list shows only the first ones.
const SHOWN: usize = 24;

#[derive(Debug)]
pub struct Take {
    /// The slot it goes in. The alloy furnace takes it from any.
    pub slot: usize,
    pub need: Ingredient,
    pub count: u32,
    /// A mold: it stays, worn by one.
    pub kept: bool,
    /// Items that fit, to show players.
    pub shown: Vec<ItemStack>,
}

#[derive(Debug)]
pub struct Made {
    pub stack: ItemStack,
    /// The chance of each one, or none when the whole stack is sure.
    pub chances: Vec<f64>,
}

impl Made {
    /// The most it can be.
    pub fn most(&self) -> u32 {
        match self.chances.len() {
            0 => self.stack.count(),
            many => many as u32,
        }
    }
}

#[derive(Debug)]
pub struct Recipe {
    pub id: String,
    pub takes: Vec<Take>,
    pub made: Vec<Made>,
    pub ticks: i32,
    /// What the charger puts in. The other machines pay by the tick.
    pub energy: i32,
    /// In thousandths of a point.
    pub experience: i32,
    /// Fluids it uses and makes: tank, name and amount.
    pub drains: Vec<(usize, String, i32)>,
    pub pours: Vec<(usize, String, i32)>,
    /// What stands for it in a list, when that is no result.
    pub icon: Option<ItemStack>,
    /// The kind of soil a plant needs, or one is.
    pub soil: String,
    /// Factors of soils and fertilizers: speed, energy, fluid.
    pub factors: [f64; 3],
}

impl Recipe {
    pub fn icon(&self) -> Option<&ItemStack> {
        let first = || self.made.first().map(|made| &made.stack);
        self.icon.as_ref().or_else(first)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Side {
    Server,
    Client,
}

/// A cell of a crafter's pattern: the item and its data.
type Laid = Option<(ItemKey, Option<String>)>;
type Asked = (&'static str, Vec<Option<ItemKey>>);

#[derive(Debug, Default)]
pub struct Book {
    lists: HashMap<&'static str, Vec<Recipe>>,
    /// What was found for the items in a machine: looking through every recipe takes long.
    found: Mutex<HashMap<Asked, Option<usize>>>,
    /// What the crafters' patterns make.
    crafts: Mutex<HashMap<Vec<Laid>, Arc<Vec<Craft>>>>,
}

static BOOKS: Mutex<[Option<Arc<Book>>; 2]> = Mutex::new([None, None]);
/// Counts the books, so that one read while the packs changed is not kept.
static EDITION: AtomicU32 = AtomicU32::new(0);

pub fn forget() {
    *BOOKS.lock().unwrap_or_else(PoisonError::into_inner) = [None, None];
    EDITION.fetch_add(1, Ordering::Relaxed);
}

/// Changes whenever the recipes may have.
pub fn edition() -> u32 {
    EDITION.load(Ordering::Relaxed)
}

pub fn book(host: &dyn Host, side: Side) -> Arc<Book> {
    let kept = || BOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(book) = &kept()[side as usize] {
        return book.clone();
    }
    // Not under the lock: the game may call the mod back while it answers.
    let edition = EDITION.load(Ordering::Relaxed);
    let book = Arc::new(Book::read(host));
    if edition == EDITION.load(Ordering::Relaxed) {
        kept()[side as usize] = Some(book.clone());
    }
    book
}

fn number(json: &Value, key: &str) -> Option<i32> {
    i32::try_from(json.get(key)?.as_i64()?)
        .ok()
        .filter(|&number| number > 0)
}

fn need(host: &dyn Host, json: &Value) -> Option<Ingredient> {
    host.recipe_ingredient(&json.to_string()).ok()?
}

fn result(host: &dyn Host, json: &Value) -> Option<ItemStack> {
    host.recipe_result(&json.get("result")?.to_string()).ok()?
}

fn take(host: &dyn Host, slot: usize, json: &Value, count: u32) -> Option<Take> {
    let need = need(host, json)?;
    let shown = need.order.iter().filter_map(|id| {
        let id = Identifier::parse(id).ok()?;
        Some(ItemStack::of(host.item_key(&id)?))
    });
    let shown: Vec<_> = shown.take(SHOWN).collect();
    Some(Take {
        slot,
        need,
        count,
        kept: false,
        shown,
    })
}

/// An ingredient that may come as `{"ingredient": …, "count": …}`.
fn counted(host: &dyn Host, slot: usize, json: &Value) -> Option<Take> {
    match json.get("ingredient") {
        Some(inner) => take(
            host,
            slot,
            inner,
            number(json, "count").unwrap_or(1).unsigned_abs(),
        ),
        None => take(host, slot, json, 1),
    }
}

fn sure(stack: ItemStack) -> Made {
    Made {
        stack,
        chances: Vec::new(),
    }
}

/// A result of the pulverizer, whose count is a list of chances.
fn chancy(host: &dyn Host, json: &Value, key: &str) -> Option<Made> {
    let chances = json.get(key)?.as_array()?;
    let chances: Vec<f64> = chances.iter().filter_map(Value::as_f64).collect();
    let stack = result(host, json)?;
    (1..=64)
        .contains(&chances.len())
        .then_some(Made { stack, chances })
}

/// A fluid and its amount, in tank `tank`.
fn fluid(tank: usize, json: &Value) -> Option<(usize, String, i32)> {
    let name = json.get("id")?.as_str()?.to_owned();
    Some((tank, name, number(json, "amount")?))
}

fn read(host: &dyn Host, name: &str, id: &str, json: &Value) -> Option<Recipe> {
    let mut recipe = Recipe {
        id: id.into(),
        takes: Vec::new(),
        made: Vec::new(),
        ticks: machine::ticks(name),
        energy: 0,
        experience: 0,
        drains: Vec::new(),
        pours: Vec::new(),
        icon: None,
        soil: String::new(),
        factors: [1.0; 3],
    };
    let stack = |key: &str| host.recipe_result(&json.get(key)?.to_string()).ok()?;
    if name == molds::NAME {
        let clay = number(json, "clayCount")?.unsigned_abs();
        let json = Value::String("minecraft:clay_ball".into());
        recipe.takes.push(take(host, 0, &json, clay)?);
    } else if let Some(most) = loose(name) {
        let needs = json.get("ingredients")?.as_array()?;
        let takes = needs.iter().enumerate();
        let takes = takes.map(|(slot, json)| counted(host, slot, json));
        recipe.takes = takes
            .collect::<Option<Vec<_>>>()
            .filter(|takes| (1..=most).contains(&takes.len()))?;
        recipe.ticks = number(json, "ticks").unwrap_or(recipe.ticks);
    } else if ![
        FILTRATION,
        FREEZER,
        SOLIDIFIER,
        "heat_generator",
        "thermal_generator",
    ]
    .contains(&name)
    {
        recipe
            .takes
            .push(counted(host, 0, json.get("ingredient")?)?);
    }
    match name {
        "pulverizer" | FINE | "crystal_growth_chamber" | FILTRATION => {
            let fine = name == FINE;
            let key = if fine {
                "percentagesAdvanced"
            } else {
                "percentages"
            };
            recipe.made.push(chancy(host, json.get("result")?, key)?);
            let more = json.get("secondaryResult");
            recipe
                .made
                .extend(more.and_then(|more| chancy(host, more, key)));
            if name == FILTRATION {
                recipe.icon = stack("icon");
                recipe.drains.push((0, DIRTY.into(), machine::FILTERED));
                recipe.pours.push((1, WATER.into(), machine::FILTERED));
            } else if name != "pulverizer" && !fine {
                recipe.ticks = number(json, "ticks")?;
            }
            return Some(recipe);
        }
        "stone_liquefier" => {
            recipe.pours.push(fluid(0, json.get("result")?)?);
            return Some(recipe);
        }
        "heat_generator" | "thermal_generator" => {
            recipe.energy = number(json, "energy")?;
            let name = json.get("ingredient")?.as_str()?.to_owned();
            // Whether it is of still fluid.
            let still = json.get("sourceFluid").and_then(Value::as_bool);
            recipe.factors[0] = f64::from(u8::from(still.unwrap_or(true)));
            recipe.drains.push((0, name, 1_000));
            return Some(recipe);
        }
        growth::SOIL | FERTILIZER => {
            let factor = |key: &str| json.get(key).and_then(Value::as_f64);
            let factors = [
                "speedMultiplier",
                "energyConsumptionMultiplier",
                "fluidConsumptionMultiplier",
            ];
            recipe.factors = factors.map(|key| factor(key).unwrap_or(1.0).clamp(0.01, 1_000.0));
            let soil = json.get("soilType").and_then(Value::as_str);
            recipe.soil = soil.unwrap_or_default().to_owned();
            return Some(recipe);
        }
        growth::NAME => {
            let made = json.get("results")?.as_array()?;
            let made = made.iter().map(|made| chancy(host, made, "percentages"));
            recipe.made = made.collect::<Option<_>>()?;
            recipe.ticks = number(json, "ticks")?;
            recipe.soil = json.get("soilType")?.as_str()?.to_owned();
            let each = json.get("fluidConsumption").and_then(Value::as_f64);
            let all = each.unwrap_or(0.0).clamp(0.0, 1_000.0) * f64::from(recipe.ticks);
            let fluid = json.get("fluid")?.as_str()?.to_owned();
            recipe.drains.push((0, fluid, all.round() as i32));
            return (1..=4).contains(&recipe.made.len()).then_some(recipe);
        }
        _ => {}
    }
    recipe.made.push(sure(stack("result")?));
    match name {
        CHARGER | "energizer" => recipe.energy = number(json, "energy")?,
        FREEZER => recipe.drains.push(fluid(0, json.get("ingredient")?)?),
        SOLIDIFIER => {
            for (tank, key, name) in [
                (0, "waterAmount", WATER),
                (1, "lavaAmount", "minecraft:lava"),
            ] {
                let amount = number(json, key)?;
                recipe.drains.push((tank, name.into(), amount));
            }
        }
        "fluid_transposer" => {
            let fluid = fluid(0, json.get("fluid")?)?;
            if json.get("mode")?.as_str()? == "FILLING" {
                recipe.drains.push(fluid);
            } else {
                recipe.pours.push(fluid);
            }
        }
        "metal_press" => {
            let mut mold = take(host, 1, json.get("pressMold")?, 1)?;
            mold.kept = true;
            recipe.takes.push(mold);
        }
        "sawmill" => {
            let more = if let Some(count) = number(json, "sawdustAmount") {
                let id = Identifier::parse(&crate::id("sawdust")).ok()?;
                let mut dust = ItemStack::of(host.item_key(&id)?);
                dust.set_count(count.unsigned_abs()).ok()?;
                Some(dust)
            } else {
                stack("secondaryResult")
            };
            recipe.made.extend(more.map(sure));
        }
        "powered_furnace" | "blast_furnace" | "smoker" => {
            recipe.ticks = number(json, "cookingtime").unwrap_or(200);
            let points = json.get("experience").and_then(Value::as_f64);
            recipe.experience = (points.unwrap_or(0.0).clamp(0.0, 1e5) * 1_000.0) as i32;
        }
        _ => {}
    }
    Some(recipe)
}

/// Of machines that take ingredients in any order: how many at most.
pub fn loose(name: &str) -> Option<usize> {
    match name {
        alloy::NAME => Some(alloy::INPUTS),
        "assembling_machine" => Some(4),
        _ => None,
    }
}

impl Book {
    fn read(host: &dyn Host) -> Self {
        let kinds = TYPES.map(|name| (name, crate::id(name)));
        let kinds = kinds
            .into_iter()
            .chain([
                (FERTILIZER, crate::id(FERTILIZER)),
                (FINE, crate::id("pulverizer")),
                (CUTTER, CUTTING.to_owned()),
            ])
            .chain(FURNACE.map(|(name, kind)| (name, kind.to_owned())));
        let lists = kinds.map(|(name, kind)| {
            let recipes = host.recipes_of_type(&kind);
            let recipes = recipes
                .iter()
                .filter_map(|recipe| read(host, name, &recipe.id, &recipe.json));
            // The server and the players' games must count them alike.
            let mut recipes: Vec<_> = recipes.collect();
            recipes.sort_by(|a, b| a.id.cmp(&b.id));
            (name, recipes)
        });
        Self {
            lists: lists.collect(),
            found: Mutex::default(),
            crafts: Mutex::default(),
        }
    }

    /// The recipes a crafter's pattern fits.
    pub fn crafts(&self, host: &dyn Host, pattern: &Pattern) -> Arc<Vec<Craft>> {
        // An item with data of its own may fit other recipes than a plain one.
        let asked = pattern.iter().map(|stack| {
            let stack = stack.as_ref()?;
            let data = stack.components().map(|data| format!("{data:?}"));
            Some((stack.item(), data))
        });
        let asked: Vec<_> = asked.collect();
        let kept = || self.crafts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(crafts) = kept().get(&asked) {
            return crafts.clone();
        }
        let recipes = host.recipes_of_type(crafting::KIND);
        let crafts = Arc::new(crafting::find(host, &recipes, pattern));
        kept().insert(asked, crafts.clone());
        crafts
    }

    pub fn of(&self, name: &str) -> &[Recipe] {
        self.lists.get(name).map_or(&[], Vec::as_slice)
    }

    /// Whether some recipe of the machine asks for the item in this slot.
    pub fn takes(&self, host: &dyn Host, name: &str, slot: usize, stack: &ItemStack) -> bool {
        let mut takes = self.of(name).iter().flat_map(|recipe| &recipe.takes);
        takes
            .any(|take| (take.slot == slot || loose(name).is_some()) && take.need.test(host, stack))
    }

    /// The recipe for the items in a machine's input slots, whatever their count.
    pub fn find(
        &self,
        host: &dyn Host,
        name: &'static str,
        items: &[Option<ItemStack>],
    ) -> Option<(usize, &Recipe)> {
        let there = |slot: usize| items.get(slot)?.as_ref();
        items.first()?.as_ref()?;
        let kinds = items.iter().map(|item| Some(item.as_ref()?.item()));
        let asked = (name, kinds.collect::<Vec<_>>());
        let kept = || self.found.lock().unwrap_or_else(PoisonError::into_inner);
        let known = kept().get(&asked).copied();
        let nth = known.unwrap_or_else(|| {
            let fits = |take: &Take| there(take.slot).is_some_and(|at| take.need.test(host, at));
            let nth = self
                .of(name)
                .iter()
                .position(|recipe| recipe.takes.iter().all(fits));
            kept().insert(asked, nth);
            nth
        })?;
        Some((nth, self.of(name).get(nth)?))
    }
}
