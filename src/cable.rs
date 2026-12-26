//! Cables: joined ones of a kind are one network, which carries energy once a tick.
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockKey,
    BlockPart, BlockState, Capability, Direction, ENERGY, EnergyHandler, FluidKey, Host,
    HostTransaction, LevelHost, LevelRef, LevelTicksHost, NeighborChangedEvent, Registrar,
    ServerHost, StateForPlacementEvent,
};

use crate::energy::beside;
use crate::{later, rules};

/// Each cable and what it carries in a tick.
pub const CABLES: [(&str, i32); 7] = [
    ("tin_cable", 128),
    ("copper_cable", 1_024),
    ("gold_cable", 16_384),
    ("energized_copper_cable", 131_072),
    ("energized_gold_cable", 524_288),
    ("energized_crystal_matrix_cable", 2_097_152),
    // Not in the documents: "the most efficient transmission", so no limit.
    ("superconductive_cable", i32::MAX),
];
const NAMES: [&str; 7] = [
    CABLES[0].0,
    CABLES[1].0,
    CABLES[2].0,
    CABLES[3].0,
    CABLES[4].0,
    CABLES[5].0,
    CABLES[6].0,
];
/// The most cables one network joins.
const MOST: usize = 16_384;
/// Ticks until a network is looked over even when nothing told of a change: chunks load and unload.
const LOOK_EVERY: i64 = 100;

type Pos = [i32; 3];
type Energy = Capability<dyn EnergyHandler>;

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("cable").blocks(&NAMES).build();
    let cables = CABLES.map(|(name, rate)| (r.block_key(&crate::id(name)), rate));
    let boxes = crate::storage::BOXES.map(|(name, ..)| r.block_key(&crate::id(name)));
    r.block_entity_part(&kind, Cable { cables, boxes })
        .expect("a cable is this mod's block entity type");
    let water = r.fluid_key("minecraft:water");
    for (block, _) in cables {
        r.block_part(block, Watch { water });
    }
}

pub fn way_name(way: Direction) -> &'static str {
    match way {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

struct Net {
    /// Blocks with energy beside the cables, and the sides cables touch them on.
    ends: Vec<(Pos, Vec<Direction>)>,
    made: i64,
    ran: AtomicI64,
    stale: AtomicBool,
}

type Nets = HashMap<(LevelRef, Pos), Arc<Net>>;
static NETS: Mutex<Option<Nets>> = Mutex::new(None);
/// Cables whose surroundings changed, told by hooks that name the dimension only.
static TOUCHED: Mutex<Vec<Pos>> = Mutex::new(Vec::new());

fn nets<T>(change: impl FnOnce(&mut Nets) -> T) -> T {
    let mut nets = NETS.lock().unwrap_or_else(PoisonError::into_inner);
    change(nets.get_or_insert_default())
}

pub fn clear() {
    nets(HashMap::clear);
    TOUCHED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

/// Marks the networks of cables that were touched, in whichever dimension.
pub fn refresh() {
    let touched = std::mem::take(&mut *TOUCHED.lock().unwrap_or_else(PoisonError::into_inner));
    if touched.is_empty() {
        return;
    }
    let touched: HashSet<Pos> = touched.into_iter().collect();
    nets(|nets| {
        for ((_, pos), net) in nets.iter() {
            if touched.contains(pos) {
                net.stale.store(true, Ordering::Relaxed);
            }
        }
        nets.retain(|_, net| !net.stale.load(Ordering::Relaxed));
    });
}

struct Watch {
    water: FluidKey,
}

#[mod_api::horizon_part]
impl BlockPart for Watch {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let water = event.fluid.source && event.fluid.fluid == self.water;
        let state = level.state_with_property(
            event.state,
            "waterlogged",
            if water { "true" } else { "false" },
        )?;
        Some(Some(state))
    }

    fn neighbor_changed(&self, _: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        TOUCHED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(pos);
    }
}

struct Cable {
    cables: [(BlockKey, i32); 7],
    boxes: [BlockKey; 4],
}

/// A block a network moves energy from or to: how much it gives and takes this tick.
struct End {
    gives: Option<(Energy, u32)>,
    takes: Option<(Energy, u32)>,
    /// Holds energy for later: it only gives what blocks that use energy want.
    stores: bool,
}

impl Cable {
    /// Follows the cables from `pos`, and joins their models to what they touch.
    fn build(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: Pos,
        now: i64,
    ) -> Option<Arc<Net>> {
        let block = level.block(host, pos)?;
        let mut seen = HashSet::from([pos]);
        let mut open = vec![pos];
        let mut ends: HashMap<Pos, Vec<Direction>> = HashMap::new();
        while let Some(at) = open.pop() {
            for way in Direction::ALL {
                let there = beside(at, way);
                let joined = if !level.is_loaded(host, there) {
                    continue;
                } else if level.block(host, there) == Some(block) {
                    if seen.len() < MOST && seen.insert(there) {
                        open.push(there);
                    }
                    true
                } else {
                    let side = way.opposite();
                    let energy = level.capability(host, &ENERGY, there, Some(side)).is_some();
                    if energy {
                        ends.entry(there).or_default().push(side);
                    }
                    energy
                };
                later::set(host, level, at, way_name(way), joined);
            }
        }
        let mut ends: Vec<_> = ends.into_iter().collect();
        ends.sort_unstable_by_key(|&(at, _)| at);
        let net = Arc::new(Net {
            ends,
            made: now,
            ran: AtomicI64::new(i64::MIN),
            stale: AtomicBool::new(false),
        });
        nets(|nets| {
            for at in seen {
                if let Some(old) = nets.insert((level, at), net.clone()) {
                    old.stale.store(true, Ordering::Relaxed);
                }
            }
        });
        Some(net)
    }

    fn end(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        at: Pos,
        sides: &[Direction],
        most: u32,
    ) -> End {
        let mut end = End {
            gives: None,
            takes: None,
            stores: level
                .block(host, at)
                .is_some_and(|block| self.boxes.contains(&block)),
        };
        for &side in sides {
            let Some(energy) = level.capability(host, &ENERGY, at, Some(side)) else {
                continue;
            };
            // Tries both, and undoes them.
            let tried = host.transaction(|host, tx| {
                let gives = energy.extract(host, tx, most);
                Err::<(), _>(gives.min(most))
            });
            let gives = tried.err().unwrap_or(0);
            let tried = host.transaction(|host, tx| {
                let takes = energy.insert(host, tx, most);
                Err::<(), _>(takes.min(most))
            });
            let takes = tried.err().unwrap_or(0);
            if takes > 0 && end.takes.is_none() {
                let again = level.capability(host, &ENERGY, at, Some(side));
                end.takes = again.map(|energy| (energy, takes));
            }
            if gives > 0 && end.gives.is_none() {
                end.gives = Some((energy, gives));
            }
        }
        end.stores |= end.gives.is_some() && end.takes.is_some();
        end
    }

    fn run(&self, host: &mut dyn ServerHost, level: LevelRef, net: &Net, rate: i32) {
        if net.ends.len() < 2 {
            return;
        }
        let rate = rate.unsigned_abs();
        let mut ends: Vec<End> = Vec::with_capacity(net.ends.len());
        for (at, sides) in &net.ends {
            ends.push(self.end(host, level, *at, sides, rate));
        }
        let mut left = u64::from(rate);
        // What is made goes to what uses it first, then to storage, which covers what is missing.
        for (from_stores, to_stores) in [(false, false), (true, false), (false, true)] {
            left -= carry(host, &mut ends, from_stores, to_stores, left);
        }
    }
}

/// Moves up to `most` between two groups of ends. How much went.
fn carry(
    host: &mut dyn ServerHost,
    ends: &mut [End],
    from_stores: bool,
    to_stores: bool,
    most: u64,
) -> u64 {
    let can = |end: &Option<(Energy, u32)>, group: bool| {
        end.as_ref().filter(|_| group).map_or(0, |(_, can)| *can)
    };
    let gives: Vec<u32> = ends
        .iter()
        .map(|end| can(&end.gives, end.stores == from_stores))
        .collect();
    let takes: Vec<u32> = ends
        .iter()
        .map(|end| can(&end.takes, end.stores == to_stores))
        .collect();
    let sum = |all: &[u32]| all.iter().map(|&one| u64::from(one)).sum::<u64>();
    let total = sum(&gives).min(sum(&takes)).min(most);
    if total == 0 {
        return 0;
    }
    let (out, into) = (rules::share(total, &gives), rules::share(total, &takes));
    let done = host.transaction(|host, tx| {
        for (end, &part) in ends.iter().zip(&out) {
            if let Some((energy, _)) = end.gives.as_ref().filter(|_| part > 0)
                && energy.extract(host, tx, part) != part
            {
                return Err(());
            }
        }
        for (end, &part) in ends.iter().zip(&into) {
            if let Some((energy, _)) = end.takes.as_ref().filter(|_| part > 0)
                && energy.insert(host, tx, part) != part
            {
                return Err(());
            }
        }
        Ok(())
    });
    if done.is_err() {
        return 0;
    }
    for (end, (out, into)) in ends.iter_mut().zip(out.into_iter().zip(into)) {
        if let Some((_, can)) = &mut end.gives {
            *can -= out;
        }
        if let Some((_, can)) = &mut end.takes {
            *can -= into;
        }
    }
    total
}

#[mod_api::horizon_part]
impl BlockPart for Cable {}

#[mod_api::horizon_part]
impl BlockEntityPart for Cable {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let now = level.game_time(host).unwrap_or(0);
        let known = nets(|nets| nets.get(&(level, event.pos)).cloned());
        let fresh = |net: &Arc<Net>| {
            !net.stale.load(Ordering::Relaxed) && (0..LOOK_EVERY).contains(&(now - net.made))
        };
        let net = match known.filter(fresh) {
            Some(net) => net,
            None => match self.build(host, level, event.pos, now) {
                Some(net) => net,
                None => return,
            },
        };
        if net.ran.swap(now, Ordering::Relaxed) == now {
            return;
        }
        let block = level.block(host, event.pos);
        if let Some((_, rate)) = self.cables.iter().find(|(cable, _)| Some(*cable) == block) {
            self.run(host, level, &net, *rate);
        }
    }
}
