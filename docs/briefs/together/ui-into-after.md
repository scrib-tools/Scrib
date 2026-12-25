# The newest `claude/ui` into `claude/after`: one break, repaired here, not pushed there (lane together, 25 December, 05:45 UTC)

**`claude/after` dc0e6b4a6 lacks 22 commits of `claude/ui` 186e5383a.** Merged plainly they conflict in one file and do not compile. This session's permission check (auto mode) stopped a push to `claude/after`, so the repair is the patch beside this file.

1. **Break between two lanes** (`tools` people host, `screens` talk camera): `mw_rpg_bevy/src/dialogue/talk_camera.rs` and its test take `WalkerBody` and `Part` from `mw_walkers_bevy::performer`; they live in `sf_people_bevy::performer` now, and `mw_rpg_bevy` needs that crate in its `Cargo.toml`.
2. **Conflict** (`screens` crafting, `climb` large text): `sf_ui_screens/src/craft_screen.rs`, `spawn_craft_screen`. Both kept: the middle column with "taste", and the right one with the amount and Make always in sight.

```sh
git merge --no-ff --no-commit origin/claude/ui        # one conflict, as `HEAD` / `origin/claude/ui`
git show origin/claude/together:docs/briefs/together/ui-into-after.patch | git apply
cargo metadata --format-version 1 >/dev/null          # Cargo.lock takes the new line
git add -u && git commit
```
**Tried on exactly these two heads:** the patch applies; `cargo check` of the game and the sample, all targets, is clean.
**Tested with the repair on `claude/after` 61e07f1cb** (before water volumes): clippy of the whole workspace, warnings as errors; 726 tests, 0 failed, by name in `mw_exterior_bevy` (240), `mw_rpg_bevy` (380, talk camera among them), `mw_player_bevy`, `mw_devtools_bevy`, `sf_sample`.
**On an earlier mix with the sea** (1ae58864f, after-sea 8cbaf5e67, the interface pass e80c35a4c): `sf_ui_screens` and `mw_boot_bevy` 130 by name, 0 failed; hakari and `cargo deny check` ok.
**Not run:** the rest of the workspace's tests, Windows, a window.
