# Old branches (row `old-branches`, lane `tools`, branch `claude/after-old-branches`)

**State, 25 December:** (2) is done, (1) is read and planned, no code yet.

## (2) `parked/depth-only-skip-material`: was in already
All of it stands in `claude/after`: the patch in `superfargoth/vendor/bevy_pbr/src/material.rs`, the tunable, its test in `sf_world_bevy/src/matclass.rs`.
Since then `render.depth_only.skip_material` is **on** by default, not off as the row says: the source at the tunable names the owner's play session of
2026-11-17 (`mw_environment_bevy/src/quality_tunables.rs`). Left on. The branch is merged here with `-s ours`: history only, no file changed.

## (1) `wt/loco-regen`: what to take (own commits after d167125bb; the clone is shallow: `git fetch --shallow-since=2026-11-01 origin wt/loco-regen`)
- `e490df1de` foot contacts: the contact half came in alone with `wt/pivots` and was repaired after (ledger `animation.md`, 2026-12-07 and -08): keep ours in
  `foot_lock.rs`, `steps.rs`, `retarget.rs`. **Missing here:** `sf_anim/src/symmetric.rs` with its tests, `ClipRules::symmetric` and its call in `cook.rs`.
- `91abb1a22` the loops: three `loco3` files with their sha256 in `sources.ron`, slot words `symmetric`, `foot_lock_rule` in `mw_graphs/src/sources.rs`.
  The branch made the new ones `loco.<gait>.cycle` and the old ones `loco.before.*`. The row wants the reverse: old names and clips stay as they are, the new
  ones become `loco.new.<gait>.cycle` (rules copied from the branch), so nothing changes with the switch off.
- `d6c0c632f` the lab: `level/gait_lab.rs` puts the other set into the player's graph as one style class (`with_before`) and switches by `set_style`. That
  mechanism fits the live switch `anim.gait.new_loops`: turn `BEFORE` round to `new`, read the tunable instead of the lab's own flag, move it out of
  the level so that the game obeys it too, the pace choice stays in the lab.
- Its levels, kit and scene lay in `bevyrrowind/levels`, now `bevyrrowind/base/levels`; no `BUILT_IN` lists any more. Keys Alt+5 and Alt+6: leave them out (panel only).
- `3f9a852fe`, `66abed95b`: tests only (`tests_facing.rs`, `mirror_real_install.rs`), take them.
- The new switch and level must name a spec (`tools/design-census.mjs`, `design-gate.md`), or `spec: none (<reason>)`: it is parked work coming home.
- On the laptop, afterwards: `bevyrrowind bake` cooks the loops from the `scrib-motiongen` library (`generated/loco3/`, made by `loco-batch3.toml`); without
  those files the slots drop and the switch does nothing.
- BG-244 (mirrored clips misplace unpaired joints) is confirmed and still not repaired.

Nothing was compiled or tested on this branch.
