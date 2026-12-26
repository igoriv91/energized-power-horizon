"""This port's own drawings, in place of textures the original made from Minecraft's. Needs Pillow.

Digits are shades from 0, the darkest, to 7, the lightest; a dot is clear.
"""
from PIL import Image

INGOT = """
................
................
................
................
.........110....
.......1155510..
.....1155555570.
...115555557730.
.11555555773320.
.14755577333220.
.1444773333220..
.144443333220...
.0344433220.....
..00343220......
....00000.......
................
"""
NUGGET = """
................
................
................
................
..........10....
........1150....
......116530....
.....1676530....
.....1765420....
.....155320.....
......0000......
................
................
................
................
................
"""
CHUNK = """
................
................
.....000........
....067500......
...0675443000...
...06544305650..
..0554430565430.
..0443300544330.
.05633067043320.
.06544065400200.
.05443054430....
..043320432000..
..0022204320560.
....0000220430..
........00000...
................
"""
SPOTS = """
................
..23............
.2674.....33....
.35653...2675...
..243....35642..
..........243...
.....33.........
....26753.......
....356542...23.
.....2442...2674
.............354
..33.........2..
.2675....33.....
.35642..2674....
..243...35653...
.........242....
"""
# A flame of three tongues, 14 by 14.
FLAME = """
..............
......3.......
......43......
.3....453.....
.43..3564...3.
.453.4665..34.
.4643566535453
34654667655653
35665677666653
35667777776653
35677777777653
.367777777763.
..3677777763..
...33333333...
"""
ARROW = """
........................
..............#.........
..............###.......
..............#####.....
..............#######...
..............#########.
.#######################
.#######################
.#######################
.#######################
..............#########.
..............#######...
..............#####.....
..............###.......
..............#.........
........................
........................
"""


def rows(text):
    return text.split()


def plate():
    """A pressed metal panel: a bevel, a sheen across it and a bolt in each corner."""
    shades = []
    for y in range(16):
        for x in range(16):
            if y == 0 or x == 0:
                shade = 1 if x == 15 or y == 15 else 3
            elif x == 15 or y == 15:
                shade = 0
            else:
                band = (x + y) % 22
                shade = 6 if band in (9, 10) else 5 if band in (6, 7, 8, 13) else 4
                if (x * 5 + y * 3) % 11 == 0:
                    shade -= 1
            if (x in (2, 13)) and (y in (2, 13)):
                shade = 7
            elif (x in (3, 14)) and (y in (3, 14)):
                shade = 2
            shades.append(shade)
    return shades


PLATE = plate()


def bricks():
    """Bricks of 5 by 3 with their mortar, as shades; None is mortar."""
    shades = []
    for y in range(16):
        course = y // 4
        for x in range(16):
            along = (x + course * 3) % 8
            if y % 4 == 3 or along == 7:
                shades.append(None)
            else:
                shades.append((5 if y % 4 == 0 else 4 if y % 4 == 1 else 3) - (1 if along == 6 else 0)
                              + (1 if (along * 3 + course * 5 + x) % 9 == 0 else 0))
    return shades


def luminance(pixel):
    return pixel[0] * 0.3 + pixel[1] * 0.59 + pixel[2] * 0.11


def ramp(image):
    """Eight shades from the colours of a picture, dark to light."""
    pixels = sorted((p for p in image.convert("RGBA").getdata() if p[3] > 200), key=luminance)
    dark, middle, light = (pixels[int((len(pixels) - 1) * at)][:3] for at in (0.04, 0.5, 0.97))
    if luminance(light) - luminance(dark) < 60:
        dark = tuple(int(c * 0.6) for c in dark)
        light = tuple(min(255, int(c * 1.2) + 12) for c in light)

    def mix(a, b, part):
        return tuple(round(p + (q - p) * part) for p, q in zip(a, b)) + (255,)

    return [mix(dark, middle, at / 4) if at < 4 else mix(middle, light, (at - 4) / 3) for at in range(8)]


def draw(text, shades):
    lines = rows(text)
    image = Image.new("RGBA", (len(lines[0]), len(lines)))
    for y, line in enumerate(lines):
        assert len(line) == len(lines[0]), (y, line)
        for x, shade in enumerate(line):
            if shade != ".":
                image.putpixel((x, y), shades if shade == "#" else shades[int(shade)])
    return image


def panel(shades, pattern=PLATE):
    image = Image.new("RGBA", (16, 16))
    image.putdata([shades[at] for at in pattern])
    return image


def first(path):
    """The first frame of a texture."""
    image = Image.open(path).convert("RGBA")
    return image.crop((0, 0, image.width, min(image.width, image.height)))


def reshape(path, text):
    draw(text, ramp(first(path))).save(path)


def lumps(shades):
    """Rough lumps that go on over the block's edges."""
    seeds = [(2, 2), (8, 1), (13, 4), (4, 7), (10, 8), (15, 11), (1, 12), (6, 13), (11, 14)]
    pattern = []
    for y in range(16):
        for x in range(16):
            offsets = [((x - a + 8) % 16 - 8, (y - b + 8) % 16 - 8) for a, b in seeds]
            near, next_ = sorted(offsets, key=lambda at: at[0] ** 2 + at[1] ** 2)[:2]
            gap = (next_[0] ** 2 + next_[1] ** 2) - (near[0] ** 2 + near[1] ** 2)
            pattern.append(1 if gap <= 2 else max(2, min(7, 5 - near[0] - near[1])))
    return panel(shades, pattern)


BRICK = [(74, 38, 30), (92, 47, 37), (110, 57, 44), (128, 68, 52), (146, 80, 61), (163, 93, 71), (178, 107, 83), (190, 122, 97)]
MORTAR = (168, 150, 138, 255)
IRON = [(58, 58, 62), (82, 82, 87), (108, 108, 114), (136, 136, 142), (160, 160, 166), (182, 182, 188), (204, 204, 209), (224, 224, 228)]
FIRE = {"3": (196, 62, 12), "4": (226, 104, 16), "5": (244, 154, 28), "6": (252, 206, 66), "7": (255, 240, 170)}


def wall():
    image = Image.new("RGBA", (16, 16))
    image.putdata([MORTAR if at is None else (*BRICK[at], 255) for at in bricks()])
    return image


def band(image, top):
    """An iron strap with rivets, three pixels high."""
    for x in range(16):
        for y, shade in enumerate((6, 4, 1)):
            image.putpixel((x, top + y), (*IRON[7 if y == 1 and x % 5 == 2 else shade], 255))
    return image


def firebox(image, left, top, right, bottom, lit):
    """An opening with a rim, a grate in front and, when lit, a fire inside."""
    flame = rows(FLAME)
    for y in range(top, bottom + 1):
        for x in range(left, right + 1):
            corner = x in (left, right) and y == top
            if corner:
                continue
            if x in (left, right) or y == top:
                colour = IRON[3 if x == left or y == top else 1]
            else:
                shade = flame[9 - (bottom - y)][x - left + 2]
                depth = 20 + 5 * (y - top)
                colour = FIRE[shade] if lit and shade != "." else (depth, depth - 2, depth - 2)
                if not lit and y == bottom - 1 and x % 2 == 0:
                    colour = IRON[1]
            image.putpixel((x, y), (*colour, 255))
    return image


def fire(back):
    image = Image.new("RGBA", (14, 14), back)
    for y, line in enumerate(rows(FLAME)):
        for x, shade in enumerate(line):
            if shade != ".":
                image.putpixel((x, y), (*FIRE[shade], 255))
    return image


def shape(text, colour, back):
    image = Image.new("RGBA", (len(rows(text)[0]), len(rows(text))), back)
    for y, line in enumerate(rows(text)):
        for x, shade in enumerate(line):
            if shade != ".":
                image.putpixel((x, y), colour)
    return image
