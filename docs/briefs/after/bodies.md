# Handoff: `bodies` (branch `claude/after-bodies-stumble`, from `claude/after`)

**For the owner:** scene `level-stumble-lab`, switch "People catch themselves with steps" on the panel (on there, off in the game). Five people are pushed
every 4 s, harder from left to right: gives way, steps, stumbles, falls and gets up. Page with three ways and two questions: `docs/reviews/sheet-stumble-2026-12-25.html`.
**Researched: partly.** Two sources opened (GTA V's balance fields, Overgrowth's script); every other host was blocked here. Spec: `superfargoth/docs/specs/stumble.md`.

## Built (`bodies-stumble`, slice 1)
- Rule `sf_controller/src/balance.rs`: from the push, the height and the slope: stands, steps, falls. The limit of a fall follows from the step, it is no number of its own.
- Host `sf_physics_bevy/src/stumble.rs`: `Shove` in, `LostBalance` out, for every `Mover`.
- Game `mw_walkers_bevy/src/physics.rs` `knockdown`: asks the rule first; what the feet take reaches neither Delirium nor the ragdoll; who runs out of steps goes down as before.
- Tests green on the merge with `claude/after` (30d102d0d): `sf_physics_bevy` whole (70), `mw_walkers_bevy` `physics::` (24), `sf_controller` `balance::` (3),
  `mw_exterior_bevy` `level::tests::` (9, the level file parses); clippy of the four crates; the censuses, catalog, wiki check.
  The later merge was only compiled. Not run: the rest of `mw_walkers_bevy`, `mw_devtools_bevy`'s tests, `cargo deny`, hakari (no manifest changed).
- Nobody has seen it. The scene was never opened, not even by an agent. No cost measured. CI never ran.
- MERGED into `claude/after`: `claude/after-bodies-stumble`.

## Not in it
- **Fighters and the player** (`ActionBody`): untouched, combat's reactions rule there (lane `combat`). The player waits for the page's second question.
- Arrows push with their real momentum (about 2 N s): that moves nobody's feet. A shot that staggers needs a push authored per weapon, as `mw_combat::push` does.
- A steep slope alone starts no stumble; it only makes a push worse.
- The steps shown are the gait's own clips at the body's speed. If they look like walking: a stumble clip, or foot placement from `Balance`'s step points.

## Next
1. `bodies-stumble`, slice 2: the owner's answer as tunable values; a walker that runs into somebody sends a `Shove`.
2. `bodies-knockdown`: the engine has the parts (`sf_ragdoll` `react.rs` `rest_time`, `settle_timeout`; `sf_physics_bevy/src/ragdoll.rs` `get_up`). Missing: a least time
   down (Overgrowth: 1 s), and one get-up clip per side: today `RagdollMode::Knockdown::get_up` is a single clip.
3. `bodies-crowd`: brushing past: ORCA is `sf_controller/src/avoid.rs`, blocking `sf_physics_bevy/src/body_block.rs`; `Shove` is the way in.
4. `hit-host`: `hit-host-draft.md` in this folder, not started.

## For the laptop
- `bevyrrowind scene level-stumble-lab`: do the feet step or slide sideways and backward? Does the right one get up?

## Lines for others
- CHANGELOG: "2026-12-25: pushed people catch themselves with steps or fall (off, `body.stumble.enabled`; scene `level-stumble-lab`)."
- ROADMAP 3.2: stumble step built, off; D5's hit-specific reactions still open.
