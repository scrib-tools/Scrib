# Lane `claude/lane-solid`

**First, since 2026-12-23, 15:45: the hard optimization pass.** Read `docs/briefs/lanes/PERF.md` on `claude/orders`. Your part: `mw_exterior_bevy` (31 systems in `Update`), `mw_actors_bevy` (`actor_fx::bind`), `mw_assets` (`particles::simulate_particles`, `upload_particles`: only what is near and seen), `sf_character_bevy`, `sf_death_bevy`. `sf_interaction_bevy` (50 systems in the fixed step) only in agreement with lane `touch`, which changes it now for the crates: after its next READY.
This is not done, so "lane DONE" does not end the lane. The rows below wait until it is.

Your order: `docs/briefs/lane-solid/ORDER.md` on the branch `claude/lane-solid`. If that file is gone, the lane is done: end at once.
