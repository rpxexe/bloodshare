"""The large signs: things of old silver and red enamel, one for each kind of file. All are made of
the same few parts, stand in the same light and are seen from the same side, a little from above.

In the workshop x goes to the right, y up and z towards the one who looks; a thing is about 80
points large around 0 and is turned as a whole when it is done."""

import math
import sys

import bpy
import numpy as np
from mathutils import Vector

import smith
from smith import ball, scroll, wire

SILVER, RED, LEATHER, DARK, PALE = "silver", "red", "leather", "dark", "pale"


def stuffs():
    return {
        SILVER: smith.metal("old silver", (0.38, 0.32, 0.275), (0.90, 0.79, 0.69), rough=0.22, spot=11.0,
                            hollow=2.6),
        RED: smith.enamel((0.150, 0.0022, 0.0035), 0.24, 0.16, coat=0.04, shine=0.16),
        LEATHER: smith.plain("leather", (0.045, 0.0009, 0.0014), 0.9),
        DARK: smith.night_glass(),
        PALE: smith.plain("paper", (0.50, 0.40, 0.28), 0.8),
    }


class Bench:
    """Where a thing is put together."""

    def __init__(self):
        self.stuff = stuffs()

    def mesh(self, points, faces, stuff, smooth=False, bevel=0.0):
        data = bpy.data.meshes.new("part")
        data.from_pydata([tuple(map(float, point)) for point in points], [], faces)
        own = bpy.data.objects.new("part", data)
        bpy.context.scene.collection.objects.link(own)
        data.materials.append(self.stuff[stuff])
        data.polygons.foreach_set("use_smooth", [smooth] * len(faces))
        if bevel:
            edge = own.modifiers.new("bevel", "BEVEL")
            edge.width, edge.segments = bevel, 3
        return own

    def block(self, low, high, stuff, bevel=0.7):
        (a, b, c), (d, e, f) = low, high
        points = [(a, b, c), (d, b, c), (d, e, c), (a, e, c), (a, b, f), (d, b, f), (d, e, f), (a, e, f)]
        faces = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
        return self.mesh(points, faces, stuff, bevel=bevel)

    def rod(self, start, end, radius, stuff=SILVER):
        return wire([start, end], [radius, radius], self.stuff[stuff], order=2)

    def ball(self, place, radius, stuff=SILVER):
        return ball(place, radius, self.stuff[stuff])

    def turned(self, outline, middle=(0, 0, 0), axis="y", stuff=SILVER, sides=96):
        """A body of revolution. The outline is a list of radius and place along the axis."""
        points, faces = [], []
        for radius, up in outline:
            for side in range(sides):
                angle = side / sides * math.tau
                a, b = radius * math.cos(angle), radius * math.sin(angle)
                own = {"x": (up, a, b), "y": (a, up, b), "z": (a, b, up)}[axis]
                points.append([one + other for one, other in zip(own, middle)])
        for level in range(len(outline) - 1):
            for side in range(sides):
                after = (side + 1) % sides
                a, b = level * sides + side, level * sides + after
                faces.append((a, b, b + sides, a + sides))
        return self.mesh(points, faces, stuff, smooth=True)

    def ring(self, middle, radius, thick, axis="y", stuff=SILVER):
        outline = [(radius + thick * math.cos(a), thick * math.sin(a)) for a in np.linspace(0, math.tau, 25)]
        return self.turned(outline, middle, axis, stuff)

    def cased(self, low, high, thick=1.7, studs=2.6, stuff=RED):
        """A block of enamel whose edges are silver rods, with a stud on every corner."""
        self.block(low, high, stuff, 0.2)
        ends = list(zip(low, high))
        corners = [(x, y, z) for x in ends[0] for y in ends[1] for z in ends[2]]
        for one in corners:
            self.ball(one, studs)
            for other in corners:
                if one < other and sum(a != b for a, b in zip(one, other)) == 1:
                    self.rod(one, other, thick)

    def curl(self, start, heading, size, face, hand=1, thick=1.2, turns=1.2):
        """A scroll of silver wire on a face. `face` maps a place on it to the room."""
        path = scroll(start, heading, size, turns, hand, 40)
        radii = [thick * (0.45 + 0.75 * math.sin(math.pi * min(1, step / 30))) for step in range(len(path))]
        wire([face(*point) for point in path], radii, self.stuff[SILVER], fine=4)
        self.ball(face(*path[-1]), thick * 1.25)

    def finish(self, name, turn, tilt=20):
        """Turns the thing to its best side, and draws it."""
        holder = bpy.data.objects.new("holder", None)
        bpy.context.scene.collection.objects.link(holder)
        for own in list(bpy.context.scene.objects):
            if own is not holder and own.type in ("MESH", "CURVE"):
                own.parent = holder
        holder.rotation_mode = "YXZ"
        holder.rotation_euler = (math.radians(tilt), math.radians(turn), 0)
        bpy.context.view_layer.update()
        places = np.array([tuple(own.matrix_world @ Vector(corner)) for own in holder.children
                           for corner in own.bound_box])
        low, high = places.min(0), places.max(0)
        half = max(high[0] - low[0], high[1] - low[1]) / 2 + 1.5
        x, y = (low[0] + high[0]) / 2, (low[1] + high[1]) / 2
        smith.render(name, x - half, y - half, x + half, y + half, 192, 220)


def picture(on):
    """A camera with bellows."""
    on.cased((-44, -38, -20), (36, -32, 20), 1.5, 2.4)
    for x in (-42, 34):
        for z in (-19, 19):
            on.turned([(0.2, 0), (4.2, 2), (2.2, 5), (3.4, 8)], (x, -47, z))
    on.cased((17, -30, -22), (34, 32, 22))
    # The bellows: squares that grow, every second one drawn in.
    points, faces = [], []
    folds = 17
    for fold in range(folds):
        share = fold / (folds - 1)
        size = (12.5 + 7.5 * share) * (0.86 if fold % 2 else 1.0)
        x, up = -21 + 38 * share, -4 + 3 * share
        points += [(x, up + b * size * 1.12, a * size) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for fold in range(folds - 1):
        for side in range(4):
            a, b = fold * 4 + side, fold * 4 + (side + 1) % 4
            faces.append((a, b, b + 4, a + 4))
    on.mesh(points, faces, LEATHER, bevel=0.35)
    on.cased((-26, -26, -17), (-21, 16, 17), 1.6, 2.4)
    for radius, start, end in ((12.5, -29, -26), (10.5, -35, -28), (12.0, -37, -34)):
        on.turned([(0.1, start), (radius - 0.8, start), (radius, start + 0.8), (radius, end)], (0, -4, 0), "x")
    on.ring((-37, -4, 0), 10.6, 1.5, "x")
    on.turned([(9.4, -37.4), (6, -38.6), (0.1, -39.4)], (0, -4, 0), "x", DARK)
    for z in (-20, 20):
        on.rod((18, 6, z), (-20, -32, z), 1.3)
        on.rod((-24, -24, z), (-24, -33, z), 1.4)
    wire([(20, 33, 0), (20, 42, 0), (23, 45, 0), (29, 45, 0), (32, 42, 0), (32, 33, 0)], [1.8] * 6,
         on.stuff[SILVER])
    on.ring((26, -14, 22.6), 7, 1.3, "z")
    on.ball((26, -14, 23), 3)
    for hand, up in ((1, 1), (-1, -1)):
        on.curl((26, 8), math.pi / 2 * up, 5.4, lambda x, y: (x, y, 22.8), hand)
        on.curl((26, 8), math.pi / 2 * up, 5.4, lambda x, y: (x, y, 22.8), -hand)
        on.curl((0, -4 + up * 13), math.pi / 2 * (1 - hand), 3.6, lambda z, y: (-26.6, y, z), up, 0.9)
        on.curl((0, -4 + up * 13), math.pi / 2 * (1 + hand), 3.6, lambda z, y: (-26.6, y, z), -up, 0.9)
    return 48


def film(on):
    """A reel, and the end of the film that comes from it."""
    for z in (-7, 7):
        on.ring((0, 2, z), 36, 2.3, "z")
        on.ring((0, 2, z), 11, 1.7, "z")
        for index in range(5):
            turn = (index + 0.5) / 5 * math.tau
            sin, cos = math.sin(turn), math.cos(turn)
            for side in (-0.17, 0.17):
                near = (math.sin(turn + side * 2.4) * 11, 2 + math.cos(turn + side * 2.4) * 11, z)
                on.rod(near, (math.sin(turn + side) * 35, 2 + math.cos(turn + side) * 35, z), 1.5)
            on.ball((sin * 36, 2 + cos * 36, z), 3.4)
            on.ball((sin * 25, 2 + cos * 25, z), 1.9)
    on.turned([(0.1, -6), (30, -6), (31, -5), (31, 5), (30, 6), (0.1, 6)], (0, 2, 0), "z", RED)
    on.turned([(0.1, 11), (4, 11), (7, 9), (9.5, 7), (9.5, -9)], (0, 2, 0), "z")
    on.ring((0, 2, 11), 4.2, 1.2, "z")
    path = [(30 * math.cos(a), 2 + 30 * math.sin(a)) for a in np.linspace(-0.9, -1.75, 8)]
    path += [(-12, -33), (-24, -41), (-36, -40), (-45, -45)]
    curve = np.array(path)
    ways = np.linspace(0, 1, 60)
    grid = np.linspace(0, 1, len(curve))
    line = [np.interp(ways, grid, curve[:, axis]) for axis in (0, 1)]
    kernel = np.ones(7) / 7
    line = [np.convolve(np.pad(own, 3, "edge"), kernel, "valid") for own in line]
    points = [(x, y, z) for x, y in zip(*line) for z in (-5.5, 5.5)]
    faces = [(i * 2, i * 2 + 1, i * 2 + 3, i * 2 + 2) for i in range(59)]
    strip = on.mesh(points, faces, RED, smooth=True)
    thick = strip.modifiers.new("thick", "SOLIDIFY")
    thick.thickness = 1.0
    for z in (-5.5, 5.5):
        wire([(x, y, z) for x, y in zip(*line)][8:], [0.8] * 52, on.stuff[SILVER], fine=3)
    return 32


def music(on):
    """A hunting horn, wound once."""
    path, radii = [], []
    for step in range(75):
        share = step / 74
        turn = -2.2 + share * 7.3
        far = 25 + 3 * share
        path.append((math.cos(turn) * far - 2, -8 + math.sin(turn) * far, -7 + 15 * share))
        radii.append(1.9 + 5.2 * share**1.4)
    last, before = np.array(path[-1]), np.array(path[-2])
    way = (last - before) / np.linalg.norm(last - before)
    for step in range(1, 9):
        way = way + np.array((0.055, 0.0, 0.03))
        way /= np.linalg.norm(way)
        last = last + way * 4.2
        path.append(tuple(last))
        radii.append(7.1 + 14 * (step / 8) ** 2.4)
    tube = wire(path, radii, on.stuff[RED], fine=6)
    tube.data.use_fill_caps = False
    path = np.array(path)
    for index in (2, 20, 38, 56, 70, 82):
        way = path[min(index + 1, 82)] - path[index - 1]
        ring = on.ring((0, 0, 0), radii[index] * (1.0 if index == 82 else 1.06), 1.5 if index > 60 else 1.1, "z")
        ring.location = path[index]
        ring.rotation_mode = "QUATERNION"
        ring.rotation_quaternion = _towards(way)
    on.ball(tuple(path[0]), 3.4)
    # A cord with a stone at its end.
    wire([tuple(path[20]), (-34, -36, 6), (-12, -44, 8), (6, -45, 8), tuple(path[38])], [1.1] * 5,
         on.stuff[SILVER])
    return 14


def _towards(way):
    return Vector(tuple(map(float, way))).to_track_quat("Z", "Y")


def document(on):
    """A book with corners and a clasp."""
    on.block((-27, -37, -6), (28, 37, 6), PALE, 0.3)
    for low, high in ((6, 9), (-9, -6)):
        on.cased((-29, -40, low), (31, 40, high), 1.3, 2.0)
    on.turned([(9, -40), (9, 40)], (-29, 0, 0), "y", RED)
    for y in (-40, -24, -8, 8, 24, 40):
        on.ring((-29, y, 0), 9, 1.5)
    front = 9.8
    for x, y in ((1, 1), (-1, 1), (1, -1), (-1, -1)):
        corner = [(30 * x + (1 if x > 0 else 3), 39 * y), (30 * x - 15 * x + 1, 39 * y), (30 * x + 1, 39 * y - 15 * y)]
        points = [(a, b, z) for z in (front - 1, front + 0.8) for a, b in corner]
        on.mesh(points, [(0, 1, 2), (3, 5, 4), (0, 3, 4, 1), (1, 4, 5, 2), (2, 5, 3, 0)], SILVER, bevel=0.5)
        on.ball((27 * x + 1, 35 * y, front + 1), 1.9)
        face = lambda a, b: (a, b, front + 0.3)
        on.curl((1, 13 * y), math.pi / 2 * (1 - x), 5.2, face, x * y, 1.1)
        on.curl((12 * x + 1, 0), math.pi / 2 * y, 4.4, face, -x * y, 1.0)
    on.ring((1, 0, front), 10, 1.8, "z")
    on.turned([(8.4, 0), (6.5, 2.6), (3.5, 4.0), (0.1, 4.4)], (1, 0, front), "z", RED)
    for y in (-20, 20):
        on.block((25, y - 4, 9), (33.5, y + 4, 11.4), SILVER, 0.8)
        on.block((31.5, y - 3.4, -9), (34, y + 3.4, 10), SILVER, 0.8)
        on.ball((28, y, 11.6), 1.9)
    return -28


def archive(on):
    """A chest with a round lid."""
    on.cased((-38, -34, -23), (38, 2, 23), 1.9, 2.9)
    arc = [(math.cos(a) * 23, math.sin(a) * 21) for a in np.linspace(0, math.pi, 25)]
    points = [(x, 5 + up, z) for x in (-38, 38) for z, up in arc]
    faces = [(i, i + 1, i + 26, i + 25) for i in range(24)] + [tuple(range(25)), tuple(range(49, 24, -1))]
    on.mesh(points, faces, RED, smooth=True)
    for x in (-38, -15, 15, 38):
        wire([(x, 5 + up * 1.03, z * 1.03) for z, up in arc], [2.2 if abs(x) > 20 else 1.8] * 25,
             on.stuff[SILVER], fine=6)
        for index in (4, 8, 12):
            on.ball((x, 5 + arc[index][1] * 1.09, arc[index][0] * 1.09), 1.7)
        on.rod((x, -33, 23.4), (x, 3, 23.4), 1.8)
    for z in (-23, 23):
        on.rod((-38, 5, z), (38, 5, z), 1.8)
    for x in (-36, 36):
        for z in (-21, 21):
            on.turned([(0.2, -9), (5, -7.5), (3.2, -3), (4.6, 1)], (x, -35, z))
    on.block((-8, -12, 23), (8, 9, 27), SILVER, 1.6)
    on.ring((0, 0, 27), 5.2, 1.4, "z")
    on.turned([(4.2, 0), (2.8, 1.6), (0.1, 2.4)], (0, 0, 27), "z", RED)
    front = lambda x, y: (x, y, 23.8)
    for side in (1, -1):
        for up in (1, -1):
            on.curl((side * 26.5, -16), math.pi / 2 * up, 6.0, front, side * up, 1.2)
            on.curl((side * 26.5, -16), math.pi / 2 * up, 6.0, front, -side * up, 1.2)
    on.ring((40, -10, 0), 7, 1.4, "x")
    return -30


def image(on):
    """A disc of glass in a ring, on two feet."""
    on.turned([(7, -1.6), (33, -1.6), (34.5, 0), (33, 1.6), (7, 1.6)], (0, 5, 0), "z", RED)
    on.ring((0, 5, 0), 35, 2.8, "z")
    on.ring((0, 5, 1.6), 24, 0.7, "z")
    on.ring((0, 5, 1.6), 13.5, 1.5, "z")
    on.ring((0, 5, 0), 6.6, 2.0, "z")
    for index in range(24):
        turn = index / 24 * math.tau
        on.ball((math.sin(turn) * 35, 5 + math.cos(turn) * 35, 2.4), 1.5 if index % 6 else 3.2)
    for index in range(6):
        turn = (index + 0.5) / 6 * math.tau
        on.rod((math.sin(turn) * 8, 5 + math.cos(turn) * 8, 1.6), (math.sin(turn) * 13, 5 + math.cos(turn) * 13, 1.6),
               1.0)
    for side in (1, -1):
        wire([(side * 14, -29, 0), (side * 20, -38, 5), (side * 30, -42, 11), (side * 36, -37, 14),
              (side * 32, -33, 14)], [3.4, 3.0, 2.4, 1.8, 1.4], on.stuff[SILVER])
        wire([(side * 14, -29, 0), (side * 18, -38, -6), (side * 26, -42, -14)], [3.4, 2.8, 2.2],
             on.stuff[SILVER])
    on.rod((-15, -31, 0), (15, -31, 0), 2.8)
    return 30


def program(on):
    """A small press: a screw, a plate, and a lever."""
    on.cased((-34, -40, -19), (34, -26, 19), 1.8, 2.8)
    for x in (-31, 31):
        for z in (-16, 16):
            on.turned([(0.2, -6), (4.2, -5), (3, 0)], (x, -41, z))
    on.block((-20, -25, -13), (20, -20, 13), SILVER, 1.0)
    on.block((-17, -20, -11), (17, -18.6, 11), PALE, 0.2)
    column = [(5.6, -26), (5.6, -22), (3.4, -20), (3.0, -8), (4.8, -4), (4.8, 0), (3.0, 4), (3.2, 18), (5.4, 22)]
    for x in (-27, 27):
        on.turned(column, (x, 0, 0), "y")
        on.turned([(3.9, -18), (4.2, -14), (3.9, -9)], (x, 0, 0), "y", RED)
        on.turned([(3.9, 5), (4.2, 11), (3.9, 17)], (x, 0, 0), "y", RED)
        on.turned([(5, 34), (3, 37), (4.6, 41), (2.4, 45), (0.1, 48)], (x, -1, 0), "y")
    on.cased((-33, 22, -8), (33, 33, 8), 1.6, 2.4)
    screw = [(4.6 + 0.9 * math.cos(step * math.pi), -8 + step * 1.15) for step in range(27)]
    on.turned(screw, (0, 0, 0), "y")
    on.turned([(0.1, 45), (5, 43), (6.4, 39), (5, 35), (7, 32)], (0, 1, 0), "y")
    on.cased((-19, -13, -12), (19, -7, 12), 1.3, 2.0)
    on.turned([(7.4, 0), (7.4, 5)], (0, 3, 0), "y")
    on.rod((0, 5.5, 4), (12, 5.5, 36), 1.6)
    on.ball((12, 5.5, 36), 3.8, RED)
    front = lambda x, y: (x, y, 19.8)
    for side in (1, -1):
        on.curl((0, -33), math.pi / 2 * (1 - side), 5.0, front, side, 1.1)
        on.curl((0, -33), math.pi / 2 * (1 - side), 5.0, front, -side, 1.1)
        on.curl((side * 4, 35), math.pi / 2 * (1 - side), 6.5, lambda x, y: (x, y, 0), side, 1.7)
    return -26


def other(on):
    """A sealed phial: nobody knows what is in it."""
    glass = [(0.1, -32), (14, -31), (24, -22), (27, -8), (24, 6), (14, 16), (8.4, 21), (7.6, 30)]
    way = np.linspace(0, 1, 60)
    grid = np.linspace(0, 1, len(glass))
    smooth = [np.convolve(np.pad(np.interp(way, grid, [own[axis] for own in glass]), 4, "edge"), np.ones(9) / 9,
                          "valid") for axis in (0, 1)]
    on.turned(list(zip(*smooth)), stuff=RED)
    on.turned([(8, 27), (10, 28), (10, 31), (8.4, 33), (8.4, 36), (10.4, 38), (6, 41), (3, 43), (4.6, 46),
               (0.1, 49)])
    on.turned([(0.1, -42), (17, -42), (19, -40), (17, -37), (12, -35), (13, -31), (16, -29)])
    for index in range(6):
        turn = index / 6 * math.tau
        rib = [(own * math.cos(turn) * 1.03, up, own * math.sin(turn) * 1.03) for own, up in zip(*smooth)][6:54:4]
        wire(rib, [1.9 - 0.7 * math.sin(math.pi * k / 11) for k in range(12)], on.stuff[SILVER], fine=6)
        foot = (math.cos(turn) * 18, -42, math.sin(turn) * 18)
        on.ball(foot, 2.6)
    on.ring((0, -8, 0), 27.6, 1.5)
    for index in range(12):
        turn = index / 12 * math.tau
        on.ball((math.cos(turn) * 28.4, -8, math.sin(turn) * 28.4), 2.0)
    return 14


THINGS = [picture, film, music, document, archive, image, program, other]

if __name__ == "__main__":
    for own in THINGS:
        if len(sys.argv) > 1 and own.__name__ not in sys.argv[1:]:
            continue
        smith.scene(1.25)
        bench = Bench()
        bench.finish("object-" + own.__name__, own(bench))
