#!/usr/bin/env python3
"""Makes the pictures of falling leaves and needles (`texture` of a `sf.fx.effect` with `facing: Tumble`), drawn from formulas.

    pip install numpy pillow
    python3 leaf_cards.py ../../base/framework/fx      # leaf.png, needles.png

Grey only: the effect's file gives the colour. The clear part has the grey of the leaf beside it, so that no dark rim shows from afar.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SIZE, OVER = 128, 4  # pixels a side, samples a pixel's side


def grid():
    n = SIZE * OVER
    v = (np.arange(n) + 0.5) / n * 2 - 1
    return np.meshgrid(v, -v)  # x right, y up, -1 to 1


def line(x, y, a, b, wide):
    """Whether a point is within `wide` of the line from `a` to `b`."""
    a, b = np.array(a), np.array(b)
    d = b - a
    t = np.clip(((x - a[0]) * d[0] + (y - a[1]) * d[1]) / (d @ d), 0, 1)
    return np.hypot(x - a[0] - t * d[0], y - a[1] - t * d[1]) < wide


def leaf():
    x, y = grid()
    along = np.clip((y + 0.62) / 1.56, 0, 1)  # 0 at the stalk, 1 at the tip
    edge = 0.62 * np.sin(np.pi * along ** 0.8) ** 0.85 * (1 + 0.05 * np.sin(along * 60))
    body = (np.abs(x) < edge) & (y > -0.62) & (y < 0.94)
    stalk = line(x, y, (0.05, -0.97), (0, -0.55), 0.03)
    grey = 0.86 + 0.1 * np.sin(np.abs(x) * 9 + along * 4)
    for k in range(6):
        foot = -0.45 + 0.22 * k
        for side in (-1, 1):
            grey = np.where(line(x, y, (0, foot), (side * 0.6, foot + 0.38), 0.013), 0.7, grey)
    grey = np.where(line(x, y, (0, -0.6), (0, 0.88), 0.022) | stalk, 0.62, grey)
    return body | stalk, grey


def needles():
    x, y = grid()
    shape, grey = line(x, y, (0, -0.95), (0.05, -0.5), 0.05), np.full(x.shape, 0.6)
    for i, (tip, shade) in enumerate([((-0.55, 0.75), 0.95), ((-0.18, 0.95), 0.85), ((0.22, 0.9), 1.0), ((0.6, 0.62), 0.9)]):
        needle = line(x, y, (0.05, -0.55 + 0.03 * i), tip, 0.055)
        shape, grey = shape | needle, np.where(needle, shade, grey)
    return shape, grey


def save(path, picture):
    shape, grey = picture()
    mean = lambda a: a.reshape(SIZE, OVER, SIZE, OVER).mean((1, 3))
    share = mean(shape.astype(float))
    tone = np.where(share > 0, mean(grey * shape) / np.maximum(share, 1e-6), grey[shape].mean())
    out = np.stack([tone, tone, tone, share], -1)
    Image.fromarray((out * 255 + 0.5).astype(np.uint8), "RGBA").save(path, optimize=True)


if __name__ == "__main__":
    to = Path(sys.argv[1])
    save(to / "leaf.png", leaf)
    save(to / "needles.png", needles)
