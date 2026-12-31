"""The setting of the orb: a cast ring with marks cut into it, held by two folded wings and by
fangs that press on the glass, and the light on that glass. The glass has a radius of 60."""

import math
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

import smith
from smith import Pen, Relief, leaf, moved, polar

GLASS = 60
HALF = 96


def setting(small=False):
    """With `small` it is the one for a small place: fewer marks, a stronger ring and fangs."""
    own = Relief(-HALF, -HALF, HALF, HALF, 5)
    much = 1.55 if small else 1.0
    wings(own)
    crown(own)
    far = np.hypot(own.x, own.y)
    angle = np.arctan2(own.y, own.x)
    # The ring: a bead at the glass, a band with marks, and a rope around it.
    band = np.interp(far, [59.0, 59.6, 61.0, 62.6, 63.4, 64.2, 69.2, 70.0, 70.8],
                     [2.0, 6.0, 8.2, 7.0, 4.6, 4.9, 5.4, 4.6, 2.0])
    there = (far > 59.0) & (far < 70.8)
    marks = np.abs((angle / math.tau * 60 + 0.5) % 1 - 0.5) * math.tau * 66.5 / 60
    fifth = np.abs((angle / math.tau * 12 + 0.5) % 1 - 0.5) * math.tau * 66.5 / 12
    cut = np.clip(1 - marks / 0.55, 0, 1) * (np.abs(far - 67.4) < 1.5) * (0 if small else 1)
    long = np.clip(1 - fifth / (0.85 * much**2), 0, 1) * (np.abs(far - 66.6) < 2.5)
    band = band - 1.5 * much * np.maximum(cut, long)
    across = (far - 73.0) / (3.0 * much)
    strand = np.abs(np.sin(angle * (18 if small else 36) + across * 1.2))
    rope = 3.2 + 4.0 * np.sqrt(np.clip(1 - across**2, 0, 1)) * (0.6 + 0.4 * strand**0.5)
    # What lies under the ring makes room for it.
    own.high = np.where(there, band, own.high)
    own.high = np.where(np.abs(across) < 1, np.maximum(rope, 0), own.high)
    own.hole(59.0 - far)
    fangs(own, much)
    own.dent(0.22, 2.4, 9)
    own.soften(0.7)
    own.mesh(smith.gilded(3), wear=1.1)
    # The stone of the crown.
    smith.stone((0, 82.5, 7.0), 4.6, smith.gem(), 8, 0.6, 0.5, 1.3, 0.196)
    if small:
        smith.render("orb-setting-small", -HALF, -HALF, HALF, HALF, 220)
    else:
        smith.render("orb-setting", -HALF, -HALF, HALF, HALF, 600)


def wings(own):
    """Two wings folded up around the ball from below. Their skin goes under the ring."""
    edge = (Pen(5, -88)
            .curve((26, -90), (52, -84), (71, -70))
            .curve((80, -62), (84, -66), (93, -75))
            .curve((90, -62), (87.6, -57), (87.4, -50))
            .curve((95, -30), (97, 0), (89, 37))
            .curve((86.4, 28), (83, 25), (79, 24))
            .curve((80, 14), (77, 8), (72, 5)).line((60, 0), (0, -60)).points)
    wrist = (84, -56)
    bones = [
        (Pen(6, -86).curve((30, -87), (58, -80), (76, -66)).line(wrist).points, 3.4, (0.8, 1, 1.15)),
        (Pen(*wrist).curve((93, -32), (95, 2), (89, 36)).points, 2.5, (1.2, 0.9, 0.25)),
        (Pen(*wrist).curve((86, -34), (84, -6), (79, 23.5)).points, 2.0, (1.2, 0.9, 0.4)),
        (Pen(*wrist).curve((80, -40), (75, -22), (71, 4)).points, 1.9, (1.2, 0.9, 0.6)),
        (Pen(*wrist).curve((74, -52), (64, -46), (56, -36)).points, 1.8, (1.2, 0.8, 0.7)),
        (Pen(62, -76).curve((52, -70), (44, -64), (38, -54)).points, 1.8, (1.2, 0.8, 0.7)),
        (Pen(34, -84).curve((28, -78), (24, -72), (20, -62)).points, 1.8, (1.2, 0.8, 0.7)),
        (Pen(*wrist).curve((87, -63), (90, -69), (93, -75)).points, 3.0, (1.1, 0.7, 0.05)),
    ]
    for flip in (False, True):
        far = own.inside(moved(edge, (0, 0), flip=flip))
        skin = np.where(far > 0, 1.6 + 1.3 * np.clip(far / 4, 0, 1), -1.0)
        own.high = np.maximum(own.high, skin)
        for path, thick, taper in bones:
            own.rope(moved(path, (0, 0), flip=flip), thick, thick * 1.35, 2.2, taper)
    # A leaf folded over the place where both begin, and the thorn below it.
    for start, end, bow, wide in (((0, -74), (30, -86), -5, 11), ((0, -74), (-30, -86), 5, 11),
                                  ((0, -72), (15, -94), -3.5, 9), ((0, -72), (-15, -94), 3.5, 9),
                                  ((0, -70), (0, -95.5), 0, 11)):
        far = own.inside(leaf(start, end, bow, wide))
        there = far > 0
        rise = 3.0 + 5.0 * np.clip(far / (wide * 0.42), 0, 1)
        own.high = np.where(there, np.maximum(rise, own.high), own.high)
        own.add(-1.2 * np.where(there, 0, np.clip(1 + far / 1.3, 0, 1)))


def crown(own):
    """A pointed setting at the top, with a leaf at each side."""
    for flip in (1, -1):
        for start, end, bow, wide in (((6 * flip, 74), (46 * flip, 72), 6.5 * flip, 10),
                                      ((4 * flip, 78), (27 * flip, 88), 4.0 * flip, 8)):
            far = own.inside(leaf(start, end, bow, wide))
            own.plate(far, wide * 0.42, 5.0, 2.0, "flat")
            middle = leaf(start, end, bow, 0.01)[:41]
            own.add(-0.8 * own.stroke(middle, 0.9, (0.4, 1, 0.2)))
    point = (Pen(0, 95.5).curve((1.5, 91), (4, 89.5), (8, 85.5)).curve((9.5, 80), (8, 74), (3.5, 71))
             .line((0, 69)).mirrored())
    far = own.inside(point)
    own.plate(far, 3.4, 6.4, 2.0, "flat")
    own.hole(1 - np.hypot(own.x / 4.0, (own.y - 82.5) / 5.4))


def fangs(own, much):
    """They grow out of the ring over the glass: two long ones above, short ones elsewhere."""
    for turn, long, wide in ((0.036, 15, 7.0), (0.25, 8, 5.4), (0.43, 9, 6.0)):
        for side in (1, -1):
            root = polar(turn * side, 64.0)[:2]
            end = polar((turn + 0.008) * side, GLASS - long * (0.5 + 0.5 * much))[:2]
            far = own.inside(leaf(root, end, 0.9 * side, wide * much))
            own.plate(far, wide * much * 0.46, 5.6, 3.4, "round")


def glass():
    """What lies on the glass: the shadow of the ring and the fangs, and the light of the room."""
    smith.ball((0, 0, 0), GLASS, smith.night_glass(), 1.0)
    smith.render("orb-light", -GLASS, -GLASS, GLASS, GLASS, 480)
    path = os.path.join(smith.OUT, "orb-light.png")
    own = np.asarray(Image.open(path).convert("RGBA")).astype(float)
    size = own.shape[0]
    rows, columns = np.mgrid[0:size, 0:size]
    x, y = (columns + 0.5) / size * 2 - 1, 1 - (rows + 0.5) / size * 2
    # The window, smaller and further out than a plain ball shows it. The rest of the room is only
    # a breath.
    bright = own[..., :3].max(2)
    pane = np.clip((0.225 - np.maximum(np.abs(x + 0.27), np.abs(y - 0.35))) / 0.02, 0, 1)
    pane = np.clip((bright - 40) / 180, 0, 1) * pane
    grow = 1.55
    middle = lambda place, old, new: ((place - new) * grow + old + 1) / 2 * size - 0.5
    pane = ndimage.map_coordinates(pane, [size - 1 - middle(y, 0.36, 0.52), middle(x, -0.28, -0.46)],
                                   order=1, mode="constant")
    far = np.hypot(x, y)
    glint = np.exp(-(((x - 0.44) / 0.10) ** 2 + ((y + 0.62) / 0.05) ** 2)) * 0.05
    light = np.clip(pane * 0.78 + glint, 0, 1)

    # The setting stands over the glass, and the light comes from the upper left.
    ring = Image.open(os.path.join(smith.OUT, "orb-setting.png")).getchannel("A")
    whole = round(size * HALF / GLASS)
    ring = np.asarray(ring.resize((whole, whole), Image.LANCZOS)).astype(float) / 255
    ring = np.where(np.hypot(*(np.mgrid[0:whole, 0:whole] + 0.5 - whole / 2)) > size / 2, 1.0, ring)
    edge = (whole - size) // 2
    shade = 0
    for step, soft, much in ((4, 5, 0.75), (10, 16, 0.55)):
        cast = ndimage.shift(ndimage.gaussian_filter(ring, soft), (step, step * 0.7), mode="nearest")
        shade = 1 - (1 - shade) * (1 - much * cast[edge:edge + size, edge:edge + size])
    solid = 1 - (1 - shade) * (1 - light)
    out = np.zeros((size, size, 4))
    out[..., :3] = (light / np.maximum(solid, 1e-6))[..., None] * (255, 250, 244)
    out[..., 3] = solid * np.clip((1 - far) * size / 2, 0, 1) * 255
    out[out[..., 3] < 1.5] = 0
    Image.fromarray((np.clip(out, 0, 255) + 0.5).astype(np.uint8), "RGBA").save(path, optimize=True)


PIECES = {"setting": setting, "setting-small": lambda: setting(True), "glass": glass}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
