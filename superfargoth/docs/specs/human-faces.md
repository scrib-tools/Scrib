# An old head becomes a person (`human-faces`)

A game or a mod has people with old heads: a few hundred triangles and a painted picture. This part finds the numbers of the ready-made human
([`parametric-human.md`](parametric-human.md)) that come nearest to such a head, and its colours. Once per head, off the game, one text file each.
For any game and any model. Code: `sf_human::faces`; data: `framework/records/human_faces.ron`.

## Owner
- 2026-12-25, 13:40: "the google model to adapt to each character (having each Morrowind face fed into the model might be enough for it to tune it and
  produce the realistic looking version)"; "the big challenge is to have the body fit the texture, size and build of each race".
- 2026-12-25, 15:19, on `docs/reviews/sheet-human-faces-2026-12-25.html`: **B** (shape, colours and the painted marks). "when both disagree, it should be more like a real person. I'll be the ultimate judge I think".
- 2026-12-25, 18:00, on six real heads fitted with Google's own fitter: "5 or 6" of 6 right. "The way works: go on with all the faces like this" (as the coordination wrote it down).

## Industry comparison
Opened 2026-12-25. The survey of tools and licences is `docs/research/gnm-fitting-2026-12-25.md`; read here is code that does this very step:
- [Basel Face Registration Pipeline `Registration.scala`](https://github.com/unibas-gravis/basel-face-pipeline/blob/master/src/main/scala/registration/Registration.scala)
  (Apache-2.0): a face model laid onto a foreign mesh. Similarity from clicked points, the points as a condition on the model, then the surface in six steps with the
  prior from 1 down to 1e-6; from the fourth step on only pairs nearer than 4, 2, 1 mm count, and none within 8 mm of an open edge. **Taken: steps that loosen the prior
  and tighten the distance, no pairs at open edges.** Their last prior is for scans of 100,000 points; ours stays, see "Few polygons".
- [eos `linear_shape_fitting.hpp`](https://github.com/patrikhuber/eos/blob/master/include/eos/fitting/linear_shape_fitting.hpp) (Apache-2.0): shape from points as one
  regularised linear system, every row weighted by 1/sigma^2, unknowns in standard deviations. **Taken: the weights are sigmas in metres, so the prior needs no taste.**
- [menpo3d `nicp.py`](https://github.com/menpo/menpo3d/blob/master/menpo3d/correspond/nicp.py) (BSD): "active" non-rigid ICP: points first, then nearest surface,
  each step put back into the model's span. **Taken: the result is always a person of the model.** Free vertices after that (its unprojected form) would copy the old polygons.
- [GNM `regularized_least_squares.py`](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/shape/fitting_utils/regularized_least_squares.py): the same system, one
  number for the prior. [GNM Prediction](https://github.com/google/GNM/blob/69a73d4e70c0daacdb2af9e71cc8e52260868781/gnm/prediction/README.md): 729 points with a sigma each from a picture.
  **Taken as an input**: its points and sigmas can be laid beside a head (see "Points").
- Not opened: Unreal's Mesh to MetaHuman (pages blocked in this session). No project was found that did this for old game heads.

## Reuse check
- `sf_human`: `Deltas`, `evaluate`, the named points (`sf.human.point`, 68 of the face are Google's own), the Cholesky of `measures`.
- `parry3d` (in the workspace) has nearest point on a mesh; an old head has a few hundred triangles, a plain loop is enough and keeps `sf_human` light.
- `eos`, `scalismo`, `menpo3d`: C++, Scala, Python. The solve is one small linear system; the way is theirs, the code ours.
- `image` (already used by `mw_bake`) packs the page's pictures, in the tool only.

## How
Unknown: the numbers `z` of the face (standard deviations, `numbers` in the record) and where the old head sits (turn, shift, one size). The model is a sum, so each step
is one linear system `(I + sum JtJ / sigma^2) x = sum Jt r / sigma^2`, turn, shift and size free, `z` held by the prior.
1. **Start.** With at least three points not in a line: the best turn, shift and size for them (Horn's quaternion). Else the head faces +Z, Y up: top, front and width are laid on the average head's, from several
   sizes; the one that ends nearest wins.
2. **Points**, when there are any: `sigma` each.
3. **Surface**, both ways: skin of the model to the nearest place of the old head, and the old head's own corners to the model's skin. Along the normal in full, across it hardly
   (`slide`). A pair counts when both face the same way, lie nearer than the step's `reach`, and not at an open edge (the neck).
4. Steps from `prior` stiff to 1 and `reach` wide to narrow, from the record.

**Few polygons say little.** A thousand pairs on one flat cheek are one observation. All pairs together weigh as much as the old head has corners in play, so a head of 80 corners pulls less than one of 800, and
what it does not say stays the average person's.

**How sure.** `sure` = the share of how faces differ that this head pins down: 1 minus (spread left after the fit / spread among people), summed over the skin of the face. 0: we know nothing, 1: everything.
`error`: how far the old corners lie from the new skin as it will be shown, no number past `farthest` (middle and worst twentieth), in metres. A head far from any adult human (a snout) has a large `error`: it is written, marked `fits: false`, and the reason is said.

**Exaggeration.** `person(exaggerate)`: the numbers times one factor, each held inside `farthest`. The file keeps the numbers as found, so the factor can change without a new solve.

**Colours.** A colour is a record line: a name, the points it is read around, a radius, which share of the light to dark texels counts. Each point goes from the new face to the old mesh, its picture is read there. Skin takes the middle,
brows the dark, so painted shadows do not count as skin. Read in linear light.

## Painted marks
Way B, the owner's choice: brows, lips, scars and tattoos lie faintly on the new skin (`faces/marks.rs`, `marks` in the record). At each vertex of the face the old picture is read as a share of the
skin's colour. Paint is told from painted light as in a retinex: the logarithm of the picture less the logarithm of its surroundings
([GIMP `contrast-retinex.c`](https://github.com/GNOME/gimp/blob/master/plug-ins/common/contrast-retinex.c), opened 2026-12-25; the idea, no code of it).
- Its known fault is a light rim beside dark places. So the surroundings are averaged twice, the second time over their lighter part.
- Only lightness is taken out, never hue: green paint stays green, however wide it is.
- What is weaker than `quiet` is noise, the rest is kept by `strength` and ends at `most`. Around the eyes nothing is taken: the painted eye would lie on real lids.
- One colour for each vertex, no picture: the head has 17,821 of them ([`README_BODY.md`](https://github.com/google/GNM/blob/main/gnm/shape/README_BODY.md)).

A person with `Human::head` has the head's skin colour on all toned skin, with the differences between face, hands and body of its people, and the marks over it. A person's own `shape` wins over the found numbers.

## A head fitted elsewhere
On six real heads Google's own fitter (its points and its losses, from one picture of the front) gave faces the owner knew again; our own quick fit made every mouth too narrow (laptop, 2026-12-25).
Its result is a head of Google's **head** model, whose numbers mean nothing for the **body** model: `README_BODY.md` "Compatibility", read at 69a73d4, says so, and that the body's
`head` group has the same 17,821 vertices. So `Fitter::follow_head` takes the places, not the numbers:
1. `<head>.fitted.obj`: the vertices at rest, in the order of the body's group `head`, which is not the head model's (`superfargoth/tools/head_order.py` finds it by place; `superfargoth/tools/fit_heads.py` writes it; any program or a sculptor may). Another count of vertices is refused.
2. Every looked-at place of the skin is held to its own vertex, `sigma` apart, all together worth `places` separate ones (`fitted` in the record), and the face's numbers, turn, shift and size are solved as
   for points. No nearest place is searched, so a mouth cannot slide.
3. The numbers stay; the old head is laid on that face by turn, shift and size alone. Size, colours and `error` come from there.
`gap` in the file says how far the shown face is from the fitted head (middle of the skin): what 100 numbers of the body cannot say, or `farthest` cut off. The person at rest is written, so a painted smile stays out of the shape.

## Points
A text file beside the head, optional. Names: a `sf.human.point`, or `head#1234` (vertex by its place in a group, so a detector's vertex numbers work as they are). Where:
`At` a place on the mesh, `Picture` a place in the head's own picture, `View` a pixel of one of the views the tool draws (front, two three-quarter).
The last form is for detectors and for clicking by hand.

## The file (`<head>.face.ron`)
`source` (hash of head, points, model and records: `is_for` says when it is old), `numbers`, `colours` (linear), `marks`, `size`, `sure`, `error`, `fits`, `notes`. A person's file names its head; hair and beard stay parts.

## Open
- **No real head and no real model has been opened by this.** Proven on a made-up head with six numbers, 4.6 mm from the average face: found again to 0.14 mm from 2,300 triangles
  without points, the same from a head turned away with five points; from 196 triangles nearer than the average, but its nose is lost (the polygons jump over it). So points matter most for few polygons.
- `sure` counts what the corners could tell when they are right; it does not know that a detail was between two corners. It is too good for coarse heads (0.92 for the 196 triangles).
- Painted features (wrinkles, tattoos, a painted eye line) are not in the shape. They come over as colour only ("Painted marks").
- An old head with an open mouth or a painted smile: expression is not solved, it goes into the shape.
- `gap` on the real body is not known: its face numbers are what is left beside its bones and build, so a very wide or long skull may not be reached.
- A sharp painted shadow is not told from paint and comes along as dirt. Wide dark paint loses its darkness in the middle, not its hue.
- The iris' colour is read and not used: the eye's look is named by surface (`human.ron`), one for all people. Fine wrinkles are thinner than the vertices are apart.
- Size: the old head may be larger than life. `size` is written, not used: whether a game keeps large heads is `human-races`' choice.
