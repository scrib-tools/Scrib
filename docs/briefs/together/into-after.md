# `claude/together` against `claude/after` (lane together, 25 December, 11:50 UTC)

**Everything of this branch is in `claude/after`** (af3672bf7, pushed 11:45 UTC). Nothing is left to take.

## Evening run (from 12:00 UTC): what will meet
Every pair of the 19 open `after-*` branches was merged on paper at 12:03 UTC. Only two things clash:
- **`after-world` (races) with `after-weather` (faces)**: `level/human.rs`, `sf_human_bevy` `library.rs`, `sf_level` `human.rs` and `tests.rs`, `test-levels.md`. Both sides stay, nothing to decide:
  a person has `race`, `person` **and** `head`; in `level/human.rs` build `shape` from the found face first (what the file asks for itself wins), then `Human { .., shape: HumanShape(shape), member }`;
  in `sf_level` two `else if`, one for each empty name; the test's second person has all three words, its first `head: None, race: None, person: 0`, and both bad lines stay.
- `after-moss` with everybody: `CHANGELOG.md` only, both lines stay.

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
