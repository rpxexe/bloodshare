"""What lies on the page and over it: the panel beside a list, the heavy frame of a dialog with
its glass, and the plates of the tabs at its side."""

import sys

import numpy as np

import glass
import smith
from smith import Pen, Relief, circle, leaf

WIDE = 200


def stand(wide, high, fine=8, more=2):
    return Relief(-wide / 2 - more, -high / 2 - more, wide / 2 + more, high / 2 + more, fine)


def draw(name, wide, high, fade=(0, 0, 0, 0)):
    smith.render(name, -wide / 2, -high / 2, wide / 2, high / 2, round(wide * 2), fade=fade)


def profiled(own, far, places, heights):
    """A moulding that runs around: `far` is how deep inside the frame every place is."""
    there = (far >= places[0]) & (far <= places[-1])
    high = np.interp(far, places, heights)
    own.high = np.where(there, np.maximum(own.high, high), own.high)


def side():
    """The thin frame of a panel. Its upper corners run out into points."""
    own = stand(WIDE, WIDE)
    x, y = np.abs(own.x), np.abs(own.y)
    # It stands ten points inside its picture, so that the points have room.
    far = np.minimum(90 - x, 90 - y)
    profiled(own, far, [0, 0.9, 1.8, 2.7, 4.2, 4.9, 5.6], [0.8, 2.8, 2.6, 1.1, 1.1, 2.0, 0.6])
    for right in (1, -1):
        put = lambda points: [(px * right, py) for px, py in points]
        up = [((74, 85), (99, 97), -2.0, 7.0), ((85, 72), (96, 92), 1.6, 6.4),
              ((88, 87), (58, 93.6), 1.8, 5.0), ((87, 87), (92.6, 58), -1.6, 5.0),
              ((80, 80), (66, 84.6), 1.2, 3.6), ((80, 80), (84.6, 66), -1.2, 3.6)]
        down = [((88, -87), (62, -91.6), -1.4, 4.4), ((87, -87), (91.6, -62), 1.4, 4.4),
                ((84, -84), (95, -95), 0.0, 5.0)]
        for start, end, bow, thick in up + down:
            own.plate(own.inside(put(leaf(start, end, bow, thick))), 1.7, 3.6, 1.6, "flat")
        own.plate(own.inside(put(circle(3.4, (86, 86)))), 2.0, 4.0, 3.0)
    own.dent(0.12, 2.0, 41)
    own.mesh(smith.gilded(20), wear=0.9, worn=0.7)
    draw("panel-side", WIDE, WIDE)


def crest():
    """The small crest in the middle of a panel's upper edge: three thorns and two wings."""
    own = Relief(-42, -12, 42, 26, 10)
    for right in (1, -1):
        for start, end, bow, thick in (((10, 0), (39, -1.4), 1.0, 4.6), ((8, 1), (28, 8), -2.6, 6.0),
                                       ((6, 1), (15, 14), -2.4, 6.4), ((10, -2), (26, -7), 1.4, 3.8)):
            own.plate(own.inside([(px * right, py) for px, py in leaf(start, end, bow, thick)]),
                      2.0, 4.0, 1.6, "flat")
    own.plate(own.inside(leaf((0, -9), (0, 23), 0, 8.4)), 2.4, 5.0, 2.6, "flat")
    own.hole(1 - np.hypot(own.x / 2.6, (own.y - 3) / 4.6))
    own.dent(0.10, 2.0, 42)
    own.mesh(smith.gilded(21), wear=0.9)
    smith.render("panel-crest", -40, -11, 40, 25, 160)
    glass.set_in("panel-crest", (-40, -11, 40, 25), lambda x, y: glass.ellipse(x, y, (0, 3), (2.8, 4.8)), 2.4, 3)


def dialog():
    """The heavy frame of a dialog: a broad outer step, a hollow, and a sharp inner lip."""
    own = stand(WIDE, WIDE)
    x, y = np.abs(own.x), np.abs(own.y)
    far = np.minimum(94 - x, 94 - y)
    profiled(own, far, [0, 1.0, 2.6, 3.4, 5.0, 7.6, 8.6, 9.6, 11.2, 12.4, 13.4, 14.4],
             [1.6, 4.6, 5.2, 4.0, 2.6, 2.4, 3.0, 4.6, 4.8, 3.0, 2.0, 0.4])
    for right in (1, -1):
        for up in (1, -1):
            put = lambda points: [(px * right, py * up) for px, py in points]
            plate = Pen(97, 97).line((97, 72), (94, 69)).curve((90, 72), (88, 76), (84, 77)) \
                .line((84, 84), (77, 84)).curve((76, 88), (72, 90), (69, 94)).line((72, 97)).points
            far = own.inside(put(plate))
            own.plate(far, 1.7, 3.0, 4.0, "flat")
            own.groove(far - 2.5, 0.5, 0.9)
            for swap in (1, -1):
                turn = lambda points: put(points if swap > 0 else [(py, px) for px, py in points])
                curl = Pen(93, 76).curve((92, 84), (88, 88), (86, 87)).curve((84, 85), (86.6, 82.6), (88, 84)).points
                own.rope(turn(curl), 0.9, 2.0, 6.0, (0.5, 1.0, 0.9, 0.5))
    own.dent(0.18, 2.6, 43)
    own.soften(0.5)
    own.mesh(smith.iron(), wear=1.1)
    draw("dialog-frame", WIDE, WIDE)


def point():
    """The low point in the middle of a dialog's edge."""
    own = Relief(-42, -10, 42, 12, 10)
    shape = (Pen(-38, -6).line((-38, 2)).curve((-24, 2.6), (-12, 4), (0, 10))
             .curve((12, 4), (24, 2.6), (38, 2)).line((38, -6)).curve((20, -5.4), (8, -4), (0, -7.4))
             .curve((-8, -4), (-20, -5.4), (-38, -6)).points)
    far = own.inside(shape)
    own.plate(far, 2.2, 5.4, 2.0, "flat")
    own.groove(far - 2.6, 0.5, 0.8)
    own.dent(0.14, 2.4, 44)
    own.mesh(smith.iron(), wear=1.1)
    smith.render("dialog-point", -40, -9, 40, 11, 160, fade=(3, 0, 3, 0))


def leaded():
    """Red glass in black lead, as in an old window. It goes on beside its mirror image."""
    own = Relief(-122, -26, 122, 26, 6)
    leads = [Pen(-122, 12).curve((-90, 18), (-70, 4), (-44, 6)).curve((-20, 8), (0, 22), (20, 27)).points,
             Pen(-122, -10).curve((-96, -2), (-80, -16), (-60, -27)).points,
             Pen(-60, 5).curve((-50, -8), (-30, -14), (0, -12)).curve((40, -9), (70, -20), (84, -27)).points,
             Pen(-10, 14).curve((4, 2), (30, 0), (50, 6)).curve((80, 14), (100, 8), (122, 14)).points,
             Pen(46, 5).curve((60, -2), (80, -4), (122, -8)).points,
             Pen(24, -10).curve((26, -4), (22, 0), (14, 3)).points,
             Pen(-92, 13).curve((-90, 20), (-94, 24), (-96, 27)).points,
             Pen(84, 11).curve((88, 18), (86, 24), (90, 27)).points]
    for path in leads:
        own.rope(path, 1.15, 2.4, 1.0)
    for at, end in (((-70, 7.4), (-65, 13)), ((-28, -13.6), (-33, -19)), ((-34, 5.6), (-29, 0)),
                    ((66, 9.4), (62, 15)), ((84, -4), (90, -10))):
        own.plate(own.inside(leaf(at, end, 0.6, 2.2)), 1.0, 2.0, 1.2)
    own.mesh(smith.plain("lead", (0.012, 0.010, 0.010), 0.45, 0.6))
    pane = Relief(-122, -26, 122, 26, 4)
    pane.high = np.full(pane.high.shape, 0.4)
    pane.dent(0.30, 5.0, 45)
    pane.mesh(smith.enamel((0.060, 0.0045, 0.0035), 0.30, 0.25))
    smith.render("dialog-glass", -120, -24, 120, 24, 480)


def medal():
    """The crest of a large dialog: a garnet in a ring, between two folded wings."""
    own = Relief(-62, -30, 62, 34, 8)
    for right in (1, -1):
        for start, end, bow, thick in (((10, -4), (42, 24), 5.0, 13), ((12, -8), (56, 14), 5.4, 12),
                                       ((12, -12), (58, 0), 4.6, 10), ((10, -15), (48, -13), 3.4, 8),
                                       ((5, 14), (16, 31), -3.0, 8)):
            shape = [(px * right, py) for px, py in leaf(start, end, bow, thick)]
            far = own.inside(shape)
            own.high = np.where(far > 0, 1.0, own.high)
            own.plate(far, 3.0, 5.0, 2.0, "flat")
            own.stroke([(start[0] * right, start[1]), (end[0] * right, end[1])], 0.5)
    middle = np.hypot(own.x, own.y)
    own.high = np.where(middle < 21, np.maximum(own.high, 6.0), own.high)
    own.bead(middle - 18.6, 2.0, 2.6)
    own.bead(middle - 14.8, 0.9, 1.4)
    notch = np.abs((np.arctan2(own.y, own.x) / np.pi * 8) % 1 - 0.5)
    own.add(-0.9 * ((notch > 0.44) & (middle > 16.4) & (middle < 21)))
    own.hole(13.4 - middle)
    own.dent(0.14, 2.4, 46)
    own.mesh(smith.iron(), wear=1.1)
    smith.render("dialog-crest", -60, -26, 60, 32, 240)
    glass.set_in("dialog-crest", (-60, -26, 60, 32), lambda x, y: glass.ellipse(x, y, (0, 0), (13.8, 13.8)), 9.0, 11)


def tab():
    """A plate of iron at the side of a page. The chosen one is lit by the program."""
    wide, high = 120, 44
    own = stand(wide, high)
    x, y = own.x, np.abs(own.y)
    far = np.minimum(np.minimum(21 - y, 59 - np.abs(x)), (59 + 21 - 7 + x * -1 - y) / 2**0.5)
    far = np.minimum(far, (59 + 21 - 7 + x - y) / 2**0.5)
    own.plate(far, 1.4, 3.0, 1.4)
    own.hole(far - 2.2)
    own.dent(0.06, 2.4, 48)
    own.mesh(smith.gilded(22), wear=0.8, worn=0.5)
    bed = stand(wide, high, 6)
    bed.high = np.where(np.minimum(20 - np.abs(bed.y), 58 - np.abs(bed.x)) > 0, 0.6, -1.0)
    bed.mesh(smith.slate())
    draw("panel-tab", wide, high)


PIECES = {"side": side, "crest": crest, "dialog": dialog, "point": point, "glass": leaded,
          "medal": medal, "tab": tab}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
