"""A heart of dark red glass in thorned iron. It broke at one place, and in the half
that broke the light is gone. It stands where the program lost its core."""

import math
import sys

import numpy as np
from PIL import Image, ImageDraw
from shapely.geometry import Point, Polygon
from shapely.ops import unary_union

import glass
import smith
from smith import Pen, Relief, filled, leaf

HALF = (100, 120)
ROOM = (-HALF[0], -HALF[1], *HALF)
# Where it was hit. A small shard is missing there: its corners, seen from that place.
HIT = np.array((21.0, 25.0))
LOST = np.array([(-1.2, 5.6), (3.0, 3.4), (5.4, 0.4), (2.2, -2.6), (0.6, -5.2), (-3.6, -2.0), (-4.6, 1.8)])
# The way of every crack from one of these corners, in turns from the top.
CRACKS = ((0, 0.985), (1, 0.105), (2, 0.225), (3, 0.36), (4, 0.505), (5, 0.655), (6, 0.80))
# After which cracks the light is gone.
DARK = (0, 1, 2, 6)

HEART = Polygon(Pen(0, 38).curve((8, 62), (52, 70), (58, 32)).curve((61, 2), (24, -28), (0, -62))
                .mirrored())


def inside(x, y):
    """How far a place is in the glass."""
    own = Relief(*ROOM, 6)
    far = own.inside(list(HEART.exterior.coords))
    column = np.clip(((x + HALF[0]) * own.fine).astype(int), 0, own.columns - 1)
    row = np.clip(((y + HALF[1]) * own.fine).astype(int), 0, own.rows - 1)
    return far[row, column]


def frame():
    """Iron that grew around the glass, with thorns that stand off it and a long one at its foot."""
    smith.scene(1.1)
    own = Relief(*ROOM, 6)
    window = own.inside(list(HEART.exterior.coords))
    rim = HEART.buffer(13)
    line = rim.buffer(-6).exterior
    middle = (0, 6)
    thorns = [leaf((0, -62), (0, -117), 0, 27, 0.8), leaf((0, 46), (0, 72), 0, 17, 0.8)]
    # At the share of the way around, how long, how wide, and how much it bends.
    places = ((0.060, 21, 17, 3), (0.118, 58, 25, -11), (0.205, 24, 17, -3), (0.262, 41, 21, -5),
              (0.325, 25, 16, -3), (0.380, 37, 19, -5), (0.440, 21, 14, -3))
    around = [line.interpolate(step / 400, normalized=True) for step in range(400)]
    top = max((p for p in around if abs(p.x) < 4 and p.y > 0), key=lambda p: -abs(p.x))
    start = line.project(Point(top)) / line.length
    ring = -1 if line.interpolate((start + 0.05) % 1, normalized=True).x < 0 else 1
    for share, long, wide, bow in places:
        at = line.interpolate((start + ring * share) % 1, normalized=True)
        away = math.atan2(at.y - middle[1], at.x - middle[0])
        # The horns stand up more than the rest.
        if long > 50:
            away = math.radians(78)
        end = (at.x + math.cos(away) * long, at.y + math.sin(away) * long)
        thorn = leaf((at.x, at.y), end, bow, wide, 0.8)
        thorns += [thorn, [(-x, y) for x, y in thorn]]
    metal = filled(unary_union([rim.difference(HEART), *(Polygon(own).buffer(0) for own in thorns)]), 2.2)
    metal = metal.difference(HEART)
    outside = own.inside(list(metal.exterior.coords))
    # Two flat sides that meet in a ridge along every thorn, and a groove beside each edge.
    own.plate(np.minimum(outside, -window), 12.0, 13.0, 0.8, "flat")
    own.soften(1.6)
    own.groove(np.minimum(outside, -window - 5.0) - 2.6, 0.8, 1.3)
    # The rim at the glass is a cord between two fine lines.
    turn = np.arctan2(own.y - 4, own.x)
    cord = 0.55 + 0.45 * np.abs(np.sin(turn * 46 + (window + 4.4) * 0.9))
    own.high = np.where((window < 0) & (window > -7.2), 5.4, own.high)
    own.add(3.2 * np.sqrt(np.clip(1 - ((window + 4.4) / 2.2) ** 2, 0, 1)) * cord)
    own.bead(window + 1.2, 1.1, 2.6)
    own.bead(window + 7.4, 0.9, 1.4)
    own.dent(0.16, 2.0, 4)
    own.soften(0.7)
    own.hole(window)
    own.mesh(smith.metal("old silver", (0.17, 0.148, 0.134), (0.72, 0.62, 0.54), rough=0.26, spot=14.0,
                         hollow=4.0, turn=2), wear=1.0, worn=0.9)
    smith.render("heart", *ROOM, 600, 180)
    glass.set_in("heart", ROOM, inside, 24.0, 4, under=True, change=broken, coarse=2.6)


def broken_lines():
    """The cracks: each a row of straight pieces with sharp bends that ends beyond the glass, and
    the side cracks that split off from them. Every piece has a width of its own."""
    pick = np.random.default_rng(41)

    def run(place, aim, long, thick):
        path, wide = [place], []
        while long > 0:
            step = pick.uniform(4.0, 15.0)
            bend = pick.uniform(-0.085, 0.085)
            way = (aim + bend) * math.tau
            path.append(path[-1] + step * np.array((math.sin(way), math.cos(way))))
            wide.append(thick * pick.uniform(0.25, 1.0))
            thick *= 0.86
            long -= step
        return path, wide

    main, side = [], []
    for corner, aim in CRACKS:
        path, wide = run(HIT + LOST[corner], aim, 130, 1.0)
        main.append(path)
        side.append((path, wide))
        for knot in (1, 3):
            if pick.random() < 0.75:
                split = aim + pick.choice((-1, 1)) * pick.uniform(0.07, 0.13)
                side.append(run(path[knot], split, pick.uniform(9, 26), 0.42))
    return main, side


def shards(x, y, main):
    """Which shard a place belongs to: the one after which crack."""
    points = 1 / abs(x[0, 1] - x[0, 0])
    place = lambda point: ((point[0] - x[0, 0]) * points, (y[0, 0] - point[1]) * points)
    picture = Image.new("L", x.shape[::-1], 0)
    for index, path in enumerate(main):
        after = main[(index + 1) % len(main)]
        between = [path[-1], (path[-1] + after[-1] - 2 * HIT) * 2 + HIT, after[-1]]
        outline = [HIT, *path, *between, *after[::-1]]
        ImageDraw.Draw(picture).polygon([place(point) for point in outline], fill=index)
    return np.asarray(picture)


def broken(own, x, y):
    """The cracks, the shards between them, and the black hole where one is missing."""
    main, lines = broken_lines()
    shard = shards(x, y, main)
    # Every shard leans a little, so each catches another part of the light.
    lean = np.array([1.5, 0.75, 1.15, 1.10, 0.84, 1.16, 0.95])[shard]
    grey = own.mean(-1, keepdims=True)
    dead = (0.16 * own + 0.30 * grey * np.array((0.86, 0.78, 0.80)) + 7) * lean[..., None]
    own = np.where(np.isin(shard, DARK)[..., None], dead, own * lean[..., None])
    pale = np.array((255, 232, 220))
    lamp = np.array((-0.62, 0.78))

    def edge(own, a, b, wide, much):
        """One straight piece: a black gap, and light on the side of it that looks at the lamp."""
        long = np.hypot(*(b - a))
        along = (b - a) / long
        across = np.array((-along[1], along[0]))
        across = across * (1 if across @ lamp > 0 else -1)
        low, high = np.minimum(a, b) - 3, np.maximum(a, b) + 3
        columns = np.flatnonzero((x[0] > low[0]) & (x[0] < high[0]))
        rows = np.flatnonzero((y[:, 0] > low[1]) & (y[:, 0] < high[1]))
        if not len(columns) or not len(rows):
            return
        part = np.s_[rows[0]:rows[-1] + 1, columns[0]:columns[-1] + 1]
        dx, dy = x[part] - a[0], y[part] - a[1]
        at = np.clip(dx * along[0] + dy * along[1], 0, long)
        off = np.hypot(dx - at * along[0], dy - at * along[1])
        side = dx * across[0] + dy * across[1]
        gap = np.clip((wide / 2 - off) / 0.16 + 0.5, 0, 1)
        far = np.abs(side + wide / 2 + 0.16)
        light = np.clip(1 - far / 0.24, 0, 1) * (off < wide / 2 + 0.6) * much * (across @ lamp) ** 2
        own[part] = own[part] * (1 - 0.94 * gap)[..., None]
        own[part] += (pale - own[part]) * light[..., None]

    for path, wide in lines:
        for a, b, one in zip(path, path[1:], wide):
            near = math.exp(-np.hypot(*(a - HIT)) / 45)
            edge(own, a, b, max(one * (0.55 + 0.95 * near), 0.18), 0.30 + 0.65 * near)
    # The hole, and the thickness of the glass that shows at its lower right.
    corners = [tuple(point) for point in HIT + LOST]
    hole = -deep_in(x, y, corners)
    own *= np.clip(hole / 0.12 + 0.5, 0, 1)[..., None]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        a, b = np.array(a), np.array(b)
        way = b - a
        # The corners run clockwise, so this points out of the hole.
        out = np.array((-way[1], way[0])) / np.hypot(*way)
        if out @ lamp < 0.1:
            edge(own, a - out * 0.5, b - out * 0.5, 0.2, 1.3)
    return np.clip(own, 0, 255)


def deep_in(x, y, corners):
    """How far a place is inside the hole."""
    far = np.full(x.shape, np.inf)
    middle = np.mean(corners, 0)
    for a, b in zip(corners, corners[1:] + corners[:1]):
        out = np.array((-(b[1] - a[1]), b[0] - a[0])) / math.dist(a, b)
        out = out * np.sign(out @ (np.array(a) - middle))
        far = np.minimum(far, (a[0] - x) * out[0] + (a[1] - y) * out[1])
    return far


PIECES = {"frame": frame}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        PIECES[name]()
