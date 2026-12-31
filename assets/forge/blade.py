"""The blade of a download: a ring that holds the sign of the file, bound with a strap to a bar
that ends in a gilded point. The bar is open, and what fills it lies under it: blood, the same
stone dark and dead, clotted blood, or clean steel."""

import math
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

import smith
from smith import Pen, Relief, circle, leaf, moved, polar

# Half the height of the bar and of its opening, in points.
BAR, OPEN = 7.5, 5.0
# The ring: its middle and the radius of the rope it is made of.
RING, FAR, THICK = (29.0, 0.0), 21.5, 4.6


def rail(own, left, right):
    """The two rails of the bar between two places."""
    y = np.abs(own.y)
    profile = np.interp(y, [4.9, 5.2, 5.7, 6.5, 7.2, 7.5], [1.2, 2.5, 3.1, 3.3, 2.5, 1.0])
    there = (y > OPEN) & (y < BAR) & (own.x >= left) & (own.x <= right)
    own.high = np.where(there, np.maximum(own.high, np.broadcast_to(profile, own.high.shape)),
                        own.high)


def ring(own):
    x, y = own.x - RING[0], own.y - RING[1]
    far, angle = np.hypot(x, y), np.arctan2(y, x)
    # Three strands that are wound around each other.
    across = (far - FAR) / THICK
    body = np.sqrt(np.clip(1 - across**2, 0, 1))
    strand = np.abs(np.sin(angle * 13.5 + across * 1.25))
    height = 1.0 + 4.4 * body * (0.62 + 0.38 * strand**0.5)
    own.high = np.where(np.abs(across) < 1, np.maximum(own.high, height), own.high)
    # A plain rim inside of it, where the glass sits.
    rim = np.sqrt(np.clip(1 - ((far - 16.4) / 1.5) ** 2, 0, 1))
    own.high = np.where(np.abs(far - 16.4) < 1.5, np.maximum(own.high, 2.0 + 2.0 * rim), own.high)


def hilt(turn):
    own = Relief(-4, -32, 96, 32, 8)
    rail(own, 48, 96)
    # Leaves that grow out of the ring, away from the bar.
    for flip in (1, -1):
        for start, end, bow, wide in (
            ((17, 15), (30, 30.8), -4.4, 9.5),
            ((13, 12), (9.5, 27.5), -5.0, 10.0),
            ((9, 6), (-1.5, 17.0), -4.2, 9.0),
        ):
            points = [(px, py * flip) for px, py in leaf(start, end, bow, wide)]
            far = own.inside(points)
            own.plate(far, wide * 0.42, 3.6, 0.8, "flat")
            middle = [(px, py * flip) for px, py in leaf(start, end, bow, 0.01)[:41]]
            own.add(-0.7 * own.stroke(middle, 0.7, (1, 1, 0.2)))
    own.plate(own.inside(leaf((10, 0), (-3.4, 0), 0, 9.0)), 2.6, 4.0, 0.8, "flat")
    ring(own)
    # The strap: a narrow band behind, and over it a broad one with a raised hem, cut across.
    for x, lean, over, wide, high in ((71.0, 3.0, 9.6, 5.0, 4.0), (59.5, 6.2, 13.4, 11.0, 5.4)):
        path = Pen(x - lean, -over).curve((x - lean * 0.2, -over * 0.8), (x + lean * 0.2, over * 0.8),
                                          (x + lean, over)).points
        own.rope(path, wide * 0.5, high, 1.4, (0.8, 1.0, 0.8))
        shift = lambda off: [(px + off * wide, py) for px, py in path]
        for off in (-0.34, 0.34):
            own.add(-1.1 * own.stroke(shift(off), 0.7, (0.4, 1, 1, 0.4)))
        if wide > 6:
            for step in np.linspace(0.14, 0.86, 7):
                px, py = path[int(step * (len(path) - 1))]
                cut = [(px - 2.6, py - 1.9), (px + 2.6, py + 1.9)]
                own.add(-0.9 * own.stroke(cut, 0.8, (0.1, 1, 0.1)))
    # A leaf holds it on the bar.
    for flip in (1, -1):
        own.plate(own.inside(leaf((74, 5 * flip), (87, 7.2 * flip), -1.2 * flip, 4.6)), 2.0, 4.4,
                  1.4, "flat")
    own.dent(0.16, 1.8, 5 + turn)
    own.soften(0.8)
    own.mesh(smith.gilded(turn), wear=1.1)
    smith.render(f"blade-hilt-{turn}", -4, -32, 92, 32, 192, fade=(0, 0, 4, 0))


def tip():
    own = Relief(-4, -14, 50, 14, 8)
    rail(own, -4, 12)
    head = (Pen(4, 0).line((5.5, 9.4)).curve((8, 9.8), (9.4, 12.6), (8.4, 13.2))
            .curve((13, 12.6), (14, 9.6), (18, 8.0)).curve((27, 6.4), (36, 4.2), (47, 0)).mirrored(1))
    far = own.inside(head)
    own.plate(far, 7.0, 5.0, 1.0, "flat")
    own.groove(far - 1.5, 0.55, 0.9)
    # Cut leaves on both of its faces.
    for flip in (1, -1):
        for start, end, bow in (((9, 1.4), (17, 5.6), 1.2), ((14, 1.0), (25, 4.0), 1.1),
                                ((21, 0.8), (33, 2.4), 0.8)):
            line = [(px, py * flip) for px, py in leaf(start, end, bow, 0.01)[:41]]
            own.add(-0.9 * own.stroke(line, 0.75, (0.3, 1.0, 0.1)))
    collar = np.interp(own.x, [0, 0.6, 2, 3.4, 4], [0.8, 3.2, 4.4, 3.2, 0.8])
    there = (own.x >= 0) & (own.x <= 4) & (np.abs(own.y) < 9.6)
    own.high = np.where(there, np.maximum(own.high, collar), own.high)
    own.dent(0.10, 1.6, 6)
    own.soften(0.6)
    own.mesh(smith.gilded(), wear=1.1)
    smith.render("blade-tip", -4, -14, 48, 14, 104, fade=(4, 0, 0, 0))


LONG = 200


def rails():
    own = Relief(-LONG / 2 - 2, -9, LONG / 2 + 2, 9, 6)
    rail(own, -LONG, LONG)
    own.dent(0.18, 2.0, 7)
    own.mesh(smith.gilded(), wear=1.0, worn=0.55)
    smith.render("blade-rail", -LONG / 2, -BAR, LONG / 2, BAR, LONG * 2)


def clasp():
    """A small clasp that marks a quarter of the bar."""
    own = Relief(-5, -11, 5, 11, 14)
    shape = (Pen(0, 10.0).curve((0.5, 8.9), (0.9, 8.5), (2.9, 8.2)).line((2.3, 5.4))
             .curve((1.3, 5.0), (0.8, 4.4), (0, 3.4)).mirrored())
    for flip in (1, -1):
        own.plate(own.inside([(x, y * flip) for x, y in shape]), 1.5, 4.4, 1.4, "flat")
    own.mesh(smith.gilded(), wear=0.8)
    smith.render("blade-clasp", -4, -11, 4, 11, 16)


def glass():
    """The dark glass in the ring."""
    far = 16.0
    smith.ball((0, 0, -6), far, smith.night_glass(), 0.42)
    smith.render("blade-glass", -16, -16, 16, 16, 64)


def wax():
    """Wax poured into the ring, with the mark of a seal pressed into it."""
    own = Relief(-21, -21, 21, 21, 8)
    angle = np.arctan2(own.y, own.x)
    noise = np.random.default_rng(4)
    edge = 17.2 + sum(noise.normal(0, 0.62 / (1 + k * 0.4)) * np.cos(k * angle + noise.uniform(0, 6))
                      for k in range(2, 9))
    far = np.hypot(own.x, own.y)
    own.plate(edge - far, 3.4, 5.4)
    # The seal pressed it down in the middle, and it rose around it.
    own.sink(12.6 - far, 1.5, 3.0)
    own.bead(far - 13.6, 1.4, 0.7)
    own.bead(far - 11.2, 0.5, 0.35)
    own.dent(0.35, 2.4, 9)
    own.soften(1.2)
    own.mesh(smith.wax())
    smith.render("blade-wax", -20, -20, 20, 20, 80)


# Where a broken blade snapped: how far each end of the bar stands out there, from its lower edge
# to its upper one.
SNAP = [(-7.5, -3.2), (-5.2, 1.6), (-3.0, -2.6), (-0.6, 2.8), (1.4, -1.4), (3.6, 1.8), (5.2, -3.0),
        (7.5, 0.6)]


def snapped(side):
    """One end of a bar that snapped: its rails bent off the break and its stone in splinters. The
    left one (`side` 1) is full of clotted blood, the right one empty, with cracks that run on."""
    left, right = (-30, 4) if side > 0 else (-4, 62)
    own = Relief(left - 2, -13, right + 2, 13, 10)
    across, out = zip(*SNAP)
    edge = np.interp(own.y, across, out)
    x = np.broadcast_to(own.x, own.high.shape)
    inside = (edge - x) * side
    for flip, much in ((1, 2.6), (-1, 1.7)):
        bend = np.clip(1 - np.abs(x) / 15, 0, 1) ** 2 * much
        y = own.y * flip - bend
        profile = np.interp(y, [4.9, 5.2, 5.7, 6.5, 7.2, 7.5], [1.2, 2.5, 3.1, 3.3, 2.5, 1.0])
        there = (y > OPEN) & (y < BAR) & (inside > 0)
        own.high = np.where(there, np.maximum(own.high, profile + bend * 1.2), own.high)
    own.dent(0.2, 1.2, 3)
    own.mesh(smith.gilded(), wear=0.9, worn=0.55)
    name = "blade-snap-left" if side > 0 else "blade-snap-right"
    wide = right - left
    smith.render(name, left, -11, right, 11, wide * 2,
                 fade=(5, 0, 0, 0) if side > 0 else (0, 0, 5, 0))

    # The stone of the bar behind the rails, finer while it is made.
    path = os.path.join(smith.OUT, name + ".png")
    rails = Image.open(path)
    stone = Image.open(os.path.join(smith.OUT, "blade-clot.png" if side > 0 else "blade-empty.png"))
    stone = stone.convert("RGB").crop((60, 0, 60 + rails.width, 22))
    fine = 4
    rows, columns = np.mgrid[0:rails.height * fine, 0:rails.width * fine]
    y, x = 11 - (rows + 0.5) / (2 * fine), left + (columns + 0.5) / (2 * fine)
    inside = (np.interp(y, across, out) - x) * side
    whole = np.clip(inside * 4, 0, 1) * (np.abs(y) < 5.5)
    dark = np.clip(1 - inside / 2.0, 0, 1) * 0.55
    light = np.zeros(x.shape)
    if side < 0:
        for start, turns in ((2.8, (0.6, -1.1, 0.7, 0.4, -0.9, 0.3)), (-0.8, (-0.5, 0.8, -1.0, -0.4)),
                             (-3.4, (0.8, -0.5, 0.9, -1.3, 0.2))):
            place, points = start, [(0.0, start)]
            for step, turn in enumerate(turns):
                place = np.clip(place + turn * 1.7, -4.6, 4.6)
                points.append((points[-1][0] + 6.2 + 1.7 * (step % 3), place))
            far = np.interp(x, *zip(*points), left=99, right=99)
            thin = np.interp(x, [0, points[-1][0]], [0.55, 0.12])
            dark = np.maximum(dark, np.clip(1.6 - np.abs(y - far) / thin, 0, 1) * 0.95)
            light = np.maximum(light, np.clip(1.4 - np.abs(y - far + thin * 2.0) / 0.3, 0, 1) * 0.14)
    small = lambda own: own.reshape(rails.height, fine, rails.width, fine).mean((1, 3))
    color = np.zeros((rails.height, rails.width, 3))
    color[11:33] = np.asarray(stone).astype(float)
    color = color * (1 - small(dark))[..., None] + small(light)[..., None] * (150, 128, 108)
    ends = np.clip((np.arange(rails.width) + 0.5) / 10, 0, 1)
    solid = small(whole) * (ends if side > 0 else ends[::-1])
    under = np.dstack([color, solid * 255])
    under = Image.fromarray((np.clip(under, 0, 255) + 0.5).astype(np.uint8), "RGBA")
    Image.alpha_composite(under, rails).save(path, optimize=True)


# What lies in the opening. ------------------------------------------------------------------

def ramp(share, colors):
    """A colour between `colors`, written as in a picture, for every share from 0 to 1."""
    places = np.linspace(0, 1, len(colors))
    values = np.array([[int(own[i:i + 2], 16) for i in (0, 2, 4)] for own in colors], float)
    return np.stack([np.interp(share, places, values[:, c]) for c in range(3)], -1)


def fills():
    """Two pixels to a point, and three times that while they are made. They go on without a
    seam."""
    more, high, wide = 3, 22, 800
    shape = (high * more, wide * more)
    soft = lambda seed, size, long=2.5: (lambda own: own / own.std())(ndimage.gaussian_filter(
        np.random.default_rng(seed).normal(size=shape), (size, size * long), mode="wrap"))
    rows, columns = np.mgrid[0:shape[0], 0:shape[1]].astype(float)
    warp = (9 * soft(1, 16), 16 * soft(2, 16))
    bend = lambda own: ndimage.map_coordinates(own, (rows + warp[0], columns + warp[1]), order=1,
                                               mode="wrap")
    marble = bend(soft(3, 10, 3.0) + 0.6 * soft(4, 5) + 0.35 * soft(5, 2.4))
    vein = np.exp(-np.abs(bend(soft(6, 11, 2.2) + 0.4 * soft(7, 4))) / 0.055)
    fine = np.exp(-np.abs(bend(soft(8, 7, 2.0) + 0.5 * soft(9, 3))) / 0.045)
    veins = np.clip(vein + 0.6 * fine, 0, 1)
    # A column: it falls off to both walls and is brightest in its upper third.
    y = (rows + 0.5) / shape[0]
    column = np.interp(y, [0, 0.08, 0.30, 0.44, 0.75, 1.0], [0.05, 0.42, 1.0, 0.74, 0.40, 0.10])
    shine = np.exp(-(((y - 0.27) / 0.055) ** 2)) * np.clip(0.75 + 0.22 * soft(12, 14, 9), 0.2, 1)

    blood = ["110001", "260202", "3f0103", "5c0405", "7c0808", "9c0f0c", "cf2a20"]
    dead = ["070504", "120d0b", "1b1512", "241d19", "2e2622", "3c332d", "4b4039"]
    clot = ["060202", "150504", "270907", "3a0f0b", "4b1811", "5c251b", "704031"]
    steel = ["1c1a19", "3a3735", "615c58", "8c857f", "b5ada6", "dcd5cd", "fbf7f1"]
    value = column * (0.62 + 0.10 * marble) + 0.12 * veins * column
    pictures = {
        "blade-blood": ramp(np.clip(value + 0.28 * shine, 0, 1), blood),
        "blade-empty": ramp(np.clip(column * (0.42 + 0.17 * marble) + 0.30 * veins * column, 0, 1),
                            dead),
        "blade-clot": ramp(np.clip(column * (0.54 + 0.15 * marble + 0.10 * soft(15, 1.1, 1.3))
                                   - 0.60 * veins * column, 0, 1),
                           clot),
        "blade-steel": ramp(np.clip(column * (0.60 + 0.03 * marble + 0.05 * soft(14, 1.0, 40))
                                    + 0.55 * shine, 0, 1), steel),
    }
    small = lambda own: own.reshape(high, more, wide, more, -1).mean((1, 3))
    for name, own in pictures.items():
        save(name, small(own))
    # The veins that drift in it, as light alone.
    light = np.zeros((*shape, 4))
    light[..., 0:3] = (255, 96, 70)
    light[..., 3] = 255 * np.clip(0.42 * np.roll(veins, 700, 1) ** 1.4 * column**0.7, 0, 1)
    save("blade-veins", small(light))


def save(name, own):
    kind = "RGBA" if own.shape[2] == 4 else "RGB"
    path = os.path.join(smith.OUT, name + ".png")
    Image.fromarray((np.clip(own, 0, 255) + 0.5).astype(np.uint8), kind).save(path, optimize=True)


# The ends of a broken blade are made of the fills, so these come first.
PIECES = {"fills": fills, "hilt-0": lambda: hilt(0), "hilt-1": lambda: hilt(1),
          "hilt-2": lambda: hilt(2), "tip": tip, "rails": rails, "clasp": clasp, "glass": glass,
          "wax": wax, "snap-left": lambda: snapped(1), "snap-right": lambda: snapped(-1)}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
