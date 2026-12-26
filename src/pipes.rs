//! Fluid pipes: a side set to extract takes from the block there and fills what the pipes reach.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockKey,
    BlockPart, BlockUpdateFlags, Direction, FLUIDS, FluidResource, Host, HostBlockStates as _,
    HostTransaction as _, LevelRef, LevelTicksHost, NeighborChangedEvent, Registrar, ServerHost,
};

use crate::cable::way_name;
use crate::energy::beside;
use crate::{later, rules};

/// Each pipe and what a side takes in a tick.
pub const PIPES: [(&str, i32); 5] = [
    ("copper_fluid_pipe", 100),
    ("fluid_pipe", 250),
    ("golden_fluid_pipe", 1_000),
    ("steel_fluid_pipe", 2_500),
    ("pressurized_fluid_pipe", 10_000),
];
const NAMES: [&str; 5] = [PIPES[0].0, PIPES[1].0, PIPES[2].0, PIPES[3].0, PIPES[4].0];
/// The most pipes one side looks through.
const MOST: usize = 4_096;
/// Ticks until a pipe looks around even when nothing told of a change.
const LOOK_EVERY: i64 = 40;

const NONE: &str = "not_connected";
const JOINED: &str = "connected";
const TAKES: &str = "extract";

type Pos = [i32; 3];
type Ends = Arc<Vec<(Pos, Direction)>>;

#[derive(Clone, Default)]
struct Pipe {
    looked: i64,
    /// The sides that take, and what the pipes reach.
    takes: Vec<Direction>,
    ends: Ends,
}

static KNOWN: Mutex<Option<HashMap<(LevelRef, Pos), Pipe>>> = Mutex::new(None);

fn known<T>(change: impl FnOnce(&mut HashMap<(LevelRef, Pos), Pipe>) -> T) -> T {
    let mut pipes = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    change(pipes.get_or_insert_default())
}

/// Lets every pipe look around again.
pub fn clear() {
    known(HashMap::clear);
}

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("fluid_pipe").blocks(&NAMES).build();
    let pipes = PIPES.map(|(name, rate)| (r.block_key(&crate::id(name)), rate));
    r.block_entity_part(&kind, Pumping { pipes })
        .expect("a pipe is this mod's block entity type");
    for (block, _) in pipes {
        r.block_part(block, Watch);
    }
}

struct Watch;

#[mod_api::horizon_part]
impl BlockPart for Watch {
    fn neighbor_changed(&self, _: &mut dyn LevelTicksHost, _: &mut NeighborChangedEvent) {
        clear();
    }
}

struct Pumping {
    pipes: [(BlockKey, i32); 5],
}

#[mod_api::horizon_part]
impl BlockPart for Pumping {}

/// Joins the pipe's model to what is beside it. The sides that take.
fn look(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: BlockKey) -> Vec<Direction> {
    let mut takes = Vec::new();
    for way in Direction::ALL {
        let there = beside(pos, way);
        if !level.is_loaded(host, there) {
            continue;
        }
        let key = way_name(way);
        let now = level.block_property(host, pos, key);
        let is_pipe = level.block(host, there) == Some(block);
        let joins = is_pipe || has_tanks(host, level, there, way.opposite());
        let value = match now.as_deref() {
            Some(TAKES) if joins && !is_pipe => {
                takes.push(way);
                continue;
            }
            _ if joins => JOINED,
            _ => NONE,
        };
        later::put(host, level, pos, key, value);
    }
    takes
}

fn has_tanks(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Direction) -> bool {
    level.capability(host, &FLUIDS, pos, Some(side)).is_some()
}

/// The blocks with fluids the pipes from `pos` reach, by sides that don't take.
fn follow(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: BlockKey) -> Ends {
    let mut seen = HashSet::from([pos]);
    let mut open = vec![pos];
    let mut ends = Vec::new();
    while let Some(at) = open.pop() {
        for way in Direction::ALL {
            let there = beside(at, way);
            if !level.is_loaded(host, there) {
                continue;
            }
            if level.block(host, there) == Some(block) {
                if seen.len() < MOST && seen.insert(there) {
                    open.push(there);
                }
                continue;
            }
            let takes = level.block_property(host, at, way_name(way)).as_deref() == Some(TAKES);
            if !takes && has_tanks(host, level, there, way.opposite()) {
                ends.push((there, way.opposite()));
            }
        }
    }
    ends.sort_unstable_by_key(|&(at, side)| (at, side as u8));
    // One block is one end, whatever sides touch it.
    ends.dedup_by_key(|(at, _)| *at);
    Arc::new(ends)
}

/// Moves up to `rate` of one fluid from the block at `from` to the ends. The fluid that went.
fn carry(
    host: &mut dyn ServerHost,
    level: LevelRef,
    (from, side): (Pos, Direction),
    ends: &[(Pos, Direction)],
    rate: u32,
    only: Option<&FluidResource>,
) -> Option<FluidResource> {
    let source = level.capability(host, &FLUIDS, from, Some(side))?;
    for at in 0..source.size(host) {
        let Some(fluid) = source.resource(host, at) else {
            continue;
        };
        if only.is_some_and(|only| *only != fluid) {
            continue;
        }
        let tried = host.transaction(|host, tx| {
            Err::<(), _>(source.extract(host, tx, at, &fluid, rate).min(rate))
        });
        let gives = tried.err().unwrap_or(0);
        if gives == 0 {
            continue;
        }
        let mut takes = Vec::with_capacity(ends.len());
        for &(there, side) in ends {
            let fits = if there == from {
                0
            } else {
                room(host, level, there, side, &fluid, gives)
            };
            takes.push(fits);
        }
        let total = takes.iter().map(|&fits| u64::from(fits)).sum::<u64>();
        let total = total.min(gives.into());
        if total == 0 {
            continue;
        }
        let parts = rules::share(total, &takes);
        let done = host.transaction(|host, tx| {
            let out = source.extract(host, tx, at, &fluid, total as u32);
            if u64::from(out) != total {
                return Err(());
            }
            for (&(there, side), &part) in ends.iter().zip(&parts) {
                if part > 0 {
                    let tanks = level.capability(host, &FLUIDS, there, Some(side));
                    let tanks = tanks.ok_or(())?;
                    if tanks.insert_any(host, tx, &fluid, part) != part {
                        return Err(());
                    }
                }
            }
            Ok(())
        });
        if done.is_ok() {
            return Some(fluid);
        }
    }
    None
}

/// How much of the fluid the block would take.
fn room(
    host: &mut dyn ServerHost,
    level: LevelRef,
    to: Pos,
    side: Direction,
    fluid: &FluidResource,
    most: u32,
) -> u32 {
    let Some(tanks) = level.capability(host, &FLUIDS, to, Some(side)) else {
        return 0;
    };
    // Tried and undone.
    let tried = host
        .transaction(|host, tx| Err::<(), _>(tanks.insert_any(host, tx, fluid, most).min(most)));
    tried.err().unwrap_or(0)
}

#[mod_api::horizon_part]
impl BlockEntityPart for Pumping {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let now = level.game_time(host).unwrap_or(0);
        let pipe = known(|pipes| pipes.get(&(level, pos)).cloned());
        let fresh = |pipe: &Pipe| (0..LOOK_EVERY).contains(&(now - pipe.looked));
        let Some(block) = level.block(host, pos) else {
            return;
        };
        let pipe = pipe.filter(fresh).unwrap_or_else(|| {
            let takes = look(host, level, pos, block);
            let ends = if takes.is_empty() {
                Ends::default()
            } else {
                follow(host, level, pos, block)
            };
            // Not all in the same tick.
            let looked = now - i64::from((pos[0] ^ pos[1] ^ pos[2]).rem_euclid(8));
            let pipe = Pipe {
                looked,
                takes,
                ends,
            };
            known(|pipes| pipes.insert((level, pos), pipe.clone()));
            pipe
        });
        if pipe.takes.is_empty() || pipe.ends.is_empty() {
            return;
        }
        let rate = self.pipes.iter().find(|(pipe, _)| *pipe == block);
        let rate = rate.map_or(0, |(_, rate)| rate.unsigned_abs());
        // One pipe carries one fluid at a time.
        let mut fluid = None;
        for way in &pipe.takes {
            let from = (beside(pos, *way), way.opposite());
            let went = carry(host, level, from, &pipe.ends, rate, fluid.as_ref());
            fluid = fluid.or(went);
        }
    }
}

/// Turns a side between taking and joined. What it is then, or none where nothing is joined.
pub fn turn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    way: Direction,
) -> Option<&'static str> {
    let key = way_name(way);
    let there = beside(pos, way);
    if level.block(host, there) == level.block(host, pos)
        || !has_tanks(host, level, there, way.opposite())
    {
        return None;
    }
    let takes = level.block_property(host, pos, key).as_deref() == Some(TAKES);
    let value = if takes { JOINED } else { TAKES };
    let state = level.block_state(host, pos)?;
    let state = state.with(&host.block_states(), key, value).ok()?;
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
    clear();
    Some(value)
}
