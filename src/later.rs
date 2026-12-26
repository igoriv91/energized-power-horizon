//! Block states to change once the block entities have ticked: one that ticks is out of the world.
use std::sync::{Mutex, PoisonError};

use mod_api::{BlockUpdateFlags, HostBlockStates as _, LevelRef, NeighbourUpdate, ServerHost};

type Change = (LevelRef, [i32; 3], &'static str, &'static str, bool);
static CHANGES: Mutex<Vec<Change>> = Mutex::new(Vec::new());
static TOLD: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

/// Tells the blocks around that the signal of the one at `pos` changed.
pub fn tell(level: LevelRef, pos: [i32; 3]) {
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    told.push((level, pos));
}

/// Sets the block's property to `on`, when it is not already.
pub fn set(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], key: &'static str, on: bool) {
    put(host, level, pos, key, if on { "true" } else { "false" });
}

pub fn put(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    key: &'static str,
    value: &'static str,
) {
    push(host, level, pos, key, value, false);
}

/// As [`set`], for a block that gives a signal: the redstone beside it is told.
pub fn signal(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], key: &'static str, on: bool) {
    let value = if on { "true" } else { "false" };
    push(host, level, pos, key, value, true);
}

fn push(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    key: &'static str,
    value: &'static str,
    tells: bool,
) {
    let now = level.block_property(host, pos, key);
    if now.is_some_and(|now| now != value) {
        let mut changes = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        changes.push((level, pos, key, value, tells));
    }
}

pub fn run(host: &mut dyn ServerHost) {
    let changes = std::mem::take(&mut *CHANGES.lock().unwrap_or_else(PoisonError::into_inner));
    for (level, pos, key, value, tells) in changes {
        let state = level.block_state(host, pos);
        let state = state.and_then(|state| state.with(&host.block_states(), key, value).ok());
        let flags = if tells {
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS
        } else {
            BlockUpdateFlags::CLIENTS
        };
        if let Some(state) = state {
            let _ = level.set_block(host, pos, state, flags);
        }
    }
    let told = std::mem::take(&mut *TOLD.lock().unwrap_or_else(PoisonError::into_inner));
    for (level, pos) in told {
        if let Some(state) = level.block_state(host, pos) {
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
        }
    }
}

pub fn clear() {
    CHANGES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).clear();
}
