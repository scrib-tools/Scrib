# Test scene kit (`sf_scenekit`, `sf_scenekit_bevy`)

Status: draft spec (2026-12-01, BG-125). Research: `docs/research/test-scene-kit-2026-12-01.md` (sources there).
Crates: `sf_scenekit` (Bevy-free: rows, RON parse, validation, confirmation text), `sf_scenekit_bevy` (thin: bevy_ui panel,
input seam, toast). Game-agnostic: no game's formats, IDs or keys here (the game adds its keymap through a hook).

## Goal

Every test scene (a dedicated minimal level the owner opens to judge one feature; `test-levels.md`) gets the same controls:
nothing global on screen, a panel with sliders, toggles, buttons and choice lists declared by the scene as data, and on-demand
yes/no check questions. No scene invents keys. Replaces per-lab key tables and overlay strings (sparring, cloud, talk, texture,
shadow, water, rock labs).

Owner rules this obeys (CONTRIBUTING "Tests and visual checks"): no wall of text on screen, one line of keys, a visible
confirmation of every action; a look comparison is ONE scene with a live toggle; 2-4 yes/no questions per check; the owner plays
fullscreen with the cursor captured.

## Reuse check (rule 0/2)

1. **Bevy 0.20**: `bevy_ui_widgets` 0.20.0 has Slider, Checkbox, RadioGroup, Button, Tab/TabList, ListBox, ScrollArea
   (docs.rs/bevy_ui_widgets/0.20.0), already a dependency (`Cargo.toml:62`) and used by the cloud lab panel
   (`mw_exterior_bevy/src/level/cloud_lab/panel.rs:24`). `bevy_feathers` ships styled widgets in 0.20 (bevy.org/news/bevy-0-20);
   its feature gate is not stated there: decide at TK-3 (styling only, never a requirement). `bevy_dev_tools` has no menu.
2. **Crates**: `bevy_egui` 0.43.1 (MIT) and `bevy-inspector-egui` 0.38.0 (MIT OR Apache-2.0) support Bevy 0.20 and are maintained,
   but add a second UI stack and a new dependency closure for what `bevy_ui_widgets` already does. Not adopted; an inspector may
   come later as an opt-in dev feature, never here. Licences are not the blocker (`deny.toml` allows MIT/Apache).
3. **Our own**: the cloud lab panel is the proof; this spec generalises it. The tunables store, console and BRP already
   carry the values (`tunables.md` "Live in Bevy"); the scene registry already carries `look_for`, `checks`, `ab`
   (`mw_game_core/src/scenes.rs:22-55`). New code is the row model, the panel and the input seam.

## Industry comparison (rule 3)

| Industry practice (source) | Here |
|---|---|
| One dedicated tool key/chord, rebindable; a pad combo (UE apostrophe; Unity Ctrl+Backspace and L3+R3) | Ctrl+Backspace and L3+R3, `scenekit.open_key` tunable |
| Panels of grouped widgets declared by the feature (Unity `DebugManager.GetPanel`, `DebugUI.Foldout`) | `levels/<name>.kit.ron` sections |
| UI takes input while open, game only when the UI does not want it (ImGui FAQ `WantCaptureMouse`; bevy_egui `EguiWantsInput`) | open panel sets `PlayerMode::paused`, cursor freed (Features panel precedent) |
| Variables are the one namespace (UE CVars) | rows bind to tunables |
| One level per topic with labelled stations (UE Content Examples) | we already have one level per feature; rows are the labels |
| Gap: tool access in shipped builds | dev builds only (`dev` feature gate like the Features panel is not required: it is interactive-run only) |

## What is on screen

- **Nothing global.** For any scene run, the A/B overlay (`mw_devtools_bevy/src/live_ab.rs:765-830`) starts with `help` off and
  shows only the scene line. The global key sheet (F2..F12, veil, textures, snow and ash) stays behind F1 for every scene, never
  by default (today `help` defaults true, `live_ab.rs:95`).
- **Scene line** (top-left, one line): `<scene title>  |  Ctrl+Backspace: panel  |  <quick keys, if any>  |  <last confirmation>`.
  Quick keys are the declared `Alt+digit` ones only. No fps, hour, weather, snow, ash, terrain or cloud text (the perf panel F3 has them).
- **Toast**: each change shows `<row label>: <old> -> <new>` bottom-centre for `scenekit.toast_s` seconds (Guess 3) and logs
  `[kit] ...`. A button shows its action's own message. Nothing else is drawn while the panel is closed.
- Scene `look_for` is not on screen; it appears in the Checks tab.

## The panel

Right-docked, ~340 px, bevy_ui. Tabs (`TabList`): one per section the scene declares, plus **Checks**. Row kinds:

| Kind | Widget | Binds to |
|---|---|---|
| `slider` (min, max, step, unit) | `Slider` + value text | tunable (Console layer; never saved) or action with a float |
| `toggle` | `Checkbox` | tunable (bool) or action |
| `choice` (labels) | `RadioGroup` | tunable (enum/text) or action with an index |
| `button` | `Button` | action id |
| `ab` | two-arm `RadioGroup` + the one key line `A: x / B: y` | one tunable, two values (replaces `SceneAb`'s Tab) |
| `readout` | text | tunable or action's value (e.g. dummy poise 120/150) |

Bound rows read the live value each frame and write only on change; a value changed elsewhere (console, BRP, `--set`) moves the
widget, and a drag is never pulled back (the cloud lab's `seen` rule, `panel.rs:106,276`). "Reset" per tab peels the Console layer
of that tab's tunables and restores action defaults. The model (rows, ordering, formatting, validation) is Bevy-free and tested without a window.

## Taking the mouse (how it never collides)

- **Open/close**: `Ctrl+Backspace` (default) or pad `L3+R3`; Esc closes. Neither is in the game keymap (`mw_controls_bevy`: no Alt, no
  Backspace binding, 2026-12-01 grep) nor a dev key (live_ab F-row; console Backquote/F1).
- **Open**: set `PlayerMode::paused = true` (as `cloud_lab/panel.rs:342-356` and the Features panel), show and free the cursor; the
  simulation, the sky clock and AI keep running so a fight or a weather change stays visible while a slider moves
  (per-scene `pause_world: true` for a frozen one). Free camera/mouse-look is off while open.
- **Closed**: restore the saved `paused` and grab the cursor again; rows keep their values.
- **Gating**: while the pointer is over the panel, scene and game mouse input is ignored (a run condition `panel_wants_pointer`);
  keyboard goes to the panel only for the focused text/number row.
- **Quick keys**: optional, at most one per row, `Alt+1..9` only. They fire when the panel is closed, post the same toast and
  appear in the scene line. A headless test refuses any quick key that is in the game keymap or the dev set.
- **BRP/console**: a row's tunable is already settable by name; actions are triggered by `sf.scenekit/press <scene> <id>` so agents
  can drive and verify without the owner's window (agents never launch the game; they build and hand over the BRP checks).

## How a scene declares controls

`levels/<name>.kit.ron` next to the level file (Everything is data). Sketch:

```ron
Kit(
  title: "Sparring lab",
  sections: [
    ( name: "Fighters", rows: [
      Choice( id: "armour", label: "Dummy armour", tunable: "combat.lab.dummy_armour", options: ["none","light","medium","heavy"] ),
      // A choice may take its options from the scene at run time: Choice( id: "weather", label: "Weather", action: "lab-weather", options_from: "lab-weathers" ), the scene registers the list with `kit_options` (one button per record of the loaded data, never a list in the file).
      Toggle( id: "knock",  label: "Knockdown blow", action: "knockdown_arm" ),
      Slider( id: "poise",  label: "Poise", tunable: "combat.poise.max", min: 0, max: 400, step: 10 ),
      Button( id: "boss",   label: "Mark boss bar", action: "boss_mark" ),
      Readout( id: "pool",  label: "Dummy poise", action: "dummy_pool" ),
    ]),
  ],
  checks: [ ( id: "CB-1r", questions: ["Does each hit play the reaction for its side?", "Do the townspeople get up after a knockdown?"] ) ],
)
```

- Row ids are unique per scene; a bound tunable must exist (unknown name = load error, a typo never silently shows a dead row).
- Actions: Rust registers `kit.action("knock", |world, value| ...)` returning the confirmation text; the scene's old key handlers
  become these closures (same tests). A scene with no actions needs no Rust.
- The scene registry's `ab:` field is kept as shorthand for one `Ab` row (existing scenes keep working); `Tab` is no longer used by it
  once a kit is present, because Tab is the game's view key.
- `scenes.ron` `description`/`look_for` strings stop listing keys (they go stale); keys live only in the kit.

## Checks tab

Shows the scene's visual-check ids with their 2-4 yes/no questions and "look for" text, on demand only. Each question has Yes / No /
Skip buttons; the answer is shown as a toast and appended to `<user data>/scene-verdicts.toml` (`scene`, `check`, `question`,
`answer`, time) so the orchestrator copies it into `docs/visual-checks/<system>.md` (owner rates by elimination; batched, one
sitting per day). The questions are the entry's own; the kit never judges.

## Build rows (ID prefix TK-; one deliverable + exact headless test each; one agent carries them in order)

| ID | Deliverable | Headless test |
|---|---|---|
| TK-1 | Quiet scene overlay: `help` off for every scene run; scene line only (`live_ab.rs`) | `scene_overlay_is_one_line_without_global_info`: overlay text for a scene run has no `\n`, no "snow", "ash", "terrain", "cloud" |
| TK-2 | `sf_scenekit` core: `Kit` RON types, validation, value/confirmation formatting | parse fixture; duplicate id, unknown tunable, quick key outside `Alt+1..9`, empty section each fail with a named error; `format_change("Poise","120","150")` equals `"Poise: 120 -> 150"` |
| TK-3 | `sf_scenekit_bevy` panel from rows (generalising `cloud_lab/panel.rs`), tunable-bound slider/toggle/choice/readout | app with a kit of 4 rows spawns 4 widgets; setting a `SliderValue` writes the tunable and posts one toast; setting the tunable by console moves the widget; a drag is not pulled back |
| TK-4 | Open/close chord, cursor and `PlayerMode` seam, pointer gating | chord press sets `paused` and cursor visible; second press restores the prior `paused` (also when it was already true); Esc closes |
| TK-5 | Toast and scene line (one line, confirmation 3 s) | a change shows the toast text for `scenekit.toast_s` then clears; line never exceeds one line at 1440p width with 9 quick keys |
| TK-6 | Collision guard: quick keys vs game keymap and dev keys, one test per scene kit found under `levels/` | for every `levels/*.kit.ron`: no quick key and not the open chord is in `mw_controls_bevy`'s default bindings or the dev set (fails when someone binds Alt+3 to a game action) |
| TK-7 | Action rows and `sf.scenekit/press` BRP method; `ab` row | pressing an action id calls its closure and returns the confirmation; an `ab` row sets arm A, then B, on one tunable; BRP press equals a panel click |
| TK-8 | Port sparring lab (K N L U M J I V Z become rows; delete its overlay line and key consts) | existing sparring tests moved to actions; `the_sparring_kit_loads_and_every_tunable_exists`; J is no longer read by the lab |
| TK-9 | Port cloud lab (rows, drop `H`/`0` keys), talk lab (`=`, `-`, `0`, `7`, `8` become buttons), keep each lab's reachability tests | each lab's existing test green; kit loads; panel opens in a headless run |
| TK-10 | Port texture, shadow, water, rock, texture-stream labs, one commit each | per lab: kit loads, every bound tunable exists |
| TK-11 | Checks tab and `scene-verdicts.toml` | answering Yes writes one row with scene, check, question; the questions equal the entry's; at most 4 per check (validation) |
| TK-12 | Pad: `L3+R3` open, d-pad focus navigation | pad press opens; focus moves over rows by d-pad in order; A activates |
| TK-13 | Docs: `test-levels.md` (both) "Scene kit" section; CONTRIBUTING line (orchestrator applies) that new test scenes declare a `.kit.ron` | doc check only |
| TK-14 | Features panel as a tab of the kit panel (owner answer 2): Ctrl+F3 opens the kit panel on its Features tab; the feature-switch registry stays, only its rows move into the tab (`ExternalTabs` + `KitTabBody`) | Ctrl+F3 opens the panel with the Features tab selected and its rows spawned under the tab body; the chord then closes it and restores `PlayerMode::paused`; a row toggle still flips its switch |

## Owner answers (2026-12-01)

1. **Checks tab: yes, with a note box.** Yes / No / Skip per question plus one short free-text note per check, saved with the
   answers in `scene-verdicts.toml`; agents read the file and log the verdicts in `docs/visual-checks/<system>.md` (TK-11).
2. **Features panel becomes a tab of this panel.** One chord opens everything (scene controls, checks, feature switches);
   Ctrl+F3 opens the panel on the Features tab (row TK-14, after TK-3/TK-4: the Ctrl+F3 panel's rows move, its registry stays).
3. Decided from the standard (Unity Rendering Debugger), not asked: the world keeps running while the panel is open; only the
   player's controls pause.
