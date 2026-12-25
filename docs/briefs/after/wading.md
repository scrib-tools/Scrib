# Feet that wade splash (row `wading`, lane touch)
**Researched 25th, 16:10** (after it was built): spec `superfargoth/docs/specs/wading.md`, page `docs/reviews/sheet-wading-2026-12-25.html`. The build holds; the differences to others stand in the spec.
**Answered (25th, 18:00: B plus the spray of C, and a fast river foams round standing legs) and built, 1 and 2 of the spec; 3 (rings under a slow foot) needed no code, the body's ring is there to be judged. All off in the game.**
**To test, new:** `bevyrrowind scene level-wade-river`: a river, slow where wide (0.6 m/s), fast where narrow (2.3 m/s), one person standing in each. Look for: foam round the legs in the fast stretch that trails
downstream, none in the slow one. Insert: first slider, 0 = as it was. In the game: console `water.reactive.foam_current 4`. And on `level-wade`: the runner throws large drops and spray, the walker small ones.
**To test:** `bevyrrowind scene level-wade` (switch "Legs splash", Insert; on there, off in the game: `fx.wading.enabled`). You start on a dry deck, the pool gets
deeper to the east, one person walks and one runs through it. Look for: a small splash at the foot at each step in shallow water, water thrown ahead of the
legs where it is deeper, more at a run; a few drips back on the deck; nothing while you stand still.
In the game: console `fx.wading.enabled true`, then walk into any water.

## How
- Rule of one foot: `sf_fx/src/wade.rs`, by the foot's own speed. Numbers: `wade` in `base/records/water_fx.ron`; looks: `base/records/fx/wade_{push,drip}.ron`, and `splash_small` for a step. All guesses. One more needs: a file.
- Engine: `sf_water_fx_bevy/src/wading.rs` (`WadingPlugin`; the host lists feet in `WadingFeet`), `sf_controller_bevy` `drawn_feet`.
- Game: `mw_environment_bevy/src/wading.rs` lists the feet of who is within `reach_m` of the eye. Off, no water or no `wade`: nothing is looked at.
- Wiki `particles.md` "Splashes"; check WA-48.

## Tested
25th, green: `sf_fx` and `sf_water_fx_bevy` whole; in `mw_environment_bevy` the wading and falling-in tests and the corpses'; in `mw_exterior_bevy` the wading level, the effects gallery, the fire level; clippy of the five crates; the censuses; hakari. Not run: CI, `cargo deny`, the app, a window.

On the merge that went into `claude/after`: `cargo check --workspace --all-targets` clean, the named tests of the two game crates green again; clippy not run again there.

## Nobody has seen
- Any of it on a screen; no milliseconds. Whether 26 drops for a step and 14 for a push are too many or too few.
- Real creatures: their legs count if their graph names them as carrying (`support`); a rat's or a guar's were not looked at.
- Somebody who stops far from the player goes to rest at once and no longer drips.

Slice 2, 25th 19:30 (Bangkok), green: `sf_fx` whole, `reactive` in `sf_water_bevy` and `mw_environment_bevy`, `wading` there, `level::wade_tests` and `level::effects` in `mw_exterior_bevy`.
`level/wade_tests.rs` needs of the game: its scene list, its catalog and the base records; the rule itself is all in `sf_water_bevy` and `sf_fx`.

## Next
1. The owner's look, then `ab fx.wading.enabled false,true` with several people in the water.
2. WH-2 to WH-4 of the old row (`bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:164); WH-4 (wet band) and spray at the shore touch the shore's files.
3. The sample has no wading yet: it has water; its host would list its people's feet the same way.

4. The gallery `level-particles` is full (64 emitters, one more file with a stand breaks its tests): give it pages or a budget of its own first.

## Lines to add
- CHANGELOG: Runners' legs throw spray (`wade_spray`); a fast river foams round who stands in it (`water.reactive.foam_current`, 0 in the game, 4 on `level-wade-river`, WA-51).
- CHANGELOG: Feet that wade splash, push water ahead and drip (`fx.wading.enabled`, off; scene `level-wade`).
- ROADMAP: WH-1 `[~]` built, headless, off; awaiting the owner's look (WA-48).
