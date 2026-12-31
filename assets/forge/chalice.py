"""A chalice of worn silver with a bowl of ruby glass, held by leaves and claws. There are two
pictures of it: dark and empty, and full with its light on.

Everything on it is a relief that is bent around an upright axis. In a relief x goes around and y
goes along the outline of the body, both in points."""

import math
import os
import sys

import bpy
import numpy as np
from PIL import Image
from shapely.geometry import MultiPoint
from shapely.ops import unary_union

import glass
import smith
from smith import Pen, Relief, leaf

ROOM = (-76, -100, 76, 100)
# How far one looks at it from above.
TILT = math.radians(9)
# How many points of a relief go around are one radian.
AROUND = 40
TURN = math.pi * AROUND
FINE = 8

FOOT = Pen(57, -92).line((57, -84)).curve((55, -79), (44, -76), (33, -69)).curve(
    (20, -61), (12, -53), (10, -44)).points
STEM = Pen(10, -44).curve((8.4, -36), (8.4, -26), (10, -18)).points
KNOP = Pen(9, -19).curve((13, -18), (19, -14), (19, -10)).curve((19, -6), (13, -2), (9, -1)).points
BOWL = Pen(7, -2).curve((30, 0), (57, 14), (62, 42)).curve((64, 56), (62, 66), (60, 78)).points
LIP = Pen(61.5, 72).curve((63, 78), (63, 82), (62.5, 88)).points


def long(outline):
    """How long the way along an outline is."""
    return float(np.hypot(*np.diff(np.array(outline), axis=0).T).sum())


def bent(relief, outline, stuff, worn=1.0):
    """Bends a relief around the axis, on the body with this outline."""
    thing = relief.mesh(stuff, wear=1.1, worn=worn)
    count = len(thing.data.vertices)
    flat = np.empty(count * 3)
    thing.data.vertices.foreach_get("co", flat)
    x, y, high = flat.reshape(-1, 3).T
    outline = np.array(outline, float)
    steps = np.hypot(*np.diff(outline, axis=0).T)
    way = np.concatenate([[0], np.cumsum(steps)])
    radius, up = (np.interp(y, way, outline[:, axis]) for axis in (0, 1))
    slope = np.gradient(outline, way, axis=0)
    out_x, out_y = np.interp(y, way, slope[:, 1]), -np.interp(y, way, slope[:, 0])
    radius, up = radius + out_x * high, up + out_y * high
    angle = x / AROUND
    round_ = np.stack([radius * np.sin(angle), up, radius * np.cos(angle)], 1)
    thing.data.vertices.foreach_set("co", round_.ravel())
    thing.data.update()
    thing.rotation_euler.x = TILT
    return thing


def plain(outline, half=TURN):
    """An even relief for all of an outline."""
    own = Relief(-half, 0, half, long(outline), FINE)
    own.high[:] = 1.0
    return own


def twig(own, middle, size, parts):
    """A twig that runs around in waves, with a leaf on each side of it in turn."""
    step = 2 * TURN / parts
    wave = np.sin(own.x / step * math.pi) * size * 0.22
    own.bead(own.y - middle - wave, size * 0.13, 0.9)
    for index in range(parts):
        x = -TURN + (index + 0.5) * step
        side = 1 if index % 2 else -1
        for much in (0.42, -0.42):
            shape = leaf((x - much * step, middle - side * size * 0.12),
                         (x + much * step * 0.5, middle + side * size * 0.46), 0.6 * side, size * 0.36)
            own.add(1.3 * np.clip(own.inside(shape) / (size * 0.13), 0, 1) ** 0.6)


def edges(own, wide):
    """A round moulding at both ends."""
    high = own.y[-1, 0]
    for at in (wide, high - wide):
        own.bead(own.y - at, wide, 2.0)


def foot():
    own = plain(FOOT)
    high = own.y[-1, 0]
    twig(own, 5.0, 7.0, 36)
    own.bead(own.y - 0.9, 1.0, 1.4)
    own.bead(own.y - 9.4, 1.1, 1.8)
    # Twelve leaves run up the foot, each with a rib and veins, and it is cut deep between them.
    step = 2 * TURN / 12
    across = (own.x / step + 0.5) % 1 - 0.5
    up = np.clip((own.y - 11) / (high - 16), 0, 1)
    wide = 0.47 * (1 - 0.35 * up) * (1 - 0.16 * np.abs(np.sin(up * 6 * math.pi)) ** 2)
    leaves = np.clip((wide - np.abs(across)) / 0.10, 0, 1) ** 0.6
    veins = np.abs(np.sin((up * 7 + np.abs(across) * 3.0) * math.pi)) ** 0.5
    there = (up > 0) & (up < 1)
    own.add(np.where(there, 3.4 * leaves * (0.72 + 0.28 * veins) - 0.6, 0))
    own.add(np.where(there, 1.3 * np.clip(1 - np.abs(across) / 0.045, 0, 1), 0))
    own.bead(own.y - high + 2.4, 1.6, 2.4)
    return own


def stem():
    own = plain(STEM)
    high = own.y[-1, 0]
    flutes = np.abs(np.sin(own.x / AROUND * 6)) ** 0.7
    own.add(2.2 * flutes * np.clip(np.minimum(own.y - 3.6, high - 3.6 - own.y) / 2, 0, 1))
    beads = np.sqrt(np.clip(np.abs(np.sin(own.x / AROUND * 10)), 0, 1))
    for at in (2.2, high - 2.2):
        own.add(2.6 * beads * np.sqrt(np.clip(1 - ((own.y - at) / 1.7) ** 2, 0, 1)))
    return own


def knop():
    own = plain(KNOP)
    middle = own.y[-1, 0] / 2
    lobes = np.abs(np.cos(own.x / AROUND * 5)) ** 0.6
    own.add(2.4 * lobes * np.clip(1 - np.abs(own.y - middle) / 9.5, 0, 1) ** 0.6)
    own.bead(own.y - middle, 1.0, 1.0)
    return own


def spray(own, x, size):
    """A leaf of many tips that opens upwards: one in the middle and five on each side."""
    shapes = [(leaf((x, 1), (x, 66 * size), 0, 8.4 * size, 0.6), 5.0)]
    for start, end, bow, wide, high in (
            ((1.5, 14), (13, 58), 4, 6.4, 4.4), ((2, 12), (26, 52), 7, 6.4, 4.0),
            ((2, 10), (38, 43), 9, 6.4, 3.6), ((2.5, 8), (48, 32), 10, 6.2, 3.2),
            ((3, 6), (56, 20), 9, 5.8, 2.8)):
        for side in (1, -1):
            shapes.append((leaf((x + side * start[0] * size, start[1] * size),
                                (x + side * end[0] * size, end[1] * size), side * bow * size,
                                wide * size, 0.6), high))
    for shape, high in reversed(shapes):
        far = own.inside(shape)
        own.plate(far, 2.4 * size, high, 0.4)
        # Its rib.
        half = len(shape) // 2
        rib = [((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
               for a, b in zip(shape[:half], reversed(shape[half:]))]
        own.add(-1.1 * own.stroke(rib[1:-4], 0.9, (1.0, 0.6)) * (far > 0.4))


def holders():
    """What holds the glass: a spray of leaves in front, and a claw at each side that reaches from
    the foot of the bowl to its lip."""
    high = long(BOWL)
    own = Relief(-TURN * 0.56, 0, TURN * 0.56, high, FINE)
    spray(own, 0, 1.42)
    for side in (1, -1):
        for start, end, bow, wide in (((26, 1), (62, high + 1), -8, 9),
                                      ((58, 52), (44, 88), -6, 6), ((52, 36), (74, 60), 5, 6)):
            shape = leaf((side * start[0], start[1]), (side * end[0], end[1]), side * bow, wide, 0.6)
            own.plate(own.inside(shape), wide * 0.42, wide * 0.42, 0.5)
    own.high = np.where(own.y < 5, np.maximum(own.high, 2.2), own.high)
    own.soften(1.0)
    return own


def lip():
    own = plain(LIP)
    middle = own.y[-1, 0] / 2
    twig(own, middle, 8.0, 40)
    edges(own, 1.5)
    return own


def bowl(x, y):
    """How far a place is in the glass of the bowl, as one sees it."""
    rows = [(radius, up) for radius, up in BOWL]
    rings = [MultiPoint([(radius * math.cos(a), up * math.cos(TILT) - radius * math.sin(a) * math.sin(TILT))
                         for a in np.linspace(0, math.tau, 60)]).convex_hull for radius, up in rows]
    shape = unary_union([one.union(other).convex_hull for one, other in zip(rings, rings[1:])])
    own = Relief(*ROOM, 6)
    far = own.inside(list(shape.exterior.coords))
    column = np.clip(((x - ROOM[0]) * own.fine).astype(int), 0, own.columns - 1)
    row = np.clip(((y - ROOM[1]) * own.fine).astype(int), 0, own.rows - 1)
    return far[row, column]


def chalice(name, full):
    smith.scene(1.1)
    silver = smith.metal("old silver", (0.25, 0.215, 0.19), (0.74, 0.64, 0.56), rough=0.26, spot=14.0,
                         hollow=4.0)
    for relief, outline in ((foot(), FOOT), (stem(), STEM), (knop(), KNOP), (holders(), BOWL), (lip(), LIP)):
        bent(relief, outline, silver, 0.9)
    # What one sees through its mouth.
    level = [(0.1, 80), (61, 80)]
    wide = Relief(-TURN, 0, TURN, long(level), 2)
    wide.high[:] = 0.0
    # Of the full one this stays open in the picture, and the blood is painted there.
    bent(wide, level, smith.hole()).is_holdout = full
    if full:
        # The light in the glass falls on the metal that holds it.
        lamp = bpy.data.lights.new("glow", "POINT")
        lamp.energy, lamp.color, lamp.shadow_soft_size = 60000, (1.0, 0.05, 0.03), 20
        glow = bpy.data.objects.new("glow", lamp)
        glow.location = (0, 30, 95)
        bpy.context.scene.collection.objects.link(glow)
    smith.render(name, *ROOM, 456, 180)
    if full:
        blood(os.path.join(smith.OUT, name + ".png"))
    lit = 1.0 if full else 0.30
    glass.set_in(name, ROOM, bowl, 30.0, 12, under=True, coarse=3.4,
                 change=lambda own, x, y: window(own * lit, x, y))


def blood(path):
    """The blood that one sees through the mouth. It is dark towards the far rim, a thin line
    stands bright where it climbs the glass, and one light of the room lies in it."""
    metal = Image.open(path).convert("RGBA")
    points = metal.width / (ROOM[2] - ROOM[0]) * 3
    x, y = glass.places(*ROOM, points)
    x, y = x / 61, (y - 80 * math.cos(TILT)) / (61 * math.sin(TILT))
    far = np.hypot(x, y)
    front = np.clip((1 - y) / 2, 0, 1)
    own = np.array((24, 1, 2)) + np.array((132, 9, 9)) * (front**1.5)[..., None]
    own *= (1 - 0.45 * np.clip((far - 0.55) / 0.45, 0, 1))[..., None]
    pool = np.exp(-(((x + 0.34) / 0.30) ** 2) - ((y - 0.10 - 0.25 * x) / 0.24) ** 2)
    line = np.exp(-(((far - 0.955) / 0.018) ** 2)) * (0.35 + 0.65 * np.clip(-x * 0.7 + 0.5, 0, 1))
    own += (np.array((255, 176, 156)) - own) * (0.46 * pool + 0.80 * line).clip(0, 1)[..., None]
    solid = 255.0 * (far < 1.03)
    under = glass.smaller(np.concatenate([own, solid[..., None]], -1), 3)
    under.alpha_composite(metal)
    under.save(path, optimize=True)


def window(own, x, y):
    """The window of the room, bent as the bowl is, and its weaker image at the other side."""
    for middle, much in ((-42, 0.70), (48, 0.20)):
        bow = (y - 46) ** 2 / 210 * np.sign(middle)
        across = np.abs(x - middle + bow) / (4.6 if much > 0.5 else 1.8)
        up = np.abs(y - 48) / 17
        there = np.clip((1 - np.maximum(across, up)) * 6, 0, 1) * (0.55 + 0.45 * np.clip((y - 31) / 34, 0, 1))
        own = own + (np.array(glass.GLINT) - own) * (much * there**1.5)[..., None]
    return own


PIECES = {"empty": lambda: chalice("chalice", False), "full": lambda: chalice("chalice-full", True)}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        PIECES[name]()
