//! Item conveyor belts, and what loads, sorts, switches, splits and merges them.
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockSignalEvent, BlockState,
    BlockUpdateFlags, CanPlaceItemEvent, ClientHost, Direction, Host, HostBlockStates as _,
    IsSignalSourceEvent, ItemDisplayContext, ItemStack, LevelHost, LevelRef, MenuButtonEvent,
    ModContainer, Registrar, Screen, ScreenClickEvent, ScreenDrawV2Event, ScreenEvent,
    ScreenTooltipEvent, ServerHost, StateForPlacementEvent,
};

use crate::energy::beside;
use crate::nbt::{self, Compound, Tag, int, set};
use crate::power::{Tilts, turned, way_of};
use crate::storage::Facing;
use crate::{gui, later, rules, works};

/// Each kind of belt, and the ticks an item takes for one step, or for passing one of the machines.
const TIERS: [(&str, i64); 4] = [
    ("", 10),
    ("fast_", 6),
    ("express_", 2),
    // Not in the documents.
    ("turbo_", 1),
];
const BELT: &str = "item_conveyor_belt";
/// The places on a belt. The first is where items leave.
const PLACES: usize = 4;
const SHOWN: &str = "shown";
const MOVED: &str = "moved";
const MOVED_AT: &str = "moved_at";

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Loader,
    Sorter,
    Switch,
    Splitter,
    Merger,
}

const PARTS: [(&str, Part); 5] = [
    ("loader", Part::Loader),
    ("sorter", Part::Sorter),
    ("switch", Part::Switch),
    ("splitter", Part::Splitter),
    ("merger", Part::Merger),
];

/// Whether the block is a belt itself.
pub fn is_belt(name: &str) -> bool {
    name.strip_suffix(BELT)
        .is_some_and(|tier| TIERS.iter().any(|(known, _)| *known == tier))
}

/// Whether a click on the block opens a screen.
pub fn opens(name: &str) -> bool {
    let part = name
        .strip_suffix("_loader")
        .or(name.strip_suffix("_sorter"));
    part.is_some_and(is_belt)
}

pub fn register(r: &mut dyn Registrar) {
    for (tier, ticks) in TIERS {
        let name: &'static str = format!("{tier}{BELT}").leak();
        let block = r.block_key(&crate::id(name));
        r.block_part(block, Lies);
        let kind = r.block_entity_type(name).blocks(&[name]).build();
        r.block_entity_part(&kind, Belt { ticks })
            .expect("a belt is this mod's block entity type");
        r.block_container(
            &block,
            ModContainer {
                slots: PLACES,
                faces: std::array::from_fn(|_| (0..PLACES).rev().collect()),
                inputs: vec![PLACES - 1],
                outputs: (0..PLACES).collect(),
                menu: None,
            },
        );
        for (part_name, part) in PARTS {
            let name: &'static str = format!("{name}_{part_name}").leak();
            let block = r.block_key(&crate::id(name));
            if part == Part::Loader {
                r.block_part(block, Tilts);
            } else {
                r.block_part(block, Facing);
            }
            let kind = r.block_entity_type(name).blocks(&[name]).build();
            r.block_entity_part(&kind, Router { name, part, ticks })
                .expect("a belt's machine is this mod's block entity type");
            if part == Part::Sorter {
                r.block_part(block, Alarm);
            }
            // By side of the model: down, up, north, south, west, east.
            let mut container = ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![]),
                inputs: vec![0],
                outputs: vec![],
                menu: opens(name).then(|| crate::id(name)),
            };
            match part {
                Part::Loader => {
                    container.faces = std::array::from_fn(|_| vec![0]);
                    container.inputs.clear();
                    container.outputs.push(0);
                }
                Part::Merger => {
                    container.slots = 3;
                    container.inputs = vec![0, 1, 2];
                    for (slot, side) in [Direction::West, Direction::South, Direction::East]
                        .into_iter()
                        .enumerate()
                    {
                        container.faces[side as usize] = vec![slot];
                    }
                }
                _ => container.faces[Direction::North as usize] = vec![0],
            }
            r.block_container(&block, container);
            if part != Part::Loader {
                r.block_container_facing(&block, "facing");
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slope {
    Flat,
    Up,
    Down,
}

/// How a belt lies: its slope, and where its items go.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    slope: Slope,
    to: Direction,
}

const LINES: [(&str, Direction); 4] = [
    ("north_south", Direction::South),
    ("south_north", Direction::North),
    ("west_east", Direction::East),
    ("east_west", Direction::West),
];

fn line(state: &str) -> Option<Line> {
    let (slope, line) = if let Some(line) = state.strip_prefix("ascending_") {
        (Slope::Up, line)
    } else if let Some(line) = state.strip_prefix("descending_") {
        (Slope::Down, line)
    } else {
        (Slope::Flat, state)
    };
    let to = LINES.iter().find(|(name, _)| *name == line)?.1;
    Some(Line { slope, to })
}

fn line_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Line> {
    let name = level.block(host, pos)?.id(host);
    if !name
        .strip_prefix(crate::MOD)?
        .strip_prefix(':')
        .is_some_and(is_belt)
    {
        return None;
    }
    line(&level.block_property(host, pos, "facing")?)
}

/// The next slope of the belt at `pos`, once a wrench set it.
pub fn turn(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<&'static str> {
    let now = level.block_property(host, pos, "facing")?;
    let flat = now
        .trim_start_matches("ascending_")
        .trim_start_matches("descending_")
        .to_owned();
    let (next, word) = match line(&now)?.slope {
        Slope::Flat => (format!("ascending_{flat}"), "ascending"),
        Slope::Up => (format!("descending_{flat}"), "descending"),
        Slope::Down => (flat, "flat"),
    };
    let state = level.block_state(host, pos)?;
    let state = state.with(&host.block_states(), "facing", &next).ok()?;
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
    Some(word)
}

/// Runs the way its placer looks.
struct Lies;

#[mod_api::horizon_part]
impl BlockPart for Lies {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let line = match rules::facing(event.context.yaw) {
            "north" => "north_south",
            "south" => "south_north",
            "west" => "west_east",
            _ => "east_west",
        };
        let state = level.state_with_property(event.state, "facing", line)?;
        Some(Some(state))
    }
}

/// Puts one item on the belt that leads on from `pos` towards `way`, or with `any` in any block there.
/// `rises` is for what leaves at the upper end of a slope.
fn hand_on(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    way: Direction,
    rises: bool,
    any: bool,
    stack: &ItemStack,
) -> bool {
    let front = beside(pos, way);
    let places = if rises {
        [beside(front, Direction::Up), front]
    } else {
        [front, beside(front, Direction::Down)]
    };
    for (nth, to) in places.into_iter().enumerate() {
        let belt = line_at(&*host, level, to);
        let fits = match belt {
            // One that comes the other way takes nothing.
            Some(belt) if belt.to == way.opposite() => false,
            // One block lower only a belt that starts up here.
            Some(belt) => rises || nth == 0 || belt.slope == Slope::Down,
            None => any && (rises || nth == 0),
        };
        if fits && works::send_to(host, level, to, way.opposite(), stack, 1) > 0 {
            return true;
        }
    }
    false
}

/// Whether a belt leads on from `pos` towards `way`.
fn leads_on(host: &dyn Host, level: LevelRef, pos: [i32; 3], way: Direction) -> bool {
    let front = beside(pos, way);
    let level_belt = line_at(host, level, front).is_some_and(|belt| belt.to != way.opposite());
    let lower = line_at(host, level, beside(front, Direction::Down));
    level_belt || lower.is_some_and(|belt| belt.slope == Slope::Down && belt.to == way)
}

struct Belt {
    ticks: i64,
}

#[mod_api::horizon_part]
impl BlockPart for Belt {}

#[mod_api::horizon_part]
impl BlockEntityPart for Belt {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let slot = event.entity.items.get(event.slot as usize);
        Some(slot.is_none_or(Option::is_none))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let entity = &mut *event.entity;
        let empty = entity.items.iter().all(Option::is_none);
        let shown = !nbt::field(&entity.nbt, SHOWN).is_none_or(is_empty);
        if empty && !shown {
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let now = level.game_time(host).unwrap_or(0);
        let mut moved = 0;
        if now % self.ticks == 0 {
            if let Some(stack) = entity.items[0].clone()
                && let Some(line) = line_at(&*host, level, event.pos)
                && hand_on(
                    host,
                    level,
                    event.pos,
                    line.to,
                    line.slope == Slope::Up,
                    true,
                    &stack,
                )
            {
                entity.items[0] = stack.split(1).remainder;
                *event.reply = BlockEntityTickReply::Changed;
            }
            for at in 1..PLACES {
                if entity.items[at - 1].is_none() && entity.items[at].is_some() {
                    entity.items.swap(at - 1, at);
                    moved |= 1 << (at - 1);
                }
            }
        }
        let list = Tag::List(
            entity
                .items
                .iter()
                .map(|stack| {
                    let stack = stack.as_ref().and_then(|stack| {
                        let mut one = stack.clone();
                        one.set_count(1).ok()?;
                        one.to_nbt(&*host)
                    });
                    Tag::Compound(stack.unwrap_or_default())
                })
                .collect(),
        );
        if moved != 0 || nbt::field(&entity.nbt, SHOWN) != Some(&list) {
            entity.nbt.insert(SHOWN.into(), list);
            set(&mut entity.nbt, MOVED, moved);
            set(&mut entity.nbt, MOVED_AT, now as i32);
            *event.reply = BlockEntityTickReply::Changed;
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [SHOWN, MOVED, MOVED_AT] {
            if let Some(value) = nbt::field(&event.entity.nbt, key) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let nbt = &event.entity.nbt;
        let Some(Tag::List(list)) = nbt::field(nbt, SHOWN) else {
            return;
        };
        if is_empty(&Tag::List(list.clone())) {
            return;
        }
        let states = host.block_states();
        let state = event.state.property(&states, "facing").ok();
        let Some(line) = state.flatten().and_then(line) else {
            return;
        };
        let draw = &mut *event.draw;
        let since = (draw.game_time() as i32).wrapping_sub(int(nbt, MOVED_AT));
        let part = ((since as f32 + draw.partial()) / self.ticks as f32).clamp(0.0, 1.0);
        let moved = int(nbt, MOVED);
        let [ahead, _, along] = line.to.normal();
        for (at, stack) in list.iter().enumerate() {
            let Tag::Compound(stack) = stack else {
                continue;
            };
            let Some(stack) = ItemStack::from_nbt(host, stack) else {
                continue;
            };
            let slid = if moved & 1 << at == 0 {
                0.0
            } else {
                1.0 - part
            };
            // How far along the belt, from 0 where it starts to 1.
            let far = ((PLACES - 1 - at) as f32 + 0.5 - slid) / PLACES as f32;
            let high = match line.slope {
                Slope::Flat => 0.0,
                Slope::Up => far,
                Slope::Down => 1.0 - far,
            };
            let off = far - 0.5;
            draw.push();
            draw.translate([
                0.5 + off * ahead as f32,
                high + 0.1,
                0.5 + off * along as f32,
            ]);
            draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
            draw.scale([0.35; 3]);
            draw.item(&stack, ItemDisplayContext::Fixed, None, at as i32);
            draw.pop();
        }
    }
}

fn is_empty(list: &Tag) -> bool {
    match list {
        Tag::List(list) => list
            .iter()
            .all(|stack| matches!(stack, Tag::Compound(stack) if stack.is_empty())),
        _ => true,
    }
}

struct Router {
    name: &'static str,
    part: Part,
    ticks: i64,
}

/// The sorter's rows and what a row holds.
const ROWS: usize = 3;
const COLUMNS: usize = 5;
const PATTERNS: &str = "patterns";
const UNSORTED: &str = "unsorted";
/// The switches of each row: whether its items are the only ones let through, and whether only their
/// kind counts.
const ONLY: [&str; ROWS] = ["whitelist.0", "whitelist.1", "whitelist.2"];
const KIND: [&str; ROWS] = ["ignore_nbt.0", "ignore_nbt.1", "ignore_nbt.2"];
const ONLY_X: f32 = 136.0;
const KIND_X: f32 = 153.0;
const LABEL_X: f32 = 9.0;
const NEXT: &str = "next_output";
const CLOCK: &str = "ticks";

fn row_y(row: usize) -> f32 {
    17.0 + 18.0 * row as f32
}

fn pattern_at(nth: usize) -> [f32; 2] {
    [44.0 + 18.0 * (nth % COLUMNS) as f32, row_y(nth / COLUMNS)]
}

fn patterns(host: &dyn Host, data: &Compound) -> Vec<Option<ItemStack>> {
    let list = match nbt::field(data, PATTERNS) {
        Some(Tag::List(list)) => &list[..],
        _ => &[],
    };
    let read = |nth: usize| match list.get(nth)? {
        Tag::Compound(stack) => ItemStack::from_nbt(host, stack),
        _ => None,
    };
    (0..ROWS * COLUMNS).map(read).collect()
}

/// A switch, which is on or off until a player says otherwise.
fn is_on(data: &Compound, key: &str) -> bool {
    nbt::int_or(data, key, i32::from(key.starts_with("whitelist"))) != 0
}

/// Whether a row lets a stack through.
fn passes(items: &[Option<ItemStack>], only: bool, kind: bool, stack: &ItemStack) -> bool {
    let fits = items.iter().flatten().any(|item| {
        if kind {
            item.item() == stack.item()
        } else {
            item.is_stackable_with(stack)
        }
    });
    fits == only
}

/// The side of the block that is `side` of its model.
fn side_of(facing: Direction, side: Direction) -> Direction {
    let turns = match facing {
        Direction::East => 1,
        Direction::South => 2,
        Direction::West => 3,
        _ => 0,
    };
    turned(side, 0, turns)
}

/// The sides the outputs of the sorter and the splitter are on, seen in the model.
const OUTPUTS: [Direction; ROWS] = [Direction::East, Direction::South, Direction::West];

impl Router {
    /// Sends the one item on: whether it went.
    fn route(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        facing: Direction,
        nbt: &mut Compound,
        stack: &ItemStack,
    ) -> bool {
        match self.part {
            Part::Loader => hand_on(host, level, pos, facing, false, false, stack),
            Part::Merger => hand_on(host, level, pos, facing, false, false, stack),
            Part::Switch => {
                let powered = level.has_neighbor_signal(host, pos);
                let side = if powered {
                    Direction::West
                } else {
                    Direction::East
                };
                let to = side_of(facing, side);
                hand_on(host, level, pos, to, false, false, stack)
            }
            Part::Splitter => {
                let first = int(nbt, NEXT).rem_euclid(ROWS as i32) as usize;
                for nth in (0..ROWS).map(|nth| (first + nth) % ROWS) {
                    let to = side_of(facing, OUTPUTS[nth]);
                    if hand_on(host, level, pos, to, false, false, stack) {
                        set(nbt, NEXT, ((nth + 1) % ROWS) as i32);
                        return true;
                    }
                }
                false
            }
            Part::Sorter => {
                let items = patterns(&*host, nbt);
                let mut matched = false;
                for row in 0..ROWS {
                    let items = &items[row * COLUMNS..(row + 1) * COLUMNS];
                    let [only, kind] = [ONLY[row], KIND[row]].map(|key| is_on(nbt, key));
                    if !passes(items, only, kind, stack) {
                        continue;
                    }
                    matched = true;
                    let to = side_of(facing, OUTPUTS[row]);
                    if leads_on(&*host, level, pos, to) {
                        let went = hand_on(host, level, pos, to, false, false, stack);
                        set(nbt, UNSORTED, 0);
                        return went;
                    }
                }
                set(nbt, UNSORTED, i32::from(!matched));
                false
            }
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Router {}

#[mod_api::horizon_part]
impl BlockEntityPart for Router {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let slot = event.entity.items.get(event.slot as usize);
        Some(slot.is_none_or(Option::is_none))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let entity = &mut *event.entity;
        let facing = level.block_property(host, pos, "facing");
        let Some(facing) = facing.and_then(|facing| way_of(&facing)) else {
            return;
        };
        if self.part == Part::Switch {
            let powered = level.has_neighbor_signal(host, pos);
            later::set(host, level, pos, "powered", powered);
        }
        let mut data = Vec::new();
        if self.part == Part::Sorter {
            for row in 0..ROWS {
                let to = side_of(facing, OUTPUTS[row]);
                data.push(i32::from(leads_on(&*host, level, pos, to)));
                data.push(i32::from(is_on(&entity.nbt, ONLY[row])));
                data.push(i32::from(is_on(&entity.nbt, KIND[row])));
            }
        }
        let before = entity.nbt.clone();
        let waits = int(&entity.nbt, CLOCK);
        let held = entity.items.iter().any(Option::is_some);
        if waits > 0 {
            set(&mut entity.nbt, CLOCK, waits - 1);
        } else if held {
            let slots = entity.items.len();
            let first = int(&entity.nbt, "next_input").rem_euclid(slots as i32) as usize;
            for slot in (0..slots).map(|nth| (first + nth) % slots) {
                let Some(stack) = entity.items[slot].clone() else {
                    continue;
                };
                if self.route(host, level, pos, facing, &mut entity.nbt, &stack) {
                    entity.items[slot] = stack.split(1).remainder;
                    set(&mut entity.nbt, "next_input", ((slot + 1) % slots) as i32);
                    set(&mut entity.nbt, CLOCK, self.ticks as i32 - 1);
                    *event.reply = BlockEntityTickReply::Changed;
                }
                break;
            }
        } else if int(&entity.nbt, UNSORTED) != 0 {
            set(&mut entity.nbt, UNSORTED, 0);
        }
        // A loader takes the next item at once, so that it moves one in each of its turns.
        if self.part == Part::Loader
            && entity.items[0].is_none()
            && !level.has_neighbor_signal(host, pos)
        {
            let from = beside(pos, facing.opposite());
            let got = works::fetch(host, level, from, facing, &mut |_, _| 1);
            if got.is_some() {
                entity.items[0] = got;
                *event.reply = BlockEntityTickReply::Changed;
            }
        }
        if int(&before, UNSORTED) != int(&entity.nbt, UNSORTED) {
            later::tell(level, pos);
        }
        if entity.nbt != before || entity.data != data {
            entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(value) = nbt::field(&event.entity.nbt, PATTERNS) {
            tag.insert(PATTERNS.into(), value.clone());
        }
        Some(tag)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        if self.part != Part::Sorter {
            return;
        }
        let nbt = &mut event.entity.nbt;
        let nth = usize::try_from(event.context.id).unwrap_or(usize::MAX);
        if nth < ROWS * COLUMNS {
            let mut items = patterns(&*host, nbt);
            items[nth] = event.carried.clone().and_then(|mut stack| {
                stack.set_count(1).ok()?;
                Some(stack)
            });
            let list = items.iter().map(|stack| {
                let stack = stack.as_ref().and_then(|stack| stack.to_nbt(&*host));
                Tag::Compound(stack.unwrap_or_default())
            });
            let list = Tag::List(list.collect());
            nbt.insert(PATTERNS.into(), list);
            host.block_entity_sync(event.context.pos);
            return;
        }
        let switches = ONLY.iter().chain(&KIND);
        if let Some(key) = switches.copied().nth(nth - ROWS * COLUMNS) {
            let on = is_on(nbt, key);
            set(nbt, key, i32::from(!on));
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(match self.part {
            Part::Loader => vec![Some([80.0, 35.0])],
            _ => vec![None],
        }))
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        gui::see(event.pos);
        if self.part != Part::Sorter {
            gui::background(host, event.draw, event.origin, "generic_1x1", self.name);
            return;
        }
        gui::background(
            host,
            event.draw,
            event.origin,
            "item_conveyor_belt_sorter",
            self.name,
        );
        let on = |at: usize| event.data.get(at).is_some_and(|&on| on != 0);
        for row in 0..ROWS {
            let y = row_y(row);
            if on(3 * row) {
                let from = [22.0, 169.0 + 14.0 * row as f32, 30.0, 13.0];
                gui::sprite(event.draw, event.origin, from, [LABEL_X, y]);
            }
            if on(3 * row + 1) {
                let from = [13.0, 151.0, 11.0, 11.0];
                gui::sprite(event.draw, event.origin, from, [ONLY_X, y + 2.0]);
            }
            if on(3 * row + 2) {
                gui::tick_mark(event.draw, event.origin, [KIND_X, y + 2.0]);
            }
        }
        for (nth, stack) in known(host, event.pos).iter().enumerate() {
            if let Some(stack) = stack {
                gui::item(event.draw, event.origin, stack, pattern_at(nth));
            }
        }
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if self.part != Part::Sorter {
            return;
        }
        let on = |at: usize| event.data.get(at).is_some_and(|&on| on != 0);
        for row in 0..ROWS {
            let y = row_y(row) + 2.0;
            let mut line = |key: &str, words: &[&str]| {
                let key = format!("item_conveyor_belt_sorter.{key}");
                event.lines.push(gui::tip(host, &key, words));
            };
            if gui::over(event.at, [ONLY_X, y], [11.0; 2]) {
                let word = if on(3 * row + 1) {
                    "whitelist"
                } else {
                    "blacklist"
                };
                line(&format!("cbx.{word}"), &[]);
            } else if gui::over(event.at, [KIND_X, y], [11.0; 2]) {
                line("cbx.ignore_nbt", &[]);
            } else if gui::over(event.at, [LABEL_X, y - 2.0], [30.0, 13.0]) {
                let word = if on(3 * row) {
                    "connection"
                } else {
                    "no_connection"
                };
                let nth = (row + 1).to_string();
                line(&format!("label.output_connection.{word}"), &[&nth]);
            }
        }
        let items = known(host, gui::seen());
        let over = |nth: &usize| gui::over(event.at, pattern_at(*nth), [16.0; 2]);
        if let Some(stack) = (0..items.len())
            .find(over)
            .and_then(|nth| items[nth].as_ref())
        {
            event.lines.push(host.hover_name(stack));
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if self.part != Part::Sorter {
            return None;
        }
        let over = |nth: &usize| gui::over(event.at, pattern_at(*nth), [16.0; 2]);
        if let Some(nth) = (0..ROWS * COLUMNS).find(over) {
            return Some(nth as i32);
        }
        for row in 0..ROWS {
            let y = row_y(row) + 2.0;
            for (nth, x) in [ONLY_X, KIND_X].into_iter().enumerate() {
                if gui::over(event.at, [x, y], [11.0; 2]) {
                    return Some((ROWS * COLUMNS + nth * ROWS + row) as i32);
                }
            }
        }
        None
    }
}

/// The sorter's items, as this player's game knows them.
fn known(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> Vec<Option<ItemStack>> {
    let data = pos.and_then(|pos| {
        let level = host.level(host.dimension())?;
        host.block_entity(level, pos)?.data(host)
    });
    patterns(host, &data.unwrap_or_default())
}

/// Redstone, while an item fits none of the sorter's rows.
struct Alarm;

#[mod_api::horizon_part]
impl BlockPart for Alarm {
    fn is_signal_source(&self, _: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = level.block_entity_data_at(pos).unwrap_or_default();
        event.signal = if int(&data, UNSORTED) != 0 { 15 } else { 0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable::way_name;

    #[test]
    fn belts_are_read_from_their_state() {
        let ascending = line("ascending_west_east").unwrap();
        assert_eq!(
            ascending,
            Line {
                slope: Slope::Up,
                to: Direction::East
            }
        );
        assert_eq!(line("east_west").unwrap().to, Direction::West);
        assert_eq!(line("up"), None);
        for (name, way) in LINES {
            assert!(name.ends_with(way_name(way)));
        }
    }

    #[test]
    fn names_tell_belts_from_their_machines() {
        assert!(is_belt("item_conveyor_belt") && is_belt("turbo_item_conveyor_belt"));
        assert!(!is_belt("item_conveyor_belt_loader") && !is_belt("old_item_conveyor_belt"));
        assert!(opens("fast_item_conveyor_belt_sorter") && !opens("item_conveyor_belt_switch"));
    }

    #[test]
    fn outputs_turn_with_the_block() {
        // Its input faces south: what is to the east of the model is in the west.
        assert_eq!(side_of(Direction::South, OUTPUTS[0]), Direction::West);
        assert_eq!(side_of(Direction::East, Direction::North), Direction::East);
    }
}
