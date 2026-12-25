# Ready-made parametric human: which one (2026-12-25)

## Answer

**GNM Body v4 (Google)**: one mesh with body, head, hands, eyes, teeth and tongue, so there is no neck to join. Linear blend shapes plus skinning, no neural network at run time, Apache-2.0 code and weights. Weak point: its sliders are unnamed PCA modes (no gender, age or weight slider), and the body is a 4-day-old preview.

Fallback for named sliders and children: **Anny** (or MakeHuman/MPFB2 CC0 data directly).

Read from shallow clones (no code run) plus the GNM and MHR data files, opened with numpy, pickling off. Commits: GNM `69a73d4`, MHR `f03a9bf`, anny `8f35dc2`, mpfb2 `30c159e`, humanoit `31ebd49`, SOMA-X `01ab5b5`, momentum `d81786b`.

## Licences

| Candidate | Code | Data / weights | Extra terms |
|---|---|---|---|
| GNM | Apache-2.0 (`GNM/LICENSE`) | Apache-2.0 ([HF card](https://huggingface.co/google/gnm-v4)) | none listed; consent and non-identifiability statement (`README_BODY.md:229`) |
| MHR | Apache-2.0 (`MHR/LICENSE`) | Apache-2.0 (`LICENSE.txt` inside the asset zips) | none found |
| Anny | Apache-2.0 | CC0 MakeHuman data (`README.md:128-130`) | optional SMPL-X topology is non-commercial (`:134`): never fetch it |
| MPFB2 | GPL-3.0 (`LICENSE.md:15,29`) | CC0 (`LICENSE.md:62`) | none |
| humanoit | MIT | mixed: MetaHuman data under Epic's terms, MHR path Apache (`LICENSES.md`) | do not take its characters |
| SOMA-X | Apache-2.0 | HF assets, card not opened | some backends need separately licensed models |
| momentum | MIT | (a library, not a character) | none |

## The candidates

**GNM Body v4** (files verified)
- `gnm_body.npz` 78.7 MB, `gnm_head.npz` 53.8 MB, no login, SHA-256 matches the card. [Repo](https://github.com/google/GNM).
- 37,105 vertices, 74,000 triangles (38,978 vertices after UV seams). One detail level.
- Identity 352 = 61 skeleton + 100 body + 100 face + 80 teeth + 8 hand + 3 eyes. Expression 383 (includes tongue, pupils).
- 64 joints, at most 4 influences. Optional 88-joint twist rig: 454 vertices have 5, truncating to 4 loses up to 2% weight. **No pose correctives** (`README_BODY.md:7`).
- About 649 vertices move per expression, so deltas are very sparse (stored dense: 171 MB).
- UVs in 7 UDIM tiles. No textures, hair or clothes (`:239`). Adults, mostly North America and Europe (`:238`).

**GNM Head v4**: 17,821 vertices, 35,324 triangles, 4 joints, identity 253, expression 383. Semantic samplers (small `.npz` decoders) pick identity by gender and ethnicity, expression by label (`README_HEAD.md`).
- Head and body model share the head template: 14,704 of 17,821 vertices coincide within 0.01 mm after a (0.24, 1301.2, 13.6) mm offset; the rest differ by up to 34 mm. Same vertex group and 383 expression names. Identity coefficients do **not** transfer (`README_BODY.md` "Compatibility"). Adding head-model deltas to the body head with a falloff should work (my inference, untested).

**MHR** ([releases](https://github.com/facebookresearch/MHR/releases/tag/v1.2.2), no login)
- Per-LOD `npz` (LOD1 24 MB, LOD0 105 MB), older FBX + TorchScript (199 MB). LOD1 file is 692 MB unpacked.
- Vertices LOD0-6: 73,639 / 18,439 / 10,661 / 4,899 / 2,461 / 971 / 595 ([paper](https://arxiv.org/html/2511.15586)). LOD1: 36,874 triangles, 127 joints, 8 influences, UVs present.
- Identity 45 (20 body, 20 head, 5 hands), expression 72 FACS-like sculpted shapes, pose 204 (`README.md`).
- **Pose correctives need a small neural network** (3,000 correction shapes). Droppable, at a quality cost.
- **No eyeballs, teeth or tongue**: LOD1 is one connected surface; the paper lists a mouth system as future work.

**Anny** ([repo](https://github.com/naver/anny))
- MakeHuman-derived, infants to elders, named phenotype and local sliders, facial actions, 104-bone default rig (163 full).
- Data is CC0 text (OBJ, targets, JSON weights) plus PyTorch caches. Linear targets blended by non-linear phenotype rules (that the rules are cheap to port is unchecked).

**MPFB2**: `base.obj` 19,158 vertices, 18,486 faces (includes helper geometry). `.target.gz` sparse deltas, ears including `l-ear-shape-pointed`. No hair or clothes found in the repo; community asset packs unchecked, per pack.

**humanoit**: a Three.js editor. Its head is not joined at run time: the face rig uses the head vertices of one fitted body bind (`docs/packages.md:15`), and imported heads get a "Neck transition" blend (`docs/face-fidelity.md:20`). Characters are MetaHuman; it also has a legacy MHR body converter (`docs/packages.md:141`, `public/body/NOTICE.txt`).

**SOMA-X** ([repo](https://github.com/NVlabs/SOMA-X)): one topology and rig over MHR, Anny, SMPL and its own body. An adapter, not needed with one model.

## Missing for a game (GNM)

- Skin, eye and teeth textures; hair; clothes and refitting; detail levels.
- Bevy limit: 256 morph targets per mesh (`bevy_mesh-0.20.0/src/morph.rs:15`; 0.20.1 has the same). Pick a subset of the 383 (about 50), on a split-off head primitive. Identity is applied on the CPU when a character is made, not as morph targets.
- Elves, orcs, cat and lizard people: a linear space learned on adult humans should not reach pointed ears or snouts (judgement, untested). Same topology means sculpted extra shapes add to the basis: one file per shape.
- Named sliders (gender, weight, muscle): fit directions from samples or measurements (unchecked).

## Smallest first piece

1. Input: `gnm_body.npz` (downloaded, not committed).
2. Converter (offline, Rust): read the zip of `.npy`; keep triangles, UVs, template, 64 joints, top-4 weights, about 12 identity rows (skeleton, `body_000-005`, `face_000-005`) with their joint rows, about 10 expression rows. The `.npy` crate choice is unchecked.
3. Game: a test level; skinned mesh in A-pose; identity sliders recompute positions, normals and joints on the CPU; expression sliders drive morph weights. Skeleton sliders go through `skeletal_pca_mapping`.

## Reuse check

- Bevy: skinned meshes and morph targets exist (limit above). Use them.
- Crates: none searched for this model; a Rust GNM or MHR loader is **unchecked**.
- GitHub: humanoit's MHR converter (MIT code, `scripts/body/pack.py`) is a reference for packing and quantizing; its JavaScript evaluator too. SOMA-X for later cross-model retargeting. momentum is C++, not needed for linear evaluation.
- Own code: a small npz-to-cooked converter and the identity sum.

## Industry comparison

- [MetaHuman head and body tools](https://dev.epicgames.com/documentation/metahuman/metahuman-creator-head-and-body-tools-in-unreal-engine): blend up to three presets per region or whole, measurement-based body sliders, head transform and sculpt. A goal for our UI: presets and regions, not raw PCA.
- [MetaHuman DNA](https://dev.epicgames.com/documentation/metahuman/metahuman-dna-rig-definition-and-rig-operation) (seen as a search summary only): head and body are separate DNA files.
- Baldur's Gate 3: [preset heads, no face sliders](https://80.lv/articles/larian-explained-why-there-are-no-face-sliders-in-baldur-s-gate-3), because slider faces end up alike. GNM samples could seed preset heads.
- [Horizon Forbidden West](https://gamedeveloper.com/gdc2022/creating-and-integrating-the-many-faces-of-horizon-forbidden-west): mixes existing face assets for NPCs, decals, batch tooling for 168 heads.
- Cyberpunk 2077 creator internals: unchecked (nothing technical found).

## Errors in `wishlist/10-characters.md`, item 6

- "GNM Head ... no body": **outdated**. GNM Body preview released 2026-12-21 (`GNM/README.md:30`).
- MHR line: numbers right, but omits no eyes/teeth/tongue and neural pose correctives; TorchScript is now legacy (`MHR/README.md:44`).
- Humanoit: still right that characters are MetaHuman, but it also ships an MHR body path; the `packages.md:140` citation no longer lands (now around `:130-141`).
- Missing candidate: Anny, the ready parametric wrapper over the CC0 MakeHuman shapes the item wants to trial.
- "MetaHuman's terms make it a poor fit": not rechecked.

## Unchecked

Run-time cost for 30 characters (nothing run); look of GNM sliders and poses; whether body identity modes read as gender or weight; head-delta transfer; Anny and MakeHuman rule porting; SOMA-X and asset-pack licences.
