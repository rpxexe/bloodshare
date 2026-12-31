"""The small things of a page: buttons, fields, panels, switches, sliders and dividers.

What stretches is drawn once at a small size. The program cuts it at its corners, and repeats what
lies between them. So nothing between two corners may stand out."""

import math
import os
import sys

import numpy as np

import glass
import signs
import smith
from smith import Pen, Relief, leaf


def box(x, y, wide, high, cut):
    """How far every place is inside a box with cut corners."""
    x, y = np.abs(x), np.abs(y)
    straight = np.minimum(wide / 2 - x, high / 2 - y)
    return np.minimum(straight, (wide / 2 + high / 2 - cut - x - y) / math.sqrt(2))


def hexagon(x, y, wide, high, point):
    """The same with a point at its left and its right."""
    x, y = np.abs(x), np.abs(y)
    lean = math.hypot(point, high / 2)
    side = ((wide / 2 - x) * high / 2 - y * point) / lean
    return np.minimum(high / 2 - y, side)


def stand(wide, high, more=2, fine=10):
    return Relief(-wide / 2 - more, -high / 2 - more, wide / 2 + more, high / 2 + more, fine)


def room(wide, high):
    return -wide / 2, -high / 2, wide / 2, high / 2


def draw(name, wide, high):
    smith.render(name, *room(wide, high), round(wide * 2))


def mounts(own, wide, high, long, thick):
    """A small mount of metal on each corner."""
    for right in (1, -1):
        for up in (1, -1):
            x, y = wide / 2 * right, up * high / 2
            shape = [(x + 0.4 * right, y + 0.4 * up), (x - long * right, y + 0.2 * up),
                     (x - (long - 3.4) * right, y - thick * up),
                     (x - (thick + 1.8) * right, y - (thick + 1.8) * up),
                     (x - thick * right, y - (long - 3.4) * up), (x + 0.2 * right, y - long * up)]
            own.plate(own.inside(shape), 1.5, 2.6, 2.0, "flat")


def button():
    wide, high = 80, 34
    own = stand(wide, high)
    far = box(own.x, own.y, wide - 1, high - 1, 5)
    own.plate(far, 1.3, 2.6, 0.6)
    own.hole(far - 2.2)
    mounts(own, wide - 1, high - 1, 9.5, 2.6)
    own.dent(0.10, 2.0, 21)
    own.mesh(smith.iron(), wear=0.8, worn=0.8)
    face(own, box(own.x, own.y, wide - 3, high - 3, 5), 0.9)
    draw("kit-button", wide, high)


def face(like, far, high):
    """A slab of dark stone that lies in a rim."""
    own = Relief(like.left, like.bottom, like.left + like.columns / like.fine,
                 like.bottom + like.rows / like.fine, 6)
    x = np.linspace(0, like.columns - 1, own.columns).round().astype(int)
    y = np.linspace(0, like.rows - 1, own.rows).round().astype(int)
    own.high = np.where(far[np.ix_(y, x)] > 0, high, -1.0)
    own.mesh(smith.slate(), 0.25)


def well():
    """What is typed into: a sunk bed with a thin rim that is brightest below."""
    wide, high = 80, 34
    own = stand(wide, high)
    far = box(own.x, own.y, wide - 1, high - 1, 6)
    own.plate(far, 0.9, 1.7, 0.6)
    own.hole(far - 1.7)
    mounts(own, wide - 1, high - 1, 6.0, 1.9)
    own.dent(0.08, 2.0, 22)
    own.mesh(smith.iron(), wear=0.7, worn=0.6)
    bed = Relief(own.left, own.bottom, -own.left, -own.bottom, 4)
    bed.high = np.where(box(bed.x, bed.y, wide - 3, high - 3, 6) > 0, 0.0, -1.0)
    bed.mesh(smith.hole(), 0.02)
    draw("kit-well", wide, high)


def chosen():
    """The rim of what is chosen: thin silver with a barb at each corner."""
    wide, high = 100, 60
    own = stand(wide, high, 2)
    far = box(own.x, own.y, wide - 3, high - 3, 9)
    rim = np.sqrt(np.clip(1 - ((far - 0.9) / 0.95) ** 2, 0, 1))
    own.high = np.where(rim > 0, 1.0 + 1.8 * rim, own.high)
    inner = np.sqrt(np.clip(1 - ((far - 4.0) / 0.45) ** 2, 0, 1))
    own.high = np.where(inner > 0, np.maximum(own.high, 0.6 + 0.8 * inner), own.high)
    for right in (1, -1):
        for up in (1, -1):
            x, y = (wide / 2 - 4.9) * right, (high / 2 - 4.9) * up
            for start, end in (((x, y), (x + 4.4 * right, y + 4.4 * up)),
                               ((x, y), (x - 12 * right, y + 2.6 * up)),
                               ((x, y), (x + 2.6 * right, y - 12 * up))):
                own.plate(own.inside(leaf(start, end, 0.5 * right * up, 3.2)), 1.4, 2.4, 1.2, "flat")
    own.mesh(smith.silver(), wear=0.8)
    draw("kit-chosen", wide, high)


HOLDER = (140, 44)


def holder():
    """What holds every button with words: thin bars above and below, and a clasp at each end
    that runs out into a point and reaches inward along its corners."""
    wide, high = HOLDER
    own = stand(wide, high)
    x, y = np.abs(own.x), np.abs(own.y)
    end, top = 64.0, 19.0
    bars = np.minimum(np.abs(y - top + 1.1) * -1 + 1.5, end - x)
    own.plate(bars, 1.2, 2.6, 0.8)
    for side in (1, -1):
        clasp = (Pen(end - 24, top + 1.4).line((end - 21.5, top - 2.6), (end - 15, top - 2.8),
                                               (end - 11.6, top - 6.4), (end - 11.6, 0)).points)
        clasp += [(px, -py) for px, py in reversed(clasp)]
        clasp += (Pen(end - 24, -top - 1.4).line((end - 1, -top - 1.4)).curve((end + 0.6, -10), (end + 1.6, -5), (end + 5.6, 0))
                  .curve((end + 1.6, 5), (end + 0.6, 10), (end - 1, top + 1.4)).points)
        clasp = [(px * side, py) for px, py in clasp]
        far = own.inside(clasp)
        own.high = np.where(far > 0, -1.0, own.high)
        own.plate(far, 1.5, 3.4, 0.8, "flat")
        own.groove(far - 1.9, 0.45, 0.8)
        for up in (1, -1):
            curl = Pen(end - 18, top - 0.8).curve((end - 11, top - 0.8), (end - 3.6, top - 2), (end - 3.2, top - 9)) \
                .curve((end - 3.4, top - 12), (end - 7.6, top - 12), (end - 7.4, top - 8.6)).points
            own.rope([(px * side, py * up) for px, py in curl], 0.9, 2.0, 2.6, (0.4, 1.0, 0.9, 0.5))
        own.plate(own.inside([(px * side, py) for px, py in leaf((end - 6.4, 0), (end + 4, 0), 0, 5.4)]),
                  1.8, 2.2, 2.6, "flat")
    own.dent(0.12, 2.0, 23)
    own.mesh(smith.gilded(8), wear=0.9, worn=0.8)
    draw("kit-holder", wide, high)


def in_holder(x, y):
    return np.minimum(61 - np.abs(x), 17.6 - np.abs(y))


def field(name, stuff):
    """What lies in the holder: a slab with a cut edge."""
    wide, high = HOLDER
    bed = stand(wide, high, 2, 8)
    far = in_holder(bed.x, bed.y)
    bed.plate(far, 3.0, 1.7)
    bed.add(-0.45 * np.clip(1 - np.abs(far - 3.6) / 0.45, 0, 1))
    bed.dent(0.06, 5.0, 24)
    bed.mesh(stuff, 0.1)
    draw(name, wide, high)


def slot():
    """The slot a switch slides in."""
    wide, high = 56, 28
    own = stand(wide, high)
    far = hexagon(own.x, own.y, wide - 2, high - 4, 11)
    own.plate(far, 1.8, 3.4, 0.8)
    own.hole(far - 3.6)
    own.dent(0.10, 2.0, 26)
    own.mesh(smith.gilded(9), wear=0.9)
    draw("kit-slot", wide, high)
    glass.pane("kit-slot-lit", wide, high, lambda x, y: hexagon(x, y, wide - 8, high - 10, 9))


def knob(live):
    """What slides in it: a cut stud with a garnet, or with a blind stone."""
    own = stand(30, 30)
    far = 14.2 - (np.abs(own.x) + np.abs(own.y))
    far = far / math.sqrt(2)
    own.plate(far, 3.4, 5.4, 1.6, "flat")
    middle = np.hypot(own.x, own.y)
    own.high = np.where(middle < 6.6, np.maximum(own.high, 6.0), own.high)
    own.bead(middle - 5.7, 1.0, 1.4)
    own.hole(4.6 - middle)
    own.dent(0.10, 2.0, 27)
    own.mesh(smith.silver() if live else smith.gilded(10), wear=1.0)
    smith.ball((0, 0, 4.4), 5.0, smith.night_glass(), 0.6)
    if live:
        draw("kit-knob-on", 30, 30)
        glass.set_in("kit-knob-on", room(30, 30), lambda x, y: glass.ellipse(x, y, (0, 0), (4.8, 4.8)), 3.6, 4)
    else:
        draw("kit-knob", 30, 30)


def thumb():
    """The band that a slider is held by, and the finial at the ends of its rail."""
    own = stand(20, 30)
    shape = (Pen(0, 14).curve((1.2, 11.4), (3.4, 11.6), (5.6, 9.6)).line((5.6, 4.4), (7.8, 0))
             .line((5.6, -4.4), (5.6, -9.6)).curve((3.4, -11.6), (1.2, -11.4), (0, -14)).points)
    whole = shape + [(-px, py) for px, py in reversed(shape)]
    far = own.inside(whole)
    own.plate(far, 2.6, 5.0, 1.4)
    for y in (6.6, -6.6):
        own.add(-1.4 * np.clip(1 - np.abs(own.y - y) / 0.6, 0, 1) * (far > 0))
    own.hole(1 - np.hypot(own.x / 2.7, own.y / 4.2))
    own.dent(0.10, 2.0, 28)
    own.mesh(smith.gilded(11), wear=0.9)
    draw("kit-thumb", 20, 30)
    glass.set_in("kit-thumb", room(20, 30), lambda x, y: glass.ellipse(x, y, (0, 0), (3.0, 4.6)), 2.6, 3)

    smith.scene()
    end = stand(16, 18)
    for start, tip, bow, thick in (((5, 0), (-7.6, 0), 0, 6.4), ((4, 2.6), (-1.6, 8.2), -1.2, 4.0),
                                   ((4, -2.6), (-1.6, -8.2), 1.2, 4.0)):
        end.plate(end.inside(leaf(start, tip, bow, thick)), 1.8, 3.4, 1.0, "flat")
    cap = np.minimum(1.6 - np.abs(end.x - 5.4), 6.0 - np.abs(end.y))
    end.plate(cap, 1.2, 3.8, 1.2)
    end.mesh(smith.gilded(12), wear=0.8)
    draw("kit-end", 16, 18)


def check(live):
    own = stand(24, 24)
    far = box(own.x, own.y, 21, 21, 4)
    own.plate(far, 1.5, 3.0, 0.8)
    own.hole(far - 2.7)
    own.dent(0.08, 2.0, 29)
    own.mesh(smith.gilded(13), wear=0.8)
    bed = stand(24, 24)
    inside = box(bed.x, bed.y, 17, 17, 3)
    bed.plate(inside, 2.2, 1.4)
    bed.mesh(smith.hole(), 0.1)
    if live:
        draw("kit-check-on", 24, 24)
        glass.set_in("kit-check-on", room(24, 24), lambda x, y: box(x, y, 16, 16, 2.6), 5.0, 21)
    else:
        draw("kit-check", 24, 24)


def round_():
    """A dome of dark glass in a ring of bronze: a button with nothing but a sign."""
    own = stand(36, 36)
    middle = np.hypot(own.x, own.y)
    angle = np.arctan2(own.y, own.x)
    own.plate(17.0 - middle, 1.4, 3.0, 0.8)
    own.bead(middle - 15.4, 0.9, 0.8)
    own.add(-0.8 * np.clip(1 - np.abs(middle - 13.6) / 0.5, 0, 1))
    notch = np.abs((angle / math.tau * 4 + 0.5) % 1 - 0.5) * math.tau * 16 / 4
    own.high = np.where((notch < 1.7) & (middle < 17.6) & (middle > 12.6), 5.2, own.high)
    own.hole(12.4 - middle)
    own.dent(0.08, 2.0, 30)
    own.mesh(smith.gilded(14), wear=0.8)
    smith.ball((0, 0, 0), 12.8, smith.night_glass(), 0.30)
    draw("kit-round", 36, 36)


def day(live):
    """A stone with a letter on it, for a day of the week: a flat gem in a ring with four claws."""
    own = stand(40, 40)
    middle = np.hypot(own.x, own.y)
    own.plate(np.minimum(18.4 - middle, middle - 14.0), 1.6, 3.4, 0.8)
    claw = np.minimum(1.9 - np.minimum(np.abs(own.x), np.abs(own.y)),
                      np.minimum(19.4 - middle, middle - 12.6))
    own.plate(claw, 1.0, 1.4, 3.6)
    own.dent(0.10, 2.0, 32)
    own.mesh(smith.gilded(15), wear=0.8)
    bed = stand(40, 40)
    bed.plate(14.8 - np.hypot(bed.x, bed.y), 4.6, 2.6, 0.2, "flat")
    bed.mesh(smith.enamel((0.010, 0.0085, 0.0085), 0.22, 0.8))
    if live:
        draw("kit-day-on", 40, 40)
        glass.set_in("kit-day-on", room(40, 40), lambda x, y: glass.ellipse(x, y, (0, 0), (14.2, 14.2)), 9.0, 7)
    else:
        draw("kit-day", 40, 40)


def drop():
    """A drop of glass without its colour, which the program lays behind it."""
    side, fine = 34, 12
    x, y = glass.places(0, -24, 24, 0, side * fine / 8)
    grid = smith.Relief(0, -24, 24, 0, side * fine / 8)
    far = grid.inside([(px, -py) for px, py in signs.house()["Drop"].exterior.coords])
    far = far[:x.shape[0], :x.shape[1]][::-1]
    own = glass.stone(far, side * fine / 8, 5.5, 5, 0.9)
    glass.smaller(own, 6).save(os.path.join(smith.OUT, "kit-drop.png"), optimize=True)


def dividers():
    """The end of a divider, and the ornament in its middle. The line between them is drawn."""
    own = stand(34, 14)
    for start, end, bow, thick in (((-4, 0), (16, 0), 0, 4.6), ((3, 0), (-6, 5.6), -1.6, 2.8),
                                   ((3, 0), (-6, -5.6), 1.6, 2.8), ((-8, 0), (-15, 0), 0, 2.6)):
        own.plate(own.inside(leaf(start, end, bow, thick)), 1.4, 2.4, 0.8, "flat")
    line = np.sqrt(np.clip(1 - (own.y / 0.6) ** 2, 0, 1)) * (own.x < 0)
    own.high = np.where(line > 0, np.maximum(own.high, 0.6 + 0.9 * line), own.high)
    own.mesh(smith.old_gold(), wear=0.8)
    smith.render("line-end", -17, -7, 17, 7, 68, fade=(3, 0, 0, 0))

    smith.scene()
    own = stand(150, 40)
    for side in (1, -1):
        for up in (1, -1):
            put = lambda points: [(px * side, py * up) for px, py in points]
            stem = Pen(7, 1).curve((14, 9), (24, 9), (29, 4)).curve((31, 0), (26, -2), (24.6, 1.4)) \
                .points
            own.rope(put(stem), 1.15, 2.4, 0.8, (1.1, 1.0, 0.8, 0.5))
            stem = Pen(27, 5).curve((34, 8.4), (42, 6), (45, 2.6)).curve((46, -0.6), (42.4, -1), (42, 1.4)) \
                .points
            own.rope(put(stem), 0.95, 2.0, 0.8, (1.0, 0.9, 0.7, 0.5))
            for start, end, bow, thick in (((15, 7.4), (21, 14.6), -1.6, 4.0),
                                           ((8, 5), (10.5, 15.6), 1.6, 3.8),
                                           ((24, 7.2), (33, 11.2), -1.4, 3.2),
                                           ((38, 6.4), (47, 7.2), -1.0, 2.6),
                                           ((46, 0.8), (60, 2.0), -0.8, 2.4)):
                own.plate(own.inside(put(leaf(start, end, bow, thick))), 1.4, 2.4, 0.8, "flat")
        line = np.sqrt(np.clip(1 - (own.y / 0.6) ** 2, 0, 1)) * (np.abs(own.x) > 30)
        own.high = np.where(line > 0, np.maximum(own.high, 0.6 + 0.9 * line), own.high)
    setting = (Pen(0, 19).curve((1, 14.6), (3, 13.4), (6.2, 8.6)).curve((8.4, 4.4), (8.4, -4.4), (6.2, -8.6))
               .curve((3, -13.4), (1, -14.6), (0, -19)).points)
    far = own.inside(setting + [(-px, py) for px, py in reversed(setting)])
    own.plate(far, 1.7, 3.2, 1.4)
    own.hole(1 - np.hypot(own.x / 5.2, own.y / 9.0))
    own.dent(0.05, 2.0, 31)
    own.mesh(smith.old_gold(), wear=0.8)
    smith.render("line-middle", -75, -20, 75, 20, 300, fade=(8, 0, 8, 0))
    glass.set_in("line-middle", room(150, 40), lambda x, y: glass.ellipse(x, y, (0, 0), (5.4, 9.2)), 4.6, 5)


PIECES = {"button": button, "well": well, "chosen": chosen, "holder": holder,
          "enamel": lambda: glass.pane("kit-enamel", *HOLDER, in_holder),
          "lacquer": lambda: field("kit-lacquer", smith.enamel((0.013, 0.0030, 0.0028), 0.34, 0.7)),
          "slate": lambda: field("kit-slate", smith.slate()), "slot": slot, "knob": lambda: knob(False),
          "knob-on": lambda: knob(True), "thumb": thumb, "check": lambda: check(False),
          "check-on": lambda: check(True), "round": round_,
          "day": lambda: day(False), "day-on": lambda: day(True), "dividers": dividers, "drop": drop}

if __name__ == "__main__":
    for name in sys.argv[1:] or PIECES:
        smith.scene()
        PIECES[name]()
