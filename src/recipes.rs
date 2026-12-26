//! The recipes of the charger and the alloy furnace, read from the data packs once per load.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, Ingredient, ItemStack};

pub const CHARGER: &str = "energizedpower:charger";
pub const ALLOY: &str = "energizedpower:alloy_furnace";
/// The recipe types, for the server to send players. A recipe file's `type` has the same name.
pub const TYPES: [&str; 2] = [CHARGER, ALLOY];

#[derive(Debug)]
pub struct Charge {
    pub need: Ingredient,
    pub energy: i32,
    pub result: ItemStack,
}

#[derive(Debug)]
pub struct Alloy {
    pub id: String,
    pub needs: Vec<(Ingredient, u32)>,
    pub ticks: i32,
    pub result: ItemStack,
}

#[derive(Clone, Copy, Debug)]
pub enum Side {
    Server,
    Client,
}

#[derive(Debug, Default)]
pub struct Book {
    pub charges: Vec<Charge>,
    pub alloys: Vec<Alloy>,
}

static BOOKS: Mutex<[Option<Arc<Book>>; 2]> = Mutex::new([None, None]);
/// Counts the books, so that one read while the packs changed is not kept.
static EDITION: AtomicU32 = AtomicU32::new(0);

pub fn forget() {
    *BOOKS.lock().unwrap_or_else(PoisonError::into_inner) = [None, None];
    EDITION.fetch_add(1, Ordering::Relaxed);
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

impl Book {
    fn read(host: &dyn Host) -> Self {
        let charge = |json: &Value| {
            Some(Charge {
                need: need(host, json.get("ingredient")?)?,
                energy: number(json, "energy")?,
                result: result(host, json)?,
            })
        };
        let alloy = |id: &str, json: &Value| {
            let needs = json.get("ingredients")?.as_array()?;
            let needs = needs.iter().map(|json| {
                let count = number(json, "count").unwrap_or(1).unsigned_abs();
                Some((need(host, json.get("ingredient")?)?, count))
            });
            Some(Alloy {
                id: id.into(),
                needs: needs
                    .collect::<Option<Vec<_>>>()
                    .filter(|needs| (1..=3).contains(&needs.len()))?,
                ticks: number(json, "ticks")?,
                result: result(host, json)?,
            })
        };
        let charges = host.recipes_of_type(CHARGER);
        let alloys = host.recipes_of_type(ALLOY);
        let mut alloys: Vec<_> = alloys
            .iter()
            .filter_map(|recipe| alloy(&recipe.id, &recipe.json))
            .collect();
        alloys.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            charges: charges
                .iter()
                .filter_map(|recipe| charge(&recipe.json))
                .collect(),
            alloys,
        }
    }

    pub fn charge(&self, host: &dyn Host, stack: &ItemStack) -> Option<&Charge> {
        self.charges
            .iter()
            .find(|charge| charge.need.test(host, stack))
    }
}

/// An item that fits, to name it to players.
pub fn example(host: &dyn Host, need: &Ingredient) -> Option<ItemStack> {
    let id = Identifier::parse(need.order.first()?).ok()?;
    Some(ItemStack::of(host.item_key(&id)?))
}
