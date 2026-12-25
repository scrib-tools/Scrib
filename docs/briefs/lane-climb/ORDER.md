# Order for the cloud lane `claude/lane-climb`: real trees and rocks

The rows are in `docs/briefs/lanes/climb.md` on `claude/orders`, under `COMMON.md` there, which wins over everything
(`git fetch origin`, `git show origin/claude/orders:docs/briefs/lanes/climb.md`). Read both at the start of every slice. The general rules
(start, machine, delivering, one builder at a time) are those of the lane's first order: `git show 91c396f2e^:docs/briefs/lane-climb/ORDER.md`,
without its rows. Its rule for the start holds: a last commit younger than 60 minutes that does not begin with `Order:` means another session is at work.

State, 2026-12-24 12:00 Asia/Bangkok (04:55 UTC). The bake rows are in main (batch 9, #37).

| Row | State |
|---|---|
| 1 | Done: 34bef97ff. |
| 2 | Done, with the forest's part of row 4: dc0f75bd8 to 7840d5a04. The run of 5a919a70a is for rows 1 and 2; it was still queued. |
| 3, rest of 4 | Built: 7be591c1b, 718650e17, 3e5a52ef3. Named tests and clippy green here; needs a CI run of its own. |
| 5 | Not begun. Research and a build order: `rock-taste-research.md` beside this file. |

Next:
1. The run of 5a919a70a: green, then READY for rows 1 and 2 names it. Red: repair first. While it is queued or running push only with `[skip ci]`; then an empty commit without the mark starts the run for rows 3 and 4.
2. Row 5, in the order of the research note's section 8. First its M6c: `WorldScatter::place` returns, and `world_walk.rs` prints, what `scatter.budget` cuts, with the data of sections 4 and 7. Then M1 + M2 (size tiers, size per
   unit), M3 + M5 (kind by place), M6a/b, M7 if there is time. A file without the new fields must bake byte for byte as before. All its values are guesses: articles and talks were blocked, only 0 A.D.'s and Veloren's code
   and one geology textbook were opened. Print the land per climate class before narrowing the plants' classes. Textures per rock class: `bevyrrowind/base/worldgen/rock_textures.toml`, `[class]` is still empty.
3. Open from row 3: no test compares a bake with a digest from before; `add_game_models` (`mw_exterior_bevy/src/worldgen.rs`) is only compiled; `docs/wiki/engine/content-as-data.md` lacks a row for `scatter_models.toml`.
   `bevyrrowind/docs/visual-checks/rendering.md` says `meshes/f/terrain_rock_wg_01/05.nif` are not in the install, so the two rock records named in `scatter_models.toml` may not resolve; library rocks stay then.
READY by 20:00 today; from then on COMMON.md rule 1. An agent's context ends at 260k tokens: give row 5 to a fresh agent, in two slices.
When all rows are done, remove this folder and write `READY, lane DONE`.
