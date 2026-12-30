"""Makes the pictures of the theme. All of it is drawn here for Bloodshare: shapes become a relief,
and the relief is lit from the upper left.

    pip install numpy scipy pillow
    python crates/app/art/make.py [name of a picture ...]
"""

import math
import pathlib
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as nd

HERE = pathlib.Path(__file__).parent
OUT = 2  # pixels to a point
S = 6  # while drawing
RNG = np.random.default_rng(1897)

BRONZE = [(0, 0x0B0705), (0.25, 0x2B1B10), (0.5, 0x5F4026), (0.72, 0xA07848), (0.9, 0xDDBB84), (1, 0xFFF0CF)]
BLOOD = [(0, 0x120003), (0.3, 0x4A0610), (0.55, 0x98101F), (0.8, 0xD8283A), (0.95, 0xFF8A80), (1, 0xFFE9E0)]
IRON = [(0, 0x050404), (0.35, 0x15110F), (0.7, 0x2C2420), (0.92, 0x54463C), (1, 0x8A7868)]


def ramp(stops, t):
    at = [s[0] for s in stops]
    return np.stack([np.interp(t, at, [(s[1] >> n) & 255 for s in stops]) for n in (16, 8, 0)], -1)


def grain(shape, sigma, wrap=False):
    g = nd.gaussian_filter(RNG.standard_normal(shape), sigma, mode="wrap" if wrap else "reflect")
    return g / g.std()


class Work:
    """A piece of `w` by `h` points. Each part is laid over the ones before."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.rgb = np.zeros((h * S, w * S, 3))
        self.a = np.zeros((h * S, w * S))

    def mask(self, draw):
        im = Image.new("L", (self.w * S, self.h * S))
        draw(Pen(ImageDraw.Draw(im)))
        return np.asarray(im) > 127

    def part(self, mask, bevel, stops=BRONZE, hollow=0.0, wear=0.05, dim=1.0, shadow=0.7):
        """A raised part with a round edge `bevel` points wide; `hollow` sinks its middle."""
        d = nd.distance_transform_edt(mask) / S
        t = np.clip(d / bevel, 0, 1)
        h = np.sqrt(1 - (1 - t) ** 2) * bevel
        h -= hollow * np.clip((d - bevel) / bevel, 0, 1)
        h = nd.gaussian_filter(h, S * 0.18)
        gy, gx = np.gradient(h * S)
        up = 1 / np.sqrt(gx**2 + gy**2 + 1)
        nx, ny = -gx * up, -gy * up
        lit = np.clip(nx * -0.42 + ny * -0.68 + up * 0.6, 0, 1)
        shine = np.clip(nx * -0.25 + ny * -0.45 + up * 0.86, 0, 1) ** 26
        tone = 0.1 + 0.5 * lit + 0.36 * shine
        if wear:
            tone += wear * grain(tone.shape, S * 0.35) * 0.5 + wear * grain(tone.shape, S * 2.2) * 0.6
        self.lay(mask, ramp(stops, np.clip(tone * dim, 0, 1)), shadow)
        return self

    def lay(self, mask, rgb, shadow=0.0):
        if shadow:
            under = nd.gaussian_filter(np.roll(mask.astype(float), (S, 0), (0, 1)), S * 1.1)
            under = under * shadow * (self.a > 0)
            self.rgb *= (1 - under)[..., None]
        m = nd.gaussian_filter(mask.astype(float), 0.6)
        total = m + self.a * (1 - m)
        mix = np.divide(m, total, out=np.zeros_like(m), where=total > 0)[..., None]
        self.rgb = rgb * mix + self.rgb * (1 - mix)
        self.a = total

    def image(self):
        full = np.dstack([self.rgb * self.a[..., None], self.a * 255])
        k = S // OUT
        small = full.reshape(self.h * OUT, k, self.w * OUT, k, 4).mean((1, 3))
        a = small[..., 3:] / 255
        small[..., :3] = np.divide(small[..., :3], a, out=np.zeros_like(small[..., :3]), where=a > 0)
        return Image.fromarray(np.clip(small, 0, 255).round().astype("u1"), "RGBA")


class Pen:
    def __init__(self, d):
        self.d = d

    def poly(self, points):
        self.d.polygon([(x * S, y * S) for x, y in points], fill=255)

    def disc(self, x, y, r, fill=255):
        self.d.ellipse([(x - r) * S, (y - r) * S, (x + r) * S, (y + r) * S], fill=fill)

    def ring(self, x, y, r, w):
        self.disc(x, y, r + w / 2)
        self.disc(x, y, r - w / 2, 0)

    def rect(self, x0, y0, x1, y1, fill=255):
        self.d.rectangle([x0 * S, y0 * S, x1 * S - 1, y1 * S - 1], fill=fill)

    def limb(self, points, w0, w1):
        """A line that goes from `w0` wide to `w1`."""
        for (x0, y0), (x1, y1), i in zip(points, points[1:], range(len(points))):
            for j in range(6):
                t = j / 6
                w = w0 + (w1 - w0) * (i + t) / (len(points) - 1)
                self.disc(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, max(w / 2, 0.15))


def arch(x, w, top, foot, n=24):
    s = top + w * math.sqrt(0.75)
    left = [(x, foot)]
    for i in range(n + 1):
        a = i / n * math.pi / 3
        left.append((x + w - w * math.cos(a), s - w * math.sin(a)))
    return left + [(2 * x + w - a, b) for a, b in reversed(left[:-1])]


def drop(x, top, r):
    foot = top + r * 2.6
    turn = [math.radians(a) for a in range(-30, 211, 6)]
    return [(x, top)] + [(x + r * math.cos(a), foot - r + r * math.sin(a)) for a in turn]


def bend(p0, p1, p2, n=30):
    out = []
    for i in range(n + 1):
        t = i / n
        out.append(tuple((1 - t) ** 2 * a + 2 * t * (1 - t) * b + t * t * c for a, b, c in zip(p0, p1, p2)))
    return out


def thorns(pen, points, size, every, side):
    for i in range(every, len(points) - 2, every):
        (x0, y0), (x1, y1) = points[i - 1], points[i + 1]
        n = math.hypot(x1 - x0, y1 - y0)
        dx, dy = (x1 - x0) / n, (y1 - y0) / n
        x, y = points[i]
        tip = (x + (dx * 0.8 - dy * side) * size, y + (dy * 0.8 + dx * side) * size)
        pen.poly([(x - dx * size * 0.35, y - dy * size * 0.35), tip, (x + dx * size * 0.35, y + dy * size * 0.35)])


def gem(work, x, y, r):
    work.part(work.mask(lambda p: p.disc(x, y, r + 2.2)), 1.6)
    work.part(work.mask(lambda p: p.disc(x, y, r + 0.3)), 0.6, IRON, wear=0)
    work.part(work.mask(lambda p: p.disc(x, y, r - 0.4)), r * 0.95, BLOOD, wear=0, shadow=0)


def ground():
    """Dark stone that goes on without a seam."""
    n = 1024
    t = sum(grain((n, n), s, True) * k for s, k in ((90, 1.5), (34, 1.0), (9, 0.6), (1.2, 0.7)))
    t = 21 + t * 1.25
    dark = np.zeros((n, n))
    for _ in range(7):
        im = Image.new("L", (n * 3, n * 3))
        d = ImageDraw.Draw(im)

        def crack(x, y, turn, length, width):
            while length > 0:
                step = RNG.uniform(5, 16)
                turn += RNG.normal(0, 0.42)
                to = x + math.cos(turn) * step, y + math.sin(turn) * step
                d.line([x, y, *to], fill=int(255 * min(1, 0.35 + width / 3)), width=max(1, round(width)))
                (x, y), length = to, length - step
                if length > 60 and RNG.random() < 0.07:
                    crack(x, y, turn + RNG.choice([-1, 1]) * RNG.uniform(0.5, 1.1), length * 0.45, width * 0.6)
                width *= 0.985

        crack(*(n + RNG.uniform(0, n, 2)), RNG.uniform(0, 7), RNG.uniform(120, 420), 1.8)
        big = np.asarray(im, float).reshape(3, n, 3, n).sum((0, 2)) / 255
        dark = np.maximum(dark, np.clip(big, 0, 1))
    dark = nd.gaussian_filter(dark, 0.7, mode="wrap")
    t = t * (1 - 0.6 * dark) + 5 * np.roll(dark, (2, 2), (0, 1)) * (1 - dark)
    rgb = np.stack([t * 1.02, t * 0.98, t * 0.99], -1)
    return Image.fromarray(np.clip(rgb, 0, 255).round().astype("u1"), "RGB")


def beam():
    """The rail across the top of the window, which is repeated sideways."""
    w = Work(8, 44)
    w.part(w.mask(lambda p: p.rect(-9, 0, 99, 44)), 1, IRON, wear=0)
    for y, t in ((1, 3), (6.5, 6), (14.5, 2), (27.5, 2), (31.5, 6), (39.5, 3)):
        rail = w.mask(lambda p: p.rect(0, y, 8, y + t))
        # Without ends: the distance is measured downwards only.
        d = np.minimum(np.arange(44 * S) / S - y, y + t - np.arange(44 * S) / S)[:, None]
        h = np.sqrt(np.clip(1 - (1 - np.clip(d / (t / 2), 0, 1)) ** 2, 0, 1)) * t / 2
        g = np.gradient(h[:, 0] * S)[:, None]
        up = 1 / np.sqrt(g**2 + 1)
        lit = np.clip(g * up * 0.7 + up * 0.55, 0, 1)
        tone = np.broadcast_to(0.06 + 0.42 * lit + 0.25 * lit**14, rail.shape)
        w.lay(rail, ramp(BRONZE, tone * (0.72 if t == 6 else 0.9)))
    return w.image()


def plate():
    """Holds the name in the middle of the beam."""
    W, H = 372, 62
    w, c, y = Work(W, H), W / 2, 31
    for s in (-1, 1):
        for up in (-1, 1):
            b = bend((c + s * 104, y + up * 5), (c + s * 142, y + up * 17), (c + s * 184, y + up * 3))
            w.part(w.mask(lambda p: (p.limb(b, 5, 0.8), thorns(p, b, 5.5, 6, s * up))), 1.8)
    body = lambda g: [(c - 98 + g, y), (c - 82 + g * 0.8, y - 17 + g), (c + 82 - g * 0.8, y - 17 + g),
                      (c + 98 - g, y), (c + 82 - g * 0.8, y + 17 - g), (c - 82 + g * 0.8, y + 17 - g)]
    # A crown of three lancets, with a drop in the middle one.
    for x, a, top in ((c - 25, 18, 11), (c + 7, 18, 11), (c - 12, 24, 6.8)):
        w.part(w.mask(lambda p: p.poly(arch(x, a, top, 28))), 1.8)
        w.part(w.mask(lambda p: p.poly(arch(x + 4, a - 8, top + 5, 28))), 0.8, IRON, wear=0)
    w.part(w.mask(lambda p: p.poly(body(0))), 2.6)
    w.part(w.mask(lambda p: p.poly(body(4.5))), 1, IRON, wear=0)
    w.part(w.mask(lambda p: p.poly(body(6))), 5, BLOOD, wear=0.03, dim=0.5)
    w.part(w.mask(lambda p: p.poly(drop(c, 9.5, 1.7))), 2.4, BLOOD, wear=0)
    w.part(w.mask(lambda p: p.poly([(c - 13, y + 16), (c + 13, y + 16), (c, H - 1)])), 2.2)
    for s in (-1, 1):
        gem(w, c + s * 112, y, 8)
    return w.image()


def mirror():
    """The round frame that stands for this computer."""
    N = 200
    w, c, y = Work(N, N), N / 2, 106
    for s in (-1, 1):
        # Two pairs of thorn branches hold it from below.
        for (r, wide, long) in ((88, 6.5, 118), (80, 5, 84)):
            b = [(c + s * r * math.sin(math.radians(a)), y + r * math.cos(math.radians(a))) for a in range(4, long, 3)]
            tip = b[-1]
            b += bend(tip, (tip[0] + s * 5, tip[1] - 9), (tip[0] + s * 1, tip[1] - 20), 6)[1:]
            w.part(w.mask(lambda p: (p.limb(b, wide, 0.8), thorns(p, b, 9, 7, s))), 2.4)
    for x, a, top, foot in ((c - 31, 22, 14, 44), (c + 9, 22, 14, 44), (c - 15, 30, 1, 44)):
        w.part(w.mask(lambda p: p.poly(arch(x, a, top, foot))), 2.4)
        w.part(w.mask(lambda p: p.poly(arch(x + 5, a - 10, top + 8, foot))), 1, IRON, wear=0)
    w.part(w.mask(lambda p: p.poly(drop(c, 14, 4))), 3.6, BLOOD, wear=0)
    w.part(w.mask(lambda p: p.ring(c, y, 70, 17)), 3, IRON, wear=0.04)
    turns = 64
    for i in range(turns):  # a rope of many strands
        a = i / turns * math.tau
        p0 = (c + 65.5 * math.cos(a), y + 65.5 * math.sin(a))
        p1 = (c + 74.5 * math.cos(a + 0.12), y + 74.5 * math.sin(a + 0.12))
        w.part(w.mask(lambda p: p.limb([p0, p1], 5.6, 5.6)), 2.6, shadow=0.5)
    w.part(w.mask(lambda p: p.ring(c, y, 78.5, 3)), 1.4)
    w.part(w.mask(lambda p: p.ring(c, y, 60, 5)), 2.2)
    for i in range(12):
        a = (i + 0.5) / 12 * math.tau
        long = 11 if i % 3 else 7
        point = lambda r, t: (c + r * math.cos(a + t), y + r * math.sin(a + t))
        w.part(w.mask(lambda p: p.poly([point(59, -0.045), point(58 - long, 0), point(59, 0.045)])), 1.2)
    hole = w.mask(lambda p: p.disc(c, y, 57.4))
    keep = w.mask(lambda p: [p.poly([(c + r * math.cos((i + 0.5) / 12 * math.tau + t), y + r * math.sin((i + 0.5) / 12 * math.tau + t))
                                     for r, t in ((60, -0.045), (58 - (11 if i % 3 else 7), 0), (60, 0.045))]) for i in range(12)])
    w.a[hole & ~keep] = 0
    return w.image()


def glass(light):
    """What the mirror shows: darkness, or the red light when somebody is there."""
    N = 118
    n = N * S
    y, x = (np.mgrid[0:n, 0:n] + 0.5) / n * 2 - 1
    r = np.hypot(x, y)
    glow = np.exp(-((x**2 + (y - 0.1) ** 2) / 0.32)) * (0.25 + light)
    smoke = grain((n, n), n / 12) * 0.05 + grain((n, n), n / 30) * 0.02
    tone = np.clip(0.04 + glow * 0.75 + smoke * (0.4 + light), 0, 1) * np.clip(1.25 - r**4, 0, 1)
    rgb = ramp([(0, 0x040203), (0.3, 0x32050C), (0.6, 0xA01222), (0.85, 0xE8384A), (1, 0xFFB7A6)], tone)
    shine = np.exp(-(((x + 0.36) / 0.3) ** 2 + ((y + 0.62) / 0.13) ** 2)) * 0.3
    rim = np.clip(r - 0.86, 0, 1) * np.clip(y, 0, 1) * 1.5
    rgb = rgb + 255 * (shine + rim * 0.35)[..., None] * np.array([1, 0.93, 0.9])
    w = Work(N, N)
    w.lay(r < 0.995, np.clip(rgb, 0, 255))
    return w.image()


def button(red):
    """Ends of 20 points; what lies between them is stretched."""
    W, H = 120, 42
    w, m = Work(W, H), H / 2
    out = lambda g: [(1 + g, 9 + g * 0.4), (9 + g * 0.4, 2 + g), (W - 9 - g * 0.4, 2 + g), (W - 1 - g, 9 + g * 0.4),
                     (W - 1 - g, H - 9 - g * 0.4), (W - 9 - g * 0.4, H - 2 - g), (9 + g * 0.4, H - 2 - g), (1 + g, H - 9 - g * 0.4)]
    w.part(w.mask(lambda p: p.poly(out(0))), 1.5, wear=0, dim=0.85)
    w.part(w.mask(lambda p: p.poly(out(2.6))), 0.8, IRON, wear=0)
    if red:
        w.part(w.mask(lambda p: p.poly(out(4))), 7, BLOOD, wear=0, dim=0.66)
    else:
        w.part(w.mask(lambda p: p.poly(out(4))), 3, IRON, wear=0, dim=0.62)
    for x, s in ((0, 1), (W, -1)):  # a claw at each end
        w.part(w.mask(lambda p: p.poly([(x + s * 0.3, m - 6), (x + s * 11, m), (x + s * 0.3, m + 6)])), 1.8, wear=0)
    im = w.image()
    end = 20 * OUT
    return im.crop((0, 0, end, H * OUT)), im.crop((end * 2, 0, end * 2 + 8, H * OUT)), im.crop((W * OUT - end, 0, W * OUT, H * OUT))


def corner(right, below):
    """Of a card. The lines along its sides are drawn by the program. The light comes from above for
    all four, so each is made for its place."""
    w = Work(26, 26)
    for points in ([(0, 26), (0, 7), (7, 0), (26, 0), (18, 3.4), (8.4, 3.4), (3.4, 8.4), (3.4, 18)],
                   [(4.4, 4.4), (16, 6.6), (9, 9), (6.6, 16)]):
        turned = [(26 - x if right else x, 26 - y if below else y) for x, y in points]
        w.part(w.mask(lambda p: p.poly(turned)), 1.5)
    return w.image()


def seal():
    """Before each computer in the list."""
    w, c = Work(48, 48), 24
    points = [(c + r * math.cos(a), c + r * math.sin(a)) for i in range(32)
              for r, a in [((23.5 if i % 4 == 0 else 20.5) if i % 2 == 0 else 17.5, i / 32 * math.tau)]]
    w.part(w.mask(lambda p: p.poly(points)), 2)
    w.part(w.mask(lambda p: p.disc(c, c, 15.6)), 0.8, IRON, wear=0)
    w.part(w.mask(lambda p: p.disc(c, c, 14)), 12, BLOOD, wear=0.02, dim=0.55)
    return w.image()


def thorn():
    """Beside a small heading; the other side is its mirror image."""
    w = Work(44, 14)
    line = [(0.5, 7), (22, 7), (43, 7)]
    w.part(w.mask(lambda p: p.limb(line, 0.6, 2)), 0.9)
    for x, k in ((30, 5), (36, 6)):
        for s in (-1, 1):
            w.part(w.mask(lambda p: p.poly([(x + 4, 7), (x - 5, 7 + s * k), (x, 7)])), 1)
    return w.image()


def save(name, image):
    # Few colours are enough, and make small files.
    if image.mode == "RGB":
        image = image.quantize(48, dither=Image.Dither.FLOYDSTEINBERG)
    image.save(HERE / f"{name}.png", optimize=True)


def everything():
    """Each picture, or set of them, by its name."""
    yield "ground", lambda: {"ground": ground()}
    yield "beam", lambda: {"beam": beam()}
    yield "plate", lambda: {"plate": plate()}
    yield "mirror", lambda: {"mirror": mirror()}
    yield "glass", lambda: {f"glass-{k}": glass(v) for k, v in (("dark", 0.0), ("stir", 0.45), ("lit", 1.0))}
    sides = ("left", "middle", "right")
    yield "button", lambda: {f"{k}-{s}": im for k in ("red", "dark") for s, im in zip(sides, button(k == "red"))}
    yield "corner", lambda: {f"corner-{n}{e}": corner(e == "e", n == "s") for n in "ns" for e in "we"}
    yield "seal", lambda: {"seal": seal()}
    yield "thorn", lambda: {"thorn-left": thorn(), "thorn-right": thorn().transpose(Image.Transpose.FLIP_LEFT_RIGHT)}


if __name__ == "__main__":
    for name, make in everything():
        if len(sys.argv) == 1 or name in sys.argv:
            for file, image in make().items():
                save(file, image)
