//! The auto crafters: patterns that show what to make, and an inventory they make it in.
use mod_api::{
    BlockEntityRef, ClientHost, DrawContext, Host, ITEMS, ItemResource, ItemStack, MenuButtonEvent,
    Registrar, ResourceHandler, ServerHost, Transaction,
};

use crate::accept::What;
use crate::crafting::{CELLS, Craft, Pattern};
use crate::modules::Kind::{self, Capacity, Efficiency, Ejector, Pulling, Speed};
use crate::nbt::{self, Compound, Tag, int, set};
use crate::recipes::{self, Side};
use crate::works::{FIRST_BUTTON, Job, Look, Role, Sheet, Shift, Slot, Works, slot};
use crate::{fill, gui, items, rules};

const ROW: usize = 9;

const fn slots<const COUNT: usize>() -> [Slot; COUNT] {
    let mut slots = [slot(0.0, 0.0, Role::Open(What::Any)); COUNT];
    let mut at = 0;
    while at < COUNT {
        slots[at].at = [
            8.0 + 18.0 * (at % ROW) as f32,
            75.0 + 18.0 * (at / ROW) as f32,
        ];
        at += 1;
    }
    slots
}

const fn sheet(name: &'static str, height: f32) -> Sheet {
    Sheet {
        name,
        size: [176.0, height],
        inventory: [8.0, height - 82.0],
    }
}

const MODULES: &[Kind] = &[Speed, Efficiency, Capacity, Ejector, Pulling];

pub static CRAFTERS: [Works; 3] = [
    Works {
        name: "auto_crafter",
        sheet: sheet("auto_crafter", 206.0),
        capacity: 2_048,
        into: 256,
        out: 0,
        slots: &slots::<18>(),
        tanks: &[],
        modules: MODULES,
        job: &Crafter {
            recipes: 1,
            reserved: 3,
            price: 2,
            ticks: 100,
        },
    },
    Works {
        name: "advanced_auto_crafter",
        sheet: sheet("advanced_auto_crafter", 224.0),
        capacity: 16_384,
        into: 1_024,
        out: 0,
        slots: &slots::<27>(),
        tanks: &[],
        modules: MODULES,
        job: &Crafter {
            recipes: 3,
            reserved: 5,
            price: 16,
            ticks: 50,
        },
    },
    // Only the number of recipes of this one is in the documents.
    Works {
        name: "elite_auto_crafter",
        sheet: sheet("elite_auto_crafter", 242.0),
        capacity: 131_072,
        into: 8_192,
        out: 0,
        slots: &slots::<36>(),
        tanks: &[],
        modules: MODULES,
        job: &Crafter {
            recipes: 7,
            reserved: 9,
            price: 64,
            ticks: 20,
        },
    },
];

pub struct Crafter {
    /// How many recipes it makes at once.
    recipes: usize,
    /// The first slots, where results are not put.
    reserved: usize,
    /// Energy in a tick for each ingredient.
    price: i32,
    ticks: i32,
}

const PATTERNS: &str = "patterns";
const RESULTS: &str = "results";
const CHOSEN: &str = "chosen";
const INDEX: &str = "recipe_index";
/// The switches, in the order of their boxes.
const SWITCHES: [&str; 3] = [
    "ignore_nbt",
    "secondary_extract_mode",
    "allow_output_overflow",
];
const BOXES: [[f32; 2]; 3] = [[158.0, 16.0], [158.0, 38.0], [158.0, 59.0]];
const CYCLE: [f32; 2] = [126.0, 16.0];
const NUMBER: [f32; 2] = [96.0, 16.0];
const ARROW: [f32; 2] = [89.0, 34.0];
const OUT: [f32; 2] = [124.0, 35.0];
const BOX: [f32; 2] = [12.0, 12.0];
const CYCLE_BUTTON: i32 = FIRST_BUTTON + CELLS as i32;
const NUMBER_BUTTON: i32 = CYCLE_BUTTON + 1;
const SWITCH_BUTTON: i32 = NUMBER_BUTTON + 1;

/// What the job shows: progress and time of the recipe on the screen, which one that is, how many
/// recipes fit its pattern, the switches, and which slots nothing may be taken from.
const PROGRESS: usize = 0;
const NTH: usize = 2;
const FITS: usize = 3;
const ON: usize = 4;
const HELD: usize = 5;

fn cell_at(cell: usize) -> [f32; 2] {
    [
        30.0 + 18.0 * (cell % 3) as f32,
        17.0 + 18.0 * (cell / 3) as f32,
    ]
}

fn stacks(host: &dyn Host, data: &Compound, key: &str, count: usize) -> Vec<Option<ItemStack>> {
    let list = match nbt::field(data, key) {
        Some(Tag::List(list)) => &list[..],
        _ => &[],
    };
    let read = |nth: usize| match list.get(nth)? {
        Tag::Compound(stack) if !stack.is_empty() => ItemStack::from_nbt(host, stack),
        _ => None,
    };
    (0..count).map(read).collect()
}

fn list(host: &dyn Host, stacks: &[Option<ItemStack>]) -> Tag {
    let stacks = stacks.iter().map(|stack| {
        let stack = stack.as_ref().and_then(|stack| stack.to_nbt(host));
        Tag::Compound(stack.unwrap_or_default())
    });
    Tag::List(stacks.collect())
}

fn chosen(nth: usize) -> String {
    format!("{CHOSEN}.{nth}")
}

fn progress(nth: usize) -> String {
    format!("recipe.progress.{nth}")
}

/// The recipe a pattern stands for: the one a player chose, or the first.
fn pick(crafts: &[Craft], chosen: Option<&str>) -> usize {
    let chosen = chosen.and_then(|id| crafts.iter().position(|craft| craft.id == id));
    chosen.unwrap_or(0)
}

/// The slots after making the recipe once, or none when something is missing or does not fit.
fn make(
    host: &dyn Host,
    slots: &[Option<ItemStack>],
    pattern: &Pattern,
    result: &ItemStack,
    from: usize,
    same: &dyn Fn(&dyn Host, &ItemStack, &ItemStack) -> bool,
) -> Option<Vec<Option<ItemStack>>> {
    let mut slots = slots.to_vec();
    let mut made = vec![result.clone()];
    for need in pattern.iter().flatten() {
        let slot = slots
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|stack| same(host, need, stack)))?;
        let split = slot.take()?.split(1);
        *slot = split.remainder;
        made.extend(items::remainder(host, &split.taken?));
    }
    for stack in made {
        if fill::store(host, &mut slots[from..], stack).is_some() {
            return None;
        }
    }
    Some(slots)
}

impl Crafter {
    fn patterns(&self, host: &dyn Host, data: &Compound) -> Vec<Pattern> {
        let all = stacks(host, data, PATTERNS, self.recipes * CELLS);
        let mut all = all.into_iter();
        (0..self.recipes)
            .map(|_| std::array::from_fn(|_| all.next().flatten()))
            .collect()
    }

    fn index(&self, data: &Compound) -> usize {
        int(data, INDEX).clamp(0, self.recipes as i32 - 1) as usize
    }
}

impl Job for Crafter {
    fn tick(&self, shift: &mut Shift<'_>) {
        let patterns = self.patterns(&*shift.host, shift.nbt);
        let shown = self.index(shift.nbt);
        let [ignores, all_but_inputs, overflow] = SWITCHES.map(|key| int(shift.nbt, key) != 0);
        let same = |host: &dyn Host, need: &ItemStack, stack: &ItemStack| {
            if ignores || items::is_tool(host, need) {
                need.item() == stack.item()
            } else {
                need.is_stackable_with(stack)
            }
        };
        let main = shift.works.slots.len();
        let ticks = shift.effects.ticks(self.ticks);
        let mut results = Vec::with_capacity(self.recipes);
        let mut show = vec![0, ticks, shown as i32, 0, 0];
        for (nth, pattern) in patterns.iter().enumerate() {
            let crafts = if pattern.iter().all(Option::is_none) {
                Default::default()
            } else {
                recipes::book(&*shift.host, Side::Server).crafts(&*shift.host, pattern)
            };
            let id = nbt::text(shift.nbt, &chosen(nth));
            let result = crafts.get(pick(&crafts, id.as_deref()));
            let result = result.map(|craft| craft.result.clone());
            let key = progress(nth);
            let mut done = shift.number(&key);
            let from = if overflow { 0 } else { self.reserved };
            let next = result.as_ref().filter(|_| shift.on).and_then(|result| {
                make(
                    &*shift.host,
                    &shift.items[..main],
                    pattern,
                    result,
                    from,
                    &same,
                )
            });
            match next {
                None => done = 0,
                Some(next) => {
                    let count = pattern.iter().flatten().count() as i32;
                    let price = shift.effects.price(self.price * count);
                    if shift.pay(price) {
                        done += 1;
                        if done >= ticks {
                            done = 0;
                            shift.items[..main].clone_from_slice(&next);
                            shift.touched = true;
                        }
                    }
                }
            }
            shift.set(&key, done);
            if nth == shown {
                show[PROGRESS] = done;
                show[FITS] = crafts.len() as i32;
            }
            results.push(result);
        }
        for (nth, key) in SWITCHES.iter().enumerate() {
            show[ON] |= i32::from(shift.number(key) != 0) << nth;
        }
        // What hoppers, pipes and the ejector leave alone.
        let leftovers = patterns.iter().flatten().flatten();
        let leftovers = leftovers.filter_map(|stack| items::remainder(&*shift.host, stack));
        let leftovers: Vec<ItemStack> = leftovers.collect();
        let mut held = [0_i32; 2];
        for (at, stack) in shift.items[..main].iter().enumerate() {
            let Some(stack) = stack else { continue };
            let mut needs = patterns.iter().flatten().flatten();
            let is_input = needs.any(|need| same(&*shift.host, need, stack));
            let mut made = results.iter().flatten().chain(&leftovers);
            let is_made = made.any(|made| made.item() == stack.item());
            if is_input || !(all_but_inputs || is_made) {
                held[at / 18] |= 1 << (at % 18);
            }
        }
        show.extend(held);
        shift.show = show;
        let results = list(&*shift.host, &results);
        if nbt::field(shift.nbt, RESULTS) != Some(&results) {
            shift.nbt.insert(RESULTS.into(), results);
            shift.touched = true;
            shift.host.block_entity_sync(shift.pos);
        }
    }

    fn synced(&self) -> &'static [&'static str] {
        &[PATTERNS, RESULTS]
    }

    fn may_leave(&self, shift: &Shift<'_>, slot: usize) -> bool {
        let held = shift.show.get(HELD + slot / 18).copied().unwrap_or(-1);
        held & 1 << (slot % 18) == 0
    }

    /// Pulls in only what a pattern asks for.
    fn wants(&self, host: &dyn Host, data: &Compound, stack: &ItemStack) -> bool {
        let patterns = stacks(host, data, PATTERNS, self.recipes * CELLS);
        let mut patterns = patterns.iter().flatten();
        patterns.any(|need| need.item() == stack.item())
    }

    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, look: &Look<'_>) {
        gui::arrow(
            draw,
            look.origin,
            ARROW,
            look.number(PROGRESS),
            look.number(1),
        );
        let nth = look.number(NTH).clamp(0, self.recipes as i32 - 1) as usize;
        let data = gui::known(host, gui::seen());
        let patterns = stacks(host, &data, PATTERNS, self.recipes * CELLS);
        for cell in 0..CELLS {
            if let Some(stack) = &patterns[nth * CELLS + cell] {
                gui::item(draw, look.origin, stack, cell_at(cell));
            }
        }
        if let Some(result) = &stacks(host, &data, RESULTS, self.recipes)[nth] {
            gui::item(draw, look.origin, result, OUT);
        }
        for (nth, at) in BOXES.into_iter().enumerate() {
            let on = look.number(ON) >> nth & 1 != 0;
            if nth == 1 {
                // The box of the two ways to extract holds a digit.
                gui::digit(draw, look.origin, at, if on { 2 } else { 1 });
            } else if on {
                gui::tick_mark(draw, look.origin, at);
            }
        }
        if self.recipes > 1 {
            gui::digit(draw, look.origin, NUMBER, nth + 1);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, look: &Look<'_>, at: [f32; 2]) -> Vec<String> {
        let tip = |key: &str, words: &[&str]| gui::tip(host, &format!("auto_crafter.{key}"), words);
        let nth = look.number(NTH).clamp(0, self.recipes as i32 - 1) as usize;
        if gui::over(at, CYCLE, BOX) && look.number(FITS) > 1 {
            return vec![tip("cycle_through_recipes", &[])];
        }
        if self.recipes > 1 && gui::over(at, NUMBER, BOX) {
            return vec![tip("recipe_index", &[&(nth + 1).to_string()])];
        }
        if let Some(nth) = BOXES.iter().position(|&place| gui::over(at, place, BOX)) {
            let on = look.number(ON) >> nth & 1 != 0;
            let key = match nth {
                0 => "cbx.ignore_nbt",
                1 if on => "cbx.extract_mode.2",
                1 => "cbx.extract_mode.1",
                _ => "cbx.allow_output_overflow",
            };
            return vec![tip(key, &[])];
        }
        let data = gui::known(host, gui::seen());
        let stack = if gui::over(at, OUT, [16.0; 2]) {
            stacks(host, &data, RESULTS, self.recipes)[nth].clone()
        } else {
            let cell = (0..CELLS).find(|&cell| gui::over(at, cell_at(cell), [16.0; 2]));
            cell.and_then(|cell| {
                stacks(host, &data, PATTERNS, self.recipes * CELLS)[nth * CELLS + cell].clone()
            })
        };
        stack.iter().map(|stack| host.hover_name(stack)).collect()
    }

    fn click(&self, _: &dyn ClientHost, _: &Look<'_>, at: [f32; 2], _: bool) -> Option<i32> {
        if let Some(cell) = (0..CELLS).find(|&cell| gui::over(at, cell_at(cell), [16.0; 2])) {
            return Some(FIRST_BUTTON + cell as i32);
        }
        if gui::over(at, CYCLE, BOX) {
            return Some(CYCLE_BUTTON);
        }
        if self.recipes > 1 && gui::over(at, NUMBER, BOX) {
            return Some(NUMBER_BUTTON);
        }
        let nth = BOXES.iter().position(|&place| gui::over(at, place, BOX))?;
        Some(SWITCH_BUTTON + nth as i32)
    }

    fn button(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuButtonEvent<'_>,
        _: &'static Works,
    ) {
        let data = &mut event.entity.nbt;
        let index = self.index(data);
        let id = event.context.id;
        match id {
            CYCLE_BUTTON => {
                let pattern = self.patterns(&*host, data).swap_remove(index);
                let crafts = recipes::book(&*host, Side::Server).crafts(&*host, &pattern);
                let now = pick(&crafts, nbt::text(data, &chosen(index)).as_deref());
                if let Some(next) = crafts.get((now + 1) % crafts.len().max(1)) {
                    let id = Tag::String(next.id.as_str().into());
                    data.insert(chosen(index).as_str().into(), id);
                    set(data, &progress(index), 0);
                }
            }
            NUMBER_BUTTON => set(data, INDEX, ((index + 1) % self.recipes) as i32),
            SWITCH_BUTTON.. => {
                if let Some(key) = SWITCHES.get((id - SWITCH_BUTTON) as usize) {
                    let on = int(data, key);
                    set(data, key, i32::from(on == 0));
                }
            }
            FIRST_BUTTON..CYCLE_BUTTON => {
                let cell = (id - FIRST_BUTTON) as usize;
                let mut patterns = stacks(&*host, data, PATTERNS, self.recipes * CELLS);
                patterns[index * CELLS + cell] = event.carried.clone().and_then(|mut stack| {
                    stack.set_count(1).ok()?;
                    Some(stack)
                });
                let patterns = list(&*host, &patterns);
                data.insert(PATTERNS.into(), patterns);
                set(data, &progress(index), 0);
                host.block_entity_sync(event.context.pos);
            }
            _ => {}
        }
    }

    fn lines(&self, _: &Works) -> Vec<(&'static str, String)> {
        vec![("auto_crafter.txt.shift.1", rules::fe(self.price))]
    }
}

pub fn register(r: &mut dyn Registrar) {
    for works in &CRAFTERS {
        let block = r.block_key(&crate::id(works.name));
        let slots = works.slots.len();
        r.block_capability_before_game(&ITEMS, &block, move |host, _, _, entity| {
            let entity = entity?;
            entity.data_slots(host).filter(|data| data.len() > 5)?;
            Some(Box::new(Chest { entity, slots }) as Box<dyn ResourceHandler<ItemResource>>)
        });
    }
}

/// The inventory as pipes and hoppers see it: inputs stay in.
struct Chest {
    entity: BlockEntityRef,
    slots: usize,
}

/// Where the job's numbers start in the menu's.
const HEAD: usize = 5;

impl Chest {
    fn there(&self, host: &dyn Host, slot: usize) -> Option<ItemStack> {
        self.entity.item_slot(host, slot as u32).ok().flatten()
    }
}

impl ResourceHandler<ItemResource> for Chest {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        self.slots
    }

    fn resource(&self, host: &mut dyn ServerHost, slot: usize) -> Option<ItemResource> {
        self.there(host, slot).map(|stack| ItemResource::of(&stack))
    }

    fn amount(&self, host: &mut dyn ServerHost, slot: usize) -> u32 {
        self.there(host, slot).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, _: usize, item: &ItemResource) -> u32 {
        fill::most(host, item.as_stack())
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        slot: usize,
        item: &ItemResource,
        most: u32,
    ) -> u32 {
        let there = self.there(host, slot);
        let has = there.as_ref().map_or(0, ItemStack::count);
        let alike = |there: &ItemStack| there.is_stackable_with(item.as_stack());
        let room = fill::most(host, item.as_stack()).saturating_sub(has);
        let went = most.min(room);
        if slot >= self.slots || went == 0 || !there.as_ref().is_none_or(alike) {
            return 0;
        }
        let mut stack = item.as_stack().clone();
        let done = stack.set_count(has + went).is_ok()
            && self
                .entity
                .set_item_slot(host, tx, slot as u32, Some(stack))
                .is_ok();
        if done { went } else { 0 }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        slot: usize,
        item: &ItemResource,
        most: u32,
    ) -> u32 {
        let data = self.entity.data_slots(host).unwrap_or_default();
        let held = data.get(HEAD + HELD + slot / 18).copied().unwrap_or(-1);
        let Some(there) = self.there(host, slot) else {
            return 0;
        };
        if held & 1 << (slot % 18) != 0 || !there.is_stackable_with(item.as_stack()) {
            return 0;
        }
        let split = there.split(most);
        let went = split.taken.map_or(0, |taken| taken.count());
        let done = went > 0
            && self
                .entity
                .set_item_slot(host, tx, slot as u32, split.remainder)
                .is_ok();
        if done { went } else { 0 }
    }
}
