# Sliders a person understands (`human-measures`)

The ready-made human ([`parametric-human.md`](parametric-human.md)) comes with hundreds of shapes called `body_017`. This part turns them into "height",
"weight", "nose width", and into people made ahead. For any game and any model with joints. Code: `sf_human::measures`; data: `sf.human.*` records.

## Owner
- 2026-12-25: "we'll provide humanoit - like solution", the way of Humanoit and Google's head; "a nice set of lanes to do before tonight".
- 2026-12-20: a ready-made parametric human, body and face, is "pretty important" and belongs with character creation.
- What the player sees of it is the page of `human-creator` (`docs/reviews/sheet-human-creator-2026-12-25.html`), which waits for its answer. Every option there
  needs named sliders and ready people; nothing here chooses between them.

## Industry comparison
Opened 2026-12-25, by commit:
- [GNM `README_BODY.md`](https://github.com/google/GNM/blob/69a73d4/gnm/shape/README_BODY.md): a person is drawn from standard normal numbers, one for each row of
  `skeletal_pca_mapping` and each `body_*` and `face_*` shape; typical range -3 to +3; no gender, age or weight in the data, adults mostly of North America and
  Europe. **Taken: that is the population we measure.** Its [68 face points](https://github.com/google/GNM/blob/69a73d4/gnm/shape/data/landmarks/head_sparse_68.txt)
  (three vertices with weights each) are our face points, not picked by us.
- [SMPL-Anthropometry `measurement_definitions.py`, `measure.py`](https://github.com/DavidBoja/SMPL-Anthropometry/blob/d8f43bc/measure.py): a length is a distance of two
  points; a girth is a cut by a plane across a bone, kept to one body part, then the convex hull's length (a tape does not follow a hollow). **Taken.**
- [Anny `anthropometry.py`](https://github.com/naver/anny/blob/8f35dc2/src/anny/anthropometry.py): weight = volume of the closed mesh times 980 kg/m3. **Taken.** Its named
  sliders (age, sex, weight) are shapes of MakeHuman's mesh: using them means fitting one mesh to the other first. Not tonight; children would need it.
- [MakeHuman `modeling_sliders.json`](https://github.com/makehumancommunity/makehuman/blob/a8bc2d5/makehuman/data/modifiers/modeling_sliders.json): sliders are a file, by part of the
  body. Each is sculpted by hand; ours are solved, so one more costs a line.
- [SHAPY `README.md`](https://github.com/muelea/shapy/blob/a5daa70/README.md): shape from measurements and words, learned the same linear way (non-commercial licence: read, nothing taken).
- **Not opened:** Allen, Curless, Popovic 2003 and Blanz, Vetter 1999, named in the order (every host of the papers is blocked in this session). A search confirms only
  that both change named attributes along directions found from example bodies. The solution below is ordinary linear algebra and does not rest on them.

## Reuse check
- `evaluate`, `Mix`, `HumanShape`: a solved slider *is* a mix, so nothing downstream learns a new word. `sf_records`: definitions and people are records; a mod adds or patches them.
- Crates: `nalgebra` would solve the systems, but the workspace does not name it and one Cholesky of a small matrix is 20 lines. The hull of a cut is ours too (a 2D hull, 15 lines).
- ANSUR II (US Army, 2012; 4,082 men, 1,986 women, aged 17 to 58; [copy read](https://github.com/senihberkay/US-Army-ANSUR-II/tree/da756f4)): only the averages below are used, no rows are stored.

## How
1. **Measure.** `Ruler` reads each `sf.human.measure` off a mesh: `Path` (through points, or along one axis with its sign), `Extent`, `Girth` (at a height, or the widest or narrowest of a
   stretch), `Volume`. Several parts are averaged, so left and right count alike.
2. **Look at many bodies.** `fit` draws people from `sf.human.population`, each with its opposite (the pair cancels what is not linear), and finds by least squares how each measure
   follows each number `z`: `m = mean + J z`.
3. **Solve.** A slider wants changes `d` of some measures and 0 for those it holds. Rows of `J` for them, in spreads: `A`. Then `z = At (A At + r I)^-1 d`: of all bodies that fit, the nearest to
   the average, which for a normal population is also the likeliest. What is not named follows as it does in people: a taller person gets longer arms.
4. **Refuse.** A slider the model cannot follow (it reaches under half of what it wants, or moves what it holds by as much), a point or joint the model lacks: left out and named in `left_out`, never a wrong slider in silence.
5. **Limit.** `limit(person)`: each slider to its range; then the sliders of one page together to `farthest` from the average, pulled back alike. So no two harmless sliders add up to a body
   that cannot exist. Lengths come from the sliders' products, no model is needed.

The result (`.sliders.ron`, beside the cooked model) is made once, off the game, and names the records it came from: `is_for` says when it is old, `fits` whether it was made from this very body (points, joints, shapes), whatever the records say.
`HumanLibrary` reads it with the model, refuses the one of another body (its shapes would turn at random), and passes every person through `limit`; `Human::shape` keeps what was asked.

## Records (`superfargoth/base/framework/records/human.ron`)
| Kind | What |
|---|---|
| `sf.human.point` | a named place: a joint, or vertices of a group with weights, or a place between two joints |
| `sf.human.measure` | what is measured, its unit, and the range an average human must lie in (else the points are wrong: reported) |
| `sf.human.slider` | the page, `changes` (measure: spreads at 1), `holds` (names or patterns), range |
| `sf.human.preset` | a person: weights by slider or shape name |
| `sf.human.population` | which numbers make a person, how many bodies, `farthest` |

One more slider needs: a file. One more person: a file.

**Sex and age come from people, not from taste.** ANSUR II, both sexes counted alike, in spreads. `build` (−1 a typical woman, +1 a typical man): half the difference at the same height,
weight and age (shoulders +0.44, chest +0.16, waist −0.05, hips −0.58, upper arm +0.30, thigh −0.42, calf −0.15, neck +0.60, cheek width +0.38, face length +0.33). `age` (one step: ten years, from
the average): chest +0.33, waist +0.38, hips +0.24, upper arm +0.21, thigh +0.17, calf +0.12, neck +0.19 at the same height. They are soldiers, so the old end is fit; wrinkles and grey hair belong to
`human-looks`. `muscle` is measured at the same height and weight as a smaller waist; how much goes to arms and chest is a guess (no source separates them by tape).

## Open
- The real model was fitted on 2026-12-25: 28 sliders, nothing left out. The body's group `head` holds the head model's vertices in another order, so the face points are places in
  the body's group, found by position against `gnm_head.npz`. Still open: `neck_girth` moves the neck by 0.11 of a step, and `muscle` thins it.
