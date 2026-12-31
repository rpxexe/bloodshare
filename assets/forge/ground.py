"""The ground of a window, black marble with soft veins, the cracked stone of a dialog, and old
parchment for the light theme. All are grey: the theme gives them their colour."""

import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

import smith

WIDE, HIGH = 1200, 800


def octaves(seed, size, count=6, stretch=1.0, warp=None):
    out, weight = np.zeros((HIGH, WIDE)), 1.0
    for level in range(count):
        noise = np.random.default_rng(seed * 100 + level).normal(size=(HIGH, WIDE))
        noise = ndimage.gaussian_filter(noise, (size / stretch, size * stretch), mode="wrap")
        out += weight * noise / noise.std()
        weight, size = weight * 0.55, max(size * 0.5, 0.6)
    if warp is not None:
        rows, columns = np.mgrid[0:HIGH, 0:WIDE].astype(float)
        out = ndimage.map_coordinates(out, (rows + warp[0], columns + warp[1]), order=1,
                                      mode="wrap")
    return out / out.std()


def turned(field, degrees):
    """Runs a field across the picture at an angle."""
    more = np.tile(field, (2, 2))
    more = ndimage.rotate(more, degrees, reshape=False, order=1, mode="wrap")
    top, left = HIGH // 2, WIDE // 2
    return more[top:top + HIGH, left:left + WIDE]


def cracks(seed, count, long, heading, fork=0.05):
    """Fine lines that wander, break and fork, as stone does. They thin out towards their ends."""
    pick = np.random.default_rng(seed)
    twice = Image.new("L", (WIDE * 2, HIGH * 2))
    draw = ImageDraw.Draw(twice)
    ways = [(pick.uniform(0, WIDE * 2), pick.uniform(0, HIGH * 2),
             math.radians(heading + pick.normal(0, 16)), long * pick.uniform(0.6, 1.3), 1.0)
            for _ in range(count)]
    while ways:
        x, y, turn, far, strong = ways.pop()
        aim, gone = turn, 0.0
        while gone < far:
            step = pick.uniform(5, 20)
            # It jumps from grain to grain, and always comes back to where it was going.
            aim += (turn - aim) * 0.35 + pick.normal(0, 0.42)
            to = (x + math.cos(aim) * step, y + math.sin(aim) * step)
            left = strong * (1 - gone / far) ** 0.6
            draw.line([(x, y), to], fill=round(255 * min(left, 1)), width=2 if left > 0.75 else 1)
            (x, y), gone = to, gone + step
            if pick.random() < fork and strong > 0.35:
                side = pick.choice((-1, 1)) * pick.uniform(0.5, 1.1)
                ways.append((x, y, aim + side, (far - gone) * pick.uniform(0.3, 0.7), left * 0.75))
    own = np.asarray(twice.resize((WIDE, HIGH), Image.BOX), float) / 255
    return own * np.clip(0.75 + 0.35 * octaves(seed + 20, 60, 3), 0.1, 1.2)


def marble():
    warp = [34 * octaves(3, 60, 5), 44 * octaves(4, 70, 5)]
    clouds = turned(octaves(7, 40, 7, 2.6, warp), 34)
    dark = cracks(11, 16, 900, 38) + 0.6 * cracks(12, 22, 380, 62)
    light = cracks(15, 7, 1100, 34, 0.03) + 0.5 * cracks(16, 10, 300, 20)
    rows, columns = np.mgrid[0:HIGH, 0:WIDE]
    x, y = columns / WIDE - 0.42, rows / HIGH - 0.42
    pool = np.exp(-(x * x * 5.0 + y * y * 6.0))
    own = 0.215 + 0.016 * clouds + 0.011 * octaves(9, 1.2, 2)
    own = own - 0.13 * dark + 0.085 * light + 0.05 * ndimage.gaussian_filter(light, 3)
    side = np.maximum(np.abs(columns / WIDE - 0.5), np.abs(rows / HIGH - 0.5)) * 2
    return np.clip(own * (0.52 + 0.60 * pool) * (1 - 0.42 * side**4), 0, 1)


def cracked():
    """The ground of a dialog: dark stone that something red shines through. Quiet in the middle,
    where words are read."""
    warp = [40 * octaves(53, 60, 5), 40 * octaves(54, 60, 5)]
    line = cracks(57, 9, 900, 70, 0.09) + 0.7 * cracks(58, 9, 700, 20, 0.08)
    glow = ndimage.gaussian_filter(line, 2.5) + 1.6 * ndimage.gaussian_filter(line, 14)
    rows, columns = np.mgrid[0:HIGH, 0:WIDE]
    side = np.maximum(np.abs(columns / WIDE - 0.5), np.abs(rows / HIGH - 0.5)) * 2
    corner = np.hypot(columns / WIDE - 0.5, rows / HIGH - 0.5) / math.sqrt(0.5)
    quiet = np.clip((corner - 0.45) / 0.45, 0, 1) ** 1.3
    own = 0.14 + 0.022 * octaves(55, 40, 6, 1.0, warp) + 0.009 * octaves(56, 1.6, 3)
    own = own + quiet * (0.30 * line + 0.45 * glow)
    return np.clip(own * (1 - 0.60 * side**3), 0, 1)


def parchment():
    warp = [40 * octaves(33, 60, 4), 40 * octaves(34, 60, 4)]
    own = 0.80 + 0.045 * octaves(35, 120, 6, 1.0, warp) + 0.016 * octaves(36, 3, 3, 2.2)
    rows, columns = np.mgrid[0:HIGH, 0:WIDE]
    side = np.minimum(np.minimum(columns, WIDE - columns), np.minimum(rows, HIGH - rows))
    burnt = np.clip((side + 26 * octaves(37, 40, 5)) / 130, 0, 1)
    return np.clip(own * (0.62 + 0.38 * burnt ** 0.7), 0, 1)


if __name__ == "__main__":
    for name, make in (("ground-marble", marble), ("ground-cracked", cracked),
                        ("ground-parchment", parchment)):
        if sys.argv[1:] and name not in sys.argv[1:]:
            continue
        own = make()
        # Less than a step of brightness between neighbours needs a little noise, or bands show.
        own = own * 255 + np.random.default_rng(1).uniform(-0.5, 0.5, own.shape)
        picture = Image.fromarray(np.clip(own + 0.5, 0, 255).astype(np.uint8), "L")
        picture.save(os.path.join(smith.OUT, name + ".png"), optimize=True)
