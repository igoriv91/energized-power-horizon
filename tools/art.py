"""This port's own drawings, in place of textures the original made from Minecraft's. Needs Pillow.

Digits are shades from 0, the darkest, to 7, the lightest; a dot is clear.
"""
import itertools
import math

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
DUST = """
................
................
................
................
................
.......54.......
.....365743.....
....24756453....
...3564376542...
...25475354531..
..245364735432..
.23543546453421.
.13324324334210.
..011211212100..
................
................
"""
ROD = """
................
............77..
...........7651.
..........7652..
.........7651...
........7651....
.......7651.....
......7651......
.....6651.......
....6651........
...6551.........
..6540..........
..540...........
...0............
................
................
"""
# A small pile, to lay on a machine's front.
HEAP = """
....56....
..365743..
.24756453.
2354635421
0112112110
"""
# A pointing trowel: the head in metal, then its wooden grip.
TROWEL = """
...6...
..675..
..675..
.67654.
.67654.
.67654.
..222..
...2...
"""
GRIP = """
.42.
.42.
.31.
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


def flecks(shades):
    """Pressed shavings: short strokes lying every way."""
    pattern = [3 + (x * 7 + y * 5 + x * y) % 2 for y in range(16) for x in range(16)]
    for nth in range(26):
        x, y, long = nth * 7 % 16, nth * 11 % 16, 2 + nth % 3
        for step in range(long):
            at = ((x + step) % 16, y) if nth % 2 else (x, (y + step) % 16)
            pattern[at[1] * 16 + at[0]] = (6, 1, 5, 2, 7)[nth % 5]
    return panel(shades, pattern)


STONE = [(96, 96, 98), (112, 112, 114), (128, 128, 130), (142, 142, 144), (156, 156, 158), (168, 168, 170), (180, 180, 182), (194, 194, 196)]
CLAY = [(92, 98, 116), (112, 118, 136), (130, 136, 154), (146, 152, 170), (158, 164, 180), (170, 176, 192), (182, 188, 202), (196, 202, 214)]
WOOD = [(60, 40, 20), (80, 54, 28), (100, 70, 38), (122, 88, 50), (142, 104, 62)]


def slab(image, top):
    """Dressed stone from row `top` down."""
    for y in range(top, 16):
        for x in range(16):
            edge = 7 if y == top else 1 if y == 15 else 5 if (x * 3 + y * 7) % 13 else 4
            image.putpixel((x, y), (*STONE[edge], 255))
    return image


def ring(image, shades):
    """A square plate with a round mark pressed into it."""
    for y in range(4, 12):
        for x in range(4, 12):
            far = (x - 7.5) ** 2 + (y - 7.5) ** 2
            shade = 1 if 5 < far < 11 else 7 if x == 4 or y == 4 else 2 if x == 11 or y == 11 else 5
            image.putpixel((x, y), (*shades[shade], 255))
    return image


def over(image, text, shades, at):
    drawn = draw(text, [(*shade[:3], 255) for shade in shades])
    image.paste(drawn, at, drawn)
    return image


def page(width, height):
    """A sheet of paper on a leather cover, for the guide book."""
    leather = [(70, 36, 24), (92, 48, 32), (112, 60, 40)]
    paper = [(236, 226, 200), (242, 233, 210), (246, 239, 220)]
    image = Image.new("RGBA", (width, height))
    for y in range(height):
        for x in range(width):
            edge = min(x, y, width - 1 - x, height - 1 - y)
            corner = min(x, width - 1 - x) + min(y, height - 1 - y)
            grain = (x * 7 + y * 13 + (x * y) % 11) % 23
            if corner < 3:
                continue
            if edge < 6:
                colour = leather[0 if edge in (0, 5) else 2 if edge == 2 else 1]
            elif edge < 8:
                colour = (208, 194, 160)
            else:
                colour = paper[0 if grain == 0 else 1 if grain < 6 else 2]
            image.putpixel((x, y), (*colour, 255))
    for y in range(12, height - 12, 8):
        for step in range(4):
            image.putpixel((10, y + step), (160, 60, 44, 255))
    return image


def electrician():
    """The clothes of the electrician over the villager's: a yellow hard hat, and overalls with a belt."""
    image = Image.new("RGBA", (64, 64))
    hat = [(214, 160, 20), (232, 180, 36), (246, 200, 62)]
    blue = [(38, 56, 92), (46, 68, 110), (56, 80, 126)]

    def cloth(left, top, right, bottom, shades, seed):
        for y in range(top, bottom):
            for x in range(left, right):
                shade = shades[(x * 5 + y * 3 + seed + (x * y) % 4) % 3]
                image.putpixel((x, y), (*shade, 255))

    # The hat layer of the head: its top, and the upper rows round it.
    cloth(40, 0, 48, 8, hat, 0)
    cloth(32, 8, 64, 11, hat, 1)
    for x in range(32, 64):
        image.putpixel((x, 11), (176, 126, 12, 255))
    for x in (43, 44):
        for y in range(8):
            image.putpixel((x, y), (255, 224, 120, 255))
    # The body: 8 wide, 12 high, 6 deep, from (16, 20). Overalls from the chest down.
    cloth(16, 31, 44, 38, blue, 2)
    cloth(23, 28, 29, 31, blue, 1)
    for x in (23, 28, 37, 42):
        for y in range(26, 31):
            image.putpixel((x, y), (*blue[0], 255))
    for x in range(16, 44):
        image.putpixel((x, 33), (74, 50, 28, 255))
        image.putpixel((x, 34), (94, 64, 36, 255))
    for x, colour in ((19, (200, 60, 40)), (25, (222, 190, 70)), (26, (222, 190, 70)), (31, (170, 174, 182))):
        for y in (33, 34, 35):
            image.putpixel((x, y), (*colour, 255))
    return image


def mold_maker(side):
    if side == "bottom":
        return ring(slab(Image.new("RGBA", (16, 16)), 0), STONE)
    if side == "top":
        return ring(wall(), CLAY)
    image = slab(wall(), 9)
    for x, metal in ((1, IRON), (8, CLAY if side == "front" else IRON)):
        over(over(image, TROWEL, metal, (x, 5)), GRIP, WOOD, (x + 1, 2))
    return image


def mold(path, flat, rod):
    """A mold plate: `flat` is one of the same shape with an even ground, which is where this one gets a new one."""
    image, even = first(path), first(flat)
    ground = even.getpixel((0, 0))
    back = [at for at in itertools.product(range(16), repeat=2) if even.getpixel(at) == ground]
    colours = sorted((image.getpixel(at) for at in back), key=luminance)
    middle = colours[len(colours) // 2][:3]
    marks = sorted((image.getpixel(at) for at in itertools.product(range(16), repeat=2) if at not in back), key=luminance)
    for x, y in itertools.product(range(16), repeat=2) if rod else back:
        step = 10 if 0 in (x, y) else -14 if 15 in (x, y) else -5 if (x * 5 + y * 3) % 7 == 0 else 0
        image.putpixel((x, y), (*(max(0, min(255, c + step)) for c in middle), 255))
    if rod:
        shades = [marks[(len(marks) - 1) * at // 7] for at in range(8)]
        # Pressed in: the light falls on the far edge.
        over(image, ROD, shades[::-1], (0, 0))
    image.save(path)


LIGHT = [(118, 120, 124), (150, 152, 156), (182, 184, 187), (200, 202, 204), (212, 213, 215), (221, 222, 223), (230, 231, 232), (242, 242, 243)]
DARK = [(38, 38, 41), (52, 52, 55), (66, 66, 70), (80, 80, 84), (94, 94, 98), (108, 108, 112), (122, 122, 126), (138, 138, 142)]
GREY = [(58, 58, 60), (76, 76, 79), (98, 98, 101), (114, 114, 117), (128, 128, 131), (142, 142, 145), (156, 156, 159), (172, 172, 175)]
AZURE = [(8, 40, 66), (10, 56, 90), (12, 72, 116), (14, 86, 136), (18, 98, 152), (28, 112, 168), (48, 130, 184), (80, 154, 204)]
MAGENTA = [(74, 0, 74), (110, 0, 110), (146, 0, 146), (178, 0, 178), (204, 0, 204), (226, 10, 226), (242, 50, 242), (255, 110, 255)]


def sheet(shades):
    """A rolled metal sheet: a bright rim above and left, a dark one below and right, and a soft sheen."""
    pattern = []
    for y in range(16):
        for x in range(16):
            if y == 15 or x == 15:
                shade = 1 if x + y > 15 else 2
            elif y == 0 or x == 0:
                shade = 6
            else:
                shade = {0: 6, 1: 6, 5: 4, 6: 3, 7: 4}.get((x + 2 * y) % 12, 5)
            pattern.append(shade)
    return panel(shades, pattern)


def blocks(shades):
    """Blocks of cut stone, two to a course, laid over the joints of the course below."""
    pattern = []
    for y in range(16):
        for x in range(16):
            along, up = (x + (y // 4) * 4) % 8, y % 4
            shade = 1 if up == 3 or along == 7 else 5 if up == 0 or along == 0 else 4
            if shade == 4 and (x * 7 + y * 3 + x * y) % 5 == 0:
                shade = 3
            pattern.append(shade)
    return panel(shades, pattern)


def casing(shades):
    """The side of a machine: stone above, a metal skirt below, framed."""
    image = blocks(shades)
    skirt = [6, 5, 5, 4, 5, 4, 3, 1]
    for y in range(8, 16):
        for x in range(16):
            image.putpixel((x, y), (*LIGHT[skirt[y - 8] - (1 if (x + y) % 9 == 0 else 0)], 255))
    for at in range(16):
        image.putpixel((at, 0), (*shades[1], 255))
        for x in (0, 15):
            image.putpixel((x, at), (*(shades if at < 8 else DARK)[2 if x == 0 else 1], 255))
    return image


def lid(shades):
    image = blocks(shades)
    for at, side in itertools.product(range(16), (0, 15)):
        for place in ((at, side), (side, at)):
            image.putpixel(place, (*shades[2 if side == 0 else 1], 255))
    return image


def staves():
    """Upright planks held by two iron hoops."""
    image = Image.new("RGBA", (16, 16))
    for y in range(16):
        for x in range(16):
            along = x % 4
            shade = 0 if along == 3 else 4 if along == 0 else 3 if (x * 5 + y * 3) % 7 else 2
            image.putpixel((x, y), (*WOOD[shade], 255))
            if y in (2, 3, 12, 13):
                image.putpixel((x, y), (*DARK[(3 if y in (2, 12) else 1) + (2 if x % 5 == 2 and y in (2, 12) else 0)], 255))
    return image


GROUNDS = {"sheet": lambda: sheet(LIGHT), "casing": lambda: casing(GREY), "lid": lambda: lid(GREY), "bricks": wall,
           "staves": staves, "turbo": lambda: casing(AZURE)}


def reground(path, frames):
    """Lays this port's own ground where a picture has Minecraft's. `frames` tells the places, frame by frame."""
    image = Image.open(path).convert("RGBA")
    for nth, places in enumerate(frames):
        for kind, bits in places.items():
            ground, bits = GROUNDS[kind](), int(bits, 16)
            if kind == "turbo" and bits.bit_count() < 100:
                # Only a corner of it shows: there it goes on in the picture's own colour.
                rest = [image.getpixel((at % 16, nth * 16 + at // 16)) for at in range(256) if not bits >> (255 - at) & 1]
                rest = [colour for colour in rest if colour[2] > colour[0] + 40]
                ground = Image.new("RGBA", (16, 16), max(set(rest), key=rest.count))
            for at in range(256):
                if bits >> (255 - at) & 1:
                    image.putpixel((at % 16, nth * 16 + at // 16), ground.getpixel((at % 16, at // 16)))
    return image


def crafter(shades, side):
    """The housing of an auto crafter: a plate with a frame, and on it what the side is for."""
    image = panel(shades, [1 if min(x, y, 15 - x, 15 - y) == 0 else 5 if min(x, y) == 1 else 2 if max(x, y) == 14
                           else 4 if (x * 5 + y * 3) % 7 else 3 for y in range(16) for x in range(16)])

    def put(x, y, colour):
        image.putpixel((x, y), (*colour, 255))

    if side == "top":
        # Nine cells under a steel rim.
        for y in range(3, 13):
            for x in range(3, 13):
                line = x in (3, 6, 9, 12) or y in (3, 6, 9, 12)
                put(x, y, IRON[5 if x == 3 or y == 3 else 3] if line else (30, 30, 34) if (x + y) % 2 else (42, 42, 47))
    elif side == "bottom":
        for x, y in itertools.product((3, 12), repeat=2):
            put(x, y, IRON[6])
        for y in range(5, 11):
            for x in range(5, 11):
                put(x, y, shades[1] if x in (5, 10) or y in (5, 10) else shades[2])
    elif side == "front":
        # A window with a hammer's head at work on an ingot.
        for y in range(3, 13):
            for x in range(3, 13):
                rim = x in (3, 12) or y in (3, 12)
                put(x, y, IRON[5 if x == 3 or y == 3 else 2] if rim else (24, 24, 28))
        for x, y in itertools.product((7, 8), range(4, 7)):
            put(x, y, IRON[4 if x == 7 else 2])
        for x, y in itertools.product(range(6, 10), (7, 8)):
            put(x, y, IRON[7 if y == 7 else 4])
        for x in range(5, 11):
            put(x, 11, WOOD[2])
        for x in range(6, 10):
            put(x, 10, (232, 176, 60) if x < 9 else (180, 124, 30))
    else:
        # Slits for air; the side has a dial besides.
        for y in (4, 6, 8, 10, 12) if side == "back" else (9, 11):
            for x in range(4, 12):
                put(x, y, (28, 28, 32))
                put(x, y + 1, shades[6]) if y < 12 else None
        if side == "side":
            for x, y in itertools.product(range(5, 11), range(3, 8)):
                if (x, y) not in ((5, 3), (10, 3), (5, 7), (10, 7)):
                    put(x, y, (226, 226, 220) if x not in (5, 10) and y not in (3, 7) else IRON[2])
            put(7, 5, (190, 40, 30))
            put(8, 4, (190, 40, 30))
    return image


BOOK = """
................
..0000000000....
.077666666650...
.0744444444350..
.0744444444350..
.0744444444350..
.0744444444350..
.0744444444350..
.0744444444350..
.0744444444350..
.0744444444350..
.0733333333350..
.0799999999950..
.0788888888850..
..00000000000...
................
"""
BOLT = """
....##
...##.
..##..
.####.
...##.
..##..
.##...
"""


def cart(box, stripe):
    """A battery box in a cart, seen from the front."""
    image = Image.new("RGBA", (16, 16))

    def put(x, y, colour):
        image.putpixel((x, y), (*colour[:3], 255))

    for y in range(2, 9):
        for x in range(3, 13):
            edge = x in (3, 12) or y == 2
            put(x, y, box[1] if edge else box[6 if y == 3 else 5 if (x + y) % 4 else 4])
    for x in range(4, 12):
        put(x, 6, stripe)
    for x in (5, 6, 9, 10):
        put(x, 4, (96, 214, 232))
    for y in range(7, 13):
        for x in range(1 + (y > 11), 15 - (y > 11)):
            if y == 7 and 2 < x < 13:
                continue
            shade = 1 if y == 12 or x in (1, 14) else 6 if y in (7, 8) else 4 if (x * 3 + y) % 5 else 3
            put(x, y, IRON[shade])
    for left in (3, 10):
        for x, y in itertools.product(range(left, left + 3), (12, 13, 14)):
            if (x, y) != (left, 14) and (x, y) != (left + 2, 14):
                put(x, y, IRON[5] if (x, y) == (left + 1, 13) else IRON[0])
    return image


def book():
    """A guide book from the front: a leather cover with a bolt, and its pages below."""
    leather = [(58, 26, 14), (96, 44, 24), (120, 56, 30), (146, 70, 38), (172, 84, 46), (110, 50, 28), (196, 104, 60),
               (214, 126, 80), (206, 198, 178), (238, 232, 214)]
    image = draw(BOOK, [(*colour, 255) for colour in leather])
    bolt = draw(BOLT, (250, 214, 60, 255))
    image.paste(bolt, (4, 4), bolt)
    return image


def matrix():
    """A cut stone in a frame of purple glass, for the link of a teleporter."""
    glass = [(52, 26, 84), (86, 48, 132), (122, 78, 176), (158, 112, 210), (196, 158, 236), (228, 206, 250)]
    image = Image.new("RGBA", (16, 16))
    for y in range(16):
        for x in range(16):
            far = max(abs(x - 7.5), abs(y - 7.5), (abs(x - 7.5) + abs(y - 7.5)) * 0.72)
            if far > 6.6:
                continue
            lit = (15 - x - y) / 6
            if far > 5.6:
                colour = glass[0]
            elif far > 3.6:
                colour = glass[max(1, min(5, round(3 + lit)))]
            elif far > 2.7:
                colour = glass[0]
            else:
                colour = [(24, 120, 84), (40, 176, 120), (120, 232, 176)][max(0, min(2, round(1 + lit)))]
            image.putpixel((x, y), (*colour, 255))
    for x, y in itertools.product((7, 8), repeat=2):
        image.putpixel((x, y), (214, 44, 40, 255))
    return image


def fertilizer(shades, specks):
    """A heap of powder with specks of what is in it."""
    image = draw(DUST, shades)
    solid = [(x, y) for y in range(16) for x in range(16) if image.getpixel((x, y))[3]]
    for nth, at in enumerate(solid[5::7]):
        image.putpixel(at, (*specks[nth % len(specks)], 255))
    return image


def emptied(sheet):
    """Takes the pictures of items out of the slots of a screen."""
    dark, inside, light = 55, 139, 255
    grey = sheet.convert("L").load()
    for y, x in itertools.product(range(1, 80), range(1, 170)):
        if any(grey[x + step, y - 1] != dark for step in range(16)) or any(grey[x - 1, y + step] != dark for step in range(16)):
            continue
        side = next((side for side in range(16, 27) if grey[x + side, y] == light and grey[x, y + side] == light), None)
        if side:
            sheet.paste((inside, inside, inside, 255), (x, y, x + side, y + side))
    return sheet


def xp_bar(filled):
    """A bar for experience, 162 by 5, in nine parts of eighteen."""
    image = Image.new("RGBA", (162, 5))
    shades = [(24, 44, 14), (84, 140, 32), (142, 208, 56), (186, 240, 104)] if filled else \
        [(20, 22, 20), (40, 46, 40), (52, 60, 52), (64, 74, 64)]
    for y in range(5):
        for x in range(162):
            if x in (0, 161) and y in (0, 4):
                continue
            edge = y in (0, 4) or x in (0, 161)
            shade = 0 if edge else 1 if x % 18 == 17 or y == 3 else 3 if y == 1 else 2
            image.putpixel((x, y), (*shades[shade], 255))
    return image


POWDER = """
................
................
................
.......56.......
......5743......
.....465332.....
....35643243....
....46534435....
...3564335443...
..453442533434..
..343324342323..
...1221121211...
................
................
................
................
"""
# Shades: three of the stick, then those of the glowing end. It leans, like a tool in the hand.
TORCH = """
................
................
.........33.....
........3453....
........4654....
........3453....
........133.....
.......210......
.......21.......
......210.......
......21........
.....210........
.....21.........
....210.........
................
................
"""
FUNNEL = """
................
................
..766666666665..
..711111111114..
..655555555554..
..544444444443..
..333333333332..
....54444432....
....54444432....
.....544432.....
......5432......
......5432......
......4321......
................
................
................
"""
# Laid over a tool: a minus clears, a dot keeps what is there.
HAMMER_GRIP = """
................
................
................
...........2-...
...........30...
................
................
.......41.......
......432.......
.....421........
....11-.........
...432..........
..11-...........
.421............
.10.............
................
"""
HAMMER_HEAD = """
................
.......11.......
......1761......
.....176541.....
.....156554.....
......1455541...
.......1445541..
.........145541.
.........113441.
..........1331..
...........11...
................
................
................
................
................
"""
CUTTER_GRIP = """
................
................
................
................
................
................
................
................
.....32123......
....321-123.....
...421---124....
..421-----124...
.-31-------13-..
.-20-------02-..
................
................
"""
PEBBLE = """
................
................
................
................
................
................
......576.......
.....567543.....
....34654432....
.....2332121....
................
................
................
................
................
................
"""
SOIL = """
1211321121
2132112312
1121231121
0110110010
"""
WAVES = """
1122111221
2311123111
1112211122
0011100110
"""
STICK = [(58, 40, 22), (96, 68, 38), (142, 106, 62)]
SOOT = [(34, 34, 36), (46, 46, 48), (58, 58, 61), (72, 72, 75), (84, 84, 88), (98, 98, 102), (114, 114, 118), (132, 132, 136)]
EARTH = [(70, 46, 30), (98, 68, 44), (124, 88, 58), (150, 110, 74)]
WATER = [(34, 74, 190), (48, 98, 214), (76, 130, 236), (120, 170, 248)]


def outlined(text, shades, colour):
    """A drawing with a line around it, as the icons of the modes have."""
    image = draw(text, [(*shade, 255) for shade in shades])
    solid = {(x, y) for y in range(16) for x in range(16) if image.getpixel((x, y))[3]}
    for x, y in itertools.product(range(16), repeat=2):
        if (x, y) not in solid and solid & {(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)}:
            image.putpixel((x, y), (*colour, 255))
    return image


def mode_icons():
    """What a machine does with redstone, and the comparator mode that counts items."""
    white, black = (255, 255, 255), (0, 0, 0)
    lit = [(150, 16, 10), (226, 40, 24), (255, 112, 84), (255, 214, 196)]
    unlit = [(44, 10, 10), (74, 18, 16), (98, 28, 24), (122, 44, 38)]
    return {"redstone_mode_ignore": outlined(POWDER, SOOT, white),
            "redstone_mode_high": outlined(TORCH, STICK + lit, white),
            "redstone_mode_low": outlined(TORCH, STICK + unlit, white),
            "comparator_mode_item": outlined(FUNNEL, SOOT, black)}


def saw_blade():
    """A round blade: twelve teeth leaning one way, four slits and a bored hub."""
    image = Image.new("RGBA", (16, 16))
    for x, y in itertools.product(range(16), repeat=2):
        across, down = x - 7.5, y - 7.5
        far, turn = math.hypot(across, down), math.atan2(down, across) / math.tau
        if far > 6.1 + 1.9 * (turn * 12 % 1):
            continue
        if far < 1:
            shade = (52, 52, 56)
        elif far < 2.6:
            shade = GREY[5 if across + down < 0 else 3]
        elif far > 6.1:
            shade = GREY[6]
        elif 3.6 < far < 5.6 and abs(turn * 4 % 1 - 0.5) < 0.12:
            shade = GREY[4]
        else:
            shade = LIGHT[max(1, min(7, round(4.4 - (across + down) * 0.35)))]
        image.putpixel((x, y), (*shade, 255))
    return image


def regrip(image, text):
    """Gives a tool this port's own wooden grip."""
    for y, line in enumerate(rows(text)):
        for x, shade in enumerate(line):
            if shade != ".":
                image.putpixel((x, y), (0, 0, 0, 0) if shade == "-" else (*WOOD[int(shade)], 255))
    return image


def hammer(image):
    """A hammer in the colours of the original's head."""
    metal = image.copy()
    for (y, line), x in itertools.product(enumerate(rows(HAMMER_GRIP)), range(16)):
        if line[x] != ".":
            metal.putpixel((x, y), (0, 0, 0, 0))
    return regrip(draw(HAMMER_HEAD, ramp(metal)), HAMMER_GRIP)


# The parts of the sheet of sprites that src/gui.rs, belts.rs and devices.rs draw.
DRAWN = [(0, 0, 16, 52), (0, 58, 48, 17), (72, 58, 20, 28), (96, 58, 50, 50), (0, 79, 12, 17), (17, 79, 24, 23),
         (0, 108, 78, 9), (0, 121, 14, 14), (0, 139, 121, 11), (13, 151, 11, 11), (22, 169, 30, 41), (56, 192, 18, 54),
         (0, 251, 162, 5)]
# The colours of a pressed button.
PRESSED = {(136, 146, 201): (110, 142, 196), (0, 7, 62): (16, 30, 58), (52, 62, 117): (58, 84, 134),
           (255, 255, 255): (206, 224, 248)}


def trimmed(sheet):
    """The sheet of sprites with only what is drawn of it, and pressed buttons of its own."""
    kept = Image.new("RGBA", sheet.size)
    for x, y, wide, high in DRAWN:
        kept.paste(sheet.crop((x, y, x + wide, y + high)), (x, y))
    for nth in range(3):
        top = 192 + 18 * nth
        for x, y in itertools.product(range(18), repeat=2):
            at = (56 + x, top + y)
            colour = kept.getpixel(at)
            # White is the rim of the button, but also the cloud on it.
            rim = min(x, y, 17 - x, 17 - y) < 2
            if colour[3] and (rim or colour[:3] != (255, 255, 255)):
                kept.putpixel(at, (*PRESSED.get(colour[:3], colour[:3]), 255))
    return kept


def hatched(sheet, at):
    """The slot of a filter: stripes, sixteen by sixteen."""
    for x, y in itertools.product(range(16), repeat=2):
        sheet.putpixel((at[0] + x, at[1] + y), (78, 78, 82, 255) if (x - y) % 4 == 0 else (30, 30, 33, 255))
    return sheet
