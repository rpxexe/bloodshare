"""The seal on what is finished: an openwork ring of silver, an engraved crescent in it, and a cut
red stone that thorns hold."""

import math

import numpy as np

import glass
import smith
from smith import Relief, leaf, polar

HALF = 60
# Where the stone lies, and how large it is.
STONE, SIZE = (7.0, 4.0), 11.0
JEWELS = [polar(quarter / 4 + 0.125, 48.4)[:2] for quarter in range(4)]


def ring(own, turn):
    """Two hoops, and between them two stems that cross, with a leaf in every eye and four small
    stones."""
    far = np.hypot(own.x, own.y)
    for middle, thick, high in ((55.4, 2.2, 4.4), (41.4, 1.7, 3.8)):
        own.plate(thick - np.abs(far - middle), thick, high, 1.0)
    own.high = np.where((np.abs(far - 55.4) < 0.6) & (np.sin(turn * 72) > 0.2), own.high - 1.0, own.high)
    for side in (1, -1):
        stem = [polar(way, 48.4 + side * 5.4 * math.cos(way * math.tau * 10))[:2] for way in np.linspace(0, 1, 361)]
        own.rope(stem, 1.0, 2.6, 0.9 + 0.5 * side)
    for index in range(20):
        way = index / 20
        for long, bow in ((5.4, 1.2), (-5.4, -1.2)):
            own.plate(own.inside(leaf(polar(way, 48.4)[:2], polar(way + long / 300, 48.4 + abs(long) * 0.55)[:2],
                                      bow, 2.6)), 1.1, 2.8, 1.0, "flat")
    for x, y in JEWELS:
        near = np.hypot(own.x - x, own.y - y)
        own.plate(5.0 - near, 1.8, 4.4, 1.4)
        own.hole(3.3 - near)


def crescent(own):
    """Its horns meet at the upper right. Fine lines and scales are cut into it."""
    outer = 40.0 - np.hypot(own.x, own.y)
    inner = np.hypot(own.x - STONE[0], own.y - STONE[1]) - 29.5
    far = np.minimum(outer, inner)
    own.plate(far, 3.0, 4.6, 1.4)
    own.groove(far - 2.6, 0.5, 0.9)
    turn = np.arctan2(own.y - STONE[1], own.x - STONE[0])
    deep = np.hypot(own.x - STONE[0], own.y - STONE[1])
    row = np.floor(deep / 3.2)
    scale = np.hypot((turn / math.tau * 60 + row * 0.5) % 1 - 0.5, (deep / 3.2) % 1 - 0.1)
    own.high = np.where(far > 3.4, own.high - 0.9 * np.clip(1 - np.abs(scale - 0.62) / 0.14, 0, 1), own.high)


def star(own):
    """Thorns that go out from the stone, long and short in turn, and the rim that holds it."""
    for index in range(16):
        long = 31.0 if index % 4 == 0 else 22.5 if index % 2 == 0 else 18.0
        aim = polar(index / 16, 1.0)
        start = (STONE[0] + aim[0] * 11, STONE[1] + aim[1] * 11)
        end = (STONE[0] + aim[0] * long, STONE[1] + aim[1] * long)
        own.plate(own.inside(leaf(start, end, 0, 4.8 if index % 2 == 0 else 2.8)), 1.8, 3.6, 1.6, "flat")
    far = np.hypot(own.x - STONE[0], own.y - STONE[1])
    own.plate(1.9 - np.abs(far - 12.2), 1.9, 4.2, 2.0)
    own.hole(SIZE - 0.6 - far)


if __name__ == "__main__":
    smith.scene()
    whole = Relief(-HALF, -HALF, HALF, HALF, 10)
    ring(whole, np.arctan2(whole.y, whole.x))
    crescent(whole)
    star(whole)
    whole.dent(0.10, 2.0, 71)
    whole.soften(0.7)
    whole.mesh(smith.silver(), wear=1.0)
    smith.render("seal", -HALF, -HALF, HALF, HALF, 240)
    glass.set_in("seal", (-HALF, -HALF, HALF, HALF),
                 lambda x, y: SIZE - np.hypot(x - STONE[0], y - STONE[1]), 7.0, 21, under=True)
    glass.set_in("seal", (-HALF, -HALF, HALF, HALF), lambda x, y: np.maximum.reduce(
        [3.6 - np.hypot(x - a, y - b) for a, b in JEWELS]), 2.6, 22, under=True)
