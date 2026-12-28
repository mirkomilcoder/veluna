"""Builds `src/things.png` and `src/things.txt`: what the buddy eats, holds and
wears. Most are Microsoft's Fluent Emoji (3D, MIT), read from the unpacked npm
package `@lobehub/fluent-emoji-3d`; the hats and signs it lacks are drawn here
in the same soft light.

    python3 things.py <package folder>
"""
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

TILE = 104
COLUMNS = 10
ASSETS = Path(sys.argv[1]) / "assets"
OUT = Path(__file__).parent.parent / "src"

# Name: picture and its larger side, in the buddy's units (18 wide).
EMOJI = {
    "apple": ("🍎", 10), "banana": ("🍌", 11), "burger": ("🍔", 11), "pizza": ("🍕", 11),
    "icecream": ("🍦", 12), "cookie": ("🍪", 10), "donut": ("🍩", 10), "cake": ("🍰", 11),
    "sushi": ("🍣", 10), "taco": ("🌮", 11), "fries": ("🍟", 11), "watermelon": ("🍉", 11),
    "strawberry": ("🍓", 10), "cherry": ("🍒", 10), "grapes": ("🍇", 11), "plov": ("🍛", 12),
    "samsa": ("🥟", 10), "bread": ("🍞", 11), "egg": ("🍳", 12), "cheese": ("🧀", 11),
    "carrot": ("🥕", 12), "corn": ("🌽", 11), "mushroom": ("🍄", 10), "candy": ("🍬", 9),
    "lollipop": ("🍭", 12), "popcorn": ("🍿", 12), "ramen": ("🍜", 12), "pepper": ("🌶️", 11),
    "coffee": ("☕", 10), "tea": ("🍵", 11), "boba": ("🧋", 12), "laptop": ("💻", 15),
    "book": ("📖", 14), "hammer": ("🔨", 12), "wrench": ("🔧", 11), "magnifier": ("🔎", 12),
    "globe": ("🌍", 12), "pencil": ("✏️", 11), "brush": ("🖌️", 12), "phone": ("📱", 11),
    "telescope": ("🔭", 14), "flask": ("🧪", 11), "broom": ("🧹", 15), "box": ("📦", 13),
    "guitar": ("🎸", 17), "mic": ("🎤", 11), "trumpet": ("🎺", 13), "drum": ("🥁", 14),
    "football": ("⚽", 9), "basketball": ("🏀", 9), "balloon": ("🎈", 14), "kite": ("🪁", 14),
    "umbrella": ("☂️", 17), "flower": ("🌻", 12), "gift": ("🎁", 12), "trophy": ("🏆", 13),
    "flag": ("🚩", 13), "lamp": ("💡", 11), "sword": ("🗡️", 14), "wand": ("🪄", 13),
    "camera": ("📷", 12), "gamepad": ("🎮", 13), "rocket": ("🚀", 13), "plane": ("✈️", 13),
    "duck": ("🦆", 12), "fish": ("🐟", 11), "cactus": ("🌵", 12), "bell": ("🔔", 11),
    "clock": ("⏰", 12), "key": ("🔑", 11), "snowman": ("⛄", 13), "paper": ("📄", 11),
    "tophat": ("🎩", 14), "crown": ("👑", 13), "cap": ("🧢", 14),
    "helmet": ("⛑️", 14), "bow": ("🎀", 9), "gradcap": ("🎓", 17), "heart": ("❤️", 5),
    "spark": ("✨", 5), "star": ("⭐", 5), "note": ("🎵", 6), "zed": ("💤", 7),
    "drop": ("💧", 4), "puff": ("💨", 7), "bang": ("❗", 8), "ask": ("❓", 9),
    "anger": ("💢", 6),
}


def find(emoji):
    codes = [f"{ord(c):04x}" for c in emoji]
    bare = [code for code in codes if code != "fe0f"]
    for name in ("-".join(codes), "-".join(bare), "-".join(bare) + "-fe0f"):
        path = ASSETS / f"{name}.webp"
        if path.exists():
            return Image.open(path).convert("RGBA")
    raise SystemExit(f"no picture for {emoji}")


SIZE = 416


def blur(field, wide):
    """A Gaussian blur, across and then down."""
    reach = max(1, int(wide * 3))
    bell = np.exp(-np.arange(-reach, reach + 1) ** 2 / (2 * wide * wide))
    bell /= bell.sum()
    padded = np.pad(field, reach, mode="edge")
    full = np.fft.irfft2(
        np.fft.rfft2(padded, [n + 2 * reach for n in padded.shape])
        * np.fft.rfft2(np.outer(bell, bell), [n + 2 * reach for n in padded.shape]),
        [n + 2 * reach for n in padded.shape])
    return full[2 * reach:2 * reach + field.shape[0], 2 * reach:2 * reach + field.shape[1]]


def clay(draw, color, depth=20, shine=0.55):
    """A shape in one color, puffed up and lit from the upper left."""
    mask = Image.new("L", (SIZE, SIZE), 0)
    draw(ImageDraw.Draw(mask))
    flat = np.asarray(mask, float) / 255
    # The height falls off towards the edge.
    height = np.zeros_like(flat)
    for part in (0.35, 0.7, 1.0, 1.5):
        height += blur(flat, depth * part)
    height = height / 4 * depth * 3.2
    dy, dx = np.gradient(blur(height, 3))
    normal = np.stack([-dx, -dy, np.ones_like(dx)], -1)
    normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    light = np.array([-0.42, -0.68, 0.6])
    light /= np.linalg.norm(light)
    lit = np.clip((normal * light).sum(-1), 0, 1)
    base = np.array(color, float)
    warm = 0.52 + 0.72 * lit
    picture = base[None, None] * warm[..., None]
    # Light caught by the edges facing it, and some of the sky below.
    gleam = np.clip((normal * light).sum(-1), 0, 1) ** 16 * shine
    picture += (255 - picture) * gleam[..., None]
    result = np.dstack([np.clip(picture, 0, 255), flat * 255]).astype("uint8")
    return Image.fromarray(result, "RGBA")


def stack(*layers):
    whole = Image.new("RGBA", (SIZE, SIZE))
    for layer in layers:
        whole.alpha_composite(layer)
    return whole


def ellipse(*box):
    return lambda d: d.ellipse(box, fill=255)


def polygon(*points):
    return lambda d: d.polygon(points, fill=255)


def rounded(box, radius):
    return lambda d: d.rounded_rectangle(box, radius, fill=255)


def curve(points, width=0):
    """A smooth closed outline through a few points (Catmull-Rom)."""
    n, smooth = len(points), []
    for i in range(n):
        p0, p1, p2, p3 = (np.array(points[(i + k) % n], float) for k in (-1, 0, 1, 2))
        for t in np.linspace(0, 1, 16, endpoint=False):
            smooth.append(tuple(0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3)))
    return lambda d: d.polygon(smooth, fill=255)


def star(cx, cy, r, inner=0.45):
    return [(cx + (r if k % 2 == 0 else r * inner) * math.sin(k * math.pi / 5), cy - (r if k % 2 == 0 else r * inner) * math.cos(k * math.pi / 5)) for k in range(10)]


def within(shape, picture):
    """`picture`, only where `shape` is."""
    mask = Image.new("L", (SIZE, SIZE), 0)
    shape(ImageDraw.Draw(mask))
    alpha = Image.composite(picture.getchannel("A"), Image.new("L", mask.size, 0), mask)
    picture.putalpha(alpha)
    return picture


def bands(boxes):
    def draw(d):
        for box in boxes:
            d.polygon(box, fill=255)
    return draw


def drawn():
    white, red, gold = (244, 240, 236), (232, 58, 66), (255, 196, 48)
    cone = polygon((208, 40), (330, 372), (86, 372))
    stripes = [[(60, y), (356, y - 60), (356, y - 22), (60, y + 38)] for y in (150, 240, 330, 420)]
    yield "partyhat", 12, stack(
        clay(cone, (92, 116, 250)), within(cone, clay(bands(stripes), (255, 92, 150))),
        clay(ellipse(168, 8, 248, 88), gold))
    yield "chefhat", 14, stack(
        clay(rounded((104, 210, 312, 388), 22), white),
        clay(ellipse(34, 96, 194, 256), white), clay(ellipse(222, 96, 382, 256), white),
        clay(ellipse(112, 28, 304, 230), white),
        clay(rounded((104, 330, 312, 388), 20), (226, 220, 216)))
    yield "cowboy", 19, stack(
        clay(curve([(8, 226), (60, 292), (208, 330), (356, 292), (408, 226), (330, 268), (208, 282), (86, 268)]), (150, 92, 50)),
        clay(curve([(104, 276), (118, 120), (160, 74), (208, 104), (256, 74), (298, 120), (312, 276), (208, 300)]), (176, 110, 62)),
        clay(curve([(108, 246), (208, 268), (308, 246), (312, 280), (208, 302), (104, 280)]), (92, 50, 30)))
    hat = curve([(96, 316), (150, 190), (196, 80), (290, 26), (262, 110), (300, 216), (326, 316), (208, 340)])
    yield "wizard", 17, stack(
        clay(ellipse(16, 276, 400, 384), (70, 60, 170)), clay(hat, (92, 80, 214)),
        clay(polygon(*star(200, 220, 34)), gold, 8), clay(polygon(*star(262, 266, 22)), gold, 6),
        clay(polygon(*star(234, 134, 20)), gold, 6),
        clay(curve([(98, 296), (208, 318), (322, 296), (330, 330), (208, 354), (90, 330)]), gold, 12))
    yield "santahat", 14, stack(
        clay(curve([(76, 320), (120, 170), (220, 70), (330, 90), (384, 196), (330, 190), (300, 176), (338, 320)]), red),
        clay(ellipse(330, 176, 410, 256), white), clay(rounded((44, 290, 370, 376), 42), white))
    ring = clay(ellipse(40, 150, 376, 262), (255, 214, 92), 12, 0.9)
    hole = Image.new("L", (SIZE, SIZE), 255)
    ImageDraw.Draw(hole).ellipse((92, 176, 324, 232), fill=0)
    ring.putalpha(Image.composite(ring.getchannel("A"), Image.new("L", hole.size, 0), hole))
    yield "halo", 13, ring
    ink = (44, 42, 54)
    yield "pirate", 19, stack(
        clay(curve([(10, 280), (70, 150), (208, 60), (346, 150), (406, 280), (300, 312), (208, 322), (116, 312)]), ink),
        clay(ellipse(164, 150, 252, 232), white, 12), clay(rounded((182, 214, 234, 252), 10), white, 8),
        clay(bands([[(120, 250), (134, 236), (296, 286), (284, 300)], [(296, 250), (282, 236), (120, 286), (132, 300)]]), white, 7),
        clay(ellipse(180, 180, 202, 206), ink, 5), clay(ellipse(214, 180, 236, 206), ink, 5))
    # The four-sided Uzbek cap, with its white almonds.
    side = curve([(60, 330), (74, 196), (130, 130), (208, 110), (286, 130), (342, 196), (356, 330), (208, 352)])
    def almond(x, y, turn):
        points = []
        for k in range(24):
            a = k / 24 * 2 * math.pi
            r = 25 * (1 + 0.38 * math.cos(a)) * (1 - 0.18 * math.cos(3 * a))
            px, py = r * math.cos(a) * 1.35, r * math.sin(a) * 0.95
            points.append((x + px * math.cos(turn) - py * math.sin(turn), y + px * math.sin(turn) + py * math.cos(turn)))
        return points
    def arcs(d):
        for x in range(74, 350, 44):
            d.arc((x, 296, x + 40, 344), 180, 360, fill=255, width=7)
        d.line([(66, 290), (208, 312), (350, 290)], fill=255, width=7, joint="curve")
    yield "doppi", 14, stack(
        clay(side, (30, 34, 44)),
        clay(bands([almond(134, 222, -1.0), almond(208, 206, -1.57), almond(282, 222, -2.14)]), white, 8),
        within(side, clay(arcs, white, 4))).resize((SIZE, SIZE * 7 // 10), Image.LANCZOS)
    knit = curve([(66, 300), (84, 170), (150, 96), (208, 84), (266, 96), (332, 170), (350, 300), (208, 316)])
    ribs = [[(x, 60), (x + 14, 60), (x + 14, 330), (x, 330)] for x in range(70, 350, 40)]
    yield "beanie", 14, stack(
        clay(knit, (38, 168, 156)), within(knit, clay(bands(ribs), (30, 142, 132), 8)),
        clay(ellipse(160, 14, 256, 110), white), clay(rounded((48, 272, 368, 364), 40), (250, 242, 228)))
    # Over the head and down to both of its sides.
    def band(d):
        d.arc((24, 12, 392, 330), 180, 360, fill=255, width=26)
    yield "headphones", 22, stack(
        clay(band, (58, 62, 78), 10),
        *[clay(rounded(box, 24), (58, 62, 78)) for box in ((8, 118, 62, 214), (354, 118, 408, 214))],
        *[clay(rounded(box, 12), (218, 119, 86), 8) for box in ((16, 140, 38, 192), (378, 140, 400, 192))])
    # What it lifts and juggles.
    iron = (74, 80, 100)
    yield "dumbbell", 17, stack(
        clay(rounded((60, 192, 356, 224), 14), (196, 202, 214), 10),
        *[clay(rounded(box, 18), iron) for box in ((22, 140, 66, 276), (350, 140, 394, 276), (66, 104, 124, 312), (292, 104, 350, 312))])
    yield "ball", 5, stack(clay(ellipse(48, 48, 368, 368), (255, 96, 84), 60))
    board = clay(rounded((24, 40, 392, 300), 44), (255, 252, 248), 14, 0.2)
    ask = find("❓")
    ask = ask.crop(ask.getbbox())
    ask.thumbnail((196, 196), Image.LANCZOS)
    board.alpha_composite(ask, (208 - ask.width // 2, 170 - ask.height // 2))
    yield "question", 15, stack(clay(rounded((194, 280, 222, 410), 10), (178, 120, 70), 10), board)
    # The back of a laptop, as seen by whoever watches it type.
    yield "lid", 14, stack(
        clay(rounded((40, 96, 376, 312), 26), (206, 210, 220), 12, 0.35),
        clay(rounded((16, 304, 400, 336), 14), (166, 172, 186), 8),
        clay(rounded((178, 172, 238, 214), 3), (218, 119, 86), 3, 0),
        clay(rounded((170, 184, 246, 198), 2), (218, 119, 86), 3, 0),
        *[clay(rounded((x, 210, x + 7, 228), 1), (218, 119, 86), 3, 0) for x in (180, 194, 215, 229)])
    yield "bubble", 6, clay(ellipse(48, 48, 368, 368), (190, 226, 255), 40, 0.8)
    for name, color in zip("ABCD", ((255, 84, 96), (255, 206, 60), (84, 160, 255), (94, 212, 120))):
        yield f"confetti{name}", 2.1, clay(rounded((90, 40, 326, 376), 50), color, 26, 0.3)


tiles = []
for name, (emoji, units) in EMOJI.items():
    picture = find(emoji)
    if name == "telescope":
        # The buddy looks through it from the left.
        picture = picture.transpose(Image.FLIP_LEFT_RIGHT)
    tiles.append((name, units, picture))
tiles += drawn()
sheet = Image.new("RGBA", (COLUMNS * TILE, math.ceil(len(tiles) / COLUMNS) * TILE))
index = []
for at, (name, units, picture) in enumerate(tiles):
    # What is all but clear is not part of it.
    box = picture.getchannel("A").point(lambda a: 255 if a > 24 else 0).getbbox()
    picture = picture.crop(box)
    scale = (TILE - 2) / max(picture.size)
    # Premultiplied, or clear pixels would darken the edges.
    pixels = np.asarray(picture, float)
    pixels[..., :3] *= pixels[..., 3:] / 255
    size = (max(1, round(picture.width * scale)), max(1, round(picture.height * scale)))
    small = Image.fromarray(pixels.round().astype("uint8"), "RGBA").resize(size, Image.LANCZOS)
    pixels = np.asarray(small, float)
    alpha = np.maximum(pixels[..., 3:], 1)
    pixels = np.dstack([np.clip(pixels[..., :3] * 255 / alpha, 0, 255), pixels[..., 3]])
    pixels[pixels[..., 3] == 0] = 0
    sheet.paste(Image.fromarray(pixels.round().astype("uint8"), "RGBA"), (at % COLUMNS * TILE + 1, at // COLUMNS * TILE + 1))
    index.append(f"{name} {size[0]} {size[1]} {units}")
sheet.save(OUT / "things.png", optimize=True)
(OUT / "things.txt").write_text(f"{TILE} {COLUMNS}\n" + "\n".join(index) + "\n")
print(len(tiles), "things", (OUT / "things.png").stat().st_size // 1024, "KB")
