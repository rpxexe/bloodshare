"""A lancet window, 84 points wide and 176 high: a frame of iron, bars in it, and between them panes
of red glass that broke and were set in lead again.

The picture holds the metal, and the shade and the light of the glass without its colour. The
program lays a colour behind each pane, for which this script also writes their outlines."""

import os
import sys

import numpy as np
from PIL import Image
from shapely import affinity, voronoi_polygons
from shapely.geometry import MultiPoint, Polygon, box
from shapely.ops import unary_union

import glass
import smith
from smith import Pen, Relief, filled, leaf

WIDE, HIGH = 84, 176
ROOM = (-WIDE / 2, 0, WIDE / 2, HIGH)
LIST = os.path.join(smith.HERE, "..", "..", "crates", "bloodlust-art", "src", "panes.rs")

# The opening: straight sides, a cusp at each shoulder, and a point.
OPEN = Polygon(Pen(0, 11).line((24, 11)).curve((29, 11), (31, 13), (31, 18)).line((31, 104)).curve(
    (31, 110), (29.5, 113), (26.5, 116)).curve((28, 126), (18, 144), (0, 157)).mirrored())
BARS = (46, 81, 113)


def panes():
    """The pieces of glass from below to above, each a little smaller than its place in the lead."""
    pick = np.random.default_rng(23)
    levels = (11, *BARS, 157)
    out = []
    for low, high in zip(levels, levels[1:]):
        for left, right in ((-31, 0), (0, 31)):
            place = box(left, low, right, high).intersection(OPEN)
            # Where it broke: points that keep off each other.
            seeds = []
            while len(seeds) < (4 if place.area > 700 else 3):
                own = pick.uniform((left + 3, low + 3), (right - 3, high - 3))
                if all(np.hypot(*(own - other)) > 11 for other in seeds):
                    seeds.append(own)
            for piece in voronoi_polygons(MultiPoint(seeds), extend_to=place).geoms:
                own = piece.intersection(place).buffer(-0.65, join_style="mitre")
                out += [one for one in getattr(own, "geoms", [own]) if one.area > 6]
    return sorted(out, key=lambda own: own.centroid.y)


def iron(pieces):
    smith.scene()
    own = Relief(*ROOM, 8)
    glass_ = own.inside(*[list(piece.exterior.coords) for piece in pieces])
    frame = OPEN.buffer(7.2, join_style="mitre", mitre_limit=2.4)
    thorns = [Polygon(leaf(*way)).buffer(0) for way in (
        ((0, 158), (0, 175.6), 0, 9, 0.8), ((22, 142), (36, 158), -3, 9, 0.8),
        ((34, 106), (41.6, 121), -1.5, 7, 0.8), ((0, 8), (0, 0.4), 0, 9, 0.8))]
    thorns += [affinity.scale(thorn, -1, 1, origin=(0, 0)) for thorn in thorns]
    shape = filled(unary_union([frame, *thorns]), 1.4).intersection(box(*ROOM))
    outside, opening = own.inside(list(shape.exterior.coords)), own.inside(list(OPEN.exterior.coords))
    own.plate(np.minimum(outside, 9 - opening), 3.4, 4.6, 0.8)
    own.high = np.where(opening > 0, -1.0, own.high)
    own.bead(opening + 1.3, 1.2, 1.4)
    own.groove(opening + 3.1, 0.8, 1.2)
    # Lead between the pieces, and heavier bars across and down the middle.
    lead = 1.2 + 1.4 * np.sqrt(np.clip(-glass_ / 0.65, 0, 1))
    own.high = np.where((opening > -0.2) & (glass_ <= 0.12), lead, own.high)
    off = np.abs(own.x)
    for at in BARS:
        off = np.minimum(off, np.abs(own.y - at))
    bar = 2.4 + 2.2 * np.sqrt(np.clip(1 - (off / 1.35) ** 2, 0, 1))
    own.high = np.where((opening > -0.6) & (off < 1.35), np.maximum(own.high, bar), own.high)
    for at in BARS:
        near = np.hypot(own.x, own.y - at)
        stud = 3.4 + 2.6 * np.sqrt(np.clip(1 - (near / 2.9) ** 2, 0, 1))
        own.high = np.where(near < 2.9, np.maximum(own.high, stud), own.high)
    own.dent(0.25, 1.6, 7)
    own.soften(0.7)
    own.mesh(smith.gilded(3), wear=0.9)
    smith.render("lancet", *ROOM, WIDE * 3, 180)


def broken(pieces):
    """The glass under the metal: each piece bends the light in its own way."""
    path = os.path.join(smith.OUT, "lancet.png")
    metal = Image.open(path).convert("RGBA")
    fine = 3
    points = metal.width / WIDE * fine
    own = Relief(*ROOM, points)
    rows, columns = metal.height * fine, metal.width * fine
    far = own.inside(*[list(piece.exterior.coords) for piece in pieces])[:rows, :columns][::-1]
    out = glass.stone(far, points, 5.0, 31, 0.35)
    out[..., 3] = np.where(far > -1.2, np.maximum(out[..., 3], 0), 0)
    picture = glass.smaller(out, fine)
    picture.alpha_composite(metal)
    picture.save(path, optimize=True)


def written(pieces):
    """The outlines for the program, y down, and a little larger, so that lead hides their edges."""
    lines = ["//! Written by `assets/forge/lancet.py`: the panes of a lancet window from below to above, in",
             "//! points of a window 84 wide and 176 high.", "",
             "pub(crate) const PANES: &[&[[f32; 2]]] = &["]
    for piece in pieces:
        points = piece.buffer(0.5, join_style="mitre").simplify(0.3).exterior.coords[:-1]
        lines.append("    &[" + ", ".join(f"[{x + WIDE / 2:.1f}, {HIGH - y:.1f}]" for x, y in points) + "],")
    with open(LIST, "w", encoding="utf-8") as file:
        file.write("\n".join([*lines, "];", ""]))


if __name__ == "__main__":
    all_of = panes()
    iron(all_of)
    broken(all_of)
    written(all_of)
    print("panes", len(all_of), file=sys.stderr)
