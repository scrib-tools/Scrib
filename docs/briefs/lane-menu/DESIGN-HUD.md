# The player's HUD layout: build design
Read from code 2026-12-22, nothing compiled or run. **[G]** = guess. `scr` = superfargoth/crates/sf_ui_screens/src, `uib` = sf_ui_bevy/src, `cb` = sf_combat_bevy/src, `ply` = bevyrrowind/crates/mw_player_bevy/src, `bui` = ~/.cargo/registry/src/*/bevy_ui-0.20.1/src.

## Data
Two record kinds in the usual record files.
```ron
// framework/records/hud_parts.ron; a mod's records/hud.ron uses the same words
define(kind: "ui.hud_part", id: "hud.tide", value: (
  label: "hud-part-tide",             // Fluent key
  shows: Some(Mark("tide")),          // None: code draws it
  place: (anchor: TopRight, offset: (0, 60), scale: 1.0, opacity: 1.0, shown: Auto),
  sample: (180, 24),                  // its box in the edit mode while empty
  move: true, resize: true, always: false,   // what the player may change
)),
define(kind: "ui.hud_layout", id: "quiet_harbour", value: (
  label: "hud-layout-quiet-harbour",
  parts: { "hud.compass": (anchor: Top, offset: (0, 12), opacity: 0.6), "hud.bars": (shown: Never) },
)),
```
- `shows`: `Mark(id)` (a `HudMarks` line), `Bar(id)` (one of `HudView.bars`), `Text(fluent key)`, `Image(vfs path)`. One more part from existing values = one file; a new kind of value needs code.
- `anchor`: 9 names, the screen's and the part's own point. `offset`: from the safe area, inwards positive (centre: right, down), in 1/1080 of the screen height on both axes, so aspect never stretches it.
- Every field of a layout entry is optional; a missing part or field follows the part's default. So later default changes reach the player.
- Lookup per field: player's file > chosen `ui.hud_layout` > part's `place`.

## Where it lives
- **`sf_ui/src/hud_layout.rs`** (Bevy-free): `HudPartDef`, `HudLayoutDef`, `HudPlace` (all `Option`), `Anchor9`, `Shown`, `resolve()`, `to_px(place, screen, safe, part_size)`, `nearest_anchor()`, `clamp()`, `snap()`, `register_hud_kinds(db)`. Kinds register beside `register_backdrop_kind`, `bevyrrowind/crates/mw_mods/src/lib.rs:567`; read the rows as `mw_exterior_bevy/src/menu_backdrop.rs` reads `ui.backdrop`.
- **`uib/hud_layout.rs`**: components `HudPart(String)`, `HudFollows`, resource `HudLayout`, the place system, the fade pass, file read and write. `cb` depends on this crate already (`UiStyleRoot`).
- **`scr/hud_edit.rs`**: edit screen, nodes for `shows`.

## The player's file
`<profiles folder>/<profile name>.hud.ron`: one `HudLayoutDef` value, so a copy of it in a `define` is a mod's layout. The folder and name are in `UiProfile {profile, dir}` (uib/profile.rs:39; the game inserts it at `mw_controls_bevy/src/lib.rs:462`). `sync_profile` (end of uib/profile.rs) stores settings and bindings in `Profile` (`sf_mods/src/profile.rs:30`), which has no room for such a table; do not widen it. Write when the edit screen closes with Keep, to a temporary file then rename. Unreadable: defaults, a log line, file left alone. Which mod layout is the base: setting `ui.hud.layout`, `Choice` with `options_from: "hud.layouts"` (`SettingsStore::offer_options`), default `default`.

## How parts attach
Add `HudPart("<id>")` at spawn.

| Part id | Node | Notes |
|---|---|---|
| `hud.bars` | scr/hud.rs `sf-hud-bars` | one part; a `Bar(id)` part takes that bar out of the column |
| `hud.compass` | `sf-hud-compass` | |
| `hud.prompt` | `sf-hud-prompt`; list gets `HudFollows("hud.prompt", 43.2)` | full-width rows; the list 4 % lower, above the prompt at a bottom anchor |
| `hud.marks` | `sf-hud-marks` (`spawn_marks`) | align items to the anchor's side |
| `hud.quest` | scr/quest_line.rs:159 | `always` possible |
| `hud.replies` | scr/replies.rs:78 | |
| `hud.toasts` | uib/notify.rs `sf-toasts` | **own root**, spawned at the first toast. Subtitles are toasts: at `Never` the editor warns |
| `hud.boss` | cb/bar_nodes.rs, `BarKind::Boss` | **own root** |
| `hud.target` | cb/bar_nodes.rs, `BarKind::Target` | own root; `move: false`: over the enemy |
| `hud.crosshair` | `sf-hud-crosshair`, `sf-hud-reticle-screen` | `move: false`: it marks where the shot goes |
| none | `lock marker` (cb/marker.rs) | projected, not movable; takes the crosshair's opacity. `sf-lock` and message boxes are screens, not HUD |

`lift_toasts` (uib/notify.rs:362) must skip a placed toast column, and count an `UnderToasts` node only while that node is at its default place.

## Place
A part with nothing overridden is **not touched at all**: no write to `Node`, no `UiTransform`. So the default is pixel identical.

A placed part, `PostUpdate`, after flair's `ApplyComputedProperties`, before `bevy_ui::UiSystems::Content`, only on a difference:
- `position_type` Absolute, `width` Auto (rows shrink to their text), `max_width` 90 %.
- Left: `left: Px(x)`, `right: Auto`. Right: mirrored. Centre: `left: 50 %`, `margin.left: Px(x)`. Same vertically.
- `x = (safe + offset * screen_h / 1080) / scale_factor`, from `ComputedUiRenderTargetInfo`; so `UiScale` changes a part's size, not its place.
- `UiTransform.translation` in **percent, which is of the node's own size** (`bui/ui_transform.rs`, `Val2` docs): centre -50 %; plus `(s-1)*50 %` on a left or top anchor and the negative on right or bottom, because scale is about the node's centre. It grows away from its anchor.
- Clamp with last frame's `ComputedNode::size * s`; never write the clamped value back to the file.
- Keep the replaced `Node` fields; put them back on reset.

**Theme rules.** flair writes a property once, when its computed value changes, and all of them after a sheet reload (`reset_properties`). Writing after `ApplyComputedProperties` wins, reloads included.

**Scale.** `UiTransform.scale` multiplies into children (`ui_layout_system`), clip and picking use the same `UiGlobalTransform`, so clicks follow. Layout ignores it (fine, parts are absolute). Glyphs are rasterised unscaled, so large text turns soft [G: visible above 125 %, owner's look]. A scale per root is impossible: `ComputedUiRenderTargetInfo`'s fields are private (`bui/ui_node.rs:3500`).

## Opacity
Bevy UI has none. `ExtractedUiNodes` (render world) is public, but CONTRIBUTING forbids such reach. Use a main-world pass:
- `fade_parts` in `Last`: for each part whose opacity is below 1, walk its descendants (spans too), keep each colour in `Unfaded`, write alpha x opacity: `BackgroundColor`, `BorderColor`, `TextColor`, `ImageNode.color`, `Outline`, `BoxShadow`, `TextShadow`.
- `unfade_parts` in `First`: put the kept values back.
- Both bypass change detection; `set_changed` once when the opacity changed.
- All writers (toast and reply fades, `BarColor` in bar_nodes.rs, flair transitions) run in between and see their own colours: the fades multiply. Gradients and UI materials are not covered (no part has one).
- **`Never` = opacity 0.** Not `Display` or `Visibility`: `show()`, `draw_bars`, `show_hud` and `place_marker` write those.
- `Auto` = the part's own rule today. `Always` is offered only with `always: true`.

## Edit mode
- **Template: `scr/map_screen.rs`** (full screen, drag at 347); rows and question from `scr/options.rs`. Screen record `hud_edit`, Menu layer, `pause = "WhileOpen"`, in `bevyrrowind/base/ui/screens.ron`.
- **Opened from the pause menu**, entry "HUD layout" after Options (`mw_exterior_bevy/src/pause_menu.rs`, as Character and Magic). Options has no button row seen [G] and is another lane's. Not in the front end: no HUD there.
- `show_hud` (ply/hud.rs:192) hides the HUD under any menu: let it show while `hud_edit` is the top Menu screen.
- Bottom bar with rows: Size, Opacity, Shown, Reset part, Reset all (asks), Undo, Keep.
- One box per part on the edit screen, at the part's drawn rect, or `sample` at its place while the part is empty; label inside. `move: false`: a dimmer box.
- Existing actions only (defaults in `UiAction`'s match, uib/actions.rs:112-160):

| Action | Keys, pad | Here |
|---|---|---|
| `TabPrev` / `TabNext` | Q E, LB RB | previous, next part |
| `Confirm` | Enter, A | take hold of the part, let go |
| `Nav*`, `NavStick` | arrows, d-pad, left stick | held: move 1 unit, 10 when repeating (repeat from uib/nav.rs); else walk the rows |
| `Back` | Esc, B | held: put back; else leave (asks when changed) |
| `Context2` | R, Y | reset part |
| `SwitchView` | T, LT | show or hide the grid |

No action uses RT or the right stick, so the Size row scales, not triggers; a new binding is the owner's call.
- Mouse: press picks, drag moves, wheel over a box scales by 10 %. On release: nearest anchor, offset recomputed, snap to safe edges, centre, neighbours, grid.
- Tunables, declared and wired to `CATALOG`: `ui.hud.safe_pct` (2.5), `ui.hud.snap_px` (8), `ui.hud.grid_px` (20), `ui.hud.step` (1), `ui.hud.step_fast` (10). Scale 50-200 step 10, opacity 20-100 step 5.

## Slices
1. **Data and place** (2 commits: `sf_ui`; `uib` + attaching). Tests: resolve order; `nearest_anchor` and back is the same place; clamp at 1280x720, 1920x1080, 2560x1440, 3440x1440, 1280x800; a placed compass keeps its corner distance at all of them and at scale 2; prompt centred with long text; reset restores the `Node`; **with no layout every HUD node's `Node` equals the spawned one and has an identity `UiTransform`**.
2. **Opacity and Never.** Tests: 0.5 over a fading toast is the product, also after 100 frames; a theme colour and a `BarColor` base survive; back to 1 is exact; Never draws no alpha.
3. **Files** (2 commits: profile file and setting; mod parts). Tests: round trip, broken file; a made-up mod adds `hud.tide` and `quiet_harbour`, both reach the HUD (copy the `menu_background` test in mw_mods).
4. **Edit mode** (3 commits: screen and pad; mouse; pause entry). Tests: opened from the pause menu by keys and by pad, part moved, kept, read by a new app; drag at `UiScale` 1.5; Back restores; both resets.
