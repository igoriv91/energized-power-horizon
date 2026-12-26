//! Energized Power for Horizon: a port of JDDev0's mod. Generators, cables, batteries and machines.
use mod_api::{
    ClientHost, ComponentTypesEvent, DatapackSyncEvent, Flow, Hand, Hooks, HostSide,
    InteractionResult, RecipesReceivedEvent, Registrar, RegistrationContext,
    ServerAboutToStartEvent, ServerHost, ServerStoppedEvent, ServerTickEvent, TagsUpdatedEvent,
    UseItemOnBlockEvent, UsePhase,
};

mod accept;
mod alloy;
mod cable;
mod charger;
mod energy;
mod generator;
mod gui;
mod items;
mod later;
mod nbt;
mod recipes;
mod rules;
mod storage;

const MOD: &str = "energizedpower";

fn id(name: &str) -> String {
    format!("{MOD}:{name}")
}

/// Whether a click on this block of the mod opens a screen.
fn opens(name: &str) -> bool {
    [alloy::NAME, generator::ENGINE, "charger", "uncharger"].contains(&name)
        || storage::BOXES.iter().any(|(block, ..)| *block == name)
        || generator::PANELS.iter().any(|panel| panel.name == name)
}

fn clear() {
    recipes::forget();
    accept::clear();
    cable::clear();
    later::clear();
}

#[derive(Default)]
struct EnergizedPower;

#[mod_api::horizon_mod]
impl Hooks for EnergizedPower {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for kind in recipes::TYPES {
            r.register_recipe_type(kind);
            r.register_raw_recipe_serializer(kind, kind);
        }
        cable::register(r);
        storage::register(r);
        generator::register(r);
        charger::register(r);
        alloy::register(r);
        items::register(r);
    }

    fn component_types(&self, _: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(energy::COMPONENT.into());
    }

    fn server_about_to_start(&self, _: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
        clear();
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        clear();
    }

    /// Only forgets: the game stops a mod that asks for levels or players in here.
    fn tags_updated(&self, _: HostSide<'_>, _: &mut TagsUpdatedEvent) {
        recipes::forget();
        accept::clear();
    }

    fn recipes_received(&self, _: &mut dyn ClientHost, _: &mut RecipesReceivedEvent<'_>) {
        recipes::forget();
    }

    fn datapack_sync(&self, _: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        event.recipe_types.extend(recipes::TYPES.map(String::from));
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        cable::refresh();
        accept::answer(host);
        later::run(host);
    }

    /// The player's game does not know that a click opens a screen, and would go on to use what is
    /// in the hand.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Client(host) = host else {
            return Flow::Continue;
        };
        if event.phase != UsePhase::Block || click.hand != Hand::Main {
            return Flow::Continue;
        }
        let level = host.level(host.dimension());
        let block = level
            .and_then(|level| level.block(host, click.pos))
            .map(|block| block.id(host));
        let name = block
            .as_deref()
            .and_then(|block| block.strip_prefix(MOD)?.strip_prefix(':'));
        if !name.is_some_and(opens) {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}
