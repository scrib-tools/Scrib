# Fitting GNM to a face: photo, video, or an old painted head (2026-12-25)

Read from shallow clones and web pages; nothing was run. Commits: [google/GNM](https://github.com/google/GNM) `69a73d4`, [xrblocks](https://github.com/google/xrblocks) `0248b1f`.

## 1. Does GNM follow video in real time? Yes

**Google's own**
- [GNM Head Prediction](https://github.com/google/GNM/blob/main/gnm/prediction/README.md) (2026-12-17), Apache-2.0 code and weights ([GLR](https://huggingface.co/google/glr-v4), [GMR](https://huggingface.co/google/gmr-v4)). Photo or video in:
  - GLR: 729 landmarks with uncertainty, each tied to a GNM vertex (33 MB or 1.6 GB, TFLite).
  - GMR: one network pass gives identity 253, expression 383, pose (1.9 GB).
  - Fitter (JAX): refines them; losses are landmarks, priors, lip, eyeball and temporal terms. Video: one shared identity from up to 100 key frames, then chunks of 65; 2,000 Adam steps per stage (`fitter/scenarios/presets.py`). So the Fitter is offline, not live. No photometric term.
- [XR Blocks GNM demo](https://xrblocks.github.io/docs/samples/GNM-Head/) ([source](https://github.com/google/xrblocks/tree/main/samples/avatar_lab/gnm), [recording](https://www.youtube.com/watch?v=bOFyFlFIcdU)): browser, MediaPipe landmarks, ridge least squares (identity once, then expression per frame). GNM 3.0 head; 3.0 and 4.0 share the head bases (`README_HEAD.md:115`).

**Community** (speeds are the authors' claims)
- [gnm-live](https://github.com/obraia/gnm-live), Apache-2.0: GLR + GMR in TensorRT + JAX refinement; 15-62 ms a frame on an RTX 4070 Ti Super.
- [gnm-tracker](https://github.com/d-nyamkhuu/gnm-tracker), MIT: RTX 3050 laptop, GMR about 60 fps, large GLR about 21 fps; [browser demo](https://d-nyamkhuu.github.io/gnm-tracker/?mode=turbo).
- [gnm-webcam-puppet](https://github.com/edualvarado/gnm-webcam-puppet), Apache-2.0: MediaPipe + least squares; notes that landmarks recover only about 25% of expression size.
- HF Space [gnm-head-prediction](https://huggingface.co/spaces/hugging-apps/gnm-head-prediction): image or video to fitted head.

## 2. MediaPipe to GNM correspondence

- Published: [FaceCorrespondence.js](https://github.com/google/xrblocks/blob/main/samples/avatar_lab/gnm/FaceCorrespondence.js), Apache-2.0. 473 landmark-vertex pairs, 166 marked skull-fixed, plus where MediaPipe puts them on a neutral GNM (cancels its depth bias). Taken from gnm-webcam-puppet, which derives it by rendering GNM, running MediaPipe and back-projecting (`webcam_puppet/correspondence.py`).
- MediaPipe's [52 blendshape scores](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker) serve expression, not identity; we do not need them.
- We may not need MediaPipe: GLR's `metadata.json` carries its 729 GNM vertex indices ([card](https://huggingface.co/google/glr-v4)). GNM also ships 68 sparse landmarks (`gnm/shape/data/landmarks/head_sparse_68.txt`), usable for hand marking.

## 3. Ways and tools

| Way | For GNM |
|---|---|
| Landmarks + regularised least squares | Fitter, XR Blocks; `shape/fitting_utils/regularized_least_squares.py` |
| Mesh registration | `fitting_utils/project_on_pca.py` (same topology only); non-rigid ICP onto a foreign mesh: ours to write |
| Regression network | GMR |
| Photometric, differentiable renderer | none found for GNM; no albedo model |

| Tool | Licence (file read) | GPL-3.0 project |
|---|---|---|
| GNM code, weights | Apache-2.0 | yes ([Apache](https://www.apache.org/licenses/GPL-compatibility.html)) |
| [VHAP](https://github.com/ShenhanQian/VHAP) | CC BY-NC-SA 4.0 | no |
| [MICA](https://github.com/Zielon/MICA), [metrical-tracker](https://github.com/Zielon/metrical-tracker), [DECA](https://github.com/yfeng95/DECA), [EMOCA](https://github.com/radekd91/emoca), [SMPL-X](https://github.com/vchoutas/smplx) | non-commercial research | no |
| [Pixel3DMM](https://github.com/SimonGiebenhain/pixel3dmm) | CC BY-NC 4.0 | no |
| [SMIRK](https://github.com/georgeretsi/smirk) | MIT code, but installs FLAME2020 | not usably |
| [FLAME](https://flame.is.tue.mpg.de/modellicense.html) | non-commercial; only "2023 Open" is CC BY 4.0 | only that one |
| [sam-3d-body](https://github.com/facebookresearch/sam-3d-body) (MHR) | SAM License, use restrictions | do not link (my judgement) |
| [nvdiffrast](https://github.com/NVlabs/nvdiffrast) | non-commercial | no |
| [PyTorch3D](https://github.com/facebookresearch/pytorch3d), [Mitsuba](https://github.com/mitsuba-renderer/mitsuba3) | BSD-style | yes |
| [GNM Studio](https://github.com/Saganaki22/GNM-Studio) | Apache-2.0, but bundles DINOv3 and textures with incomplete attribution | avoid those parts |

## 4. Our input: low-polygon painted heads

- Not photos. Detectors trained on real faces can be confidently wrong on stylised ones ([PriSM](https://vllab.cs.nycu.edu.tw/images/paper/2026/eccv-yang26.pdf), [face warping paper](https://arxiv.org/pdf/2404.12322)). I found no measurement of MediaPipe or GLR on game heads. GLR/GMR trained on studio captures and/or synthetic renders (model cards in `gnm/prediction/models/cards/`).
- I found no project that turned old game faces into realistic ones by model fitting (two searches; not proof).
- Our advantage: we have the 3D mesh and UVs. Render with a known camera, detect in 2D, back-project onto our mesh, fit identity to 3D points. Depth then comes from the old head, not from a network's guess.
- Colours: GNM is textureless (`README_BODY.md:232`). Sample our painting at the landmark regions (cheek, brow, lip, iris), ignoring painted shadows. XR Blocks paints skin from a photo with a cloud image model (Gemini): a possible later step, not offline.

## 5. Recommended path

1. Python 3.12 tool, `pip install -e ".[predict-all]"`. Windows rendering needs LLVM (prediction README).
2. Render each head unlit: front and two 3/4 views, known camera.
3. Run large GLR; drop high-uncertainty points. Fallback: mark 68 points by hand on failures.
4. Back-project to the mesh; solve similarity + identity by ridge least squares on skull-fixed points (one solve, no JAX). Expression: neutral, or solve it only to absorb painted smiles.
5. Compare with GMR and the multi-image Fitter on the same renders; keep what looks closer.
6. Optional: non-rigid ICP term (nose, chin, cheek, jaw), since 729 points miss skull and ears.
7. Transfer to GNM **Body**: head identity numbers do not transfer (`README_BODY.md` "Compatibility"); refit the body's face modes to the fitted head's vertices (untested).
8. Sample colours, write one data file per head. Race shapes (ears, snouts) are separate sculpted additions.

**Risks**
- Likeness lives largely in the painting; shape alone may look generic. Texture transfer may be needed, not just four colours.
- Regularisation pulls toward the average face.
- A few hundred triangles give coarse noses and lips.
- Elves and beast races fall outside adult human space.
- **JAX has no GPU on native Windows** ([docs](https://docs.jax.dev/en/latest/installation.html)): the Fitter runs on CPU or experimental WSL2; time per head unmeasured. [LiteRT has Windows wheels](https://pypi.org/project/ai-edge-litert/).
- A Rust port of TFLite inference is unchecked; step 4 alone is easy in Rust.

## First experiment (meant for under two hours; not timed)

1. Six clearly different human heads, front render each, flat light.
2. Upload nothing: run `examples/run_landmarks_on_image.py` then `fit_gnm_to_image.py` locally (downloads about 3.6 GB). Intrinsics are estimated here; fine for a first look.
3. Look at the landmark overlay (do eyes, mouth, jaw land?), then six neutral grey GNM heads tinted with sampled colours, shuffled, beside the originals.
4. The owner matches them. 5-6 right: build the tool. 2 or fewer: try step 4's mesh fit, then texture transfer. If the overlay is wrong, hand-mark 68 points on two heads before judging GNM.

## Unchecked

Anything run; GLR on our renders; VRAM and speed on a 4060; CPU Fitter time; GMR card accuracy figures; Kaggle weight pages; X and Reddit posts (not searched directly); the XR Blocks and YouTube demos (not played).
