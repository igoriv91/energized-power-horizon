//! Teleporters, the matrices that link them, and the teleporter for the pocket.
use std::sync::{Mutex, PoisonError};

use mod_api::{
    BlockPart, BlockSignalEvent, ClientHost, Component, HostSide, HostTransaction as _,
    InteractionResult, IsSignalSourceEvent, ItemPart, ItemPlace, ItemStack, LevelHost, LevelRef,
    OnItemUseFirstEvent, PlayerRef, Registrar, ServerHost, Tag, Text, TooltipEvent, UseItemEvent,
};

use crate::accept::What;
use crate::devices::power_at;
use crate::energy::Held;
use crate::items::{self, GRAY, held};
use crate::modules::Kind::Capacity;
use crate::nbt::{self, Compound, int, set};
use crate::works::{Job, Role, Shift, Works, sheet, slot};
use crate::{gui, later, pocket};

pub const NAME: &str = "teleporter";
pub const POCKET: &str = "inventory_teleporter";
const MATRIX_ID: &str = "energizedpower:teleporter_matrix";
const MATRIX: &str = "teleporter_matrix";
pub const LINK: &str = "energizedpower:teleporter_link";
const CAPACITY: i32 = 8_388_608;
/// What a teleportation takes: not in the documents, so all of what a plain teleporter holds, as the
/// controllers of time and weather do.
const PRICE: i32 = CAPACITY;
const POWERED: &str = "powered";

pub static TELEPORTERS: [Works; 1] = [Works {
    name: NAME,
    sheet: sheet(NAME),
    capacity: CAPACITY,
    into: 65_536,
    out: 0,
    slots: &[slot(80.0, 35.0, Role::One(What::Is(MATRIX_ID)))],
    tanks: &[],
    modules: &[Capacity],
    job: &Teleporter,
}];

/// Where a matrix leads.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub pos: [i32; 3],
    pub dimension: String,
}

struct Link;

impl Component for Link {
    type Value = Target;
    fn id(&self) -> &str {
        LINK
    }
    fn decode(&self, value: &Tag) -> Option<Target> {
        let Tag::Compound(value) = value else {
            return None;
        };
        Some(Target {
            pos: ["x", "y", "z"].map(|axis| int(value, axis)),
            dimension: nbt::text(value, "dimension")?,
        })
    }
    fn encode(&self, target: Target) -> Tag {
        let mut value = Compound::new();
        for (axis, at) in ["x", "y", "z"].into_iter().zip(target.pos) {
            set(&mut value, axis, at);
        }
        let dimension = Tag::String(target.dimension.as_str().into());
        value.insert("dimension".into(), dimension);
        Tag::Compound(value)
    }
}

pub fn target(stack: &ItemStack) -> Option<Target> {
    stack.get(&Link)
}

/// Who asked to go, and from which teleporter.
type Asked = (LevelRef, [i32; 3], u128);
/// Who goes once the block entities have ticked, and the teleporter that paid for it.
type Going = (u128, Target, Option<(LevelRef, [i32; 3])>);
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());
static GOING: Mutex<Vec<Going>> = Mutex::new(Vec::new());
/// Teleporters that get back what they paid, as nobody went.
static BACK: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

pub fn clear() {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner).clear();
    GOING.lock().unwrap_or_else(PoisonError::into_inner).clear();
    BACK.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, key: &str, words: Vec<Text>) {
    let key = format!("tooltip.energizedpower.{key}");
    let _ = player.action_bar(host, Text::translate(key, words));
}

/// Why a player can't go there, as the end of a lang key.
fn refusal(
    host: &mut dyn ServerHost,
    from: Option<(LevelRef, [i32; 3])>,
    matrix: Option<&ItemStack>,
) -> Result<Target, &'static str> {
    let matrix = matrix.ok_or("no_teleporter_matrix")?;
    let target = target(matrix).ok_or("teleporter_matrix_not_bound")?;
    let level = host.level(&target.dimension);
    let level = level.ok_or("teleporter_matrix_invalid_dimension")?;
    if from == Some((level, target.pos)) {
        return Err("teleporter_self_position");
    }
    Ok(target)
}

/// Sends the players who may go: called once per tick, when every block entity is in its level.
pub fn run(host: &mut dyn ServerHost) {
    let going = std::mem::take(&mut *GOING.lock().unwrap_or_else(PoisonError::into_inner));
    for (player, target, from) in going {
        let player = host.player(player);
        let went = player.is_some_and(|player| go(host, player, &target));
        if let Some(from) = from.filter(|_| !went) {
            BACK.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(from);
        }
    }
}

/// Whether there is a teleporter; this loads the place.
fn is_there(host: &mut dyn ServerHost, target: &Target) -> bool {
    let Some(level) = host.level(&target.dimension) else {
        return false;
    };
    let [x, _, z] = target.pos;
    if !level.is_loaded(host, target.pos) && !level.load_chunk(host, [x >> 4, z >> 4]) {
        return false;
    }
    let block = level.block(host, target.pos);
    block.is_some_and(|block| block.id(host) == crate::id(NAME))
}

fn go(host: &mut dyn ServerHost, player: PlayerRef, target: &Target) -> bool {
    if !is_there(host, target) {
        let key = "teleporter.use.teleporter_matrix_no_teleporter";
        say(host, player, key, Vec::new());
        return false;
    }
    let [x, y, z] = target.pos.map(f64::from);
    let to = [x + 0.5, y + 1.0, z + 0.5];
    let entity = player.entity();
    let here = entity
        .level(host)
        .and_then(|level| level.dimension().id(host));
    let went = if here.as_deref() == Some(target.dimension.as_str()) {
        entity.teleport_to(host, to, None)
    } else {
        entity.teleport_to_level(host, &target.dimension, to, None)
    };
    if went && let Some(level) = host.level(&target.dimension) {
        let sound = "minecraft:entity.enderman.teleport";
        let _ = level.play_sound(host, sound, to, mod_api::SoundSource::Blocks, 1.0, 1.0);
    }
    went
}

/// A player pressed the key: they go if they stand on a teleporter.
pub fn pressed(host: &mut dyn ServerHost, player: PlayerRef) {
    let entity = player.entity();
    let (Some(level), Some(at)) = (entity.level(host), entity.position(host)) else {
        return;
    };
    let on = [at[0], at[1] - 0.1, at[2]].map(|side| side.floor() as i32);
    let is_one = level
        .block(host, on)
        .is_some_and(|block| block.id(host) == crate::id(NAME));
    if is_one && player.is_spectator(host) != Some(true) {
        ASKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((level, on, player.uuid()));
    }
}

struct Teleporter;

impl Job for Teleporter {
    fn tick(&self, shift: &mut Shift<'_>) {
        const LAST: &str = "last_signal";
        let here = (shift.level, shift.pos);
        BACK.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|paid| {
                let mine = *paid == here;
                if mine {
                    shift.energy = shift.energy.saturating_add(PRICE).min(shift.capacity);
                }
                !mine
            });
        let matrix = shift.items[0].clone();
        let leads = refusal(shift.host, Some(here), matrix.as_ref());
        let ready = leads.is_ok() && shift.energy >= PRICE;
        later::signal(&*shift.host, shift.level, shift.pos, POWERED, ready);

        let mut players: Vec<u128> = Vec::new();
        ASKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|&(level, pos, player)| {
                let mine = (level, pos) == here;
                if mine {
                    players.push(player);
                }
                !mine
            });
        // Its own signal does not count: that only goes out.
        let signal = power_at(&*shift.host, shift.level, shift.pos);
        if signal > 0 && shift.number(LAST) == 0 {
            players.extend(above(&*shift.host, shift.level, shift.pos));
        }
        shift.set(LAST, signal);
        for player in players {
            let refused = match &leads {
                Err(refused) => Some(*refused),
                Ok(_) if shift.energy < PRICE => Some("not_enough_energy"),
                Ok(target) => {
                    shift.energy -= PRICE;
                    GOING.lock().unwrap_or_else(PoisonError::into_inner).push((
                        player,
                        target.clone(),
                        Some(here),
                    ));
                    None
                }
            };
            if let Some((refused, player)) = refused.zip(shift.host.player(player)) {
                let key = format!("teleporter.use.{refused}");
                say(shift.host, player, &key, Vec::new());
            }
        }
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![
            ("teleporter.txt.shift.1", KEY_SHOWN.into()),
            ("teleporter.txt.shift.2", String::new()),
        ]
    }
}

/// The key, unless a player changed it.
pub const KEY: &str = "key.keyboard.g";
pub const KEY_SHOWN: &str = "G";

/// The players who stand on the block.
fn above(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<u128> {
    let [x, y, z] = pos.map(f64::from);
    let stands = |player: &PlayerRef| {
        let entity = player.entity();
        entity.level(host) == Some(level)
            && player.is_spectator(host) != Some(true)
            && entity.position(host).is_some_and(|at| {
                (x..x + 1.0).contains(&at[0])
                    && (y + 0.9..y + 2.0).contains(&at[1])
                    && (z..z + 1.0).contains(&at[2])
            })
    };
    let players = host.players().server_players();
    players
        .into_iter()
        .filter(stands)
        .map(|player| player.uuid())
        .collect()
}

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(&crate::id(NAME));
    r.block_part(block, Ready);
    let item = r.item_key(MATRIX_ID);
    r.item_part(item, Matrix);
    let item = r.item_key(&crate::id(POCKET));
    r.item_part(item, Pocket);
}

/// Redstone while it is ready.
struct Ready;

#[mod_api::horizon_part]
impl BlockPart for Ready {
    fn is_signal_source(&self, _: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        // Not through the block below, or it would read its own signal back.
        let on = !event.direct && level.state_property(event.state, POWERED) == Some("true");
        event.signal = if on { 15 } else { 0 };
    }
}

/// Whether a click on a block with this in the hand links it.
pub fn links(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|stack| stack.item().id(host) == MATRIX_ID)
        && host
            .local_player()
            .is_some_and(|player| player.is_secondary_use_active(host) == Some(true))
}

struct Matrix;

#[mod_api::horizon_part]
impl ItemPart for Matrix {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        if player.is_secondary_use_active(host) != Some(true) {
            return None;
        }
        let level = player.entity().level(host)?;
        let is_one = level.block(host, click.pos)?.id(host) == crate::id(NAME);
        let target = Target {
            pos: click.pos,
            dimension: level.dimension().id(host)?,
        };
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        items::change(host, &place, |stack| {
            let _ = stack.set(&Link, target);
        });
        let key = if is_one {
            "teleporter_matrix.set"
        } else {
            "teleporter_matrix.set.warning"
        };
        say(host, player, key, Vec::new());
        Some(InteractionResult::SuccessServer)
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        target(event.stack)?;
        let player = host.player(event.player)?;
        let place = ItemPlace::PlayerHand {
            player: event.player,
            hand: event.hand,
        };
        items::change(host, &place, |stack| stack.remove(&Link));
        say(host, player, "teleporter_matrix.cleared", Vec::new());
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let target = target(event.stack);
        let word = if target.is_some() {
            "linked"
        } else {
            "unlinked"
        };
        let tip = |key: &str| gui::tip(host, &format!("{MATRIX}.{key}"), &[]);
        let mut say = |line: String| event.lines.push((Text::literal(line), GRAY));
        say(tip("status") + &tip(&format!("status.{word}")));
        if let Some(target) = target {
            let [x, y, z] = target.pos;
            say(tip("location") + &format!("{x} {y} {z}"));
            say(tip("dimension") + &target.dimension);
        }
        let keys = [1, 2].map(|nth| format!("{MATRIX}.txt.shift.{nth}"));
        let lines = [0, 1].map(|nth| (keys[nth].as_str(), String::new()));
        items::detail(host, event, &lines);
    }
}

/// A teleporter in the hand.
struct Pocket;

#[mod_api::horizon_part]
impl ItemPart for Pocket {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        if player.is_secondary_use_active(host) == Some(true) {
            pocket::open(host, player, POCKET);
            return Some(InteractionResult::SuccessServer);
        }
        let place = ItemPlace::PlayerHand {
            player: event.player,
            hand: event.hand,
        };
        let matrix = pocket::contents(host, &place).into_iter().next().flatten();
        let has = held(event.stack);
        let refused = match refusal(host, None, matrix.as_ref()) {
            Err(refused) => Some(refused),
            Ok(_) if has < PRICE => Some("not_enough_energy"),
            // Paid only for a teleporter that is there.
            Ok(target) => {
                if is_there(host, &target) {
                    let paid = host.transaction(|host, tx| {
                        let paid = place.edit(host, tx, |stack| {
                            let _ = stack.set(&Held, has - PRICE);
                        });
                        if paid { Ok(()) } else { Err(()) }
                    });
                    if paid.is_ok() {
                        GOING.lock().unwrap_or_else(PoisonError::into_inner).push((
                            event.player,
                            target,
                            None,
                        ));
                    }
                    None
                } else {
                    Some("teleporter_matrix_no_teleporter")
                }
            }
        };
        if let Some(refused) = refused {
            say(
                host,
                player,
                &format!("teleporter.use.{refused}"),
                Vec::new(),
            );
        }
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        items::detail(
            host,
            event,
            &[
                ("inventory_teleporter.txt.shift.1", String::new()),
                ("inventory_teleporter.txt.shift.2", String::new()),
            ],
        );
    }
}

/// Copies a link in the crafting grid: one linked matrix and any number of others.
pub fn copied(cells: &[Option<ItemStack>]) -> Option<ItemStack> {
    let mut linked = None;
    let mut others = 0;
    for stack in cells.iter().flatten() {
        match target(stack) {
            Some(_) if linked.is_none() => linked = Some(stack),
            Some(_) => return None,
            None => others += 1,
        }
    }
    let mut made = linked?.clone();
    (others > 0 && made.set_count(others + 1).is_ok()).then_some(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_saved_whole() {
        let target = Target {
            pos: [-5, 64, 1_000_000],
            dimension: "minecraft:the_nether".into(),
        };
        assert_eq!(Link.decode(&Link.encode(target.clone())), Some(target));
        assert_eq!(Link.decode(&Tag::Compound(Compound::new())), None);
    }
}
