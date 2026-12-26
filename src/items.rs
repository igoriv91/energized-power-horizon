//! Batteries, the energy analyzer, hammers and cutters, and cutting wool into cable insulators.
use mod_api::{
    BlockKey, ClientHost, ComponentId, CraftingRemainderEvent, DispenseItemEvent, Dispensed,
    ENERGY, EnergyHandler, EquipmentSlot, Hand, Host, HostSide, HostTransaction, ITEM_ENERGY,
    InteractionResult, ItemBarEvent, ItemComponentEnergy, ItemKey, ItemPart, ItemPlace, ItemStack,
    LevelRef, OnItemUseFirstEvent, PlayerRef, Registrar, ServerHost, Text, TooltipEvent,
    Transaction, UseOnEvent,
};

use crate::cable::CABLES;
use crate::energy::{self, Held};
use crate::modules::{self, Kind};
use crate::storage::{BOXES, CREATIVE};
use crate::{gui, pipes, pocket, power, rules, silo, tanks, teleport, tools};

/// Each battery, what it holds and what it moves in a tick.
const BATTERIES: [(&str, i32, i32); 10] = [
    ("battery_1", 256, 2),
    ("battery_2", 1_024, 8),
    ("battery_3", 2_048, 32),
    ("battery_4", 8_192, 128),
    ("battery_5", 16_384, 512),
    ("battery_6", 65_536, 2_048),
    ("battery_7", 262_144, 8_192),
    ("battery_8", 1_048_576, 32_768),
    // These two are not in the documents.
    ("battery_9", 8_388_608, 131_072),
    ("battery_10", 67_108_864, 1_048_576),
];
const ANALYZER: (&str, i32, i32) = ("energy_analyzer", 2_048, 32);
const FLUID_ANALYZER: (&str, i32, i32) = ("fluid_analyzer", 2_048, 32);
const PER_USE: i32 = 8;
/// Of the pocket: they hold energy and say themselves what for.
const POCKETS: [(&str, i32, i32); 2] = [
    (pocket::ENGINE, pocket::CAPACITY, pocket::RATE),
    (teleport::POCKET, 8_388_608, 65_536),
];
pub const CREATIVE_BATTERY: &str = "creative_battery";
const TOOLS: [&str; 8] = [
    "wooden_hammer",
    "stone_hammer",
    "copper_hammer",
    "iron_hammer",
    "golden_hammer",
    "diamond_hammer",
    "netherite_hammer",
    "cutter",
];
/// How many insulators a block of wool makes.
const INSULATORS: u32 = 18;
pub const GRAY: u32 = 0xAAAA_AAFF;
const BAR: u32 = 0x00FF_0000;

pub fn register(r: &mut dyn Registrar) {
    let cells = BATTERIES
        .into_iter()
        .chain([ANALYZER, FLUID_ANALYZER])
        .chain(POCKETS);
    for (name, capacity, rate) in cells {
        let analyzer = match name {
            "energy_analyzer" => Some(Reads::Energy),
            "fluid_analyzer" => Some(Reads::Fluids),
            pocket::ENGINE | teleport::POCKET => Some(Reads::Nothing),
            _ => None,
        };
        let id = crate::id(name);
        let item = r.item_key(&id);
        r.item_part(
            item,
            Cell {
                capacity,
                rate,
                analyzer,
            },
        );
        let component = ComponentId::new(energy::COMPONENT).expect("a valid name");
        let [most, into] = [capacity, rate].map(i32::unsigned_abs);
        // The analyzer uses its energy itself.
        let out = match name {
            pocket::ENGINE => into,
            _ if analyzer.is_some() => 0,
            _ => into,
        };
        // Nothing charges the engine but its fuel.
        let into = if name == pocket::ENGINE { 0 } else { into };
        r.item_capability(&ITEM_ENERGY, &id, move |_, place| {
            Some(Box::new(ItemComponentEnergy::new(
                place.clone(),
                component.clone(),
                most,
                into,
                out,
            )))
        });
    }
    let id = crate::id(CREATIVE_BATTERY);
    let item = r.item_key(&id);
    r.item_part(item, Endless);
    r.item_capability(&ITEM_ENERGY, &id, |_, _| {
        Some(Box::new(Endless) as Box<dyn EnergyHandler>)
    });
    for name in TOOLS {
        let item = r.item_key(&crate::id(name));
        r.item_part(item, Tool);
    }
    let shears = r.item_key("minecraft:shears");
    let insulator = r.item_key(&crate::id("cable_insulator"));
    r.item_part(shears, Shears { insulator });
    for (name, rate) in CABLES {
        let item = r.item_key(&crate::id(name));
        r.item_part(item, Lines(vec![("cable.txt.shift.1", rules::fe(rate))]));
    }
    for (name, capacity, rate) in BOXES.into_iter().filter(|(name, ..)| *name != CREATIVE) {
        let item = r.item_key(&crate::id(name));
        r.item_part(
            item,
            Lines(vec![
                ("capacity.txt", rules::fe(capacity)),
                ("transfer_rate.txt", rules::fe(rate)),
            ]),
        );
    }
    for (name, rate) in pipes::PIPES {
        let item = r.item_key(&crate::id(name));
        let rate = rules::bucket(rate);
        let lines = vec![
            ("fluid_pipe.max_extraction", rate),
            ("wrench_configurable", String::new()),
        ];
        r.item_part(item, Lines(lines));
    }
    for (name, rate) in power::transformers() {
        let item = r.item_key(&crate::id(&name));
        r.item_part(item, Lines(vec![("transfer_rate.txt", rules::fe(rate))]));
    }
    for (name, room) in tanks::TANKS
        .into_iter()
        .filter(|(_, room)| *room < i32::MAX)
    {
        let item = r.item_key(&crate::id(name));
        r.item_part(
            item,
            Lines(vec![("tank_capacity.txt", rules::bucket(room))]),
        );
    }
    for (name, stacks) in silo::SILOS.into_iter().filter(|(_, stacks)| *stacks > 0) {
        let item = r.item_key(&crate::id(name));
        let lines = vec![
            ("item_silo_capacity.txt", stacks.to_string()),
            ("item_silo.txt.shift", String::new()),
        ];
        r.item_part(item, Lines(lines));
    }
    for works in crate::machine::all() {
        let item = r.item_key(&crate::id(works.name));
        let mut lines = Vec::new();
        if works.capacity > 0 {
            lines.push(("capacity.txt", rules::fe(works.capacity)));
            let rate = works.into.max(works.out);
            lines.push(("transfer_rate.txt", rules::fe(rate)));
        }
        lines.extend(works.job.lines(works));
        r.item_part(item, Lines(lines));
    }
    for (name, kind, tier) in modules::names() {
        let item = r.item_key(&crate::id(&name));
        r.item_part(item, Upgrade { kind, tier });
    }
    let item = r.item_key(&crate::id("cable_insulator"));
    r.item_part(
        item,
        Lines(vec![("cable_insulator.txt.shift.1", String::new())]),
    );
}

/// Lines a tooltip shows while Shift is held.
struct Lines(Vec<(&'static str, String)>);

pub fn detail(host: &dyn ClientHost, event: &mut TooltipEvent<'_>, lines: &[(&str, String)]) {
    if !host.modifiers().shift() {
        event.lines.push((
            Text::literal(gui::tip(host, "shift_details.txt", &[])),
            GRAY,
        ));
        return;
    }
    for (key, word) in lines {
        event
            .lines
            .push((Text::literal(gui::tip(host, key, &[word])), GRAY));
    }
}

#[mod_api::horizon_part]
impl ItemPart for Lines {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        detail(host, event, &self.0);
    }
}

/// Tells what an upgrade module does.
struct Upgrade {
    kind: Kind,
    tier: usize,
}

const GOOD: u32 = 0x55FF_55FF;
const BAD: u32 = 0xFF55_55FF;

#[mod_api::horizon_part]
impl ItemPart for Upgrade {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let module = modules::of(self.kind);
        let more = module.more;
        for (key, values) in [(module.key, module.values)].into_iter().chain(more) {
            let Some(&value) = values.get(self.tier) else {
                continue;
            };
            let (word, good) = match self.kind {
                Kind::Duration if value == 0.0 => ("∞".to_owned(), true),
                Kind::Depth | Kind::Ejector | Kind::Pulling => (format!("+ {value}"), true),
                Kind::Moon | Kind::Xp => (format!("+ {} %", (value * 100.0).round()), true),
                _ => (
                    format!("x {value}"),
                    (value >= 1.0) != (key == "energy_consumption"),
                ),
            };
            let name = gui::tip(host, &format!("upgrade_module_modifier.{key}"), &[]);
            let colour = if good { GOOD } else { BAD };
            event
                .lines
                .push((Text::literal(format!("{name}: {word}")), colour));
        }
        if self.kind == Kind::Duration && module.values[self.tier] == 0.0 {
            let price = rules::fe(modules::ENDLESS);
            let line = gui::tip(host, "energy_consumption_per_tick.txt", &[&price]);
            event.lines.push((Text::literal(line), BAD));
        }
    }
}

/// An item that holds energy.
struct Cell {
    capacity: i32,
    rate: i32,
    analyzer: Option<Reads>,
}

/// What an analyzer reads.
#[derive(Clone, Copy, PartialEq)]
enum Reads {
    Energy,
    Fluids,
    Nothing,
}

pub fn held(stack: &ItemStack) -> i32 {
    stack.get(&Held).unwrap_or(0).max(0)
}

#[mod_api::horizon_part]
impl ItemPart for Cell {
    fn item_bar(&self, _: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        *event.bar = Some((rules::bar(held(event.stack), self.capacity, 13) as i32, BAR));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let words = [rules::fe(held(event.stack)), rules::fe(self.capacity)];
        let line = gui::tip(host, "energy_meter.content.txt", &[&words[0], &words[1]]);
        event.lines.push((Text::literal(line), GRAY));
        if self.analyzer == Some(Reads::Nothing) {
            return;
        }
        if let Some(reads) = self.analyzer {
            let name = if reads == Reads::Energy {
                "energy_analyzer"
            } else {
                "fluid_analyzer"
            };
            let keys = [1, 2].map(|nth| format!("{name}.txt.shift.{nth}"));
            detail(
                host,
                event,
                &[
                    (keys[0].as_str(), String::new()),
                    (keys[1].as_str(), rules::fe(PER_USE)),
                ],
            );
        } else {
            detail(
                host,
                event,
                &[("battery.txt.shift.1", rules::fe(self.rate))],
            );
        }
    }

    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let reads = self.analyzer.filter(|&reads| reads != Reads::Nothing)?;
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.entity().level(host)?;
        let name = if reads == Reads::Energy {
            "energy_analyzer"
        } else {
            "fluid_analyzer"
        };
        let say = |host: &mut dyn ServerHost, key: &str, words: &[String]| {
            let words = words
                .iter()
                .map(|word| Text::literal(word.as_str()))
                .collect();
            let key = format!("txt.energizedpower.{name}.{key}");
            let _ = player.tell(host, Text::translate(key, words));
        };
        let place = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        };
        if !tools::pays(host, event.stack, &place, PER_USE) {
            say(host, "no_energy_left", &[rules::fe(PER_USE)]);
            return Some(InteractionResult::SuccessServer);
        }
        if reads == Reads::Fluids {
            tools::analyze(host, player, level, click);
            return Some(InteractionResult::SuccessServer);
        }
        let side = mod_api::Direction::ALL
            .into_iter()
            .find(|way| way.normal() == click.hit.face);
        if host.block_entity(level, click.pos).is_none() {
            say(host, "no_block_entity", &[]);
            return Some(InteractionResult::SuccessServer);
        }
        let Some(energy) = level.capability(host, &ENERGY, click.pos, side) else {
            say(host, "no_energy_block", &[]);
            return Some(InteractionResult::SuccessServer);
        };
        let numbers = [energy.amount(host), energy.capacity(host)];
        let numbers = numbers.map(|number| rules::fe(i32::try_from(number).unwrap_or(i32::MAX)));
        say(host, "energy_output", &numbers);
        // Tried and undone.
        let gives = host
            .transaction(|host, tx| Err::<(), _>(energy.extract(host, tx, u32::MAX)))
            .err();
        let takes = host
            .transaction(|host, tx| Err::<(), _>(energy.insert(host, tx, u32::MAX)))
            .err();
        if gives.is_some_and(|gives| gives > 0) {
            say(host, "energy_can_extract", &[]);
        }
        if takes.is_some_and(|takes| takes > 0) {
            say(host, "energy_can_receive", &[]);
        }
        Some(InteractionResult::SuccessServer)
    }
}

/// The battery that never runs out.
struct Endless;

impl EnergyHandler for Endless {
    fn amount(&self, _: &mut dyn ServerHost) -> u32 {
        i32::MAX.unsigned_abs()
    }
    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        i32::MAX.unsigned_abs()
    }
    fn insert(&self, _: &mut dyn ServerHost, _: &Transaction, _: u32) -> u32 {
        0
    }
    fn extract(&self, _: &mut dyn ServerHost, _: &Transaction, most: u32) -> u32 {
        most
    }
}

#[mod_api::horizon_part]
impl ItemPart for Endless {
    fn item_bar(&self, _: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        *event.bar = Some((13, BAR));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let line = gui::tip(host, "energy_meter.content.txt", &["∞", "∞"]);
        event.lines.push((Text::literal(line), GRAY));
    }
}

/// Edits the stack at a place.
pub fn change(host: &mut dyn ServerHost, place: &ItemPlace, edit: impl FnOnce(&mut ItemStack)) {
    let _ = host.transaction(|host, tx| {
        if place.edit(host, tx, edit) {
            Ok(())
        } else {
            Err(())
        }
    });
}

/// Whether crafting only wears the item.
pub fn is_tool(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = stack.item().id(host);
    let name = id
        .strip_prefix(crate::MOD)
        .and_then(|id| id.strip_prefix(':'));
    name.is_some_and(|name| TOOLS.contains(&name))
}

/// What one of the item leaves behind in crafting.
pub fn remainder(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    if is_tool(host, stack) {
        return worn(host, stack);
    }
    host.item_crafting_remainder(stack)
}

fn worn(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    let mut stack = stack.clone();
    let worn = stack.damage() + 1;
    let most = host.max_damage(stack.item()).unwrap_or(0);
    (worn < most).then(|| {
        let _ = stack.set_count(1);
        stack.set_damage(worn);
        stack
    })
}

/// Comes back from crafting, worn by one.
struct Tool;

#[mod_api::horizon_part]
impl ItemPart for Tool {
    fn crafting_remainder(&self, host: &dyn Host, event: &mut CraftingRemainderEvent<'_>) {
        *event.remainder = worn(host, event.stack);
    }
}

/// Cuts a block of wool into cable insulators.
struct Shears {
    insulator: ItemKey,
}

impl Shears {
    fn is_wool(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        let block: Option<BlockKey> = level.block(host, pos);
        block.is_some_and(|block| host.block_in_tag(block, "minecraft:wool") == Some(true))
    }

    fn cut(&self, host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
        if !Self::is_wool(host, level, pos)
            || !matches!(
                level.destroy_block(host, pos, false, None, false),
                Ok(Some(_))
            )
        {
            return false;
        }
        let mut made = ItemStack::of(self.insulator);
        let _ = made.set_count(INSULATORS);
        let [x, y, z] = pos.map(|side| f64::from(side) + 0.5);
        let _ = level.spawn_item(host, x, y, z, made, 10);
        true
    }
}

#[mod_api::horizon_part]
impl ItemPart for Shears {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let host = match host {
            HostSide::Client(host) => {
                let level = host.level(host.dimension())?;
                return Self::is_wool(host, level, event.pos).then_some(InteractionResult::Success);
            }
            HostSide::Server(host) => host,
        };
        let player: PlayerRef = host.player(event.player)?;
        let level = player.entity().level(host)?;
        if !player.may_build(host).unwrap_or(false) || !self.cut(host, level, event.pos) {
            return None;
        }
        let slot = if event.hand == Hand::Main {
            EquipmentSlot::MainHand
        } else {
            EquipmentSlot::OffHand
        };
        if let Some(living) = host.living(player.entity()) {
            let _ = living.hurt_and_break(host, slot, 1);
        }
        Some(InteractionResult::SuccessServer)
    }

    fn dispense_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut DispenseItemEvent<'_>,
    ) -> Option<Dispensed> {
        let level = host.level(event.dimension)?;
        if !self.cut(host, level, energy::beside(event.pos, event.facing)) {
            return None;
        }
        let worn = event.stack.hurt_and_break(host, level, 1, None).ok()?;
        Some((worn, 1000))
    }
}
