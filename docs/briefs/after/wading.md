# Feet that wade splash (row `wading`, lane touch)
**To test:** `bevyrrowind scene level-wade` (switch "Legs splash", Insert; on there, off in the game: `fx.wading.enabled`). You start on a dry deck, the pool gets
deeper to the east, one person walks and one runs through it. Look for: a small splash at the foot at each step in shallow water, water thrown ahead of the
legs where it is deeper, more at a run; a few drips back on the deck; nothing while you stand still.
In the game: console `fx.wading.enabled true`, then walk into any water.

## How
- Rule of one foot: `sf_fx/src/wade.rs`, by the foot's own speed. Numbers: `wade` in `base/records/water_fx.ron`; looks: `base/records/fx/wade_{step,push,drip}.ron`. All guesses. One more needs: a file.
- Engine: `sf_water_fx_bevy/src/wading.rs` (`WadingPlugin`; the host lists feet in `WadingFeet`), `sf_controller_bevy` `drawn_feet`.
- Game: `mw_environment_bevy/src/wading.rs` lists the feet of who is within `reach_m` of the eye. Off, no water or no `wade`: nothing is looked at.
- Wiki `particles.md` "Splashes"; check WA-48.

## Tested
TESTED

## Nobody has seen
- Any of it on a screen; no milliseconds. Whether 16 + 14 drops a step are too many or too few.
- Real creatures: their legs count if their graph names them as carrying (`support`); a rat's or a guar's were not looked at.
- Somebody who stops far from the player goes to rest at once and no longer drips.

## Next
1. The owner's look, then `ab fx.wading.enabled false,true` with several people in the water.
2. WH-2 to WH-4 of the old row (`bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:164); WH-4 (wet band) and spray at the shore touch the shore's files.
3. The sample has no wading yet: it has water; its host would list its people's feet the same way.

## Lines to add
- CHANGELOG: Feet that wade splash, push water ahead and drip (`fx.wading.enabled`, off; scene `level-wade`).
- ROADMAP: WH-1 `[~]` built, headless, off; awaiting the owner's look (WA-48).
