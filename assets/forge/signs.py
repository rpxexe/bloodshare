"""The signs: solid shapes of bone with a few engraved cuts, on a grid of 24. This writes them to
`crates/bloodlust-art/src/drawn.rs`, so that the program has outlines and needs no pictures."""

import math
import os
import re

from shapely import affinity
from shapely.geometry import LineString, Point, Polygon
from shapely.ops import unary_union

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../../crates/bloodlust-art/src/drawn.rs")
# As wide as a cut is, so that it is still open at 16 pixels.
CUT = 1.35


def lines(path):
    """The points of an outline that is written as in SVG, with M, L, H, V, C and Z."""
    out, now = [], []
    for letter, rest in re.findall(r"([MLHVCZ])([^MLHVCZ]*)", path):
        n = [float(v) for v in re.findall(r"-?\d*\.?\d+", rest)]
        if letter == "M":
            now = [(n[0], n[1])]
            out.append(now)
            n, letter = n[2:], "L"
        if letter == "L":
            now += zip(n[::2], n[1::2])
        elif letter == "H":
            now += [(x, now[-1][1]) for x in n]
        elif letter == "V":
            now += [(now[-1][0], y) for y in n]
        elif letter == "C":
            for i in range(0, len(n), 6):
                a, (b, c, d) = now[-1], [(n[i + k], n[i + k + 1]) for k in (0, 2, 4)]
                for step in range(1, 11):
                    t = step / 10
                    u = 1 - t
                    now.append(tuple(u**3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k]
                                     + t**3 * d[k] for k in (0, 1)))
    return out


def solid(path):
    return unary_union([Polygon(own).buffer(0) for own in lines(path)])


def stroke(path, wide=CUT):
    return unary_union([LineString(own).buffer(wide / 2, cap_style="flat", join_style="mitre")
                        for own in lines(path)])


def disc(x, y, far):
    return Point(x, y).buffer(far, 10)


def ring(x, y, far, wide):
    return disc(x, y, far).difference(disc(x, y, far - wide))


def gem(x, y, far, tall=1.0):
    return Polygon([(x, y - far * tall), (x + far, y), (x, y + far * tall), (x - far, y)])


def blade(start, end, wide, thick=0.3):
    """A blade from one place to another, thickest at `thick` of its way."""
    (x, y), (a, b) = start, end
    long = math.hypot(a - x, b - y)
    nx, ny = (b - y) / long * wide / 2, (x - a) / long * wide / 2
    mx, my = x + (a - x) * thick, y + (b - y) * thick
    return Polygon([(x, y), (mx + nx, my + ny), (a, b), (mx - nx, my - ny)])


def all_of(*shapes):
    return unary_union(shapes)


def flipped(shape):
    return affinity.scale(shape, -1, 1, origin=(12, 12))


def both(shape):
    """A shape and its mirror image."""
    return all_of(shape, flipped(shape))


def turned(shape, degrees):
    return affinity.rotate(shape, degrees, origin=(12, 12))


def around(shape, count):
    return unary_union([turned(shape, 360 / count * step) for step in range(count)])


def moved(shape, x, y):
    return affinity.translate(shape, x, y)


def house():
    """The signs of this house: places, creatures and things."""
    s = {}
    wing = solid("M12 8L13.4 9.4C15.4 8.8 16.4 7.2 16.8 4.6L18 6.4C20.6 6.8 22.4 8.6 23.2 12.4"
                 "C21.8 11.4 20.4 11.6 19.6 13C18.4 12 17 12.2 16.2 13.8C15.2 13 14.2 13.6 13.4 15.4"
                 "L12 19.4Z")
    ear = solid("M12 6.4L13.9 3.8L14.2 7.6L13 9.6H12Z")
    bones = stroke("M17.4 7.4L19.4 12.6M15.6 9.6L16.2 13.4", 0.8)
    s["Bat"] = both(all_of(wing, ear).difference(bones))
    s["Drop"] = solid("M12 1.6C15.6 7.2 19 10.8 19 15C19 19.2 15.9 22.4 12 22.4"
                      "C8.1 22.4 5 19.2 5 15C5 10.8 8.4 7.2 12 1.6Z") \
        - solid("M8.4 13.4C7.4 16.8 9 19.4 12.2 20C9.8 18.4 9 16.4 9.8 13.2Z")
    s["Broken"] = both(solid("M12 5.4C13.6 3 15.8 2.2 18 2.8C21.2 3.6 22.6 6.4 22 9.6"
                             "C21.2 14 16.8 18.4 12 22.2Z")) \
        - stroke("M12.6 2L10.4 8.4L14.2 11.2L10.6 15.4L12.8 23.4", 1.6) \
        - stroke("M14.2 11.2L18.6 9.8", 1.0) - stroke("M10.6 15.4L6.8 13.6", 1.0)
    s["Moon"] = all_of(
        solid("M14.8 2C9 1.8 3.2 5.8 2.8 12.2C2.4 18 6.8 22.4 12.4 22.2C16.6 22 19.8 19.8 21.2 16.4"
              "C16.6 18.2 11.8 15.8 11 11.2C10.4 7.4 12 4 14.8 2Z"),
        gem(18.4, 7.6, 1.5, 2.6), gem(18.4, 7.6, 3.4, 0.36))
    s["Sun"] = all_of(disc(12, 12, 4.6), around(blade((12, 6.6), (12, 0.8), 2.8, 0.2), 8))
    s["Crypt"] = solid("M12 1.4L22 8V10.4H2V8Z M1.8 19.8H22.2V22.4H1.8Z"
                       "M4 11.4H7.4V19H4Z M16.6 11.4H20V19H16.6Z"
                       "M9 19V14.4C9.2 12.8 10.4 11.8 12 11C13.6 11.8 14.8 12.8 15 14.4V19Z") \
        - gem(12, 6.6, 1.5, 1.2)
    places = ((12, 5.8), (5.4, 17.4), (18.6, 17.4))
    s["Coven"] = all_of(*(gem(x, y, 4.4, 1.05) - gem(x, y, 1.5) for x, y in places),
                        stroke("M8.6 9.8L7.2 12.6M15.4 9.8L16.8 12.6M10.6 17.4H13.4", 1.5))
    s["Hunt"] = all_of(ring(12, 12, 8.6, 2.2), around(blade((12, 7.2), (12, 0.6), 2.8, 0.55), 4),
                       solid("M12 7.8C13.4 9.8 14.6 11.2 14.6 13C14.6 14.6 13.4 15.6 12 15.6"
                             "C10.6 15.6 9.4 14.6 9.4 13C9.4 11.2 10.6 9.8 12 7.8Z"))
    s["Sanctum"] = all_of(
        solid("M12 1C17.4 5 20.4 8.8 20.4 13.4V22.4H3.6V13.4C3.6 8.8 6.6 5 12 1Z")
        - stroke("M6.4 23V13.8C6.4 10.8 8.6 9 12 6.4C15.4 9 17.6 10.8 17.6 13.8V23", 1.3)
        - stroke("M12 7V23", 1.3) - gem(12, 13.6, 2.8, 1.2), gem(12, 13.6, 1.3, 1.2))
    s["Scroll"] = solid("M7.4 2H20.6C22 2 22.6 3 22.6 4.4V6.4H18.4V18.6C18.4 20.8 17.2 22 15 22"
                        "H3.4C2 22 1.4 21 1.4 19.6V17.6H5.4V4C5.4 2.8 6.2 2 7.4 2Z") \
        - stroke("M8.4 7.4H15.4M8.4 11H15.4M8.4 14.6H13", 1.3)
    return s


def deeds():
    """What is done."""
    s = {}
    s["Play"] = solid("M5.4 2L21.6 12L5.4 22L8 12Z")
    s["Pause"] = both(solid("M14.2 3.4L18.8 2V22L14.2 20.6Z"))
    across = solid("M1 12L5 9.9H19L23 12L19 14.1H5Z")
    up = turned(across, 90)
    s["Plus"], s["Minus"] = all_of(up, across), across
    s["Close"] = turned(all_of(blade((12, 0.8), (12, 23.2), 5.2, 0.5),
                               blade((0.8, 12), (23.2, 12), 5.2, 0.5)), 45)
    s["Check"] = solid("M2 12.6L5.6 10.4L9.4 15.4C12 10.4 16 6 22.2 2.8"
                       "C17.4 7.8 13.6 14 10.8 21.4H8.6C7 17.8 4.8 14.8 2 12.6Z")
    chevron = solid("M12 18.4L2.4 7.4L6.4 7L12 12.8L17.6 7L21.6 7.4Z")
    s["Down"], s["Up"] = chevron, turned(chevron, 180)
    s["Search"] = all_of(ring(9.8, 9.8, 8.2, 2.6), solid("M14.2 16.2L16.2 14.2L23 20.6L20.6 23Z"),
                         solid("M6.6 9.4C7 7.6 8.2 6.6 10 6.4C8.6 7.4 7.8 8.4 7.6 10Z"))
    link = solid("M12.2 4.2L14.4 2.2H19.4L21.8 4.6V9.6L19.6 11.8H14.8L16.8 9.2H18.2L19.2 8.2V5.8"
                 "L18.2 4.8H15.8L12.8 7.8V9.2L10.2 11.8V6.2Z")
    s["Link"] = all_of(link, turned(link, 180), stroke("M8.4 15.6L15.6 8.4", 2.4))
    s["Folder"] = solid("M1.8 4H9.4L12 6.8H22.2V9H1.8Z M1.8 10.4H22.2L20.8 20.6H3.2Z") \
        - gem(12, 15.4, 2.2, 1.2)
    s["Trash"] = solid("M2.6 5H8.2L9.4 2.4H14.6L15.8 5H21.4V7.6H2.6Z M4.4 9H19.6L18 22.4H6Z") \
        - stroke("M9.4 11.6L9.9 19.8M14.6 11.6L14.1 19.8", 1.4)
    s["Edit"] = solid("M17 1.6L22.4 7L8.6 20.8L1.8 22.2L3.2 15.4Z") \
        - stroke("M13.6 4.6L19.4 10.4M3.6 16.4L7.6 20.4", 1.2)
    s["Retry"] = all_of(ring(12, 12.4, 9.4, 2.8) - solid("M12 12.4L25 1L25 13Z"),
                        solid("M22.4 2V11.8H12.6Z"))
    s["Open"] = solid("M2 5H11V7.8H4.8V19.4H16.4V13.4H19.2V22.2H2Z"
                      "M13.4 1.8H22.2V10.6L19 7.6L11.4 15.2L8.8 12.6L16.4 5Z")
    s["Download"] = solid("M10.2 1.4H13.8V8.4H18.6L12 16.2L5.4 8.4H10.2Z"
                          "M2 14.4H5V19.4H19V14.4H22V22.4H2Z")
    down = solid("M5.4 2H8.8V15.4H12.2L7.1 22.4L2 15.4H5.4Z")
    s["Sort"] = all_of(down, turned(down, 180))
    s["Power"] = all_of(ring(12, 13, 9.4, 2.8) - solid("M12 13L5 0H19Z"),
                        blade((12, 0.8), (12, 14), 3.8, 0.5))
    return s


def things():
    """What things are."""
    s = {}
    s["Eye"] = all_of(solid("M0.8 12C4.4 7.2 7.6 4.8 12 4.8C16.4 4.8 19.6 7.2 23.2 12"
                            "C19.6 16.8 16.4 19.2 12 19.2C7.6 19.2 4.4 16.8 0.8 12Z") - disc(12, 12, 5),
                      blade((12, 7.6), (12, 16.4), 3.4, 0.5))
    s["Shield"] = both(solid("M12 1.2L21.4 4.2V11.4C21.4 16.8 17.8 20.6 12 23Z")) \
        - stroke("M12 5.4V18M7 9.8H17", 1.8)
    s["Globe"] = disc(12, 12, 10.4) - stroke("M0 12H24M2 6.8H22M2 17.2H22", 1.0) \
        - both(stroke("M12 1C17.6 6.6 17.6 17.4 12 23", 1.1))
    s["Wire"] = solid("M6.2 1.2H9V7H6.2Z M15 1.2H17.8V7H15Z"
                      "M4 8.2H20V11.4C20 15.4 17.2 17.6 13.6 18V23H10.4V18C6.8 17.6 4 15.4 4 11.4Z")
    stone = gem(12, 12, 11.4)
    s["Info"] = stone - gem(12, 7.2, 1.6) - solid("M10.9 10H13.1V18H10.9Z")
    holes = all_of(*(moved(solid("M3.4 5.4H5.6V8H3.4Z"), x, y) for x in (0, 15) for y in (0, 5.3, 10.6)))
    s["Film"] = solid("M1.6 3.4H22.4V20.6H1.6Z") - holes - solid("M10 8L16 12L10 16Z")
    s["Music"] = all_of(solid("M8.6 4.8L21.6 1.4V16.8H18.8V7.6L11.4 9.6V19.6H8.6Z"),
                        gem(7, 19.2, 4.4, 0.78), gem(17.2, 16.6, 4.4, 0.78))
    s["Picture"] = solid("M1.6 2.6H22.4V21.4H1.6Z") \
        - solid("M4 18.8L9.2 10.4L12.8 15.4L15.2 12.8L20 18.8Z") - gem(16.4, 7.6, 2.2)
    s["Document"] = solid("M4 1.4H13.4V8.2H20.2V22.6H4Z M14.8 1.4L20.2 6.8H14.8Z") \
        - stroke("M7.2 12.2H17M7.2 15.6H17M7.2 19H13", 1.3)
    s["Archive"] = solid("M1.6 3.2H22.4V8H1.6Z M3 9.4H21V21.6H3Z") - solid("M8.6 11.8H15.4V14.2H8.6Z")
    s["Program"] = solid("M1.6 3H22.4V7H1.6Z M1.6 8.4H22.4V21.4H1.6Z") \
        - stroke("M5.4 11.4L9 14.8L5.4 18.2M11.6 17.8H17.6", 1.7)
    s["Disc"] = disc(12, 12, 10.6) - ring(12, 12, 4.4, 1.3) - disc(12, 12, 1.4) \
        - stroke("M5.6 12C5.6 8.4 8.4 5.6 12 5.6", 1.1)
    s["Paint"] = solid("M12 1.6C6 1.6 1.6 6 1.6 12C1.6 18 6 22.4 12 22.4C14 22.4 15 21 14.6 19.2"
                       "C14.2 17.4 15.2 16 17 16H19.6C21.4 16 22.4 14.6 22.4 12.6"
                       "C22.4 6.4 18 1.6 12 1.6Z") \
        - gem(6.8, 11.4, 1.9) - gem(10.2, 6.6, 1.9) - gem(15.8, 7.4, 1.9)
    s["Keys"] = solid("M1.2 5H22.8V19H1.2Z") \
        - solid("M4 7.8H6.2V10H4Z M8 7.8H10.2V10H8Z M12 7.8H14.2V10H12Z M16 7.8H20V10H16Z"
                "M4 12H6.2V14.2H4Z M17.8 12H20V14.2H17.8Z M8 12H16V16.4H8Z")
    sword = solid("M2 2.9H17.6L22.8 4.6L17.6 6.3H2Z") - stroke("M5.4 2V7", 1.1)
    s["Blades"] = all_of(*(moved(sword, 0, step) for step in (0, 7.4, 14.8)))
    row = solid("M1.8 2.7H5V5.3H1.8Z M6.6 2.7H22.2V5.3H6.6Z")
    s["Ledger"] = all_of(*(moved(row, 0, step) for step in (0, 5.4, 10.8, 16.2)))
    arch = both(solid("M6.4 1.6C9.4 4 10.8 6.2 10.8 9V11.2H2V9C2 6.2 3.4 4 6.4 1.6Z"))
    s["Windows"] = all_of(arch, moved(arch, 0, 11.2))
    return s


def written(shape):
    say = lambda v: f"{v:.2f}".rstrip("0").rstrip(".")
    out = ""
    for part in getattr(shape, "geoms", [shape]):
        for own in (part.exterior, *part.interiors):
            points = list(own.simplify(0.02).coords)[:-1]
            out += "M" + "L".join(f"{say(x)} {say(y)}" for x, y in points) + "Z"
    return out


if __name__ == "__main__":
    text = ["//! Written by `assets/forge/signs.py`: the outlines of the signs, on a grid of 24.", "",
            "macro_rules! drawn {", "    ($make:ident) => {", "        $make! {"]
    for name, shape in {**house(), **deeds(), **things()}.items():
        left, top, right, low = shape.bounds
        assert min(left, top) >= 0 and max(right, low) <= 24, (name, shape.bounds)
        text.append(f'            {name} "{written(shape.buffer(0))}"')
    text += ["        }", "    };", "}", "pub(crate) use drawn;", ""]
    with open(OUT, "w", encoding="utf-8") as file:
        file.write("\n".join(text))
