"""The rose window: tracery of grown metal, and the panes in it as cut stones. The panes are drawn
without a colour, as shade and light that lie over whatever colour a pane has at the moment.

Its radius is 150. The eye in the middle is open: a number stands there."""

import math
import os
import sys

import numpy as np

import glass
import smith
from smith import Relief, leaf, polar

FAR = 150
LANCETS, ROUNDS = 24, 12
EYE = 46


def turned(points, turn):
    cos, sin = math.cos(turn * math.tau), math.sin(turn * math.tau)
    return [(x * cos + y * sin, y * cos - x * sin) for x, y in points]


def lancet(turn):
    """A long pane that comes to a point at the rim, with a cusp at each shoulder."""
    up = np.concatenate([np.linspace(80, 108, 30), np.linspace(108, 130.5, 40)[1:]])
    wide = math.pi / LANCETS * up - 1.7
    head = np.clip((up - 108) / 22.5, 0, 1)
    wide = wide * (1 - head**1.7)
    wide -= 2.6 * np.exp(-(((up - 109.5) / 1.5) ** 2))
    foot = np.clip((up - 80) / 4.5, 0, 1)
    wide *= np.sqrt(1 - (1 - foot) ** 2)
    side = list(zip(wide, up))
    return turned(side + [(-half, far) for half, far in reversed(side)], turn)


def disc(far, turn, radius, cusps=0):
    points = []
    for step in range(120):
        angle = step / 120 * math.tau
        own = radius - (1.9 * abs(math.cos(angle * cusps / 2)) ** 14 if cusps else 0)
        points.append((math.sin(angle) * own, far + math.cos(angle) * own))
    return turned(points, turn)


def panes(own):
    """How far every place is inside a pane, and less than 0 in the metal between them."""
    shapes = [lancet((index + 0.5) / LANCETS) for index in range(LANCETS)]
    shapes += [disc(127.0, index / LANCETS, 3.6) for index in range(LANCETS)]
    shapes += [disc(63.4, (index + 0.5) / ROUNDS, 13.2, 4) for index in range(ROUNDS)]
    shapes += [disc(73.6, index / ROUNDS, 3.0) for index in range(ROUNDS)]
    return own.inside(*shapes)


def tracery():
    own = Relief(-172, -172, 172, 172, 5)
    inside = panes(own)
    far = np.hypot(own.x, own.y)
    angle = np.arctan2(own.x, own.y) / math.tau
    # The metal rises from every pane to a ridge.
    ridge = np.clip(-inside / 2.4, 0, 1)
    bars = 2.0 + 4.6 * np.sqrt(1 - (1 - ridge) ** 2)
    there = (inside <= 0) & (far > EYE) & (far < 134)
    # Thorns grow out of the rim, long ones and short ones in turn.
    for long, wide, places in ((168, 9.0, range(0, 24, 6)), (153, 5.4, range(1, 24, 2)),
                               (160, 7.0, [2, 4, 8, 10, 14, 16, 20, 22])):
        thorns = [leaf(polar(index / 24, 138)[:2], polar(index / 24 + 0.004, long)[:2], 0.8, wide)
                  for index in places]
        own.plate(own.inside(*thorns), wide * 0.46, 5.5, 1.5, "flat")
    own.high = np.where(there, bars, own.high)
    # The rim: two mouldings with a rope between them.
    rim = np.interp(far, [131.5, 132.4, 134.0, 135.4, 136.2, 143.6, 144.2, 145.4, 146.8, 148.0],
                    [2.0, 6.4, 8.0, 6.6, 3.2, 3.2, 5.6, 7.0, 5.6, 2.0])
    own.high = np.where((far > 131.5) & (far < 148), rim, own.high)
    across = (far - 139.9) / 3.5
    strand = np.abs(np.sin(angle * math.pi * 84 + across * 1.2))
    rope = 3.0 + 4.0 * np.sqrt(np.clip(1 - across**2, 0, 1)) * (0.6 + 0.4 * strand**0.5)
    own.high = np.where(np.abs(across) < 1, np.maximum(own.high, rope), own.high)
    # The ring around the eye.
    eye = np.interp(far, [EYE, 46.8, 48.2, 49.6, 50.2], [2.0, 6.6, 8.0, 6.6, 3.0])
    own.high = np.where((far > EYE) & (far < 50.2), np.maximum(own.high, eye), own.high)
    own.hole(EYE - far)
    # A stud where the long panes begin.
    for index in range(LANCETS):
        x, y = polar(index / LANCETS, 82.5)[:2]
        near = np.hypot(own.x - x, own.y - y)
        dome = 5.0 + 3.6 * np.sqrt(np.clip(1 - (near / 2.9) ** 2, 0, 1))
        own.high = np.where(near < 2.9, np.maximum(own.high, dome), own.high)
    own.dent(0.22, 2.4, 11)
    own.soften(0.6)
    own.mesh(smith.gilded(5), wear=1.1)
    smith.render("rose-tracery", -170, -170, 170, 170, 820)


def stones():
    """The glass in every pane, and the light behind it, which is strongest at the middle."""
    size, fine = 720, 2
    count = size * fine
    own = Relief(-FAR, -FAR, FAR, FAR, count / (2 * FAR))
    inside = panes(own)[:count, :count][::-1]
    far = np.hypot(own.x, own.y)[:count, :count][::-1]
    picture = glass.stone(inside, own.fine, 7.0, 6, 0.8)
    behind = np.interp(far, [48, 70, 100, 131], [1.0, 1.0, 0.86, 0.66])
    behind = np.where(inside > -0.2, behind, 1.0)
    picture[..., 3] = 255 - (255 - picture[..., 3]) * behind
    glass.smaller(picture, fine).save(os.path.join(smith.OUT, "rose-stones.png"), optimize=True)


PIECES = {"tracery": tracery, "stones": stones}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
