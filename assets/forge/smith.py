"""The tools of the forge: metal, enamel, stones and glass for Blender, one light for all, and
reliefs cut from outlines.

A relief is a height for every place of a grid, made of outlines with bevels, engraved lines and
beads. That is how a chaser works silver, and it gives every piece real thickness. Wires that
have to stand free, as thorns do, are tubes.

Run a piece with a Python that has Blender as a module:
    pip install bpy numpy scipy pillow
    python assets/forge/hilt.py
"""

import math
import os
import sys

import bpy
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(os.environ.get("FORGE_OUT", os.path.join(HERE, "..", "forged")))
# A quick look: FORGE_DRAFT=0.5 draws half the pixels with few samples.
DRAFT = float(os.environ.get("FORGE_DRAFT", "0"))
THREADS = int(os.environ.get("FORGE_THREADS", "3"))


def scene(light=1.0):
    """An empty room with its light. One unit is one point on the screen."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    own = bpy.context.scene
    own.render.engine = "CYCLES"
    own.cycles.device = "CPU"
    own.cycles.use_denoising = True
    own.cycles.max_bounces = 10
    own.cycles.caustics_reflective = False
    own.render.film_transparent = True
    own.render.threads_mode = "FIXED"
    own.render.threads = THREADS
    own.view_settings.view_transform = "AgX"
    own.view_settings.look = "AgX - High Contrast"
    world = bpy.data.worlds.new("room")
    own.world = world
    world.use_nodes = True
    tree = world.node_tree
    room = tree.nodes.new("ShaderNodeTexEnvironment")
    room.image = _room()
    tree.links.new(room.outputs["Color"], tree.nodes["Background"].inputs["Color"])
    tree.nodes["Background"].inputs["Strength"].default_value = light
    return own


def _room():
    """What the metal sees. It is infinitely far away, so pieces that are drawn apart fit to each
    other: a window above left, a long light over it, a narrow cold one at the left and a warm one
    at the right, and a little red from below, where the blood is."""
    wide, high = 1024, 512
    turn = ((np.arange(wide) + 0.5) / wide - 0.5) * math.tau
    rise = ((np.arange(high) + 0.5) / high - 0.5) * math.pi
    x = np.cos(rise)[:, None] * np.cos(turn)[None, :]
    y = -np.cos(rise)[:, None] * np.sin(turn)[None, :]
    z = np.broadcast_to(np.sin(rise)[:, None], x.shape)
    light = np.zeros((high, wide, 3))
    light += np.array([0.030, 0.027, 0.028]) * (1 + 0.9 * y[..., None])

    def pane(middle, across, up, power, color, soft=2.0, cross=False):
        """A lit rectangle around a direction, `across` and `up` its half sizes in degrees."""
        front = np.array(middle, float) / np.linalg.norm(middle)
        side = np.cross((0, 1, 0) if abs(front[1]) < 0.9 else (0, 0, 1), front)
        side /= np.linalg.norm(side)
        over = np.cross(front, side)
        ahead = x * front[0] + y * front[1] + z * front[2]
        a = np.degrees(np.arctan2(x * side[0] + y * side[1] + z * side[2], ahead))
        b = np.degrees(np.arctan2(x * over[0] + y * over[1] + z * over[2], np.abs(ahead)))
        much = np.clip((across - np.abs(a)) / soft, 0, 1) * np.clip((up - np.abs(b)) / soft, 0, 1)
        if cross:
            much = much * (np.abs(a) > 1.4) * (np.abs(b - 3) > 1.4)
        light[...] += (much * power)[..., None] * np.array(color)

    pane((-0.52, 0.62, 0.60), 17, 21, 26, (1.0, 0.95, 0.89), cross=True)
    pane((0.1, 0.95, 0.28), 75, 5, 7.5, (1.0, 0.96, 0.91), soft=3)
    pane((0.95, 0.12, 0.30), 5, 42, 5.0, (1.0, 0.84, 0.74), soft=3)
    pane((-0.96, -0.22, 0.24), 3.5, 36, 4.0, (0.80, 0.87, 1.0), soft=2)
    pane((0.0, -0.94, 0.34), 60, 6, 2.6, (1.0, 0.20, 0.14), soft=4)
    image = bpy.data.images.new("room", wide, high, float_buffer=True)
    pixels = np.concatenate([light, np.ones((high, wide, 1))], 2)
    image.pixels.foreach_set(pixels.astype(np.float32).ravel())
    return image


# Stuffs -------------------------------------------------------------------------------------

# Colours as light sees them: linear, not as written in a picture.
SILVER = (0.60, 0.565, 0.54)
IRON = (0.046, 0.043, 0.045)
BRONZE = (0.165, 0.104, 0.068)
GOLD = (0.62, 0.40, 0.20)
BLACK = (0.012, 0.009, 0.009)


def _nodes(name):
    own = bpy.data.materials.new(name)
    own.use_nodes = True
    tree = own.node_tree
    return own, tree, tree.nodes["Principled BSDF"]


def _mix(tree, share, a, b):
    """The colour between `a` and `b`, each a colour or the output of a node."""
    mix = tree.nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    for name, own in (("A", a), ("B", b)):
        if isinstance(own, tuple):
            mix.inputs[name].default_value = (*own, 1)
        else:
            tree.links.new(own, mix.inputs[name])
    tree.links.new(share, mix.inputs["Factor"])
    return mix.outputs["Result"]


def metal(name, body, edge=None, dark=BLACK, rough=0.25, spot=14.0, worn=0.5, hollow=3.0,
          patina=0.3, shiny=1.0, turn=0):
    """Old metal: black in its hollows and spotted with patina. Where a relief is worn, on its
    edges, it shows `edge`. `spot` and `hollow` say how large spots and hollows are, in points."""
    own, tree, shader = _nodes(name)
    add, link = tree.nodes.new, tree.links.new
    shader.inputs["Metallic"].default_value = shiny
    place = add("ShaderNodeTexCoord").outputs["Object"]
    if turn:
        elsewhere = add("ShaderNodeVectorMath")
        elsewhere.inputs[1].default_value = (turn * 71.0, turn * 37.0, 0)
        link(place, elsewhere.inputs[0])
        place = elsewhere.outputs["Vector"]
    noise = add("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 1 / spot
    noise.inputs["Detail"].default_value = 9
    noise.inputs["Roughness"].default_value = 0.62
    link(place, noise.inputs["Vector"])
    spots = add("ShaderNodeMapRange")
    spots.inputs["From Min"].default_value = worn - 0.16
    spots.inputs["From Max"].default_value = worn + 0.10
    link(noise.outputs["Fac"], spots.inputs["Value"])
    color = _mix(tree, spots.outputs["Result"], tuple(v * patina for v in body), body)
    if edge:
        wear = add("ShaderNodeAttribute")
        wear.attribute_name = "wear"
        # What is worn is worn unevenly.
        uneven = add("ShaderNodeMath")
        uneven.operation = "MULTIPLY_ADD"
        uneven.inputs[1].default_value = 4.2
        uneven.inputs[2].default_value = -1.35
        link(noise.outputs["Fac"], uneven.inputs[0])
        much = add("ShaderNodeMath")
        much.operation, much.use_clamp = "MULTIPLY", True
        link(wear.outputs["Fac"], much.inputs[0])
        link(uneven.outputs[0], much.inputs[1])
        color = _mix(tree, much.outputs[0], color, edge)
    shut = add("ShaderNodeAmbientOcclusion")
    shut.inputs["Distance"].default_value = hollow
    shut.samples = 8
    curve = add("ShaderNodeMath")
    curve.operation = "POWER"
    curve.inputs[1].default_value = 1.7
    link(shut.outputs["AO"], curve.inputs[0])
    link(_mix(tree, curve.outputs[0], dark, color), shader.inputs["Base Color"])
    dull = add("ShaderNodeMapRange")
    dull.inputs["To Min"].default_value = min(rough + 0.24, 1.0)
    dull.inputs["To Max"].default_value = max(rough - 0.04, 0.02)
    link(noise.outputs["Fac"], dull.inputs["Value"])
    link(dull.outputs["Result"], shader.inputs["Roughness"])
    fine = add("ShaderNodeTexNoise")
    fine.inputs["Scale"].default_value = 6 / spot
    fine.inputs["Detail"].default_value = 6
    link(place, fine.inputs["Vector"])
    bump = add("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.10
    bump.inputs["Distance"].default_value = 0.4
    link(fine.outputs["Fac"], bump.inputs["Height"])
    link(bump.outputs["Normal"], shader.inputs["Normal"])
    return own


def silver():
    return metal("silver", SILVER, rough=0.22)


def iron():
    return metal("iron", IRON, BRONZE, rough=0.38)


def gilded(turn=0):
    """Dark iron that keeps some gold on its edges. Another `turn` has its patina elsewhere."""
    return metal("gilded", (0.030, 0.027, 0.029), (0.30, 0.205, 0.115), rough=0.34, spot=9.0,
                 turn=turn)


def old_gold():
    """Gold that nobody has polished for a long time."""
    return metal("old gold", (0.20, 0.135, 0.075), (0.62, 0.45, 0.27), rough=0.32, spot=8.0)


def gold():
    return metal("gold", GOLD, rough=0.28, patina=0.35)


def enamel(color=(0.055, 0.0022, 0.0035), rough=0.32, spots=0.35, coat=0.4, shine=0.5):
    own, tree, shader = _nodes("enamel")
    add, link = tree.nodes.new, tree.links.new
    shader.inputs["Roughness"].default_value = rough
    shader.inputs["Coat Weight"].default_value = coat
    shader.inputs["Specular IOR Level"].default_value = shine
    shader.inputs["Coat Roughness"].default_value = 0.12
    place = add("ShaderNodeTexCoord").outputs["Object"]
    noise = add("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 0.09
    noise.inputs["Detail"].default_value = 6
    link(place, noise.inputs["Vector"])
    range_ = add("ShaderNodeMapRange")
    range_.inputs["From Min"].default_value = 0.34
    range_.inputs["From Max"].default_value = 0.66
    link(noise.outputs["Fac"], range_.inputs["Value"])
    color = _mix(tree, range_.outputs["Result"], tuple(v * spots for v in color), color)
    shut = add("ShaderNodeAmbientOcclusion")
    shut.inputs["Distance"].default_value = 4.0
    link(_mix(tree, shut.outputs["AO"], (0.01, 0.001, 0.001), color),
         shader.inputs["Base Color"])
    return own


def gem(color=(0.24, 0.002, 0.005)):
    own, _, shader = _nodes("gem")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = 0.04
    shader.inputs["Transmission Weight"].default_value = 0.7
    shader.inputs["IOR"].default_value = 1.76
    shader.inputs["Coat Weight"].default_value = 0.4
    return own


def night_glass():
    """Glass so dark that only the room in it is seen."""
    own, _, shader = _nodes("night")
    shader.inputs["Base Color"].default_value = (0.010, 0.005, 0.006, 1)
    shader.inputs["Roughness"].default_value = 0.10
    shader.inputs["Specular IOR Level"].default_value = 0.22
    return own


def wax():
    own, tree, shader = _nodes("wax")
    shader.inputs["Base Color"].default_value = (0.095, 0.003, 0.004, 1)
    shader.inputs["Roughness"].default_value = 0.36
    shader.inputs["Subsurface Weight"].default_value = 0.35
    shader.inputs["Subsurface Radius"].default_value = (3.0, 0.3, 0.2)
    shader.inputs["Coat Weight"].default_value = 0.25
    shader.inputs["Coat Roughness"].default_value = 0.2
    return own


def hole():
    """Nothing: no light comes back from it."""
    own, _, shader = _nodes("hole")
    shader.inputs["Base Color"].default_value = (0.001, 0.0005, 0.0005, 1)
    shader.inputs["Specular IOR Level"].default_value = 0
    shader.inputs["Roughness"].default_value = 1
    return own


def slate():
    """Dark stone without shine, with a fine grain."""
    own, tree, shader = _nodes("slate")
    place = tree.nodes.new("ShaderNodeTexCoord").outputs["Object"]
    noise = tree.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 0.35
    noise.inputs["Detail"].default_value = 8
    noise.inputs["Roughness"].default_value = 0.7
    tree.links.new(place, noise.inputs["Vector"])
    color = _mix(tree, noise.outputs["Fac"], (0.006, 0.006, 0.006), (0.017, 0.0165, 0.0165))
    tree.links.new(color, shader.inputs["Base Color"])
    shader.inputs["Roughness"].default_value = 0.62
    shader.inputs["Specular IOR Level"].default_value = 0.3
    return own


def plain(name, color, rough=0.5, metallic=0.0):
    own, _, shader = _nodes(name)
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = rough
    shader.inputs["Metallic"].default_value = metallic
    return own


# Wires --------------------------------------------------------------------------------------


def wire(points, radii, stuff, closed=False, fine=20, order=4):
    """A tube through `points` (x, y, z) that is as thick at each as `radii` says."""
    data = bpy.data.curves.new("wire", "CURVE")
    data.dimensions, data.bevel_depth, data.bevel_resolution = "3D", 1, 7
    data.resolution_u, data.use_fill_caps = fine, True
    spline = data.splines.new("NURBS")
    spline.points.add(len(points) - 1)
    spline.order_u = min(order, len(points))
    spline.use_endpoint_u, spline.use_cyclic_u = not closed, closed
    for own, place, radius in zip(spline.points, points, radii):
        own.co, own.radius = (*place, 1), radius
    thing = bpy.data.objects.new("wire", data)
    bpy.context.scene.collection.objects.link(thing)
    data.materials.append(stuff)
    return thing


def polar(angle, far, high=0.0):
    """A place at an angle, clockwise from the top, in turns of a circle."""
    turn = angle * math.tau
    return (math.sin(turn) * far, math.cos(turn) * far, high)


def ball(place, radius, stuff, flat=1.0):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=radius, location=place, segments=128,
                                         ring_count=64)
    own = bpy.context.object
    own.scale.z = flat
    bpy.ops.object.shade_smooth()
    own.data.materials.append(stuff)
    return own


def stone(place, radius, stuff, sides=8, high=0.55, table=0.5, stretch=1.0, turn=0.0):
    """A cut stone: a table, two rings of facets that lean, and a girdle."""
    rings = [(1.0, 0.0), (0.98, high * 0.18), (0.76, high * 0.66), (table, high)]
    points, faces = [], []
    for index, (far, up) in enumerate(rings):
        half = 0.5 if index == 2 else 0.0
        for side in range(sides):
            angle = (side + half) / sides * math.tau + turn
            points.append((place[0] + math.cos(angle) * far * radius,
                           place[1] + math.sin(angle) * far * radius * stretch,
                           place[2] + up * radius))
    for level in range(len(rings) - 1):
        for side in range(sides):
            after = (side + 1) % sides
            a, b = level * sides + side, level * sides + after
            c, d = a + sides, b + sides
            if level == 0:
                faces.append((a, b, d, c))
            elif level == 1:
                faces += [(a, b, c), (b, d, c)]
            else:
                faces += [(a, d, c), (a, b, d)]
    faces.append(tuple(3 * sides + side for side in range(sides)))
    faces.append(tuple(reversed(range(sides))))
    data = bpy.data.meshes.new("stone")
    data.from_pydata(points, [], faces)
    own = bpy.data.objects.new("stone", data)
    bpy.context.scene.collection.objects.link(own)
    data.materials.append(stuff)
    return own


# Outlines -----------------------------------------------------------------------------------


class Pen:
    """Draws an outline point by point. `y` points up."""

    def __init__(self, x, y):
        self.points = [(x, y)]

    def line(self, *places):
        self.points += places
        return self

    def curve(self, a, b, to, parts=20):
        start = self.points[-1]
        for part in range(1, parts + 1):
            t = part / parts
            rest = 1 - t
            self.points.append(tuple(
                rest**3 * start[axis] + 3 * rest * rest * t * a[axis]
                + 3 * rest * t * t * b[axis] + t**3 * to[axis] for axis in (0, 1)))
        return self

    def mirrored(self, axis=0):
        """With its mirror image at the line where x (or y) is 0."""
        flip = (lambda p: (-p[0], p[1])) if axis == 0 else (lambda p: (p[0], -p[1]))
        return self.points + [flip(point) for point in reversed(self.points)]


def moved(points, by=(0, 0), turn=0.0, size=1.0, flip=False):
    """`turn` is clockwise and in turns of a circle."""
    sin, cos = math.sin(-turn * math.tau), math.cos(-turn * math.tau)
    out = []
    for x, y in points:
        x = -x if flip else x
        x, y = x * size, y * size
        out.append((x * cos - y * sin + by[0], x * sin + y * cos + by[1]))
    return out


def circle(radius, middle=(0, 0), parts=180, stretch=1.0):
    return [(middle[0] + math.sin(i / parts * math.tau) * radius,
             middle[1] + math.cos(i / parts * math.tau) * radius * stretch) for i in range(parts)]


def box(left, bottom, right, top):
    return [(left, bottom), (right, bottom), (right, top), (left, top)]


def leaf(start, end, bow, wide, tip=0.35):
    """A blade that leaves `start` with a round foot and ends in a point: `bow` is how far its
    middle stands to the left of the straight way, `wide` how thick it is."""
    (ax, ay), (bx, by) = start, end
    long = math.hypot(bx - ax, by - ay)
    along, left = ((bx - ax) / long, (by - ay) / long), (-(by - ay) / long, (bx - ax) / long)
    sides = ([], [])
    for part in range(41):
        share = part / 40
        out = bow * 4 * share * (1 - share)
        thick = wide / 2 * min(1, (share / 0.12) ** 0.5) * (1 - share ** (1 / tip)) ** 0.8
        for side, own in zip((1, -1), sides):
            off = out + side * thick
            own.append((ax + along[0] * share * long + left[0] * off,
                        ay + along[1] * share * long + left[1] * off))
    return sides[0] + sides[1][::-1]


def filled(shape, much):
    """`shape` with its inner corners filled, as where metal ran together."""
    return shape.buffer(much).buffer(-2 * much).buffer(much).union(shape)


def scroll(start, heading, size, turns=1.35, hand=1, parts=60, tight=0.12):
    """A spiral that begins at `start` going along `heading` (radians, 0 is right) and rolls in,
    to the left with `hand` 1 and to the right with -1."""
    x, y = start
    points = [(x, y)]
    length = size * 3.6
    for part in range(parts):
        share = part / parts
        # It turns the faster the further in it is.
        heading += hand * turns * math.tau * (0.35 + 1.3 * share) / parts
        step = length / parts * (1 - share * (1 - tight))
        x, y = x + math.cos(heading) * step, y + math.sin(heading) * step
        points.append((x, y))
    return points


# Reliefs ------------------------------------------------------------------------------------


class Relief:
    """A height for every place of a rectangle, and less than 0 where there is nothing."""

    def __init__(self, left, bottom, right, top, fine):
        """`fine` is how many places there are for one unit."""
        self.left, self.bottom, self.fine = left, bottom, fine
        self.columns = int(round((right - left) * fine)) + 1
        self.rows = int(round((top - bottom) * fine)) + 1
        self.x = np.linspace(left, right, self.columns)[None, :]
        self.y = np.linspace(bottom, top, self.rows)[:, None]
        self.high = np.full((self.rows, self.columns), -1.0)

    def inside(self, *outlines):
        """How far every place is from the edge: more than 0 inside, and an outline in another is
        a hole."""
        # Drawn four times as fine, so that the distance is smooth.
        more = 4
        size = (self.columns * more, self.rows * more)
        mask = np.zeros((size[1], size[0]), bool)
        for own in outlines:
            picture = Image.new("L", size, 0)
            ImageDraw.Draw(picture).polygon(
                [(((x - self.left) * self.fine + 0.5) * more,
                  ((y - self.bottom) * self.fine + 0.5) * more) for x, y in own], fill=1)
            mask ^= np.asarray(picture, bool)
        far = ndimage.distance_transform_edt(mask) - ndimage.distance_transform_edt(~mask)
        far = far.reshape(self.rows, more, self.columns, more).mean((1, 3))
        return far / (more * self.fine)

    def plate(self, far, bevel, high, base=0.0, shape="round"):
        """Metal where `far` is more than 0, that rises to `high` over `bevel` from its edge."""
        share = np.clip(far / bevel, 0, 1)
        if shape == "round":
            share = np.sqrt(1 - (1 - share) ** 2)
        elif shape == "hollow":
            share = 1 - np.sqrt(1 - share**2)
        self.high = np.maximum(self.high, np.where(far > 0, base + high * share, -1.0))

    def sink(self, far, bevel, floor):
        """Takes the metal down to `floor` where `far` is more than 0."""
        share = np.clip(far / bevel, 0, 1)
        own = np.minimum(self.high, self.high + (floor - self.high) * share)
        self.high = np.where((far > 0) & (self.high >= 0), np.maximum(own, 0), self.high)

    def hole(self, far):
        self.high = np.where(far > 0, -1.0, self.high)

    def add(self, much):
        """Adds to the metal that is there, or takes away from it."""
        self.high = np.where(self.high >= 0, np.maximum(self.high + much, 0.0), self.high)

    def bead(self, far, width, high):
        """A round moulding where `far` is 0."""
        self.add(high * np.sqrt(np.clip(1 - (far / width) ** 2, 0, 1)))

    def groove(self, far, width, deep):
        """An engraved line where `far` is 0."""
        self.add(-deep * np.clip(1 - np.abs(far) / width, 0, 1))

    def rope(self, path, width, high, base=0.0, taper=(1.0, 1.0), round_=True):
        """A stem of its own along a path, `taper` as thick at its two ends."""
        far, share = self._along(path)
        thick = width * np.interp(share, np.linspace(0, 1, len(taper)), taper)
        own = np.clip(1 - far / np.maximum(thick, 1e-9), 0, 1)
        if round_:
            own = np.sqrt(1 - (1 - own) ** 2)
        there = far < thick
        self.high = np.maximum(self.high, np.where(there, base + high * own * thick / width, -1.0))

    def stroke(self, path, width, taper=(0.0, 1.0, 1.0, 0.0)):
        """From 0 to 1 in the middle of a stroke."""
        far, share = self._along(path)
        thick = width * np.interp(share, np.linspace(0, 1, len(taper)), taper)
        return np.clip(1 - far / np.maximum(thick, 1e-9), 0, 1)

    def _along(self, path):
        """How far every place is from a path, and how far along it is there."""
        path = np.asarray(path, float)
        steps = np.hypot(*np.diff(path, axis=0).T)
        whole, gone = steps.sum(), 0.0
        far = np.full(self.high.shape, np.inf)
        share = np.zeros(self.high.shape)
        for a, b, step in zip(path[:-1], path[1:], steps):
            if step == 0:
                continue
            along = (b - a) / step
            x, y = self.x - a[0], self.y - a[1]
            at = np.clip(x * along[0] + y * along[1], 0, step)
            own = np.hypot(x - at * along[0], y - at * along[1])
            near = own < far
            far = np.where(near, own, far)
            share = np.where(near, (gone + at) / whole, share)
            gone += step
        return far, share

    def soften(self, places):
        """Takes the sharpness off, as wear does."""
        there = self.high >= 0
        weight = ndimage.gaussian_filter(there.astype(float), places)
        own = ndimage.gaussian_filter(np.where(there, self.high, 0.0), places)
        self.high = np.where(there, own / np.maximum(weight, 1e-6), -1.0)

    def dent(self, much, size, seed=1):
        """Makes it a little uneven, as a hammer or weather does."""
        self.add(much * rough(self.high.shape, size * self.fine, seed))

    def mesh(self, stuff, at=0.0, wear=1.2, worn=1.0):
        """The relief as a thing, standing at the height `at`. Its attribute `wear` says how much
        a place sticks out of what is around it within `wear` points."""
        there = self.high >= 0
        around = ndimage.gaussian_filter(np.maximum(self.high, 0.0), wear * self.fine)
        out = (self.high - around) / (wear * 0.5) * worn
        number = np.full(there.shape, -1)
        number[there] = np.arange(there.sum())
        rows, columns = np.nonzero(there)
        points = np.stack([self.x[0, columns], self.y[rows, 0], self.high[there] + at], 1)
        a, b = number[:-1, :-1], number[:-1, 1:]
        c, d = number[1:, 1:], number[1:, :-1]
        whole = (a >= 0) & (b >= 0) & (c >= 0) & (d >= 0)
        faces = np.stack([a[whole], b[whole], c[whole], d[whole]], 1)
        data = bpy.data.meshes.new("relief")
        data.vertices.add(len(points))
        data.vertices.foreach_set("co", points.ravel())
        data.loops.add(faces.size)
        data.loops.foreach_set("vertex_index", faces.ravel())
        data.polygons.add(len(faces))
        data.polygons.foreach_set("loop_start", np.arange(0, faces.size, 4))
        data.polygons.foreach_set("loop_total", np.full(len(faces), 4))
        data.polygons.foreach_set("use_smooth", np.ones(len(faces), bool))
        data.update()
        attribute = data.attributes.new("wear", "FLOAT", "POINT")
        attribute.data.foreach_set("value", np.clip(out[there], 0, 1).astype(np.float32))
        own = bpy.data.objects.new("relief", data)
        bpy.context.scene.collection.objects.link(own)
        data.materials.append(stuff)
        return own


def rough(shape, size, seed=1):
    """Soft noise from -1 to 1."""
    noise = np.random.default_rng(seed).normal(size=shape)
    noise = ndimage.gaussian_filter(noise, size, mode="wrap")
    return noise / np.abs(noise).max()


# Pictures -----------------------------------------------------------------------------------


def render(name, left, bottom, right, top, wide, samples=160, fade=(0, 0, 0, 0)):
    """Draws what lies in a rectangle to `<name>.png`, `wide` pixels wide. `fade` is how far it
    grows clear towards its left, bottom, right and top, where it lies over another piece."""
    own = bpy.context.scene
    size = 1.0
    if DRAFT:
        size, samples = DRAFT, 24
    own.cycles.samples = samples
    width, height = right - left, top - bottom
    own.render.resolution_x = max(1, round(wide * size))
    own.render.resolution_y = max(1, round(wide * size * height / width))
    lens = bpy.data.cameras.new("eye")
    lens.type, lens.ortho_scale = "ORTHO", max(width, height)
    eye = bpy.data.objects.new("eye", lens)
    eye.location = ((left + right) / 2, (bottom + top) / 2, 500)
    lens.clip_end = 1000
    own.collection.objects.link(eye)
    own.camera = eye
    path = os.path.join(OUT, name + ".png")
    own.render.image_settings.color_mode = "RGBA"
    own.render.filepath = path
    bpy.ops.render.render(write_still=True)
    picture = np.asarray(Image.open(path).convert("RGBA")).astype(float)
    rows, columns = np.mgrid[0:picture.shape[0], 0:picture.shape[1]]
    points = picture.shape[1] / width
    ends = (columns, picture.shape[0] - 1 - rows, picture.shape[1] - 1 - columns, rows)
    for far, end in zip(fade, ends):
        if far:
            picture[..., 3] *= np.clip((end + 0.5) / (far * points), 0, 1)
    # What cannot be seen has no colour, and takes no room in the file.
    picture[picture[..., 3] < 1.5] = 0
    Image.fromarray((picture + 0.5).astype(np.uint8), "RGBA").save(path, optimize=True)
    print("made", path, file=sys.stderr)
