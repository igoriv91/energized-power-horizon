//! Energized Power for Horizon: a port of JDDev0's mod. Generators, cables, batteries and machines.
use std::sync::OnceLock;

use mod_api::{
    ClientHost, ComponentTypesEvent, DatapackSyncEvent, EntityJoinLevelEvent,
    EntityLeaveLevelEvent, EntityMountEvent, Flow, Hand, Hooks, HostSide, InputKeyEvent,
    InteractionResult, ItemModelPropertyEvent, KeyAction, KeyConflictContext, KeyRegistration,
    LeftClickBlockEvent, LightningStrikeEvent, PayloadId, RecipesReceivedEvent,
    RegisterVillagerProfessionsEvent, Registrar, RegistrationContext, ScreenExclusionAreasEvent,
    ServerAboutToStartEvent, ServerHost, ServerStoppedEvent, ServerTickEvent, TagsUpdatedEvent,
    ToServer, UseItemOnBlockEvent, UsePhase,
};

mod accept;
mod alloy;
mod belts;
mod book;
mod cable;
mod carts;
mod charger;
mod crafter;
mod crafting;
mod devices;
mod energy;
mod fill;
mod fluids;
mod generator;
mod growth;
mod gui;
mod items;
mod later;
mod machine;
mod modules;
mod molds;
mod nbt;
mod panel;
mod pipes;
mod pocket;
mod power;
mod pump;
mod recipes;
mod rules;
mod silo;
mod special;
mod storage;
mod tanks;
mod teleport;
mod tools;
mod villager;
mod works;
mod xp;

const MOD: &str = "energizedpower";

fn id(name: &str) -> String {
    format!("{MOD}:{name}")
}

/// Whether a click on this block of the mod opens a screen.
fn opens(name: &str) -> bool {
    [alloy::NAME, molds::NAME].contains(&name)
        || machine::all().any(|works| works.name == name)
        || belts::opens(name)
        || silo::SILOS.iter().any(|(silo, _)| *silo == name)
        || tanks::TANKS.iter().any(|(tank, _)| *tank == name)
        || storage::BOXES.iter().any(|(block, ..)| *block == name)
}

/// Where the recipe list of a block's screen is.
fn list_area(host: &dyn ClientHost, name: &str, [x, y, ..]: [f32; 4]) -> Option<[f32; 4]> {
    if name == alloy::NAME {
        return panel::area(host, name, gui::SIZE, [x, y]);
    }
    let works = machine::all().find(|works| works.name == name)?;
    panel::area(host, works.job.list()?, works.sheet.size, [x, y])
}

fn clear() {
    modules::clear();
    recipes::forget();
    accept::clear();
    cable::clear();
    pipes::clear();
    devices::clear();
    works::clear();
    teleport::clear();
    carts::clear();
    later::clear();
    machine::clear();
}

/// The key that uses a teleporter, and what it sends.
const USE: &str = "use_teleporter";

#[derive(Default)]
struct EnergizedPower(OnceLock<ToServer<bool>>);

#[mod_api::horizon_mod]
impl Hooks for EnergizedPower {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for kind in recipes::TYPES.into_iter().chain([recipes::FERTILIZER]) {
            let kind = id(kind);
            r.register_recipe_type(&kind);
            r.register_raw_recipe_serializer(&kind, &kind);
        }
        fluids::register(r);
        cable::register(r);
        storage::register(r);
        alloy::register(r);
        for works in machine::all() {
            works::register(r, works);
        }
        molds::register(r);
        belts::register(r);
        crafter::register(r);
        silo::register(r);
        pipes::register(r);
        power::register(r);
        tanks::register(r);
        tools::register(r);
        teleport::register(r);
        book::register(r);
        pocket::register(r);
        carts::register(r);
        special::register(r);
        r.register_key_mapping(
            KeyRegistration::new(USE, teleport::KEY)
                .label("key.energizedpower.teleporter.use")
                .context(KeyConflictContext::InGame),
        );
        let sends = r
            .payload_handlers()
            .registrar("1")
            .play_to_server_typed::<bool>(PayloadId(id(USE)), |_, context| {
                let player = context.player().map_err(|error| format!("{error:?}"))?;
                if let Ok(host) = context.server_host() {
                    teleport::pressed(host, player);
                }
                Ok(())
            });
        let _ = self.0.set(sends);
        xp::register(r);
        items::register(r);
    }

    fn component_types(&self, _: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(energy::COMPONENT.into());
        event.types.push(tools::CONFIGURATION.into());
        event.types.push(teleport::LINK.into());
        event.types.extend(pocket::COMPONENTS.map(str::to_owned));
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
        event.recipe_types.extend(recipes::TYPES.map(id));
        event.recipe_types.push(id(recipes::FERTILIZER));
        let kinds = recipes::FURNACE.iter().map(|(_, kind)| *kind);
        event
            .recipe_types
            .extend(kinds.chain([recipes::CUTTING]).map(str::to_owned));
    }

    /// Recipe viewers keep their own lists off these.
    fn screen_exclusion_areas(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenExclusionAreasEvent<'_>,
    ) {
        let menu = event.screen.menu.and_then(|menu| menu.strip_prefix(MOD));
        if let Some(name) = menu.and_then(|menu| menu.strip_prefix(':')) {
            event.areas.extend(list_area(host, name, event.screen.rect));
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        cable::refresh();
        accept::answer(host);
        devices::calm();
        later::run(host);
        teleport::run(host);
        carts::settle(host);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action == KeyAction::Press
            && host.key_mapping_matches(MOD, USE, event.key, event.modifiers)
            && let Some(sends) = self.0.get()
        {
            let _ = sends.send(host, &true);
        }
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        book::clicked(host, event)
    }

    fn item_model_property(&self, _: &dyn ClientHost, event: &mut ItemModelPropertyEvent<'_>) {
        if let Some(value) = pocket::shows(event.property, event.stack) {
            event.value = value;
        }
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        carts::joined(host, event.entity, event.kind);
        Flow::Continue
    }

    fn entity_leave_level(&self, _: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        carts::left(event.entity, event.reason.should_destroy());
    }

    /// Nobody rides on a battery box.
    fn entity_mount(&self, host: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
        if event.mounting && carts::is_one(host, event.vehicle) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn register_villager_professions(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterVillagerProfessionsEvent<'_>,
    ) {
        event.professions.register(villager::electrician());
    }

    fn lightning_strike(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LightningStrikeEvent<'_>,
    ) -> Flow {
        if let Some(level) = host.level(host.dimension()) {
            devices::struck(level, event.pos);
        }
        Flow::Continue
    }

    /// The player's game does not know that a click opens a screen, and would go on to use what is
    /// in the hand.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Client(host) = host else {
            return Flow::Continue;
        };
        // Linking a matrix ends the click, or the use that follows it would clear the link again.
        if event.phase == UsePhase::ItemBeforeBlock && teleport::links(host, click.stack) {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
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
