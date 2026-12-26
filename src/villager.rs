//! The electrician, who works at a basic machine frame.
use mod_api::{
    Identifier, PoiKey, ProfessionDefinition, ProfessionKey, ProfessionWorkstation, TradeSetKey,
};

const NAME: &str = "energizedpower:electrician";

fn id(name: &str) -> Identifier {
    Identifier::parse(name).expect("a valid name")
}

pub fn electrician() -> ProfessionDefinition {
    let poi = || PoiKey(id(NAME));
    let trades = (1..=5).map(|level| {
        let set = TradeSetKey(id(&format!("{NAME}/level_{level}")));
        (level, set)
    });
    ProfessionDefinition {
        key: ProfessionKey(id(NAME)),
        workstations: vec![ProfessionWorkstation {
            poi: poi(),
            block: id("energizedpower:basic_machine_frame"),
            properties: Vec::new(),
        }],
        held_poi: vec![poi()],
        acquirable_poi: vec![poi()],
        requested_items: Vec::new(),
        secondary_blocks: Vec::new(),
        // Not in the documents: the sound of a job near this one.
        work_sound: Some(id("minecraft:entity.villager.work_toolsmith")),
        trades: trades.collect(),
    }
}
