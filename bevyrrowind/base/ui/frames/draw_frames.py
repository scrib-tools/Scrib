"""Draws four sets of golden window frames from nothing: no picture is read, every line is maths and seeded noise.

    python draw_frames.py [set ...]  writes closest/, finer/, worn/, grey/ (or only the sets named) beside this file and checks the joins

A frame is drawn whole, as a height map lit from above left, and then cut into its four corners and four edges, so corners
and edges fit by construction. The noise repeats exactly once per edge, so an edge tiles without a seam. Four of our pixels
are one pixel of the frame's nominal thickness (4 thick, 2 thin). Colours are the theme's own (GOLD below).
Licence: GPL-3.0-or-later, like Scrib. Needs numpy and Pillow.
"""
import os
import sys
os.environ.setdefault("OMP_NUM_THREADS", "2")
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
K = 4    # our pixels per nominal pixel
SS = 4   # samples per pixel and side while drawing

# Dark to light: ink, brown, bronze, the theme's text gold, its header gold, its lightest.
STOPS = [0.0, 0.22, 0.5, 0.72, 0.88, 1.0]
GOLD = [(10, 7, 4), (62, 43, 22), (137, 104, 55), (202, 165, 96), (223, 201, 159), (243, 237, 221)]
BRONZE = [(10, 7, 4), (54, 39, 23), (116, 86, 50), (176, 137, 80), (212, 182, 128), (240, 226, 196)]
PATINA = (74, 76, 52)
GREY = [(8, 8, 8), (44, 44, 44), (104, 104, 104), (188, 188, 188), (220, 220, 220), (245, 245, 245)]
STRIP = 0.35  # how strongly the texture shows on the gold strip; the rest is plain colour, so dark letters stay readable

# name: thickness, length of the top edge, height of the side edge, has a centre (nominal pixels; the lengths the game uses)
FRAMES = {
    "menu_thick_border": (4, 128, 64, False),
    "menu_thin_border": (2, 64, 16, False),
    "menu_button_frame": (4, 64, 8, False),
    "menu_head_block": (2, 64, 16, True),
}
SETS = ("closest", "finer", "worn", "grey")


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def ramp(v, colours):
    v = np.clip(v, 0, 1)
    return np.stack([np.interp(v, STOPS, [c[i] for c in colours]) for i in range(3)], -1)


def light(h, strength=1.0, shine=0.35):
    """0..1 brightness of a height map (in pixels) under a lamp above left."""
    gy, gx = np.gradient(h * strength, 1 / SS)
    n = np.sqrt(gx * gx + gy * gy + 1)
    lx, ly, lz = -0.45, -0.62, 0.64
    d = np.clip((-gx * lx - gy * ly + lz) / n, 0, 1)
    hx, hy, hz = np.array([lx, ly, lz + 1]) / np.linalg.norm([lx, ly, lz + 1])
    s = np.clip((-gx * hx - gy * hy + hz) / n, 0, 1) ** 24
    return 0.08 + 0.72 * d + shine * s


class Frame:
    """The sample grid of one whole frame, in pixels: `d` from the outer edge, `s` along the side."""

    def __init__(self, t, lx, ly, seed):
        self.t, self.lx, self.ly, self.seed = t, lx, ly, seed
        self.w, self.h = 2 * t + lx, 2 * t + ly
        x = (np.arange(self.w * SS) + 0.5) / SS
        y = (np.arange(self.h * SS) + 0.5) / SS
        self.x, self.y = np.meshgrid(x, y)
        dx, dy = np.minimum(self.x, self.w - self.x), np.minimum(self.y, self.h - self.y)
        self.d = np.minimum(dx, dy)
        self.flat = dy <= dx                      # top or bottom, else a side
        self.s = np.where(self.flat, self.x, self.y) - t
        self.cx, self.cy = dx - t / 2, dy - t / 2  # from the middle of the nearest corner
        self.corner = (dx < t) & (dy < t)
        self.ix = np.floor((x - t) * SS).astype(int) % (lx * SS)
        self.iy = np.floor((y - t) * SS).astype(int) % (ly * SS)

    def noise(self, n, sx, sy, turn=0.0):
        """Noise with bumps sx by sy pixels, repeating once per edge; mean 0, deviation 1."""
        shape = (self.ly * SS, self.lx * SS)
        white = np.random.default_rng([self.seed, n]).standard_normal(shape)
        fy, fx = np.meshgrid(np.fft.fftfreq(shape[0]) * SS, np.fft.rfftfreq(shape[1]) * SS, indexing="ij")
        a, b = fx * np.cos(turn) + fy * np.sin(turn), -fx * np.sin(turn) + fy * np.cos(turn)
        out = np.fft.irfft2(np.fft.rfft2(white) * np.exp(-2 * np.pi**2 * ((a * sx) ** 2 + (b * sy) ** 2)), s=shape)
        return ((out - out.mean()) / out.std())[np.ix_(self.iy, self.ix)]

    def along(self, n, run, across):
        """Noise stretched along whichever side it is on."""
        return np.where(self.flat, self.noise(n, run, across), self.noise(n + 50, across, run))

    def bands(self, levels, soft=0.7):
        """Steps of brightness from the outer edge in, evenly wide."""
        step = self.t / len(levels)
        v = np.full_like(self.d, levels[0])
        for i in range(1, len(levels)):
            v = v + (levels[i] - levels[i - 1]) * smooth(i * step - soft, i * step + soft, self.d)
        return v

    def ridge(self, at, half):
        return np.sqrt(np.clip(1 - ((self.d - at) / half) ** 2, 0, 1)) * half


def closest(f, name):
    """Flat bands in the original's order (light line outside, gold, dark line inside), alike on all four sides."""
    grain = 0.06 * f.along(1, 5, 1.6) + 0.035 * f.along(2, 2, 0.9)
    if name == "menu_thick_border":
        v = f.bands([0.86, 0.56, 0.47, 0.12])
    elif name == "menu_thin_border":
        v = f.bands([0.83, 0.24])
    elif name == "menu_button_frame":
        low = np.where(f.flat, f.y > f.h / 2, f.x > f.w / 2)
        v = np.where(low, f.bands([0.66, 0.17, 0.2, 0.06]), f.bands([0.8, 0.48, 0.64, 0.14]))
    else:
        v = f.bands([0.86, 0.68])
        leaf = 0.64 + 0.075 * f.noise(5, 4.5, 1.5, 0.75) + 0.04 * f.noise(6, 1.2, 1.2)
        v = np.where(f.d < f.t, v, leaf)
    v = v + grain * np.clip(v * 1.6, 0.15, 1) * (f.d < f.t)
    return ramp(v, GOLD), np.ones_like(v)


def finer(f, name):
    """Thin round wires with a twisted cord between them, clean metal, a cut stone shape on the corners."""
    dark = 0.10
    if name == "menu_thick_border":
        h = np.maximum(f.ridge(1.6, 1.6), f.ridge(13.2, 1.4))
        cord = f.ridge(7.4, 3.7) * (0.72 + 0.28 * np.cos(2 * np.pi * (f.s / 16 + (f.d - 7.4) / 9)))
        away = np.maximum(abs(f.cx), abs(f.cy))
        cord = cord * smooth(5.4, 6.6, away)
        stone = np.clip(5.2 - (abs(f.cx + 0.6) + abs(f.cy + 0.6)), 0, 2.6) * 1.1
        h = np.maximum(np.maximum(h, cord), np.where(f.corner, stone, 0))
    elif name == "menu_thin_border":
        h = np.maximum(f.ridge(1.9, 1.9), 0.6 * f.ridge(6, 1.0))
    elif name == "menu_button_frame":
        h = np.maximum(f.ridge(2.2, 2.2), f.ridge(10.2, 1.5))
        stone = np.clip(3.4 - (abs(f.cx + 1.6) + abs(f.cy + 1.6)), 0, 1.8)
        h = np.maximum(h, np.where(f.corner, stone, 0))
    else:
        h = f.ridge(2.2, 2.2)
    v = light(h + 0.03 * f.along(1, 9, 0.6), 0.75)
    v = np.where(h > 0.05, 0.12 + 0.88 * v, dark)
    if name == "menu_head_block":
        satin = 0.71 + 0.022 * f.noise(5, 26, 0.7) + 0.018 * f.noise(6, 30, 6)
        v = np.where(f.d < 4.6, np.where(h > 0.05, v, 0.42), satin)
    return ramp(v, GOLD), np.ones_like(v)


def worn(f, name):
    """One hammered bar: dents, scratches, chipped edges, bare metal where hands rub, a rivet on the corners."""
    rough = 0.45 * f.along(1, 3.2, 3.2) + 0.25 * f.along(2, 1.1, 1.1)
    chips = 1.1 * np.clip(f.along(3, 4, 4) - 1.15, 0, 1.2)
    width = {"menu_thick_border": 13.0, "menu_thin_border": 5.2, "menu_button_frame": 10.5, "menu_head_block": f.t}[name]
    head = name == "menu_head_block"
    outer = f.d - (0.35 + 0.3 * rough + chips)
    inner = 99.0 if head else width - 0.5 * rough - chips - f.d
    bevel = 2.4 if width > 8 else 1.5
    bar = smooth(0, bevel, outer) * smooth(0, bevel, inner) * bevel
    dents = 0.42 * f.noise(4, 4.5, 4.5) + 0.12 * f.noise(5, 1.6, 1.6)
    scratch = -0.5 * np.clip(f.noise(7, 9, 0.45, 0.5) - 2.0, 0, 1) - 0.4 * np.clip(f.noise(8, 7, 0.4, -0.9) - 2.1, 0, 1)
    h = bar + (dents + scratch) * smooth(0, bevel, np.minimum(outer, inner)) * (0.6 if width < 8 else 1)
    if name in ("menu_thick_border", "menu_button_frame"):
        off = (f.t - width) / 2
        r = np.hypot(f.cx + off, f.cy + off)
        size = 3.6 if name == "menu_thick_border" else 2.8
        rivet = bevel + np.sqrt(np.clip(size**2 - r * r, 0, None)) * 0.8
        h = np.where(f.corner & (r < size), rivet, h - np.where(f.corner, 0.9 * np.exp(-((r - size - 0.5) / 0.6) ** 2), 0))
    v = light(h, 0.62, 0.22) * (0.97 + 0.03 * rough)
    rim = np.exp(-((outer - bevel) / 0.9) ** 2)
    v = v * 0.9 + 0.13 * rim
    metal = ramp(v, BRONZE)
    old = np.clip(0.55 * smooth(0.5, 1.9, -f.noise(4, 4.5, 4.5) + 0.35 * f.noise(9, 7, 7)), 0, 0.55)[..., None]
    metal = metal * (1 - old) + np.array(PATINA) * (0.45 + v[..., None] * 0.9) * old
    if head:
        metal = np.where((f.d > f.t)[..., None], metal * 0.4 + ramp(np.full_like(v, 0.76), BRONZE) * 0.6, metal)
    under = np.minimum(outer, inner) <= 0
    rgb = np.where(under[..., None], np.array(GOLD[0]) * 1.4, metal)
    return rgb, smooth(-0.6, 0.1, outer)


def grey(f, name):
    """`closest` in black and white."""
    rgb, a = closest(f, name)
    v = np.interp(rgb[..., 0], [c[0] for c in GOLD], STOPS)
    return ramp(v, GREY), a


DRAW = {"closest": closest, "finer": finer, "worn": worn, "grey": grey}
PLAIN = {"closest": GOLD[3], "finer": GOLD[3], "worn": BRONZE[3], "grey": GREY[3]}


def down(rgb, alpha):
    """Samples to pixels, colours weighted by how solid they are."""
    h, w = alpha.shape[0] // SS, alpha.shape[1] // SS
    box = lambda a: a.reshape(h, SS, w, SS, -1).mean((1, 3))
    a = box(alpha[..., None])
    c = box(rgb * alpha[..., None]) / np.maximum(a, 1e-4)
    return np.concatenate([np.clip(c, 0, 255), a * 255], -1).round().astype(np.uint8)


def frame(style, name):
    t, lx, ly, centre = FRAMES[name]
    t, lx, ly = t * K, lx * K, ly * K
    f = Frame(t, lx, ly, 100 + 10 * SETS.index(style) + list(FRAMES).index(name))
    rgb, alpha = DRAW[style](f, name)
    if centre:
        rgb = np.where((f.d > t)[..., None], np.array(PLAIN[style]) * (1 - STRIP) + rgb * STRIP, rgb)
    px = down(rgb, alpha)
    xs, ys = [(0, t), (t, t + lx), (t + lx, 2 * t + lx)], [(0, t), (t, t + ly), (t + ly, 2 * t + ly)]
    cut = lambda i, j: px[ys[j][0]:ys[j][1], xs[i][0]:xs[i][1]]
    out = {"_top_left_corner": cut(0, 0), "_top": cut(1, 0), "_top_right_corner": cut(2, 0), "_left": cut(0, 1),
           "_right": cut(2, 1), "_bottom_left_corner": cut(0, 2), "_bottom": cut(1, 2), "_bottom_right_corner": cut(2, 2)}
    if centre:
        out["_middle"] = cut(1, 1)
    return out


def knob(style, shape):
    """The scroll bar's arrows and handle, 64 x 64."""
    n = 64
    f = Frame(0, n, n, 300 + SETS.index(style))
    x, y = f.x - n / 2, f.y - n / 2
    turns = {"up": 0, "right": 1, "down": 2, "left": 3}
    if shape in turns:
        for _ in range(turns[shape]):
            x, y = y, -x
        inside = np.minimum(y * -1 + 22, np.minimum((y + 24 - 2 * x) / np.sqrt(5), (y + 24 + 2 * x) / np.sqrt(5)))
    elif style == "finer":
        inside = (25 - abs(x) - abs(y)) / np.sqrt(2)
    else:
        inside = 23 - np.hypot(x, y)
    if style in ("closest", "grey"):
        v = np.where(inside < 4, 0.84, 0.58) - 0.42 * smooth(-2, 1.0, -inside + 1) + 0.05 * f.noise(1, 4, 2, 0.75)
        rgb = ramp(v, GREY if style == "grey" else GOLD)
    elif style == "finer":
        h = np.maximum(np.sqrt(np.clip(1 - ((inside - 2.5) / 2.5) ** 2, 0, 1)) * 2.5, np.clip(inside - 7, 0, 5) * 0.9)
        rgb = ramp(np.where(h > 0.05, 0.12 + 0.88 * light(h, 0.75), 0.12), GOLD)
    else:
        inside = inside - 0.5 * f.noise(2, 3, 3)
        h = smooth(0, 5, inside) * 5 + 0.7 * f.noise(1, 5, 5) + 0.15 * f.noise(3, 1.5, 1.5)
        rgb = ramp(light(h, 0.6, 0.22) * 0.95, BRONZE)
    return down(rgb, smooth(-0.4, 0.4, inside))


def check(style, name, p):
    """Joins against ordinary neighbours: the step over a join, relative to the largest step inside the edge."""
    step = lambda a, b: float(np.abs(a.astype(float) - b).mean())
    worst = 0.0
    for edge, a, b in (("_top", "_top_left_corner", "_top_right_corner"), ("_bottom", "_bottom_left_corner", "_bottom_right_corner"),
                       ("_left", "_top_left_corner", "_bottom_left_corner"), ("_right", "_top_right_corner", "_bottom_right_corner")):
        turn = (lambda q: q.transpose(1, 0, 2)) if edge in ("_left", "_right") else (lambda q: q)
        e, a, b = turn(p[edge]), turn(p[a]), turn(p[b])
        most = max(step(e[:, i], e[:, i + 1]) for i in range(e.shape[1] - 1))
        for join in (step(e[:, -1], e[:, 0]), step(a[:, -1], e[:, 0]), step(e[:, -1], b[:, 0])):
            worst = max(worst, join / max(most, 1e-6))
    if "_middle" in p:
        m = p["_middle"]
        most = max(step(m[:, i], m[:, i + 1]) for i in range(m.shape[1] - 1))
        worst = max(worst, step(m[:, -1], m[:, 0]) / most, step(m[-1], m[0]) / max(step(m[i], m[i + 1]) for i in range(m.shape[0] - 1)))
    print(f"{style:8} {name:18} largest join / largest step inside: {worst:.2f}{'' if worst <= 1.25 else '   <-- SEAM'}")


def main():
    for style in sys.argv[1:] or SETS:
        (HERE / style / "scroll").mkdir(parents=True, exist_ok=True)
        for name in FRAMES:
            pieces = frame(style, name)
            check(style, name, pieces)
            for part, px in pieces.items():
                Image.fromarray(px, "RGBA").save(HERE / style / f"{name}{part}.png", optimize=True)
        for shape in ("up", "down", "left", "right", "handle"):
            Image.fromarray(knob(style, shape), "RGBA").save(HERE / style / "scroll" / f"{shape}.png", optimize=True)


if __name__ == "__main__":
    main()
