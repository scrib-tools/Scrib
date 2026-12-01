# Test scene kit: research (2026-12-01, BG-125)

Problem: test scenes (`level-sparring`, labs) show a big global text box and put scene switches on keys the game
already uses (J = journal and ANIM-13's move key). Owner: "panels with sliders or boxes... we can't be the first".
All claims below cite a page read in this run; what the pages did not say is marked "not stated". (One fetched
page, the TCRF Cyberpunk debug-menu article, carried injected instructions aimed at agents; ignored and dropped
as a source.)

## 1. How shipped engines and studios expose test controls

| Who | What they do | Source |
|---|---|---|
| UE5 Gameplay Debugger | One tool key (apostrophe by default, or the `EnableGDT` cheat); the numpad switches between category pages (Navmesh, Basic, Behavior Tree, EQS, Perception + 5 project slots); key rebindable in a config file. Page does not say how it avoids game-input clashes. | dev.epicgames.com/documentation/en-us/unreal-engine/using-the-gameplay-debugger-in-unreal-engine |
| UE5 Cheat Manager + CVars | `UCheatManager` is a Blueprint-subclassable class "for test and debug code and actions that are not to ship"; not instanced in shipping builds. CVars are the standard way to expose tunables; the Console Variables Editor lists them (editor panel, not in game). | dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/UCheatManager ; .../console-variables-editor |
| UE Content Examples | One level per topic (Audio, Lighting, Physics, Cloth...); UE4 docs: demo stations line the walls, "numbered and labeled" to cross-reference docs (not confirmed for UE5). | dev.epicgames.com/documentation/unreal-engine/content-examples-sample-project-for-unreal-engine ; docs.unrealengine.com:443/4.27/en-US/Resources/ContentExamples/ExampleLevelOverview |
| Unity Rendering Debugger | Runtime window in Development builds: LeftCtrl+Backspace (keyboard), L3+R3 (console), 3-finger double tap (mobile). Tabs = panels, widgets = controls, `DebugUI.Foldout` groups; arrows / D-pad change item, PageUp/PageDown or bumpers change tab; "Right Shift / X / Square shows the active item independently of the window". `enableRuntimeUI` turns it off. | docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/Rendering-Debugger.html |
| Unity custom panels | `DebugManager.instance.GetPanel("My Custom Panel", createIfNull: true)` then add widgets; `RemovePanel` on disable. Own panels, never inside the built-in ones. | docs.unity3d.com (search result for core@16/17 `DebugManager`, rendering-debugger-add-controls) |
| Dear ImGui | Meant for "content creation tools and visualization / debug tools", suited to engine tooling, fullscreen, console apps; MIT. Input rule: always feed ImGui all input, then give the game input only when `WantCaptureMouse` / `WantCaptureKeyboard` is false. | github.com/ocornut/imgui ; github.com/ocornut/imgui/blob/master/docs/FAQ.md |
| Who uses ImGui | Its wiki lists Doom Eternal, RDR2, Halo Infinite, CoD Black Ops Cold War, but "the game industry has traditionally been rather private" and the entries do not say debug use. Not claimed. | github.com/ocornut/imgui/wiki/Software-using-Dear-ImGui |
| Naughty Dog | No official talk on its debug menu found. Community notes: quick menu on L3 + touchpad-left; menu ported to ImGui by fans (secondary, fan project). Not used as evidence. | github.com/TheMagicalBlob/NaughtyDog-Debug-Menu-Patch-Tool |
| Insomniac, Guerrilla, Rockstar, id, Valve | No public GDC page on their dev menus surfaced in this run. Dropped, not filled from memory. | (searches, extended mode) |

What the sources agree on:
1. **One dedicated open key or chord that no game binding uses, plus a pad combo** (UE apostrophe; Unity Ctrl+Backspace and L3+R3).
2. **Tabs of grouped widgets (foldouts, sliders, checkboxes, enums), declared by the feature, not drawn by hand** (Unity DebugUI/DebugManager; Content Examples: one topic per level, labelled).
3. **A menu that is open takes the input; the game gets it only when the UI does not want it** (ImGui FAQ; bevy_egui's `EguiWantsInput`, below).
4. **Variables are the one namespace** (UE CVars; ours: tunables, `docs/specs/tunables.md`).

## 2. Bevy 0.20 ecosystem

| Crate | Version for Bevy 0.20 | Licence | Maintenance | Fit |
|---|---|---|---|---|
| `bevy_ui_widgets` | 0.20.0 (in Bevy). Button, Checkbox, RadioButton/Group, Slider, TextInput, ListBox, Tab/TabList, Menu*, Dialog, ScrollArea, Scrollbar, popover. Headless (bring your own visuals). docs.rs/bevy_ui_widgets/0.20.0 | Bevy's (MIT OR Apache-2.0; page gave no line) | Bevy itself; 0.20 added headless tabs (bevy.org/news/bevy-0-20) | **Best.** Already a dependency (`Cargo.toml:62`), already used by the cloud lab and options screens; no second UI stack. |
| `bevy_feathers` | in Bevy 0.20: "opinionated editor-centric UI toolkit", new Color Input, List View, Dropdown, Lazy Menu, scrubbable Number Input, contextual theming (bevy.org/news/bevy-0-20). Release notes do not say if still experimental/feature-gated. | Bevy's | Bevy itself | Candidate for styled widgets; check its feature gate when TK-3 starts. Not required. |
| `bevy_egui` | 0.43.1 (2026-10-10), README table: Bevy 0.20 -> 0.43 (crates.io API; github.com/vladbat00/bevy_egui) | MIT | active (3 releases in Oct 2026) | Works, but a second UI/render stack and a new dependency closure (a new Bevy feature set to compile, CONTRIBUTING "Building"); input-gating via `EguiWantsInput::wants_pointer_input()` (docs.rs/bevy_egui/0.43.1). Not needed for sliders and toggles. |
| `bevy-inspector-egui` | 0.38.0 (2026-10-17); depends on Bevy 0.20 crates; README table says 0.20 -> 0.38 | MIT OR Apache-2.0 | active | Entity/resource inspector, not a scene-control panel. Optional later behind a dev-only feature; BRP already inspects (`bevyrrowind/status`). |
| `bevy_dev_tools` | not mentioned in the 0.20 release notes page | Bevy's | n/a | Not a menu (FPS/overlay, states only). |
| Remote inspector | "What's Next" item in the 0.20 notes, not shipped | | | Ignore. |

## 3. What we have (read in code)

- **The big top box** is the A/B overlay: `mw_devtools_bevy/src/live_ab.rs:117` spawns it top-left; `:765-830` builds "scene name | fps | F1 help | hour"
  and, when `state.help` is true, the whole key sheet: F2-F12, RO-16 veil, textures, "Snow and ash (console flip...): cover trails raise"
  (`:799-810`). `help` defaults to **true** (`:95`) and is set false only for a scene with a declared `ab` (`:70-72`). So every other scene,
  sparring included, starts with the global dev sheet. The scene's `look_for` is appended there (`:830`).
- **Scene keys**: `mw_exterior_bevy/src/level/sparring_lab.rs:46-66` hard-codes K, N, L, U, M, J, I, V, Z; its own bottom-left line (`:101-157`) lists
  them in one string (the "wall of text" the owner rejected before, now again). `Tab` is also taken by `scene_ab` and by the game (view).
  Cloud lab: N, 1-6, H, 0. Talk lab: =, -, 0, 7, 8 (`docs/specs/test-levels.md` "Talk lab"). Game keys come from `mw_controls_bevy` (J journal).
- **Free keys**: console toggle is Backquote and F1 (`sf_console_bevy/src/overlay/mod.rs:100`); the F-row is used by `live_ab.rs:10-17`;
  no Alt and no Backspace binding in `mw_controls_bevy` / `mw_player_bevy` (grep, 2026-12-01).
- **Panels that exist**: Features panel (Ctrl+F3, `mw_devtools_bevy/src/features_panel.rs`; opens with `PlayerMode::paused`, cursor free, clock
  runs; `docs/wiki/engine/feature-switches.md`); perf panel (F3); cloud lab slider panel `level/cloud_lab/panel.rs` (headless `Slider`s from
  `bevy_ui_widgets`, rows as `Row` data `:58`, writes tunables at the Console layer, H hide `:320`, cursor seam `:342-356`).
  That panel is the working prototype: it is bound to one scene's rows and a hard-coded `H` key.
- **Tunables**: every tunable is a console variable; BRP `sf.tunables/set`; `--set`; Console layer never saved (`docs/specs/tunables.md`
  "Live in Bevy"). A panel row bound to a tunable needs no new store.
- **Scene registry**: `mw_game_core/src/scenes.rs:22-55`: `look_for`, `checks`, `ab: SceneAb` (Tab switches one tunable; a scene's single toggle).
- **Console**: `sf_console_bevy` (Backquote); overlay front end is bevy_ui, reusable.

## 4. Gap

No scene declares controls as data; each lab re-implements keys, an overlay string and (once) a panel. The global sheet is not scene-aware.
Input has no rule: panel, game and scene keys live in one namespace.

## 5. Recommendation (10 lines)

1. Do not add egui: the cloud lab already proved sliders on `bevy_ui_widgets`; keep one UI stack and one Bevy variant.
2. Build a small generic kit (`sf_scenekit` Bevy-free rows + `sf_scenekit_bevy` bevy_ui panel) generalising `cloud_lab/panel.rs`.
3. A scene declares its controls as data (`levels/<name>.kit.ron`: sliders, toggles, choices, buttons, check questions); Rust only handles button actions.
4. Rows bind to tunables (the existing store, console and BRP see the same value) or to named scene actions.
5. Screen by default: one line (scene name, "Ctrl+Backspace: panel", last confirmation); the global dev sheet moves behind F1 for every scene.
6. One reserved open chord, Ctrl+Backspace (Unity's keyboard chord), and L3+R3 on a pad; optional per-row quick keys only as Alt+digit; a test proves none is in the game keymap.
7. Panel open = controls paused, cursor free, simulation runs (Features panel precedent); closing restores the prior state.
8. Every row change posts a confirmation toast (old to new) and a log line; a toggle row with `ab` is the one-scene live toggle the owner asked for.
9. Check questions (2-4 yes/no) sit in a "Checks" tab, shown on demand, with Yes/No recorded.
10. Port sparring first (it removes the J clash), then cloud, talk and the other labs; agents build new scenes by writing the `.kit.ron`.
