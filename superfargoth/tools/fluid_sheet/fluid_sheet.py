#!/usr/bin/env python3
"""Makes the pictures of fire and smoke (`flipbook` in a `sf.fx.effect`): a small fluid simulation of our own, drawn into one sheet.

    pip install numpy scipy numba pillow
    python3 fluid_sheet.py sheets/torch.json out.png      # prints the words for the record

What it makes is a JSON file beside this one (one more needs: a file); `kind`: `bed` burns on, `puff` rises once, `wick` is drawn, not simulated. Same file, same picture (fixed seed).

The method is the textbook one: semi-Lagrangian advection with MacCormack's correction, buoyancy, vorticity confinement, a pressure solve
by FFT. The flame is Mantaflow's idea (blender/extern/mantaflow, plugin/fire.cpp, Apache-2.0, read for behaviour): fuel carries a
"reaction" that falls from 1 to 0 while it burns, and the flame is its square root; what has burnt leaves soot.

The sheet: frames in rows from the top left. Page 1 (the upper part): R light of the flame, G how much it covers, B and A its way to the
next frame, right and up, 0.5 = still, in widths of a frame times the record's `motion`. With `lit`, page 2 below it: the share of the
light that reaches the eye from the right, the left, above, below.
"""
import json, math, sys
import numpy as np
import scipy.fft as fft
from scipy.ndimage import gaussian_filter
from numba import njit, prange
from PIL import Image


@njit(parallel=True, fastmath=True, cache=True)
def sample(f, px, py, pz, lo, hi):
    """`f` between its points; `lo`, `hi`: the least and the most of the eight around."""
    nx, ny, nz = f.shape
    out = np.empty(px.shape, np.float32)
    for i in prange(px.shape[0]):
        for j in range(px.shape[1]):
            for k in range(px.shape[2]):
                x = min(max(px[i, j, k], 0.0), nx - 1.001); y = min(max(py[i, j, k], 0.0), ny - 1.001); z = min(max(pz[i, j, k], 0.0), nz - 1.001)
                a = int(x); b = int(y); c = int(z)
                u = x - a; v = y - b; w = z - c
                s = 0.0; l = 1e30; h = -1e30
                for di in range(2):
                    for dj in range(2):
                        for dk in range(2):
                            q = f[a + di, b + dj, c + dk]
                            s += q * (u if di else 1 - u) * (v if dj else 1 - v) * (w if dk else 1 - w)
                            l = min(l, q); h = max(h, q)
                out[i, j, k] = s; lo[i, j, k] = l; hi[i, j, k] = h
    return out


@njit(parallel=True, fastmath=True, cache=True)
def swirls(u, h, much):
    """Vorticity confinement: gives back the small whirls the grid eats (an acceleration)."""
    nx, ny, nz = u.shape[1:]
    w = np.zeros((4, nx, ny, nz), np.float32)
    out = np.zeros_like(u)
    q = .5 / h
    for i in prange(1, nx - 1):
        for j in range(1, ny - 1):
            for k in range(1, nz - 1):
                a = q * (u[2, i, j + 1, k] - u[2, i, j - 1, k] - u[1, i, j, k + 1] + u[1, i, j, k - 1])
                b = q * (u[0, i, j, k + 1] - u[0, i, j, k - 1] - u[2, i + 1, j, k] + u[2, i - 1, j, k])
                c = q * (u[1, i + 1, j, k] - u[1, i - 1, j, k] - u[0, i, j + 1, k] + u[0, i, j - 1, k])
                w[0, i, j, k] = a; w[1, i, j, k] = b; w[2, i, j, k] = c; w[3, i, j, k] = math.sqrt(a * a + b * b + c * c)
    for i in prange(2, nx - 2):
        for j in range(2, ny - 2):
            for k in range(2, nz - 2):
                a = w[3, i + 1, j, k] - w[3, i - 1, j, k]; b = w[3, i, j + 1, k] - w[3, i, j - 1, k]; c = w[3, i, j, k + 1] - w[3, i, j, k - 1]
                m = much * h / (math.sqrt(a * a + b * b + c * c) + 1e-3)
                out[0, i, j, k] = m * (b * w[2, i, j, k] - c * w[1, i, j, k])
                out[1, i, j, k] = m * (c * w[0, i, j, k] - a * w[2, i, j, k])
                out[2, i, j, k] = m * (a * w[1, i, j, k] - b * w[0, i, j, k])
    return out


class Fluid:
    def __init__(self, c):
        self.c = c
        self.n = n = tuple(c["grid"])
        self.h = 1.0 / n[0]  # the box is 1 wide
        self.rng = np.random.default_rng(c["seed"])
        self.u = np.zeros((3, *n), np.float32)
        self.react = np.zeros(n, np.float32)
        self.soot = np.zeros(n, np.float32)
        self.x = np.meshgrid(*[np.arange(m, dtype=np.float32) for m in n], indexing="ij")
        k = [2 * np.pi * fft.fftfreq(n[0]), 2 * np.pi * fft.fftfreq(n[1]), 2 * np.pi * fft.rfftfreq(n[2])]
        self.k = np.meshgrid(*k, indexing="ij")
        self.k2 = sum(q * q for q in self.k); self.k2[0, 0, 0] = 1; self.k = [q.astype(np.float32) for q in self.k]; self.k2 = self.k2.astype(np.float32)
        # Everything comes to rest at the walls and the top, so that the box's edge is never seen.
        def edge(m, w): a = np.arange(m); return np.clip(np.minimum(a, m - 1 - a) / (w * m), 0, 1)
        self.keep = (edge(n[0], .1)[:, None, None] * edge(n[2], .1)[None, None, :]) ** .25
        top = np.clip((n[1] - 1 - np.arange(n[1])) / (c.get("fade_top", .2) * n[1]), 0, 1)
        self.keep = (self.keep * (top ** .15)[None, :, None]).astype(np.float32)
        self.t = 0.0
        self.waves = [(self.rng.uniform(-1, 1, 3) * c["gust_cells"], self.rng.uniform(0, 6.28), self.rng.uniform(.5, 1.5) * c["gust_hz"] * 6.28) for _ in range(24)]

    def noise(self):
        p = [(q * self.h) for q in self.x]
        s = np.zeros(self.n[0:1] + self.n[2:], np.float32)
        for k, a, w in self.waves:
            s += np.sin(6.28 * (k[0] * p[0][:, 0, :] + k[2] * p[2][:, 0, :]) + a + w * self.t)
        return s / math.sqrt(12)

    def advect(self, fields, dt):
        d = [self.x[a] - self.u[a] * (dt / self.h) for a in range(3)]
        e = [self.x[a] + self.u[a] * (dt / self.h) for a in range(3)]
        lo, hi = np.empty(self.n, np.float32), np.empty(self.n, np.float32)
        a, b = np.empty(self.n, np.float32), np.empty(self.n, np.float32)
        out = []
        for f in fields:
            g = sample(f, *d, lo, hi)
            back = sample(g, *e, a, b)
            out.append(np.clip(g + .5 * (f - back), lo, hi))
        return out

    def step(self, dt):
        c = self.c
        self.t += dt
        *u, self.react, self.soot = self.advect([*self.u, self.react, self.soot], dt)
        u = np.stack(u)
        flame = np.sqrt(np.clip(self.react, 0, 1))
        u += dt * swirls(u, self.h, c["swirl"])
        u[1] += dt * (c["lift"] * flame + c.get("lift_smoke", 0) * self.soot)
        drive = self.source(dt)
        if drive is not None:
            u += drive
        u *= self.keep
        F = [fft.rfftn(q, workers=4) for q in u]
        div = sum(k * f for k, f in zip(self.k, F)) / self.k2
        damp = np.exp(-self.k2 * c.get("thick_air", 0) * dt / self.h ** 2)
        self.u = np.stack([fft.irfftn((f - k * div) * damp, s=self.n, workers=4) for k, f in zip(self.k, F)]).astype(np.float32)
        burn = np.minimum(self.react, dt * c["burn"] * (1 + c.get("burn_edge", 0) * (1 - self.react)))
        self.react = (self.react - burn) * self.keep
        self.soot = (self.soot + c.get("soot", 0) * burn) * self.keep * math.exp(-dt * c.get("soot_fades", 0))

    def source(self, dt):
        c = self.c
        cx, cz = (self.n[0] - 1) / 2, (self.n[2] - 1) / 2
        if c["kind"] == "puff":
            if self.t > c["puff_s"]:
                return None
            r = np.sqrt((self.x[0] - cx) ** 2 + (self.x[1] - c["foot"] * self.n[0]) ** 2 + (self.x[2] - cz) ** 2) * self.h / c["radius"]
            lump = np.clip((1.0 - r) * 1.5 + .9 * self.lumps(), 0, 1) * (r < 1.4)
            self.soot = np.maximum(self.soot, lump.astype(np.float32))
            return None
        # A bed that burns: its flames come and go in patches.
        dx, dz = (self.x[0][:, 0, :] - cx) * self.h, (self.x[2][:, 0, :] - cz) * self.h
        bed = np.clip((1 - np.sqrt(dx ** 2 + dz ** 2) / c["radius"]) * 3, 0, 1) * np.clip(.65 + c["patches"] * self.noise(), 0, 1)
        y0, y1 = int(c["foot"] * self.n[1]), int((c["foot"] + c["bed"]) * self.n[1])
        heap = np.clip(bed[:, None, :] * 2 - (np.arange(y1 - y0) / (y1 - y0))[None, :, None], 0, 1)
        self.react[:, y0:y1, :] = np.maximum(self.react[:, y0:y1, :], heap.astype(np.float32))
        push = np.zeros_like(self.u)
        push[1][:, y0:y1, :] = dt * c["push"] * bed[:, None, :]
        # The air draws in and wavers.
        side = c["waver"] * dt * np.sin(self.t * 6.28 * c["gust_hz"] * np.array([.61, 1.0]) + [0, 1.7])
        push[0] += side[0] * flame_mask(self.react); push[2] += side[1] * flame_mask(self.react)
        return push

    def lumps(self):
        if not hasattr(self, "_l"):
            l = gaussian_filter(self.rng.standard_normal(self.n), self.n[0] * .05) ; l2 = gaussian_filter(self.rng.standard_normal(self.n), self.n[0] * .02)
            self._l = (l / l.std() + .5 * l2 / l2.std()).astype(np.float32)
        return self._l


def flame_mask(r):
    return np.minimum(r * 4, 1)


def draw(s, c, view=None):
    """One frame, the eye at +z: light, cover, way (box widths a second), light from four sides."""
    h = s.h
    react, soot, u = s.react, s.soot, s.u
    flame = np.sqrt(np.clip(react, 0, 1))
    # Bright where it burns hottest; a flame is thin, so its light adds up along the eye's way.
    glow = flame ** c.get("glow_power", 2.0) * c.get("glow", 0)
    dense = soot * c.get("dense", 0) + flame * c.get("flame_covers", 0)
    before = np.exp(-(np.cumsum(dense[:, :, ::-1], 2)[:, :, ::-1] - dense) * h)  # what the smoke before it lets through
    light = 1 - np.exp(-(glow * before).sum(2) * h)
    cover = 1 - np.exp(-dense.sum(2) * h)
    seen = (dense + glow) * before + 1e-6
    way = [(u[a] * seen).sum(2) / seen.sum(2) for a in (0, 1)]
    sides = None
    if c.get("lit"):
        soft = dense * c.get("lit_thick", 1.0)
        def through(axis, back):
            f = np.flip(soft, axis) if back else soft
            q = np.exp(-(np.cumsum(f, axis) - .5 * f) * h)
            # Light that was sent on more than once gets farther and is softer.
            q = .6 * q + .4 * np.exp(-gaussian_filter(np.cumsum(f, axis), 2) * h * .3)
            return np.flip(q, axis) if back else q
        weigh = dense * before; total = weigh.sum(2) + 1e-6
        sides = [(through(*q) * weigh).sum(2) / total for q in ((0, True), (0, False), (1, True), (1, False))]
    return light, cover, way, sides


def fit(f, size, box):
    """The part `box` (x0, y0, x1, y1 in points) as a picture of `size`, the first row at its top."""
    im = Image.fromarray(np.asarray(f, np.float32).T[::-1])
    ny = f.shape[1]
    return np.asarray(im.transform(size, Image.EXTENT, (box[0], ny - box[3], box[2], ny - box[1]), Image.BICUBIC))


def simulated(c):
    """All frames (frame, channel, y, x): light, cover, way right and up in widths a frame, and the four sides if `lit`."""
    s = Fluid(c)
    cols, rows = c["frames"]; count = cols * rows; size = tuple(c["frame_px"])
    dt = 1 / (c["per_s"] * c["steps"])
    once = c["kind"] == "puff"
    over = 0 if once else c["overlap"]
    for _ in range(max(int(c.get("warm_s", 0) / dt), 2 if once else 0)):
        s.step(dt)
    frames, zooms, fastest = [], [], 0.0
    zoom, middle = None, None
    for i in range(count + over):
        light, cover, way, sides = draw(s, c)
        if once:
            # The eye goes with the puff and steps back as it grows.
            m = cover.sum() + 1e-6
            xs, ys = np.arange(s.n[0])[:, None], np.arange(s.n[1])[None, :]
            now = np.array([(cover * xs).sum() / m, (cover * ys).sum() / m])
            r = max(np.sqrt((cover * ((xs - now[0]) ** 2 + (ys - now[1]) ** 2)).sum() / m) * c["room"], 4)
            zoom = r if zoom is None else max(zoom, .8 * zoom + .2 * r); middle = now if middle is None else .7 * middle + .3 * now
            box = (middle[0] - zoom, middle[1] - zoom, middle[0] + zoom, middle[1] + zoom)
        else:
            y0 = c["seen_from"] * s.n[1]
            half = c["seen"] * s.n[0] / 2; mid = (s.n[0] - 1) / 2
            box = (mid - half, y0, mid + half, y0 + 2 * half * size[1] / size[0])
        frames.append([fit(f, size, box) for f in (light, cover, way[0], way[1], *(sides or []))])
        zooms.append(box); fastest = max(fastest, float(np.abs(s.u).max()))
        for _ in range(c["steps"]):
            s.step(dt)
    f = np.array(frames)  # frame, channel, y, x
    for i in range(count + over):
        b, n = zooms[i], zooms[min(i + 1, len(zooms) - 1)]
        wide = b[2] - b[0]
        # What moves in the picture: the fluid's way less the eye's, and its stepping back.
        shift = [((n[0] + n[2]) - (b[0] + b[2])) / 2, ((n[1] + n[3]) - (b[1] + b[3])) / 2]; grown = (n[2] - n[0]) / wide
        gx, gy = np.meshgrid((np.arange(size[0]) + .5) / size[0] - .5, .5 - (np.arange(size[1]) + .5) / size[1])
        gy = gy * size[1] / size[0]
        for a, g in ((0, gx), (1, gy)):
            f[i, 2 + a] = (f[i, 2 + a] / s.h / c["per_s"] - shift[a]) / wide / grown + g * (1 / grown - 1)
    if over:
        # Its end goes over into its beginning.
        for i in range(over):
            w = (i + .5) / over; w = w * w * (3 - 2 * w)
            f[i] = f[i] * w + f[count + i] * (1 - w)
    return f[:count]


def drawn(c):
    """The same for a flame so calm that a simulation adds nothing: a candle's (`kind: wick`). A drop, round about its middle, dark over
    the wick, that sways and stretches by slow waves which fit into the loop a whole number of times."""
    rng = np.random.default_rng(c["seed"])
    count = c["frames"][0] * c["frames"][1]; w, h = c["frame_px"]
    x = (np.arange(w) + .5)[None, :] / w - .5
    y = (h - np.arange(h) - .5)[:, None] / w - c["foot"]
    waves = lambda most: [(int(k), rng.uniform(0, 6.28), rng.uniform(.5, 1) / k ** .7) for k in rng.integers(1, most + 1, 6)]
    sways, grows = waves(c["sways"]), waves(c["grows"])
    wave = lambda of, i, later=0.0: sum(a * np.sin(6.2832 * k * i / count + p - later) for k, p, a in of) / 2
    tall = lambda i: c["tall"] * (1 + c["stretch"] * wave(grows, i))
    # The tip follows the foot, later and farther.
    aside = lambda t, i: c["sway"] * np.clip(t, 0, 1.2) ** 1.7 * wave(sways, i, 1.6 * t)
    out = np.zeros((count, 4, h, w), np.float32)
    for i in range(count):
        t = y / tall(i); at = np.clip(t, 0, 1)
        half = c["radius"] * 2.05 * at ** .5 * (1 - at) ** .8 + 1e-4
        through = np.sqrt(np.clip(1 - ((x - aside(t, i)) / half) ** 2, 0, 1)) * (half / c["radius"]) ** .5 * ((t > 0) & (t < 1))
        hot = np.clip(at / c["dark_to"], 0, 1); hot = .06 + .94 * hot * hot * (3 - 2 * hot)
        light = 1 - np.exp(-c["glow"] * hot * through)
        out[i, 0] = gaussian_filter(light, .7); out[i, 1] = gaussian_filter(1 - np.exp(-c["flame_covers"] * through), .7)
        out[i, 2] = aside(t, i + 1) - aside(t, i); out[i, 3] = at * (tall(i + 1) - tall(i))
    return out


def main():
    c = json.load(open(sys.argv[1]))
    cols, rows = c["frames"]; size = tuple(c["frame_px"]); once = c["kind"] == "puff"
    f = drawn(c) if c["kind"] == "wick" else simulated(c)
    # The sheet's edges are empty, or a card would show its frame.
    ex, ey = (np.minimum(np.arange(m), np.arange(m)[::-1]) / (.06 * m) for m in size)
    ey = np.where(np.arange(size[1]) > size[1] / 2, 1 if not once else ey, ey) if not once else ey
    rim = np.clip(ex, 0, 1)[None, :] * np.clip(ey, 0, 1)[:, None]
    f[:, 0:2] = np.clip(f[:, 0:2], 0, 1) * rim
    seen = np.maximum(f[:, 0], f[:, 1]) > .02
    motion = float(np.quantile(np.abs(f[:, 2:4][np.stack([seen, seen], 1)]), .995))
    f[:, 2:4] = np.clip(.5 + .5 * f[:, 2:4] / motion, 0, 1)
    f[:, 2:4] = np.stack([np.stack([gaussian_filter(q, 1.5) for q in p]) for p in f[:, 2:4]])
    empty = np.maximum(f[:, 0], f[:, 1]) < 1 / 255
    pages = [f[:, 0:4].copy()]
    pages[0][:, 2:4][np.stack([empty, empty], 1)] = .5
    if c.get("lit"):
        pages.append(np.clip(f[:, 4:8], 0, 1))
        pages[1][np.stack([empty] * 4, 1)] = .5
    sheet = np.concatenate([p.reshape(rows, cols, 4, size[1], size[0]).transpose(0, 3, 1, 4, 2).reshape(rows * size[1], cols * size[0], 4) for p in pages])
    Image.fromarray((sheet * 255 + .5).astype(np.uint8), "RGBA").save(sys.argv[2], optimize=True)
    print(f"flipbook: (columns: {cols}, rows: {rows}, per_s: {0 if once else c['per_s']}, motion: {motion:.4f}{', lit: true' if c.get('lit') else ''}),")
    a = pages[0]
    print("light: most %.2f, cover: most %.2f; seen %.0f %% of the card" % (a[:, 0].max(), a[:, 1].max(), 100 * seen.mean()), "light a frame (least, most) %.4f %.4f" % (a[:, 0].mean((1, 2)).min(), a[:, 0].mean((1, 2)).max()), file=sys.stderr)


if __name__ == "__main__":
    main()
