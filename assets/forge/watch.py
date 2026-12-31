"""The watch that counts down: a round case of black iron with a crown and a ring, a dial of deep
red glass with fine marks, and the lid that hangs open under it. The program draws the hand."""

import math

import numpy as np

import glass
import smith
from smith import Relief, circle, leaf, polar

ROOM = (-54, -84, 54, 86)
# How far the glass reaches from the middle, and the case.
GLASS, CASE = 39.0, 50.0
# How the lid is turned about its hinge.
OPEN = math.radians(-71)


def black_iron(turn):
    return smith.metal("black iron", (0.026, 0.023, 0.024), (0.33, 0.28, 0.245), rough=0.30, spot=9.0, turn=turn)


def case():
    own = Relief(-54, -54, 54, 86, 8)
    far = np.hypot(own.x, own.y)
    # The neck, the crown with its notches, and the ring for the chain.
    neck = np.where((np.abs(own.x) < 5.5) & (own.y > 44) & (own.y < 58), 5.5 - np.abs(own.x), -1)
    own.plate(neck, 5.0, 5.0, 1.0)
    crown = np.minimum(9 - np.abs(own.x), 5 - np.abs(own.y - 60))
    own.plate(crown, 3.4, 7.0, 1.5)
    notch = np.abs((own.x / 2.2) % 1 - 0.5)
    own.high = np.where((crown > 0.6) & (notch > 0.36), own.high - 1.3, own.high)
    own.plate(own.inside(circle(3.6, (0, 67))), 3.0, 5.0, 2.0)
    ring = 2.1 - np.abs(np.hypot(own.x / 1.12, own.y - 71) - 11.2)
    behind = (own.y > 63) | (np.abs(own.x) > 7)
    own.plate(np.where(behind, ring, -1), 2.1, 4.2, 1.0)
    # The case: a round step, a hollow with a fine rope, and a sharp lip at the glass.
    body = np.interp(far, [38.4, 39.0, 40.2, 41.4, 42.4, 45.0, 46.0, 47.6, 49.2, 50.0],
                     [2.0, 6.4, 8.0, 7.2, 4.4, 4.0, 5.6, 7.0, 5.4, 1.4])
    own.high = np.where((far > 38.4) & (far < CASE), np.maximum(body, own.high * (far > 47)), own.high)
    turn = np.arctan2(own.x, own.y) / math.tau
    across = (far - 43.7) / 1.25
    own.add(1.7 * np.sqrt(np.clip(1 - across**2, 0, 1)) * (0.5 + 0.5 * np.abs(np.sin(turn * math.tau * 60 + across))))
    own.hole(38.4 - far)
    own.dent(0.10, 2.2, 61)
    own.soften(0.6)
    own.mesh(black_iron(31), wear=1.0, worn=0.7)
    marks()


def marks():
    """The marks of the dial stand on the glass."""
    own = Relief(-40, -40, 40, 40, 12)
    far = np.hypot(own.x, own.y)
    for index in range(60):
        hour = index % 5 == 0
        near, wide = (28.5, 2.0) if index % 15 == 0 else (30.5, 1.5) if hour else (33.4, 0.8)
        mark = leaf(polar(index / 60, 36.2)[:2], polar(index / 60, near)[:2], 0, wide)
        own.plate(own.inside(mark), wide / 2, 0.8, 0.5, "flat")
    own.plate(0.34 - np.abs(far - 36.4), 0.34, 0.5, 0.5)
    own.mesh(smith.plain("bone", (0.62, 0.50, 0.40), 0.5))


def lid():
    """It hangs from a hinge at the foot of the case and shows its inside."""
    own = Relief(-50, -50, 50, 50, 8)
    far = np.hypot(own.x, own.y)
    rim = np.interp(far, [41.0, 42.0, 43.6, 45.4, 47.6, 48.6], [0.6, 3.0, 4.6, 3.4, 5.0, 1.0])
    own.high = np.where((far > 41) & (far < 48.6), rim, own.high)
    own.dent(0.10, 2.2, 62)
    bed = Relief(-44, -44, 44, 44, 6)
    deep = np.hypot(bed.x, bed.y)
    bed.high = np.where(deep < 42.5, 0.6 + 1.4 * (deep / 42.5) ** 2, -1.0)
    bed.dent(0.24, 5.0, 63)
    parts = [own.mesh(black_iron(32), wear=1.0, worn=0.7),
             bed.mesh(smith.enamel((0.060, 0.0026, 0.0030), 0.34, 0.2))]
    for part in parts:
        part.rotation_euler.x = OPEN
        part.location = (0, -49 - 47 * math.cos(OPEN), 47 * math.sin(-OPEN))
    iron = smith.iron()
    for x in (-8, 0, 8):
        smith.wire([(x - 3.4, -51, 3), (x + 3.4, -51, 3)], [2.5, 2.5], iron, order=2)


def rays(color, x, y):
    """The glass is cut so that its light stands in rays about the middle."""
    turn = np.arctan2(y, x)
    much = 1 + 0.16 * np.sin(turn * 9 + 1.0) + 0.10 * np.sin(turn * 23) + 0.05 * np.sin(turn * 61)
    return np.clip(color * 0.62 * much[..., None], 0, 255)


if __name__ == "__main__":
    smith.scene()
    case()
    lid()
    smith.render("watch", *ROOM, 324)
    glass.set_in("watch", ROOM, lambda x, y: GLASS - np.hypot(x, y), 26.0, 14, under=True, change=rays, coarse=2.0)
