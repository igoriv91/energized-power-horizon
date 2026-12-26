# Energized Power for Horizon

A port of [Energized Power](https://github.com/JDDev0/EnergizedPower) by JDDev0 to
[Horizon](https://github.com/horizon-rust/horizon): generators, cables and transformers, machines, fluids, conveyor
belts, storage, auto crafters, teleporters, battery box minecarts, the guide book, the electrician and structures.

JDDev0 did not make this port and does not support it. See `NOTICE` and `LICENSE` (MIT).

## Differences from the original

- B4, B6: how much a coal engine makes from a fuel, and how solar panels follow the sun and the weather, are estimates.
- B8: energy is shared evenly in a cable network, generators before storage. Blocks can't push energy into a cable:
  the network pulls it.
- B11, B14, B16, B18, B20: the creative box's first settings, the alloy furnace's sides and cooling, the wear of tools,
  18 insulators from a wool and how hard blocks are to mine are estimates, too.
- B21: a list of recipes beside each machine. Hover for the ingredients, click to put them in from your inventory,
  Shift-click for as many as you have. The header turns the page.
- B28, B30, B32, B33: what a machine does without energy or room, when the powered furnace gives experience, how long
  press molds last and which sides hoppers can use are estimates.
- B34, B35: no elite molds, no swapping of molds by Shift-click, and sawdust blocks don't burn as fuel.
- B25: crafters, minecarts, book pages, the teleporter matrix, fertilizers, ingots, nuggets, metal blocks, tin ore, raw tin, dusts, rods, press molds, sawdust, the press mold maker,
  the sawmill's front, the alloy furnace, the coal engine's front and the flames and
  arrow on screens, the hammers, the saw blade, the stone pebble, and some icons and windows of machines were drawn anew, because the original's are made from Minecraft's textures.
- B23, B37, B41, B43, B45, B47, B50: numbers the original's documents don't give are estimates: elite carts, lightning,
  ultra high voltage, pump speed, lamps, turbo belts, experience storages, the elite auto crafter, and the price of a
  teleport or a change of weather or time. A sorter's "ignore NBT" button has no effect.
- B24, B66: no choice of which faces of a machine give and take, and no config file.
- B47: auto crafters make shaped, shapeless and transmute recipes only.
- B52: key G starts a teleporter, redstone sends all that stand on it, and no place is forbidden.
- B54: a battery box minecart loses its energy when it breaks, and other mods call it "Minecart".
- B56, B60, B65: what the pocket coal engine and charger touch, the electrician's sound, how often the house appears,
  and which hoes make farmland are estimates.
- B58, B62: the guide book has plain letters and can't be put on a lectern. Machines in structures start empty.
- B1, B2, B3, B5, B7, B9, B10, B12, B13, B15, B17, B19, B26, B27, B29, B31, B22, B38, B39: made from the original's data and documents, but not yet
  confirmed one by one in the game.

## State

0.3.1 has the whole mod but for the differences above. It was made with AI help (Claude) and tried in single player on
Minecraft 26.4.1; not every machine was tried, and multiplayer was not. `PORT.md` lists what was checked and how. Please report
problems in this repository's issues.

## Building

`cargo horizon-mod build --wasm` makes `target/horizon-mod/energizedpower.hmod`.
