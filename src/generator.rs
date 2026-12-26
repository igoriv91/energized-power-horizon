//! What makes energy: solar panels, the coal engine, and generators that use hot fluids.
use mod_api::{ClientHost, Direction, DrawContext, Host, ItemStack};

use crate::accept::What;
use crate::machine::tank;
use crate::modules::Kind::{self, Capacity, Ejector, Moon, Production, Pulling};
use crate::recipes::{Side, book};
use crate::works::{Job, Look, Role, Shift, Works, sheet, slot};
use crate::{energy, gui, panel, rules};

const FUEL: [f32; 2] = [80.0, 44.0];
const FLAMES: [f32; 2] = [81.0, 28.0];
const LEFT: &str = "recipe.energy_production_left";
const TOTAL: &str = "recipe.max_progress";
const HOT: &[Kind] = &[Capacity, Production];

const fn solar(name: &'static str, capacity: i32, out: i32, job: &'static Solar) -> Works {
    Works {
        name,
        sheet: sheet("generic_energy"),
        capacity,
        into: 0,
        out,
        slots: &[],
        tanks: &[],
        modules: &[Capacity, Moon, Production],
        job,
    }
}

pub static GENERATORS: [Works; 10] = [
    Works {
        name: "coal_engine",
        sheet: sheet("coal_engine"),
        capacity: 2_048,
        into: 0,
        out: 256,
        slots: &[slot(FUEL[0], FUEL[1], Role::Takes(What::Fuel))],
        tanks: &[],
        modules: &[Capacity, Production, Ejector, Pulling],
        job: &Engine,
    },
    solar("solar_panel_1", 80, 8, &Solar(2)),
    solar("solar_panel_2", 640, 64, &Solar(16)),
    solar("solar_panel_3", 5_120, 512, &Solar(128)),
    solar("solar_panel_4", 81_920, 8_192, &Solar(2_048)),
    solar("solar_panel_5", 327_680, 131_072, &Solar(16_384)),
    solar("solar_panel_6", 1_048_576, 524_288, &Solar(131_072)),
    solar("solar_panel_7", 4_194_304, 2_097_152, &Solar(524_288)),
    Works {
        name: "heat_generator",
        sheet: sheet("generic_energy"),
        capacity: 10_000,
        into: 0,
        out: 500,
        slots: &[],
        tanks: &[],
        modules: HOT,
        job: &Heat,
    },
    Works {
        name: THERMAL,
        sheet: sheet(THERMAL),
        capacity: 40_960,
        into: 0,
        out: 2_048,
        slots: &[],
        tanks: &[tank(80.0, 8, true, false, &[])],
        modules: HOT,
        job: &Thermal,
    },
];
const THERMAL: &str = "thermal_generator";

fn more(shift: &Shift<'_>, made: i32) -> i32 {
    (f64::from(made) * shift.effects.production) as i32
}

/// What it makes at noon.
struct Solar(i32);

impl Job for Solar {
    fn tick(&self, shift: &mut Shift<'_>) {
        let [x, y, z] = shift.pos;
        let (host, level) = (&*shift.host, shift.level);
        let sees =
            shift.energy < shift.capacity && level.can_see_sky(host, [x, y + 1, z]) == Some(true);
        if sees && shift.on {
            let time = level.day_time(host).unwrap_or(0);
            let rain = level.is_raining(host) == Some(true);
            let thunder = level.is_thundering(host) == Some(true);
            let sun = rules::sunlight(self.0, time, rain, thunder);
            // The moon is where the sun is half a day later.
            let moon = rules::sunlight(self.0, time + 12_000, rain, thunder);
            let made = sun + (f64::from(moon) * shift.effects.moon.min(1.0)) as i32;
            shift.energy = shift
                .energy
                .saturating_add(more(shift, made))
                .min(shift.capacity);
        }
        shift.push();
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![
            ("solar_panel.txt.shift.1", rules::fe(self.0)),
            ("solar_panel.txt.shift.2", String::new()),
        ]
    }
}

/// Takes one fuel out of the slot, leaving its bucket. How long it burns.
pub fn light(host: &dyn Host, slot: &mut Option<ItemStack>) -> Option<i32> {
    let fuel = slot.as_ref()?;
    let ticks = host
        .item_burn_time(fuel.item())
        .filter(|&ticks| ticks > 0)?;
    let left = host.item_crafting_remainder(fuel);
    if fuel.count() == 1 {
        *slot = left;
    } else if left.is_none() {
        *slot = slot.take()?.split(1).remainder;
    } else {
        // A stack that leaves something has no slot for it.
        return None;
    }
    Some(ticks)
}

struct Engine;

impl Job for Engine {
    fn tick(&self, shift: &mut Shift<'_>) {
        let mut left = shift.number(LEFT);
        if left <= 0 && shift.on && shift.energy < shift.capacity {
            let mut fuel = shift.items[0].clone();
            if let Some(ticks) = light(&*shift.host, &mut fuel) {
                shift.put(0, fuel);
                left = more(shift, ticks).max(1);
                shift.set(TOTAL, left);
            }
        }
        let rate = more(shift, rules::COAL_ENGINE);
        let made = if shift.on {
            rules::burn(left, rate, shift.energy, shift.capacity)
        } else {
            0
        };
        left -= made;
        shift.energy += made;
        shift.set(LEFT, left);
        shift.push();
        shift.working(left > 0);
        let total = shift.number(TOTAL);
        shift.show.extend([left, total]);
    }

    fn draw(&self, _: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        gui::flames(draw, look.origin, FLAMES, look.number(0), look.number(1));
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let left = look.number(0);
        if left > 0 && gui::over(at, FLAMES, [14.0; 2]) {
            return vec![gui::tip(host, "coal_engine.txt", &[&rules::fe(left)])];
        }
        Vec::new()
    }
}

/// Makes energy off hot fluids around it, which stay.
struct Heat;

impl Job for Heat {
    fn list(&self) -> Option<&'static str> {
        Some("heat_generator")
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let mut made = 0;
        if shift.on && shift.energy < shift.capacity {
            let host = &*shift.host;
            let book = book(host, Side::Server);
            for way in Direction::ALL {
                let there = energy::beside(shift.pos, way);
                let Some(block) = shift.level.block(host, there) else {
                    continue;
                };
                let name = block.id(host);
                let still = shift.level.block_property(host, there, "level");
                let still = f64::from(u8::from(still.is_some_and(|level| level == "0")));
                let hot = book.of("heat_generator").iter().find(|hot| {
                    let fluid = hot.drains[0].1.replace(":flowing_", ":");
                    hot.factors[0] == still && fluid == name
                });
                made += hot.map_or(0, |hot| hot.energy);
            }
        }
        shift.energy = shift
            .energy
            .saturating_add(more(shift, made))
            .min(shift.capacity);
        shift.push();
        shift.show.push(made);
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        panel::draw(
            host,
            draw,
            look.origin,
            look.works.sheet.size,
            "heat_generator",
            &[],
        );
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        panel::tooltip(host, look.works.sheet.size, "heat_generator", at)
    }

    fn click(
        &self,
        host: &dyn ClientHost,
        look: &Look<'_>,
        at: [f32; 2],
        right: bool,
    ) -> Option<i32> {
        panel::click(host, look.works.sheet.size, "heat_generator", at, right)
            .map(|_| gui::button::NOTHING)
    }
}

/// Turns hot fluid into energy.
struct Thermal;

impl Job for Thermal {
    fn list(&self) -> Option<&'static str> {
        Some(THERMAL)
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let mut left = 0;
        if let Some((fluid, has)) = shift.tanks[0].clone() {
            let book = book(&*shift.host, Side::Server);
            let hot = book.of(THERMAL).iter().find(|hot| hot.drains[0].1 == fluid);
            // Of a thousandth of a bucket.
            let each = hot.map_or(0.0, |hot| f64::from(hot.energy) / 1_000.0);
            let each = each * shift.effects.production;
            if each > 0.0 {
                let room = f64::from(shift.capacity - shift.energy);
                let used = has.min((room / each) as i32);
                if shift.on && used > 0 {
                    shift.drain(0, used);
                    shift.energy += (f64::from(used) * each) as i32;
                    left = f64::from(has - used) as i32;
                } else {
                    left = has;
                }
                left = (f64::from(left) * each) as i32;
            }
        }
        shift.push();
        shift.show.push(left);
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        panel::draw(host, draw, look.origin, look.works.sheet.size, THERMAL, &[]);
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let left = look.number(0);
        if left > 0 && gui::over(at, look.works.tanks[0].at, gui::METER) {
            return vec![gui::tip(host, "thermal_generator.txt", &[&rules::fe(left)])];
        }
        panel::tooltip(host, look.works.sheet.size, THERMAL, at)
    }

    fn click(
        &self,
        host: &dyn ClientHost,
        look: &Look<'_>,
        at: [f32; 2],
        right: bool,
    ) -> Option<i32> {
        panel::click(host, look.works.sheet.size, THERMAL, at, right).map(|_| gui::button::NOTHING)
    }
}
