# Port: Energized Power

- Original: Energized Power 3.0.17+26.4.x-neoforge, NeoForge, Minecraft 26.4.1, https://github.com/JDDev0/EnergizedPower
- Licence: MIT / MIT -> publishable
- Horizon pin: ee172b7b26ebc080a62d0914363e5e3c4de68c84
- Shape: wasm
- Scope of this version: the whole mod, but for the rows marked `dropped`.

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
| B13 | Alloy furnace: up to three ingredients in any slot, furnace fuel, times from the recipes | data: recipes | `alloy.rs` | `rule:steel_takes_its_items_from_any_slot` `rule:overlapping_needs_still_find_their_place` `rule:a_result_needs_room_for_all_of_it` | coded |
| B14 | Alloy furnace cools by 2 a tick without fuel; results come out below, fuel goes in at the sides | vanilla: furnace | `alloy.rs` |  | adapted |
| B15 | Hammers and cutters come back from crafting, worn by one | docs: the mod's wiki | `items.rs`, crafting remainder |  | coded |
| B16 | How long hammers and cutters last | assumed: vanilla's tools of the same material, 250 for the cutter | `tools/import_assets.py` |  | adapted |
| B17 | Shears cut wool into cable insulators, by hand or from a dispenser | docs: tooltip and wiki | `items.rs`, use on block, dispenser |  | coded |
| B18 | 18 insulators from a wool | assumed: not found in the documents | `items.rs` |  | adapted |
| B19 | The energy analyzer tells a block's energy, for 8 FE a use | data: config defaults and lang file | `items.rs`, item use |  | coded |
| B20 | Hardness of the blocks | assumed: as iron blocks, cables soft | `tools/import_assets.py` |  | adapted |
| B21 | A list of recipes beside each machine's screen; a click takes the items from the inventory, Shift as many as go | assumed: this port's own, as recipe viewers can't show them | `panel.rs`, `fill.rs` | `rule:a_recipe_is_laid_out_from_the_inventory` `rule:a_press_finds_its_recipe` | adapted |
| B26 | Crusher, pulverizer, sawmill, compressor and metal press: capacity, transfer, use and time | data: config defaults | `machine.rs`, block entity tick |  | coded |
| B27 | Pulverizer results have a chance each; sawmill gives sawdust or a second result | data: recipes, docs: the mod's wiki | `machine.rs`, `rules.rs` | `rule:each_chance_is_rolled_on_its_own` | coded |
| B28 | A machine waits without energy and keeps its progress; it needs room for the most a recipe can give; another item starts anew | assumed: not documented | `machine.rs` | `rule:results_wait_for_room_at_their_most` | adapted |
| B29 | Powered furnace smelts furnace recipes in half the time for 2 FE/t | data: config defaults, docs: the mod's wiki | `machine.rs` |  | coded |
| B30 | Powered furnace pays its experience when a player takes the result | vanilla: furnace; the wiki says it works like one | `machine.rs`, menu slot take | `rule:each_chance_is_rolled_on_its_own` | adapted |
| B31 | Press mold maker: clay balls into a raw mold at the press of a button, no energy; molds are smelted | data: recipes and lang file | `molds.rs`, menu button | `rule:a_press_finds_its_button` | coded |
| B32 | Press molds wear by one each time: 64 basic, 128 hardened, 256 advanced | docs: changelog says they wear, assumed: the numbers | `tools/import_assets.py`, `machine.rs` |  | adapted |
| B33 | Hoppers put ingredients in and take results out on every side | assumed: not documented | `machine.rs`, `molds.rs` |  | adapted |
| B34 | Shift-click to swap a mold in the metal press; elite molds | docs: changelog |  |  | dropped |
| B35 | Blocks of sawdust as fuel | docs: guide book text; how long they burn was not found | |  | dropped |
| B25 | Looks of crafters, hammers, saw blade, cutter grip, stone pebble, mode icons, induction smelter window, plant growth chamber windows, pressed buttons, carts, book pages, teleporter matrix, fertilizers, crystallized ingot, belts' grounds, experience bars, ingots, nuggets, metal blocks, tin ore, raw tin, dusts, rods, mold plates, sawdust, press mold maker, sawmill front, alloy furnace, engine front, flames and arrows | data: textures, which are made from Minecraft's and may not be published | `tools/art.py` |  | adapted |
| B22 | Speed, energy, duration, range, extraction, furnace mode and experience modules change the machines they fit; redstone and comparator modes | data: config defaults and lang file | `modules.rs`, `works.rs`, side column of the screens | `rule:modules_add_up` `rule:items_are_read_as_their_module` played:0342a42 speed module in the assembling machine and filtration plant | coded |
| B23 | Numbers of what the config files don't list: elite carts and their stations, lightning strikes of 1,000,000 FE, ultra high voltage 33,554,432 FE/t, superconductive cable without a limit | assumed: next step of the series before them | `carts.rs`, `power.rs`, `cable.rs` | played:0342a42 lightning generator under a rod | adapted |
| B24 | Which faces of a machine give and take can't be set; the machine configurator copies redstone and comparator modes only | docs: guide book |  |  | dropped |
| B36 | Fluids, tanks, pipes, pumps, drains and the fluid filler | data: config defaults, recipes, docs: guide book | `fluids.rs`, `tanks.rs`, `pipes.rs`, `pump.rs` | `rule:fluids_keep_their_number` `rule:a_pump_goes_down_layer_by_layer` played:0342a42 pump, drain, pipes, tank and filler | done |
| B37 | A pump looks through 64 blocks a tick; drains don't empty cauldrons | assumed: not documented | `pump.rs` | played:0342a42 | adapted |
| B38 | Heat generator, thermal generator, lightning generator; filtration plant with its filters | data: recipes, config defaults | `fluids.rs`, `works.rs`, `generator.rs` | played:0342a42 heat generator beside lava, filtration of dirty water | coded |
| B39 | Assembling machine, induction smelter, energizer, crystal growth chamber, plant growth chamber, stone liquefier and solidifier and the advanced machines | data: recipes, config defaults | `works.rs`, `growth.rs`, `machine.rs` | `rule:plants_know_their_soils` `rule:lanes_stay_in_their_machine` played:0342a42 assembling machine made advanced circuits | coded |
| B40 | Transformers and powered lamps | data: config defaults, blockstates | `power.rs` | `rule:three_sides_take_whichever_way_it_faces` `rule:every_transformer_is_a_block_of_the_mod` played:0342a42 | done |
| B41 | Powered lamps are on or off, for 1 FE/t | assumed: not documented | `power.rs` | played:0342a42 | adapted |
| B42 | Conveyor belts of four speeds, with loaders, sorters, switches, splitters and mergers | data: blockstates, config defaults, docs: guide book | `belts.rs` | `rule:belts_are_read_from_their_state` played:0342a42 belts and the sorter | done |
| B43 | Turbo belts move every tick; what sorters do with items no output lists; "ignore NBT" is stored without effect | assumed: not documented | `belts.rs` |  | adapted |
| B44 | Item silos and experience storages | data: config defaults, lang file | `silo.rs`, `xp.rs` | `rule:levels_take_the_points_they_do_in_the_game` played:0342a42 | done |
| B45 | 20 mB a point of experience; storages hold 50, 100, 250, 500 and 1000 levels | assumed: not found in the documents | `xp.rs` | played:0342a42 | adapted |
| B46 | Auto crafters with patterns, limits and output only to hoppers | data: config defaults, lang file | `crafter.rs`, `crafting.rs` | `rule:a_shape_lies_anywhere_and_mirrored` played:0342a42 auto crafter and advanced auto crafter | done |
| B47 | Auto crafters make shaped, shapeless and transmute recipes only; the numbers of the elite one | assumed: special recipes have no fixed result | `crafting.rs` |  | adapted |
| B48 | Block placer and charging station | data: config defaults | `devices.rs` | played:0342a42 | done |
| B49 | Weather and time controllers spend their energy at a button | docs: guide book, data: config defaults | `works.rs` | played:0342a42 | done |
| B50 | A change of weather, of time and a teleport each cost the whole 8,388,608 FE | assumed: the capacity is listed, the price is not | `works.rs`, `teleport.rs` | played:0342a42 | adapted |
| B51 | Teleporter and inventory teleporter: a linked matrix names the place, also in another dimension; sneak-use links, use in the air clears | data: lang file, docs: guide book | `teleport.rs`, item components | `rule:a_link_is_saved_whole` played:0342a42 by redstone, by key, by hand and to the Nether | done |
| B52 | Key G starts a teleporter; redstone teleports all that stand on it; the energy comes back when nobody could go; no lists of forbidden places | assumed: not documented | `teleport.rs` | played:0342a42 | adapted |
| B53 | Battery box minecarts with their chargers and unchargers | data: config defaults, docs: guide book | `carts.rs` | played:0342a42 the basic charger and uncharger | done |
| B54 | A cart is a plain minecart carrying a box: other mods name it "Minecart", and its energy is lost when it breaks | assumed: whether the original keeps the energy | `carts.rs` | played:0342a42 | adapted |
| B55 | Inventory charger, inventory coal engine | data: lang file, config defaults | `pocket.rs` | `rule:the_engine_keeps_its_fire` played:0342a42 | done |
| B56 | The coal engine leaves the hotbar alone; the charger feeds every item that takes energy | assumed: not documented | `pocket.rs` | played:0342a42 | adapted |
| B57 | Guide book, opened by hand or by hitting a block with it | data: book pages | `book.rs` | `rule:every_page_is_read_and_every_link_leads_somewhere` played:0342a42 | done |
| B58 | The book's bold and uniform letters, its own page picture, and lecterns: it can't be put on one | data: book pages | `book.rs` | played:0342a42 | adapted |
| B59 | Electrician villager with trades, clothes and workplace | data: trades, tags, textures | `villager.rs`, data files | played:0342a42 | done |
| B60 | The electrician's sound is the toolsmith's; houses have weight 2 in villages | assumed: set in the original's code | `villager.rs`, `tools/import_assets.py` | played:0342a42 | adapted |
| B61 | Factories, solar farms, electrician houses and paintings | data: structures, worldgen, painting variants | data files | played:0342a42 | done |
| B62 | Machines in structures start empty, and the plains house's lectern has no book | data: structures | `tools/import_assets.py` |  | adapted |
| B63 | Advancements | data: advancements | data files | played:0342a42 both tabs open | done |
| B64 | Hoe and dirt make farmland; a matrix is copied to another | data: recipes, lang file | `special.rs` | played:0342a42 | done |
| B65 | Any hoe makes farmland, and wears by one | assumed: the recipe names only its type | `special.rs` | played:0342a42 | adapted |
| B66 | Config file of the original | data: config defaults |  |  | dropped |

## Libraries

None.

## API gaps

| Rows | What is missing | Counterpart in NeoForge or Fabric | Request |
|---|---|---|---|

## Compatibility

Only builds that were checked.

| Build | `check` and `fits` | Tests | Played |
|---|---|---|---|
| ee172b7 | ok | 39 ok | no |
| 0342a42 | ok | not run | single player; rows with `played:` |

## Debt

| What | What goes wrong if nobody returns to it |
|---|---|
| Hoppers are refused once for an item kind nobody asked about yet (`accept.rs`) | A hopper's first item goes in a moment later |
| Networks are rebuilt every 100 ticks | Very large cable networks may cost a short pause |
| The press mold maker shows at most 8 recipes | A data pack's ninth mold can't be made |
| Second results of alloy recipes are not made | A data pack's `secondaryResult` is ignored |
