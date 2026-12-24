2026-12-25 01:50 (Asia/Bangkok), `main` 01880ee3e (unchanged for two reports). **Yes:** in four hours the level, the player's body, keys, items, seats, errands, swimming, breath, the dev panels and the loading screen left the game for the engine, as moves both games use. What is wrong now is the measure of the way home: every handoff says "merges clean" against a `main` that is six batches old.

## Lanes
- answers (level-host, menu-host): GO ON. The level row is done (fecb6cf80: the sample opens the game's `river-lab` unchanged). After the pause menu, finding 3 is yours first.
- items (hosts), tools (people-host), screens (swim-host), solid (dev-panel done, now switches): GO ON. Game Rust removed: dev-panel 7252 lines, people-host 5430, menu-host with hosts 1422, swim-host 1078. Finding 1 at the next slice.
- combat (arrows): **CHANGE**, finding 2. Today's slices put the general half into the game again (`mw_rpg_bevy/src/shot_body.rs`, new, 348 lines; cb75a8925). Next slice: the shot host into the engine, before surfaces of real walls (aab4cf234) and sounds whose file ships empty (d3f18514e).
- gaps (cloth), climb (weather), people (trees), touch (rain births), life (setup), menu (shore), playtest (sea): GO ON. Engine / game Rust added: cloth 8870 / 816, weather 3030 / 165, trees 4110 / 466, sea 823 / 36; cloth's rules are a file (e50a8c220).
- together: GO ON. No CI run of its own since 13:52 UTC, as asked.
- laptop batches: GO ON. 13 to 18 are green (250c1871c); 261 commits wait for one start in the game.

## Findings
1. **"Merges clean with main" measures against the wrong tree.** `main` stands at batch 12; `ci/batch18` (green, what version 1 will be) is 261 commits and 24,687 added lines ahead, 565 of them in `sf_sample`. A trial merge (`git merge-tree`) of each move branch against it: menu-host 14 conflicts, dev-panel 13 (two at the last report), hosts 12, level-host 11, sample 9, crafting 9, setup 6, swim-host 4. Their handoffs say "merges clean with main 01880ee3e": true, and of no use. Sixteen `claude/after-*` branches now hold about 37,000 added Rust lines; CI ran on none.
   *Cost:* the conflicts are found on the day version 1 is named, by nobody ("perhaps nobody goes on for a while", `AFTER-V1.md` 3), and every batch adds some. *Step:* for the coordination, one of two: `main` takes the green batches now, or `AFTER-V1.md` 8 names the newest green batch as the tree to merge and measure against. For the move lanes until then: run the trial merge against `origin/ci/batch18` as well and write its number into the handoff.
2. **Shooting is a general mechanism that lives in the game.** What takes a piece of ammunition, launches it, lands it, leaves it in a wall, a door or a body, caps the count and hands the look over is `bevyrrowind/crates/mw_rpg_bevy/src/shot.rs` (504 lines), `shot_stick.rs` (375), `shot_body.rs` (348), on `claude/after-arrows`. Its 13 tunables are `mw.combat.ranged.*` (`mw_combat/src/ranged.rs`: `stick.max`, `gravity_mult`, `stick.handoff_s`), against `CONTRIBUTING.md` ("never a parallel `mw.` copy"). The engine has the parts (`sf_combat/src/lodge.rs`, `sf_physics_bevy/src/rides.rs`), but no line of `sf_sample` names a shot: a second game writes the 1,200 lines again.
   *Cost:* each further slice (sounds, surfaces, spells in flight) is tied to the game's side and moves later with it. *Step:* the row below, before more arrows.
3. **Water, weather, trees and people of a level still need the game.** The sample opens the game's level and leaves out `actors`, `weather`, `water`, `sea`, `shore` (`sf_sample/src/foreign.rs`:44-58, on `claude/after-menu-host`); the wiring of drawn water is `mw_environment_bevy/src/water.rs` `add` :768. And the sample has no model file at all: its people are capsules and boxes (`sf_sample/src/view.rs`:109-119; `base/` holds 27 `.ron`, no mesh), so skeleton, clips and character parts are proven only on Morrowind's bodies.
   *Cost:* the sample's benchmark measures boxes; no look feature and no animation is shown or measured without the Morrowind program. *Step:* the two rows below; `sample-world` (terrain, streaming) stays as it is.

Still open, unchanged: 153 checks wait for the owner (`bevyrrowind/docs/visual-checks.md`:86), and today's branches add scenes and 13 new switches that are off. Good news: nothing the sixteen branches add under `superfargoth/crates` names Morrowind, its units or formats in logic; every CI run since the last report is green.

## Rows for `NEXT.md`
### shot-host
For lane `combat` first. From `direction.md`, finding 2. The host of a shot moves from `mw_rpg_bevy/src/shot*.rs` into the engine beside `sf_combat_bevy`: ammunition asked from the game by a hook, launch, landing, what stays in the world, on movers and in bodies, the cap, the hand-over of the look. Its tunables become `combat.ranged.*`; the game's values are overrides in its base mod. The game keeps what a shot is worth by its records, the chance to get one back, the quiver. Proof: a made-up thrower and target in the sample, its projectile a file. Moved, not rewritten.
### water-host
From finding 3. What makes a level's `water`, `sea` and `shore` words drawn and felt water (`mw_environment_bevy/src/water.rs` `add`, `pools`, `mark_camera`, `sync`) moves into the engine; the game hands in its optics, wind and bakes. Proof: the sample opens `water-lab` unchanged and its benchmark can name it. Then the same for `weather`. After `level-host`.
### sample-model
From finding 3. One made-up person in the sample that is a real model with a skeleton and two clips (stand, walk), brought as files through the engine's own import (`sf_anim/src/gltf_import.rs`), with a licence that allows it. No new animation feature: what is missing between the import and a walking body is the row's result, written down in `sample.md`.

## The last report (21:40)
1. No way home for the moves: **taken up** (`AFTER-V1.md` 8, e451c8375); its measure is finding 1 now.
2. Test levels open only in the game: **half closed** in four hours (level-host, row `sample-world`); the rest is finding 3.
3. Built, not seen: **open**, unchanged.
Lane lines: all three taken up (items, playtest 492c35a89, together).
