//! Fluids out of the world: the pumps, and the drain under a source.
use mod_api::{
    BlockState, BlockUpdateFlags, ClientHost, DrawContext, HostBlockStates as _,
    HostTransaction as _, LevelRef, ServerHost,
};

use crate::accept::What;
use crate::machine::tank;
use crate::modules::Kind::{self, Capacity, Depth, Efficiency, Pulling, Reach, Speed};
use crate::works::{Job, Look, Role, Sheet, Shift, Tank, Works, sheet, slot, wide};
use crate::{gui, rules};

const COBBLESTONE: &str = "minecraft:cobblestone";
const PROGRESS: &str = "recipe.progress";
const AT: &str = "pump.next_block";
const WAIT: &str = "pump.cooldown";
/// How many blocks a pump looks at in a tick until it finds a source.
const LOOKS: i32 = 64;
const MODULES: &[Kind] = &[Speed, Efficiency, Capacity, Reach, Depth, Pulling];

pub static PUMPS: [Works; 3] = [
    Works {
        name: "fluid_pump",
        sheet: wide("fluid_pump"),
        capacity: 2_048,
        into: 128,
        out: 0,
        slots: &[slot(107.0, 35.0, Role::Takes(What::Is(COBBLESTONE)))],
        tanks: &[tank(206.0, 16, false, true, &[])],
        modules: MODULES,
        job: &Pump {
            price: 32,
            ticks: 100,
            cooldown: 20,
            range: 5,
            depth: 64,
        },
    },
    Works {
        name: "advanced_fluid_pump",
        sheet: Sheet {
            name: "advanced_fluid_pump",
            size: [248.0, 166.0],
            inventory: [35.0, 84.0],
        },
        capacity: 16_384,
        into: 1_024,
        out: 0,
        slots: &[slot(107.0, 35.0, Role::Takes(What::Is(COBBLESTONE)))],
        tanks: &[Tank {
            size: [34.0, 106.0],
            ..tank(206.0, 128, false, true, &[])
        }],
        modules: MODULES,
        job: &Pump {
            price: 256,
            ticks: 20,
            cooldown: 4,
            range: 10,
            depth: 128,
        },
    },
    Works {
        name: "drain",
        sheet: sheet("generic_fluid"),
        capacity: 0,
        into: 0,
        out: 0,
        slots: &[],
        tanks: &[tank(80.0, 2, false, true, &[])],
        modules: &[],
        job: &Drain,
    },
];

/// The fluid of the source at `pos`, if a bucket could take it.
fn source(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let fluid = level.fluid_state(host, pos)?;
    let name = fluid.source.then(|| fluid.fluid.id(host))?;
    (name != "minecraft:empty").then_some(name)
}

/// Takes the source at `pos` into the machine's tank.
fn take(shift: &mut Shift<'_>, pos: [i32; 3]) -> bool {
    let level = shift.level;
    let taken = shift.host.transaction(|host, tx| {
        let fluid = level.pickup_fluid(host, pos, None, tx).ok_or(())?;
        let name = fluid.key().ok_or(())?.id(host);
        Ok::<_, ()>((name, fluid.amount as i32))
    });
    let Ok((name, amount)) = taken else {
        return false;
    };
    shift.pour(0, &name, amount);
    true
}

struct Pump {
    price: i32,
    ticks: i32,
    cooldown: i32,
    range: i32,
    depth: i32,
}

/// The `nth` block a pump looks at: row by row, layer by layer down.
fn place(nth: i32, range: i32) -> [i32; 3] {
    let side = 2 * range + 1;
    let layer = side * side;
    [
        nth % side - range,
        -1 - nth / layer,
        nth % layer / side - range,
    ]
}

impl Job for Pump {
    fn tick(&self, shift: &mut Shift<'_>) {
        let range = (f64::from(self.range) * shift.effects.reach) as i32;
        let depth = self.depth + shift.effects.depth as i32;
        let all = (2 * range + 1) * (2 * range + 1) * depth;
        let ticks = shift.effects.ticks(self.ticks);
        let price = shift.effects.price(self.price);
        let mut at = shift.number(AT).rem_euclid(all);
        let mut done = shift.number(PROGRESS);
        let fed = shift.items[0].is_some();
        let wait = shift.number(WAIT);
        let mut found = false;
        if wait > 0 {
            shift.set(WAIT, wait - 1);
        } else if shift.on && fed && shift.energy >= price {
            for _ in 0..LOOKS {
                let pos = beneath(shift.pos, place(at, range));
                let fluid = source(shift.host, shift.level, pos);
                if fluid.is_some_and(|fluid| shift.has_room(0, &fluid, 1_000)) {
                    found = true;
                    break;
                }
                done = 0;
                at += 1;
                if at >= all {
                    // Nothing left: look again in a while.
                    at = 0;
                    shift.set(WAIT, 100);
                    break;
                }
            }
        }
        if found {
            shift.pay(price);
            done += 1;
            if done >= ticks {
                self.pump(shift, beneath(shift.pos, place(at, range)));
                done = 0;
                shift.set(WAIT, shift.effects.ticks(self.cooldown));
                at = (at + 1) % all;
            }
        }
        shift.set(AT, at);
        shift.set(PROGRESS, done);
        let [x, y, z] = place(at, range);
        shift.show.extend([
            done,
            ticks,
            x,
            y,
            z,
            i32::from(fed),
            (ticks - done).saturating_mul(price),
        ]);
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        let text = |draw: &mut dyn DrawContext, text: &str, y: f32| {
            gui::label(draw, look.origin, text, [35.0, y]);
        };
        if look.number(5) == 0 {
            text(
                draw,
                &gui::tip(host, "fluid_pump.cobblestone_missing", &[]),
                22.0,
            );
            return;
        }
        let far = [2, 3, 4].map(|at| format!("{:+}", look.number(at)));
        let line = gui::tip(
            host,
            "fluid_pump.target_relative",
            &[&far[0], &far[1], &far[2]],
        );
        text(draw, &line, 22.0);
        if look.number(0) > 0 {
            let done = i64::from(look.number(0)) * 100 / i64::from(look.number(1).max(1));
            let line = gui::tip(host, "fluid_pump.extracting", &[&format!("{done} %")]);
            text(draw, &line, 56.0);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        if look.number(0) <= 0 || !gui::over(at, crate::works::METER, gui::METER) {
            return Vec::new();
        }
        let left = rules::fe(look.number(6));
        vec![gui::tip(
            host,
            "fluid_pump.process_energy_left.txt",
            &[&left],
        )]
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![
            ("energy_consumption_per_tick.txt", rules::fe(self.price)),
            ("fluid_pump.txt.shift", String::new()),
        ]
    }
}

fn beneath(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|axis| pos[axis] + by[axis])
}

impl Pump {
    /// Takes the source and fills its place with cobblestone.
    fn pump(&self, shift: &mut Shift<'_>, pos: [i32; 3]) {
        if !take(shift, pos) {
            return;
        }
        let level = shift.level;
        let air = level
            .block(shift.host, pos)
            .map(|block| block.id(shift.host));
        if air.is_none_or(|block| block != "minecraft:air") {
            return;
        }
        let stone = shift.host.block_key(COBBLESTONE);
        let stone =
            stone.and_then(|stone| BlockState::of(&shift.host.block_states(), stone, &[]).ok());
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if stone.is_some_and(|stone| level.set_block(shift.host, pos, stone, flags) == Ok(true)) {
            let left = shift.items[0].take();
            let left = left.and_then(|stack| stack.split(1).remainder);
            shift.put(0, left);
        }
    }
}

struct Drain;
const DRAIN_TICKS: i32 = 20;

impl Job for Drain {
    fn tick(&self, shift: &mut Shift<'_>) {
        let [x, y, z] = shift.pos;
        let above = [x, y + 1, z];
        let fluid = source(shift.host, shift.level, above);
        if !fluid.is_some_and(|fluid| shift.has_room(0, &fluid, 1_000)) {
            shift.set(PROGRESS, 0);
            return;
        }
        let done = shift.number(PROGRESS) + 1;
        if done >= DRAIN_TICKS {
            take(shift, above);
            shift.set(PROGRESS, 0);
        } else {
            shift.set(PROGRESS, done);
        }
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("drain.txt.shift", String::new())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pump_goes_down_layer_by_layer() {
        assert_eq!(place(0, 5), [-5, -1, -5]);
        assert_eq!(place(60, 5), [0, -1, 0]);
        assert_eq!(place(120, 5), [5, -1, 5]);
        assert_eq!(place(121, 5), [-5, -2, -5]);
    }
}
