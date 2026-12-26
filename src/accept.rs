//! Which items hoppers may put in a machine. The game asks without giving a way to look the item up,
//! so an item nobody asked about yet is refused once and looked up in the next tick.
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use mod_api::{Host, ItemKey, ItemStack};

use crate::recipes::{self, Side};
use crate::{alloy, energy};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Fuel,
    /// Goes in the charger: it holds energy, or a recipe makes something of it.
    Charge,
    /// Holds energy.
    Cell,
    /// An ingredient of the alloy furnace.
    Alloy,
}

pub fn takes(host: &dyn Host, side: Side, what: What, stack: &ItemStack) -> bool {
    match what {
        What::Fuel => host
            .item_burn_time(stack.item())
            .is_some_and(|ticks| ticks > 0),
        What::Cell => energy::is_cell(host, stack),
        What::Charge => {
            energy::is_cell(host, stack) || recipes::book(host, side).charge(host, stack).is_some()
        }
        What::Alloy => alloy::is_ingredient(host, side, stack),
    }
}

type Answers = HashMap<(What, ItemKey), Option<bool>>;
static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

fn with<T>(change: impl FnOnce(&mut Answers) -> T) -> T {
    let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    change(answers.get_or_insert_default())
}

pub fn ask(what: What, stack: &ItemStack) -> bool {
    with(|answers| *answers.entry((what, stack.item())).or_insert(None)) == Some(true)
}

pub fn answer(host: &dyn Host) {
    let open: Vec<_> = with(|answers| {
        let open = answers.iter().filter(|(_, answer)| answer.is_none());
        open.map(|(&asked, _)| asked).collect()
    });
    for (what, item) in open {
        let answer = takes(host, Side::Server, what, &ItemStack::of(item));
        with(|answers| answers.insert((what, item), Some(answer)));
    }
}

pub fn clear() {
    with(HashMap::clear);
}
