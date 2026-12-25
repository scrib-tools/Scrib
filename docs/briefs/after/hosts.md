# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built, each used by the game and the sample (`superfargoth/crates/sf_player_bevy` unless named)
1. Keys to controls (7bd9060ff). 2. The game under a screen, `src/pause.rs` (1dc3ddc85). 3. The body and its view, `src/body.rs` (5056ebc1e). 4. The keys that use things, `src/interact.rs` (fb950f372).
5. Putting things down, `src/drop.rs` (5fb5e5ef2). 6. A game's own keys, opening the options: `sf_ui_bevy::GameKeys`, `sf_ui_screens/src/open_options.rs` (ca7ed9c6f; it cures a key fault that version 1
still has; pull request 25).
7. **Conversations** (523bdf52f, d27735528): `sf_ui_screens/src/talk_host.rs`: the window's life, its end told once (`TalkClosed`), the `dialogue.*` settings; `sf_rpg_ui` `option_rows`, `DialogueOutput::heard`,
   `DialogueMemory::fire_all`. Game: nothing should differ. Sample: obeys `dialogue.options.max`, `dialogue.recency_window_s`, `dialogue.memory.*`.
8, first step. **The live `combat.*` numbers** (25th): `sf_combat_bevy/src/tuning.rs`, called by the five combat plugins that own such a resource; out of the game's `read_tunables` (which keeps `CombatTuning`
   and `ModernRules`) and the sample's `tune`. They arrive in `PreUpdate`, before the fixed loop, no longer after it. Sample: obeys `combat.hud.*`, `combat.feel.rumble.enabled`, `combat.feel.thud.*`,
   `combat.lean.{enabled,rate_deg_s}` too; no longer takes `combat.npc.aim.*` and `combat.npc.tokens.ranged` (nobody shoots there).

**`claude/ui` 53395c495 (the interface pass) is merged** (37e17dc63), `main` 238dcb31e with it. The row that opens the keys is an options row now: `keep_tunable_rows` keeps it, the sample has it at the
end of its one page (`options.ron`). A level's `player_view` is named by the sample as a thing it does not have (`sf_level_bevy::view::add` would do it for one level per run).
**Tests on it (Linux):** `mw_exterior_bevy`, `mw_player_bevy`, `mw_rpg_bevy`, `mw_controls_bevy`, `mw_saves_bevy`, `sf_ui`, `sf_ui_screens`, `sf_level_bevy` whole: green. `sf_ui_bevy` green;
`sf_sample` 122 of 124, see below. Clippy clean on `sf_sample`, `sf_ui_bevy`, `sf_level_bevy`, `mw_exterior_bevy` and the others of that run.
**Run on the 25th:** green, whole: `sf_ui_screens` 436, `mw_crime_bevy` 75, `sf_combat_bevy` 101, `sf_sample` 128, `mw_player_bevy` 320, `sf_ai_bevy` 245; by name: `mw_boot_bevy` `ui_theme` 37,
`mw_devtools_bevy` `catalog` 8, `mw_exterior_bevy` `sparring` and `swing_contact` 25.
**Not run:** the app, `cargo hakari`, `cargo deny`; the rest of `mw_boot_bevy` and `mw_devtools_bevy`.
**The two unsteady `sf_sample` playtests: cured** (25th). The test player read the screens in `Last`, unordered against the save driver there, which closes the menus on a load; it reads them between
`PostUpdate` and `Last` now (`sf_playtest_bevy/src/lib.rs` `PictureSeen`). Before: red in 6 of 6 runs; after: 15 of 15 green, 15 of 15 beside 8 spinning threads.

**To try it:** `cargo run -p sf_sample`: walk, look, jump, swing; Esc and I stop the game; Q bolts the closed door, E unbolts it, hold E for the list. Ann: E talks, choose, Esc ends, E talks again. In the game
the same, with the console and F11; talk to people, leave by goodbye, by Esc and by walking away; give quick save F6 in the options (nothing is saved while choosing).

## Next: the rest of 8, the combat host (`superfargoth/docs/specs/sample.md`, "What the engine lacks", 12)
- **The sheets: nothing to move** (read 25th 02:10 UTC). Both games already use the engine's `CompiledSheet::add_rules`, `fill`, `TacticsBook::insert`; what is left differs (the game cooks from clips and
  re-cooks live, the sample refuses a bad file).
- **Leave:** `Fighter` from numbers (one struct literal each), `fit_blades` (one user until the sample has models).
- Then of 9: taking an item, and what is kept with a piece that lies there. 13 to 15 are the row `fight-host`, 25's rest waits for 29.

## Merging
- `claude/after` holds this branch whole (c837c0d80). Go on here, merge `claude/after` before and after each slice, push there too (`moves.md`). New slices until 19:00 Bangkok on the 25th, then merging and handoffs only (`COMMON.md`).
- `claude/after-swim-host`: 4 and `claude/after-arrows`: `level.rs`, both measured before this merge.

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, reads the use keys and the list of verbs, finds where a
  thing is put down, opens the options and the keys, and holds a conversation's window; the game and the sample share it. A key chosen in the options no longer saves or loads at once.
