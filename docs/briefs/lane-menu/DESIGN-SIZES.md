# Interface size and text size: build design
Read from code 2026-12-22, nothing was compiled or run. **[G]** = guess. Crates: `scr` = superfargoth/crates/sf_ui_screens/src, `uib` = sf_ui_bevy/src, `css` = bevyrrowind/base/ui/morrowind/theme.css, `bui` = ~/.cargo/registry/src/*/bevy_ui-0.20.1/src.

## Decisions
1. **Interface size** (75, 100, 125, 150 %) writes Bevy's `UiScale`.
2. **Text size** (75, 100, 125, 150 %) is one generic pass over every `TextFont`, plus `RemSize` for the boxes that hold text.
3. Settings are two `ui.setting` rows, profile scope: `ui.size.interface`, `ui.size.text` (`Choice`, defaults `"100"`), next to `ui.main_menu.look` in `bevyrrowind/base/ui/options.ron:9`. A bridge writes `UiSettings.text_scale` (uib/lib.rs:176) and a new `UiSettings.interface_scale`. Drop `hud_scale` and `menu_scale` (uib/lib.rs:177-178: no reader or writer); HUD parts get their own scale (hud.md).

## What Bevy does
- `UiScale` enters at `bui/update.rs` `propagate_ui_target_cameras`: root scale factor = camera scale x `UiScale`. It reaches `Val::Px`, `Rem`, `Em` and px/rem fonts, rasterised at the final size, so text stays sharp. It does **not** reach `%`, `Vh`, `Vw`, `VMin`, `VMax`, in boxes or fonts.
- `RemSize` (bevy_text, default 20) is global and moves `Val::Rem` and `FontSize::Rem` only. No rem sizes in the code today; `FontSize::default()` is `Rem(1.)`.
- flair parses `rem` and `calc(2 * var(--x))` (README:152). Font size inherits, so `:root { font-size: 20px }` (css:20) is written to every text node of a styled root.

## The text pass (new `uib/text_size.rs`, in `UiTextPlugin`)
Not chosen: all fonts in rem; it misses vh text and mod sheets in px.
- `enlarge_text`, `PostUpdate`, **after** flair's `StyleSystems::ApplyComputedProperties` and **before** `bevy_ui::UiSystems::Content`: for each `TextFont`, spans too, remember the base in a component `BaseFontSize(FontSize)`, write `base * factor` with `bypass_change_detection`. `FontSize: Mul<f32>` exists (bevy_text/text.rs:832).
- `restore_text`, `First`: put the base back, also bypassing. Code and flair only ever see their own value.
- Factor by unit: `Px` -> text; `Vh/Vw/VMin/VMax` -> text x interface (as `UiScale` misses them); `Rem` -> 1 (`RemSize` has it).
- Factor changed: `set_changed` on all fonts once, else text is not measured again.
- `RemSize.0 = 20 * text`, written with `set_if_neq`.
- At 100/100 both systems return at once and touch nothing: pixel identical.
- `uib` must not link flair. Make a public `UiTextSizeSystems` set in `uib`; `sf_ui_css/src/plugin.rs` orders it after `StyleSystems::ApplyComputedProperties`.
- **One path only.** Drawn text stops multiplying by itself: pass 1.0 at uib/reader.rs:973, scr/journal.rs:791 and 820, uib/notify.rs:113. The *measurer* keeps `text_scale` (uib/text_measure.rs:360, reader.rs:540-567, journal.rs:535-590), because it predicts the drawn size.

## Pointer and projection code
Already divides by `UiScale`: scr/inventory.rs:2062-2104, map_screen.rs:301-347, wear_drag.rs:193-205, mw_devtools perf_panel.rs:562.

**Wrong as soon as `UiScale` is not 1, fix in the same slice:** `sf_combat_bevy/src/marker.rs:171` and `bar_nodes.rs:234` write `logical_viewport_size` px into `Node.left/top`. Divide the projected point by `UiScale`.

## Small windows
1080p at 150 % is 1280x720 logical: trade and journal fit; at 720p they would not. Effective size = `min(choice, h / 640, w / 1200)`, never below `min(choice, 1)`. Both numbers are tunables, `ui.size.min_height_px` 640 and `ui.size.min_width_px` 1200 [G], in a list wired to `CATALOG` (`mw_devtools_bevy/src/perf/tunables.rs`).

## Fixed boxes
Rule: a box that holds text becomes `Val::Rem(px / 20.0)` through one helper `widgets::text_px(px)`; windows also get `max_width: 96 %`, `max_height: 94 %`. Most sizes / 20 are exact in f32; * may not be. Art, bars, dots, thumbs stay px.

| Place | Now | Change |
|---|---|---|
| scr/dialogue.rs:285-286, 352, 229 | 900x560, side 220, submenu min 240 | text_px, max % |
| scr/trade.rs:521-522, 547, 382 | 1100x600, column 320, cell 72* | text_px, max %; column may shrink |
| scr/container.rs:302-303; inventory.rs:1391-1392 | 920x540; 560x520 | text_px, max % |
| scr/inventory.rs:1564-1568 | cell `style.cell`, clips the name | cell height grows by the text factor (grid row pitch reads the same value) |
| scr/service_list.rs:181; inventory.rs:930; quest_line.rs:153 | 640; min 180; `style.width` | text_px |
| scr/options.rs:1370 (`PANE_WIDTH` 280, clips at 1375) | description pane | text_px and `scroll_y` instead of clip |
| scr/options.rs:1473 (`VALUE_WIDTH` 160, clips at 1475) | one-line value | text_px |
| scr/options.rs:101 `OPTIONS_FRAME`, scr/widgets.rs:309-312 | 60x70 %, min 640x420, max 1280x900 | min and max in text_px; min clamped to 96 % |
| scr/keybinds.rs:89-90 (used 246, 460, 474, 494, 525) | label 200, cell 140 | text_px |
| scr/saveload.rs:40-45 | 720, min 360, max 800 high | text_px, max % |
| scr/death_screen.rs:28, pause_menu.rs:38, rest_screen.rs:26, level_up_screen.rs:27 | 320, 280, 340, 380 | text_px |
| scr/chargen_screen.rs:26-27, 268-269 | 260, 300, `WINDOW` | text_px, max %; columns scroll already (252) |
| scr/sheet_screen.rs:199 | 4 lines x 18 px x 1.2 | text_px |
| uib/notify.rs:197 | max 560, wraps | text_px, max 92 % |
| css:136-140 classic entry; 153-160 version | 128 px; 280x50 | `6.4rem`* (`.image` keeps px); `14rem` x `2.5rem` |
| css `.sf-journal-index` | 280x525 | keep the size (it stands beside the art); add scroll or wrap |
| scr/hud.rs:260-280, 330-346, 588-603 (prompt, list, marks) | no wrap limit | `max_width: 90 %`, wrap |

`.sf-framed` and the modern menu entries have minimums only and grow. *: the 100 % test compares laid out sizes; if one differs, keep px there.

## Books and journal
Pages are art sized (360x480) and stay fixed: larger text gives more pages, the place is kept (test uib/tests_text.rs:474). They follow interface size. The nav row (css `.sf-reader-controls`, 48 px) holds 150 %.

**Existing fault, by reading [verify with a test]:** the theme's inherited 20 px is written onto the reader's text, while pagination measures 18 px (`RichTextTheme`, text_measure.rs:69). text_measure.rs:40-44 warns of this. If true, today's pages overflow at 100 %, and own sizes for headings are lost. A fix changes the default picture: `docs/bugs.md` line, caller decides; allow-listed in the clip test until then.

## Screens in vh
- **Text**: the pass covers it (factor text x interface).
- **Main menu, modern**: give the box tokens (css `--menu-entry-pitch`, `-side`, `-bottom`, `-column`, `-picture-*`) `calc(5.56vh * var(--ui-size))`. `sf_ui_css/src/compose.rs` adds `@layer sf { :root { --ui-size: 1; } }` after the imports (flair reads `@layer name {}`, css_parser parser.rs:325, 594). A variable inside a variable resolves [G]; if not, put the calc in the rules. `--menu-*-size` are fonts: the pass has them.
- **Carry and Wear**: full-screen layouts, `%` columns. Replace `Val::Vh(n)` by `ui_vh(n, size)` where text sits: slide.rs:24 `HEADER_ROOM`, 232-248; carry.rs:389, 567-569; wear.rs:53 `ROW_HEIGHT` (580, 822-824). Factor max(interface, 1) x text. Stage, picture and cell stay (own option `ui.inventory.cell_px`). Bottom and tab rows wrap.

## The clip test
New `scr/tests_sizes.rs`, over the harness `Ui::sized` (scr/tests.rs:36-95, real layout at a given physical size; `journal_paginates_on_real_layout...` at 1483 reads `ComputedNode`). With the shipped sheet: copy `release_with_sheet` (mw_exterior_bevy/src/main_menu.rs:927; its wait loop at 1070).
- Table `(name, fn(&mut Ui) -> Entity)`: every screen module of `scr` (main menu in both looks, inventory as window, Carry and Wear), message box, toast, and the HUD with prompt, marks, replies and quest line.
- Each with long made-up strings: labels of 60 characters with spaces, one 30 character word, a 400 character description.
- Text 75/100/125/150 x interface 100/150, at 1920x1080; text 150 also at 1280x720.
- For every visible node with `TextLayoutInfo`, in physical px, 1 px tolerance:
  1. `layout.size` larger than `ComputedNode::content_box()` = **cut or spilled**;
  2. node rect (`UiGlobalTransform` centre, size) outside its `CalculatedClip` = **clipped**, unless the clipping ancestor scrolls on that axis;
  3. rect outside the viewport = **off screen**, same exception.
- Asserts an empty list of faults, printing screen, sizes, node, words, px over. An allow list names a node and a reason (virtual rows, map labels).
- Proof: a made-up 40 px clip box must be reported.

## Slices
1. **Text pass + settings row**, one path for reader, journal, toasts. Tests: factor 1 leaves `TextFont` and its change ticks alone; 1.5 on px, vh, rem and a span; code and sheet writes while enlarged do not compound; back to 1 restores; `pagination_matches_bevy_layout` (tests_text.rs:421) still passes at 1.3; the row changes a drawn label.
2. **Clip test + boxes**, screen by screen. Test above, plus: at 100/100 every `ComputedNode` size and position equals the values recorded with the old px constants.
3. **Interface size**: `UiScale`, the small-window limit, projection fixes, row. Tests: marker and enemy bar centre stay on the projected point at 1.5; a scrollbar press at 1.5; the limit at 1280x720; the clip test at 150 %.
4. **vh screens** and `--ui-size`. Test: clip test on main menu, Carry, Wear at 150/150 (vh text is then 2.25x: expect wrapping work).
