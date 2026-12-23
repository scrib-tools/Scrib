# The optimization pass of this lane: what is next, read against the code (2026-12-23)

Order: `docs/briefs/lanes/PERF.md` on `claude/orders`. One slice, one commit, a test that counts.
Since batch 6 `FixedUpdate` and `Update` run on one thread: a system that does not run saves its whole cost, so run conditions come first.

- [x] **The sea's waves on demand** (`sf_water/src/query.rs`).
- [x] **`breathe` only for who is in the water** (`mw_environment_bevy/src/breath.rs`).
  - Today it looks up every person's sheet and record first (`Drowners::of`, a string compare per child), then asks the water.
    `tick_one` does nothing for a dry body without a `Breath`, so the lookup can come after it: same result.
  - Then the index: `swim` and `swim_bodies` note the bodies that touch water in a resource; `breathe` walks that list and the holders of
    a `Breath`, under one run condition (list empty and no holder: it does not run). `breath_tests.rs` adds the breath rule without
    the swim rule, so the resource is optional: without it, ask for everybody.
- [x] **`swim`, `swim_bodies`, `swift_swim`** (`mw_environment_bevy/src/swim.rs`).
  - `BodyEffects::running` and `::magnitude` walk a sheet per body and tick. Keep a set of the sheets with a running Water Walking or
    Swift Swim, renewed from `Changed<Effects>`; while it is empty nobody is looked up. A stale entry only costs the old lookup.
  - `swift_swim` is a second pass over the same bodies: its halves belong into `swim` and `swim_bodies` (before the flying check).
  - `swim` and `swim_bodies` cannot become one: `ControllerSystems::Drive` runs after `ActionSystems::Move` in the game
    (`mw_walkers_bevy/src/walkers.rs`), and the bodies must be done before `Move`.
- [x] **`water_fx::people`** asks the water for every body each tick and refills a map. Only somebody who falls now, or fell the tick
  before, can splash (`dry.fall > 0`): everybody else needs neither the query nor the map entry. Same result.
- [x] **`sf_effects_bevy`** (done as `PERF-EFFECTS.md` says, with `cast/words.rs`; two conditions dropped, they cost as much as the systems). As it was: `wear` compares every character's worn sources each tick (needed when `Effects`, `WornSources` or `WornStarted` changed;
  check `worn_ops` for time-dependent retries first). `run_casts` scans every `Casts` for the few that cast; `run_triggers` lists and sorts all carriers when any
  source has an `Every`. `run_casts`, `end_failed_holds`, `run_triggers` need one run condition: a clock runs, a message waits, a fact is
  pending, or a source has `Every`. The readers' cursors must not fall behind while the systems are off (messages live two updates).
  `publish_requests` and `publish` need one too: nothing pending.
- [x] **`mw_environment_bevy` `attach_corpses`** builds pontoon parameters each tick; `attach` and `attach_corpses` can wait for a wake or a ragdoll.
- [x] **`Update`** (done as `PERF-UPDATE.md` says; not done there: footsteps as required components, and `evaluate`/`update_map` less often, which changes the look). As it was: `sf_audio_bevy` (about 20 systems), `mw_saves_bevy` (`menu::*`, `death::*`: closed screens, one condition per set), `sf_weather_bevy` (`update_map`,
  `evaluate`, `lightning::draw_bolts`: nothing without a storm), `mw_audio_bevy`. Not read yet. Shares: `update.txt` on `claude/orders`.
