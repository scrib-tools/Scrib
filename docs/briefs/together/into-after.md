# `claude/together` against `claude/after` (lane together, 25 December, 11:50 UTC)

**Everything of this branch is in `claude/after`** (af3672bf7, pushed 11:45 UTC). Nothing is left to take.

## Last run of 25 December (14:00 to 14:50 UTC)
`claude/together` holds `claude/after` a4edcdfbe and the two repairs below; the five source checks are green on 009f85dfc (only documents came after). No new code from this lane.
- **Still to take, two repairs of tests, both named by `ci/after24` test (2) and both missing in `claude/after` a4edcdfbe and `ci/after26`:** `git cherry-pick d195e412f 48c2fc9a5`. This run was not allowed to push to `claude/after`.
  - d195e412f: `level::foot_steps_tests::the_panel_has_the_switch_and_its_sliders_and_no_key`, the list lacks `fit`. Red every time without it; green with it on Linux at 13:14 UTC.
  - 48c2fc9a5: `level::human::tests::every_slider_reaches_the_person_who_is_shown` compared two people in a query's order, which is not fixed, so it fails now and then. **Not compiled yet**, the build was still running when this was written.
- `ci/after24`: test (0) red by `mw_script` `binding_matches_the_dispatch_for_every_function` (the test's host did not answer `Position`); already repaired in `claude/after`. On Linux all of `mw_script` is
  green with this lane's own version of that repair, which is not kept. test (1) green. test (2) red by four tests of `mw_exterior_bevy`: the two above, and two of `come_back_tests` (`sf/wildlife`), which
  18f999aac in `claude/after` says it repairs (not run here).
- `main` dace80b05 is red twice, and the same tree was green as `ci/b20e`: test (0) the open games' ports (BG-598, repaired on `ci/after27`), test (1) a crash of the program `start_page` in `sf_ui_screens`
  (BG-452, third time; new: it starts no renderer).
- clippy of `sf_audio` and `mw_script`: green.

## For the last cut (13:30 UTC): one test will be red, its repair is here
**`mw_exterior_bevy` `level::foot_steps_tests::the_panel_has_the_switch_and_its_sliders_and_no_key` fails in `ci/after23` and `ci/after24`** (and on `claude/after` 27cc46e02): the panel got the slider `fit`, the test's
list did not. Repair, one word in one test: **d195e412f** on `claude/together` (`git cherry-pick d195e412f`). With it all 12 tests of that level and of the walking people are green on Linux, the animation files fetched
from Git LFS. `main` does not have the fault.
- The other reds of `ci/after17` and `ci/after21` (theme sizes, golden frames, coming back, quick keys, the spellmaker's room, walking people) are green on Linux on `claude/after` at 12:57 UTC or later.
- 13:22 UTC, c7d461999: clippy of the workspace stopped at `sf_audio` `cue_records.rs`:48; repaired by its lane in 29bb2f2a2, and not in the cut.
- 13:26 UTC, `claude/after` 27cc46e02 with the repair above: clippy of the workspace, all targets, green. **Not run by this lane:** Windows, the other crates' tests, the `dev` clippy, `deny`, `hakari`, the game.

## Evening run (12:00 to 12:55 UTC)
**`claude/after` at d56c190cd: clippy of the workspace, all targets, green (12:50 UTC), all five gates too.** Tests on Linux: `mw_rpg_bevy` 862 and `sf_sample` 195 green at 84712c95c; the 50 theme tests of
`mw_boot_bevy` green at bf9f39c36.

**Fifteen open branches merged together in a local trial (12:55 UTC): the lanes do not break each other.** What is red belongs to one lane each; **repair it before you merge**:
- `sun-glare`: `sf_sky_bevy` `night.rs`:143 has 8 arguments (put `weather` and `glow` in one tuple); `sun_glare.rs`:79 `share(self, ..)`, not `&self`; `sun_glare_tests.rs`:96 compares floats with `==`.
- `step-sounds`: `sf_audio` `cue_records.rs`:48 `names` too like `named` (call it `absent`); `mw_rpg_bevy` `shot_sound_tests.rs`:6 `FlightSound` is not used.
- `ship-aboard`, **tests do not compile**: `"true".into()` has no type in `sf_ship_bevy` `tests_crew.rs`:182 and `sf_sample` `tests/it/ship.rs`:168 (pass `"true"`).
- `water-below`, **tests do not compile**: `mw_exterior_bevy` `level/source_sea_tests.rs`:93 `kit.["WA-50", ..]` (drop `kit.`); `sf_water_fx_bevy` `below.rs`:96 `under` always returns `Some`.
- `net-spike`: `sf_ui_screens` `tests_name_tags.rs`:39 a cast, 89 and 99 floats compared with `==`.
With these lines mended in the trial (local only, not pushed), clippy of the whole workspace, all targets, is green for all fifteen together (12:57 UTC). Lint only: their tests were not run.

Conflicts, both lines stay: `sample-guide` in `sf_sample` `tests/it/main.rs` (`mod callouts;` and `mod changes;`), `water-below` in `CHANGELOG.md`.
Clean together: `call-outs`, `human-points`, `law-table`, `magic-words`, `minds`, `moves-start-stop`, `sea`, `world`, `world-life`.

## Repaired, for tonight's cut
Red in `ci/after15` and `ci/b20c`:
- `sf_sample` `dev::the_list_has_every_tunable_of_a_run`: the sample's list lacked the knockdown, the shape memory and, new since those runs, typing with a pad.
  983c97b14 (another lane, the same minutes) named the first two, but with it **the sample no longer compiled when built alone** (`cargo run -p sf_sample`): the knockdown's module
  needs the feature `ragdoll`, which only a build together with the game switches on. Now `sf_physics_bevy::KNOCKDOWN_TUNABLES` is always there, empty without ragdolls.
- `mw_boot_bevy` `a_frame_set_may_draw_the_strip`: Windows' path separators. The other lane's repair is kept. Only a Windows run proves it.

A cut from before af3672bf7 lacks this.

## Checked on Linux
- On af3672bf7: clippy of the workspace, all targets, warnings as errors; `sf_sample` `dev::` and `menu::` (19); design, catalog, tunables, content and wiki checks. 0 failed.
- On f4319eb7b (10:31 UTC): all of `mw_boot_bevy` (97), `mw_rpg_bevy` (844), `sf_ui_screens` (485). `golden_windows_on_the_smallest` is green there: repaired by 2cda3d6b6.
- **Not run:** Windows, the other crates' tests, the `dev` clippy, `deny`, `hakari`, the game.

## Not in `claude/after` at 11:49 UTC
Conflicts, for their lanes:
- `after-call-outs` with gossip aloud (`after-minds`): in `mw_rpg_bevy` `dialogue/exchanges.rs`, `sf_sample` `save.rs` and `talk.rs`, `sf_ui_screens` `talk_host.rs`. Both sides stay: `BarkSettings` beside
  `ExchangeSettings`; loading a save calls `chat::hush` and `shouts::reset`. To decide: `exchanges.rs` has two ways to say who hears.
- `after-bodies-crowd`: the same list repair a third time. Take `claude/after`'s.
- `after-moss`: not looked at.

No conflict, work still outside: `broken-files`, `hands`, `human-dress`, `magic-words`, `net-spike`, `night-camp`, `pad-all`, `quest-commands`, `ranged-cover`, `ride-seat`, `step-sounds`, `weather`, `world-reacts`.
Their last commits call `quest-commands`, `ranged-cover` and `step-sounds` not compiled yet, `hands` still testing.

At 11:07 UTC every branch then open except `call-outs` and `human-looks` compiled together in one tree, all gates green, on the build machine only.
