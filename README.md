# Energized Power for Horizon

A port of [Energized Power](https://github.com/JDDev0/EnergizedPower) by JDDev0 to
[Horizon](https://github.com/horizon-rust/horizon). This first part has the coal engine, solar panels, cables, battery
boxes, batteries, the charger and uncharger, the alloy furnace and the materials they need.

JDDev0 did not make this port and does not support it. See `NOTICE` and `LICENSE` (MIT).

## Differences from the original

- B4, B6: how much a coal engine makes from a fuel, and how solar panels follow the sun and the weather, are estimates.
- B8: energy is shared evenly in a cable network, generators before storage. Blocks can't push energy into a cable:
  the network pulls it.
- B11, B14, B16, B18, B20: the creative box's first settings, the alloy furnace's sides and cooling, the wear of tools,
  18 insulators from a wool and how hard blocks are to mine are estimates, too.
- B21: hover over the alloy furnace's arrow for its recipes.
- B22: no upgrades, redstone, comparator or side settings, config file, guide book, villagers, structures or main advancements.
- B23: no batteries 9 and 10, elite battery box or superconductive cable.
- B25: ingots, nuggets, metal blocks, tin ore, raw tin, the alloy furnace, the coal engine's front and the flames and
  arrow on screens were drawn anew, because the original's are made from Minecraft's textures.
- B24: the other machines, fluids, transformers, conveyors and the teleporter are not made yet.
- B1, B2, B3, B5, B7, B9, B10, B12, B13, B15, B17, B19: made from the original's data and documents, but not yet
  confirmed one by one in the game.

## State

0.1.0 is an early version, made with AI help (Claude). It was opened for a short time in single player on Minecraft
26.4.1; not every machine was tried, and multiplayer was not. `PORT.md` lists what was checked and how. Please report
problems in this repository's issues.

## Building

`cargo horizon-mod build --wasm` makes `target/horizon-mod/energizedpower.hmod`.
