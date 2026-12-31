"""The heavy crest and the foot of the one tall panel that a person sees first. They go over the
frame of a dialog. The crest: a stone in a pointed setting, wings that spread from it, and a
smaller stone under each wing."""

import sys

import numpy as np

import glass
import smith
from frame import wing
from smith import Pen, Relief, leaf, scroll

HEAD = (-150, -14, 150, 106)
FOOT = (-100, -46, 100, 18)
STONES = [((0, 46), (12.5, 17.5)), ((52, 13), (7.6, 7.6)), ((-52, 13), (7.6, 7.6))]


def both(own, shapes, bevel, high, base):
    """Leaves on both sides, each with a line along its middle."""
    for right in (1, -1):
        for start, end, bow, wide in shapes:
            far = own.inside([(x * right, y) for x, y in leaf(start, end, bow, wide)])
            own.plate(far, min(bevel, wide * 0.44), high, base, "flat")
            own.add(-0.7 * own.stroke([(x * right, y) for x, y in leaf(start, end, bow, 0.01)[:41]], 0.6))


def rail(own, outline):
    """What it stands on: a rail that ends in points, stepped like the frame under it."""
    far = own.inside(outline.mirrored())
    steps = np.interp(far, [0, 1.6, 3.0, 4.2, 7.0, 10], [1.2, 5.0, 5.6, 3.4, 3.0, 4.6])
    own.high = np.where(far > 0, steps, own.high)


def head():
    own = Relief(-152, -16, 152, 108, 6)
    rail(own, Pen(0, 9).line((92, 9)).curve((112, 8), (126, 2), (146, -3))
         .curve((126, -8), (110, -10), (92, -11)).line((0, -11)))
    for right in (1, -1):
        outline, bones = wing(2.5)
        place = lambda points: [((x + 6) * right, y * 0.94 + 36) for x, y in points]
        skin = own.inside(place(outline))
        own.high = np.maximum(own.high, np.where(skin > 0, 2.6 + 2.0 * np.clip(skin / 5, 0, 1), -1.0))
        for bone in bones:
            own.rope(place(bone), 2.1, 4.2, 3.6, (1.3, 0.95, 0.35))
    both(own, [((14, 6), (96, 30), 13, 13), ((16, 2), (118, 12), 9, 11), ((60, 8), (104, 44), 12, 9),
               ((10, 66), (36, 102), -12, 9.5), ((12, 24), (52, 44), -9, 10)], 4.2, 6.4, 2.6)
    for right in (1, -1):
        for start, heading, size, hand in (((22, 22), 0.5, 17, -1), ((70, 4), 0.7, 13, 1), ((94, 4), 0.3, 9, 1)):
            path = [(x * right, y) for x, y in scroll(start, heading, size, 1.25, hand)]
            own.rope(path, 2.0, 4.0, 4.4, (0.8, 1.2, 1.0, 0.9))
        far = np.hypot(own.x - 52 * right, own.y - 13)
        own.plate(own.inside(leaf((52 * right, 4), (52 * right, 34), 0, 15)), 4.0, 6.4, 3.0, "flat")
        own.plate(12 - far, 2.6, 6.4, 3.4)
        own.bead(far - 9.2, 1.3, 1.8)
        own.hole(7.4 - far)
    # The setting in the middle comes to a point above and below.
    spear = (Pen(0, 105).curve((3, 92), (8, 82), (17, 70)).curve((25, 58), (25, 38), (17, 22))
             .curve((11, 10), (5, 0), (0, -14)).mirrored())
    far = own.inside(spear)
    own.plate(far, 4.6, 8.0, 3.6, "flat")
    own.groove(far - 3.4, 0.7, 1.0)
    stone = glass.ellipse(own.x, own.y, *STONES[0])
    own.bead(stone + 1.8, 1.5, 2.6)
    own.hole(stone)
    for up in (1, -1):
        for side in (1, -1):
            claw = leaf((13 * side, 46 + 15 * up), (6.4 * side, 46 + 9.4 * up), 0.6, 5.0)
            own.plate(own.inside(claw), 2.0, 4.0, 9.0)
    own.dent(0.22, 2.6, 91)
    own.soften(0.7)
    own.mesh(smith.gilded(51), wear=1.1)
    smith.render("shrine-head", *HEAD, 600)
    glass.set_in("shrine-head", HEAD, lambda x, y: np.maximum.reduce(
        [glass.ellipse(x, y, *own) for own in STONES]), 11.0, 31, coarse=1.4, under=True)


def foot():
    own = Relief(-102, -48, 102, 20, 7)
    rail(own, Pen(0, 11).line((46, 10)).curve((66, 9), (80, 4), (97, 2))
         .curve((80, -2), (64, -7), (46, -8)).line((0, -9)))
    both(own, [((8, -2), (54, -20), -9, 10), ((8, -6), (30, -34), -7, 9), ((30, -4), (78, -10), -6, 7)], 3.6, 5.6, 2.6)
    for right in (1, -1):
        path = [(x * right, y) for x, y in scroll((18, -4), -0.5, 12, 1.25, 1)]
        own.rope(path, 1.7, 3.6, 4.0, (0.8, 1.2, 1.0, 0.9))
    drop = Pen(0, 16).curve((4, 10), (11, 6), (12, -4)).curve((12, -16), (4, -26), (0, -45)).mirrored()
    far = own.inside(drop)
    own.plate(far, 3.6, 7.0, 3.2, "flat")
    own.groove(far - 2.8, 0.6, 0.9)
    stone = np.hypot(own.x, own.y + 3)
    own.bead(stone - 7.4, 1.2, 1.8)
    own.hole(6.2 - stone)
    own.dent(0.20, 2.6, 92)
    own.soften(0.7)
    own.mesh(smith.gilded(52), wear=1.1)
    smith.render("shrine-foot", *FOOT, 400)
    glass.set_in("shrine-foot", FOOT, lambda x, y: glass.ellipse(x, y, (0, -3), (6.6, 6.6)), 4.6, 32, under=True)


PIECES = {"head": head, "foot": foot}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
