"""The dial of a day: 48 stones in a ring of iron, one for each half hour. The stones are drawn
without a colour, as shade and light over whatever colour they have at the moment.

Its radius is 120, and the stones lie between 88 and 108."""

import math
import os

import numpy as np
from PIL import Image

import glass
import smith
from smith import Relief, leaf, polar

FAR, STONES = 120, 48


def inside_stones(own):
    """How far every place is inside a stone, and less than 0 between them."""
    far = np.hypot(own.x, own.y)
    turn = np.arctan2(own.x, own.y) / math.tau * STONES
    # The stones lie between the marks of the half hours.
    across = np.abs((turn % 1) - 0.5) * math.tau * far / STONES
    aside, along = across - (math.pi * far / STONES - 1.3), np.abs(far - 98) - 9.6
    corner = 2.6
    out = np.hypot(np.maximum(aside + corner, 0), np.maximum(along + corner, 0))
    return corner - out - np.minimum(np.maximum(aside + corner, along + corner), 0)


def ring():
    own = Relief(-124, -124, 124, 124, 6)
    far = np.hypot(own.x, own.y)
    stones = inside_stones(own)
    # A long spear at every quarter of the day, and a short one between them.
    for index in range(8):
        long, wide = (120, 8.0) if index % 2 == 0 else (117.5, 5.4)
        spear = leaf(polar(index / 8, 104)[:2], polar(index / 8, long)[:2], 0, wide)
        own.plate(own.inside(spear), 2.4, 4.2, 5.2, "flat")
    body = np.interp(far, [81.0, 82.0, 84.4, 86.2, 87.4, 108.6, 109.8, 111.6, 113.6, 114.6],
                     [1.5, 5.2, 7.0, 5.4, 3.6, 3.6, 5.4, 7.0, 5.0, 1.5])
    there = (far > 81) & (far < 114.6)
    own.high = np.where(there, np.maximum(own.high, body), own.high)
    # Each stone lies in a rim, and claws hold it at its corners.
    rim = np.sqrt(np.clip(1 - ((stones + 0.7) / 0.9) ** 2, 0, 1)) * 2.0
    own.high = np.where(there, own.high + rim, own.high)
    # Notches in the outer moulding, one for an hour.
    hour = np.abs((np.arctan2(own.x, own.y) / math.tau * 24 + 0.5) % 1 - 0.5) * math.tau * 112 / 24
    own.high = np.where((hour < 0.7) & (far > 110.2) & (far < 113.6), own.high - 1.8, own.high)
    own.hole(stones)
    own.dent(0.16, 2.2, 41)
    own.soften(0.6)
    own.mesh(smith.gilded(8), wear=1.0)
    smith.render("dial-ring", -FAR, -FAR, FAR, FAR, 600)
    path = os.path.join(smith.OUT, "dial-ring.png")
    metal = Image.open(path)
    Image.alpha_composite(stones_of(metal.width), metal).save(path, optimize=True)


def stones_of(size, fine=3):
    own = Relief(-FAR, -FAR, FAR, FAR, size * fine / (2 * FAR))
    inside = inside_stones(own)[:size * fine, :size * fine][::-1]
    return glass.smaller(glass.stone(inside, own.fine, 5.0, 12, 0.7), fine)


if __name__ == "__main__":
    smith.scene()
    ring()
