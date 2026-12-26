//! Transformers, which join cables of different kinds, and the powered lamp.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    BlockState, BlockUpdateFlags, Direction, ENERGY, EnergyHandler, Host, HostBlockStates as _,
    LevelHost, LevelRef, Registrar, ServerHost, StateForPlacementEvent,
};

use crate::cable::way_name;
use crate::energy::{self, beside};
use crate::works::Store;
use crate::{later, nbt, rules};

/// Each tier's part of the names, and what its transformers hold and move in a tick.
const TIERS: [(&str, &str, i32); 5] = [
    ("lv_", "lv", 8_192),
    ("", "mv", 65_536),
    ("hv_", "hv", 524_288),
    ("ehv_", "ehv", 2_097_152),
    // Not in the documents.
    ("uhv_", "uhv", 33_554_432),
];

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    One,
    Three,
    Many,
    /// Each side as players set it.
    Set,
}

const SHAPES: [(&str, Shape); 3] = [
    ("1_to_n", Shape::One),
    ("3_to_3", Shape::Three),
    ("n_to_1", Shape::Many),
];

pub fn transformers() -> impl Iterator<Item = (String, i32)> {
    all().map(|(name, _, rate)| (name, rate))
}

fn all() -> impl Iterator<Item = (String, Shape, i32)> {
    TIERS.into_iter().flat_map(|(prefix, tier, rate)| {
        let fixed =
            SHAPES.map(|(kind, shape)| (format!("{prefix}transformer_{kind}"), shape, rate));
        let set = format!("configurable_{tier}_transformer");
        fixed.into_iter().chain([(set, Shape::Set, rate)])
    })
}

/// Whether the block is a transformer whose sides players set.
pub fn is_set(name: &str) -> bool {
    all().any(|(block, shape, _)| shape == Shape::Set && block == name)
}

const LAMP: &str = "powered_lamp";
const LEVELS: [&str; 16] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
];

pub fn register(r: &mut dyn Registrar) {
    for (name, shape, rate) in all() {
        let block = r.block_key(&crate::id(&name));
        if shape != Shape::Set {
            r.block_part(block, Tilts);
        }
        let kind = r.block_entity_type(&name).blocks(&[name.as_str()]).build();
        r.block_entity_part(&kind, Transformer { shape, rate })
            .expect("a transformer is this mod's block entity type");
        r.block_capability(&ENERGY, &block, move |host, at, _, entity| {
            let entity = entity?;
            entity.data_slots(host).filter(|data| data.len() >= 4)?;
            let store = Store(entity);
            let Some(side) = at.side else {
                return Some(Box::new(store) as Box<dyn EnergyHandler>);
            };
            let flow = flow(&*host, at.level, at.pos, shape, side)?;
            Some(Box::new(Gate {
                store,
                takes: flow == Flow::In,
            }))
        });
    }
    let block = r.block_key(&crate::id(LAMP));
    let kind = r.block_entity_type(LAMP).blocks(&[LAMP]).build();
    r.block_entity_part(&kind, Lamp)
        .expect("the lamp is this mod's block entity type");
    r.block_energy(&block, energy::buffer(1, 1, 0));
}

/// Faces its placer, up and down too.
pub struct Tilts;

#[mod_api::horizon_part]
impl BlockPart for Tilts {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = rules::tilted(event.context.yaw, event.context.pitch);
        let state = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(state))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Flow {
    In,
    Out,
}

/// Where a model's side is once the block state turned it, first around x, then around y.
pub fn turned(side: Direction, x: usize, y: usize) -> Direction {
    use Direction::{Down, East, North, South, Up, West};
    let mut side = side;
    for _ in 0..x {
        side = match side {
            North => Down,
            Down => South,
            South => Up,
            Up => North,
            other => other,
        };
    }
    for _ in 0..y {
        side = match side {
            North => East,
            East => South,
            South => West,
            West => North,
            other => other,
        };
    }
    side
}

/// The inputs of a three to three transformer: the sides its model shows as such.
fn inputs(facing: Direction) -> [Direction; 3] {
    let (x, y) = match facing {
        Direction::North => (0, 0),
        Direction::East => (0, 1),
        Direction::South => (1, 2),
        Direction::West => (1, 3),
        Direction::Up => (3, 0),
        Direction::Down => (1, 1),
    };
    [Direction::North, Direction::Up, Direction::West].map(|side| turned(side, x, y))
}

pub fn way_of(name: &str) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|&way| way_name(way) == name)
}

fn flow(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    shape: Shape,
    side: Direction,
) -> Option<Flow> {
    if shape == Shape::Set {
        return match level.block_property(host, pos, way_name(side))?.as_str() {
            "receive" => Some(Flow::In),
            "extract" => Some(Flow::Out),
            _ => None,
        };
    }
    let facing = way_of(&level.block_property(host, pos, "facing")?)?;
    let takes = match shape {
        Shape::One => side == facing,
        Shape::Many => side != facing,
        _ => inputs(facing).contains(&side),
    };
    Some(if takes { Flow::In } else { Flow::Out })
}

/// One side of a transformer.
struct Gate {
    store: Store,
    takes: bool,
}

impl EnergyHandler for Gate {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.store.amount(host)
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.store.capacity(host)
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, most: u32) -> u32 {
        if self.takes {
            self.store.insert(host, tx, most)
        } else {
            0
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &mod_api::Transaction, most: u32) -> u32 {
        if self.takes {
            0
        } else {
            self.store.extract(host, tx, most)
        }
    }
}

struct Transformer {
    shape: Shape,
    rate: i32,
}

#[mod_api::horizon_part]
impl BlockPart for Transformer {}

#[mod_api::horizon_part]
impl BlockEntityPart for Transformer {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let entity = &mut *event.entity;
        let saved = nbt::int(&entity.nbt, energy::KEY);
        let mut now = entity.data.first().copied().unwrap_or(saved);
        if now > 0
            && let Some(level) = host.level(host.dimension())
        {
            for way in Direction::ALL {
                if now > 0
                    && flow(&*host, level, event.pos, self.shape, way) == Some(Flow::Out)
                    && let Some(there) = level.capability(
                        host,
                        &ENERGY,
                        beside(event.pos, way),
                        Some(way.opposite()),
                    )
                {
                    let most = now.min(self.rate).unsigned_abs();
                    let went = mod_api::HostTransaction::transaction(host, |host, tx| {
                        Ok::<_, ()>(there.insert(host, tx, most).min(most))
                    });
                    now -= went.unwrap_or(0) as i32;
                }
            }
        }
        let data = vec![now, self.rate, self.rate, self.rate];
        if now != saved || entity.data != data {
            nbt::set(&mut entity.nbt, energy::KEY, now);
            entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }
}

/// Goes on to the next way a side of a configurable transformer can be.
pub fn turn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    way: Direction,
) -> Option<&'static str> {
    let key = way_name(way);
    let next = match level.block_property(host, pos, key)?.as_str() {
        "not_connected" => "receive",
        "receive" => "extract",
        _ => "not_connected",
    };
    let state = level.block_state(host, pos)?;
    let state = state.with(&host.block_states(), key, next).ok()?;
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    let _ = level.set_block(host, pos, state, flags);
    Some(next)
}

struct Lamp;

#[mod_api::horizon_part]
impl BlockPart for Lamp {}

#[mod_api::horizon_part]
impl BlockEntityPart for Lamp {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// As bright as the energy it got this tick, of the most it takes.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let has = nbt::int(&event.entity.nbt, energy::KEY).clamp(0, 1);
        if let Some(level) = host.level(host.dimension()) {
            later::put(host, level, event.pos, "level", LEVELS[has as usize * 15]);
        }
        if has > 0 {
            nbt::set(&mut event.entity.nbt, energy::KEY, 0);
            *event.reply = BlockEntityTickReply::Changed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_sides_take_whichever_way_it_faces() {
        use Direction::{Down, East, North, South, Up, West};
        assert_eq!(inputs(North), [North, Up, West]);
        assert_eq!(inputs(East), [East, Up, North]);
        for facing in Direction::ALL {
            let takes = inputs(facing);
            assert!(
                takes.contains(&facing) || facing == South || facing == West,
                "{facing:?}"
            );
            assert!(!takes.contains(&takes[0].opposite()));
        }
        assert_eq!(turned(North, 1, 0), Down);
        assert_eq!(turned(North, 3, 0), Up);
    }

    #[test]
    fn every_transformer_is_a_block_of_the_mod() {
        for (name, ..) in all() {
            let file = format!("data/energizedpower/horizon/block/{name}.json");
            assert!(std::path::Path::new(&file).exists(), "{name}");
        }
        assert_eq!(all().count(), 20);
        assert!(is_set("configurable_mv_transformer") && !is_set("transformer_1_to_n"));
    }
}
