# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built, each used by the game and the sample (`superfargoth/crates/sf_player_bevy` unless named)
1. Keys to controls (7bd9060ff). 2. The game under a screen, `src/pause.rs` (1dc3ddc85). 3. The body and its view, `src/body.rs` (5056ebc1e). 4. The keys that use things, `src/interact.rs` (fb950f372).
5. Putting things down, `src/drop.rs` (5fb5e5ef2). 6. A game's own keys, opening the options: `sf_ui_bevy::GameKeys`, `sf_ui_screens/src/open_options.rs` (ca7ed9c6f; it cures a key fault that version 1
still has; pull request 25).
7. **Conversations** (523bdf52f, d27735528): `sf_ui_screens/src/talk_host.rs`: the window's life, its end told once (`TalkClosed`), the `dialogue.*` settings; `sf_rpg_ui` `option_rows`, `DialogueOutput::heard`,
   `DialogueMemory::fire_all`. Game: nothing should differ. Sample: obeys `dialogue.options.max`, `dialogue.recency_window_s`, `dialogue.memory.*`.

**Tests passed (Linux), slice 7:** `mw_rpg_bevy` 737, `sf_rpg` 216, `sf_rpg_ui` 60, `sf_ui_screens` 348, `sf_sample` 116 (2 ignored), `mw_saves_bevy` 90, `mw_devtools_bevy` 8 by the name `catalog`; clippy clean on
the first five; both censuses, wiki refs. **Not run:** `mw_exterior_bevy`, `mw_crime_bevy` and the app since slice 6; `cargo hakari`, `cargo deny` on this whole branch (not installed here; manifests of
`sf_player_bevy` and `sf_ui_screens` changed, no new outside dependency).

**To try it:** `cargo run -p sf_sample`: walk, look, jump, swing; Esc and I stop the game; Q bolts the closed door, E unbolts it, hold E for the list. Ann: E talks, choose, Esc ends, E talks again. In the game
the same, with the console and F11; talk to people, leave by goodbye, by Esc and by walking away; give quick save F6 in the options (nothing is saved while choosing).

## Next: 8, the combat host (`superfargoth/docs/specs/sample.md`, "What the engine lacks", 12). Read, not begun
- **Tunables first.** What copies the engine's `combat.*` from the store into the engine's own resources is in the game: `mw_player_bevy/src/combat.rs` `read_tunables`, the parts for `ThudFeel`, `NpcTuning`,
  `CombatData.lean_rate`, `LockConfig`. `sf_sample/src/foes.rs` `tune` repeats the `NpcTuning` part. Wanted: one system in `sf_combat_bevy`, run on a change of the store; the sample registers what it obeys.
  `claude/after-arrows` edits the same function (`LeanRules`, `FlinchFeel`, the early buffer): expect a small conflict; its lines go into the engine's system too.
- **Then the sheets:** moveset sheets into `ActionRules` and `CombatData`, tactics into `TacticsBook` (game: `combat.rs` `add`, `load_npc_tactics`; sample: `fight.rs` `Fights::read`). The sample refuses a bad file, the
  game warns and goes on: keep both.
- **Leave:** `Fighter` from numbers (one struct literal each), `fit_blades` (one user until the sample has models).
- Then of 9: taking an item, and what is kept with a piece that lies there. 13 to 15 are the row `fight-host`, 25's rest waits for 29.

## Merging (`git merge-tree`, d27735528)
- Clean with `main` 01880ee3e, `claude/after-menu-host`, `claude/after-people-host`.
- `ci/batch18` 250c1871c: 15 files: `Cargo.lock`, `mw_exterior_bevy` `level.rs` `pause_menu.rs`, `mw_rpg_bevy` `dialogue.rs`, the dialogue ledger, wiki `app-and-dev-tools` `rpg-and-scripting`, `sf_sample` `Cargo.toml`
  `items.rs` `lib.rs` `list.rs` `view.rs` `tests/it/main.rs`, `sample.md`, `tunables-baseline.json`.
- `claude/after-swim-host`: 4 (`sf_sample` `controls.rs` `lib.rs` `view.rs`, `sample.md`). `claude/after-arrows`: `mw_exterior_bevy/src/level.rs`.

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, reads the use keys and the list of verbs, finds where a
  thing is put down, opens the options and the keys, and holds a conversation's window; the game and the sample share it. A key chosen in the options no longer saves or loads at once.
