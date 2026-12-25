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

**NOT in `claude/after`:** the slice below was ready after the last cut (20:12) and stays on `claude/after-human-dress`. All before it is in. First act of whoever goes on: merge `claude/after` (seen
at 20:20: one conflict, `sf_human/src/fit/mod.rs`; eb81b20f3 there changed the fit too), run the tests named below, merge back.

**Built 25th, 19:05 to 20:25:** a garment as a file (tested with the races' and faces' work of the same evening merged in: `sf_human` 85, `sf_human_bevy` 24, `mw_exterior_bevy` `level::human` 9, clippy of the three). `sf_human/src/fit/file.rs` (`GarmentFile`, `.sfgarment`), read by `HumanLibrary` from `<models' folder>/<model>/<name>.sfgarment`
before the wardrobe's row of that name; `Garment::paints` and `painted`: pictures by path, several on one garment; `OldPiece::paint` carries them through `lay`; `HumanMaterials` (set in
`mw_exterior_bevy/src/exterior.rs`) makes the material as for any other model. Nothing to see yet: no such file exists until step 1 below.

**Of the engine, hosted in the game** (`direction.md` 17:50, finding 2): `mw_exterior_bevy/src/level/human.rs` needs `mw_assets::SharedVfs` (only to hand the clips' files to `human_moves.rs`) and
the game's `crate::exterior::WorldSetup` (order of the spawn). All else in it is `sf_*`.

**Checks:** `sf_human` `fit::`, `parts::`, `races::` (24), all of `sf_human_bevy`; `mw_exterior_bevy` `level::human` (8), clippy of the three, `check -p bevyrrowind`. MERGED: `claude/after-human-dress` up to 09b3cfce3, not the slice of 20:25.
On a fresh cloud machine first `git lfs pull --include "bevyrrowind/assets/animation/quaternius/**"` (else nobody walks in the scene's test) and
`apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev`, or nothing with Bevy's window compiles.

- `level/human_tests.rs`: the walking test gave each person's limit to whoever a query named first; it now pairs them by place. The disk of a cloud machine fills up: `CARGO_INCREMENTAL=0`.

**Next** (this session's room is used up: a fresh one goes on here)
1. The adapter: an example in `mw_bake` beside `old_bodies.rs`, whose `old_body` and `old_part` already read a race and a part from the install; `lay` takes just those: `Person` as there, `CharacterState::worn` = `mw_actors::wearable_id(item, female)`, its parts from
   `Wearable::parts`; `Paint` from the cooked material (path, alpha, both sides); then `GarmentFile::new(..).to_bytes()`. Look: white, so that the picture keeps its colours. One shirt, one cuirass.
   Which pieces are stiff and what a slot lies over belongs in a file beside `bevyrrowind/base/bake/old_bodies.ron`.
2. `human-peoples`: the page waits for its answer; the spec is not written. What every option needs: an extra shape from a few pulled points with soft reach, the reach measured **along the skin**, or a pulled ear
   drags the scalp behind it (Blender's falloffs and its walk over the triangles: `transform_generics.cc`, `transform_convert_mesh.cc` in its repository). MakeHuman's ear files are CC0, but number another mesh.
3. `hair-colliders`, `head-rig`: not begun.

## For the laptop
After `human-core.md` "The real body": put `gnm_body` in place of `made-up` in `bevyrrowind/base/levels/human.ron` (do not commit) and open `level-human`. Wanted: every log line with `human` in it
(a garment that cannot be worn says why), and the time of the first `human "gnm_body": built in ... ms`. Do shirt, trousers and boots sit on the real body, above all at armpits, crotch and ankles?

Lines to add. CHANGELOG: "The ready-made human wears clothes, armour and hair that follow every body (`sf_human::fit`), scene `level-human`."
