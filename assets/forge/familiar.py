"""The metal of the small window: the setting of the orb, a horn that sweeps over it with slots for
its ticks, a curved plate with three round beds for buttons, and a small ring for a number.

There is no ground behind it but the desktop, so it brings its own shadow."""

import math
import os

import numpy as np
from PIL import Image
from scipy import ndimage

import smith
from smith import Relief, leaf

ROOM = (0, 0, 240, 168)
# The middle of the orb. All other parts stand around it, at a distance and an angle in degrees
# from the right.
ORB = (78.0, 71.0)
# The ticks: how many, where they begin and end, and how far out they are.
TICKS, FROM, UNTIL, NEAR, FAR = 40, 114.0, 6.0, 75.0, 83.5
BEDS = [(122.0, angle) for angle in (33.0, 14.0, -5.0)]
COUNT, SMALL = (108.0, -25.5), 16.0


def at(far, angle):
    turn = math.radians(angle)
    return ORB[0] + far * math.cos(turn), ORB[1] + far * math.sin(turn)


def plate(own):
    """Between two arcs. Its outer edge is drawn in between the beds, like the edge of a wing."""
    outer = []
    for angle in np.linspace(42, -19, 121):
        near = min(abs(angle - bed) for _, bed in BEDS)
        bay = max(0.0, 1 - ((9.5 - near) / 5) ** 2) if near < 14.5 else 0.0
        outer.append(at(141.5 - 4.5 * bay, angle))
    far = own.inside([at(88, angle) for angle in np.linspace(45, -22, 60)] + outer[::-1])
    own.plate(far, 2.6, 5.0, 1.6)
    own.groove(far - 3.4, 0.6, 0.9)
    for start, end, bow, wide in ((at(126, 40), at(158, 36), 3, 12), (at(104, 42), at(121, 53), -3, 11),
                                  (at(130, 23.5), at(159, 24), 1.5, 13), (at(130, 4.5), at(160, 3), 1.5, 13),
                                  (at(126, -15), at(154, -19), 3, 13)):
        own.plate(own.inside(leaf(start, end, bow, wide)), 3.0, 5.0, 1.8, "flat")
    for bed in BEDS:
        x, y = at(*bed)
        far = np.hypot(own.x - x, own.y - y)
        own.sink(17.6 - far, 1.6, 1.6)
        own.bead(far - 18.4, 1.3, 2.2)


def horn(own):
    """Thick where it leaves the plate, and it ends in a point over the left shoulder of the orb."""
    share = np.linspace(0, 1, 70)
    angle = np.linspace(-24, 152, 70)
    thin = 1 - np.clip((1 - share) / 0.30, 0, 1) ** 0.7 * np.clip(share / 0.12, 0, 1) ** 0.6
    curl = 7 * share**7
    inner = [at(71 + 9 * less + out, a) for less, a, out in zip(thin, angle, curl)]
    outer = [at(89 - 9 * less + out, a) for less, a, out in zip(thin, angle, curl)]
    far = own.inside(inner + outer[::-1])
    round_ = 3.0 + 6.0 * np.sqrt(1 - (1 - np.clip(far / 5, 0, 1)) ** 2)
    own.high = np.where(far > 0, np.maximum(own.high, round_), own.high)
    # Rings are cut into it near its point.
    turn = np.degrees(np.arctan2(own.y - ORB[1], own.x - ORB[0]))
    ring = np.abs((turn / 3.4) % 1 - 0.5)
    own.high = np.where((far > 0.6) & (turn > 119), own.high - 1.1 * np.clip((ring - 0.30) / 0.1, 0, 1), own.high)
    middle = np.hypot(own.x - ORB[0], own.y - ORB[1])
    step = (FROM - UNTIL) / TICKS
    across = np.abs(((FROM - turn) / step) % 1 - 0.5) * math.radians(step) * middle
    there = (turn < FROM) & (turn > UNTIL)
    slot = np.minimum(1.05 - across, np.minimum(middle - NEAR, FAR - middle))
    own.hole(np.where(there, slot, -1))
    for edge in (NEAR - 1.8, FAR + 1.8):
        own.bead(np.where(there, middle - edge, 9), 0.8, 1.0)


def setting(own):
    """The ring around the orb, with fangs that reach over the glass and thorns that point away."""
    middle = np.hypot(own.x - ORB[0], own.y - ORB[1])
    turn = np.arctan2(own.y - ORB[1], own.x - ORB[0])
    for angle, long, wide in ((180, 15, 13), (202, 17, 14), (224, 22, 16), (246, 17, 14), (268, 13, 13),
                              (290, 15, 14), (314, 15, 13)):
        x, y = at(63 + long, angle + 4)
        own.plate(own.inside(leaf(at(60, angle), (max(x, 2.0), max(y, 2.0)), 1.6, wide)), 3.4, 6.0, 1.8, "flat")
    band = np.interp(middle, [55.0, 55.6, 57.2, 58.8, 59.8, 64.0, 65.0, 66.6, 68.0],
                     [2.0, 7.0, 9.4, 7.6, 5.4, 5.4, 7.4, 8.4, 2.0])
    marks = np.abs((turn / math.tau * 60) % 1 - 0.5)
    band = band - 1.5 * ((marks > 0.40) & (np.abs(middle - 62) < 1.6))
    own.high = np.where((middle > 55) & (middle < 68), np.maximum(band, own.high), own.high)
    own.hole(55.0 - middle)
    for angle, long in ((62, 12), (118, 12), (90, 8), (205, 9), (335, 9), (270, 7)):
        own.plate(own.inside(leaf(at(60, angle), at(56 - long, angle + 2), 1.0, 8.0)), 3.6, 5.6, 4.4)


def count(own):
    x, y = at(*COUNT)
    far = np.hypot(own.x - x, own.y - y)
    own.plate(own.inside(leaf(at(98, -26.5), at(133, -31), 0, 16)), 4.0, 5.0, 1.6, "flat")
    own.plate(np.where(far > SMALL, 22.4 - far, -1), 2.4, 7.0, 2.4)
    own.bead(far - 18.0, 1.4, 2.0)
    own.hole(SMALL - far)


def shadow(path):
    """What it throws on whatever it stands on."""
    own = Image.open(path).convert("RGBA")
    solid = np.asarray(own.getchannel("A")).astype(float) / 255
    points = own.width / (ROOM[2] - ROOM[0])
    soft = ndimage.gaussian_filter(solid, 2.4 * points)
    soft = ndimage.shift(soft, (1.6 * points, 0.6 * points))
    # It is gone before the border, or it would end in a straight line there.
    down, across = np.indices(solid.shape)
    border = np.minimum.reduce([down, across, solid.shape[0] - 1 - down, solid.shape[1] - 1 - across])
    soft *= np.clip(border / (6 * points), 0, 1)
    under = np.zeros((*solid.shape, 4), np.uint8)
    under[..., 3] = np.clip(soft * 0.62 * 255, 0, 255)
    under = Image.fromarray(under, "RGBA")
    under.alpha_composite(own)
    under.save(path, optimize=True)


if __name__ == "__main__":
    smith.scene()
    whole = Relief(*ROOM, 6)
    plate(whole)
    count(whole)
    horn(whole)
    setting(whole)
    whole.dent(0.16, 2.4, 95)
    whole.soften(0.6)
    whole.mesh(smith.gilded(61), wear=1.3)
    smith.render("familiar", *ROOM, 480)
    shadow(os.path.join(smith.OUT, "familiar.png"))
