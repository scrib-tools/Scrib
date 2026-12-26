# Handoff: `bodies` (branches `claude/after-bodies-stumble`, `claude/after-bodies-knockdown`, `claude/after-bodies-crowd`, from `claude/after`)

**For the owner, to try:**
1. Scene `level-stumble-lab`, switch "People catch themselves with steps", slider "People with full body physics at once" (0: the computed steps, for comparing): five people pushed harder from left to right step, stumble, or fall. Page: `docs/reviews/sheet-stumble-2026-12-25.html`.
2. Scene `level-knockdown-lab`, switch "People get up at once, from the side they lie on": people knocked down from four sides, and harder from left to right; two animals behind.
   Page with three ways and two questions: `docs/reviews/sheet-knockdown-2026-12-25.html`.
3. Scene `level-brush-lab`, switch "People give way when touched": people walk, run and sprint into others, one goes through a crowd. Do it yourself too.
   Page with three ways and three questions: `docs/reviews/sheet-brush-2026-12-25.html`.
All are on in their scene, off in the game. The owner chose from the pages; nobody has seen a scene. No cost measured. CI never ran.

**Not in `claude/after`** (its last cut was made at 20:12 on the 25th): the push on the player and the angry word below. They are on `claude/after-bodies-crowd` only, compiling, off in the game;
whoever opens `claude/after` again merges that branch. Tests green there, before its last merge of `claude/after` (13:38 UTC): `sf_controller` `brush`, `balance` (7), `sf_physics_bevy` `brush::`, `stumble::`,
`ragdoll::`, `controller`, `body_block` (23), `mw_walkers_bevy` `brushed::`, `catch::`, `physics::`, `performer` (33); after it `mw_exterior_bevy` `level::tests::` (9), the brush tests of both crates once more on the last code, clippy of `sf_controller`, `sf_ai_bevy`, `sf_physics_bevy`, `mw_walkers_bevy`; game and sample compile (`check`).
Not run: the tests of `sf_ai_bevy` (a constant and a re-export are new there), CI. Nobody has seen or heard it.

**Researched:** stumble partly (two sources), knockdown (three code sources; other hosts were blocked). brush (three code sources; talks and papers blocked). Specs: `superfargoth/docs/specs/{stumble,knockdown,brush}.md`.

## The owner's answers (25th, 18:55; `OWNER-1800.md` 25, 34, 41)
- **Stumble A, through Delirium: built, off.** `mw_walkers_bevy/src/catch.rs` offers a push that costs a step to the physics layer (`TakeoverKind::Stumble`), at most
  `body.stumble.active_max` (4) at once; the computed steps are the fallback (limit, animals, beast races, a build without `delirium`). Only Delirium's balance decides
  whether such a body falls (`HitRules::STUMBLE`).
- **Knockdown B, quick: built, off.** No time down by the blow: the defaults of `body.down.*`. Delirium still needs a body to lie still for a moment first.
- **Brush A: built, off.** The player is pushed a little (`body.brush.steered`, 0.6 of the push as speed: a run into them at 4 m/s gives about 0.8 m/s, a guess; not in the air, not in
  the middle of a move; fighters the same). Whom the player runs into with 90 N s or more (`body.brush.word_ns`; a walk is 40, a sprint 180) says Morrowind's voice line for being hit
  (`mw_walkers_bevy/src/brushed.rs` `complain`), no offence. Both have sliders in the brush lab.
- **Not built:** (1) the player stumbles from a real blow: his reactions are combat's (`mw_player_bevy/src/takeover.rs` sends only knockdowns to Delirium; `physics.rs`
  `knockdown` skips `ActionBody`). (2) Rolling away while down: today a roll comes out of the get-up only (`base/combat/movesets/sword_1h.ron:246`, `roll_out: 0.5`), not while
  the body lies; the physics layer would have to hand the body back early. Both with lane `combat`.
- Tests green: `mw_walkers_bevy` `catch::` (3) and `physics::` (24), `sf_physics_bevy` `stumble::`, `brush::`, `ragdoll::` (18), `mw_exterior_bevy` `level::tests::` and `level::kit` (11); clippy
  of the first two, `sf_controller` and `mw_delirium_bevy`; game and sample compile. **The layer in the tests is made up:** no test and nobody has seen Delirium itself take these
  steps, that needs the game's data (laptop). No cost measured, CI never ran.
- `cargo test -p sf_physics_bevy` alone leaves its `controller` and `ragdoll` tests out (36 instead of 82): name `mw_walkers_bevy` beside it.

## `bodies-knockdown`
- Rule `sf_ragdoll/src/rise.rs`: seconds down from the blow, different per person; the way up whose first pose lies most like the body.
- `sf_anim_graph/src/exits.rs`: reads the ways up out of the graph file. One more way needs: a state in the graph and its clip.
- `sf_physics_bevy` `ragdoll.rs`, `knockdown.rs`: the engine's own ragdoll uses both; switch `body.down.enabled`.
- Game: `mw_walkers_bevy` `knockdown` hands over the graph's ways instead of one named clip; `mw_delirium_bevy` `start` takes the time down for walkers.
  People already chose their way up in Delirium, so there the switch changes only the time; the choice by side is new for the engine's ragdoll.
- Tests green before the merge: `sf_ragdoll` `rise::` (4), `sf_anim_graph` `exits::` (1), `sf_physics_bevy` `ragdoll::` and `stumble::` (13), `mw_walkers_bevy` `physics::` (24);
  clippy of these, `mw_delirium_bevy` and `mw_devtools_bevy`; wiki and census checks. All tests of `mw_delirium_bevy`, `sf_physics_bevy` and `sf_controller` ran green
  on the evening of the 25th (3cc521e41). Not run: the rest of
  `mw_walkers_bevy` (the script refuses the whole), `cargo deny`, hakari (no manifest changed).

- After the merge: the whole game compiles (`check -p bevyrrowind`), the level files parse (`mw_exterior_bevy` `level::tests::`, 9).
- MERGED into `claude/after`: `claude/after-bodies-stumble`, `claude/after-bodies-knockdown` (b41fa18c7), `claude/after-bodies-crowd`.

## `bodies-crowd`
- Rule `sf_controller/src/brush.rs`; host `sf_physics_bevy/src/brush.rs` (`Brushed`, `Rooted`, sends `Shove`); switch `body.brush.enabled`.
- `sf_people_bevy` `slot_use.rs` `ask_slots` marks a body a slot has as `Rooted`. Stumble's other pushes (a thrown thing) don't ask for it yet.
- Game: `mw_walkers_bevy/src/brushed.rs` turns the trunk. No damage, no crime.
- Tests green: `sf_controller` `brush::` (4), `sf_physics_bevy` `brush::` and `stumble::` (8), `sf_people_bevy` (23), `mw_walkers_bevy` `physics::` and `performer` (29),
  `mw_devtools_bevy` (70), `mw_exterior_bevy` `level::tests::` (9); clippy of these but the last; game and sample compile. Not run: the rest of `mw_walkers_bevy`
  and `mw_exterior_bevy` (the script refuses the whole). No test plays the lab or the trunk's half (`brushed.rs`).

## Not in it
- **Turning the shoulder** to slip through a narrow gap (page, option C), and rubbing along in a glancing touch.
- **Fighters and the player:** combat's own knockdown and get-up; its numbers are lane `combat`'s.
- Knocked out until something ends it (OpenMW: fatigue under zero): the engine can hold a body down (`Sensed::can_get_up`), nobody asks for it.
- Animals have one way up or none in their graph; without one they rise from a made-up lying pose, as before.

## Next
1. The two points "Not built" above. 2. `level-hosts-home` (`direction.md`, 17:50) comes before any new feature; for this lane see below. Then `hit-host`: `hit-host-draft.md` in this folder, not started (a move of code: the direction of 17:50 allows none on the evening of the 25th). 3. Cost of `meet` with a full town, before it goes on in the game.

## Test scene hosts that should move into the engine
- `bevyrrowind/crates/mw_exterior_bevy/src/level/body_parts.rs` (74 lines): names no `mw_*` crate. It needs only `super::LampTurn` (the lamps' turn)
  and `crate::exterior::WorldSetup` (an ordering set) from the game crate; with these two in `sf_level_bevy` it can move beside `sf_skin_bevy`.
- The three scenes of this lane have no host of their own: they are level files. Their people come from the level's `actors`, Morrowind's records.

## For the laptop
- `bevyrrowind scene level-stumble-lab`, slider at 4 and at 0: does Delirium step for the middle three (log `stumble: ... by the physics layer`, debug level), do they come back
  to standing, and what do four at once cost (`delirium` step time)? Do the feet step or slide sideways and backward? Does the right one get up?
- `bevyrrowind scene level-knockdown-lab`: does everybody in the front row fall at 250 N s, and is one of them flipped over on the way up? Do the two guars fall and rise?

- `bevyrrowind scene level-brush-lab`: sprint into somebody: do they say something, and is it angry enough (Morrowind has no line for being bumped)? Do the standing people go back to their places after a push? Does the sprinter's victim fall and get up? Is the crowd calm?

## Lines for others
- CHANGELOG: "2026-12-25: people who touch give way with the shoulder, a step or a fall (off, `body.brush.enabled`; scene `level-brush-lab`)."
- CHANGELOG: "2026-12-25: pushed people catch themselves with steps or fall (off, `body.stumble.enabled`; scene `level-stumble-lab`)."
- CHANGELOG: "2026-12-25: a harder blow keeps a body down longer, and it gets up from the side it lies on (off, `body.down.enabled`; scene `level-knockdown-lab`)."
- ROADMAP 3.2: stumble step and time down built, off; D5's hit-specific reactions still open.
- A new tunable of an engine crate the sample links also needs its row in `superfargoth/crates/sf_sample/src/dev.rs` `TUNABLES`; no census says so, only the
  sample's test `the_list_has_every_tunable_of_a_run` (`body.down.*` was missing there, red in ci/after15 and ci/b20c; repaired in `claude/after` by another lane).
