# Menus: front end, main menu, pause menu, options

Status: design (2026-11-11), owner answers at the end. Builds on [ui.md](ui.md) (screen stack, layers, CSS
themes, `ui.setting` records, `MainMenuScreen`, `PauseMenuScreen`, `OptionsScreen`, all built) and
[video.md](video.md) (menu and intro videos). Game side: `bevyrrowind/docs/specs/ui-adapter.md` "Menus and
front end". ROADMAP 2.2 (main menu over title art/video, MM-1 follow-up) and 2.2b (Options screen).
Research: [menus-settings-industry-2026-11-11](../research/menus-settings-industry-2026-11-11.md),
[video-playback-2026-11-11](../research/video-playback-2026-11-11.md),
[menus-video-art-2026-11-11](../../../bevyrrowind/docs/research/menus-video-art-2026-11-11.md).

<!-- agent-summary -->
> **Agent summary (2026-11-11).** Status: design, not built. Adds a top-level `AppPhase` state (Boot, Frontend,
> Loading, InGame) so the world exists only in game; a content-pack backdrop list (video, then image) behind the
> main menu; settings v2 (apply timing, scope, conditions, presets with derived "Custom", dynamic options); an
> options screen v2 on `bevy_ui_widgets` (slider drag, description pane, apply/revert, keep-or-revert countdown).
> Read next: "Design" for types, "Build plan" for slices.
<!-- /agent-summary -->

## Goal

- The main menu is a **front end**, not an overlay on the live world (owner 2026-10-30, MM-1 rejected). Behind it (owner 2026-12-26):
  the player's character in a **small prepared scene**, one per town or region, chosen by the newest save, with its hour and weather:
  [menu-scene.md](menu-scene.md) (design, not built). It loads fast because it is never the world, which is built only when the player
  starts, continues or loads. Without a scene, as today: title art or a looping video, chosen by the content pack and overridable by mods.
- **One options screen** for main and pause menus, data-driven from setting records, that a PC player of 2026
  expects: graphics preset with derived "Custom", display settings with a keep-or-revert countdown, mouse, key
  and pad operation, descriptions, reset, restart badges.
- Moddable like the rest: mods add settings pages (MCM equivalent), backdrops, intro videos and styles through
  records, the VFS and CSS.

Non-goals here: character creation (not Phase 2), the mod manager screen (ui.md "Screens", later), benchmark
button and VRAM estimates (nice-to-have, later), subtitles (ui.md open question 5).

## Canonical technique

- **Front end as its own mode**: UE5 Lyra's frontend experience (a minimal front-end map plus UI layers; the
  gameplay world loads on New/Load), Bethesda and FromSoftware titles (title art or a light scene, world loads
  after). Flow: logo videos (skippable) → main menu (Continue = newest save, default focus) → loading screen →
  game; pause menu → "Main menu" tears the world down.
- **Settings as registered, typed objects**: Lyra's GameSettings plugin (`UGameSettingRegistry`,
  `UGameSettingValueDiscrete/Scalar`, edit conditions, dependencies, dirty/apply/revert) and OpenMW's Lua
  `I.Settings` pages/groups/renderers as the modding reference. Presets are data; "Custom" is derived.
- **Bevy idiom**: top-level `States` + `DespawnOnExit` state-scoped entities (Bevy 0.20, batched despawn), run
  conditions `in_state(..)` to gate world systems.

## Reuse (Bevy, then crates, then our own)

| Need | Choice | Why |
|---|---|---|
| Phases | Bevy `States`, `SubStates`, `ComputedStates`, `DespawnOnExit` | stock, exactly the job |
| Widgets | `bevy_ui_widgets` 0.20 `Slider`, `Checkbox`, `RadioGroup`, `TabList`/`Tab`, `TextInput`, `Dialog`, scrollbars (checked in the 0.20 source) | headless, styleable by our CSS; replaces our hand-made option rows |
| Focus, navigation | `bevy_input_focus` + `AutoDirectionalNavigation` | already used |
| Styling | `bevy_flair` 0.9 (`sf_ui_css`) | stack decision |
| Settings persistence | our `sf_mods` profile (`[settings.<owner>]`), plus our machine file `<user dir>/machine.toml` (S1c) | Bevy 0.20's `bevy-settings` (evaluated S1c): same TOML layout and per-user folder, but each group is a compile-time reflected `SettingsGroup` resource; our settings are records that mods add at load, so it doesn't fit a key → value store |
| Video | [video.md](video.md) | |
| Menu crates | none | haalka, cobweb_ui, alt-ui-navigation, bevy_pkv, bevy-settings (3rd party) are stale or replace bevy_ui (research §4) |

Ours (no crate does it on 0.20): the setting registry v2 (extends `sf_ui` records), presets, conditions, the
options screen layout, the backdrop resolver. BSN files have not shipped: screens stay Rust templates.

## Design

### 1. App phases

`AppPhase` (framework state, `sf_app_bevy`):

| Phase | What runs | Enters on |
|---|---|---|
| `Boot` | profile, mods and records load; machine settings applied before the first presented frame; intro videos | start |
| `Frontend` | main menu over the backdrop; options; save list (Load). **No world**: no streaming, player, sky, physics (with [menu-scene.md](menu-scene.md): a small scene is drawn, still no world) | Boot done, or "Main menu" from game |
| `Loading` | loading screen (splash + progress); the world builds at the start or save location | New game, Continue, Load |
| `InGame` | the game; pause menu and other screens over it | streaming reports the start area resident (`Ready`) |

- World entities and resources carry `DespawnOnExit(AppPhase::InGame)`-equivalent scoping (spawned in `Loading`,
  kept into `InGame`, so use a `ComputedStates` `WorldAlive` = Loading | InGame). The app gates world plugins'
  public system sets with `configure_sets(.., run_if(in_state(WorldAlive)))`, so no framework crate needs to
  know the phase; `Startup` world setup moves to `OnEnter(WorldAlive)`; the front end has its own UI camera.
- `AppPhase` lives in a new thin framework crate `sf_app_bevy` (`bevy_app`, `bevy_ecs`, `bevy_state` only).
- Pause stays as built (`ScreenStack::pauses_game` drives `Time<Virtual>`); no `Paused` sub-state needed.
- **Dev runs** (`view`, `scene`, `cargo dev`) go Boot → Loading → InGame directly (owner 2026-10-26: dev runs
  skip the menu). Only the release start shows the front end.
- **Load from the front end**: the save names its world location; `Loading` builds the world there, then the
  existing load-apply path runs at the fade cut (save.md). **Load in game** keeps today's path. **Main menu from
  the pause menu** asks (unsaved progress), leaves `InGame` (world despawned), enters `Frontend`.
- Teardown must leave nothing behind (a test: InGame → Frontend → InGame twice, entity and asset counts back to
  the first frontend's, no panics).

**As built (F1, 2026-11-11).** `sf_app_bevy`: `AppPhase`, `WorldAlive` (no same-state transitions, so Loading →
InGame doesn't re-run `OnEnter`), `AppPhasePlugin { after_boot }` (leaves Boot after `PostStartup`). Game wiring in
`mw_exterior_bevy/src/phase.rs`: gates `StreamingSystems`, `TerrainSystems`, `FarFieldSystems`, `SurfaceSystems`
and the viewer's own world systems on `WorldAlive`; `setup` (camera, player anchor, roots) and test levels run on
`OnEnter(WorldAlive)`, the placement spawners stay at `Startup`; front end UI camera on `OnEnter/OnExit(Frontend)`.
Loading → InGame: the start worldspace's directory in, then (release) a burst armed after it has ended. Interim
until F3: Continue/Load build the world at the new-game start, then load or open the save list in game. Plugin
`Startup` resources (sky entities, precipitation layers, HUD root) still spawn in Boot: F2's teardown must scope them.

**As built (F2-F3, 2026-11-11).** Teardown on `OnExit(WorldAlive)` (`mw_exterior_bevy/src/teardown.rs`): worldspace
roots despawned recursively, `Streaming`/registry/overlay/fade/start resources replaced. New game applies a
`NewGameBaseline` captured on the first Frontend (`sf_save_bevy/src/baseline.rs`; session reset to default, the
first save picks the world id). Pause menu "Main menu" asks Yes/No, then Frontend. Continue/Load from the front end:
`LoadingSave` holds streaming's `Drive` set, the `LoadRequest` goes out on entering Loading with a zero fade-out, the
character section's `StartTravel { reload }` moves the player at the cut, streaming starts there; a failed load returns
to Frontend. The save screen opens over the main menu (`DeferLoads` → `LoadChosen`).

### 2. Backdrop and title

- The candidates are `ui.backdrop` records (`sf_ui/src/backdrop.rs` `BackdropDef`: kind, path, order, `sharp_px`,
  `only_when_chosen`, `shown_at`, `named`); a mod adds one by a record file. The option `ui.backdrop.mode` chooses: *Automatic*
  the first that exists and is sharp by its real width, else the background the theme draws; *Drawn* always that; *Original* the
  `only_when_chosen` ones first, of any size. One that fails to open, decode or load falls to the next.
- Fit: from 16:10 on (`ui.backdrop.cover_from`) media fills the window, cropped; narrower media is whole over the drawn
  background, never stretched. `shown_at` maps a stored shape to the one it was drawn for (2:1 to 4:3).
- `MainMenuModel.background` takes the resolved `Handle<Image>` (a video's frame image is a normal `Image`, see
  video.md), `title_image` an optional title image from the same hook.
- Menu music: the pack names a cue (`MenuMusic`), played on the music bus in `Frontend`.

*Two looks (2026-12-22; decided by the agents, owner to confirm):* `ui.main_menu.look` (Options > Interface > Main menu style, live).
**Classic is the default** until the owner has passed the new one: the menu as it was, button pictures in a centred column (text
where a file is missing), lit by hover or a visible focus, over the first `ui.backdrop` record marked `first_found` that is there,
at any size, filling the window in its own shape. It has no background option, second line, picture, mark or scrim. **Modern** is
the rest of this section. One screen, one list of entries, the same actions; the look is a class on the menu's root (`theme.css`
`.classic`, `.modern`) and `MainMenuScreen::with_look`. A change replaces the root, so no styling of the old look is left.

*As built, the modern look (2026-12-22; decided by the agents, owner to confirm):* entries are the theme's text, a column at the lower left, 40 px
of 1080 lines at a 60 px pitch, 96 px from the side and 54 from the bottom, in vh: sharp at any size. Pictures of
words belong to the classic look. Exactly one entry is lit (full bright and a marker); a moving mouse takes the focus, one at
rest does not. Quiet and lit text keep 4.5:1 on the scrim even over white (XAG 102 as quoted in third-party notes, github.com/RoyalNoob/game-ui-design-skill).
OpenMW draws `menu_<id>.dds` 64 units high in a centred column and has no Continue (`apps/openmw/mwgui/mainmenu.cpp`).
Without a picture or video the theme's gradient shows. Sharp widths: 1920 for pictures (a Full HD screen), 1280 for videos (it
moves); both guesses. Sizes come from file headers on an IO task; until then the drawn background shows.

*As built, Continue's line and picture in the modern look (2026-12-22; decided by the agents, owner to confirm):* a second line names the save
Continue opens, in the save list's words (place, in-game date and hour, time played). Its picture, 42 vh wide, stands at the lower
right above the version text, only while Continue is focused and `save.thumbnail.on` is on.
- *Which save:* the answer of the check Continue itself makes (`VerifyRequest(Newest)`: read, verified, migrated, decoded, on the IO
  pool), asked when the menu opens and when the save list closes, so a damaged newest save is never named. A cheaper check
  (`read_meta`, `verifies`) would miss damage further in, or another content pack. Saves of which none loads: the entries stay, no line.
- *Not known yet:* no entry shows, for at most `ui.main_menu.wait_s` (0.5 s, a guess): the menu comes up whole, with Continue
  focused, instead of moving a moment later. Past it the other entries show and Continue and Load join them; Continue then takes the
  focus only if the player has not pressed a direction, pointed at an entry or chosen one.
- *Limits:* a save that changes after the answer is not seen until Continue is chosen, which checks again and says so when it
  opens another one. After a delete the old line stands until the new answer (a few frames).

### 3. Intro videos and loading screen

- Intro list from the adapter (`IntroVideos`: ordered paths), played in `Boot`, each skippable (Confirm, Back,
  Escape, click); a missing file is skipped silently. Setting `sf.intro_videos`: `first_launch` (default, owner 2026-11-11), `always`, `off`.
- A "new game" video (adapter hook) plays in `Loading` for New game, skippable, before the world fades in.
- Loading screen (`LoadingScreen`, `Layer::Modal`): a splash image from the adapter's list (random pick), a
  progress bar from the streaming burst's resident/requested counts, an optional hint line (Fluent keys).
  The black between places (`FadeTransition::z`) lies under it while it stands, and over every UI otherwise (BG-536); no
  menu opens behind it.

*As built (I1):* `sf_app_bevy::BootHolds` (named holds; none: Boot ends after `PostStartup` as before, else in the
`PostUpdate` the last is released). `sf.intro_videos` is a framework built-in (`sf_ui::IntroVideos`, page
`interface`). Playback is the game's `mw_exterior_bevy/src/intro.rs` (adapter list `IntroVideos`, letterboxed with
`sf_ui::contain_size`, own UI camera). Rule 0: Bevy has no movie player (`sf_video_bevy`); UE Startup Movies and
Bethesda play logos skippable, one by one. First-run flag: a marker file `<user dir>/intro_seen` written after the
first played sequence (UE/Unity keep such flags in the user config; a file of its own is not a fake setting).

### 4. Settings v2

`SettingDef` (`sf_ui/src/records.rs:224`) gains, all optional with today's behaviour as default:

| Field | Values | Default |
|---|---|---|
| `apply` | `Live` (consumer applies on change), `Confirm` (staged; Apply/Revert bar, then a keep-or-revert countdown of `keep_seconds`, 15 without one, 0: none), `Restart` (stored; badge "applies after restart") | `Live` |
| `scope` | `Profile` (`[settings.<owner>]` in the profile), `Machine` (graphics/display, `<user dir>/machine.toml`), `Save` (stored in the save; later) | `Profile` |
| `enabled_if`, `visible_if` | a small condition list, ANDed: `{ setting = "sf.upscaler", is = "dlss" }`, `{ trait = "dlss" }`, `{ phase = "frontend" }` | always |
| `disabled_reason` | Fluent key shown on a disabled row | - |
| `order`, `keywords` | int within group; search words (Fluent key) | load order; - |
| `reset` | included in "Reset page" | `true` (`false` for language, bindings) |
| `format` | value display: `percent`, `ms`, `x`, `raw` (+ `log` slider scale for floats) | `raw` |
| `options_from` (Choice) | id of a registered provider (`display.monitors`, `display.resolutions`, `ui.locales`) | static `options` |
| `kind = Action` | a button row that emits `OptionsEvent::Action(id)` (open a sub-screen, run calibration) | - |

- **Platform traits** (`SettingsStore::set_trait`, told by the app; built with `sf.monitor`, the first user: `dlss`, `rt`, `multi_monitor`, `gamepad`)
  feed conditions; no code per setting.
- **Presets** (new record `ui.setting_preset`; not `ui.preset`, which is the layout preset): `id`, `driver`
  (the Choice setting showing the levels, e.g. `sf.graphics_preset`), `levels` (`low = { "sf.shadows" = "low",
  ... }`). Picking a level writes its values; the driver reads **Custom** whenever current values match no
  level (derived each change, never stored as truth). Mods add keys to a level in load order. *As built (S1b):*
  a mod ships its own `ui.setting_preset` with the same `driver` (sf_records patch keys can't contain the dots of
  setting keys); records sharing a driver merge into the first in load order, last writer of a key wins (as slot
  contributions). `derived_level` checks levels in level-id byte order, first match wins; "custom" is reserved.
- **Change contract**: the store emits `SettingChanged { key, old, new }` (a Bevy message in `sf_ui_bevy`);
  consumers are ordinary systems, one per setting family, registered by the owning crate. `Restart` settings
  are read once from the store at app build (before plugins are added), which is how the game's start-time
  switches become settings without making each one live on day one. *As built (S1c):* `SettingsStore` logs
  every effective write (set, reset, loads, presets) per key with its first old value; `sf_ui_bevy::emit_setting_changes`
  drains it in `PostUpdate` (changed-and-back reports nothing). `Machine` keys skip the profile; `load_machine_settings(world,
  <user dir>/machine.toml)` right after the store is inserted at app build, saved on the profile's rule; a corrupt file
  loads defaults and returns the error. `Save` keys stay in the profile until saves carry settings.
- **Dynamic options** (`options_from`): the app pushes a list by id, `SettingsStore::offer_options(id, Vec<SettingOption>)`, again
  whenever it changes (`WindowCreated`, monitor change); an open screen follows. As built: §7 "MF-5".
- Values are clamped and validated on load (range, option still offered, else default + a log line).

### 5. Options screen v2

`OptionsScreen` (`sf_ui_screens/src/options.rs`) keeps its model/event split; changes:

- Rows on `bevy_ui_widgets`: `Slider` (mouse drag and click, pad left/right; PM-1 follow-up), `Checkbox`,
  choices as a left/right stepper (pad) that also opens a dropdown on click (`menu`/`popover` widgets); pages
  on `TabList`. Bindings stay the keybinds screen, reached by a Controls page row.
- **Description pane** (right or bottom by preset): label, description, disabled reason, "applies after
  restart", `format`ted current/default value.
- **Footer action bar** (glyphs per device): Back, Reset page, Apply/Revert (only while `Confirm` settings are
  staged; leaving with staged changes asks).
- **Keep-or-revert dialog** for `keep_seconds` settings (display mode, resolution, monitor): "Keep these
  settings? Reverting in 15 s", focus on Revert, timeout reverts (Windows' and most engines' rule).
- **Pages** (framework order; packs and mods add pages): Gameplay, Display, Graphics, Audio, Controls,
  Interface (UI and text scale, theme, layout preset), Accessibility, then one page per mod with settings.
  Search box: later (keywords are in the data now). A content pack may supply a second **page layout** (which
  pages, their order, which settings sit on each) selected by its classic option; the settings and the screen
  are the same, only the grouping differs (Bevyrrowind: OpenMW's categories, ui-adapter.md).
- **Two entry points, one screen**: conditions (`phase`) hide or disable what doesn't apply (e.g. language only
  in the front end). In game the panel is translucent over the paused world, so `Live` graphics settings
  preview; in the front end it sits over the backdrop.

*As built (S2a, 2026-11-11):* rule 0: Bevy's `bevy_ui_widgets` 0.20 `Slider` (drag, `TrackClick::Snap`) and
`Checkbox` cover it, no crate; UE CommonUI / Unity UI Toolkit sliders also take drag + click + step + pad. A slider
row's `StatBar` is the `Slider` (thumb in a travel node inset by its width); `ValueChange` snaps to the step grid
(`OptionRow::snapped`), one `Set` per grid change; steps move `SliderValue`/thumb, flips `Checked`. Toggles have a
checkbox, no arrows; disabled rows carry `InteractionDisabled`. Parts: `slider`, `thumb`, `checkbox`; no theme CSS.

*As built (S2b1, 2026-11-11):* rule 0: Bevy has no detail pane (plain nodes; `PointerEnter`/`PointerLeave` for hover);
CommonUI and most PC ports (Nixxes, Cyberpunk 2.0) show a right-side pane on focus/hover. `sf-options-pane` (right;
bottom-by-preset later): label, description, reason (while disabled), restart badge, "Default: <value>"; empty lines hidden.
Hovered row, else focused (`OptionsScreen::described`); hover never moves focus and alone reaches a disabled row's reason.

### 6. Framework settings shipped (built-in, owner `sf`)

Display (`Machine`): window mode (windowed / borderless / exclusive; `Confirm`, 15 s), monitor
(`options_from`), resolution (`options_from`, windowed/exclusive), vsync, frame cap, UI scale. Audio: as built.
Interface: theme, layout preset, text scale, reduce motion, high contrast (from ui.md). The game adds the
Graphics page (adapter) because what a feature is and costs is game-specific.

### 7. Screen flow v3 (2026-11-23, owner PP-4: "the whole flow of windows in the menu is wrong")

Diagnosis `../research/menu-flow-diagnosis-2026-11-23.md` (path:line there). The causes are structural:

- **Lower screens are never covered.** The stack sets only z-order and the input context (`sf_ui_bevy/src/router.rs`);
  every sub-menu is pushed on the same Menu layer and stays drawn, and it is translucent (`theme.css` rgba 0.78), so
  pause shows through options. Their click handlers don't check that they are on top
  (`options.rs:1304`, `pause_menu.rs:497`, `main_menu.rs:779`), so they light up and click behind options.
- **Windows size to their content** and re-centre (`widgets.rs:237-245`): hovering a row changes the description
  pane's text, the window grows or shrinks, and the rows slide under the pointer; value changes and tab switches
  do the same. Hover CSS only changes colour.
- Keybinds replaces the game's `Node` and lands top-left (`keybinds.rs:215`); long pages clip (no scroll); four
  copies of close-and-despawn in the game; option rows ignore `enabled_if`/`visible_if`.

The standard (UE CommonUI activatable stacks, Lyra's settings screen, Xbox XAG 112/113 for focus) and our fix:

- **The framework owns the lifecycle.** A screen record gains `covers: Below | Nothing` (default `Below` on the
  Menu layer, `Nothing` for HUD, toasts, modal dialogs). A covered screen is hidden (`Visibility::Hidden`) and not
  pickable; only the top non-modal screen and the modals above it are drawn and take pointer input. Handlers act
  only for the stack's input target. Pop despawns through one framework system (`DespawnOnPop`), replacing the four
  game copies. Modal confirm and keep-or-revert use `bevy_ui_widgets` `ModalDialog` + barrier.
- **Fixed window frame.** Menu window size comes from the layout preset (CSS `width`/`height`, a share of the
  viewport), never from content; the panel keeps today's translucent look (once covered screens are hidden it no longer shows
  another window through it; opacity is a look call for the owner); the description pane and value column reserve their space; the row list
  scrolls (bevy_ui `Overflow::scroll_y`). Hover and focus never change size, padding or border width; focus has its
  own indicator, always visible (XAG 112).
- **Options is one panel with page tabs** (Lyra): Gameplay, Display, Graphics, Audio, Controls (key bindings are
  this page, not a separate window), Interface, Accessibility, mod pages; footer bar Back, Reset page,
  Apply/Revert. Pause and main menu open it; it covers them. *As built (2026-12-23):* the order is data, `ui.option_page` records
  (`base/framework/records/option_pages.ron`: this list, with Advanced after Graphics), patched or added to by any mod; pages
  without a record follow in load order. Controls and Accessibility have a place but no settings yet, so no tab.
- **Rows read the record fields that exist**: `enabled_if`/`visible_if` with `disabled_reason`, `order`, `format`.
- Screens never replace a `Node` the game spawned; they style it.

Test rule (headless): after any push/pop sequence exactly one non-modal Menu screen is visible and pickable; a
window's layout rect is the same before and after hover, value change and tab switch.

*As built (2026-11-23, MF-1a..MF-6, owner check MF-1 confirmed):* `sf_ui` `Covers` (Menu `Below`, others `Nothing`),
`ScreenStack::is_covered/visible`; `sf_ui_bevy` PostUpdate chain `despawn_closed_roots` (`UiSeenOpen`, opt-out
`UiKeepWhenClosed`) -> `order_screen_roots` -> `hide_covered_roots` (`UiCovered`; Bevy picking already skips hidden nodes),
before bevy_ui layout; handlers gated by `sf_ui_screens::on_target`. Frame: `widgets::WindowFrame`/`framed_window`,
`OPTIONS_FRAME` 60% x 70% clamped 640x420..1280x900 (gone: options and key bindings are full screens since 2026-12-25, `ui-style.md`; game spawns bare roots, the screen owns the
`Node`), pane 280 px, value column 160 px, rows `Overflow::scroll_y` + `ScrollArea`. Options already had tabs (Q/E).
Footer [Key bindings][Reset page]..[Back], Reset asks with `widgets::Question`, `OptionsChange::Reset` -> store reset.
Rows honour `enabled_if`/`visible_if`/`order`/`format` (`OptionsModel::refresh`; phase and traits wait for
`set_condition_context`). Advanced page (`mw_exterior_bevy/src/advanced_page.rs`): rows generated from player-scope
switches at `cleanup`, choices incl. `custom` = preset decides; `SettingsStore::add_settings`. RPG screens settle on a
stack check (`end_closed_talk`). Open: phase/traits source, `log_scale`, preset pick clearing Advanced picks, two
strings not localized, `mw_controls_bevy` unused `bevy_ui` dependency.

*As built (MF-5, 2026-12-22; decided by the agents, owner to confirm):* Apply, Revert and the keep-or-revert countdown.
Compared with two shipped open-source games (behaviour only, no code taken): RBDOOM-3-BFG `ea29c006e84f`
(`neo/d3xp/menus/MenuScreen_Shell_Resolution.cpp`, `neo/framework/Common_dialog.cpp`: the new mode is set while its config
write is held back, `CVAR_ARCHIVE` cleared until accepted; a 20 s real-time dialog reverts) and 0 A.D. `61a3b9507d97`
(`gui/options/options.js`: per-option `timeout`, "Changes will be reverted in N seconds", Revert and Save in the footer only
enabled with changes, one yes/no question on closing with unsaved ones).
- **Staged in the screen, on trial in the store.** A `Confirm` row keeps `OptionRow::in_force` beside the shown value;
  `sf_ui_screens/src/options/apply.rs` puts the staged ones in the store itself (`SettingsStore::begin_trial`), so a game writes no
  code: it hears of an apply and a revert as `SettingChanged`; a keep changes no value and sends nothing.
- **One Apply, one answer:** everything applied together goes on trial for the longest `keep_seconds` and is kept or reverted together.
- **The store owns the countdown** (`sf_ui_bevy` `tick_setting_trial`, `Time<Real>`), so it ends on the old values with the screen closed
  too. `to_machine` / `to_profile` give the old value until Keep, which makes a crash or a quit during the trial safe.
- **Leaving** (Back, Esc, a tab) with staged rows asks "Leave without them?", No focused: Yes drops them, No goes to Apply. Two
  answers as in 0 A.D.; applying is not offered there, since it would start a countdown on the way out. Key bindings opens on top
  and leaves nothing.
- **Reset page** stages `Confirm` rows at their defaults and sends the others. A staged value shows in the `new` colour (row class `staged`).
- **Options given while running:** the record's own `options` first, then the list. Before the first list (or after an empty one) any text is
  accepted, since the file is read before the window exists; then a value not offered goes to the default, except one on trial.

*As built (S3, 2026-12-22; decided by the agents, owner to confirm):* the Display page: window mode, resolution, vsync. Compared with
OpenMW `5ce1fd460873` `apps/openmw/mwgui/settingswindow.cpp` (behaviour only): its resolution list is off, with a hint, in windowed
fullscreen (`onWindowModeChanged`), comes from the display's modes without doubles, and a new resolution asks first.
- **Borderless or windowed, no exclusive fullscreen:** winit 0.30.13 (`platform_impl/windows/window.rs:744`, `:761`) asserts that the
  mode change worked, so a refused mode would end the game instead of going back. Exclusive waits for a winit that reports it.
- **Resolution is the window's size**, in physical pixels, greyed out while borderless (as OpenMW). Offered: the monitor's modes and
  `ui.window_sizes` records, from 1280 x 720 up to smaller than the monitor, so the frame stays on screen. `auto` (default): the
  biggest listed size within 0.8 of the monitor. Both numbers are ours, in `framework/ui/display.ron`.
- **A size too big for the present monitor** (undocked, unplugged) acts as `auto` and stays chosen and listed, so it is back with the
  monitor. A window dragged to a size by the player is left alone, and that size is not saved.
- **Vsync is live:** on `Fifo`, off `AutoNoVsync`.
- **One step a frame** (`DisplayPlan`): the mode, then the size, since leaving fullscreen restores the old window. The first frame
  already has the saved window: it is set on the `Window` before winit creates it. `auto` gets its size once monitors are known.
- **Who reads the saved values:** the release start without a given resolution. Dev runs, benches and screenshots follow a row only when it
  changes. Not built: frame cap, UI scale (§6).

*As built (`sf.monitor`, 2026-12-23; decided by the agents, owner to confirm):* the choice of monitor. Compared with OpenMW
`5ce1fd460873` `apps/openmw/engine.cpp:732` `createWindow` (`screen`, a number SDL centres or fills; config file only, no row in
`settingswindow.cpp`) and Godot `1d0a6fe97e8e` `platform/windows/display_server_windows.cpp:2452` `window_set_current_screen` (a number
too; fullscreen covers the other screen, a window is clamped into it). Both take a number, which is another monitor after a replug.
- **Stored by name:** what winit 0.30.13 gives, the output on Windows (`\\.\DISPLAY1`, shown without the prefix) and Linux, the model
  on macOS. Monitors of one name are numbered from left to right on the desktop (`Twin`, `Twin #2`): that order stays over a restart
  while the desks do, the system's listing order needn't. Windows can give an output's name to another monitor after a change of
  ports; winit has nothing better (no EDID).
- **An absent monitor acts as `auto`** and stays chosen and listed (without its size), and has the window back once it is plugged in.
- **`auto`** moves nothing: the window opens on the primary monitor and stays where the player drags it. Going back to it (an
  unanswered trial too) returns the window to the monitor it was on before one was chosen, else to the primary.
- **A step of its own** in `DisplayPlan`: mode, monitor, size. A monitor with another scale resizes the window that arrives, so the
  size comes after. Until the system reports the window there, the page offers the sizes of the monitor it is going to.
- **At the start** the window opens on the primary monitor and moves in the first frame: `bevy_winit` 0.20.1 creates windows
  (`state.rs` `resumed`) before it lists monitors (`about_to_wait`), so no selection can name one earlier.
- **Greyed out with one monitor** by the first platform trait, `multi_monitor` (§4, `SettingsStore::set_trait`).
- Wayland lets no program place a window: there only Borderless goes to the chosen monitor.

## Industry comparison

| Engine/game | Has | Us |
|---|---|---|
| Lyra GameSettings | registry, edit conditions, dependencies, apply/revert, scalability presets | same model as records (§4); dependencies are conditions plus preset derivation |
| OpenMW Lua settings | mod pages/groups, renderers per type | `ui.setting` pages + `kind`; custom renderer hook later (Lua parked) |
| Nixxes PC ports, Cyberpunk 2.0 | live preview over paused game, descriptions, restart flags | §5; preview images and VRAM bar later |
| Windows / most engines | 15 s keep-or-revert on display change | §5 |
| Elden Ring (counter-example) | thin options, no per-action hold/toggle | we have hold/toggle (keybinds screen) |

Gaps (to `industry-audit.md` when built): no settings search yet, no benchmark, no preview images, no
per-save scope until saves carry settings.

## Build plan

Each is one slice with its test; F and V lines can run in parallel (different crates).

- **F1** `AppPhase` + `WorldAlive` in the framework; streaming and world setup gated; release start enters
  `Frontend` with no world; New game goes Loading → InGame. Test: headless phase walk, no world entities in
  Frontend.
- **F2** "Main menu" from the pause menu: teardown to Frontend. Test: the twice-round-trip count test (§1).
- **F3** Continue / Load from the front end (save location → Loading → apply). Test: headless load from Frontend.
- **F4** Loading screen (splash, progress). Test: shows in Loading, gone in InGame.
- **B1** Backdrop resolver + image backdrop + title image + menu music hook. Test: candidate order resolution.
- **V1-V3** video.md build plan; **B2** video backdrop once V2 lands; **I1** intro videos in Boot.
- **S1** `SettingDef` v2 fields, presets + derived Custom, conditions, machine scope (Bevy-free `sf_ui`, exact
  tests). Includes the `bevy-settings` evaluation.
- **S2** Options screen v2 (widgets, description pane, footer, apply/revert, keep dialog, reset page).
- **S3** Display settings live (window mode, monitor, resolution, vsync, frame cap) with the countdown.
- **S4** Graphics page (game adapter): preset + per-feature settings, `Restart` first; each later conversion to
  `Live` is its own logged slice. *As built (tunables T5d, 2026-11-16):* the page is the preset drivers only (overall +
  8 `sg.*` groups, owner: groups only), all live (the tunables' presets, not `ui.setting_preset` values), `Machine`
  scope, "Applies after restart" on rows writing `Restart` tunables; choices step over `custom`. Per-feature rows: later.
- **S5** Interface and accessibility pages wired to `UiSettings`.

Screen flow v3 (§7; 2026-11-23, before S2b-S5 continue):

- **MF-1** (built) `covers` on screen records; covered screens hidden and not pickable; handlers gated on the input target;
  one framework despawn on pop (game copies removed). Test: push/pop sequences leave one visible non-modal screen.
- **MF-2** (built) fixed window frame from the layout preset, reserved pane and value column,
  scrolling row list. Test: window rect unchanged across hover, value change, tab switch (headless layout).
- **MF-3** (built: tabs existed, keybinds framed MF-3b, footer MF-3c) options as one tabbed panel (`TabList`), keybinds as the Controls page (no `Node` replacement), footer
  bar (Back, Reset page). Test: tab switch keeps focus and rect; Back from a page returns to the opener.
- **MF-4** (built) rows read `enabled_if`/`visible_if`/`disabled_reason`/`order`/`format`. Test: conditions, exact.
- **MF-5** Apply/Revert + keep-or-revert dialog (`ModalDialog`), then S3 display settings on it.
- **MF-6** (built) Graphics > Advanced: player-scope feature switches with cost class ([feature-switches.md](feature-switches.md);
  only if the owner wants per-feature rows for players).

## Owner answers (2026-11-11)

1. Video decoder: pure-Rust Bink first (video.md).
2. Intro logos: **first launch only** (`sf.intro_videos` = `first_launch` default, `always`, `off`), skippable.
3. Order: **front end first** (F1-F4, B1), then video (V1-V3, B2, I1), then options (S1-S5), then textured art.
