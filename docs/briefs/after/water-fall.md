# water-fall: falls and rapids as words on a river (lane water, branch `claude/after-water-fall`)

**For the owner to try:** scene `level-source-sea`, panel (Insert) "Go to camera": `rapids`, `fall`, `riffle`, `mouth`, `under`. Look for one water from
the spring to the sea, white water over the stones, a pool under the fall to dive in. Page with three looks for rapids, two questions:
`docs/reviews/sheet-rapids-2026-12-25.html`.

## Works (researched: spec `superfargoth/docs/specs/water-falls-rapids.md`)
- A point of a level's `Course` says how the bed goes down to the next: `down: Fall(at, drop, face, pool)`, `Rapids(steps, pool, stones)`
  (`sf_level/src/descent.rs`). One more needs: a word in the level file. Ground only: speed, falls, foam and spray follow from the solve.
- `source-sea` (levels): 3 m3/s, rapids of 7.8 m in 7 steps, a 9.5 m fall, a pool 3.5 m deep, a riffle, mouth, sea to 16 m. Rests in about 10 s
  on the first start (then read back).
- Nobody has seen it; no graphics card here, no milliseconds. The scene turns on foam and reacting water with flags; the game's defaults are unchanged.

## Tests (Linux, 25 December; CI never ran)
`sf_level` whole, `mw_exterior_bevy` `level::` (314) before the merges of `claude/after`; after them `sf_level` whole, the scene's two tests and clippy of
`sf_level`, `sf_level_bevy`, `mw_exterior_bevy`, `sf_sample` with all targets. Not run: `cargo deny`, `cargo hakari` (no manifest changed).
`tunables-catalog --check` fails on `character.human.enabled` (`sf_human`, not this lane's).

## Known
- If a level's river runs on below sea level past its drain and round its sides, the solver fills the whole sea floor and seems to hang: the drain
  must be as wide as the wet valley. A level check for it would help the next author.
- From the drain (x 6) seaward the sea draws the channel. Whether the change shows is WA-50 question 1.
- Research was limited to code on GitHub; talks and papers on rapids were not reachable (listed in the spec).

## For the laptop
`bash bevyrrowind/tools/owner_launch.sh scene level-source-sea`: does it open, and does camera `mouth` show a step or a strip of dry sand?

## Next
1. The owner's answer, 25 December 18:00: C (standing waves AND spray); a swimmer is only carried, never pushed under. Not begun. Compare with `fall_bubbles`' way of asking for the spray.
2. Rows not begun: `water-seam` (J7 foam across rims, J8 panel), `water-below` (U1-U4 are built as code; compare with the spec and look with this
   scene's cameras `under`, `under-fall`, `deep`), `water-rivers`.

## Lines for the shared files
- CHANGELOG: Falls and rapids are words on a river's course in a level file; scene `level-source-sea`, spring to sea (WA-50).

MERGED: `claude/after-water-fall`. The next run of lane `water` begins with row `water-below` or `water-seam`, on its own new branch.
