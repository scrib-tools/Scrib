# Game UI

Status: design complete (2026-10-11), owner decisions below; framework (U1-U2), inventory and keybinds logic
(U5, U6) and the stock screens built 2026-10-18 to 10-25: "As built" at the end, which wins where it differs.
Crates: `sf_ui` (Bevy-free: records, registry, view-models, list models, keymap, Fluent), `sf_rpg_ui`
(Bevy-free RPG screen view-models: dialogue, journal), `sf_ui_inventory` (Bevy-free inventory logic),
`sf_ui_bevy` (runtime, layers, input router), `sf_ui_css` (bevy_flair integration and stylesheet composer,
isolated on purpose), `sf_ui_screens` (widget kit and stock screens); not built: `sf_ui_lua` (Luau bindings,
part of `sf_script`'s API surface), `sf_devui` (dev tools only).
History (research R1-R5, as-built logs U1a-U2, U5, U6, dialogue view-model detail, industry table, closed
questions): [archive/ui-history.md](archive/ui-history.md).

<!-- agent-summary -->
> **Agent summary (2026-10-26).** Status: framework (U1-U2), inventory and keybinds logic (U5, U6) and stock screens built; pause menu and options screens wired in the game 2026-10-26; ROADMAP 2.2 open (8-piece frames, inventory icons, theme hot reload). Designed, not built: `sf_ui_lua`, `sf_devui`.
> Crates / key types: `sf_ui`, `sf_rpg_ui`, `sf_ui_inventory`, `sf_ui_bevy`, `sf_ui_css` (bevy_flair), `sf_ui_screens` (dialogue, journal, inventory, keybinds, HUD, `SaveLoadScreen`, `PauseMenuScreen`, `OptionsScreen`); `UiScreenRoot`, `UiSettings`, `InputMode`.
> Decisions: two themes and two layout presets over one view-model ("Owner decisions"); modder styling is CSS via bevy_flair; Bevy first, Feathers dev-only ("Stack decision").
> Read next: "As built: current state" (wins on conflicts); "Stack decision" for crate choices; "Interfaces" for types.
<!-- /agent-summary -->

## Goal

A game UI that is good on day one and stays good under mods. Concretely:

- **Moddable like the rest of the framework.** Stock screens are built with the same public
  API mods use. Mods add screens, replace screens, inject widgets into named slots, restyle
  with CSS in load order, and declare settings that the framework renders. Nothing privileged.
- **Two looks, two layouts, one data layer.** Themes and layout presets are data over shared
  view-models, switchable live (owner decisions 1-2).
- **Gamepad-complete everywhere**, with no virtual cursor, and **mouse-and-keyboard-dense on
  PC** (sortable, searchable lists), with instant input-device switching.
- **Scalable, localizable, accessible**: crisp text at any scale, 200 % text without loss,
  Fluent strings, bidi, AccessKit, high-contrast and reduce-motion options.
- **Cheap**: virtualized lists, fine-grained updates, per-mod UI time in `sf_diag`.

Non-goals: dev tools (separate `sf_devui`, egui); a general HTML engine; game-specific screens
or art (content packs supply them, see `bevyrrowind/docs/specs/ui-adapter.md` for the first).

## Owner decisions (2026-10-11)

1. **Look: ship both themes from day one.** A game-flavoured theme supplied by the content
   pack (parchment, bronze frames, a period display face tuned for modern readability) and a
   modern minimal theme. A theme is data, swappable live.
2. **Layout: both presets** over the same view-models. *PC-dense*: lists with columns,
   optional draggable classic windows, mouse first. *Controller-first*: full-screen tabbed
   screens. Both are gamepad-complete.
3. **Modder styling is CSS, via `bevy_flair`**, layered by mod load order (R2b). This replaces
   the draft's own `ui.style` records.
4. **Timing: spec now, build at M5** (Lua), on `.bsn` scene files once Bevy 0.21 ships them.
   No UI code before M5.

## Canonical technique

Retained ECS UI (bevy_ui) organized like **Unreal CommonUI** (dev.epicgames.com, "Overview of
advanced multiplatform user interfaces with Common UI" and "CommonUI input technical guide"):
layers (HUD, menu stack, modal, notification, tooltip); **activatable widgets** in stacks, where
input routes only to the top-most active widget and falls back to the next layer when it
closes; per-screen input configs; action bars with platform glyphs; style data assets.
Data flows **MVVM** (XAML/NoesisGUI bindings; UE5's UMG Viewmodel plugin): game systems write
view-models, screens bind to them, screens never query gameplay state. Styling is **CSS with
cascade layers** (W3C CSS Cascade 5 `@layer`), which is exactly "later mods override earlier
ones without replacing them". Behavior comes from headless widgets (bevy_ui_widgets,
controlled pattern), focus from bevy_input_focus.


## Research findings

Full findings (2026-10-11) in [archive/ui-history.md](archive/ui-history.md#research-findings): R1 Bevy
0.20 native, R2 crates, R2b bevy_flair, R3 toolkits outside Bevy, R4 what players and modders hated and
loved, R5 controller-first and readability lessons. The design below keeps what they taught.

### R2b. bevy_flair: licence, limits, fallback

Binds the mod contract ([full text](archive/ui-history.md#r2b-bevy_flair-licence-limits-fallback)).
- **Licence**: `MIT OR Apache-2.0`; its Servo dependencies (`cssparser`, `selectors`, ...) are MPL-2.0,
  allowed unmodified (owner, 2026-10-11), contained in `sf_ui_css`.
- **Limits**: one stylesheet per entity, no global sheets (we compose one per layer root); `!important`
  ignored; no `var()` fallback; no `%` + `px` `calc()` until Bevy's `Val::Calc` (#25653); no custom media
  features, so presets and input mode are root classes/attributes.
- **Fallback**: the mod contract is *the CSS subset and property names documented here*, not flair's API;
  flair types never leave `sf_ui_css`. Lagging flair → a `[patch]` fork; abandoned → `sf_ui_css` on
  `cssparser` + `selectors` (or `lightningcss`), mod files untouched.
- **Buttons and states** (uipolish 2026-10-25): every `bevy_ui_widgets::Button` gets the class `sf-button`
  and picking's `Hovered` (required component, `sf_ui_css`), so themes style `:hover`, `:active` (the widget's
  `Pressed`) and `:focus-visible` (`InputFocusVisible`: on for pad and arrow-key navigation, off once the mouse
  is used, `sf_ui_bevy` device/nav). The code focus ring (`ScreenColors::focus_ring`) follows the same rule;
  a theme that shows focus itself says so (`shows_focus`) and has none.

## Stack decision

1. **Bevy first**: bevy_ui, bevy_ui_widgets, bevy_input_focus + `AutoDirectionalNavigation`,
   bevy_picking (span-level text picking), bevy_text (parley), bevy_a11y, BSN (`.bsn` assets
   when 0.21 ships).
2. **Feathers: dev tools only** (its docs say so).
3. **Crates**: `bevy_flair` for styling (decision 3; MPL caveat, R2b), inside `sf_ui_css`.
   `fluent-bundle` for strings. `bevy_enhanced_input` 0.27 for actions (chosen 2026-10-18,
   Open questions 4). Evaluate `bevy_ui_anchor` in the slice (0.13.0, MIT, declared in the root manifest and
   compile-checked on our Bevy 0.20.1 2026-11-30, UP-6; not wired; Bevy `bevy_ui` + `bevy_window` + `bevy_log`).
   `bevy_egui` + inspector for dev UI only.
4. **Own** (no crate does these on 0.20): screen registry and layers, input router, extension
   slots, view-models and list models, virtualized list, glyph prompts, stylesheet composer,
   settings registry, Luau bindings. bevy_hui/haalka/lunex overlap BSN or replace bevy_ui.

## Data model and moddability

All UI content comes through `sf_vfs` / `sf_records` / `sf_mods` (everything is a mod).

- **Theme** record `ui.theme`: id, display name (Fluent key), stylesheet entry
  (`ui/themes/<id>/theme.css`), font family lists with fallbacks, icon set, sound set,
  supported presets. Tokens are **CSS custom properties** on `:root` (`--color-surface`,
  `--font-body`, `--space-2`, `--radius`, `--sound-confirm`), so a mod changes a token with
  one CSS rule. Accessibility token sets (high contrast, colorblind) are theme sub-sheets.
- **Preset** record `ui.preset`: `pc_dense` and `controller` built in; root class
  (`.preset-pc` / `.preset-controller`), stylesheet entry, density defaults, whether classic
  windows are allowed. Screens may carry a per-preset layout; otherwise one layout restyled.
- **Stylesheets** (CSS, decision 3): a mod lists its sheets in its manifest
  (`[ui] styles = ["ui/<mod>/style.css"]`). The composer (`sf_ui_css`) serves one generated
  root sheet per (theme, preset, mod set) through an asset source, e.g.:

  ```css
  @layer sf, preset, theme, mods, user;
  @import "ui/sf/base.css" layer(sf);
  @import "ui/presets/pc_dense.css" layer(preset);
  @import "ui/themes/classic/theme.css" layer(theme);
  @import "ui/better_inventory/style.css" layer(mods.better_inventory);  /* load order */
  @import "ui/hud_tweaks/style.css" layer(mods.hud_tweaks);
  @import "user/ui.css" layer(user);   /* the player's own overrides, last */
  ```

  Later layers win, as load order does. Every import is layered, so no mod escapes into the
  unlayered (strongest) cascade. A mod may still replace a whole file by VFS override; the
  mod manager shows both kinds. Flair's per-rule errors are reported with the owning mod
  (layer name → mod id) in the mod manager and `sf_diag`.
- **Screen** records `ui.screen`: id, layer, input context, pause policy, supported presets,
  window capability (PC classic windows), implementation (`.bsn` asset, registered Rust
  template, or Lua entry), view-model kinds it binds. Mods **add or replace** screens.
- **Extension slots**: named anchors in stock screens (`hud.top_right`,
  `inventory.columns`, `item_tooltip.after_stats`, `dialogue.topic_actions`); contributions
  ordered by load order, then priority. `#Name` ids are unique per scene scope (fixes MWSE).
- **Columns** records `ui.column`: list column definitions (header key, width, sort kind,
  value source: a view-model field or a Lua function), so SkyUI-style columns are data.
- **Layout files**: `.bsn` through sf_vfs once 0.21 lands, loaded with an allowlist of
  UI-safe component types; a mod's layout patch stacks on the base scene with BSN field
  patching.
- **Settings registry** (MCM equivalent): settings as records (key, type, default, range,
  Fluent label, page/group, which mod), rendered by the framework; values saved per profile.
- **View-models**: typed data that game systems (Rust or Lua) write and screens read
  (Interfaces). List models have stable keys, so sorting/filtering never rebuilds rows.

## Interfaces

Sketch for the M5 slice, updated to the code where "As built" says so; other names are provisional.

```rust
// ---- sf_ui (Bevy-free) ----
pub enum Layer { Hud, Menu, Modal, Notification, Tooltip }      // fixed order, bottom to top
pub struct ScreenDef {
    pub id: ScreenId, pub layer: Layer, pub input: InputContextId,
    pub pause: PausePolicy, pub presets: PresetSet, pub windowed: bool,
    pub implementation: ScreenImpl,        // Bsn(VfsPath) | Template(TemplateId) | Lua { mod_id, entry }
}
pub struct SlotContribution { pub slot: SlotId, pub mod_id: ModId, pub priority: i32, pub content: ScreenImpl }

/// Built once per mod set from records, in load order; replacements resolved; conflicts reported.
pub struct UiRegistry { /* screens, slots, columns, settings, themes, presets */ }
impl UiRegistry {
    pub fn build(records: &RecordDb) -> (Self, Vec<UiConflict>);   // record sources are mods in load order
    pub fn screen(&self, id: &ScreenId) -> Option<&ScreenDef>;
    pub fn slot(&self, id: &SlotId) -> &[SlotContribution];        // already ordered
}

/// MVVM; not `Reflect`, so `sf_ui` stays Bevy-free. Lists are keyed.
pub trait ViewModel: Send + Sync + 'static {
    const KIND: &'static str; fn fields() -> &'static [&'static str]; fn field(&self, name: &str) -> Option<UiValue>;
}
pub struct ListModel<K, T> { /* keyed rows, version, sort + filter descriptors */ }

// ---- sf_ui_bevy ----
#[derive(Resource)] pub struct UiSettings {                  // live; change = restyle, no respawn
    pub theme: ThemeId, pub preset: PresetId,
    pub text_scale: f32,
    pub high_contrast: bool, pub reduce_motion: bool, pub classic_windows: bool,
}
#[derive(Resource)] pub struct InputMode(pub Device);       // Kbm | Gamepad; root attribute `input`
pub struct UiCommands<'w, 's> { /* push/pop/replace screen on its layer, open window, focus */ }
// Bindings inside templates: `Bind::text("item.name")`, `Bind::list("inventory.items", row_template)`.
// Router: the top active screen of the highest input-taking layer gets actions (CommonUI rule).
// Systems run in `UiSystems::{ApplyScriptCommands, Bind, Layout}`, after camera/transform
// propagation and before bevy_ui layout, so script-driven and world-anchored UI is same-frame.

// ---- sf_ui_css ----
// Composer asset source + FlairPlugin; root sheet handle on each layer root's `Styled`.
// Root classes: preset-*, theme-*, a11y flags; attribute `input=kbm|gamepad`.
```

Luau surface (`@sf/ui`; placeholder until `sf_script`'s API rules apply, `api_version`-gated; Lua is
parked): slot contributions and columns (`ui.slot(..):add`), elements from scenes with fine-grained setters
on their handles (no tree re-diff), virtualized lists, settings pages, screen replacement, UI events and
synchronous text measuring. Sketch: [archive](archive/ui-history.md#luau-surface-sketch-from-interfaces).

Handles are generational and become invalid when their element dies. A mod mutates only
elements it created and slots it fills; UI code can't trigger gameplay actions except through
the curated API (WoW's lesson). Per-mod UI time goes to `sf_diag`.

## Input

Named UI actions (navigate, confirm, back, tab prev/next, context 1-4, open menu, open map)
with KBM and gamepad defaults; **all rebindable, including menu open** (Elden Ring lesson).
No virtual cursor: drag-and-drop has a focus equivalent (pick up, place), text entry has an
on-screen keyboard ([pad-typing](pad-typing.md)) and default names, held directions repeat. The last-used device switches
glyphs and focus visuals within the frame; it never swaps layout (BG3 lesson). Classic windows
on gamepad: shoulder buttons cycle open windows, the d-pad moves inside one.

**Scrolling by stick** (decided by the agents, owner to confirm). `scroll_stick` (right stick) moves the open screen's content and
leaves the focus where it is, `ui.scroll.stick_speed` times the visible height a second at full tilt, in real time. When several parts
have more than they show, a text goes first (nothing in it takes focus, so nothing else can reach it), then the list that holds
the focus, then the first. A map pans under it in both directions. The next step of the d-pad brings the focus back in view.

**Line of keys** (`ui.legend.enabled`, on). One line at the bottom left of the open menu names its keys, or the pad's buttons, and what they do in
its present state, a trade's count dialog for one; a button that does nothing now is left out. The glyphs come from the live keymap and the
pad's family, so a rebind shows at once; the words are the screens' own labels, localized. A click on a hint does what its key does (`UiActionPress`), so a
screen needs no Back button. By mouse and keys "Select" is left out. No line over play or while an input is captured. A screen whose footer names its verbs already gives no list,
nor does the classic main menu, whose buttons stand at the bottom.

**Keybinds screen (U6).** One keymap holds the UI actions and whatever a game registers
(gameplay context), each with slots per device (keyboard/mouse, gamepad), defaults and the
scopes where it is live. The screen lists rows per context and device, captures an input for a
slot, flags conflicts per scope (with explicit exemptions such as Esc for back and menu open),
asks swap / unbind / keep both, resets an action, a context or everything (per device or all),
and saves only what differs from the defaults to the profile. Confirm, back, menu open and the
d-pad/arrows are rebindable but never left unbound on a device (no lock-out). Glyphs follow the
last-used pad's family (Xbox, PlayStation, Nintendo). Model: UE5 `EnhancedInputUserSettings`
(player-mappable keys in slots, `ResetMappingToDefault`/`ResetKeyProfileToDefault`, a failure
reason on `MapPlayerKey`) and Unity Input System binding overrides (defaults stay, only
overrides are saved; the rebinding sample offers swap on duplicates).

## Presets, theming, scaling, localization, accessibility

- **PC-dense**: lists with columns, sort, search, category tabs, compare; hover tooltips;
  optional classic windows (several open at once, draggable and resizable, geometry saved per
  screen). **Controller-first**: full-screen screens with tabs, larger rows, action bar,
  focus-driven tooltips. Default preset from the device at first launch; switchable live.
- **Text size, as built 2026-12-23** (decided by the agents, owner to confirm): `ui.size.text` (0.75 to 1.5 in quarters, a slider in
  percent, Options > Interface > Text size) goes on every text in one pass (`sf_ui_bevy/src/text_size.rs`), whoever wrote its
  font and in whatever unit. It is lent after the sheets and taken back in `First`, so code and sheets only see a text's own
  size; no widget multiplies by itself. `RemSize` follows, for boxes that hold text. At 1 nothing is written. The interface scale (`UiScale`) is a separate option, not built.
- **Boxes for text, as built 2026-12-23**: lengths of windows, columns and message boxes are `widgets::text_px` (rem), exact at 100 %. The clip test
  (`sf_ui_screens/src/tests_sizes.rs`, table `demo::sizes`, check `demo::clip`) runs every screen at 75, 100, 125 and 150 % on 1920x1080 under a
  made-up 20 px sheet. Left on its list: names in the item windows' cells (the tooltip has them whole), the journal's tabs, filters and
  page text, the sheet's description, the creation screen's name field. Not run yet: the game's sheets, 1280x720.
- The aim: layout in `Rem`/`Em`; root size = reference (1080p) × UI scale × text scale; separate HUD,
  menu and text scales. Defaults meet XAG 101 (18 px PC, 26 px controller preset); every screen
  lays out at 1280×720 with 200 % text (a test). Icons mipmapped.
- **Role classes** (2026-11-11, `widgets::role`): after its part name a stock part may carry `sf-window` (a
  screen's main framed panel, modals, popups), `sf-box` (a framed area inside: lists, panes, text areas) or
  `sf-framed` (a button drawn with a frame; bare text buttons: topics, rows, tabs, have none), so a theme frames
  every window with one rule. Helpers `part_as`, `panel_as`, `framed_button`; state rewrites keep the role.
  Reuse: the BEM/utility-class idiom; OpenMW assigns one frame skin per widget role. Gap: frames draw at image
  pixels (1 px = 1 logical px), so an HD pack's thicker pieces draw thicker (pixel density, follow-up).
- Fluent strings; parley bidi + `complex_script_segmentation`; RTL mirroring later.
  `bevy_fluent` 0.16.0 (MIT/Apache) is declared in the root manifest, not wired (UP-6, 2026-11-30): it compiles on our
  Bevy 0.20.1 but carries `fluent-bundle` 0.15 (a second copy beside our direct 0.16) and the deprecated `serde_yaml`
  (advisory: `unsafe-libyaml` unmaintained), so adopting it needs both resolved; the direct `fluent-bundle` path stands.
- AccessKit roles from headless widgets; high-contrast and colorblind token sets;
  reduce-motion turns off transitions and animations (root class); screen-reader pass with
  Narrator.

## Screens

Framework (generic, data-driven): main menu shell, settings + keybinds + mod settings, **mod
manager with the sf_records conflict report and CSS errors**, save/load, HUD shell with slots,
inventory/container/barter (columns, search, categories, compare), dialogue, journal/quests,
map, stats (derived values with explanations and before/after deltas), spell list, loading
screen, notifications, message boxes (modal with buttons, or timed). Content pack: themes,
fonts, icons, column definitions, game-specific screens.

**Dialogue hyperlinks**: topic words are `TextSpan`s with click/hover observers (R1). For
gamepad, a link cursor moves through links in reading order using `run_geometry` bounds, and
shows focus with `TextBackgroundColor`; the topic list beside the text is a normal focusable
list, which is also how screen readers reach links (spans have no AccessKit nodes).

**Books, scrolls and notes**: rich-text documents and pagination are in [ui-text.md](ui-text.md).

**World-space UI**: nameplates, markers and prompts are screen-space nodes anchored to
entities, positioned in `UiSystems` after transform propagation (same frame); diegetic surfaces
render UI to a texture (`UiTargetCamera` on an image, `ViewportNode` picking).

## Dev UI

`sf_devui` (bevy_egui, inspector, Feathers, bevy_dev_tools) behind the `dev` feature, never a
dependency of game UI.

## Performance and compile time

Budgets (to calibrate at M5): HUD ≤ 0.5 ms CPU, heavy menu ≤ 1 ms CPU, UI GPU ≤ 0.3 ms at
1440p, all HUD Lua ≤ 0.2 ms, style recalculation 0 ms when nothing changed; a 1,000-item
inventory scrolls at full frame rate (virtualized, ~40 live rows). OpenMW for comparison:
9.8 ms for 1,028 widgets. Crate split follows §8b: `sf_ui` Bevy-free; `sf_ui_css` holds
flair and the Servo CSS crates so they compile once and leave other crates untouched;
`sf_ui_screens` changes often and has few dependents. No `bevy_feathers` in game crates.

## Milestone and first vertical slice

**M5** (Lua), on `.bsn` files once Bevy 0.21 ships them (PR #26043). Slice: data-driven HUD
(bars, notifications) + virtualized inventory (1,000 synthetic items, sort/search/tabs,
tooltip slot) + settings with mod settings + message box; both themes and both presets,
swapped live; gamepad-complete with repeat and rebinding; 100-200 % scale live; CSS and Lua
hot reload; AccessKit checked with Narrator; `sf_diag` gates. Done when a theme mod, a CSS
patch in its own layer, and a Lua mod adding an inventory column work together in both presets.

## Verification

Headless tests: registry build, screen replacement, slot order, composer output (layer order
= load order), CSS error attribution to mods. Screenshot tests per theme × preset × scale
(100 %, 200 % text at 1280×720). An `sf_diag` scenario with the inventory open and scrolling.
A gamepad-only pass over every stock screen. Hot-reload test: edit a mod's CSS, see it apply.

## As built: current state

What the code does where it differs from the sketches above. Details, tests and measurements:
[archive/ui-history.md](archive/ui-history.md) ("As built (U1a)" to "As built (U2)", "As built (U5)",
"As built (U6)", "Dialogue window view-model").

- **Records** `ui.screen`, `ui.slot` (one contribution each), `ui.column`, `ui.theme`, `ui.preset`,
  `ui.setting` are serde record kinds; the owner is the mod whose define a value is based on.
- **Slot and column order: priority, then load order** (not load order, then priority).
- `ListModel` has per-row versions, stable sort, filter and `window()` for virtualization.
- **Router** (`ScreenStack`, Bevy-free; `sf_ui_bevy`): one `bevy_enhanced_input` context entity per
  input context id at `UI_CONTEXT_PRIORITY` (2^16), only the input target's active; every UI action
  consumes its input and requires a reset; HUD contexts carry only `OpenMenu`/`OpenMap`. It runs in
  `PreUpdate` before `EnhancedInputSystems::Prepare`. Confirm triggers `bevy_ui_widgets::Activate`.
- **Navigation**: Bevy's `AutoDirectionalNavigator`, limited to the target screen's focusables;
  focus is remembered per screen; held directions repeat (0.4 s, then 0.08 s). `InputMode` follows
  the last-used device within the frame.
- **Profile**: settings and rebinding persist in the `sf_mods` profile (`[bindings.<context>]` with
  our text input names), written when no menu takes input or on exit. Fluent files are
  `l10n/<locale>/<mod id>.ftl`, attributed to the mod that ships them. `UiCommands` refuses a
  screen that doesn't support the active preset.
- **CSS** (`sf_ui_css`, bevy_flair 0.9.0): layer names are flat `mods-<load position>-<id>` (flair
  parses one identifier per layer), content is imported from the named asset source
  `sf_ui_content`, screen roots carry the preset/theme/a11y classes and `input=kbm|gamepad`, and
  each sheet is also probed alone to attribute errors to their mod (`UiCssReport`). Hot reload
  needs no extra code.
- **Built-in settings** (2026-10-22): framework settings without records, like the presets (owner `sf`,
  values in `[settings.sf]`): the audio page's volume slider and mute per bus (`AUDIO_BUSES`,
  `audio_volume_key`/`audio_muted_key`; audio.md "Volume mixer"). A record with a built-in's id retunes it.
- **Not done yet**: `UiSettings` isn't fed from `ui.setting` values; Lua (parked). (The game app now calls
  `insert_from_profile`; U6 added PlayStation/Switch glyph names.)

### Themes from mods

As built 2026-12-22 (decided by the agents, owner to confirm). A mod adds a theme with a record and a sheet, no code:

```ron
define(kind: "ui.theme", id: "dusk", value: (name: "Dusk at sea", stylesheet: "ui/dusk/theme.css", based_on: "the_games_theme"))
```

- `based_on`: the base's sheets first, then this one's, all in layer `theme`; high contrast sheets after all of them. The root
  class is the picked theme's only (`theme-dusk`).
- `shows_focus`: the sheet lights the focused part, so no framework ring; not said: as the base, else the ring.
- `styles_loading`: the sheet draws the loading screen too (`.sf-loading*`); not said: as the base, else its plain look.
- `ui.theme.active` holds the pick, live. The game names its own with an `sf.tunable` record. An unknown id shows the game's own,
  stays stored and is offered as "(not installed)".
- A mod's `[ui] styles` sheets lie over every theme. Not read yet: `fonts` (it would repaginate books), `icons`, `sounds`, `presets`.

### Frame sets

The pictures around windows, boxes and buttons are the player's choice apart from the theme (2026-12-25; owner's words, comparison and reuse check: the game's spec `ui-golden.md` "Frame sets").

```ron
define(kind: "ui.frames", id: "driftwood", value: (name: "Driftwood", folder: "ui/frames/driftwood", prefer: 1, strip: true))
```

- `folder`: the pieces, by the names the game gives them; the game makes one sheet per set from it. `strip`: the set also draws the focused line.
- A theme takes part by a sheet whose path holds `{frames}`: the id of the set in use stands there. No set: the sheet is left out.
- `ui.frames.active` holds the pick, live; `default` is the set with the highest `prefer` (the later one of two equals), and so is an id no record has, which stays stored.
- The list for a choice is `ui.frame_sets`.

### HUD layout

The HUD's parts stand where a layout puts them (2026-12-22; the player's file, the setting and the edit mode by keys and pad 2026-12-23; not yet: its mouse, its pause menu entry).

- **Records.** `ui.hud_part` (id = the one on the part's node; `label`, `shows`, `place`, `sample`, `move`, `resize`; `framework/records/hud_parts.ron`)
  and `ui.hud_layout` (`parts`: part id to place). A place is `(anchor, offset, scale, opacity, shown)`, each optional. `anchor`
  is one of nine points, the screen's and the part's own; `offset` goes inwards from it in 1/1080 of the screen's height, at an
  edge from the margin `ui.hud.safe_pct`. An offset no layout and no record gives an anchor counts from where the part stands by
  itself (its own insets, whatever unit), inwards from the side it hangs on. Settled per field: the player's layout, the chosen one, the part's record.
- **Nothing said, nothing written** (`sf_ui_bevy/src/hud_layout.rs`): node, transform and colours stay as code and theme have them.
- **Place**: absolute insets, written after the theme and before Bevy's layout, kept on the screen by last frame's size; scaled by
  `UiTransform` about the anchor. What others write to those fields meanwhile is kept for the reset.
- **Opacity**: colours multiplied in `Last`, put back in `First`. Bevy 0.20 extracts a node again only when a component of it
  changed, so a change of the opacity is reported once. `Never` is opacity 0; `Display` and `Visibility` stay the part's own.
- **The player's own** lies beside the profile, `<profile>.hud.ron`: one layout in the words of the record files, so its text in a
  `define` is a mod's layout. Written only when the player keeps one, whole (temporary file, then rename). A file that does not
  read changes nothing and stays; keeping a new layout moves it aside (`<profile>.hud.broken.ron`, then `broken2`).
- **Setting `ui.hud.layout`**: the arrangement under the player's own, `default` (needs no record) or a `ui.hud_layout` id. `label` is
  the option's text. A pick whose mod is gone stays stored and in the list, marked; the game's own shows meanwhile.
  The player's own stays on top when another arrangement is picked (decided by the agents, owner to confirm).
- **A part a record makes** (2026-12-23): `shows` draws something the game has: `Mark(id)`, `Bar(id)`, `Text(key or text)`,
  `Image(VFS path)`. The mark or bar leaves the common column, also while a layout hides the part. Gone while its mark or bar is not
  up. Classes: `.sf-hud-part.hud-tide` for `hud.tide`, inside it the usual `.sf-hud-mark.<id>` and `.sf-hud-bar.<id>`, `.sf-hud-text`,
  `.sf-hud-image`. It always has a place: without an anchor top left, and `move: false` or `resize: false` keep the record's own.
  Records reloaded live add and remove it. `shows` belongs under a new id: on a part code draws it adds a second node.
- **Edit mode** (2026-12-23, `sf_ui/src/hud_edit.rs`, `sf_ui_screens/src/hud_edit.rs`, screen record `hud_edit`): a full screen over
  the HUD, which stays in view. A box per part, as drawn or as large as `sample`, with its name when it is empty or hidden. Rows: part, size, opacity, shown; reset part,
  reset all (asks), undo, keep, back (asks when changed). Q E / bumpers pick a part, confirm takes hold and lets go, the directions
  move it (`ui.hud.step`, held `ui.hud.step_fast`), R / Y resets it, T / LT shows the grid. Mouse: a press
  picks, a drag moves and lines up (`ui.hud.snap_px`: safe edges, middle, other parts, then the grid while it shows; the keys never
  jump), the wheel over a part scales it, a press beside the parts lets go. The game opens it from the pause menu. The HUD shows the draft at once, only
  Keep writes; any other end puts back what was. A value equal to the default is left out, so a later default reaches the player.
  (decided by the agents, owner to confirm:) the panel stands at the edge away from the picked part and goes while one is moved;
  a moved part hangs on the nearest anchor, offsets in tenths of a unit; Keep that cannot write stays open and says so.
- **One more part or layout needs:** a file for a layout, a new default or a part that shows what the game has; a new kind of
  value needs its node (`HudPart`) and a record.
- **Decided by the agents, owner to confirm:** the enemy bar over a head, the crosshair and the mark on a locked target can only
  be faded, the mark with the crosshair; a record or layout that names an anchor without an offset starts at offset 0, for an offset
  from another anchor means nothing; a layout may go into the safe margin with an offset below 0; a part with a width of its own
  (the quest line, the boss bar) keeps it, only full-width rows shrink to their text.
- **Limits:** large scales draw soft text (glyphs are rasterised unscaled); UI materials are not faded (no part has one); a
  mod's `.ftl` is not read by the game yet, so its labels and texts are the text itself; a
  patch cannot reach one part inside a `ui.hud_layout`, for the dot in its id splits the path: define the layout again.

### Fallback fonts (BG-427, 2026-12-22)

A sign the text's own font lacks is drawn from another font, for every theme and every text, with nothing said in the
theme. `parley` picks the font per letter cluster: the style's families, then the collection's fallback list for the script
(0.11 `shape/mod.rs` `FontSelector`; it also asks the Han list for any script, `fontique` `collection/query.rs`
`set_fallbacks`). Bevy 0.20 turns system fonts off and never fills that list, so it was empty. `sf_ui_bevy`
`font_fallback.rs` fills it from `FallbackFonts` through Bevy's public `FontCx`; no fork.

- **Which fonts:** every font file in `framework/ui/fonts/fallback/` of the VFS (`sf_ui_css::FALLBACK_FONT_DIR`), by name; no other files (Bevy then drops the folder). One more (say, for
  Chinese) is one more file, a mod's too. The framework ships DejaVu Sans 2.37: Bevy's built-in font is ASCII only (95
  signs) and could not serve. OpenMW ships a DejaVu font beside Mystic Cards as well
  (`components/fontloader/fontloader.cpp`, tag `openmw-0.49.0`). (decided by the agents, owner to confirm)
- **Not system fonts** (`bevy_text/system_font_discovery`): the picture would differ per machine.
- A theme that wants its own second font still lists it: `font-family: "A", "B"`.

### Stock screens (`sf_ui_screens`, U3-U4, 2026-10-22 to 10-25)

Widget kit (parts carry `Name` + `UiPart` + `UiClass`; buttons, panels, value bars, `ScreenColors`,
`ScreenLabels`, whose words come from Fluent by the table in `stock_words.rs`) and `KeyedChildren` (keyed reconciliation of view-model rows into child entities). Screens:
dialogue, journal ([journal-ui.md](journal-ui.md)), inventory (virtual icon grid, drag and drop, split
dialog, compare tooltips; `InventoryEvent` intents), keybinds, HUD (value bars, compass slot, crosshair, use
prompt). A game spawns a `UiScreenRoot` with the screen's component and pushes its id; screens whose
view-model owns focus carry `UiOwnsFocus`. Save/load (2026-10-25): `SaveLoadScreen` over an app-filled
`SaveLoadModel` (mode, `SaveEntryView` rows: id, order, title, subtitle, reason, thumbnail, damaged; no
`sf_save` dependency), listed newest first, "New save" on top in save mode with the app's generated name (typed
names wait for router text capture); focus selects, confirm runs load / save, overwrite and delete ask first
(cancel focused), Context1 deletes; choices go out as `SaveLoadEvent`, Back closes. Pause menu (2026-10-25):
`PauseMenuScreen` over an app-filled `PauseMenuModel` (`PauseEntry { choice, enabled }`, `PauseChoice` Resume, Save,
Load, Options, Quit; default all five enabled); focus starts on Resume, navigation skips disabled entries (class
`disabled`); Quit asks yes/no first (No focused; the question widget is shared with save/load); choices go out as
`PauseMenuEvent`; Back = Resume, which closes the screen. Its `ui.screen` record declares `pause = "WhileOpen"`, so
`ScreenStack::pauses_game` drives the app's pause. Options (2026-10-26): `OptionsScreen` over
`OptionsModel::from_settings(registry, store, localizer)`: `ui.setting` records grouped by `page` (else the owning
mod; built-in audio page first) as tabs (tab prev/next), rows toggle / choice (cycles) / int or float slider (record
step, else range/20; clamped), `Text` settings left out; left/right change, confirm flips or cycles, arrows click;
a "Key bindings" row and Back. The screen applies nothing: `OptionsEvent` `Set(key, value)`, `OpenKeybinds`, `Back`
(closes); the app writes `UiSettingsStore` and saves. No record condition yet: the app disables rows. Message boxes and toasts: [ui-text.md](ui-text.md)
"Notifications". Content packs bring names, icons, themes and host logic.

HUD in the game (2026-10-26): Bevyrrowind spawns the `HudScreen` root on its "hud" record and writes `HudView` from
the player (`mw_player_bevy/src/hud.rs`: static bars from the player record, camera heading, crosshair, the use
prompt from its own focus ray) and hides the root while a Menu/Modal screen or the console is open (the framework
hides only covered screens on the same layer: `covers`, menus.md §7, MF-1a). `UsePrompt::action` is optional: `None` is a name-only prompt, no glyph.

Main menu (2026-10-26, framework only): `MainMenuScreen` over `MainMenuModel` (app-ordered `MainMenuEntry { id,
label (localized), enabled }`, optional `quit` id that asks Yes/No first, optional `back` id Back chooses (else Back
does nothing), `title_image` / `background` image slots, `title_text`). Sends `MainMenuEvent { screen, id }`; never
closes itself. Parts `sf-main-menu-*`, each entry classed by its id. L2: optional per-entry `MainMenuImages` (normal,
over = hover or visible focus, pressed) shown in `-entry-image` instead of the label (class `image`; no art: the label),
and a `version` text part `-version`.
Container (2026-10-26, framework only): `ContainerScreen` over two `InventoryView`s (container left, player right) on
the inventory's shared grid/tooltip/count-dialog parts. A or click moves a stack whole, X asks how many (>1), Y or
"Take all" takes all, drag onto the other pane moves, LB/RB or the side edge switch panes; `owned` classes the pane.
Sends `ContainerEvent` (`Move { from, to, stack, count }`, `TakeAll { from, to }`); the app applies and re-syncs.

### Dialogue window view-model (`sf_rpg_ui`, 2026-10-22)

Bevy-free logic of the dialogue screen over an `sf_rpg` session (rpg.md "Dialogue"); `sf_rpg_ui` is a leaf,
so `sf_ui` stays RPG-agnostic and `sf_rpg` presentation-free. Morrowind's scrollback, topic links and topic
list with Goodbye; new vs explored (Skyrim, Witcher 3); the pick echoed (Disco Elysium, BG3). Net-ready:
input → `DialogueRequest { Ask | Choose | Goodbye }` → host applies → `refresh`. Scrollback `Entry`s with
stable ids (cap 256): `Line` (`TextRun`s from `TopicLinker`, `LinkState` `New`/`Known`/`Unavailable`),
`Chosen`, `JournalUpdated`. Topic list `ListModel<RecordId, TopicRow>`. Modes `Talking`, `Choosing` (Back
does nothing), `GoodbyeOnly`, `Ended`. Focus has two regions: the topic list and a **link cursor** over
links in reading order (spans aren't layout nodes, so directional navigation can't reach them). No geometry
in the view: `take_scroll_request()`, `version()`.
**Links on screen (2026-11-29, BG-47/48):** an `Unavailable` run (a topic name this speaker has nothing on) is drawn
as plain text, not a greyed link: `OpenMW` seeds its keyword search with the speaker's topics only
(`apps/openmw/mwgui/dialogue.cpp:634` @ 4e718b5), so the player never sees a coloured word that can't be clicked.
Hover lights a link only while the pointer is on it: `PointerOut` calls `pointer_left`, which hands a lit link's focus
back to the list (`OpenMW`'s `color_link_over` lasts the hover); the key/pad link cursor is unchanged.
**Presenters (DQ-26):** this window is the `Classic` presenter behind `DialoguePresenter`; `Cinematic` (subtitles,
choice panel) and `Barks` read the same view and emit the same `DialogueRequest`s
([dialogue-presentation.md](dialogue-presentation.md)).

**Action buttons** (2026-11-08; written without compiling: UNTESTED, owner test pass 2026-11-10). The host
supplies `set_actions(Vec<DialogueAction>)` (none by default): `id: ActionId`, localised `label`, `enabled`,
and an optional one-level `submenu` of `ActionOption`s (Morrowind fills one with its Persuasion options;
the framework names none). Services first (`DialogueAction::from_offer`, services.md "Dialogue
integration"), live only while talking; disabled buttons and options are greyed and skipped. Focus:
`Action(id)` rows sit above the topics in the list region (focus still starts on the first topic); an action
with a submenu opens it on activate (no request) and the submenu is modal (`SubAction(id)` only, `Back`
closes it). Activation yields `DialogueRequest::Action { action, option }`, not a session step (`apply`
is a no-op): the host routes it, `service_open(offers)` → `ServiceRequest::Open`. Picking an option
closes the submenu, focus back on its button; host changes that leave it no live option close it too.
Screen (`sf_ui_screens`, same status): keyed `sf-dialogue-action` buttons above the topics; the open submenu
is a `sf-dialogue-submenu` backdrop (dims the window, blocks the pointer) centring its option rows.

### Inventory logic (U5, 2026-10-22)

`sf_ui_inventory` (Bevy-free), one view per holder (inventory, container, both barter sides); own
virtualization, as Stack decision 4 planned. `sf_ui` list model: sort chains, `ListFilter::one_of` tabs, word
search, `reorder`, per-row cached keys; `sf_ui::VirtualList<K>`: fixed row extent, keyed focus surviving sort
and filter, stable pool slots. `InventoryView::sync` diffs the `Loadout`; rows `ItemRow` (`inventory.item`,
`stat.<id>`) feed `ui.column` records; adapter hook `ItemCatalog` (`describe`, `stats`, `carried_weight`);
tabs are content data. A new column sorts text A→Z and numbers high→low (same column flips; ties by name,
then inventory order). `Encumbrance`, compare against what equipping would displace, split/merge commands.
1,000 stacks re-sort in 0.30 ms. Not done: equip/drop/transfer commands, variable row heights,
diacritic-folding search, barter prices.

### Keybinds (U6, 2026-10-22)

`sf_ui` (`input`, `keymap`, `rebind`), `sf_ui_bevy` (`actions`, `keybinds`, `profile`), screen in
`sf_ui_screens`. Over `bevy_enhanced_input` (no per-device slots, scopes or capture there). Bindings live
only in `Profile::bindings` (not BEI's `SettingsGroup`), per action only the devices that differ
(`confirm = { kbm = ["key:Space"] }`); unregistered actions' entries pass through. A default the
profile does not name gives way to the same input saved on a conflicting action (a new action on a button the player uses): unbound
until the player frees the input, not written down; a required action keeps its last one; "keep both" saves both. Input names are the model
(`key:Ctrl+KeyS`, `pad:South`, `stick:Left`), validated by the engine. `sf_ui::Keymap` (`ActionDef` with
slots, defaults, `required`, scopes): conflicts when scopes meet and inputs overlap (partial included),
`propose` → `apply(Swap | Unbind | KeepBoth)`, required actions keep a binding per device, resets,
`rows(context)`. Capture (`Rebinder`) arms after release, has no cancel input (5 s timeout, real time: menus pause the game's), and blocks UI
actions until release. `UiKeymap` is the source of truth (games link their scope to `HUD_SCOPE`); glyphs per
`GamepadFamily`. Key glyphs say what the player's
keyboard prints (`sf_ui::KeyNames`: the Windows layout at start, then each letter typed). Leftover: per-pad bindings for local co-op.

## Full-screen inventory

Design: [inventory.md](inventory.md) (2026-12-14). The first sketch (2026-12-09, owner look pending then) and its reuse
check: [archive](archive/ui-history.md#full-screen-inventory-design-2026-12-09-not-built).

## Industry comparison

J9 (2026-10-12), table in the [archive](archive/ui-history.md#industry-comparison): matches on every
technique, beyond on cascade layers for load order. Gaps: subtitles and safe area (open questions 5-6);
unbatched icon draws, no job unless the inventory budget fails (fix: a bake-time icon atlas).

## Open questions

1, 2, 4 closed (MPL-2.0 allowed unmodified in `sf_ui_css`; hot reload via the `sf_ui_content` watcher;
`bevy_enhanced_input` 0.27: its prioritized, consuming input contexts are CommonUI's router rule, glyphs and
device detection stay ours, bindings live in `Profile::bindings`); full text in the archive.

3. If M5 starts before Bevy 0.21: stock screens start as `bsn!` templates in Rust (same scene
   model, no file loader) and move to `.bsn` files when they land.
5. **Subtitles (J9, P2).** A `subtitles` settings group (on/off, size scale independent of text
   scale, background opacity, speaker name, max two lines, minimum display time) and a
   `Layer::Notification`-level caption widget fed by a `Caption { speaker, text, duration }`
   message from the dialogue/audio side. XAG 104 defaults.
6. **Safe area (J9, P2).** A `safe_area` margin (percent per edge, default 0 on PC, 5 % in
   the controller preset when fullscreen on a TV-size display; plus OS-reported insets where
   winit exposes them) applied as padding on the HUD and menu layer roots, adjustable with a
   calibration screen like console titles.
