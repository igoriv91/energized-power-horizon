//! The wrench, the machine configurator and the fluid analyzer.
use mod_api::{
    BlockClick, ClientHost, Component, Direction, FLUIDS, HostSide, InteractionResult, ItemPart,
    ItemPlace, ItemStack, LevelRef, OnItemUseFirstEvent, PlayerRef, Registrar, ServerHost, Text,
    TooltipEvent, UseItemEvent,
};

use crate::items::{self, GRAY, change, held};
use crate::nbt::{self, Compound, Tag};
use crate::{belts, gui, pipes, power, rules, works};

pub fn register(r: &mut dyn Registrar) {
    let item = r.item_key(&crate::id("wrench"));
    r.item_part(item, Wrench);
    let item = r.item_key(&crate::id("machine_configurator"));
    r.item_part(item, Configurator);
}

fn tip(key: &str, words: Vec<Text>) -> Text {
    Text::translate(format!("tooltip.energizedpower.{key}"), words)
}

/// The mod's block a player clicked, without the namespace.
fn clicked(host: &dyn ServerHost, click: &BlockClick<'_>) -> Option<(PlayerRef, LevelRef, String)> {
    let player = host.player(click.player)?;
    let level = player.entity().level(host)?;
    let name = level.block(host, click.pos)?.id(host);
    let name = name
        .strip_prefix(crate::MOD)
        .and_then(|name| name.strip_prefix(':'));
    Some((player, level, name.unwrap_or_default().to_owned()))
}

struct Wrench;

/// The side a click on a block means: of a thin one, the arm that was clicked.
fn side(click: &BlockClick<'_>, by_arm: bool) -> Option<Direction> {
    let face = || {
        Direction::ALL
            .into_iter()
            .find(|way| way.normal() == click.hit.face)
    };
    if !by_arm {
        return face();
    }
    let off: [f64; 3] =
        std::array::from_fn(|axis| click.hit.point[axis] - f64::from(click.pos[axis]) - 0.5);
    let axis = (0..3).max_by(|&a, &b| off[a].abs().total_cmp(&off[b].abs()))?;
    // The middle of a pipe is as wide as this: there the face counts.
    if off[axis].abs() <= 0.26 {
        return face();
    }
    let step = if off[axis] > 0.0 { 1 } else { -1 };
    Direction::ALL
        .into_iter()
        .find(|way| way.normal()[axis] == step)
}

#[mod_api::horizon_part]
impl ItemPart for Wrench {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let (player, level, name) = clicked(&*host, click)?;
        if player.may_build(host) != Some(true) {
            return None;
        }
        let is_pipe = pipes::PIPES.iter().any(|(pipe, _)| *pipe == name);
        let line = if is_pipe || power::is_set(&name) {
            let side = side(click, is_pipe)?;
            let word = tip(
                &format!("direction.{}", crate::cable::way_name(side)),
                Vec::new(),
            );
            let (now, block, kind) = if is_pipe {
                (
                    pipes::turn(host, level, click.pos, side),
                    "fluid_pipe",
                    "pipe_connection",
                )
            } else {
                (
                    power::turn(host, level, click.pos, side),
                    "configurable_transformer",
                    "transformer_connection",
                )
            };
            match now {
                Some(now) => {
                    let key = format!("block_state.energizedpower.{kind}.{now}");
                    let now = Text::translate(key, Vec::new());
                    let key = format!("{block}.wrench_configuration.face_changed");
                    tip(&key, vec![word, now])
                }
                None => tip(
                    "fluid_pipe.wrench_configuration.face_change_not_possible",
                    vec![word],
                ),
            }
        } else if belts::is_belt(&name) {
            let now = belts::turn(host, level, click.pos)?;
            let key =
                format!("block_state.energizedpower.item_conveyor_belt_direction.slope.{now}");
            tip(
                "item_conveyor_belt.wrench_configuration.changed",
                vec![Text::translate(key, Vec::new())],
            )
        } else {
            tip("wrench.not_configurable", Vec::new())
        };
        let _ = player.action_bar(host, line);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        items::detail(host, event, &[("wrench.txt.shift", String::new())]);
    }
}

/// The modes of a machine in an item, and the machine's name.
struct Copied;

impl Component for Copied {
    type Value = Compound;
    fn id(&self) -> &str {
        CONFIGURATION
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(value) => Some(value.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

pub const CONFIGURATION: &str = "energizedpower:machine_configuration";
const FROM: &str = "source_block";

struct Configurator;

#[mod_api::horizon_part]
impl ItemPart for Configurator {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let (player, level, name) = clicked(&*host, click)?;
        let machine = crate::machine::all().find(|works| works.name == name);
        let machine = machine.filter(|works| !works.modules.is_empty());
        let said = match machine {
            None => "not_configurable",
            Some(_) if player.is_secondary_use_active(host) == Some(true) => {
                let data = host.block_entity(level, click.pos)?.data(host)?;
                let mut modes = works::with_modes(works::modes(&data));
                modes.insert(FROM.into(), Tag::String(name.as_str().into()));
                let place = ItemPlace::PlayerHand {
                    player: click.player,
                    hand: click.hand,
                };
                change(host, &place, |stack| {
                    let _ = stack.set(&Copied, modes);
                });
                "configuration_stored"
            }
            Some(works) => match event.stack.get(&Copied) {
                None => "configuration_missing",
                Some(copied) => {
                    let modes = works::modes(&copied);
                    // Only what has a tank can be read by its fluids.
                    if modes[1] == 1 && works.tanks.is_empty() {
                        "configuration_incompatible"
                    } else {
                        works::ask_modes(level, click.pos, modes);
                        "configuration_applied"
                    }
                }
            },
        };
        let line = tip(&format!("machine_configurator.{said}"), Vec::new());
        let _ = player.action_bar(host, line);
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
        let player = host.player(event.player)?;
        if player.is_secondary_use_active(host) != Some(true) {
            return None;
        }
        let place = ItemPlace::PlayerHand {
            player: event.player,
            hand: event.hand,
        };
        change(host, &place, |stack| stack.remove(&Copied));
        let line = tip("machine_configurator.configuration_cleared", Vec::new());
        let _ = player.action_bar(host, line);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let copied = event.stack.get(&Copied);
        let word = if copied.is_some() {
            "configured"
        } else {
            "unconfigured"
        };
        let line = gui::tip(host, "machine_configurator.status", &[])
            + &gui::tip(host, &format!("machine_configurator.status.{word}"), &[]);
        event.lines.push((Text::literal(line), GRAY));
        if let Some(name) = copied.as_ref().and_then(|copied| nbt::text(copied, FROM)) {
            let line = gui::tip(host, "machine_configurator.source_block", &[])
                + &gui::tr(host, &format!("block.energizedpower.{name}"));
            event.lines.push((Text::literal(line), GRAY));
        }
        let lines = ["1", "2", "3"].map(|nth| format!("machine_configurator.txt.shift.{nth}"));
        let lines = [0, 1, 2].map(|nth| (lines[nth].as_str(), String::new()));
        items::detail(host, event, &lines);
    }
}

/// Tells a player what the block holds, by its fluids.
pub fn analyze(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    click: &BlockClick<'_>,
) {
    let say = |host: &mut dyn ServerHost, key: &str, words: Vec<Text>| {
        let key = format!("txt.energizedpower.fluid_analyzer.{key}");
        let _ = player.tell(host, Text::translate(key, words));
    };
    let side = side(click, false);
    let Some(tanks) = level.capability(host, &FLUIDS, click.pos, side) else {
        say(host, "no_fluid_block", Vec::new());
        return;
    };
    let count = tanks.size(host);
    let word = |text: String| Text::literal(text);
    say(
        host,
        "fluid_output.tank_count",
        vec![word(count.to_string())],
    );
    for at in 0..count.min(16) {
        let amount = tanks.amount(host, at) as i32;
        let fluid = tanks.resource(host, at).filter(|_| amount > 0);
        let room = match &fluid {
            Some(fluid) => tanks.capacity(host, at, fluid) as i32,
            None => 0,
        };
        let name = fluid
            .and_then(|fluid| fluid.to_stack(1).key())
            .map(|key| key.id(host));
        let name = name.map_or_else(
            || Text::literal(""),
            |name| {
                let key = name.replace(':', ".");
                let text = if name.starts_with("minecraft:") {
                    format!("block.{key}")
                } else {
                    format!("fluid_type.{key}")
                };
                Text::translate(text, Vec::new())
            },
        );
        say(
            host,
            "fluid_output.tank_fluid_content",
            vec![
                word((at + 1).to_string()),
                name,
                word(format!(" {}", rules::bucket(amount))),
                word(if room > 0 {
                    rules::bucket(room)
                } else {
                    "-".into()
                }),
            ],
        );
    }
}

/// Whether an analyzer has the energy for one more look, which it then has used.
pub fn pays(host: &mut dyn ServerHost, stack: &ItemStack, place: &ItemPlace, price: i32) -> bool {
    let has = held(stack);
    if has < price {
        return false;
    }
    change(host, place, |stack| {
        let _ = stack.set(&crate::energy::Held, has - price);
    });
    true
}
