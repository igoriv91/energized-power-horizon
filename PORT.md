# Port: Energized Power

- Original: Energized Power 3.0.17+26.4.x-neoforge, NeoForge, Minecraft 26.4.1, https://github.com/JDDev0/EnergizedPower
- Licence: MIT / MIT -> publishable
- Horizon pin: ee172b7b26ebc080a62d0914363e5e3c4de68c84
- Shape: wasm
- Scope of this version: tin, steel and other materials, coal engine, solar panels, cables, battery boxes, batteries, charger, uncharger and alloy furnace.

## Behaviour

Evidence: `observed:` `data:` `docs:` `author:` `vanilla:` `assumed:`. The original's Java was not read. `data:` is its
generated data files (commit 4121204) and the default values listed in the config files All the Mods 11 ships.
Status: `todo`, `coded` (written, nothing shows the game calls it), `done` (a test fires its hook, or it was played),
`adapted` (differs from the original, or may), `blocked` (Horizon lacks something), `dropped` (left out on purpose).

| ID | Behaviour | Evidence | Horizon home | Proof | Status |
|---|---|---|---|---|---|
| B1 | Materials, their recipes, tags and loot; tin ore in the overworld | data: recipes, tags, loot tables, worldgen, biome modifier | data files |  | coded |
| B2 | Capacities and transfer rates of batteries, boxes, panels, cables, engine and chargers | data: config defaults | `items.rs`, `storage.rs`, `generator.rs`, `cable.rs`, `charger.rs` |  | coded |
| B3 | Coal engine burns furnace fuel and keeps what the fuel leaves | docs: the mod's wiki | `generator.rs`, block entity tick | `rule:fuel_burns_out_exactly_and_waits_for_room` | coded |
| B4 | Coal engine makes 1 FE per tick of burn time, 100 FE/t: 1600 FE a coal | assumed: inferred from a changelog line on fuels of under 100 ticks | `rules.rs` |  | adapted |
| B5 | Solar panels follow the time of day and the weather, nothing at night, and need the sky | docs: the mod's wiki | `generator.rs`, block entity tick | `rule:panels_follow_the_sun` | coded |
| B6 | The shape of the solar curve, and how much rain and thunder take | assumed: sine of the sun's height, vanilla's sky darkening | `rules.rs` |  | adapted |
| B7 | Cables of a kind join, carry their rate a tick and can be waterlogged; kinds don't join | docs: tooltips and wiki, data: blockstates | `cable.rs`, block entity tick | `rule:shares_are_even_and_whole` | coded |
| B8 | A network shares evenly; storage is used after generators and filled last; other blocks can't push into a cable | assumed: the order is not documented; the original's default mode is push and pull | `cable.rs` |  | adapted |
| B9 | Battery boxes take and give on all sides, face the player, and comparators read them | docs: the mod's wiki | `storage.rs` | `rule:numbers_survive_the_menu` `rule:blocks_face_who_places_them` | coded |
| B10 | Creative battery box with switches for production and consumption | data: lang file and screen texture | `storage.rs` |  | coded |
| B11 | Production starts on, consumption off | assumed: not documented | `storage.rs` |  | adapted |
| B12 | Charger fills any item with energy, and makes energized copper for 4,194,304 FE; uncharger empties items | data: recipe, docs: the mod's wiki | `charger.rs`, item energy capability |  | coded |
| B13 | Alloy furnace: up to three ingredients in any slot, furnace fuel, times from the recipes | data: recipes | `alloy.rs` | `rule:steel_takes_its_items_from_any_slot` `rule:overlapping_needs_still_find_their_place` `rule:a_full_result_slot_stops_it` | coded |
| B14 | Alloy furnace cools by 2 a tick without fuel; results come out below, fuel goes in at the sides | vanilla: furnace | `alloy.rs` |  | adapted |
| B15 | Hammers and cutters come back from crafting, worn by one | docs: the mod's wiki | `items.rs`, crafting remainder |  | coded |
| B16 | How long hammers and cutters last | assumed: vanilla's tools of the same material, 250 for the cutter | `tools/import_assets.py` |  | adapted |
| B17 | Shears cut wool into cable insulators, by hand or from a dispenser | docs: tooltip and wiki | `items.rs`, use on block, dispenser |  | coded |
| B18 | 18 insulators from a wool | assumed: not found in the documents | `items.rs` |  | adapted |
| B19 | The energy analyzer tells a block's energy, for 8 FE a use | data: config defaults and lang file | `items.rs`, item use |  | coded |
| B20 | Hardness of the blocks | assumed: as iron blocks, cables soft | `tools/import_assets.py` |  | adapted |
| B21 | Recipes of the alloy furnace are listed on hovering its arrow | assumed: this port's own, as recipe viewers can't show them | `alloy.rs`, screen tooltip |  | adapted |
| B22 | Upgrades, redstone, comparator and side settings, config file, guide book, villagers, structures, main advancements | docs: the mod's wiki |  |  | dropped |
| B23 | Batteries 9 and 10, elite battery box, superconductive cable | data: present in the assets, numbers not found |  |  | dropped |
| B24 | The other machines, fluids, transformers, conveyors, teleporter: left for later versions | docs: the mod's wiki |  |  | dropped |
| B25 | Looks of ingots, nuggets, metal blocks, tin ore, raw tin, alloy furnace, engine front, flames and arrow | data: textures, which are made from Minecraft's and may not be published | `tools/art.py` |  | adapted |

## Libraries

None.

## API gaps

| Rows | What is missing | Counterpart in NeoForge or Fabric | Request |
|---|---|---|---|

## Compatibility

Only builds that were checked.

| Build | `check` and `fits` | Tests | Played |
|---|---|---|---|
| ee172b7 | ok | 8 ok | no |
| 0342a42 | fits | not run | no |

## Debt

| What | What goes wrong if nobody returns to it |
|---|---|
| Hoppers are refused once for an item kind nobody asked about yet (`accept.rs`) | A hopper's first item goes in a moment later |
| Networks are rebuilt every 100 ticks | Very large cable networks may cost a short pause |
| Second results of alloy recipes are not made | A data pack's `secondaryResult` is ignored |
