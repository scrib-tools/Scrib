# human-dress (lane dress), 25 December, evening

**For the owner:** scene `level-human`, Insert, "Clothes": shirt, trousers, boots, cuirass, **helmet** and long hair on and off on the left of three people; then drag Leg length and
Weight. Your pick is in: armour is made to measure and stays flat (B); hair shows wherever the helmet does not cover it (the middle figure wears both). All are cut from the
stand-in figures, so they are as square as those. New page with two questions, how elves, orcs, cats and lizards get their heads: `docs/reviews/sheet-human-peoples-2026-12-25.html`.

Researched: yes. Spec `superfargoth/docs/specs/human-dress.md`. Off in the game (`character.human.enabled`). Nobody has seen it drawn. CI never ran.

**Built in this run**
- Helmet and hair: `Garment::kind` and `flattens`, `flatten` in `fit/wear.rs`; rows `helmet`, `long_hair` in `wardrobe.ron`, part `nape` in `parts.ron`; a shell can be cut by boxes (`within`).
- **A fault repaired in what was merged at 16:04:** `Surface::ray` (`fit/surface.rs`) took parry's feature id for the number of the triangle, which it is not, so every ray read triangle 0; and a ray
  along an edge missed. It decides which skin is hidden and whether something pokes through. Now with a test of its own.
- `lay` (`fit/lay.rs`): a garment made for another body onto the template. **No tool calls it yet**, and it has only seen made-up bodies.

- **A second fault repaired:** trousers of the square figure hung on the ankles at the hip (`transfer_weights` judges by flat faces and fills blocky edges from far away). Cloth near the skin now takes the joints
  of the skin under it (`near_skin` in `fit/bind.rs`); the real, smooth body was probably hardly touched by it.

**Checks:** `sf_human` `fit::`, `parts::`, `races::` (24), all of `sf_human_bevy`; `mw_exterior_bevy` `level::human` (8), clippy of the three, `check -p bevyrrowind`. MERGED: `claude/after-human-dress`.
On a fresh cloud machine first `git lfs pull --include "bevyrrowind/assets/animation/quaternius/**"` (else nobody walks in the scene's test) and
`apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev`, or nothing with Bevy's window compiles.

- **Third fault, seen on the real body (25 December, 20:00):** cloth beside the open edge of what lies under it (waistband, hair) was lifted by its distance to that edge, again and again; a cuirass stood 14 cm off the skin (22 on a heavy body): `Surface::height` (`fit/surface.rs`) now gives none there.
  Shell edges slide along the skin into a smoother line (`clean_edge`, `fit/shell.rs`), not cut through triangles. Numbers: `edges_on_a_converted_model` (ignored) in `fit/edge_tests.rs`. Not seen in the game since; the shirt still reaches down to the crotch, as `torso` does.
- `level/human_tests.rs`: the walking test gave each person's limit to whoever a query named first; it now pairs them by place. The disk of a cloud machine fills up: `CARGO_INCREMENTAL=0`.

**Next** (this session's room is used up: a fresh one goes on here)
1. A garment as a file (`.sfgarment`, as `file.rs` does for a model), read by `HumanLibrary` from the models' folder. `Garment` needs pictures, one for each piece (`OldPart::picture` has them; the look has only
   a colour): a surface for each picture in `figure_model`, and `sf_human_bevy/src/make.rs` finds a garment's look by the material's name.
2. The adapter: an example in `mw_bake` beside `old_bodies.rs`, whose `old_body` and `old_part` already read a race and a part from the install; `lay` takes just those. One shirt, one cuirass.
   Which pieces are stiff and what a slot lies over belongs in a file beside `bevyrrowind/base/bake/old_bodies.ron`.
3. `human-peoples`: the page waits for its answer; the spec is not written. What every option needs: an extra shape from a few pulled points with soft reach, the reach measured **along the skin**, or a pulled ear
   drags the scalp behind it (Blender's falloffs and its walk over the triangles: `transform_generics.cc`, `transform_convert_mesh.cc` in its repository). MakeHuman's ear files are CC0, but number another mesh.
4. `hair-colliders`, `head-rig`: not begun.

## For the laptop
After `human-core.md` "The real body": put `gnm_body` in place of `made-up` in `bevyrrowind/base/levels/human.ron` (do not commit) and open `level-human`. Wanted: every log line with `human` in it
(a garment that cannot be worn says why), and the time of the first `human "gnm_body": built in ... ms`. Do shirt, trousers and boots sit on the real body, above all at armpits, crotch and ankles?

Lines to add. CHANGELOG: "The ready-made human wears clothes, armour and hair that follow every body (`sf_human::fit`), scene `level-human`."
