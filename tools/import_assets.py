"""Rebuild data/ and assets/ from a checkout of Energized Power (MIT, JDDev0). Reads no Java.

Textures the original made from Minecraft's are replaced by the drawings in art.py, which need Pillow.

Usage: python -I tools/import_assets.py <EnergizedPower checkout>
"""
import gzip
import itertools
import json
import pathlib
import shutil
import struct
import sys

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import art  # noqa: E402

ID = "energizedpower"
source = pathlib.Path(sys.argv[1]) / "src"
MADE, MAIN = source / "generated/resources", source / "main/resources"
DATA, ASSETS = ROOT / "data", ROOT / "assets"

CABLES = ["tin_cable", "copper_cable", "gold_cable", "energized_copper_cable", "energized_gold_cable",
          "energized_crystal_matrix_cable", "superconductive_cable"]
PIPES = ["copper_fluid_pipe", "fluid_pipe", "golden_fluid_pipe", "steel_fluid_pipe", "pressurized_fluid_pipe"]
PANELS = [f"solar_panel_{tier}" for tier in range(1, 8)]
ORES = {"tin_ore": "minecraft:iron_ore", "deepslate_tin_ore": "minecraft:deepslate_iron_ore"}
SOLID = ["raw_tin_block", "tin_block", "silicon_block", "steel_block", "advanced_alloy_block", "sawdust_block"]
FRAMES = [f"{tier}_machine_frame" for tier in ("basic", "hardened", "advanced", "reinforced_advanced", "elite")]
TRANSFORMERS = [f"{volt}transformer_{kind}" for volt in ("lv_", "", "hv_", "ehv_", "uhv_")
                for kind in ("1_to_n", "3_to_3", "n_to_1")]
CONFIGURABLE = [f"configurable_{volt}_transformer" for volt in ("lv", "mv", "hv", "ehv", "uhv")]
BELTS = [f"{tier}item_conveyor_belt" for tier in ("", "fast_", "express_", "turbo_")]
SIZES = ("tiny", "small", "medium", "large", "giant")
TIERS = ("", "advanced_", "elite_")
MACHINES = ["press_mold_maker", "auto_press_mold_maker", "alloy_furnace", "auto_stonecutter", "assembling_machine",
            *(f"{tier}auto_crafter" for tier in TIERS), "crusher", "advanced_crusher", "pulverizer",
            "advanced_pulverizer", "sawmill", "compressor", "metal_press", "plant_growth_chamber", "block_placer",
            "fluid_filler", "fluid_drainer", "fluid_transposer", "filtration_plant", "stone_liquefier",
            "stone_solidifier", "fluid_freezer", "fluid_pump", "advanced_fluid_pump", "drain", "induction_smelter",
            *(f"{tier}powered_furnace" for tier in TIERS), "energizer", "crystal_growth_chamber",
            "weather_controller", "time_controller", "teleporter", "powered_lamp"]
POWER = ["coal_engine", *PANELS, "heat_generator", "thermal_generator", "lightning_generator",
         *(f"{tier}battery_box" for tier in TIERS), "creative_battery_box", *(f"{tier}charger" for tier in TIERS),
         *(f"{tier}uncharger" for tier in TIERS), "charging_station",
         *(f"{tier}minecart_charger" for tier in TIERS), *(f"{tier}minecart_uncharger" for tier in TIERS)]
STORES = ["fluid_tank_small", "fluid_tank_medium", "fluid_tank_large", "creative_fluid_tank",
          *(f"item_silo_{size}" for size in SIZES), "creative_item_silo",
          "xp_drain", *(f"xp_storage_{size}" for size in SIZES)]
BLOCKS = [*SOLID, *ORES, *FRAMES, *BELTS,
          *(f"{belt}_{part}" for part in ("loader", "sorter", "switch", "splitter", "merger") for belt in BELTS),
          *PIPES, *CABLES, *TRANSFORMERS, *CONFIGURABLE, *STORES, *POWER, *MACHINES]
SIXWAY = [*TRANSFORMERS, *(f"{belt}_loader" for belt in BELTS), "block_placer",
          *(f"{tier}minecart_{end}charger" for end in ("", "un") for tier in TIERS)]
# Their blocks and buckets come from the fluids themselves. The colours are this port's own.
FLUIDS = {"dirty_water": {"sprite": "minecraft:block/water_still", "tint": 0xFF6F5A35},
          "liquid_xp": {"sprite": "minecraft:block/water_still", "tint": 0xFF9BE22D, "light_level": 10}}
# Wear: vanilla's tools of the same material. The original's own numbers are only in its code.
TOOLS = {"wooden_hammer": 59, "stone_hammer": 131, "copper_hammer": 190, "iron_hammer": 250,
         "golden_hammer": 32, "diamond_hammer": 1561, "netherite_hammer": 2031, "cutter": 250}
SHAPES = ("gear", "rod", "wire")
# Wear: not in the documents, so a guess.
MOLDS = {f"{tier}{shape}_press_mold": wear
         for tier, wear in (("", 64), ("hardened_", 128), ("advanced_", 256), ("elite_", 512)) for shape in SHAPES}
FILTER = {"charcoal_filter": 200}
BATTERIES = [*(f"battery_{tier}" for tier in range(1, 11)), "creative_battery"]
CARTS = [f"{tier}battery_box_minecart" for tier in TIERS]
METALS = ("tin", "copper", "iron", "gold", "steel", "advanced_alloy", "energized_alloy", "energized_copper",
          "energized_gold", "crystallized_alloy")
PARTS = [f"{metal}_{part}" for part in ("ingot", "nugget", "dust", "plate", "gear", "rod", "wire") for metal in METALS]
PARTS = [name for name in PARTS if (MADE / f"assets/{ID}/items/{name}.json").exists()]
SINGLE = [*TOOLS, *MOLDS, *BATTERIES, *CARTS, *FILTER, "energy_analyzer", "fluid_analyzer", "wrench",
          "machine_configurator", "inventory_charger", "inventory_coal_engine", "inventory_teleporter",
          "teleporter_matrix", "energized_power_book"]
FRONT = ["energized_power_book", *BATTERIES, "energy_analyzer", "fluid_analyzer", "machine_configurator", "wrench",
         "inventory_charger", "inventory_coal_engine", "inventory_teleporter", "teleporter_matrix", *CARTS, *TOOLS,
         "raw_tin", *PARTS]
OTHERS = sorted(path.stem for path in (MADE / f"assets/{ID}/items").glob("*.json"))
OTHERS = [name for name in OTHERS if name not in {*FRONT, *BLOCKS, *MOLDS, *(f"{fluid}_bucket" for fluid in FLUIDS)}]
UPGRADES = [name for name in OTHERS if "upgrade_module" in name]
ITEMS = [*FRONT, *(name for name in OTHERS if name not in UPGRADES), *MOLDS, *UPGRADES]
KEPT = {f"{ID}:{name}" for name in [*BLOCKS, *ITEMS, *FLUIDS, *(f"flowing_{fluid}" for fluid in FLUIDS),
                                    *(f"{fluid}_bucket" for fluid in FLUIDS)]}
KINDS = sorted(path.name for path in (MADE / f"data/{ID}/recipe").iterdir())
SHEETS = sorted(path.stem for path in (MAIN / f"assets/{ID}/textures/gui/container").glob("*.png"))


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def find(relative):
    for root in (MADE, MAIN):
        if (root / relative).exists():
            return root / relative
    raise SystemExit(f"missing {relative}")


def copy(relative):
    if not (ROOT / relative).exists():
        (ROOT / relative).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(find(relative), ROOT / relative)


for folder in (DATA, ASSETS):
    shutil.rmtree(folder, ignore_errors=True)

# Models, with the parents and textures they name.
def texture(name):
    if isinstance(name, dict):
        name = name.get("sprite", "")
    if name.startswith(f"{ID}:"):
        path = f"assets/{ID}/textures/{name.split(':')[1]}.png"
        copy(path)
        if (find(path).parent / (find(path).name + ".mcmeta")).exists():
            copy(path + ".mcmeta")


def models(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in ("model", "parent") and isinstance(value, str) and value.startswith(f"{ID}:"):
                path = f"assets/{ID}/models/{value.split(':')[1]}.json"
                if not (ROOT / path).exists():
                    copy(path)
                    model = read(ROOT / path)
                    models({"parent": model.get("parent", "")})
                    for name in model.get("textures", {}).values():
                        texture(name)
            else:
                models(value)
    elif isinstance(node, list):
        for value in node:
            models(value)


for name in [*BLOCKS, *ITEMS]:
    copy(f"assets/{ID}/items/{name}.json")
    models(read(ROOT / f"assets/{ID}/items/{name}.json"))
for name in BLOCKS:
    copy(f"assets/{ID}/blockstates/{name}.json")
    models(read(ROOT / f"assets/{ID}/blockstates/{name}.json"))

for fluid, look in FLUIDS.items():
    write(DATA / ID / f"horizon/fluid/{fluid}.json", look)
    # The player's own bucket, with the fluid in it.
    write(ASSETS / ID / f"items/{fluid}_bucket.json", {"model": {
        "type": "neoforge:fluid_container", "fluid": f"{ID}:{fluid}", "textures": {
            "base": "minecraft:item/bucket", "fluid": "neoforge:item/mask/bucket_fluid",
            "cover": "neoforge:item/mask/bucket_fluid_cover"}}})

# Screens are drawn from GUI sprites.
sprites = ASSETS / ID / "textures/gui/sprites"
sprites.mkdir(parents=True)
sheets = MAIN / f"assets/{ID}/textures/gui/container"
for name in SHEETS:
    shutil.copy(sheets / f"{name}.png", sprites / f"{name}.png")
shutil.copy(sheets / "sprites/machine_sprites.png", sprites / "machine_sprites.png")

# The original drew these on Minecraft's metals, ores, bricks and furnace: here they are drawn anew.
block_art, item_art = (ASSETS / ID / "textures" / kind for kind in ("block", "item"))
for metal in ("tin", "steel", "redstone_alloy", "advanced_alloy", "energized_copper"):
    if (block_art / f"{metal}_block.png").exists():
        art.panel(art.ramp(art.first(item_art / f"{metal}_ingot.png"))).save(block_art / f"{metal}_block.png")
    if (item_art / f"{metal}_nugget.png").exists():
        art.reshape(item_art / f"{metal}_nugget.png", art.NUGGET)
    art.reshape(item_art / f"{metal}_ingot.png", art.INGOT)
tin = art.ramp(art.first(item_art / "raw_tin.png"))
art.draw(art.CHUNK, tin).save(item_art / "raw_tin.png")
art.lumps(tin).save(block_art / "raw_tin_block.png")
art.draw(art.SPOTS, tin).save(block_art / "tin_ore.png")
(block_art / "deepslate_tin_ore.png").unlink()
# The spots lie over the player's own stone.
WAYS = ("down", "up", "north", "south", "west", "east")
for name, side, end in (("tin_ore", "stone", "stone"), ("deepslate_tin_ore", "deepslate", "deepslate_top")):
    faces = {way: {"texture": "#end" if way in ("down", "up") else "#side", "cullface": way} for way in WAYS}
    spots = {way: {"texture": "#spots", "cullface": way} for way in WAYS}
    cube = {"from": [0, 0, 0], "to": [16, 16, 16]}
    write(ASSETS / ID / f"models/block/{name}.json", {
        "parent": "minecraft:block/block", "render_type": "minecraft:cutout",
        "textures": {"particle": f"minecraft:block/{side}", "side": f"minecraft:block/{side}",
                     "end": f"minecraft:block/{end}", "spots": f"{ID}:block/tin_ore"},
        "elements": [{**cube, "faces": faces}, {**cube, "faces": spots}]})
art.wall().save(block_art / "alloy_furnace_top.png")
art.band(art.wall(), 7).save(block_art / "alloy_furnace_side.png")
engine = art.first(block_art / "coal_engine_side.png")
for lit, name in ((False, "front"), (True, "front_on")):
    art.firebox(art.band(art.wall(), 4), 3, 8, 12, 14, lit).save(block_art / f"alloy_furnace_{name}.png")
    art.firebox(engine.copy(), 3, 7, 12, 13, lit).save(block_art / f"coal_engine_{name}.png")
for name in ("tin_dust", "copper_dust", "iron_dust", "gold_dust", "charcoal_dust", "sawdust"):
    art.reshape(item_art / f"{name}.png", art.DUST)
heap = art.ramp(art.first(item_art / "sawdust.png"))
for metal in ("iron", "steel"):
    art.reshape(item_art / f"{metal}_rod.png", art.ROD)
for name in [*MOLDS, *(f"raw_{shape}_press_mold" for shape in SHAPES)]:
    shape = name.split("_")[-3]
    even = MAIN / f"assets/{ID}/textures/item/hardened_{shape}_press_mold.png"
    art.mold(item_art / f"{name}.png", even, shape == "rod")
art.flecks(heap).save(block_art / "sawdust_block.png")
art.over(art.first(block_art / "sawmill_side.png"), art.HEAP, heap, (3, 3)).save(block_art / "sawmill_front.png")
for side in ("top", "bottom", "front", "side"):
    art.mold_maker(side).save(block_art / f"press_mold_maker_{side}.png")
# Where the original's pictures show Minecraft's blocks: places only, found by comparing with the game's.
for name, frames in read(ROOT / "tools/grounds.json").items():
    path = block_art / f"{name}.png"
    if path.exists():
        art.reground(path, frames).save(path)
art.sheet(art.MAGENTA).save(block_art / "creative_fluid_tank_interior.png")
for size in ("small", "medium", "large"):
    art.sheet(art.LIGHT).save(block_art / f"fluid_tank_{size}_interior.png")
RED = [(38, 20, 20), (56, 30, 30), (78, 42, 42), (100, 54, 54), (120, 66, 66), (140, 80, 80), (162, 98, 98), (186, 122, 122)]
for tier, shades in (("", art.DARK), ("advanced_", RED), ("elite_", art.AZURE)):
    for side in ("top", "bottom", "front", "side", "back"):
        path = block_art / f"{tier}auto_crafter_{side}.png"
        if path.exists():
            art.crafter(shades, side).save(path)
art.reshape(item_art / "crystallized_alloy_ingot.png", art.INGOT)
for tier in TIERS:
    box = art.ramp(art.first(MAIN / f"assets/{ID}/textures/block/{tier}battery_box_side.png"))
    art.cart(box, (216, 208, 72) if tier else (90, 90, 96)).save(item_art / f"{tier}battery_box_minecart.png")
art.book().save(item_art / "energized_power_book.png")
art.matrix().save(item_art / "teleporter_matrix.png")
BONE = [(96, 92, 80), (128, 124, 110), (158, 154, 140), (184, 180, 166), (204, 200, 188), (220, 217, 206), (234, 232, 224), (246, 245, 240)]
CHIPS = [(70, 130, 210), (222, 170, 50), (92, 168, 70), (186, 60, 60)]
art.fertilizer([(*shade, 255) for shade in BONE], CHIPS).save(item_art / "basic_fertilizer.png")
for tier, chips in (("good", [(236, 232, 210), (40, 70, 20)]), ("advanced", [(250, 206, 120), (90, 10, 14)])):
    path = item_art / f"{tier}_fertilizer.png"
    art.fertilizer(art.ramp(art.first(path)), chips).save(path)
PANEL, HOLLOW = (198, 198, 198, 255), (139, 139, 139, 255)
for name, at in (("coal_engine", (81, 28)), ("alloy_furnace", (36, 37)), ("machine_sprites", (0, 121))):
    sheet = Image.open(sprites / f"{name}.png").convert("RGBA")
    lit = name == "machine_sprites"
    sheet.paste(art.fire(PANEL) if lit else art.shape(art.FLAME, HOLLOW, PANEL), at)
    if name != "coal_engine":
        arrow = art.shape(art.ARROW, (255, 255, 255, 255) if lit else HOLLOW, PANEL)
        sheet.paste(arrow, (0, 58) if lit else (80, 34))
    sheet.save(sprites / f"{name}.png")


# The arrows of the machines, and no pictures of Minecraft's items in the slots.
arrow = art.shape(art.ARROW, HOLLOW, PANEL)
for name, at in (("crusher", (80, 34)), ("powered_furnace", (80, 34)), ("pulverizer", (68, 34)), ("sawmill", (68, 34)),
                 ("metal_press", (80, 42)), ("press_mold_maker", (7, 35)), ("advanced_crusher", (90, 34)),
                 ("advanced_pulverizer", (90, 34)), ("crystal_growth_chamber", (80, 34)), ("energizer", (89, 34)),
                 ("induction_smelter", (104, 34)), ("auto_press_mold_maker", (84, 43)), ("auto_stonecutter", (84, 43)),
                 ("fluid_freezer", (83, 43)), ("stone_liquefier", (112, 34)), ("plant_growth_chamber", (103, 34)),
                 *((f"{tier}auto_crafter", (89, 34)) for tier in TIERS)):
    sheet = Image.open(sprites / f"{name}.png").convert("RGBA")
    if name == "metal_press":
        sheet.paste(arrow.crop((0, 8, 24, 17)), at)
    elif name == "press_mold_maker":
        sheet.paste(PANEL, (7, 35, 25, 52))
        sheet.paste(arrow.rotate(-90, expand=True).resize((17, 16), 0), at)
        sheet.paste(HOLLOW, (8, 17, 24, 33))
    else:
        sheet.paste(arrow, at)
    if name not in ("pulverizer", "sawmill", "press_mold_maker"):
        art.emptied(sheet)
    if name in ("pulverizer", "sawmill"):
        sheet.paste(HOLLOW, (134, 35, 150, 51))
        if name == "pulverizer":
            sheet.paste(HOLLOW, (107, 35, 123, 51))
    sheet.save(sprites / f"{name}.png")


for path in (MADE / f"assets/{ID}/lang").glob("*.json"):
    words = read(path)
    # The game asks for a profession of a mod by its whole name.
    electrician = words.get("entity.minecraft.villager.electrician")
    if electrician:
        words[f"entity.minecraft.villager.{ID}:electrician"] = electrician
        # As NeoForge names it, which other mods use.
        words[f"entity.minecraft.villager.{ID}.electrician"] = electrician
    write(ASSETS / ID / "lang" / path.name, words)

DIM, LIT = (46, 46, 46, 255), (139, 139, 139, 255)
for name, box, colour in (("assembling_machine", (100, 36), LIT), ("machine_sprites", (24, 58), (76, 76, 76, 255))):
    sheet = Image.open(sprites / f"{name}.png").convert("RGBA")
    sheet.paste(art.shape(art.ARROW, colour, DIM), box)
    if name == "machine_sprites":
        sheet.paste(art.xp_bar(True), (0, 251))
    sheet.save(sprites / f"{name}.png")
for name in ("teleporter", "inventory_teleporter"):
    art.emptied(Image.open(sprites / f"{name}.png").convert("RGBA")).save(sprites / f"{name}.png")
sheet = Image.open(sprites / "xp_storage.png").convert("RGBA")
sheet.paste(art.xp_bar(False), (7, 49))
sheet.save(sprites / "xp_storage.png")

# Tools and windows that were parts of Minecraft's pictures.
art.trimmed(Image.open(sprites / "machine_sprites.png").convert("RGBA")).save(sprites / "machine_sprites.png")
sheet = Image.open(sprites / "filtration_plant.png").convert("RGBA")
art.hatched(art.hatched(sheet, (62, 44)), (134, 44)).save(sprites / "filtration_plant.png")
art.saw_blade().save(item_art / "saw_blade.png")
for path in item_art.glob("*_hammer.png"):
    art.hammer(Image.open(path).convert("RGBA")).save(path)
art.regrip(Image.open(item_art / "cutter.png").convert("RGBA"), art.CUTTER_GRIP).save(item_art / "cutter.png")
art.draw(art.PEBBLE, [(*shade, 255) for shade in art.GREY]).save(item_art / "stone_pebble.png")
for side, text, shades in (("side", art.SOIL, art.EARTH), ("front", art.WAVES, art.WATER)):
    path = block_art / f"plant_growth_chamber_{side}.png"
    art.over(Image.open(path).convert("RGBA"), text, shades, (3, 10)).save(path)
window = art.first(block_art / "powered_furnace_front.png").crop((1, 1, 15, 8))
for name in ("front", "front_on"):
    path = block_art / f"induction_smelter_{name}.png"
    smelter = Image.open(path).convert("RGBA")
    smelter.paste(window, (1, 1))
    smelter.save(path)

# Tags, of what is kept. A tag that is left empty is not there for recipes to ask for.
tags = {}
for path in (MADE / "data").glob("*/tags/*/**/*.json"):
    where = path.relative_to(MADE / "data")
    if where.parts[0] in (ID, "c", "minecraft") and where.parts[2] in ("item", "block", "fluid"):
        tags[where] = [v if isinstance(v, str) else v["id"] for v in read(path)["values"]]
theirs = {(w.parts[2], f"#{w.parts[0]}:{'/'.join(w.parts[3:])[:-5]}") for w in tags}
while True:
    full = {(w.parts[2], f"#{w.parts[0]}:{'/'.join(w.parts[3:])[:-5]}") for w, values in tags.items() if values}
    slim = {w: [v for v in values if v in KEPT or (w.parts[2], v) in full] for w, values in tags.items()}
    if slim == tags:
        break
    tags = slim
for where, values in tags.items():
    if values:
        # Other packs fill these tags too, and one missing entry would throw the whole tag away.
        write(DATA / where, {"values": [{"id": value, "required": False} for value in values]})


def there(ask):
    if isinstance(ask, list):
        return any(map(there, ask))
    if isinstance(ask, dict):
        return there(ask.get("ingredient", ask.get("id", "")))
    if ask.startswith("#"):
        return ("item", ask) in full or ("item", ask) not in theirs
    return not ask.startswith(f"{ID}:") or ask in KEPT


def asks(recipe):
    for key in ("ingredient", "base", "addition", "template", "pressMold"):
        if key in recipe:
            yield recipe[key]
    yield from recipe.get("key", {}).values()
    for entry in recipe.get("ingredients", []):
        yield entry


def makes(recipe):
    for key in ("result", "secondaryResult"):
        if key in recipe:
            result = recipe[key].get("result", recipe[key])
            yield result.get("id", f"{ID}:")


recipes = 0
for kind in KINDS:
    for path in sorted((MADE / f"data/{ID}/recipe/{kind}").rglob("*.json")):
        recipe = read(path)
        if all(map(there, [*makes(recipe), *asks(recipe)])):
            recipes += 1
            write(DATA / path.relative_to(MADE / "data"), recipe)
            unlock = MADE / f"data/{ID}/advancement/recipes" / path.relative_to(MADE / f"data/{ID}/recipe")
            if unlock.exists():
                write(DATA / unlock.relative_to(MADE / "data"), read(unlock))

# The advancements of what is kept.
def names(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in ("items", "id") and isinstance(value, (str, list)):
                yield from [value] if isinstance(value, str) else value
            else:
                yield from names(value)
    elif isinstance(node, list):
        for value in node:
            yield from names(value)


for path in (MADE / f"data/{ID}/advancement/main").rglob("*.json"):
    advancement = read(path)
    if not all(map(there, names(advancement["criteria"]))):
        raise SystemExit(f"{path.name} asks for what is not there")
    background = advancement.get("display", {}).get("background", "")
    if background.startswith(f"{ID}:"):
        texture(background)
    # The coal engine for the pocket keeps its state in a component of this port's own.
    components = advancement.get("display", {}).get("icon", {}).get("components", {})
    for name in ("active", "working"):
        components.pop(f"{ID}:{name}", None)
    write(DATA / path.relative_to(MADE / "data"), advancement)

# The electrician: what the profession sells is data, the profession itself is in villager.rs.
for part in ("trade_set", "villager_trade", "tags/villager_trade", "painting_variant", "worldgen/structure",
             "worldgen/structure_set", "worldgen/template_pool", "tags/worldgen/biome"):
    for path in (MADE / f"data/{ID}/{part}").rglob("*.json"):
        write(DATA / path.relative_to(MADE / "data"), read(path))
# One name the game does not know yet would empty the whole tag, and take every painting out of the game. The
# electrician's place of work needs no tag: villager.rs names it.
write(DATA / "minecraft/tags/painting_variant/placeable.json",
      {"values": [{"id": f"{ID}:{name}", "required": False} for name in ("gear", "factory")]})
for name in ("factory", "gear"):
    copy(f"assets/{ID}/textures/painting/{name}.png")
for who in ("villager", "zombie_villager"):
    clothes = ASSETS / ID / f"textures/entity/{who}/profession/electrician.png"
    clothes.parent.mkdir(parents=True, exist_ok=True)
    art.electrician().save(clothes)


def retag(raw, change):
    """Reads the binary tags of a structure, lets `change` edit them, and writes them again."""
    at = 0

    def take(kind):
        nonlocal at
        value, = struct.unpack_from(">" + kind, raw, at)
        at += struct.calcsize(">" + kind)
        return value

    def text():
        nonlocal at
        length = take("H")
        at += length
        return raw[at - length:at]

    def value(tag):
        if tag in (1, 2, 3, 4, 5, 6):
            return tag, take(" bhiqfd"[tag])
        if tag == 8:
            return tag, text()
        if tag in (7, 11, 12):
            return tag, [take({7: "b", 11: "i", 12: "q"}[tag]) for _ in range(take("i"))]
        if tag == 9:
            kind, length = take("b"), take("i")
            return tag, (kind, [value(kind) for _ in range(length)])
        if tag != 10:
            raise ValueError(f"tag {tag}")
        found = {}
        while (kind := take("b")) != 0:
            name = text()
            found[name] = value(kind)
        return tag, found

    def put(node):
        tag, held = node
        if tag in (1, 2, 3, 4, 5, 6):
            return struct.pack(">" + " bhiqfd"[tag], held)
        if tag == 8:
            return struct.pack(">H", len(held)) + held
        if tag in (7, 11, 12):
            return struct.pack(f">i{len(held)}{ {7: 'b', 11: 'i', 12: 'q'}[tag] }", len(held), *held)
        if tag == 9:
            return struct.pack(">bi", held[0], len(held[1])) + b"".join(map(put, held[1]))
        entries = (struct.pack(">bH", child[0], len(name)) + name + put(child) for name, child in held.items())
        return b"".join(entries) + b"\0"

    kind, name = take("b"), text()
    root = value(kind)
    change(root[1])
    return struct.pack(">bH", kind, len(name)) + name + put(root)


def emptied(root):
    """This port's blocks save themselves in their own way: in a structure they start empty."""
    palette = [state[1][b"Name"][1].decode() for state in root[b"palette"][1][1]]
    for _, block in root[b"blocks"][1][1]:
        name = palette[block[b"state"][1]]
        if name.startswith(f"{ID}:") and name.split(":")[1] not in BLOCKS:
            raise SystemExit(f"a structure has {name}")
        if name.startswith(f"{ID}:"):
            block.pop(b"nbt", None)
        elif b"nbt" in block:
            for key in (b"Book", b"Page", b"ForgeCaps"):
                block[b"nbt"][1].pop(key, None)


for path in (MAIN / f"data/{ID}/structure").rglob("*.nbt"):
    where = DATA / path.relative_to(MAIN / "data")
    where.parent.mkdir(parents=True, exist_ok=True)
    where.write_bytes(gzip.compress(retag(gzip.decompress(path.read_bytes()), emptied), mtime=0))
# A house of the electrician in every kind of village. How often is not in the data: as an ordinary house of theirs.
for kind in ("plains", "desert", "savanna", "snowy", "taiga"):
    write(DATA / ID / f"worldgen/template_pool/village/{kind}/houses.json", {
        "horizon:add_to": f"minecraft:village/{kind}/houses",
        "elements": [{"weight": 2, "element": {
            "element_type": "minecraft:legacy_single_pool_element", "projection": "rigid",
            "location": f"{ID}:village/{kind}/houses/electrician_1", "processors": {"processors": []}}}]})

# The guide book, as one list of pages with their texts in a row.
COLOURS = {"black": 0x202020, "gold": 0xB06A00, "blue": 0x3044C8, "dark_green": 0x187018}
chapters = MADE / f"assets/{ID}/book_pages/chapters"
pages = {f"{ID}:chapters/{path.relative_to(chapters).as_posix()[:-5]}": read(path)
         for path in sorted(chapters.rglob("*.json"))}


def runs(node, page, colour="black", link=None):
    if isinstance(node, str):
        node = {"text": node}
    colour = node.get("color", colour)
    click = node.get("click_event", {})
    if click.get("action") == "open_url":
        link = {"url": click["url"]}
    elif click.get("action") == "change_page":
        link = {"page": 1 + list(pages).index(page["changePageIntToId"][str(click["page"])])}
    run = {"colour": COLOURS.get(colour, 0x202020), **(link or {})}
    key = node.get("translate", node.get("keybind"))
    if key:
        yield {"key": key, **run}
    elif node.get("text"):
        yield {"text": node["text"], **run}
    for child in node.get("extra", []):
        yield from runs(child, page, colour, link)


def listed(value):
    return [value] if isinstance(value, str) else value


def pictured(name):
    stem = pathlib.PurePosixPath(name).stem.removesuffix("_on")
    if f"{ID}:{stem}" in KEPT:
        return f"{ID}:{stem}"
    shutil.copy(MAIN / f"assets/{ID}/{name.split(':')[1]}", sprites / f"{stem}.png")
    return f"@{stem}"


book = [{"title": f"item.{ID}.energized_power_book", "pictures": [f"{ID}:energized_power_book"], "blocks": [],
         "runs": [{"key": f"book.{ID}.front.cover.text", "colour": COLOURS["black"]}]}]
for page in pages.values():
    entry = {"pictures": [*map(pictured, listed(page.get("image", []))), *listed(page.get("block", []))],
             "blocks": listed(page.get("block", [])), "runs": list(runs(page.get("content", ""), page))}
    if "title" in page:
        entry["title"] = page["title"]["translate"]
    book.append(entry)
write(ROOT / "src/book.json", book)
art.page(160, 204).save(sprites / "book_page.png")
# The book copies these from the original.
for name, icon in art.mode_icons().items():
    icon.save(sprites / f"{name}.png")

for part in ("worldgen/feature", "worldgen/placed_feature", "neoforge/biome_modifier"):
    for path in (MADE / f"data/{ID}/{part}").glob("*tin_ore.json"):
        write(DATA / path.relative_to(MADE / "data"), read(path))


def box(*sides):
    return [side / 16 for side in sides]


ARMS = {"down": box(6, 0, 6, 10, 6, 10), "up": box(6, 10, 6, 10, 16, 10), "north": box(6, 6, 0, 10, 10, 6),
        "south": box(6, 6, 10, 10, 10, 16), "west": box(0, 6, 6, 6, 10, 10), "east": box(10, 6, 6, 16, 10, 10)}
BOOL = {"type": "boolean"}


def joined(core, arms, values):
    """A box in the middle and an arm for each side that has one of the `values`."""
    shapes = {}
    for sides in itertools.product(values, repeat=6):
        on = [arms[value][side] for side, value in zip(ARMS, sides) if value in arms]
        shapes[",".join(sides)] = [core, *on]
    return {"properties": list(ARMS), "values": shapes}


def reach(low, high, depth):
    span = {"down": (0, depth), "up": (16 - depth, 16), "north": (0, depth), "south": (16 - depth, 16),
            "west": (0, depth), "east": (16 - depth, 16)}
    made = {}
    for side, (start, end) in span.items():
        axis = {"down": 1, "up": 1, "north": 2, "south": 2, "west": 0, "east": 0}[side]
        one, two = [low] * 3, [high] * 3
        one[axis], two[axis] = start, end
        made[side] = box(*one, *two)
    return made


def block(name):
    if name in ORES:
        return {"template": ORES[name]}
    made = {"template": "minecraft:iron_block",
            "properties": {"hardness": 5.0, "explosion_resistance": 6.0, "sounds": "minecraft:iron_block",
                           "requires_tool": True}}
    states = (ASSETS / ID / "blockstates" / f"{name}.json").read_text(encoding="utf-8")
    if name in CABLES:
        made["properties"] = {"hardness": 0.5, "explosion_resistance": 0.5, "sounds": "minecraft:white_wool",
                              "requires_tool": False, "occludes": False}
        made["state_properties"] = {side: BOOL for side in (*ARMS, "waterlogged")}
        shapes = {}
        for on in itertools.product((False, True), repeat=6):
            arms = [arm for arm, is_on in zip(ARMS.values(), on) if is_on]
            shapes[",".join(str(is_on).lower() for is_on in on)] = [box(6, 6, 6, 10, 10, 10), *arms]
        made["shapes"] = {"properties": list(ARMS), "values": shapes}
    elif name in PIPES:
        values = ["not_connected", "connected", "extract"]
        made["properties"] |= {"occludes": False}
        made["state_properties"] = {side: {"type": "enum", "values": values} for side in ARMS}
        made["shapes"] = joined(box(4, 4, 4, 12, 12, 12), {"connected": reach(4, 12, 4), "extract": reach(3, 13, 4)},
                                values)
    elif name in CONFIGURABLE:
        values = ["not_connected", "receive", "extract"]
        made["state_properties"] = {side: {"type": "enum", "values": values} for side in ARMS}
    elif name in BELTS:
        flat = ["north_south", "south_north", "west_east", "east_west"]
        made["state_properties"] = {"facing": {"type": "enum", "values": [
            *flat, *(f"{way}_{line}" for way in ("ascending", "descending") for line in flat)]}}
        made["properties"] |= {"hardness": 2.5, "occludes": False}
        made["shapes"] = {"properties": ["facing"], "default": [box(0, 0, 0, 16, 8, 16)],
                          "values": {line: [box(0, 0, 0, 16, 1, 16)] for line in flat}}
    elif name == "xp_drain":
        made["properties"]["occludes"] = False
        made["state_properties"] = {"facing": {"type": "enum", "values": ["north", "south", "west", "east"]}}
        made["shapes"] = {"default": [box(0, 0, 0, 16, 1, 16)]}
    elif name == "powered_lamp":
        levels = [str(level) for level in range(16)]
        made["state_properties"] = {"level": {"type": "enum", "values": levels}}
        made["state_light"] = {"properties": ["level"], "values": {level: int(level) for level in levels}, "default": 0}
        made["properties"] |= {"hardness": 0.3, "explosion_resistance": 0.3, "sounds": "minecraft:glass",
                               "requires_tool": False}
    elif name in PANELS:
        made["properties"]["occludes"] = False
        made["shapes"] = {"default": [box(0, 0, 0, 16, 4, 16)]}
    elif "facing=" in states:
        made["state_properties"] = {"facing": {"type": "enum", "values": ["north", "south", "west", "east"]}}
        if name in SIXWAY:
            made["state_properties"]["facing"]["values"] += ["up", "down"]
    for key in ("working", "powered", "hit_by_lightning_bolt"):
        if f"{key}=" in states:
            made.setdefault("state_properties", {})[key] = BOOL
    if "fluid_tank" in name:
        made["properties"]["occludes"] = False
    if name == "press_mold_maker":
        made["template"] = "minecraft:bricks"
        made["properties"] |= {"hardness": 2.0, "sounds": "minecraft:bricks"}
    elif name == "sawdust_block":
        made["template"] = "minecraft:oak_planks"
        made["properties"] = {"hardness": 2.0, "explosion_resistance": 3.0, "sounds": "minecraft:oak_planks",
                              "requires_tool": False}
    if name.startswith("creative"):
        made["properties"] |= {"hardness": -1.0, "explosion_resistance": 3600000.0}
    return made


for name in BLOCKS:
    write(DATA / ID / "horizon/block" / f"{name}.json", block(name))
    table = MADE / f"data/{ID}/loot_table/blocks/{name}.json"
    if table.exists():
        write(DATA / table.relative_to(MADE / "data"), read(table))
    elif not name.startswith("creative"):
        raise SystemExit(f"{name} would drop nothing")

for name in ITEMS:
    item = {"template": "minecraft:paper"}
    if name in TOOLS:
        item["components"] = {"minecraft:max_damage": TOOLS[name], "minecraft:damage": 0}
    if name in MOLDS or name in FILTER:
        item["components"] = {"minecraft:max_damage": (MOLDS | FILTER)[name], "minecraft:damage": 0}
    if name in SINGLE:
        item["max_stack_size"] = 1
    write(DATA / ID / "horizon/item" / f"{name}.json", item)

MENUS = {"alloy_furnace": (6, [4, 5]), "energy_block": (1, []), "creative_battery_box": (1, []),
         "press_mold_maker": (2, [1]),
         **{name: (1, []) for name in ("fluid_tank_small", "fluid_tank_medium", "fluid_tank_large",
                                       "creative_fluid_tank")},
         **{f"item_silo_{size}": (3, [0, 1, 2]) for size in SIZES}, "creative_item_silo": (3, [0, 1, 2]),
         **{f"{belt}_{part}": (1, []) for belt in BELTS for part in ("loader", "sorter")}}
# Of the machines in src/, as `cargo test menus_for_the_importer -- --ignored` writes them.
MENUS |= {"inventory_charger": (3, []), "inventory_teleporter": (1, []), "energized_power_book": (1, [])}
MENUS |= read(ROOT / "tools/menus.json")
for name, (slots, results) in MENUS.items():
    write(DATA / ID / "horizon/menu" / f"{name}.json", {"slots": slots, "data_slots": 40, "results": results})
write(DATA / ID / "horizon/creative_tab/upgrades.json",
      {"title": "Energized Power (Upgrades)", "icon": f"{ID}:basic_upgrade_module",
       "items": [f"{ID}:{name}" for name in UPGRADES]})
write(DATA / ID / "horizon/creative_tab/tab.json",
      {"title": "Energized Power", "icon": f"{ID}:basic_solar_cell",
       "items": [f"{ID}:{name}" for name in [*BLOCKS, *ITEMS, *(f"{fluid}_bucket" for fluid in FLUIDS)]
                 if name not in UPGRADES]})
print(len(BLOCKS), "blocks,", len(ITEMS), "items,", recipes, "recipes")
