//! The plant growth chamber: seeds, soil, water and, if there is any, fertilizer.
use mod_api::{ClientHost, DrawContext, MenuButtonEvent, ServerHost};

use crate::machine::{has_room, rolled};
use crate::recipes::{FERTILIZER, Side, book};
use crate::works::{Job, Look, METER, Shift, Works};
use crate::{fill, gui, panel, rules};

pub const NAME: &str = "plant_growth_chamber";
pub const SOIL: &str = "plant_growth_chamber_soil";
const PRICE: i32 = 32;
const SEED: usize = 0;
const GROUND: usize = 1;
const MANURE: usize = 2;
/// The first of the four results.
const FIRST: usize = 3;
const GAUGE: gui::Gauge = gui::Gauge::Arrow([103.0, 34.0]);
const PROGRESS: &str = "recipe.progress";
const NUMBER: &str = "recipe.number";
/// The fertilizer in the works, counted from 1.
const FED: &str = "recipe.fertilizer";
const DRUNK: &str = "recipe.fluid";

pub struct Chamber;

/// The soils each group of plants grows on, as the original's tags of soils list them.
const GROUPS: [(&str, &[&str]); 9] = [
    ("crops", &["farmland", "dirt"]),
    ("desert_crops", &["sand"]),
    ("end_crops", &["end_stone"]),
    ("flowers", &["dirt", "coarse_dirt", "grass", "podzol"]),
    (
        "mushrooms",
        &[
            "dirt",
            "coarse_dirt",
            "grass",
            "mycelium",
            "podzol",
            "stone",
        ],
    ),
    ("nether_crops", &["soul_sand"]),
    ("nether_flowers", &["netherrack", "nylium"]),
    (
        "sugar_cane_crops",
        &[
            "dirt",
            "coarse_dirt",
            "grass",
            "podzol",
            "mud",
            "moss",
            "sand",
            "gravel",
        ],
    ),
    ("water_crops", &["dirt", "clay", "sand", "gravel"]),
];

/// Whether a plant that wants `plant`, a soil or a group of them, grows on `soil`.
fn suits(plant: &str, soil: &str) -> bool {
    let Some(group) = plant.strip_prefix("#energizedpower:") else {
        return plant == soil;
    };
    let soil = soil.strip_prefix("energizedpower:");
    let mut groups = GROUPS.iter();
    groups.any(|(name, soils)| *name == group && soil.is_some_and(|soil| soils.contains(&soil)))
}

/// How much fluid is used up by `now` of `ticks`.
fn drunk(all: i32, now: i32, ticks: i32) -> i32 {
    (i64::from(all) * i64::from(now) / i64::from(ticks.max(1))) as i32
}

impl Job for Chamber {
    fn list(&self) -> Option<&'static str> {
        Some(NAME)
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("energy_consumption_per_tick.txt", rules::fe(PRICE))]
    }

    fn tick(&self, shift: &mut Shift<'_>) {
        let book = book(&*shift.host, Side::Server);
        let host = &*shift.host;
        let soil = shift.items[GROUND].as_ref().and_then(|there| {
            let mut soils = book.of(SOIL).iter();
            soils.find(|soil| soil.takes[0].need.test(host, there))
        });
        let found = soil
            .zip(shift.items[SEED].as_ref())
            .and_then(|(soil, seed)| {
                let mut plants = book.of(NAME).iter().enumerate();
                let host = &*shift.host;
                plants
                    .find(|(_, plant)| {
                        suits(&plant.soil, &soil.soil)
                            && plant.takes[0].need.test(host, seed)
                            && seed.count() >= plant.takes[0].count
                    })
                    .map(|(nth, plant)| (nth, plant, soil))
            });
        let found = found
            .filter(|(_, plant, _)| has_room(&*shift.host, &shift.items[FIRST..], &plant.made));
        let Some((nth, plant, soil)) = found else {
            for key in [PROGRESS, NUMBER, FED, DRUNK] {
                shift.set(key, 0);
            }
            shift.show.extend([0, 0, 0]);
            return;
        };
        let this = nth as i32 + 1;
        if shift.number(NUMBER) != this {
            shift.set(NUMBER, this);
            for key in [PROGRESS, FED, DRUNK] {
                shift.set(key, 0);
            }
        }
        let feeds = book.of(FERTILIZER);
        let mut progress = shift.number(PROGRESS);
        // Fertilizer counts from the start on.
        if progress == 0
            && shift.number(FED) == 0
            && shift.on
            && shift.energy > 0
            && let Some(there) = shift.items[MANURE].clone()
            && let Some(nth) = feeds
                .iter()
                .position(|feed| feed.takes[0].need.test(&*shift.host, &there))
        {
            shift.set(FED, nth as i32 + 1);
            shift.put(MANURE, there.split(1).remainder);
        }
        let fed = usize::try_from(shift.number(FED) - 1)
            .ok()
            .and_then(|nth| feeds.get(nth));
        let feed = fed.map_or([1.0; 3], |feed| feed.factors);
        let [speed, energy, fluid] = std::array::from_fn(|at| feed[at] * soil.factors[at]);
        let ticks = ((f64::from(shift.effects.ticks(plant.ticks)) / speed).ceil() as i32).max(1);
        let price = shift
            .effects
            .price(((f64::from(PRICE) * energy).ceil() as i32).max(1));
        let (_, name, all) = &plant.drains[0];
        let all = (f64::from(*all) * fluid).round() as i32;
        let next = drunk(all, progress + 1, ticks) - shift.number(DRUNK);
        if shift.on && shift.holds(0, name, next) && shift.pay(price) {
            progress += 1;
            shift.drain(0, next);
            let drunk = shift.number(DRUNK) + next.max(0);
            shift.set(DRUNK, drunk);
        }
        if progress >= ticks {
            progress = 0;
            shift.set(FED, 0);
            shift.set(DRUNK, 0);
            let left = shift.items[SEED].take();
            let left = left.and_then(|seed| seed.split(plant.takes[0].count).remainder);
            shift.put(SEED, left);
            for (nth, made) in plant.made.iter().enumerate() {
                if let Some(stack) = rolled(shift, made) {
                    let mut slot = shift.items[FIRST + nth].take();
                    fill::put(&mut slot, stack);
                    shift.put(FIRST + nth, slot);
                }
            }
        }
        shift.set(PROGRESS, progress);
        shift.show.extend([progress, ticks, price]);
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        GAUGE.draw(draw, look.origin, look.number(0), look.number(1));
        panel::draw(
            host,
            draw,
            look.origin,
            look.works.sheet.size,
            NAME,
            &look.places()[..1],
        );
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let left = i64::from(look.number(1) - look.number(0)) * i64::from(look.number(2));
        if left > 0 && gui::over(at, METER, gui::METER) {
            let left = rules::fe(i32::try_from(left).unwrap_or(i32::MAX));
            return vec![gui::tip(
                host,
                "recipe.energy_required_to_finish.txt",
                &[&left],
            )];
        }
        panel::tooltip(host, look.works.sheet.size, NAME, at)
    }

    fn click(
        &self,
        host: &dyn ClientHost,
        look: &Look<'_>,
        at: [f32; 2],
        right: bool,
    ) -> Option<i32> {
        panel::click(host, look.works.sheet.size, NAME, at, right)
    }

    fn button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
        _: &'static Works,
    ) {
        panel::lay_out(host, event, NAME, 1, 64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_the_fluid_is_used_by_the_end() {
        let mut used = 0;
        for now in 1..=4_000 {
            used += drunk(250, now, 4_000) - drunk(250, now - 1, 4_000);
        }
        assert_eq!(used, 250);
        assert_eq!(drunk(0, 5, 0), 0);
    }

    #[test]
    fn plants_know_their_soils() {
        assert!(suits("#energizedpower:crops", "energizedpower:farmland"));
        assert!(!suits("#energizedpower:crops", "energizedpower:sand"));
        assert!(suits("energizedpower:mud", "energizedpower:mud"));
        assert!(!suits("#other:crops", "energizedpower:farmland"));
    }
}
