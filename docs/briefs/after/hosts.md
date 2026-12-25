# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built, each used by the game and the sample (`superfargoth/crates/sf_player_bevy` unless named)
1. Keys to controls (7bd9060ff). 2. The game under a screen, `src/pause.rs` (1dc3ddc85). 3. The body and its view, `src/body.rs` (5056ebc1e). 4. The keys that use things, `src/interact.rs` (fb950f372).
5. Putting things down, `src/drop.rs` (5fb5e5ef2). 6. A game's own keys, opening the options: `sf_ui_bevy::GameKeys`, `sf_ui_screens/src/open_options.rs` (ca7ed9c6f; it cures a key fault that version 1
still has; pull request 25).
7. **Conversations** (523bdf52f, d27735528): `sf_ui_screens/src/talk_host.rs`: the window's life, its end told once (`TalkClosed`), the `dialogue.*` settings; `sf_rpg_ui` `option_rows`, `DialogueOutput::heard`,
   `DialogueMemory::fire_all`. Game: nothing should differ. Sample: obeys `dialogue.options.max`, `dialogue.recency_window_s`, `dialogue.memory.*`.

**`main` 238dcb31e (batch 18) is merged** (cfaf16ead), all 15 conflicts cleared: the console's click on a level's own object (`BodyVisual`) hangs on what `LevelHost::place` returns, a dulled piece laid down
keeps its meters through the engine's `put_down`, "I am stuck" stands beside the engine's way into the options.
**Tests passed on it (Linux):** `sf_sample` 124 (2 ignored), `mw_rpg_bevy` 767, `sf_ui_screens` 354, `mw_saves_bevy` 103, `sf_player_bevy` 13, `sf_level_bevy` 7, `mw_exterior_bevy` `level::` 273 and `pause_menu::` 20,
`mw_devtools_bevy` `catalog` 8; tunables, catalog and content censuses, wiki refs. Clippy was still running when this was written. **Not run:** the rest of `mw_exterior_bevy`, `mw_crime_bevy`, the app, `cargo hakari`, `cargo deny`
(not installed here; manifests of `sf_player_bevy` and `sf_ui_screens` changed, no new outside dependency).

**To try it:** `cargo run -p sf_sample`: walk, look, jump, swing; Esc and I stop the game; Q bolts the closed door, E unbolts it, hold E for the list. Ann: E talks, choose, Esc ends, E talks again. In the game
the same, with the console and F11; talk to people, leave by goodbye, by Esc and by walking away; give quick save F6 in the options (nothing is saved while choosing).

## Next: 8, the combat host (`superfargoth/docs/specs/sample.md`, "What the engine lacks", 12). Read, not begun
- **Tunables first: drafted, never compiled,** in `hosts-8-draft.md` beside this file: `sf_combat_bevy/src/tuning.rs` and its test. Then: `tuning::add(app)` in the four plugins that own a tuned resource
  (`SfCombatPlugin`, `SfLockOnPlugin`, `NpcFightPlugin`, `CombatSettingsPlugin`); take the same parts out of the game's `read_tunables` (`mw_player_bevy/src/combat.rs`) and `tune` out of `sf_sample/src/foes.rs`.
  `claude/ui` adds `BlowSounds`, `EnemyBarsTuning` and `CombatDifficulty::assist` to that same function: one more `store.tune(...)` each. Best begun once the pass is merged in here.
- **Then the sheets:** moveset sheets into `ActionRules` and `CombatData`, tactics into `TacticsBook` (game: `combat.rs` `add`, `load_npc_tactics`; sample: `fight.rs` `Fights::read`). The sample refuses a bad file, the
  game warns and goes on: keep both.
- **Leave:** `Fighter` from numbers (one struct literal each), `fit_blades` (one user until the sample has models).
- Then of 9: taking an item, and what is kept with a piece that lies there. 13 to 15 are the row `fight-host`, 25's rest waits for 29.

## Merging
- Holds `main` 238dcb31e. From 16:00 on the 25th: merge `main` with the interface pass in it (before that `claude/ui`), no new slice (`AFTER-V1.md` 3).
- `claude/ui` against this merge (25th, 08:30 Bangkok): 9 files, 21 before it: `Cargo.lock`, `mw_exterior_bevy` `pause_menu.rs`, `mw_player_bevy` `Cargo.toml`, `mw_rpg_bevy` `dialogue/barks.rs`,
  `docs/ledger/ui.md`, `sf_level_bevy` `Cargo.toml` `lib.rs`, `sf_ui` `registry.rs`, `tunables-baseline.json`.
- `claude/after-swim-host`: 4 and `claude/after-arrows`: `level.rs`, both measured before this merge.

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, reads the use keys and the list of verbs, finds where a
  thing is put down, opens the options and the keys, and holds a conversation's window; the game and the sample share it. A key chosen in the options no longer saves or loads at once.
