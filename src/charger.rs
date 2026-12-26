//! Chargers, which also energize copper, and unchargers.
use mod_api::{ClientHost, DrawContext, ItemStack, MenuButtonEvent, ServerHost};

use crate::accept::What;
use crate::modules::Kind::{self, Capacity, Ejector, Pulling};
use crate::recipes::{CHARGER, Side, book};
use crate::works::{Job, Look, METER, Role, Shift, Slot, Works, sheet, slot, wide};
use crate::{energy, gui, panel, rules};

const MODULES: &[Kind] = &[Capacity, Ejector, Pulling];

const fn cell(x: f32) -> Slot {
    slot(x, 35.0, Role::Holds(What::Cell))
}
const fn charge(x: f32) -> Slot {
    slot(x, 35.0, Role::Holds(What::Charge))
}

const CHARGE: Works = Works {
    name: CHARGER,
    sheet: sheet("charger"),
    capacity: 8_192,
    into: 512,
    out: 0,
    slots: &[charge(80.0)],
    tanks: &[],
    modules: MODULES,
    job: &Charges(true),
};
const DRAIN: Works = Works {
    name: "uncharger",
    sheet: sheet("uncharger"),
    into: 0,
    out: 512,
    slots: &[cell(80.0)],
    job: &Charges(false),
    ..CHARGE
};

/// The numbers of the elite ones are not in the documents.
pub static CHARGERS: [Works; 6] = [
    CHARGE,
    Works {
        name: "advanced_charger",
        sheet: sheet("advanced_charger"),
        capacity: 3 * 65_536,
        into: 3 * 8_192,
        slots: &[charge(41.0), charge(89.0), charge(137.0)],
        ..CHARGE
    },
    Works {
        name: "elite_charger",
        sheet: wide("elite_charger"),
        capacity: 7 * 524_288,
        into: 7 * 131_072,
        slots: &[
            charge(35.0),
            charge(59.0),
            charge(83.0),
            charge(107.0),
            charge(131.0),
            charge(155.0),
            charge(179.0),
        ],
        ..CHARGE
    },
    DRAIN,
    Works {
        name: "advanced_uncharger",
        sheet: sheet("advanced_uncharger"),
        capacity: 3 * 65_536,
        out: 3 * 8_192,
        slots: &[cell(41.0), cell(89.0), cell(137.0)],
        ..DRAIN
    },
    Works {
        name: "elite_uncharger",
        sheet: wide("elite_uncharger"),
        capacity: 7 * 524_288,
        out: 7 * 131_072,
        slots: &[
            cell(35.0),
            cell(59.0),
            cell(83.0),
            cell(107.0),
            cell(131.0),
            cell(155.0),
            cell(179.0),
        ],
        ..DRAIN
    },
];

/// Whether it fills or empties the items in it.
struct Charges(bool);

fn progress(slot: usize) -> String {
    if slot == 0 {
        "recipe.progress".into()
    } else {
        format!("recipe.progress.{slot}")
    }
}

impl Charges {
    /// Works on one item: how much energy it still wants, or still has.
    fn serve(&self, shift: &mut Shift<'_>, at: usize) -> i32 {
        let key = progress(at);
        let Some(stack) = shift.items[at].clone() else {
            shift.set(&key, 0);
            return 0;
        };
        let count = shift.works.slots.len() as i32;
        let rate = if self.0 { shift.into } else { shift.out } / count;
        if energy::is_cell(&*shift.host, &stack) {
            shift.set(&key, 0);
            let room = if self.0 {
                shift.energy
            } else {
                shift.capacity - shift.energy
            };
            let most = if shift.on { room.min(rate) } else { 0 };
            let moved = energy::exchange(shift.host, &stack, most, self.0);
            if let Some((stack, moved)) = moved {
                shift.energy += if self.0 { -moved } else { moved };
                shift.put(at, Some(stack));
            }
            let stack = shift.items[at].clone().unwrap_or(stack);
            let level = energy::level_of(shift.host, &stack);
            return level.map_or(0, |(has, full)| if self.0 { full - has } else { has });
        }
        let book = book(&*shift.host, Side::Server);
        let found = if self.0 {
            book.find(
                &*shift.host,
                CHARGER,
                std::slice::from_ref(&shift.items[at]),
            )
        } else {
            None
        };
        let Some((_, charge)) = found else {
            shift.set(&key, 0);
            return 0;
        };
        // A stack put there by other means is done as one, at the price of all of it.
        let price = charge.energy.saturating_mul(stack.count() as i32);
        let done = shift.number(&key);
        let most = if shift.on { shift.energy.min(rate) } else { 0 };
        let paid = most.min(price - done).max(0);
        shift.energy -= paid;
        if done + paid >= price {
            let mut made = charge.made[0].stack.clone();
            let _ = made.set_count(made.count() * stack.count());
            shift.put(at, Some(made));
            shift.set(&key, 0);
            return 0;
        }
        shift.set(&key, done + paid);
        price - done - paid
    }
}

impl Job for Charges {
    fn list(&self) -> Option<&'static str> {
        self.0.then_some(CHARGER)
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        for at in 0..shift.works.slots.len() {
            let left = self.serve(shift, at);
            shift.show.push(left);
        }
        shift.push();
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        if self.0 {
            let places = &look.places()[..1];
            panel::draw(
                host,
                draw,
                look.origin,
                look.works.sheet.size,
                CHARGER,
                places,
            );
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        if gui::over(at, METER, gui::METER) {
            let left = look
                .show
                .iter()
                .fold(0_i32, |sum, left| sum.saturating_add(*left));
            if left > 0 {
                let name = if self.0 { "charger" } else { "uncharger" };
                let key = format!("{name}.item_energy_left.txt");
                return vec![gui::tip(host, &key, &[&rules::fe(left)])];
            }
        }
        if self.0 {
            panel::tooltip(host, look.works.sheet.size, CHARGER, at)
        } else {
            Vec::new()
        }
    }

    fn click(
        &self,
        host: &dyn ClientHost,
        look: &Look<'_>,
        at: [f32; 2],
        right: bool,
    ) -> Option<i32> {
        if !self.0 {
            return None;
        }
        panel::click(host, look.works.sheet.size, CHARGER, at, right)
    }

    fn button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
        _: &'static Works,
    ) {
        if self.0 {
            panel::lay_out(host, event, CHARGER, 1, 1);
        }
    }

    fn is_done(&self, host: &mut dyn ServerHost, stack: &ItemStack) -> bool {
        if energy::is_cell(&*host, stack) {
            let level = energy::level_of(host, stack);
            return level.is_some_and(|(has, full)| if self.0 { has >= full } else { has <= 0 });
        }
        !self.0 || !book(&*host, Side::Server).takes(&*host, CHARGER, 0, stack)
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        let keys: &[_] = if self.0 {
            &[
                "chargers.txt.shift.1",
                "chargers.txt.shift.2.1",
                "chargers.txt.shift.2.2",
            ]
        } else {
            &[]
        };
        keys.iter().map(|&key| (key, String::new())).collect()
    }
}
