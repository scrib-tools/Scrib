"""Finds the points of old heads with Google's landmark model, as `<head>.points.ron` for `sf_human::faces` (docs/specs/human-faces.md).

NEVER RUN YET: written from google/GNM 69a73d4 (gnm/prediction/README.md, examples/run_landmarks_on_image.py, predictors/landmarks.py).
Needs Python 3.12 and `pip install -e ".[predict-all]"` in a checkout of github.com/google/gnm. The model (1.6 GB) is fetched once; nothing is uploaded.

    python face_points.py <folder with <head>.front.png, .left.png, .right.png>

Then run the fit again: it reads the files. The points' numbers are vertices of the head model; the body's group `head` is taken to have the same order.
"""

import pathlib
import sys

import numpy as np
from gnm.prediction.models import catalog
from gnm.prediction.predictors import landmarks
from gnm.prediction.predictors.detectors import iterative_detector
from gnm.shape import gnm_numpy
from PIL import Image

VIEWS = ("front", "left", "right")
# Metres on the new head for the detector's own sigma, and the least a point is trusted to. Guess: it learned from photographs, not from paintings.
HEAD, PIXELS, LEAST = 0.30, 512, 0.003


def main(folder: pathlib.Path) -> None:
    model = landmarks.LandmarkModel.from_remote(
        version=gnm_numpy.GNMMajorVersion.V4,
        variant=gnm_numpy.GNMVariant.HEAD,
        preset=catalog.LandmarkModelPreset.VIT_LARGE,
    )
    detector = iterative_detector.IterativeDetector(model=model)
    vertices = model.decoder.metadata.landmark_indices
    for front in sorted(folder.glob("*.front.png")):
        head = front.name.removesuffix(".front.png")
        rows = []
        for view in VIEWS:
            image = np.asarray(Image.open(folder / f"{head}.{view}.png").convert("RGB"), dtype=np.uint8)
            boxes = detector.predict_from_image(image)
            if not boxes:
                print(f"{head}: no face seen from {view}")
                continue
            found = model.predict_from_image(image, roi=model.roi_from_box(boxes[0]))
            sigmas = found.image_sigmas[0].max(axis=-1) * HEAD / PIXELS
            for vertex, (x, y), sigma in zip(vertices, found.image_coordinates[0], sigmas, strict=True):
                rows.append(
                    f'  (point: "head#{int(vertex)}", place: View(view: "{view}", at: ({x:.2f}, {y:.2f})), sigma: Some({max(float(sigma), LEAST):.5f})),'
                )
        if rows:
            (folder / f"{head}.points.ron").write_text("[\n" + "\n".join(rows) + "\n]\n", encoding="utf-8")
            print(f"{head}: {len(rows)} points")


main(pathlib.Path(sys.argv[1]))
