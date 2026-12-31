"""Red glass, the same wherever there is any: nearly black at its edge, lit from inside at its
lower right, with fine cracks that glow and one sharp window of light at its upper left.

It is painted from the distance to its edge and not rendered, so that a stone of 8 points can be
read as well as one of 80."""

import os

import numpy as np
from PIL import Image
from scipy import ndimage
from scipy.spatial import cKDTree

import smith

# What lies behind a stone that is set once and for all. Others get their colour from the program.
RED = (214, 24, 20)
GLINT = (255, 230, 220)


def cracks(shape, points, seed, coarse=1.0):
    """Lines like those in a stone that was cooled too fast: thin, nearly straight, and they meet.
    They are the borders between the places that are nearest to one of many points, which lie `coarse`
    times as far apart as in a small stone."""
    pick = np.random.default_rng(seed)
    y, x = np.mgrid[0:shape[0], 0:shape[1]] / points
    x = x + 1.1 * smith.rough(shape, 2.5 * points, seed + 1)
    y = y + 1.1 * smith.rough(shape, 2.5 * points, seed + 2)
    own = np.zeros(shape)
    for size, much in ((8.0, 1.0), (4.5, 0.6)):
        many = max(4, int(shape[0] * shape[1] / (points * size * coarse) ** 2))
        seeds = pick.uniform((0, 0), (shape[1] / points, shape[0] / points), (many, 2))
        near, _ = cKDTree(seeds).query(np.stack([x, y], -1), 2)
        own = np.maximum(own, much * np.exp(-(((near[..., 1] - near[..., 0]) / 0.24) ** 2)))
    where = smith.rough(shape, 4 * points, seed + 7) * 0.5 + 0.5
    return own * np.clip(where * 2.4 - 0.8, 0, 1)


def stone(inside, points, deep, seed=1, window=1.0, coarse=1.0):
    """The shade and the light of glass, as a picture that lies over its colour. `inside` is how
    many units a place is from the edge, `points` how many places there are for a unit, and `deep`
    how far it is from the edge to the middle of a stone."""
    share = np.clip(inside / deep, 0, 1)
    dome = ndimage.gaussian_filter(np.sqrt(1 - (1 - share) ** 2), 0.5 * points)
    slope_y, slope_x = np.gradient(dome)
    # From -1 where a place looks away from the lamp to 1 where it looks at it.
    lit = np.clip((slope_x * 0.62 + slope_y * 0.78) * deep * points * 0.8, -1, 1)
    clouds = smith.rough(inside.shape, deep * 0.55 * points, seed + 3)
    glow = 0.40 + 0.55 * np.clip(-lit, 0, 1) - 0.26 * np.clip(lit, 0, 1) + 0.20 * clouds
    glow += 0.45 * np.clip(-lit, 0, 1) * np.clip(clouds * 2, 0, 1)
    glow += 0.42 * cracks(inside.shape, points, seed, coarse) * np.clip(1.0 - lit, 0.1, 1.4)
    edge = np.clip(inside / (deep * 0.34), 0, 1) ** 1.3
    shade = np.clip(glow, 0.05, 1) * edge
    # The hottest places are nearly white.
    hot = np.clip((shade - 0.80) / 0.35, 0, 1) * 0.30
    # The window is only where the glass looks straight at the lamp.
    faces = (slope_x * 0.62 + slope_y * 0.78) / (np.hypot(slope_x, slope_y) + 1e-6)
    pane = np.clip((faces - 0.86) / 0.10, 0, 1) * np.clip((share - 0.20) / 0.06, 0, 1)
    light = np.maximum(hot, 0.85 * window * pane * np.clip((0.70 - share) / 0.35, 0, 1))
    solid = (1 - shade * (1 - light)) * (inside > -0.2)
    out = np.zeros((*inside.shape, 4))
    out[..., :3] = np.clip(light / np.maximum(solid, 1e-6), 0, 1)[..., None] * GLINT
    out[..., 3] = solid * 255
    return out


def smaller(own, fine):
    """The picture `fine` times smaller, each place weighed by how solid it is."""
    high, wide = own.shape[0] // fine, own.shape[1] // fine
    own = own[:high * fine, :wide * fine].copy()
    own[..., :3] *= own[..., 3:]
    own = own.reshape(high, fine, wide, fine, 4).mean((1, 3))
    own[..., :3] /= np.maximum(own[..., 3:], 1e-6)
    own[own[..., 3] < 1.5] = 0
    return Image.fromarray((np.clip(own, 0, 255) + 0.5).astype(np.uint8), "RGBA")


def places(left, bottom, right, top, points):
    """Where every place of a picture of this rectangle is."""
    rows, columns = np.mgrid[0:round((top - bottom) * points), 0:round((right - left) * points)]
    return left + (columns + 0.5) / points, top - (rows + 0.5) / points


def set_in(name, room, inside, deep, seed=1, fine=4, color=RED, under=False, change=None,
           coarse=1.0):
    """Sets stones into the finished picture `name` of the rectangle `room`, or lays them `under`
    it. `inside` maps the places x and y to how far they are in a stone, and `change` may do
    something to their colours."""
    path = os.path.join(smith.OUT, name + ".png")
    metal = Image.open(path).convert("RGBA")
    points = metal.width / (room[2] - room[0]) * fine
    x, y = places(*room, points)
    far = inside(x, y)
    own = stone(far, points, deep, seed, coarse=coarse)
    solid = own[..., 3:] / 255
    own[..., :3] = own[..., :3] * solid + np.array(color) * (1 - solid)
    if change:
        own[..., :3] = change(own[..., :3], x, y)
    own[..., 3] = 255 * np.clip(far * points / fine + 0.5, 0, 1)
    layers = [metal, smaller(own, fine)][::-1 if under else 1]
    layers[0].alpha_composite(layers[1])
    layers[0].save(path, optimize=True)


def ellipse(x, y, middle, radii):
    """About how far a place is inside an ellipse."""
    return (1 - np.hypot((x - middle[0]) / radii[0], (y - middle[1]) / radii[1])) * min(radii)


def pane(name, wide, high, inside, points=2, fine=4):
    """A long pane for a button. It has a horizon: dark above it, and below it light that rises
    from the foot."""
    count = points * fine
    x, y = places(-wide / 2, -high / 2, wide / 2, high / 2, count)
    far = inside(x, y)
    top, foot = y[far > 0].max(), y[far > 0].min()
    down = np.clip((top - y) / (top - foot), 0, 1)
    steps = [0, 0.10, 0.44, 0.50, 0.78, 1.0]
    colors = [(26, 6, 6), (48, 11, 10), (58, 12, 11), (92, 14, 12), (128, 20, 16), (176, 32, 24)]
    own = np.stack([np.interp(down, steps, [c[k] for c in colors]) for k in range(3)], -1)
    clouds = smith.rough(far.shape, 5 * count, 5)
    lines = cracks(far.shape, count, 9) * np.interp(down, [0.45, 0.8], [0.05, 0.30])
    own = own * (1 + 0.22 * clouds + 1.2 * lines)[..., None]
    own *= (np.clip(far / 3.4, 0, 1) ** 0.7 * 0.9 + 0.1)[..., None]
    # The light of the room along its upper edge.
    glint = np.exp(-(((far - 1.7) / 0.45) ** 2)) * np.clip((0.10 - down) / 0.05, 0, 1)
    own = own + (np.array((226, 120, 104)) - own) * (0.62 * glint)[..., None]
    solid = np.clip(far * points + 0.5, 0, 1) * 255
    picture = smaller(np.concatenate([own, solid[..., None]], -1), fine)
    picture.save(os.path.join(smith.OUT, name + ".png"), optimize=True)
