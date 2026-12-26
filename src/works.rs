//! What every machine shares: energy whose room grows with modules, tanks, module slots, redstone and
//! comparator modes, moving items in and out by itself, and the screen around all that. A [`Job`] adds
//! what one kind of machine does.
use std::sync::{Mutex, PoisonError};

use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockEntityTickReply,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, CanPlaceItemEvent,
    ClientHost, Direction, DrawContext, ENERGY, EnergyHandler, HasAnalogOutputEvent, Host,
    HostTransaction as _, ITEMS, InteractionResult, ItemResource, ItemStack, LevelHost, LevelRef,
    MenuButtonEvent, MenuContainer, MenuPart, MenuSlotRulesEvent, ModContainer, ModFluidTanks,
    Registrar, Screen, ScreenClickEvent, ScreenDrawV2Event, ScreenEvent, ScreenTooltipEvent,
    ServerHost, StateForPlacementEvent, Transaction, UseItemOnEvent, fluid_util,
};

use crate::accept::{self, What};
use crate::modules::{self, Effects, Kind};
use crate::nbt::{self, Compound, Tag, int, set};
use crate::recipes::Side;
use crate::{energy, fill, gui, later, rules};

#[derive(Clone, Copy)]
pub enum Role {
    Takes(What),
    /// Takes one item at a time.
    One(What),
    /// A tool that stays and wears.
    Tool(What),
    Gives,
    /// For anything: the job says what may leave.
    Open(What),
    /// Of the one item in it, the ejector takes what is done.
    Holds(What),
}

#[derive(Clone, Copy)]
pub struct Slot {
    pub at: [f32; 2],
    pub role: Role,
}

pub const fn slot(x: f32, y: f32, role: Role) -> Slot {
    Slot { at: [x, y], role }
}

#[derive(Clone, Copy)]
pub struct Tank {
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub room: i32,
    pub takes: bool,
    pub gives: bool,
    pub only: &'static [&'static str],
}

/// The size of a screen and where the inventory starts on it.
#[derive(Clone, Copy)]
pub struct Sheet {
    pub name: &'static str,
    pub size: [f32; 2],
    pub inventory: [f32; 2],
}

pub const fn sheet(name: &'static str) -> Sheet {
    Sheet {
        name,
        size: gui::SIZE,
        inventory: [8.0, 84.0],
    }
}

pub const fn wide(name: &'static str) -> Sheet {
    Sheet {
        name,
        size: [230.0, 166.0],
        inventory: [35.0, 84.0],
    }
}

pub struct Works {
    pub name: &'static str,
    pub sheet: Sheet,
    pub capacity: i32,
    /// What it takes in, and gives out, in a tick.
    pub into: i32,
    pub out: i32,
    pub slots: &'static [Slot],
    pub tanks: &'static [Tank],
    pub modules: &'static [Kind],
    pub job: &'static dyn Job,
}

pub const METER: [f32; 2] = [8.0, 17.0];

/// The menu's numbers: first these, then each tank's amount, then what the job shows. The first is
/// also where energy is moved in and out between ticks.
const HEAD: usize = 5;
const CAPACITY: &str = "energy.capacity";
const REDSTONE: &str = "redstone_mode";
const COMPARATOR: &str = "comparator_mode";
const SIGNAL: &str = "signal";
const EJECTED: &str = "item_ejector.left";
const PULLED: &str = "item_pulling.left";

/// The buttons of the modes. A job's own start after them, a recipe list's from 100 on.
const MODES: [&str; 2] = [REDSTONE, COMPARATOR];
pub const FIRST_BUTTON: i32 = 10;

/// What one kind of machine does.
pub trait Job: Sync {
    fn tick(&self, shift: &mut Shift<'_>);
    /// The recipes listed beside its screen.
    fn list(&self) -> Option<&'static str> {
        None
    }
    fn draw(&self, _: &dyn ClientHost, _: &mut dyn DrawContext, _: &Look<'_>) {}
    fn tooltip(&self, _: &dyn ClientHost, _: &Look<'_>, _: [f32; 2]) -> Vec<String> {
        Vec::new()
    }
    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, _: [f32; 2], _: bool) -> Option<i32> {
        None
    }
    fn button(&self, _: &mut dyn ServerHost, _: &mut MenuButtonEvent<'_>, _: &'static Works) {}
    /// What its item's tooltip says: the text and the word in it.
    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        Vec::new()
    }
    /// What comparators read, when that is not one of the modes.
    fn signal(&self, _: &Shift<'_>) -> Option<i32> {
        None
    }
    /// What of its saved data players' games are told.
    fn synced(&self) -> &'static [&'static str] {
        &[]
    }
    /// Whether the ejector may take what is in a [`Role::Open`] slot.
    fn may_leave(&self, _: &Shift<'_>, _: usize) -> bool {
        true
    }
    /// Whether it pulls in such items by itself.
    fn wants(&self, _: &dyn Host, _: &Compound, _: &ItemStack) -> bool {
        true
    }
    /// Whether it can face up and down.
    fn tilts(&self) -> bool {
        false
    }
    /// Whether the ejector may take the item in a [`Role::Holds`] slot.
    fn is_done(&self, _: &mut dyn ServerHost, _: &ItemStack) -> bool {
        true
    }
}

/// What a screen is drawn from.
pub struct Look<'a> {
    pub works: &'static Works,
    pub origin: [f32; 2],
    /// What the job shows.
    pub show: &'a [i32],
    pub tanks: &'a [i32],
    pub energy: i32,
}

impl Look<'_> {
    pub fn number(&self, at: usize) -> i32 {
        self.show.get(at).copied().unwrap_or(0)
    }

    pub fn places(&self) -> Vec<[f32; 2]> {
        self.works.slots.iter().map(|slot| slot.at).collect()
    }
}

pub type Fluid = Option<(String, i32)>;

/// One tick of a machine.
pub struct Shift<'a> {
    pub host: &'a mut dyn ServerHost,
    pub level: LevelRef,
    pub pos: [i32; 3],
    pub works: &'static Works,
    pub items: &'a mut Vec<Option<ItemStack>>,
    pub nbt: &'a mut Compound,
    pub tanks: Vec<Fluid>,
    pub energy: i32,
    pub capacity: i32,
    pub into: i32,
    pub out: i32,
    pub effects: Effects,
    /// Whether redstone lets it work.
    pub on: bool,
    pub show: Vec<i32>,
    /// Whether something that is saved changed.
    pub touched: bool,
}

impl Shift<'_> {
    pub fn number(&self, key: &str) -> i32 {
        int(self.nbt, key)
    }

    pub fn set(&mut self, key: &str, number: i32) {
        if int(self.nbt, key) != number {
            set(self.nbt, key, number);
            self.touched = true;
        }
    }

    pub fn put(&mut self, slot: usize, stack: Option<ItemStack>) {
        self.items[slot] = stack;
        self.touched = true;
    }

    /// Whether `amount` of the fluid fits in the tank.
    pub fn has_room(&self, tank: usize, fluid: &str, amount: i32) -> bool {
        match &self.tanks[tank] {
            Some((there, has)) => there == fluid && has + amount <= self.works.tanks[tank].room,
            None => amount <= self.works.tanks[tank].room,
        }
    }

    pub fn holds(&self, tank: usize, fluid: &str, amount: i32) -> bool {
        amount <= 0
            || matches!(&self.tanks[tank], Some((there, has)) if there == fluid && *has >= amount)
    }

    /// Pours in as much as fits: how much.
    pub fn pour(&mut self, tank: usize, fluid: &str, amount: i32) -> i32 {
        let room = self.works.tanks[tank].room;
        let has = match &self.tanks[tank] {
            Some((there, _)) if there != fluid => return 0,
            Some((_, has)) => *has,
            None => 0,
        };
        let more = amount.min(room - has).max(0);
        if more > 0 {
            self.tanks[tank] = Some((fluid.to_owned(), has + more));
            self.touched = true;
        }
        more
    }

    pub fn drain(&mut self, tank: usize, amount: i32) {
        if amount <= 0 {
            return;
        }
        if let Some((_, has)) = &mut self.tanks[tank] {
            *has -= amount;
            if *has <= 0 {
                self.tanks[tank] = None;
            }
            self.touched = true;
        }
    }

    /// Pays `price` if it can.
    pub fn pay(&mut self, price: i32) -> bool {
        let paid = self.energy >= price;
        if paid {
            self.energy -= price;
        }
        paid
    }

    pub fn working(&mut self, on: bool) {
        later::set(&*self.host, self.level, self.pos, "working", on);
    }

    /// Hands energy to the blocks around.
    pub fn push(&mut self) {
        let most = self.energy.min(self.out);
        if most > 0 {
            self.energy -= energy::push(self.host, self.level, self.pos, most);
        }
    }
}

pub fn read_tanks(nbt: &Compound, count: usize) -> Vec<Fluid> {
    let list = match nbt::field(nbt, "fluids") {
        Some(Tag::List(list)) => &list[..],
        _ => &[],
    };
    let read = |at: usize| match list.get(at) {
        Some(Tag::Compound(tank)) => {
            let name = nbt::text(tank, "Fluid").filter(|name| name != "minecraft:empty")?;
            let amount = int(tank, "Amount");
            (amount > 0).then_some((name, amount))
        }
        _ => None,
    };
    (0..count).map(read).collect()
}

pub fn write_tanks(nbt: &mut Compound, tanks: &[Fluid]) {
    let tanks = tanks.iter().map(|tank| {
        let (name, amount) = match tank {
            Some((name, amount)) => (name.as_str(), *amount),
            None => ("minecraft:empty", 0),
        };
        let mut tag = Compound::new();
        tag.insert("Fluid".into(), Tag::String(name.into()));
        set(&mut tag, "Amount", amount);
        Tag::Compound(tag)
    });
    nbt.insert("fluids".into(), Tag::List(tanks.collect()));
}

pub fn register(r: &mut dyn Registrar, works: &'static Works) {
    let name = works.name;
    let id = crate::id(name);
    let block = r.block_key(&id);
    let kind = r.block_entity_type(name).blocks(&[name]).build();
    r.block_entity_part(&kind, Working(works))
        .expect("a machine is this mod's block entity type");
    let main = works.slots.len();
    let slots = main + works.modules.len();
    let these = |fits: fn(&Role) -> bool| -> Vec<usize> {
        let slots = works.slots.iter().enumerate();
        slots
            .filter(|(_, slot)| fits(&slot.role))
            .map(|(at, _)| at)
            .collect()
    };
    if slots == 0 {
        r.block_container(&block, energy::no_items(name));
    } else {
        r.menu_part(&id, Slots(works));
        let container = ModContainer {
            slots,
            faces: std::array::from_fn(|_| (0..main).collect()),
            inputs: these(|role| !matches!(role, Role::Gives)),
            outputs: these(|role| matches!(role, Role::Gives | Role::Open(_))),
            menu: Some(id),
        };
        r.block_container(&block, container);
    }
    if !works.tanks.is_empty() {
        let all: Vec<usize> = (0..works.tanks.len()).collect();
        let that = |fits: fn(&Tank) -> bool| -> Vec<usize> {
            all.iter()
                .copied()
                .filter(|&at| fits(&works.tanks[at]))
                .collect()
        };
        let mut tanks = ModFluidTanks::default();
        tanks.tanks = works.tanks.iter().map(|tank| tank.room).collect();
        tanks.inputs = that(|tank| tank.takes);
        tanks.outputs = that(|tank| tank.gives);
        let only = works.tanks.iter();
        tanks.filters = only
            .map(|tank| tank.only.iter().map(|&name| name.to_owned()).collect())
            .collect();
        tanks.faces = std::array::from_fn(|_| all.clone());
        r.block_fluids(&block, tanks);
    }
    if works.capacity > 0 {
        r.block_capability(&ENERGY, &block, |host, _, _, entity| {
            let entity = entity?;
            let ready = entity.data_slots(host)?.len() >= HEAD;
            ready.then(|| Box::new(Store(entity)) as Box<dyn EnergyHandler>)
        });
    }
}

/// A machine's energy between its ticks.
pub struct Store(pub BlockEntityRef);

impl Store {
    /// Energy, capacity, and what goes in and out in a tick.
    fn numbers(&self, host: &dyn Host) -> [i32; 4] {
        let data = self.0.data_slots(host).unwrap_or_default();
        std::array::from_fn(|at| data.get(at).copied().unwrap_or(0).max(0))
    }

    fn write(&self, host: &mut dyn ServerHost, energy: i32) -> bool {
        self.0.set_data_slot(host, 0, energy) == Ok(true)
    }
}

impl EnergyHandler for Store {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.numbers(host)[0].unsigned_abs()
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.numbers(host)[1].unsigned_abs()
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, most: u32) -> u32 {
        let [now, full, into, _] = self.numbers(host);
        let more = most
            .min(into.unsigned_abs())
            .min((full - now).max(0).unsigned_abs());
        if more > 0 && self.write(host, now + more as i32) {
            more
        } else {
            0
        }
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, most: u32) -> u32 {
        let [now, _, _, out] = self.numbers(host);
        let less = most.min(out.unsigned_abs()).min(now.unsigned_abs());
        if less > 0 && self.write(host, now - less as i32) {
            less
        } else {
            0
        }
    }
}

fn role(works: &Works, slot: usize) -> Option<(What, bool)> {
    if let Some(slot) = works.slots.get(slot) {
        return match slot.role {
            Role::Takes(what) | Role::Open(what) => Some((what, false)),
            Role::One(what) | Role::Tool(what) | Role::Holds(what) => Some((what, true)),
            Role::Gives => None,
        };
    }
    let kind = works.modules.get(slot.checked_sub(works.slots.len())?)?;
    Some((What::Module(*kind), true))
}

struct Slots(&'static Works);

#[mod_api::horizon_part]
impl MenuPart for Slots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        match role(self.0, event.slot) {
            Some((what, one)) => {
                event.may_place = accept::takes(host, Side::Client, what, event.stack);
                if one {
                    event.max_stack = 1;
                }
            }
            None => event.may_place = false,
        }
    }
}

struct Working(&'static Works);

#[mod_api::horizon_part]
impl BlockPart for Working {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let context = event.context;
        let facing = if self.0.job.tilts() {
            rules::tilted(context.yaw, context.pitch)
        } else {
            rules::facing(context.yaw)
        };
        let state = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(state))
    }

    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = level.block_entity_data_at(pos).unwrap_or_default();
        event.output = int(&data, SIGNAL).clamp(0, 15);
    }

    /// Buckets and the like, on the tanks.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if self.0.tanks.is_empty() {
            return None;
        }
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.entity().level(host)?;
        let moved = fluid_util::interact_with_fluid_handler(
            host, player, click.hand, level, click.pos, None,
        );
        moved.then_some(InteractionResult::SuccessServer)
    }
}

/// How full slots are, as comparators read a container.
fn fullness(host: &dyn Host, items: &[Option<ItemStack>]) -> i32 {
    let filled = items.iter().flatten();
    let full: f64 = filled
        .map(|stack| f64::from(stack.count()) / f64::from(fill::most(host, stack)))
        .sum();
    if full <= 0.0 {
        return 0;
    }
    1 + (full / items.len().max(1) as f64 * 14.0) as i32
}

fn signal(shift: &Shift<'_>) -> i32 {
    let works = shift.works;
    if let Some(signal) = works.job.signal(shift) {
        return signal;
    }
    match shift.number(COMPARATOR) {
        1 => {
            let has: i32 = shift.tanks.iter().flatten().map(|tank| tank.1).sum();
            rules::signal(has, works.tanks.iter().map(|tank| tank.room).sum())
        }
        2 => rules::signal(shift.energy, shift.capacity),
        _ => fullness(&*shift.host, &shift.items[..works.slots.len()]),
    }
}

/// Whole items to move this tick at `rate`; the rest is kept for the next ones.
fn due(shift: &mut Shift<'_>, key: &str, rate: f64) -> u32 {
    let had = shift.number(key);
    let left = had + (rate * 1_000.0) as i32;
    // Nothing piles up while there is nothing to move.
    let whole = left / 1_000;
    shift.set(key, left % 1_000);
    whole.max(0).unsigned_abs()
}

/// Puts items in the first block around that takes them.
fn eject(shift: &mut Shift<'_>) {
    if shift.effects.ejects <= 0.0 {
        return;
    }
    let mut most = due(shift, EJECTED, shift.effects.ejects);
    for at in 0..shift.works.slots.len() {
        let done = match shift.works.slots[at].role {
            Role::Gives => true,
            Role::Open(_) => shift.works.job.may_leave(shift, at),
            Role::Holds(_) => match shift.items[at].clone() {
                Some(stack) => shift.works.job.is_done(shift.host, &stack),
                None => false,
            },
            _ => false,
        };
        if most == 0 || !done {
            continue;
        }
        if let Some(stack) = shift.items[at].take() {
            let count = stack.count();
            let kept = stack.clone();
            let rest = send(shift.host, shift.level, shift.pos, stack, most);
            let left = rest.as_ref().map_or(0, ItemStack::count);
            most -= count - left;
            if left == count {
                shift.items[at] = Some(kept);
            } else {
                shift.put(at, rest);
            }
        }
    }
}

/// Hands up to `most` of a stack to the blocks around: what is left of it.
pub fn send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    stack: ItemStack,
    most: u32,
) -> Option<ItemStack> {
    let mut left = stack.count();
    let mut most = most.min(left);
    for way in Direction::ALL {
        if most == 0 {
            break;
        }
        let went = send_to(
            host,
            level,
            energy::beside(pos, way),
            way.opposite(),
            &stack,
            most,
        );
        left -= went;
        most -= went;
    }
    let mut stack = stack;
    (left > 0 && stack.set_count(left).is_ok()).then_some(stack)
}

/// Puts up to `most` of a stack in the block at `to`, by its `side`: how many went.
pub fn send_to(
    host: &mut dyn ServerHost,
    level: LevelRef,
    to: [i32; 3],
    side: Direction,
    stack: &ItemStack,
    most: u32,
) -> u32 {
    let Some(there) = level.capability(host, &ITEMS, to, Some(side)) else {
        return 0;
    };
    let item = ItemResource::of(stack);
    let went = host.transaction(|host, tx| {
        let mut went = 0;
        for at in 0..there.size(host) {
            if went >= most {
                break;
            }
            went += there
                .insert(host, tx, at, &item, most - went)
                .min(most - went);
        }
        Ok::<_, ()>(went)
    });
    went.unwrap_or(0)
}

/// Takes up to `most` of one kind of item that `wants` says how many of are wanted.
pub fn fetch(
    host: &mut dyn ServerHost,
    level: LevelRef,
    from: [i32; 3],
    side: Direction,
    wants: &mut dyn FnMut(&mut dyn ServerHost, &ItemStack) -> u32,
) -> Option<ItemStack> {
    let there = level.capability(host, &ITEMS, from, Some(side))?;
    for at in 0..there.size(host) {
        let Some(item) = there.resource(host, at) else {
            continue;
        };
        let want = wants(host, item.as_stack());
        if want == 0 {
            continue;
        }
        let got = host.transaction(|host, tx| match there.extract(host, tx, at, &item, want) {
            0 => Err(()),
            got => Ok(got.min(want)),
        });
        if let Ok(got) = got {
            let mut stack = item.as_stack().clone();
            return stack.set_count(got).is_ok().then_some(stack);
        }
    }
    None
}

/// Takes items the machine has a use for from the first block around that has some.
fn pull(shift: &mut Shift<'_>) {
    if shift.effects.pulls <= 0.0 {
        return;
    }
    let mut most = due(shift, PULLED, shift.effects.pulls);
    for at in 0..shift.works.slots.len() {
        let Some((what, one)) = role(shift.works, at) else {
            continue;
        };
        let there = shift.items[at].clone();
        if most == 0 || (one && there.is_some()) {
            continue;
        }
        let (job, nbt) = (shift.works.job, &*shift.nbt);
        for way in Direction::ALL {
            let from = energy::beside(shift.pos, way);
            let got = fetch(
                shift.host,
                shift.level,
                from,
                way.opposite(),
                &mut |host, stack| {
                    let room = if one { 1 } else { fill::most(host, stack) };
                    let has = there.as_ref().map_or(0, ItemStack::count);
                    let alike = there
                        .as_ref()
                        .is_none_or(|there| there.is_stackable_with(stack));
                    if alike
                        && has < room
                        && accept::takes(host, Side::Server, what, stack)
                        && job.wants(host, nbt, stack)
                    {
                        most.min(room - has)
                    } else {
                        0
                    }
                },
            );
            if let Some(got) = got {
                most -= got.count();
                let mut slot = shift.items[at].take();
                fill::put(&mut slot, got);
                shift.put(at, slot);
                break;
            }
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Working {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let slot = event.slot as usize;
        if slot >= self.0.slots.len() {
            return Some(false);
        }
        let (what, one) = role(self.0, slot)?;
        let free = !one || event.entity.items.get(slot).is_none_or(Option::is_none);
        Some(free && accept::ask(what, event.stack))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let works = self.0;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let entity = &mut *event.entity;
        // A world from before the machine had these slots.
        if entity.items.len() < works.slots.len() + works.modules.len() {
            return;
        }
        let effects = if works.modules.is_empty() {
            Effects::default()
        } else {
            Effects::of(host, &entity.items[works.slots.len()..])
        };
        let asked = asked(level, event.pos);
        if let Some(modes) = asked {
            for (mode, value) in MODES.into_iter().zip(modes) {
                set(&mut entity.nbt, mode, value);
            }
        }
        let saved = int(&entity.nbt, energy::KEY);
        let now = if entity.data.len() >= HEAD {
            entity.data[0]
        } else {
            saved
        };
        let mut before = read_tanks(&entity.nbt, works.tanks.len());
        let on = match int(&entity.nbt, REDSTONE) {
            0 => true,
            mode => host
                .level(host.dimension())
                .is_some_and(|level| level.has_neighbor_signal(host, event.pos) == (mode == 1)),
        };
        let mut shift = Shift {
            host,
            level,
            pos: event.pos,
            works,
            items: &mut entity.items,
            nbt: &mut entity.nbt,
            tanks: before.clone(),
            energy: now,
            capacity: effects.room(works.capacity),
            into: effects.room(works.into),
            out: effects.room(works.out),
            effects,
            on,
            show: Vec::new(),
            touched: asked.is_some(),
        };
        pull(&mut shift);
        works.job.tick(&mut shift);
        eject(&mut shift);
        // Taking a capacity module out loses what no longer fits.
        shift.energy = shift.energy.clamp(0, shift.capacity);
        let signal = signal(&shift);
        shift.set(SIGNAL, signal);
        if shift.energy != saved {
            let energy = shift.energy;
            shift.set(energy::KEY, energy);
        }
        let capacity = shift.capacity;
        shift.set(CAPACITY, capacity);
        let modes = shift.number(REDSTONE) | shift.number(COMPARATOR) << 2;
        let mut data = vec![shift.energy, shift.capacity, shift.into, shift.out, modes];
        data.extend(
            shift
                .tanks
                .iter()
                .map(|tank| tank.as_ref().map_or(0, |tank| tank.1)),
        );
        data.append(&mut shift.show);
        let (touched, tanks) = (shift.touched, shift.tanks);
        let mut other = false;
        if tanks != before {
            write_tanks(&mut entity.nbt, &tanks);
            other = tanks.len() != before.len();
            for (tank, was) in tanks.iter().zip(before.drain(..)) {
                other |= tank.as_ref().map(|tank| &tank.0) != was.as_ref().map(|was| &was.0);
            }
        }
        if touched || entity.data != data {
            entity.data = data;
            *event.reply = BlockEntityTickReply::Changed;
        }
        if other {
            // Players' games are told which fluids there are; the menu tells how much.
            host.block_entity_sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(fluids) = nbt::field(&event.entity.nbt, "fluids") {
            tag.insert("fluids".into(), fluids.clone());
        }
        for key in self.0.job.synced() {
            if let Some(value) = nbt::field(&event.entity.nbt, key) {
                tag.insert((*key).into(), value.clone());
            }
        }
        Some(tag)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let nth = usize::try_from(event.context.id).unwrap_or(usize::MAX);
        if let Some(mode) = MODES.get(nth) {
            if !self.0.modules.is_empty() {
                let next = next_mode(self.0, nth, int(&event.entity.nbt, mode));
                set(&mut event.entity.nbt, mode, next);
            }
            return;
        }
        self.0.job.button(host, event, self.0);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let works = self.0;
        let sheet = works.sheet;
        let mut slots: Vec<_> = works.slots.iter().map(|slot| Some(slot.at)).collect();
        slots.extend((0..works.modules.len()).map(|nth| Some(module_at(works, nth))));
        if slots.is_empty() {
            slots.push(None);
        }
        Some(Screen {
            width: sheet.size[0] + side_width(works),
            height: sheet.size[1],
            slots,
            inventory_x: sheet.inventory[0],
            inventory_y: sheet.inventory[1],
            own_labels: true,
            own_background: true,
            ..Screen::default()
        })
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let works = self.0;
        gui::see(event.pos);
        let (origin, data) = (event.origin, event.data);
        let look = look(works, data, origin);
        let draw = &mut *event.draw;
        gui::sheet(host, draw, origin, works.sheet, works.name);
        if works.capacity > 0 {
            let full = data.get(1).copied().unwrap_or(works.capacity);
            gui::meter(draw, origin, meter_at(works), look.energy, full);
        }
        let fluids = event.pos.map(|pos| fluids(host, pos, works.tanks.len()));
        for (at, tank) in works.tanks.iter().enumerate() {
            let amount = data.get(HEAD + at).copied().unwrap_or(0);
            let fluid = fluids.as_ref().and_then(|fluids| fluids[at].as_deref());
            let place = [tank.at[0], tank.at[1], tank.size[0], tank.size[1]];
            gui::fluid_in(draw, origin, place, fluid, amount, tank.room);
        }
        side(host, draw, &look, data.get(4).copied().unwrap_or(0));
        works.job.draw(host, draw, &look);
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let (works, at) = (self.0, event.at);
        let look = look(works, event.data, [0.0; 2]);
        let number = |at: usize| event.data.get(at).copied().unwrap_or(0);
        if works.capacity > 0 {
            let line = gui::meter_line(host, at, meter_at(works), look.energy, number(1));
            event.lines.extend(line);
        }
        for (nth, tank) in works.tanks.iter().enumerate() {
            if gui::over(at, tank.at, tank.size) {
                let amount = number(HEAD + nth);
                let words = [rules::bucket(amount), rules::bucket(tank.room)];
                event.lines.push(gui::tip(
                    host,
                    "fluid_meter.content_amount.txt",
                    &[&words[0], &words[1]],
                ));
            }
        }
        event.lines.extend(side_line(host, works, at, number(4)));
        event.lines.extend(works.job.tooltip(host, &look, at));
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let works = self.0;
        if !works.modules.is_empty()
            && let Some(nth) =
                (0..MODES.len()).find(|&nth| gui::over(event.at, mode_at(works, nth), [16.0; 2]))
        {
            return Some(nth as i32);
        }
        let look = look(works, event.data, [0.0; 2]);
        works.job.click(host, &look, event.at, event.right)
    }
}

fn look<'a>(works: &'static Works, data: &'a [i32], origin: [f32; 2]) -> Look<'a> {
    Look {
        works,
        origin,
        show: data.get(HEAD + works.tanks.len()..).unwrap_or(&[]),
        tanks: data.get(HEAD..HEAD + works.tanks.len()).unwrap_or(&[]),
        energy: data.first().copied().unwrap_or(0),
    }
}

/// Blocks that only hold energy show it in the middle.
fn meter_at(works: &Works) -> [f32; 2] {
    if works.sheet.name == "generic_energy" {
        [80.0, 17.0]
    } else {
        METER
    }
}

/// The names of the fluids in a machine, as this player's game knows them.
fn fluids(host: &dyn ClientHost, pos: [i32; 3], count: usize) -> Vec<Option<String>> {
    let level = host.level(host.dimension());
    let data = level.and_then(|level| host.block_entity(level, pos)?.data(host));
    let tanks = read_tanks(&data.unwrap_or_default(), count);
    tanks.into_iter().map(|tank| Some(tank?.0)).collect()
}

const COLUMN: f32 = 18.0;
const ROWS: usize = 6;

fn side_columns(works: &Works) -> usize {
    works.modules.len().div_ceil(ROWS).max(1)
}

/// The room beside the sheet for the module slots and the modes.
fn side_width(works: &Works) -> f32 {
    if works.modules.is_empty() {
        return 0.0;
    }
    (side_columns(works) as f32 * COLUMN + 10.0).max(28.0)
}

fn module_at(works: &Works, nth: usize) -> [f32; 2] {
    let [width, _] = works.sheet.size;
    let [column, row] = [nth / ROWS, nth % ROWS].map(|at| at as f32 * COLUMN);
    [width + 6.0 + column, 6.0 + row]
}

fn mode_at(works: &Works, nth: usize) -> [f32; 2] {
    let [width, height] = works.sheet.size;
    [width + 6.0, height - 40.0 + nth as f32 * COLUMN]
}

/// Comparators only read a machine's fluids when it has a tank.
fn next_mode(works: &Works, nth: usize, now: i32) -> i32 {
    let next = (now + 1).rem_euclid(3);
    if nth == 1 && next == 1 && works.tanks.is_empty() {
        2
    } else {
        next
    }
}

const MODE_ICONS: [[&str; 3]; 2] = [
    [
        "minecraft:gunpowder",
        "minecraft:redstone",
        "minecraft:redstone_torch",
    ],
    [
        "minecraft:chest",
        "minecraft:water_bucket",
        "minecraft:glowstone_dust",
    ],
];

fn side(host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>, modes: i32) {
    let works = look.works;
    if works.modules.is_empty() {
        return;
    }
    let [width, height] = works.sheet.size;
    let box_at = [look.origin[0] + width - 1.0, look.origin[1]];
    gui::board(draw, box_at, [side_width(works) + 1.0, height]);
    let menu = host.screen_menu();
    for (nth, kind) in works.modules.iter().enumerate() {
        let at = module_at(works, nth);
        gui::cell(draw, look.origin, at);
        let slot = works.slots.len() + nth;
        if menu.and_then(|menu| menu.slot(host, slot)) == Some(None)
            && let Some(stack) = first_module(host, *kind)
        {
            gui::ghost(draw, look.origin, &stack, at);
        }
    }
    for nth in 0..MODES.len() {
        let at = mode_at(works, nth);
        gui::raised(draw, look.origin, at);
        let icon = MODE_ICONS[nth][((modes >> (2 * nth)) & 3).min(2) as usize];
        if let Some(stack) = gui::stack(host, icon) {
            gui::item(draw, look.origin, &stack, at);
        }
    }
}

fn first_module(host: &dyn ClientHost, kind: Kind) -> Option<ItemStack> {
    let mut names = modules::names();
    let (name, ..) = names.find(|(_, of, _)| *of == kind)?;
    gui::stack(host, &crate::id(&name))
}

fn side_line(host: &dyn ClientHost, works: &Works, at: [f32; 2], modes: i32) -> Option<String> {
    let on = |place: [f32; 2]| gui::over(at, place, [16.0; 2]);
    if let Some(nth) = (0..works.modules.len()).find(|&nth| on(module_at(works, nth))) {
        let slot = modules::of(works.modules[nth]).slot;
        return Some(gui::tip(
            host,
            &format!("upgrade_module_modifier.slot.{slot}"),
            &[],
        ));
    }
    if works.modules.is_empty() {
        return None;
    }
    let nth = (0..MODES.len()).find(|&nth| on(mode_at(works, nth)))?;
    let names = [["ignore", "high", "low"], ["item", "fluid", "energy"]][nth];
    let name = names[((modes >> (2 * nth)) & 3).min(2) as usize];
    let key = format!("machine_configuration.{}.{name}", MODES[nth]);
    Some(gui::tip(host, &key, &[]))
}

/// The modes a machine configurator carries from one machine to the next.
pub fn modes(nbt: &Compound) -> [i32; 2] {
    MODES.map(|mode| int(nbt, mode).clamp(0, 2))
}

pub fn with_modes(modes: [i32; 2]) -> Compound {
    let mut nbt = Compound::new();
    for (mode, value) in MODES.into_iter().zip(modes) {
        set(&mut nbt, mode, value.clamp(0, 2));
    }
    nbt
}

type Asked = (LevelRef, [i32; 3], [i32; 2]);
static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

/// Gives a machine these modes in its next tick.
pub fn ask_modes(level: LevelRef, pos: [i32; 3], modes: [i32; 2]) {
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    asked.push((level, pos, modes));
}

fn asked(level: LevelRef, pos: [i32; 3]) -> Option<[i32; 2]> {
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let nth = asked
        .iter()
        .position(|&(there, at, _)| there == level && at == pos)?;
    Some(asked.swap_remove(nth).2)
}

pub fn clear() {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanks_are_saved_as_the_game_reads_them() {
        let mut nbt = Compound::new();
        assert_eq!(read_tanks(&nbt, 2), [None, None]);
        let tanks = [None, Some(("minecraft:lava".to_owned(), 250))];
        write_tanks(&mut nbt, &tanks);
        assert_eq!(read_tanks(&nbt, 2), tanks);
        assert_eq!(read_tanks(&nbt, 1), [None]);
    }

    #[test]
    fn modes_go_around() {
        let crusher = crate::machine::all()
            .find(|works| works.name == "crusher")
            .unwrap();
        let wet = crate::machine::all()
            .find(|works| !works.tanks.is_empty())
            .unwrap();
        let round = |works, nth| [0, 1, 2].map(|now| next_mode(works, nth, now));
        assert_eq!(round(crusher, 0), [1, 2, 0]);
        assert_eq!(round(crusher, 1), [2, 2, 0]);
        assert_eq!(round(wet, 1), [1, 2, 0]);
        assert_eq!(modes(&with_modes([2, 1])), [2, 1]);
    }
}
