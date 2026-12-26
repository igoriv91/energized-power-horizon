//! The machines that work recipes for energy, on what `works` gives them all.
use std::sync::{Mutex, PoisonError};

use mod_api::{
    ClientHost, DrawContext, Host, ItemStack, MenuButtonEvent, RandomSource as _, ServerHost,
};

use crate::accept::What;
use crate::modules::Kind::{
    self, Capacity, Efficiency, Ejector, Energizing, Furnace, Pulling, Speed, Xp,
};
use crate::nbt::{self, Compound, Tag};
use crate::recipes::{self, Book, Made, Recipe, Side, book};
use crate::works::{
    FIRST_BUTTON, Job, Look, Role, Sheet, Shift, Slot, Tank, Works, sheet, slot, wide,
};
use crate::{fill, growth, gui, panel, rules};

pub const FURNACE: &str = "powered_furnace";
const PRESS: &str = "metal_press";
/// What a filtration plant cleans, and an advanced crusher soils, in one go.
pub const FILTERED: i32 = 100;
const SOILED: i32 = 10;
pub const LIQUID_XP: &str = "energizedpower:liquid_xp";
/// Of liquid experience, for one point. Not in the documents.
pub const XP_POINT: i32 = 20;
const EARNED: &str = "experience";
const CHOSEN: &str = "recipe.chosen";
const EMPTIES: &str = "mode";

/// One place in a machine where recipes are worked: which slots it takes from and gives to.
struct Lane {
    takes: &'static [usize],
    gives: &'static [usize],
    gauge: gui::Gauge,
}

const fn lane(takes: &'static [usize], gives: &'static [usize], gauge: gui::Gauge) -> Lane {
    Lane {
        takes,
        gives,
        gauge,
    }
}

/// How the recipe is found.
#[derive(Clone, Copy, PartialEq)]
enum Find {
    /// By the items.
    Items,
    /// The player picks one; its picture is shown here.
    Picked([f32; 2]),
    /// By the items, among those that fill or those that empty.
    Transposer,
    /// By the items, in the furnace the module says.
    Smelting,
}

struct Mill {
    book: &'static str,
    /// In a tick of work, unless the recipe says what it costs.
    price: i32,
    /// How long its recipes take, or 0 when they say it.
    ticks: i32,
    /// By how much it shortens what recipes say.
    haste: f64,
    find: Find,
    /// Slots of tools that wear by one.
    tools: &'static [usize],
    /// Whether it turns this much water into dirty water.
    soils: bool,
    lanes: &'static [Lane],
}

const MILL: Mill = Mill {
    book: "",
    price: 8,
    ticks: 100,
    haste: 1.0,
    find: Find::Items,
    tools: &[],
    soils: false,
    lanes: &[],
};

const BASIC: Works = Works {
    name: "",
    sheet: sheet(""),
    capacity: 2_048,
    into: 128,
    out: 0,
    slots: &[],
    tanks: &[],
    modules: &[Speed, Efficiency, Capacity, Ejector, Pulling],
    job: &MILL,
};

const fn takes(x: f32, y: f32, name: &'static str) -> Slot {
    slot(x, y, Role::Takes(What::Input(name, 0)))
}
const fn gives(x: f32, y: f32) -> Slot {
    slot(x, y, Role::Gives)
}
const fn smelts(x: f32, y: f32) -> Slot {
    slot(x, y, Role::Takes(What::Smelts))
}

pub const fn tank(
    x: f32,
    buckets: i32,
    takes: bool,
    gives: bool,
    only: &'static [&'static str],
) -> Tank {
    Tank {
        at: [x, 17.0],
        size: crate::gui::METER,
        room: buckets * 1_000,
        takes,
        gives,
        only,
    }
}

/// Off the screen: the furnaces' experience has no place on it.
const XP_TANK: &[Tank] = &[tank(-1_000.0, 8, false, true, &[LIQUID_XP])];
const FURNACE_MODULES: &[Kind] = &[Speed, Efficiency, Capacity, Furnace, Ejector, Pulling, Xp];
const NO_PULL: &[Kind] = &[Speed, Efficiency, Capacity, Ejector];
const NO_EJECT: &[Kind] = &[Speed, Efficiency, Capacity, Pulling];

const ARROW: gui::Gauge = gui::Gauge::Arrow([80.0, 34.0]);
const fn down(x: f32) -> gui::Gauge {
    gui::Gauge::Down([x, 34.0])
}

pub static MACHINES: [Works; 24] = [
    Works {
        name: "crusher",
        sheet: sheet("crusher"),
        slots: &[takes(48.0, 35.0, "crusher"), gives(124.0, 35.0)],
        job: &Mill {
            book: "crusher",
            lanes: &[lane(&[0], &[1], ARROW)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "pulverizer",
        sheet: sheet("pulverizer"),
        slots: &[
            takes(43.0, 35.0, "pulverizer"),
            gives(107.0, 35.0),
            gives(134.0, 35.0),
        ],
        job: &Mill {
            book: "pulverizer",
            lanes: &[lane(&[0], &[1, 2], gui::Gauge::Arrow([68.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "sawmill",
        sheet: sheet("sawmill"),
        slots: &[
            takes(43.0, 35.0, "sawmill"),
            gives(107.0, 35.0),
            gives(134.0, 35.0),
        ],
        job: &Mill {
            book: "sawmill",
            lanes: &[lane(&[0], &[1, 2], gui::Gauge::Arrow([68.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "compressor",
        sheet: sheet("compressor"),
        into: 256,
        slots: &[takes(48.0, 35.0, "compressor"), gives(124.0, 35.0)],
        job: &Mill {
            book: "compressor",
            price: 16,
            lanes: &[lane(&[0], &[1], gui::Gauge::Wedge([80.0, 31.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: PRESS,
        sheet: sheet(PRESS),
        into: 256,
        slots: &[
            takes(48.0, 35.0, PRESS),
            slot(84.0, 23.0, Role::Tool(What::Input(PRESS, 1))),
            gives(124.0, 35.0),
        ],
        job: &Mill {
            book: PRESS,
            price: 16,
            ticks: 250,
            lanes: &[lane(&[0, 1], &[2], gui::Gauge::HalfArrow([80.0, 42.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: FURNACE,
        sheet: sheet(FURNACE),
        slots: &[smelts(48.0, 35.0), gives(124.0, 35.0)],
        tanks: XP_TANK,
        modules: FURNACE_MODULES,
        job: &Mill {
            book: FURNACE,
            price: 2,
            ticks: 0,
            haste: 2.0,
            find: Find::Smelting,
            lanes: &[lane(&[0], &[1], ARROW)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "advanced_powered_furnace",
        sheet: sheet("advanced_powered_furnace"),
        capacity: 16_384,
        into: 1_024,
        slots: &[
            smelts(44.0, 17.0),
            smelts(80.0, 17.0),
            smelts(116.0, 17.0),
            gives(44.0, 53.0),
            gives(80.0, 53.0),
            gives(116.0, 53.0),
        ],
        tanks: XP_TANK,
        modules: FURNACE_MODULES,
        job: &Mill {
            book: FURNACE,
            price: 256,
            ticks: 0,
            haste: 6.0,
            find: Find::Smelting,
            lanes: &[
                lane(&[0], &[3], down(46.0)),
                lane(&[1], &[4], down(82.0)),
                lane(&[2], &[5], down(118.0)),
            ],
            ..MILL
        },
        ..BASIC
    },
    // Its numbers are not in the documents.
    Works {
        name: "elite_powered_furnace",
        sheet: wide("elite_powered_furnace"),
        capacity: 131_072,
        into: 16_384,
        slots: &[
            smelts(35.0, 17.0),
            smelts(59.0, 17.0),
            smelts(83.0, 17.0),
            smelts(107.0, 17.0),
            smelts(131.0, 17.0),
            smelts(155.0, 17.0),
            smelts(179.0, 17.0),
            gives(35.0, 53.0),
            gives(59.0, 53.0),
            gives(83.0, 53.0),
            gives(107.0, 53.0),
            gives(131.0, 53.0),
            gives(155.0, 53.0),
            gives(179.0, 53.0),
        ],
        tanks: XP_TANK,
        modules: FURNACE_MODULES,
        job: &Mill {
            book: FURNACE,
            price: 2_048,
            ticks: 0,
            haste: 20.0,
            find: Find::Smelting,
            lanes: &[
                lane(&[0], &[7], down(37.0)),
                lane(&[1], &[8], down(61.0)),
                lane(&[2], &[9], down(85.0)),
                lane(&[3], &[10], down(109.0)),
                lane(&[4], &[11], down(133.0)),
                lane(&[5], &[12], down(157.0)),
                lane(&[6], &[13], down(181.0)),
            ],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "assembling_machine",
        sheet: Sheet {
            name: "assembling_machine",
            size: [176.0, 170.0],
            inventory: [8.0, 88.0],
        },
        capacity: 8_192,
        into: 512,
        slots: &[
            takes(62.0, 19.0, "assembling_machine"),
            takes(44.0, 37.0, "assembling_machine"),
            takes(80.0, 37.0, "assembling_machine"),
            takes(62.0, 55.0, "assembling_machine"),
            gives(134.0, 37.0),
        ],
        job: &Mill {
            book: "assembling_machine",
            price: 256,
            ticks: 200,
            lanes: &[lane(&[0, 1, 2, 3], &[4], gui::Gauge::Dark([100.0, 36.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "induction_smelter",
        sheet: sheet("induction_smelter"),
        capacity: 8_192,
        into: 256,
        slots: &[
            takes(36.0, 37.0, "alloy_furnace"),
            takes(57.0, 34.0, "alloy_furnace"),
            takes(78.0, 37.0, "alloy_furnace"),
            gives(141.0, 25.0),
            gives(141.0, 49.0),
        ],
        job: &Mill {
            book: "alloy_furnace",
            price: 64,
            ticks: 0,
            haste: 2.0,
            lanes: &[lane(&[0, 1, 2], &[3, 4], gui::Gauge::Arrow([104.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "energizer",
        sheet: sheet("energizer"),
        capacity: 65_536,
        into: 16_384,
        slots: &[takes(48.0, 35.0, "energizer"), gives(124.0, 35.0)],
        modules: &[Capacity, Ejector, Pulling, Energizing],
        job: &Mill {
            book: "energizer",
            lanes: &[lane(&[0], &[1], gui::Gauge::Wheel)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "crystal_growth_chamber",
        sheet: sheet("crystal_growth_chamber"),
        capacity: 32_768,
        into: 2_048,
        slots: &[
            takes(48.0, 35.0, "crystal_growth_chamber"),
            gives(124.0, 35.0),
        ],
        modules: &[
            Speed, Speed, Efficiency, Efficiency, Capacity, Capacity, Ejector, Pulling,
        ],
        job: &Mill {
            book: "crystal_growth_chamber",
            price: 1_024,
            ticks: 0,
            lanes: &[lane(&[0], &[1], ARROW)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "auto_press_mold_maker",
        sheet: sheet("auto_press_mold_maker"),
        slots: &[
            takes(39.0, 44.0, "press_mold_maker"),
            slot(57.0, 44.0, Role::Tool(What::Tag("minecraft:shovels"))),
            gives(124.0, 44.0),
        ],
        job: &Mill {
            book: "press_mold_maker",
            find: Find::Picked([80.0, 17.0]),
            tools: &[1],
            lanes: &[lane(&[0], &[2], gui::Gauge::Arrow([84.0, 43.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "auto_stonecutter",
        sheet: sheet("auto_stonecutter"),
        slots: &[
            takes(39.0, 44.0, recipes::CUTTER),
            slot(57.0, 44.0, Role::Tool(What::Tag("minecraft:pickaxes"))),
            gives(124.0, 44.0),
        ],
        job: &Mill {
            book: recipes::CUTTER,
            find: Find::Picked([80.0, 17.0]),
            tools: &[1],
            lanes: &[lane(&[0], &[2], gui::Gauge::Arrow([84.0, 43.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "advanced_crusher",
        sheet: sheet("advanced_crusher"),
        capacity: 4_096,
        into: 256,
        slots: &[takes(66.0, 35.0, "crusher"), gives(126.0, 35.0)],
        tanks: &[
            tank(44.0, 8, true, false, &[recipes::WATER]),
            tank(152.0, 8, false, true, &[recipes::DIRTY]),
        ],
        job: &Mill {
            book: "crusher",
            price: 32,
            ticks: 25,
            soils: true,
            lanes: &[lane(&[0], &[1], gui::Gauge::Arrow([90.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: recipes::FINE,
        sheet: sheet(recipes::FINE),
        capacity: 4_096,
        into: 256,
        slots: &[
            takes(66.0, 35.0, recipes::FINE),
            gives(126.0, 25.0),
            gives(126.0, 49.0),
        ],
        tanks: &[
            tank(44.0, 8, true, false, &[recipes::WATER]),
            tank(152.0, 8, false, true, &[recipes::DIRTY]),
        ],
        job: &Mill {
            book: recipes::FINE,
            price: 32,
            ticks: 25,
            soils: true,
            lanes: &[lane(&[0], &[1, 2], gui::Gauge::Arrow([90.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: recipes::FREEZER,
        sheet: sheet(recipes::FREEZER),
        capacity: 4_096,
        into: 256,
        slots: &[gives(134.0, 44.0)],
        tanks: &[tank(44.0, 8, true, false, &[recipes::WATER])],
        modules: NO_PULL,
        job: &Mill {
            book: recipes::FREEZER,
            price: 128,
            ticks: 25,
            find: Find::Picked([89.0, 17.0]),
            lanes: &[lane(&[], &[0], gui::Gauge::Arrow([83.0, 43.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "stone_liquefier",
        sheet: sheet("stone_liquefier"),
        capacity: 4_096,
        into: 256,
        slots: &[takes(80.0, 35.0, "stone_liquefier")],
        tanks: &[tank(152.0, 8, false, true, &[])],
        modules: NO_EJECT,
        job: &Mill {
            book: "stone_liquefier",
            price: 128,
            ticks: 50,
            lanes: &[lane(&[0], &[], gui::Gauge::Arrow([112.0, 34.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: recipes::SOLIDIFIER,
        sheet: sheet(recipes::SOLIDIFIER),
        capacity: 4_096,
        into: 256,
        slots: &[gives(98.0, 44.0)],
        tanks: &[
            tank(44.0, 8, true, false, &[recipes::WATER]),
            tank(152.0, 8, true, false, &["minecraft:lava"]),
        ],
        modules: NO_PULL,
        job: &Mill {
            book: recipes::SOLIDIFIER,
            price: 128,
            ticks: 25,
            find: Find::Picked([98.0, 17.0]),
            lanes: &[lane(&[], &[0], gui::Gauge::Drops)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: "fluid_transposer",
        sheet: sheet("fluid_transposer"),
        capacity: 4_096,
        into: 256,
        slots: &[takes(80.0, 17.0, "fluid_transposer"), gives(80.0, 49.0)],
        tanks: &[tank(152.0, 8, true, true, &[])],
        job: &Mill {
            book: "fluid_transposer",
            price: 128,
            ticks: 200,
            find: Find::Transposer,
            lanes: &[lane(&[0], &[1], gui::Gauge::Square([114.0, 19.0]))],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: recipes::FILTRATION,
        sheet: sheet(recipes::FILTRATION),
        capacity: 4_096,
        into: 256,
        slots: &[
            slot(
                62.0,
                44.0,
                Role::Tool(What::Is("energizedpower:charcoal_filter")),
            ),
            slot(
                134.0,
                44.0,
                Role::Tool(What::Is("energizedpower:charcoal_filter")),
            ),
            gives(89.0, 44.0),
            gives(107.0, 44.0),
        ],
        tanks: &[
            tank(44.0, 8, true, false, &[recipes::DIRTY]),
            tank(152.0, 8, false, true, &[recipes::WATER]),
        ],
        job: &Mill {
            book: recipes::FILTRATION,
            price: 128,
            ticks: 1_000,
            find: Find::Picked([98.0, 17.0]),
            tools: &[0, 1],
            lanes: &[lane(&[], &[2, 3], gui::Gauge::Bars)],
            ..MILL
        },
        ..BASIC
    },
    Works {
        name: growth::NAME,
        sheet: sheet(growth::NAME),
        capacity: 4_096,
        into: 256,
        slots: &[
            takes(80.0, 26.0, growth::NAME),
            slot(80.0, 44.0, Role::One(What::Input(growth::SOIL, 0))),
            takes(62.0, 35.0, recipes::FERTILIZER),
            gives(134.0, 26.0),
            gives(152.0, 26.0),
            gives(134.0, 44.0),
            gives(152.0, 44.0),
        ],
        tanks: &[tank(44.0, 8, true, false, &[])],
        job: &growth::Chamber,
        ..BASIC
    },
    Works {
        name: "fluid_filler",
        sheet: sheet("fluid_filler"),
        slots: &[slot(80.0, 35.0, Role::Holds(What::Vessel))],
        tanks: &[tank(152.0, 8, true, false, &[])],
        modules: &[Efficiency, Capacity, Ejector, Pulling],
        job: &crate::fluids::Vessels { fills: true },
        ..BASIC
    },
    Works {
        name: "fluid_drainer",
        sheet: sheet("fluid_drainer"),
        slots: &[slot(80.0, 35.0, Role::Holds(What::Vessel))],
        tanks: &[tank(152.0, 8, false, true, &[])],
        modules: &[Efficiency, Capacity, Ejector, Pulling],
        job: &crate::fluids::Vessels { fills: false },
        ..BASIC
    },
];

/// Every block that stands on `works`.
pub fn all() -> impl Iterator<Item = &'static Works> {
    MACHINES
        .iter()
        .chain(&crate::charger::CHARGERS)
        .chain(&crate::generator::GENERATORS)
        .chain(&crate::pump::PUMPS)
        .chain(&crate::xp::STORAGES)
        .chain(&crate::devices::DEVICES)
        .chain(&crate::crafter::CRAFTERS)
        .chain(&crate::carts::STATIONS)
        .chain(&crate::teleport::TELEPORTERS)
}

/// How long the machine's recipes take, when they don't say it themselves.
pub fn ticks(book: &str) -> i32 {
    match book {
        PRESS => 250,
        "assembling_machine" => 200,
        "advanced_pulverizer" | "fluid_freezer" | "stone_solidifier" => 25,
        "stone_liquefier" => 50,
        "fluid_transposer" => 200,
        "filtration_plant" => 1_000,
        "crusher" | "pulverizer" | "sawmill" | "compressor" | "energizer" | "press_mold_maker"
        | "auto_stonecutter" => 100,
        _ => 0,
    }
}

/// Whether the results fit, at their most.
pub fn has_room(host: &dyn Host, slots: &[Option<ItemStack>], made: &[Made]) -> bool {
    let mut both = slots.iter().zip(made);
    slots.len() >= made.len()
        && both.all(|(slot, made)| {
            let mut most = made.stack.clone();
            most.set_count(made.most()).is_ok() && fill::combines(host, slot.as_ref(), &most)
        })
}

/// Wears a tool by one. It is gone when it breaks.
pub fn worn(host: &dyn Host, tool: Option<ItemStack>) -> Option<ItemStack> {
    let mut tool = tool?;
    let worn = tool.damage() + 1;
    let most = host.max_damage(tool.item()).unwrap_or(0);
    (worn < most).then(|| {
        tool.set_damage(worn);
        tool
    })
}

/// How many of a result come out this time.
pub fn rolled(shift: &mut Shift<'_>, made: &Made) -> Option<ItemStack> {
    let count = match made.chances.len() {
        0 => made.stack.count(),
        _ => {
            let level = shift.level;
            let rolled = level.with_random(shift.host, |random| {
                rules::roll(&made.chances, || random.next_double())
            });
            rolled.unwrap_or(0)
        }
    };
    let mut stack = made.stack.clone();
    (count > 0 && stack.set_count(count).is_ok()).then_some(stack)
}

/// For items that lie in any order: which slot gives how many, when they are just what is asked for.
fn paired(host: &dyn Host, recipe: &Recipe, items: &[Option<ItemStack>]) -> Option<Vec<u32>> {
    let there: Vec<usize> = (0..items.len()).filter(|&at| items[at].is_some()).collect();
    let fits = |thing: usize, need: usize| {
        let take = &recipe.takes[need];
        items[there[thing]]
            .as_ref()
            .is_some_and(|stack| stack.count() >= take.count && take.need.test(host, stack))
    };
    let pairs = rules::pairs(there.len(), recipe.takes.len(), &fits)?;
    let mut costs = vec![0; items.len()];
    for (slot, need) in there.into_iter().zip(pairs) {
        costs[slot] = recipe.takes[need].count;
    }
    Some(costs)
}

/// What each slot of a lane gives for the recipe, or none when something is missing.
fn costs(
    host: &dyn Host,
    book: &str,
    recipe: &Recipe,
    items: &[Option<ItemStack>],
) -> Option<Vec<u32>> {
    if recipes::loose(book).is_some() {
        return paired(host, recipe, items);
    }
    let mut costs = vec![0; items.len()];
    for take in &recipe.takes {
        let stack = items.get(take.slot)?.as_ref()?;
        if stack.count() < take.count || !take.need.test(host, stack) {
            return None;
        }
        costs[take.slot] = if take.kept { 0 } else { take.count };
    }
    Some(costs)
}

/// The recipe of a machine whose items lie in any order, remembered by what lies there.
type Paired = (
    &'static str,
    Vec<Option<(mod_api::ItemKey, u32)>>,
    u32,
    Option<usize>,
);
static PAIRED: Mutex<Vec<Paired>> = Mutex::new(Vec::new());

pub fn clear() {
    PAIRED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

fn find_paired(
    host: &dyn Host,
    book: &Book,
    name: &'static str,
    items: &[Option<ItemStack>],
) -> Option<usize> {
    if items.iter().all(Option::is_none) {
        return None;
    }
    let key: Vec<_> = items
        .iter()
        .map(|item| item.as_ref().map(|at| (at.item(), at.count())))
        .collect();
    let kept = || PAIRED.lock().unwrap_or_else(PoisonError::into_inner);
    let edition = recipes::edition();
    let known = kept()
        .iter()
        .find(|known| known.0 == name && known.1 == key && known.2 == edition)
        .map(|known| known.3);
    if let Some(known) = known {
        return known;
    }
    let nth = book
        .of(name)
        .iter()
        .position(|recipe| paired(host, recipe, items).is_some());
    let mut kept = kept();
    if kept.len() >= 64 {
        kept.remove(0);
    }
    kept.push((name, key, edition, nth));
    nth
}

fn key(name: &str, lane: usize) -> String {
    if lane == 0 {
        format!("recipe.{name}")
    } else {
        format!("recipe.{name}.{lane}")
    }
}

impl Mill {
    /// The recipes to look in: a module makes a furnace of another kind.
    fn book(&self, furnace: usize) -> &'static str {
        if self.find == Find::Smelting {
            recipes::FURNACE[furnace.min(2)].0
        } else {
            self.book
        }
    }

    fn choose(
        &self,
        shift: &Shift<'_>,
        book: &Book,
        name: &'static str,
        items: &[Option<ItemStack>],
    ) -> Option<usize> {
        let host = &*shift.host;
        match self.find {
            Find::Picked(_) => {
                let chosen = nbt::text(shift.nbt, CHOSEN)?;
                book.of(name).iter().position(|recipe| recipe.id == chosen)
            }
            Find::Transposer => {
                let empties = shift.number(EMPTIES) != 0;
                let stack = items[0].as_ref()?;
                book.of(name).iter().position(|recipe| {
                    recipe.drains.is_empty() == empties && recipe.takes[0].need.test(host, stack)
                })
            }
            _ if recipes::loose(name).is_some() => find_paired(host, book, name, items),
            _ => book.find(host, name, items).map(|(nth, _)| nth),
        }
    }

    fn work(&self, shift: &mut Shift<'_>, nth: usize, lane: &Lane) -> bool {
        let [progress_key, number_key] = [key("progress", nth), key("number", nth)];
        let name = self.book(shift.effects.furnace);
        let book = book(&*shift.host, Side::Server);
        let items: Vec<_> = lane
            .takes
            .iter()
            .map(|&at| shift.items[at].clone())
            .collect();
        let found = self.choose(shift, &book, name, &items);
        let found = found.and_then(|nth| {
            let recipe = &book.of(name)[nth];
            let costs = costs(&*shift.host, name, recipe, &items)?;
            let room: Vec<_> = lane
                .gives
                .iter()
                .map(|&at| shift.items[at].clone())
                .collect();
            let tools = self.tools.iter().all(|&at| shift.items[at].is_some());
            let water = !self.soils
                || shift.holds(0, recipes::WATER, SOILED)
                    && shift.has_room(1, recipes::DIRTY, SOILED);
            let fits = tools
                && water
                && has_room(&*shift.host, &room, &recipe.made)
                && recipe
                    .drains
                    .iter()
                    .all(|(tank, name, amount)| shift.holds(*tank, name, *amount))
                && recipe
                    .pours
                    .iter()
                    .all(|(tank, name, amount)| shift.has_room(*tank, name, *amount));
            fits.then_some((nth, recipe, costs))
        });
        let Some((which, recipe, costs)) = found else {
            shift.set(&progress_key, 0);
            shift.set(&number_key, 0);
            shift.show.extend([0, 0, 0]);
            return false;
        };
        let base = if self.ticks > 0 {
            self.ticks
        } else {
            recipe.ticks
        };
        let ticks = shift
            .effects
            .ticks((f64::from(base) / self.haste).ceil() as i32);
        let price = if recipe.energy > 0 {
            // The whole costs the same however fast it goes.
            (recipe.energy + ticks - 1) / ticks
        } else {
            shift.effects.price(self.price)
        };
        // The furnaces share their number with the kind of furnace.
        let this = which as i32 + 1 + 100_000 * shift.effects.furnace as i32;
        let mut progress = if shift.number(&number_key) == this {
            shift.number(&progress_key)
        } else {
            0
        };
        shift.set(&number_key, this);
        // Without energy the work waits.
        let works = shift.on && shift.pay(price);
        progress += i32::from(works);
        if progress >= ticks {
            progress = 0;
            for (&at, &count) in lane.takes.iter().zip(&costs) {
                if count > 0 {
                    let left = shift.items[at]
                        .take()
                        .and_then(|stack| stack.split(count).remainder);
                    shift.put(at, left);
                }
            }
            for take in recipe.takes.iter().filter(|take| take.kept) {
                self.wear(shift, lane.takes[take.slot]);
            }
            for &at in self.tools {
                self.wear(shift, at);
            }
            for (made, &at) in recipe.made.iter().zip(lane.gives) {
                if let Some(stack) = rolled(shift, made) {
                    let mut slot = shift.items[at].take();
                    fill::put(&mut slot, stack);
                    shift.put(at, slot);
                }
            }
            for (tank, _, amount) in &recipe.drains {
                shift.drain(*tank, *amount);
            }
            for (tank, name, amount) in &recipe.pours {
                shift.pour(*tank, name, *amount);
            }
            if self.soils {
                shift.drain(0, SOILED);
                shift.pour(1, recipes::DIRTY, SOILED);
            }
            if self.find == Find::Smelting && shift.effects.xp > 0.0 {
                let earned = f64::from(recipe.experience) * shift.effects.xp * f64::from(XP_POINT);
                let all = shift.number(EARNED).saturating_add(earned as i32);
                shift.pour(0, LIQUID_XP, all / 1_000);
                shift.set(EARNED, all % 1_000);
            }
        }
        shift.set(&progress_key, progress);
        shift.show.extend([progress, ticks, price]);
        works
    }

    fn wear(&self, shift: &mut Shift<'_>, at: usize) {
        let tool = shift.items[at].take();
        let tool = worn(&*shift.host, tool);
        shift.put(at, tool);
    }

    /// Which recipe a button of the list, or an arrow, picks after `now`.
    fn pick(
        &self,
        host: &dyn Host,
        book: &Book,
        now: Option<&str>,
        input: Option<&ItemStack>,
        forward: bool,
    ) -> Option<String> {
        let recipes = book.of(self.book);
        let fits = |recipe: &&Recipe| match (recipe.takes.first(), input) {
            (Some(take), Some(stack)) => take.need.test(host, stack),
            _ => true,
        };
        let list: Vec<_> = recipes.iter().filter(fits).collect();
        let at = list
            .iter()
            .position(|recipe| Some(recipe.id.as_str()) == now);
        let next = match (at, forward) {
            (None, _) => 0,
            (Some(at), true) => (at + 1) % list.len(),
            (Some(at), false) => (at + list.len() - 1) % list.len(),
        };
        Some(list.get(next)?.id.clone())
    }
}

const STEP: [f32; 2] = [11.0, 12.0];

/// The arrows at both sides of the picked recipe.
fn steps([x, y]: [f32; 2]) -> [[f32; 2]; 2] {
    [[x - 13.0, y + 2.0], [x + 18.0, y + 2.0]]
}

const MODE: [f32; 2] = [114.0, 47.0];

impl Job for Mill {
    fn list(&self) -> Option<&'static str> {
        Some(self.book)
    }

    fn lines(&self, works: &Works) -> Vec<(&'static str, String)> {
        let mut lines = Vec::new();
        if works.name != "energizer" {
            lines.push(("energy_consumption_per_tick.txt", rules::fe(self.price)));
        }
        if works.name == PRESS {
            lines.push(("metal_press.txt.shift.1", String::new()));
        } else if works.name == recipes::FILTRATION {
            lines.push(("filtration_plant.txt.shift.1", String::new()));
        }
        lines
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let mut works = false;
        for (nth, lane) in self.lanes.iter().enumerate() {
            works |= self.work(shift, nth, lane);
        }
        let more = match self.find {
            Find::Picked(_) => {
                let chosen = nbt::text(shift.nbt, CHOSEN);
                let book = book(&*shift.host, Side::Server);
                let nth = chosen
                    .and_then(|id| book.of(self.book).iter().position(|recipe| recipe.id == id));
                nth.map_or(0, |nth| nth as i32 + 1)
            }
            _ => shift.number(EMPTIES),
        };
        shift.show.push(more);
        shift.working(works);
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        for (nth, lane) in self.lanes.iter().enumerate() {
            let [now, full] = [0, 1].map(|at| look.number(nth * 3 + at));
            lane.gauge.draw(draw, look.origin, now, full);
        }
        let more = look.number(self.lanes.len() * 3);
        if let Find::Picked(at) = self.find {
            let book = book(host, Side::Client);
            let picked = usize::try_from(more - 1)
                .ok()
                .and_then(|nth| book.of(self.book).get(nth));
            if let Some(stack) = picked.and_then(Recipe::icon) {
                gui::item(draw, look.origin, stack, at);
            }
        }
        if self.find == Find::Transposer
            && let Some(stack) = gui::stack(
                host,
                ["minecraft:water_bucket", "minecraft:bucket"][usize::from(more != 0)],
            )
        {
            gui::item(draw, look.origin, &stack, [MODE[0] + 2.0, MODE[1] + 2.0]);
        }
        let places: Vec<_> = self.lanes[0]
            .takes
            .iter()
            .map(|&at| look.works.slots[at].at)
            .collect();
        panel::draw(
            host,
            draw,
            look.origin,
            look.works.sheet.size,
            self.book,
            &places,
        );
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        if gui::over(at, crate::works::METER, gui::METER) {
            let left: i64 = (0..self.lanes.len())
                .map(|nth| {
                    let [now, full, price] =
                        [0, 1, 2].map(|at| i64::from(look.number(nth * 3 + at)));
                    (full - now).max(0) * price
                })
                .sum();
            let left = i32::try_from(left).unwrap_or(i32::MAX);
            if left > 0 {
                let key = "recipe.energy_required_to_finish.txt";
                return vec![gui::tip(host, key, &[&rules::fe(left)])];
            }
            return Vec::new();
        }
        if let Find::Picked(place) = self.find {
            for (step, key) in steps(place).into_iter().zip(["prev", "next"]) {
                if gui::over(at, step, STEP) {
                    return vec![gui::tip(
                        host,
                        &format!("recipe.selector.{key}_recipe"),
                        &[],
                    )];
                }
            }
            if gui::over(at, place, [16.0; 2]) {
                let book = book(host, Side::Client);
                let nth = usize::try_from(look.number(self.lanes.len() * 3) - 1).ok();
                let picked = nth.and_then(|nth| book.of(self.book).get(nth));
                return picked.map_or(Vec::new(), |recipe| panel::describe(host, recipe));
            }
        }
        if self.find == Find::Transposer && gui::over(at, MODE, [20.0; 2]) {
            let name = ["filling", "emptying"][usize::from(look.number(self.lanes.len() * 3) != 0)];
            return vec![gui::tip(
                host,
                &format!("fluid_transposer.mode.{name}"),
                &[],
            )];
        }
        panel::tooltip(host, look.works.sheet.size, self.book, at)
    }

    fn click(
        &self,
        host: &dyn ClientHost,
        look: &Look<'_>,
        at: [f32; 2],
        right: bool,
    ) -> Option<i32> {
        if let Find::Picked(place) = self.find
            && let Some(nth) = steps(place)
                .into_iter()
                .position(|step| gui::over(at, step, STEP))
        {
            return Some(FIRST_BUTTON + nth as i32);
        }
        if self.find == Find::Transposer && gui::over(at, MODE, [20.0; 2]) {
            return Some(FIRST_BUTTON);
        }
        panel::click(host, look.works.sheet.size, self.book, at, right)
    }

    fn button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
        _: &'static Works,
    ) {
        let id = event.context.id;
        let book = book(host, Side::Server);
        if (FIRST_BUTTON..FIRST_BUTTON + 2).contains(&id) {
            if self.find == Find::Transposer {
                let now = nbt::int(&event.entity.nbt, EMPTIES);
                nbt::set(&mut event.entity.nbt, EMPTIES, i32::from(now == 0));
            } else if matches!(self.find, Find::Picked(_)) {
                let now = nbt::text(&event.entity.nbt, CHOSEN);
                let input = self.lanes[0]
                    .takes
                    .first()
                    .and_then(|&at| event.entity.items[at].as_ref());
                let next = self.pick(host, &book, now.as_deref(), input, id > FIRST_BUTTON);
                keep(&mut event.entity.nbt, next);
            }
            return;
        }
        let Some((nth, _)) = gui::button::filled(id) else {
            return;
        };
        let Some(recipe) = book.of(self.book).get(nth) else {
            return;
        };
        match self.find {
            Find::Picked(_) => keep(&mut event.entity.nbt, Some(recipe.id.clone())),
            Find::Transposer => {
                nbt::set(
                    &mut event.entity.nbt,
                    EMPTIES,
                    i32::from(recipe.drains.is_empty()),
                );
            }
            _ => {}
        }
        let takes = self.lanes[0].takes;
        if !takes.is_empty() {
            panel::lay_out(host, event, self.book, takes.len(), 64);
        }
    }
}

fn keep(nbt: &mut Compound, chosen: Option<String>) {
    if let Some(chosen) = chosen {
        nbt.insert(CHOSEN.into(), Tag::String(chosen.as_str().into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::tests::{host, some, take};

    #[test]
    fn results_wait_for_room_at_their_most() {
        let host = host();
        let made = |id: &str, count, chances: &[f64]| Made {
            stack: some(&host, id, count).unwrap(),
            chances: chances.to_vec(),
        };
        let dust = [made("coal", 1, &[1.0, 1.0, 0.25])];
        assert!(has_room(&host, &[some(&host, "coal", 61), None], &dust));
        assert!(!has_room(&host, &[some(&host, "coal", 62), None], &dust));
        let planks = [made("iron_ingot", 6, &[]), made("clay_ball", 3, &[])];
        assert!(has_room(&host, &[None, None], &planks));
        assert!(!has_room(&host, &[None, some(&host, "coal", 1)], &planks));
        assert!(!has_room(&host, &[None], &planks));
    }

    /// Writes what `tools/import_assets.py` needs to know of the menus.
    #[test]
    #[ignore]
    fn menus_for_the_importer() {
        let menus = all().map(|works| {
            let gives = (0..works.slots.len())
                .filter(|&at| matches!(works.slots[at].role, Role::Gives))
                .map(|at| at.to_string());
            let slots = (works.slots.len() + works.modules.len()).max(1);
            let gives = gives.collect::<Vec<_>>().join(", ");
            format!("  \"{}\": [{slots}, [{gives}]]", works.name)
        });
        let menus = menus.collect::<Vec<_>>().join(",\n");
        std::fs::write("tools/menus.json", format!("{{\n{menus}\n}}\n")).unwrap();
    }

    #[test]
    fn slots_and_menus_agree() {
        for works in all() {
            let path = format!("data/energizedpower/horizon/menu/{}.json", works.name);
            let menu = std::fs::read_to_string(&path).expect(works.name);
            let menu: mod_api::serde_json::Value = mod_api::serde_json::from_str(&menu).unwrap();
            let slots = works.slots.len() + works.modules.len();
            assert_eq!(menu["slots"], slots.max(1), "{}", works.name);
            let gives = works
                .slots
                .iter()
                .filter(|slot| matches!(slot.role, Role::Gives));
            assert_eq!(
                menu["results"].as_array().unwrap().len(),
                gives.count(),
                "{}",
                works.name
            );
        }
    }

    #[test]
    fn lanes_stay_in_their_machine() {
        // What a machine takes from comes first, so that a list can lay a recipe out.
        for works in &MACHINES {
            for (at, slot) in works.slots.iter().enumerate() {
                if matches!(slot.role, Role::Gives) {
                    let later = &works.slots[at..];
                    assert!(
                        later.iter().all(|slot| matches!(slot.role, Role::Gives)),
                        "{}",
                        works.name
                    );
                }
            }
        }
        let _ = take(0, &["coal"], 1);
    }
}
