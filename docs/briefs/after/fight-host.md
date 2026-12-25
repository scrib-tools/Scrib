# Fight host: the dead, the attacker, the death screen move into the engine

Row `fight-host` of `NEXT.md`, lane `gaps`. Branch `claude/after-fight-host` (from `main`, with `claude/after-hosts` in it), also in `claude/after`. CI never ran. Nobody has seen either game run with it.

**For the owner, what is new to look at from this lane in `claude/after`:**
- Cloth: scene `level-cloth-lab`, switch `cloth.enabled` (on there): flags and banners move in the wind and swing when something goes through them; light shines through.
- Lamps by day: scenes `level-shadow-lab-lamp-day` and `level-lamp-porch`, Tab switches: strong lamps in full sun lose only the shadows one cannot see; under a roof they keep them.
- This row changes nothing one should see. Worth a try: kill somebody, walk over the body, search it; die, load from the death screen.

## Built, both games use each (`superfargoth/docs/specs/sample.md`, "What the engine lacks", 13 to 15)
1. d4c2ce8c0 **The dead, and who falls out of the world:** `sf_physics_bevy/src/fallen.rs` (`lie_down`, `CorpseShape`, `report_fallen`). What follows is each game's.
2. 1a4e8f3c2 **The attacker:** `sf_ai_bevy/src/damage.rs` `add_hits`, `on_sight.rs` (`AiFightsOnSight`). Who would fight is each game's. Going home stays in the sample: the game's walkers do it on the navmesh.
3. d3b898de2 **The death screen's life:** `sf_death_bevy/src/screen.rs` (`DeathWindow::keep`, `load_chosen`). The sample's creature reset stays: the game never needs one.

## Differences in the game
- A dead fighter's capsule goes; before, it stayed invisible where he died (read in the code, not seen).
- Whoever would attack anyway and is struck unaware counts as hostile already, so that blow is no assault. Before, it hung on an order nobody had fixed.
- One struck by another fighter looks at his feet, not at the point hit.

## Ran on the branch, before the merge into `claude/after`
`mw_player_bevy` whole (321, after 1 and 2), `sf_ai_bevy` (248), `mw_crime_bevy` (75), `mw_saves_bevy` (103), `sf_death_bevy` (12), named tests of `sf_physics_bevy`, `mw_walkers_bevy`, `mw_rpg_bevy`;
`mw_exterior_bevy` `long_life`, `pause_menu`, `death` (30); clippy of the touched crates; the censuses.
**Red:** `sf_sample` `playtest::the_job_is_done_with_a_death_by_rule` (4 of 6 runs) and, once, `the_job_is_played_from_the_main_menu_to_the_medal_twice_the_same`: two runs part by one tick where the main
menu closes. `hosts.md` names the same fault before this row; it was not run here without the row.
Not run: `cargo hakari` (`sf_death_bevy` has new dependencies: `sf_ui_bevy`, `sf_ui_screens`), `cargo deny`, the app.

## On the merge in `claude/after`
cb6ad2d88 holds cloth, lamps and this row. Clippy of the whole workspace with tests clean; the censuses, the tunables catalog and the wiki check green. Green tests: `mw_exterior_bevy` `level::`, `long_life`,
`pause_menu`, `death` (317); `mw_player_bevy` whole (321), `sf_sample` whole (147, the two unsteady ones passed this time), `mw_fx_bevy`, `sf_level`, `sf_level_bevy`, `sf_cloth_bevy`, `sf_cloth_push_bevy`,
`sf_cloth_world_bevy`, `sf_lamp_place_bevy` whole. Not run on the merge: `sf_sky_bevy`, `sf_ai_bevy`, `mw_saves_bevy`, `mw_walkers_bevy`, the ignored tests that draw, `cargo deny`, `cargo hakari`.
Cleared by hand: the cloth's conflicts were lines added at the same place, all kept; `sf_level_bevy::place::collision` is public for a test; the sample names cloth, wind, shelters and movers of a level as things it lacks.

## Next
The row is built. Next for the lane: a free row of `NEXT.md`.
CHANGELOG: "The dead, blows that are felt, hostility on sight and the death screen's life are the engine's; the game and the sample share them."
