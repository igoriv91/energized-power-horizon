//! Block states to change once the block entities have ticked: one that ticks is out of the world.
use std::sync::{Mutex, PoisonError};

use mod_api::{BlockUpdateFlags, HostBlockStates as _, LevelRef, ServerHost};

type Change = (LevelRef, [i32; 3], &'static str, bool);
static CHANGES: Mutex<Vec<Change>> = Mutex::new(Vec::new());

/// Sets the block's property to `on`, when it is not already.
pub fn set(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], key: &'static str, on: bool) {
    if level
        .block_property(host, pos, key)
        .is_some_and(|now| (now == "true") != on)
    {
        let mut changes = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        changes.push((level, pos, key, on));
    }
}

pub fn run(host: &mut dyn ServerHost) {
    let changes = std::mem::take(&mut *CHANGES.lock().unwrap_or_else(PoisonError::into_inner));
    for (level, pos, key, on) in changes {
        let value = if on { "true" } else { "false" };
        let state = level.block_state(host, pos);
        let state = state.and_then(|state| state.with(&host.block_states(), key, value).ok());
        if let Some(state) = state {
            let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
        }
    }
}

pub fn clear() {
    CHANGES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}
