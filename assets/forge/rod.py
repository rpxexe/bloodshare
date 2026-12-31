"""What the queues hang from: a rod of iron with a finial at each end, and a pennant of dark red
cloth for each queue, with a stone at its foot that is lit while the queue runs."""

import sys

import numpy as np

import glass
import smith
from smith import Pen, Relief, circle, leaf

# The rod is 24 high, its finials 34 wide, and it goes on in pieces of 60.
END, LONG, HIGH = 34, 60, 24
PENNANT = (-24, -34, 24, 30)
FOOT = (0.0, -21.0)


def rod(own, until=None):
    """The rod itself: twisted, and thinner than its mounts."""
    twist = 0.45 * np.sin((own.x * 0.42 + own.y * 0.5) * 2 * np.pi / 2.52)
    there = 3.3 - np.abs(own.y)
    if until is not None:
        there = np.minimum(there, until - own.x)
    own.plate(there, 3.3, 5.0, 1.0)
    own.add(np.where(there > 0.4, twist, 0))


def end():
    """The right one. The left one is its mirror image."""
    own = Relief(-2, -14, END + 2, 14, 10)
    rod(own, 8)
    for x, tall, wide in ((5.5, 6.4, 1.6), (9.5, 8.2, 2.4), (13.5, 6.0, 1.6)):
        own.plate(np.minimum(tall - np.abs(own.y), wide - np.abs(own.x - x)), 1.5, 5.0, 2.0)
    own.plate(own.inside(leaf((13, 0), (END, 0), 0, 9.0)), 3.6, 5.6, 1.6, "flat")
    for up in (1, -1):
        own.plate(own.inside(leaf((13, 1.5 * up), (25, 11.6 * up), 2.6 * up, 4.4)), 1.9, 4.0, 1.4, "flat")
        own.plate(own.inside(leaf((8, 6 * up), (2, 12.6 * up), 1.4 * up, 3.4)), 1.5, 3.4, 1.4, "flat")
    own.dent(0.12, 2.0, 81)
    own.mesh(smith.gilded(41), wear=1.0)
    smith.render("rod-end", 0, -HIGH / 2, END, HIGH / 2, END * 2)


def middle():
    own = Relief(-LONG / 2 - 2, -14, LONG / 2 + 2, 14, 10)
    rod(own)
    own.mesh(smith.gilded(41), wear=1.0)
    smith.render("rod", -LONG / 2, -HIGH / 2, LONG / 2, HIGH / 2, LONG * 2)


def pennant(lit):
    left, bottom, right, top = PENNANT
    cloth = Relief(left - 1, bottom - 1, right + 1, top + 1, 8)
    outline = (Pen(-20, 26).line((20, 26)).curve((19.2, 10), (20.4, -6), (19.4, -16))
               .curve((12, -19), (6, -23), (0, -31)).curve((-6, -23), (-12, -19), (-19.4, -16))
               .curve((-20.4, -6), (-19.2, 10), (-20, 26)).points)
    far = cloth.inside(outline)
    # It falls in folds that open towards its foot.
    fold = np.sin(cloth.x * (0.40 - 0.0035 * (cloth.y + 30))) * (0.7 + 0.018 * (26 - cloth.y))
    cloth.high = np.where(far > 0, 3.4 + 1.9 * fold, -1.0)
    cloth.dent(0.10, 0.9, 82)
    cloth.mesh(smith.enamel((0.066, 0.0034, 0.0034), 0.72, 0.6, coat=0.0, shine=0.12), wear=0.6)
    metal = Relief(left - 1, bottom - 1, right + 1, top + 1, 10)
    metal.plate(1.0 - np.abs(metal.inside(outline) - 1.4), 1.0, 1.8, 4.0)
    metal.high = np.where((metal.y > 24.4) & (np.abs(metal.y - 25) > 0.4), -1.0, metal.high)
    # The bar in its hem, and two hooks that go over the rod.
    metal.plate(np.minimum(1.9 - np.abs(metal.y - 25), 22.5 - np.abs(metal.x)), 1.9, 3.4, 4.0)
    for side in (1, -1):
        metal.plate(metal.inside(circle(2.7, (22 * side, 25))), 2.4, 3.6, 4.4)
        metal.plate(np.minimum(1.5 - np.abs(metal.x - 13 * side), 30 - metal.y) - 9 * (metal.y < 24), 1.5, 3.0, 4.0)
    away = np.hypot(metal.x - FOOT[0], metal.y - FOOT[1])
    for start, end_, bow, wide in (((0, -27), (0, -33.6), 0, 4.0), ((5, -20), (15, -14.6), 1.4, 3.6),
                                   ((-5, -20), (-15, -14.6), -1.4, 3.6), ((0, -14), (0, -7), 0, 3.6)):
        metal.plate(metal.inside(leaf(start, end_, bow, wide)), 1.6, 3.0, 4.4, "flat")
    metal.plate(1.7 - np.abs(away - 6.2), 1.7, 3.4, 5.0)
    metal.hole(5.2 - away)
    metal.dent(0.08, 2.0, 83)
    metal.mesh(smith.old_gold(), wear=0.9)
    name = "pennant-lit" if lit else "pennant"
    smith.render(name, *PENNANT, 96)
    glass.set_in(name, PENNANT, lambda x, y: 5.8 - np.hypot(x - FOOT[0], y - FOOT[1]), 4.0, 23,
                 color=(236, 34, 26) if lit else (62, 12, 12), under=False)


PIECES = {"end": end, "middle": middle, "pennant": lambda: pennant(False), "pennant-lit": lambda: pennant(True)}

if __name__ == "__main__":
    for name_ in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name_]()
