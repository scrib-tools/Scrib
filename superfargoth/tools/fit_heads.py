"""Fits Google's head model to pictures of old heads, one after the other, as `<head>.fitted.obj` for `sf_human::faces` (docs/specs/human-faces.md).

NEVER RUN YET: written from google/GNM 69a73d4 (gnm/prediction/examples/fit_gnm_to_image.py, fitter/scenarios/presets.py; Apache-2.0).
Needs Python 3.12 and `pip install -e ".[predict-all]"` in a checkout of github.com/google/gnm. The models (about 3.6 GB) are fetched once; nothing
is uploaded.

    python fit_heads.py <folder with <head>.front.png> --body <gnm_body.npz> [--steps 500] [--only <part of a name>]

A head that has its file is left out, so it can be stopped and started again at any time; delete a file to have that head fitted again.
The file holds the person at rest (no expression, no turn): the vertices of the head model in the order of the
body model's group `head` (`head_order.py`), which is what `sf_human` counts by.
"""

import argparse
import dataclasses
import os
import pathlib
import time

import head_order
import numpy as np
from gnm.prediction import gnm_loader
from gnm.prediction.fitter import collection, first_order_fitter, forward, parameters, sample_data_loader
from gnm.prediction.fitter.losses import face_losses
from gnm.prediction.fitter.processors import box, gmr as gmr_processor, intrinsics, landmark_weights, pipeline, pnp_initializer
from gnm.prediction.fitter.processors import landmarks as landmarks_processor
from gnm.prediction.fitter.scenarios import collection_builder, presets, scenario
from gnm.prediction.models import catalog
from gnm.prediction.predictors import gmr, landmarks
from gnm.prediction.predictors.detectors import iterative_detector
from gnm.shape import gnm_jax, gnm_numpy

HEAD = {"version": gnm_numpy.GNMMajorVersion.V4, "variant": gnm_numpy.GNMVariant.HEAD}
END = ".front.png"


def main() -> None:
    ask = argparse.ArgumentParser(description="Fits Google's head model to pictures of old heads.")
    ask.add_argument("folder", type=pathlib.Path)
    ask.add_argument("--body", type=pathlib.Path, required=True, help="the body model's file, gnm_body.npz: its order of the vertices")
    ask.add_argument("--steps", type=int, default=500, help="rounds of the fit; Google's own number is 2000")
    ask.add_argument("--only", default="", help="only heads with this in their name")
    args = ask.parse_args()

    heads = [p for p in sorted(args.folder.glob(f"*{END}")) if args.only.lower() in p.name.lower()]
    todo = [p for p in heads if not target(p).exists()]
    print(f"{len(heads)} heads, {len(heads) - len(todo)} done before, {len(todo)} to do", flush=True)
    if not todo:
        return

    model = gnm_loader.load_gnm_from_remote(gnm_numpy.GNM, **HEAD)
    order = head_order.of_body(at_rest(model, np.zeros(model.identity_dim, np.float32)), args.body)
    model_jax = gnm_jax.GNM.from_gnm(model)
    points = landmarks.LandmarkModel.from_remote(**HEAD, preset=catalog.LandmarkModelPreset.VIT_LARGE)
    guess = gmr.GMRModel.from_remote(**HEAD, preset=catalog.GMRModelPreset.VIT_LARGE, signature="inference_with_camera_to_image")
    detector = iterative_detector.IterativeDetector(model=points)
    schedule = presets.warmup_cosine_schedule(args.steps)
    stages = tuple(dataclasses.replace(s, num_steps=args.steps, learning_rate=schedule) for s in presets.single_image_preset())

    failed = []
    for count, picture in enumerate(todo, 1):
        start = time.monotonic()
        try:
            sample = sample_data_loader.load_sample(str(picture))
            builder = collection_builder.CollectionBuilder.from_scenario(
                scenario.Scenario.SINGLE_PERSON_IMAGE, gnm_np=model, image_processor=sample.image_processor
            )
            fitter = first_order_fitter.FirstOrderFitter(
                stages=stages,
                forward_fn=lambda parameters, collection: forward.landmark_fitting_forward(
                    gnm_jnp=model_jax, parameters=parameters, collection=collection
                ),
                losses=face_losses.build_face_loss(gnm_np=model),
                verbose=False,
            )
            steps = pipeline.ProcessorPipeline(
                processors=(
                    builder.processors[0],
                    box.IndependentImageBoxProcessor(detector=detector),
                    landmarks_processor.DenseLandmarksProcessor(model=points, refinement_steps=0),
                    *builder.processors[1:],
                    landmark_weights.OutOfFrameWeightsProcessor(),
                    intrinsics.IntrinsicsFromImageSizeProcessor(),
                    gmr_processor.GMRProcessor(model=guess, gnm_np=model),
                    pnp_initializer.GNMPnPInitializer(gnm_np=model),
                    fitter,
                )
            )
            _, found = steps.process(collection.Collection(), parameters.FittingParameters())
            identity = np.asarray(found.gnm.identity.value, dtype=np.float32).reshape(-1, model.identity_dim)[0]
            write(target(picture), at_rest(model, identity)[order])
        except Exception as why:  # One bad head must not end a night's run.
            failed.append(picture.name)
            print(f"{count}/{len(todo)} {picture.name}: FAILED {type(why).__name__}: {why}", flush=True)
            continue
        print(f"{count}/{len(todo)} {picture.name}: {time.monotonic() - start:.0f} s", flush=True)
    print(f"{len(todo) - len(failed)} fitted, {len(failed)} failed: {', '.join(failed) or 'none'}")


def target(picture: pathlib.Path) -> pathlib.Path:
    return picture.with_name(picture.name.removesuffix(END) + ".fitted.obj")


def at_rest(model: gnm_numpy.GNM, identity: np.ndarray) -> np.ndarray:
    """The person without expression, turn or shift."""
    still = np.zeros(model.expression_dim, np.float32), np.zeros((model.num_joints, 3), np.float32), np.zeros(3, np.float32)
    return np.asarray(model(identity, *still)).reshape(-1, 3)


def write(path: pathlib.Path, vertices: np.ndarray) -> None:
    if not np.isfinite(vertices).all():
        raise ValueError("the fit ended in no numbers")
    # Whole or not at all: a file that is there counts as done.
    part = path.with_name(path.name + ".part")
    part.write_text("".join(f"v {x:.6f} {y:.6f} {z:.6f}\n" for x, y, z in vertices), encoding="utf-8")
    os.replace(part, path)


if __name__ == "__main__":
    main()
