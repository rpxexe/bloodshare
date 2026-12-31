"""The frame of the window: a beam along the top with a sunk red band for the title, a garnet at
each end of it and a low crest, corners, sides and a thin foot."""

import sys

import numpy as np

import glass
import smith
from smith import Pen, Relief, circle, leaf, moved

# From the middle of the beam, in points. The beam is 30 high.
BEAM = 15.0


def beam(relief):
    """A moulding along x: two beads with a hollow between them, and a flat bed."""
    y = np.abs(relief.y)
    profile = np.interp(y, [0, 7.4, 8.2, 9.6, 10.4, 11.2, 12.2, 13.4, 14.4, 15.0],
                        [1.6, 1.6, 1.0, 2.7, 3.1, 2.7, 1.6, 4.2, 4.5, 2.2])
    relief.high = np.where(y <= BEAM, np.broadcast_to(profile, relief.high.shape), relief.high)


def channel(relief, start, side):
    """The sunk channel along the beam. It begins at `start` with a point and runs to `side`."""
    far = np.minimum(5.6 - np.abs(relief.y), ((relief.x - start) * side - np.abs(relief.y)) * 0.7)
    relief.bead(far, 0.9, 1.0)
    relief.sink(far - 0.8, 1.2, 0.8)


def wing(size=1.0):
    """A bat's wing to the right: its outline and its bones."""
    outline = (Pen(0, -5).line((0, 5.5))
               .curve((3, 7.5), (6, 8.5), (9.5, 12.5))
               .line((11, 16.5), (12.6, 12.2))
               .curve((22, 13.6), (36, 9), (50, -3.5))
               .curve((44, -1.5), (40, -1.8), (36.5, -5))
               .curve((33, -1.6), (28, -1.6), (24.5, -5.6))
               .curve((21, -2.2), (16.5, -2.6), (13, -6.4))
               .curve((9, -3.4), (4, -3.6), (0, -5)).points)
    elbow = (11.2, 12)
    bones = [
        Pen(1, 3).curve((4, 5), (8, 8), elbow).points,
        Pen(*elbow).curve((22, 12.4), (36, 7.6), (49, -3)).points,
        Pen(*elbow).curve((20, 9.5), (31, 3), (36.4, -4.4)).points,
        Pen(*elbow).curve((16, 8), (22, 1), (24.6, -5)).points,
        Pen(*elbow).curve((12, 6), (13, 0), (13.1, -5.8)).points,
    ]
    grown = lambda points: [(x * size, y * size) for x, y in points]
    return grown(outline), [grown(bone) for bone in bones]


def crest():
    iron, red = smith.iron(), smith.enamel()
    body = Relief(-138, -24, 138, 28, 4)
    beam(body)
    for side in (1, -1):
        channel(body, side * 113, side)
    # The bed of the title: sunk, with a stepped border.
    bed = Pen(-68, 0).line((-62, 8.6), (62, 8.6), (68, 0), (62, -8.6), (-62, -8.6)).points
    far = body.inside(bed)
    body.plate(far + 4.6, 2.2, 5.0, 0.6)
    body.groove(far - -2.3, 0.6, 0.7)
    body.hole(far)
    body.dent(0.12, 3.0)
    body.mesh(iron)
    face = Relief(-72, -10, 72, 10, 4)
    face.plate(face.inside(bed) + 1.5, 7.0, 1.5)
    cracks = np.random.default_rng(5)
    for start in (-52, -20, 14, 44):
        x, y = start, 9.0 * (1 if cracks.random() > 0.5 else -1)
        path = [(x, y)]
        for _ in range(7):
            x += cracks.normal(1.0, 2.2)
            y += -np.sign(path[0][1]) * cracks.uniform(0.7, 2.0)
            path.append((x, y))
        face.add(-0.3 * face.stroke(path, 0.45, (1.0, 0.6, 0.0)))
    face.mesh(red, 0.1)

    for side in (1, -1):
        # A garnet in a setting that comes to four points.
        setting = Relief(-24, -24, 24, 24, 5)
        star = (Pen(0, 23).curve((1.2, 16), (3.5, 13), (10.5, 9.5))
                .curve((13, 6), (17, 2.5), (22, 0)).points)
        half = star + [(x, -y * 0.92) for x, y in reversed(star[:-1])]
        whole = half + [(-x * 0.8, y) for x, y in reversed(half)]
        whole = [(x * side, y) for x, y in whole]
        edge = setting.inside(whole)
        setting.plate(edge, 4.2, 6.6, shape="flat")
        setting.groove(edge - 2.6, 0.5, 0.9)
        middle = np.hypot(setting.x, setting.y)
        setting.high = np.where(middle < 10.6, np.maximum(setting.high, 6.2), setting.high)
        setting.bead(middle - 9.4, 1.5, 1.9)
        setting.hole(7.6 - middle)
        setting.dent(0.12, 2.0, 3)
        own = setting.mesh(iron, 1.2)
        own.location.x = 86 * side
        smith.ball((86 * side, 0, 1.2), 9.0, smith.plain("bed", (0.02, 0.001, 0.002), 0.3), 0.1)

    top = Relief(-56, 0, 56, 28, 6)
    outline, bones = wing()
    for flip in (False, True):
        own = moved(outline, (0, 11.5), flip=flip)
        far = top.inside(own)
        skin = np.where(far > 0, 2.4 + 1.6 * np.clip(far / 3.5, 0, 1), -1.0)
        top.high = np.maximum(top.high, skin)
        for bone in bones:
            path = moved(bone, (0, 11.5), flip=flip)
            top.rope(path, 1.0, 2.4, 3.2, (1.25, 0.9, 0.35))
    # Its body, and the stone it holds.
    trunk = (Pen(0, 23.4).curve((1.2, 21), (2.2, 20.4), (4.8, 25)).curve((5.4, 19), (6.6, 16), (6.0, 11.5))
             .curve((5.4, 6.5), (2.2, 4.6), (0, 1.4)).mirrored())
    far = top.inside(trunk)
    top.plate(far, 3.4, 4.6, 3.4)
    top.hole(top.inside(circle(3.3, (0, 11.6), stretch=1.35)))
    top.soften(0.8)
    top.mesh(iron, 2.8, wear=1.0, worn=1.15)

    foot = Relief(-20, -26, 20, -6, 6)
    drop = (Pen(0, -9.5).line((9, -9.5)).curve((12, -10.5), (13, -13), (17.5, -14))
            .curve((12, -15.8), (8, -15.2), (5.4, -16.4)).curve((3, -17.6), (1.4, -20), (0, -24)).mirrored())
    foot.plate(foot.inside(drop), 2.6, 4.4, 1.0, "flat")
    foot.mesh(iron, 1.2, wear=1.0)
    smith.render("frame-crest", -134, -24, 134, 28, 536, fade=(9, 0, 9, 0))
    glass.set_in("frame-crest", (-134, -24, 134, 28), lambda x, y: np.maximum(
        glass.ellipse(np.abs(x), y, (86, 0), (7.9, 7.9)),
        glass.ellipse(x, y, (0, 11.6), (3.4, 4.7))), 5.4, 8)


# The side is 10 points wide and stands 3 from the edge of the window.
SIDE = [(3, 1.0), (3.8, 3.2), (5, 3.8), (6.2, 2.6), (6.8, 1.3), (9.6, 1.3), (10.2, 2.4),
        (11.4, 3.4), (12.4, 2.8), (13, 1.0)]
# The foot is a thin one, 6 high.
FOOT = [(-3, 1.0), (-2.4, 2.4), (-1.2, 3.0), (-0.4, 1.6), (0.6, 1.4), (1.4, 2.6), (2.4, 2.8),
        (3, 1.0)]


def moulding(relief, across, profile):
    """Adds a moulding: `across` is the place of every point on its profile."""
    places, heights = zip(*profile)
    own = np.interp(across, places, heights)
    there = (across >= places[0]) & (across <= places[-1])
    relief.high = np.where(there, np.maximum(relief.high, own), relief.high)


def leaves(relief, own, high=5.0, base=1.5):
    """Blades that lie over each other, the last on top."""
    for index, (start, end, bow, wide) in enumerate(own):
        far = relief.inside(leaf(start, end, bow, wide))
        there = far > 0
        rise = base + index * 0.7 + (high - base) * np.clip(far / (wide * 0.42), 0, 1)
        # What lies under a blade is pressed down along its edge, so that the blade stands out.
        relief.high = np.where(there, np.maximum(rise, 0), relief.high)
        relief.add(-1.1 * np.where(there, 0, np.clip(1 + far / 1.3, 0, 1)))


def top_corner(side):
    iron = smith.iron()
    own = Relief(-2, -64, 76, 28, 4)
    y = np.where(own.x > 7, own.y, -99)
    own_beam = Relief(-2, -64, 76, 28, 4)
    beam(own_beam)
    channel(own_beam, -LONG, 1)
    own.high = np.where(y > -99, own_beam.high, own.high)
    moulding(own, np.where(own.y < 6, np.broadcast_to(own.x, own.high.shape), -99), SIDE)
    # A brace between beam and side.
    brace = Pen(8, -10).line((52, -13)).curve((34, -15.5), (16, -26), (12.6, -54)).line((8, -54)).points
    far = own.inside(brace)
    own.plate(far, 2.4, 3.4, 0.9)
    own.groove(far - 3.4, 0.6, 0.9)
    hub = (11.5, 0.5)
    leaves(own, [
        ((10, 4), (72, 11.5), 3.0, 9),
        ((12, -4), (66, -10), -2.6, 8),
        ((14, 0), (54, 1.0), 1.4, 9.5),
        ((7, -6), (5, -61), 1.2, 7),
        ((14, -8), (15, -44), 3.4, 6),
        ((14, 8), (30, 25), -4.0, 7),
        ((10, 6), (1.5, 25), -2.6, 8),
    ])
    middle = np.hypot(own.x - hub[0], own.y - hub[1])
    own.high = np.where(middle < 9.6, 6.4, own.high)
    own.bead(middle - 8.0, 1.7, 2.0)
    own.sink(6.2 - middle, 1.0, 3.0)
    own.high = np.where(middle < 5.2, 3.0 + 3.0 * np.sqrt(np.clip(1 - (middle / 5.2) ** 2, 0, 1)),
                        own.high)
    own.dent(0.15, 2.5, 9)
    own.soften(0.7)
    finish(own, iron, side)
    name = "left" if side > 0 else "right"
    smith.render(f"frame-top-{name}", *spread(0, 74, side), 28, 148,
                 fade=(0, 10, 12, 0) if side > 0 else (12, 10, 0, 0))


def finish(own, iron, side):
    if side < 0:
        own.high = own.high[:, ::-1].copy()
        own.x = -own.x[:, ::-1]
    own.mesh(iron)


def spread(near, far, side):
    """The left, the bottom and the right of a top corner."""
    return (near, -62, far) if side > 0 else (-far, -62, -near)


def bottom_corner(side):
    iron = smith.iron()
    own = Relief(-2, -8, 52, 44, 5)
    moulding(own, np.where(own.y > -1, np.broadcast_to(own.x, own.high.shape), -99), SIDE)
    moulding(own, np.where(own.x > 7, np.broadcast_to(own.y, own.high.shape), -99), FOOT)
    brace = Pen(8, 1).line((38, 1)).curve((24, 4), (15, 12), (12.6, 32)).line((8, 32)).points
    far = own.inside(brace)
    own.plate(far, 2.0, 3.0, 0.8)
    own.groove(far - 2.8, 0.5, 0.8)
    leaves(own, [
        ((8, 0), (50, 1.4), -2.2, 6.5),
        ((7, 4), (6, 41), 1.0, 6),
        ((13, 8), (34, 7), -3.4, 5),
        ((12, 4), (0.5, -6.5), 1.2, 6),
    ], 4.2)
    middle = np.hypot(own.x - 9.5, own.y - 4.5)
    own.high = np.where(middle < 6.4, 5.0, own.high)
    own.bead(middle - 5.2, 1.3, 1.6)
    own.sink(3.8 - middle, 1.0, 2.4)
    own.dent(0.12, 2.0, 4)
    own.soften(0.6)
    finish(own, iron, side)
    name = "left" if side > 0 else "right"
    left, right = (0, 50) if side > 0 else (-50, 0)
    smith.render(f"frame-bottom-{name}", left, -8, right, 42, 100,
                 fade=(0, 0, 10, 8) if side > 0 else (10, 0, 0, 8))


def plain_corner(side):
    """A corner without its leaves, for the end of the beam that carries the buttons of the
    window: beam and side meet in it, and a clasp holds them."""
    own = Relief(-2, -64, 42, 28, 4)
    whole = Relief(-2, -64, 42, 28, 4)
    beam(whole)
    channel(whole, -LONG, 1)
    own.high = np.where(own.x > 3, whole.high, own.high)
    moulding(own, np.where(own.y < -8, np.broadcast_to(own.x, own.high.shape), -99), SIDE)
    # The clasp around the corner.
    clasp = (Pen(1.6, 16.5).line((9, 16.5), (12, 12), (12, -12)).curve((13, -20), (13.6, -26), (8, -42))
             .curve((2.4, -26), (1.6, -20), (1.6, -12)).points)
    far = own.inside(clasp)
    own.plate(far, 2.2, 3.8, 2.2, "flat")
    own.groove(far - 2.6, 0.5, 0.8)
    own.dent(0.12, 2.4, 12)
    own.soften(0.6)
    finish(own, smith.iron(), side)
    name = "left" if side > 0 else "right"
    left, right = (0, 40) if side > 0 else (-40, 0)
    smith.render(f"frame-plain-{name}", left, -62, right, 28, 80,
                 fade=(0, 10, 10, 0) if side > 0 else (10, 10, 0, 0))


def plate():
    """A sunk plate of plain iron on the beam, under the buttons of the window. It is cut at its
    ends and stretches between them."""
    own = Relief(-52, -17, 52, 17, 8)
    straight_ = np.minimum(50 - np.abs(own.x), 14.4 - np.abs(own.y))
    far = np.minimum(straight_, (50 + 14.4 - 6 - np.abs(own.x) - np.abs(own.y)) / 2**0.5)
    own.plate(far, 1.4, 3.6, 2.0)
    own.hole(far - 2.0)
    own.dent(0.05, 2.4, 13)
    own.mesh(smith.iron(), wear=0.8, worn=0.7)
    bed = Relief(-52, -17, 52, 17, 6)
    bed.high = np.where(np.minimum(13.4 - np.abs(bed.y), 49 - np.abs(bed.x)) > 0, 0.8, -1.0)
    bed.mesh(smith.slate())
    smith.render("frame-plate", -50, -15, 50, 15, 200)


# The parts between are drawn this long, and laid beside their mirror image from there on.
LONG = 200


def straight(name):
    own = Relief(-LONG / 2 - 2, -18, LONG / 2 + 2, 18, 4)
    if name == "beam":
        beam(own)
        channel(own, -LONG, 1)
        own.dent(0.12, 3.0, 8)
        own.mesh(smith.iron())
        smith.render("frame-beam", -LONG / 2, -15, LONG / 2, 15, LONG * 2)
        return
    if name == "foot":
        moulding(own, np.broadcast_to(own.y, own.high.shape), FOOT)
        own.dent(0.15, 2.0, 6)
        own.mesh(smith.iron())
        smith.render("frame-foot", -LONG / 2, -3, LONG / 2, 3, LONG * 2)
        return
    own = Relief(0, -LONG / 2 - 2, 16, LONG / 2 + 2, 4)
    moulding(own, np.broadcast_to(own.x, own.high.shape), SIDE)
    own.dent(0.15, 2.5, 7)
    side = 1 if name == "side-left" else -1
    finish(own, smith.iron(), side)
    left, right = (3, 13) if side > 0 else (-13, -3)
    smith.render("frame-" + name, left, -LONG / 2, right, LONG / 2, 20)


PIECES = {
    "crest": crest,
    "plain-left": lambda: plain_corner(1),
    "plain-right": lambda: plain_corner(-1),
    "plate": plate,
    "top-left": lambda: top_corner(1),
    "top-right": lambda: top_corner(-1),
    "bottom-left": lambda: bottom_corner(1),
    "bottom-right": lambda: bottom_corner(-1),
    **{name: (lambda name=name: straight(name)) for name in ("beam", "foot", "side-left",
                                                             "side-right")},
}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
