//! Liquid experience: the storages players put theirs in, and the drain they stand on.
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    ClientHost, Direction, DrawContext, FLUIDS, Host, HostTransaction as _, LevelRef,
    MenuButtonEvent, PlayerRef, Registrar, ServerHost,
};

use crate::fluids;
use crate::machine::{LIQUID_XP, XP_POINT, tank};
use crate::storage::Facing;
use crate::works::{self, FIRST_BUTTON, Job, Look, Shift, Tank, Works, sheet};
use crate::{gui, rules};

const POINT: i64 = XP_POINT as i64;

/// What so many levels come to, in millibuckets.
const fn room(levels: i64) -> i32 {
    (rules::points(levels) * POINT) as i32
}

const fn storage(name: &'static str, tanks: &'static [Tank]) -> Works {
    Works {
        name,
        sheet: sheet("xp_storage"),
        capacity: 0,
        into: 0,
        out: 0,
        slots: &[],
        tanks,
        modules: &[],
        job: &Storage,
    }
}

/// A tank the screen draws as a bar of its own.
const fn hidden(levels: i64) -> Tank {
    Tank {
        room: room(levels),
        ..tank(-1_000.0, 0, true, true, &[LIQUID_XP])
    }
}

// How many levels each holds is not in the documents.
pub static STORAGES: [Works; 5] = [
    storage("xp_storage_tiny", &[hidden(50)]),
    storage("xp_storage_small", &[hidden(100)]),
    storage("xp_storage_medium", &[hidden(250)]),
    storage("xp_storage_large", &[hidden(500)]),
    storage("xp_storage_giant", &[hidden(1_000)]),
];

struct Storage;

const BAR: [f32; 2] = [7.0, 49.0];
const BAR_SIZE: [f32; 2] = [162.0, 5.0];
/// The buttons: where they are, how wide, and how many levels they move.
const BUTTONS: [(f32, f32, i32); 4] = [
    (45.0, 12.0, 1),
    (60.0, 17.0, 10),
    (78.0, 24.0, 100),
    (106.0, 26.0, i32::MAX),
];
const ROWS: [f32; 2] = [16.0, 56.0];

impl Job for Storage {
    fn tick(&self, _: &mut Shift<'_>) {}

    fn draw(&self, _: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        let held = i64::from(look.tanks.first().copied().unwrap_or(0));
        let full = rules::level(i64::from(look.works.tanks[0].room) / POINT);
        // As the player's own bar: it fills evenly by levels.
        let levels = rules::level(held / POINT);
        let wide = rules::bar(levels as i32, full as i32, BAR_SIZE[0] as i32);
        gui::xp_bar(
            draw,
            look.origin,
            BAR,
            wide.max(if held > 0 { 1.0 } else { 0.0 }),
        );
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        if !gui::over(at, BAR, BAR_SIZE) {
            return Vec::new();
        }
        let room = look.works.tanks[0].room;
        let held = look.tanks.first().copied().unwrap_or(0);
        let levels = [held, room].map(|amount| {
            let level = rules::level(i64::from(amount) / POINT);
            rules::grouped(level as i32)
        });
        let words = [rules::bucket(held), rules::bucket(room)];
        vec![
            gui::tip(host, "xp_storage.amount", &[&levels[0], &levels[1]]),
            gui::tip(
                host,
                "fluid_meter.content_amount.txt",
                &[&words[0], &words[1]],
            ),
        ]
    }

    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, at: [f32; 2], _: bool) -> Option<i32> {
        let row = ROWS.iter().position(|&y| (y..y + 14.0).contains(&at[1]))?;
        let nth = BUTTONS
            .iter()
            .position(|&(x, width, _)| (x..x + width).contains(&at[0]))?;
        Some(FIRST_BUTTON + (row * BUTTONS.len() + nth) as i32)
    }

    fn button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
        works: &'static Works,
    ) {
        let nth = usize::try_from(event.context.id - FIRST_BUTTON).unwrap_or(usize::MAX);
        let (row, nth) = (nth / BUTTONS.len(), nth % BUTTONS.len());
        let Some(player) = host.player(event.context.player).filter(|_| row < 2) else {
            return;
        };
        let room = works.tanks[0].room;
        let mut tanks = works::read_tanks(&event.entity.nbt, 1);
        let has = tanks[0].as_ref().map_or(0, |tank| tank.1);
        let levels = BUTTONS[nth].2;
        let has = if row == 0 {
            has + take(host, player, levels, room - has)
        } else {
            has - give(host, player, levels, has)
        };
        tanks[0] = (has > 0).then(|| (LIQUID_XP.to_owned(), has));
        works::write_tanks(&mut event.entity.nbt, &tanks);
    }

    fn lines(&self, works: &Works) -> Vec<(&'static str, String)> {
        let levels = rules::level(i64::from(works.tanks[0].room) / POINT);
        let levels = rules::grouped(levels as i32);
        vec![("xp_storage_capacity.txt", levels)]
    }
}

/// Takes up to `levels` off the player, as many as `room` millibuckets hold: how much that is.
fn take(host: &mut dyn ServerHost, player: PlayerRef, levels: i32, room: i32) -> i32 {
    let Some(has) = player.experience(host) else {
        return 0;
    };
    let worth = |level: i32| rules::worth(level.into(), has.progress);
    let now = worth(has.level);
    let room = i64::from(room.max(0));
    let mut off = levels.min(has.level);
    // The way to the next level goes with the last one.
    if levels > has.level && now * POINT <= room {
        player.give_levels(host, -has.level - 1);
        return (now * POINT) as i32;
    }
    while off > 0 && (now - worth(has.level - off)) * POINT > room {
        off -= 1;
    }
    if off <= 0 || !player.give_levels(host, -off) {
        return 0;
    }
    ((now - worth(has.level - off)) * POINT) as i32
}

/// Gives the player up to `levels` out of `held` millibuckets: how much went.
fn give(host: &mut dyn ServerHost, player: PlayerRef, levels: i32, held: i32) -> i32 {
    let Some(has) = player.experience(host) else {
        return 0;
    };
    let now = rules::worth(has.level.into(), has.progress);
    let most = i64::from(held) / POINT;
    let want = rules::worth(
        i64::from(has.level) + i64::from(levels.min(20_000)),
        has.progress,
    );
    let points = (want - now).min(most).max(0);
    if points == 0 || !player.give_experience_points(host, points as u32) {
        return 0;
    }
    (points * POINT) as i32
}

const DRAIN: &str = "xp_drain";

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(&crate::id(DRAIN));
    r.block_part(block, Facing);
    let kind = r.block_entity_type(DRAIN).blocks(&[DRAIN]).build();
    r.block_entity_part(&kind, Drain)
        .expect("the drain is this mod's block entity type");
}

struct Drain;

#[mod_api::horizon_part]
impl BlockPart for Drain {}

/// Pours `points` into the block below, or only tries: how much went.
fn pour(
    host: &mut dyn ServerHost,
    level: LevelRef,
    below: [i32; 3],
    points: i64,
    really: bool,
) -> i32 {
    let Ok(amount) = u32::try_from(points * POINT) else {
        return 0;
    };
    let Some(tanks) = level.capability(host, &FLUIDS, below, Some(Direction::Up)) else {
        return 0;
    };
    let Some(fluid) = fluids::resource(&*host, LIQUID_XP) else {
        return 0;
    };
    let went = host.transaction(|host, tx| {
        let went = tanks.insert_any(host, tx, &fluid, amount).min(amount);
        if really { Ok(went) } else { Err(went) }
    });
    went.unwrap_or_else(|went| went) as i32
}

#[mod_api::horizon_part]
impl BlockEntityPart for Drain {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let [x, y, z] = event.pos;
        let below = [x, y - 1, z];
        let low = event.pos.map(f64::from);
        let high = [low[0] + 1.0, low[1] + 0.5, low[2] + 1.0];
        // Most of the time nobody is there.
        let there = level.entities_in(host, low, high).unwrap_or_default();
        if there.is_empty() {
            return;
        }
        let dimension = host.dimension().to_owned();
        for orb in host.experience_orbs(&dimension, low, high) {
            let points = i64::from(orb.value.max(0)) * i64::from(orb.count.max(1));
            if i64::from(pour(host, level, below, points, false)) == points * POINT
                && let Some(entity) = host.entity(orb.id)
                && entity.discard(host)
            {
                pour(host, level, below, points, true);
            }
        }
        for player in host.players().server_players() {
            if !there.contains(&player.entity()) || player.is_spectator(host) == Some(true) {
                continue;
            }
            let room = pour(host, level, below, 1_000_000, false);
            let taken = take(host, player, 1, room);
            if taken > 0 {
                pour(host, level, below, i64::from(taken) / POINT, true);
            }
        }
    }
}
