"""Rebuild data/ and assets/ from a checkout of Energized Power (MIT, JDDev0). Reads no Java.

Textures the original made from Minecraft's are replaced by the drawings in art.py, which need Pillow.

Usage: python -I tools/import_assets.py <EnergizedPower checkout>
"""
import itertools
import json
import pathlib
import shutil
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
          "energized_crystal_matrix_cable"]
PANELS = [f"solar_panel_{tier}" for tier in range(1, 8)]
ORES = {"tin_ore": "minecraft:iron_ore", "deepslate_tin_ore": "minecraft:deepslate_iron_ore"}
SOLID = ["raw_tin_block", "tin_block", "silicon_block", "steel_block", "advanced_alloy_block"]
MACHINES = ["alloy_furnace", "coal_engine", "charger", "uncharger", "battery_box", "advanced_battery_box",
            "creative_battery_box"]
BLOCKS = [*MACHINES[:2], *PANELS, *CABLES, *MACHINES[2:], *ORES, *SOLID]
# Wear: vanilla's tools of the same material. The original's own numbers are only in its code.
TOOLS = {"wooden_hammer": 59, "stone_hammer": 131, "copper_hammer": 190, "iron_hammer": 250,
         "golden_hammer": 32, "diamond_hammer": 1561, "netherite_hammer": 2031, "cutter": 250}
BATTERIES = [f"battery_{tier}" for tier in range(1, 9)]
ITEMS = [*BATTERIES, "energy_analyzer", *TOOLS, "raw_tin", "tin_ingot", "tin_nugget", "tin_plate", "copper_plate",
         "iron_plate", "gold_plate", "silicon", "steel_ingot", "steel_nugget", "steel_plate", "redstone_alloy_ingot",
         "advanced_alloy_ingot", "energized_copper_ingot", "tin_wire", "copper_wire", "gold_wire", "cable_insulator",
         "basic_circuit", "basic_solar_cell", "basic_machine_frame"]
KEPT = {f"{ID}:{name}" for name in [*BLOCKS, *ITEMS]}
KINDS = ("crafting", "smelting", "blasting", "smithing", "charger", "alloy_furnace")
SHEETS = ["alloy_furnace", "coal_engine", "charger", "uncharger", "generic_energy", "creative_battery_box"]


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
PANEL, HOLLOW = (198, 198, 198, 255), (139, 139, 139, 255)
for name, at in (("coal_engine", (81, 28)), ("alloy_furnace", (36, 37)), ("machine_sprites", (0, 121))):
    sheet = Image.open(sprites / f"{name}.png").convert("RGBA")
    lit = name == "machine_sprites"
    sheet.paste(art.fire(PANEL) if lit else art.shape(art.FLAME, HOLLOW, PANEL), at)
    if name != "coal_engine":
        arrow = art.shape(art.ARROW, (255, 255, 255, 255) if lit else HOLLOW, PANEL)
        sheet.paste(arrow, (0, 58) if lit else (80, 34))
    sheet.save(sprites / f"{name}.png")


def wanted(key):
    kind, _, rest = key.partition(".")
    if kind in ("item", "block", "container"):
        return f"{ID}:{rest.partition('.')[2]}" in KEPT
    return kind == "itemGroup" and not rest.endswith("upgrades") or kind in ("tooltip", "txt")


for path in (MADE / f"assets/{ID}/lang").glob("*.json"):
    write(ASSETS / ID / "lang" / path.name, {k: v for k, v in read(path).items() if wanted(k)})

# Tags, of what is kept. A tag that is left empty is not there for recipes to ask for.
tags = {}
for path in (MADE / "data").glob("*/tags/*/**/*.json"):
    where = path.relative_to(MADE / "data")
    if where.parts[0] in (ID, "c", "minecraft") and where.parts[2] in ("item", "block"):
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
    if ask.startswith("#"):
        return ("item", ask) in full or ("item", ask) not in theirs
    return not ask.startswith(f"{ID}:") or ask in KEPT


def asks(recipe):
    for key in ("ingredient", "base", "addition", "template"):
        if key in recipe:
            yield recipe[key]
    yield from recipe.get("key", {}).values()
    for entry in recipe.get("ingredients", []):
        yield entry["ingredient"] if isinstance(entry, dict) else entry


recipes = 0
for kind in KINDS:
    for path in sorted((MADE / f"data/{ID}/recipe/{kind}").rglob("*.json")):
        recipe = read(path)
        if there(recipe.get("result", {}).get("id", f"{ID}:")) and all(map(there, asks(recipe))):
            recipes += 1
            write(DATA / path.relative_to(MADE / "data"), recipe)
            unlock = MADE / f"data/{ID}/advancement/recipes" / path.relative_to(MADE / f"data/{ID}/recipe")
            if unlock.exists():
                write(DATA / unlock.relative_to(MADE / "data"), read(unlock))

for part in ("worldgen/feature", "worldgen/placed_feature", "neoforge/biome_modifier"):
    for path in (MADE / f"data/{ID}/{part}").glob("*tin_ore.json"):
        write(DATA / path.relative_to(MADE / "data"), read(path))


def box(*sides):
    return [side / 16 for side in sides]


ARMS = {"down": box(6, 0, 6, 10, 6, 10), "up": box(6, 10, 6, 10, 16, 10), "north": box(6, 6, 0, 10, 10, 6),
        "south": box(6, 6, 10, 10, 10, 16), "west": box(0, 6, 6, 6, 10, 10), "east": box(10, 6, 6, 16, 10, 10)}
BOOL = {"type": "boolean"}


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
    elif name in PANELS:
        made["properties"]["occludes"] = False
        made["shapes"] = {"default": [box(0, 0, 0, 16, 4, 16)]}
    elif "facing=" in states:
        made["state_properties"] = {"facing": {"type": "enum", "values": ["north", "south", "west", "east"]}}
        if "working=" in states:
            made["state_properties"]["working"] = BOOL
    if name == "creative_battery_box":
        made["properties"] |= {"hardness": -1.0, "explosion_resistance": 3600000.0}
    return made


for name in BLOCKS:
    write(DATA / ID / "horizon/block" / f"{name}.json", block(name))
    table = MADE / f"data/{ID}/loot_table/blocks/{name}.json"
    if table.exists():
        write(DATA / table.relative_to(MADE / "data"), read(table))
    elif name != "creative_battery_box":
        raise SystemExit(f"{name} would drop nothing")

for name in ITEMS:
    item = {"template": "minecraft:paper"}
    if name in TOOLS:
        item["components"] = {"minecraft:max_damage": TOOLS[name], "minecraft:damage": 0}
    if name in TOOLS or name in BATTERIES or name == "energy_analyzer":
        item["max_stack_size"] = 1
    write(DATA / ID / "horizon/item" / f"{name}.json", item)

MENUS = {"coal_engine": (1, 6, []), "alloy_furnace": (6, 8, [4, 5]), "charger": (1, 6, []), "uncharger": (1, 2, []),
         "energy_block": (1, 2, []), "creative_battery_box": (1, 2, [])}
for name, (slots, data, results) in MENUS.items():
    write(DATA / ID / "horizon/menu" / f"{name}.json", {"slots": slots, "data_slots": data, "results": results})
write(DATA / ID / "horizon/creative_tab/tab.json",
      {"title": "Energized Power", "icon": f"{ID}:basic_solar_cell",
       "items": [f"{ID}:{name}" for name in [*BLOCKS, *ITEMS]]})
print(len(BLOCKS), "blocks,", len(ITEMS), "items,", recipes, "recipes")
