Read-only audit, from code. No cargo run, nothing edited, game never launched.

Path shorthand:
- `css` = bevyrrowind/base/ui/morrowind/theme.css
- `scr/` = superfargoth/crates/sf_ui_screens/src/
- `uib/` = superfargoth/crates/sf_ui_bevy/src/
- `flair/` = superfargoth/crates/sf_ui_css/src/
- `cb/` = superfargoth/crates/sf_combat_bevy/src/
- `boot/`, `ext/`, `rpg/`, `ply/` = bevyrrowind/crates/mw_{boot,exterior,rpg,player}_bevy/src/

## 1. Original pictures drawn
"Native" sizes come from docs/research/openmw-ui-look-2026-11-11.md:30-31,134,181, not from the files (no install here). All sizes are logical px, so a window DPI scale above 1 enlarges everything further.

| Picture | Where | Drawn vs native | Mechanism | Enlarged? |
|---|---|---|---|---|
| `menu_thick_border_*` (4 px) | `.sf-window`, `#sf-message-box-panel`: boot/ui_frames.rs:47-53 | corners and edges 1:1, edges tiled | 8 pieces packed to a PNG at start; CSS `background-image` + `sliced(... tile(1.0) 1.0)`, ui_frames.rs:124-138 | No at DPI 1 |
| `menu_thin_border_*` (2 px) | `.sf-box`: ui_frames.rs:54-60 | same | same | No at DPI 1 |
| `menu_button_frame_*` (4 px) | `.sf-framed`, `#sf-message-box-button`: ui_frames.rs:61-67 | same | same | No at DPI 1 |
| `menu_head_block_*` | `.mw-frame-head`, no role uses it: ui_frames.rs:68-74 | – | same | Packed; `roles` empty |
| `menu_{newgame,loadgame,options,exitgame}{,_over,_pressed}` | ext/main_menu.rs:173-199; scr/main_menu.rs:535,580 | 128x64 vs 128x64 (css:142-151) | `ImageNode` | No at DPI 1 |
| `menu_morrowind.dds`, only if both videos are missing or fail | ext/main_menu.rs:302-309,386; fit 422-445 | cover vs 1024x512 | `ImageNode` | Yes, ~2.8x at 1440p |
| `mw_menu.bik` | ext/main_menu.rs:298,375 | cover | video on `ImageNode` | Very likely |
| Intro logos | ext/intro.rs:209-216, fit 237 | contain | video | Very likely |
| `splash/*` | ext/loading_screen.rs:121-125; scr/loading.rs:246,276-303 | cover; native unknown | `ImageNode` | Very likely |
| `tx_menubook.dds`: journal | css:224-236 | 1057.5x585 vs 512x256 | CSS stretch | Yes, ~2.1 x 2.3 |
| `tx_menubook.dds`: book | css:242-251 | same | CSS stretch | Yes |
| `scroll.dds` | css:253-262 | 768x558; native unknown (OpenMW layout 512x372) | CSS stretch | Likely 1.5x |
| Pictures inside books | uib/reader.rs:903-920; document background :745-747 | document size x image scale x text scale | `ImageNode` | Depends on the book |
| `menu_icon_equip.dds` | `.sf-inventory-cell.equipped`, css:94-98; scr/inventory.rs:904 | whole cell; native unknown | CSS stretch | Likely. Window/container cells only; Carry cells have another class (inventory.rs:854,1562) |
| `icons/**.dds` (32x32) | path rpg/inventory_ui.rs:280-288; nodes scr/inventory.rs:1584-1599, scr/wear.rs:632 | percent of the cell; Carry cell 84 px at 1080 (options.ron:5-8) | `ImageNode` | Yes, but usually temporary |

**Already sharp**
- Item pictures: the model rendered at the node's on-screen size, the icon only until it is ready or when rules choose it (sf_item_pictures_bevy/src/lib.rs:1-7).
- All HUD bars, crosshair, lock marker, enemy bars: flat colour nodes.
- Text: Mystic Cards TrueType (css:7-10).
- Carry arrows: framework `up/down.png` (css:508-515).
- Map arrow and cover: generated in code (scr/map_screen.rs:241,268).

**Not drawn at all** (no reference in the searched UI code): original cursor, scroll arrows, `menu_bar_*`, compass picture, `target` crosshair, bitmap `.fnt` fonts (only "proposed", mw_ui/src/lib.rs:10).

No sampler override found, so Bevy's default (linear): enlarged pictures are blurred, not blocky.

## 2. Themes today
**Chain**
1. `ThemeDef` (sf_ui/src/records.rs:193-213): name, stylesheet, fonts, icons, sounds, presets, variants. `PresetDef` :215-252, builtins `pc_dense` and `controller`.
2. The one theme record is a Rust string, `THEME_RECORD` (boot/ui_theme.rs:37-42), applied to a private `RecordDb` in rpg/dialogue.rs:1283-1291.
3. Active theme = `UiSettings.theme` (uib/lib.rs:166-190, default `modern`), forced to `morrowind` once at boot (ui_theme.rs:132-140). No other production writer.
4. `compose_root` (flair/plugin.rs:265-318) builds layers `sf, preset, theme, mods-N-id, user` (flair/compose.rs:80-152).

**Live change.** The composer supports it: a changed `UiSettings` recomposes, reloads the root sheet and updates `theme-*` classes. Nothing in the game triggers it, so it is unproven end to end. It would leave behind:
- `ScreenColors.focus_ring = None`, set at Startup for every theme (ui_theme.rs:146-150).
- `RichTextTheme` (documents, toasts, message boxes): never written in production, and `ThemeDef.fonts` has no reader. Same for `icons`, `sounds`, `presets`, `text_px`, `classic_windows`.
- The hardcoded frames import (ui_theme.rs:101,117).

**Mod sheet layer.** A manifest's `[ui] styles` → `LoadedProfile::stylesheets()` (sf_mods/src/load.rs:111) → `mods_from_profile` (flair/plugin.rs:130) → `UiCssSheets.mods`. **Only the `ui_css` example inserts `UiCssSheets`.** In the game it stays empty, so a mod's sheet is never loaded. What does work: replacing `ui/themes/morrowind/theme.css` through the VFS.

**Setting:** none for theme or preset (options.ron, graphics_page.rs:51-91).

**Missing for "add a folder, the theme appears"**
1. Fill `UiCssSheets.mods` from the loaded profile. mods.rs:174-223 returns no stylesheets.
2. Read `ui.theme` / `ui.preset` from the mod record DB. `UiRegistry` merges only screens and settings (sf_ui/src/registry.rs:438,449); there is no `extend_themes`.
3. A theme setting using `options_from` + `offer_options` over `registry.themes()`, and a consumer that writes `UiSettings.theme`.
4. Apply `fonts` to `RichTextTheme`; make the focus ring and frames per theme.
5. A second theme. `modern` exists only as sf_sample's record, so an unknown id loads no theme sheet.
6. Hot reload: the CSS source is unwatched (ui_theme.rs:125-129).

**theme.css rules that depend on original pictures**
- `.sf-window`, `.sf-box`, `.sf-framed` padding and transparency (59-77). Without the art, windows are black and unframed, buttons bare.
- `.sf-inventory-cell.equipped` (94-98); loading-bar insets (102-111).
- Main menu sizes and the -16 px overlap (123-151).
- Journal, book and scroll geometry (217-283, 293-326).
- `--mw-journal-*` are dark inks made for the paper art, so they are unreadable on a dark plate.
- The other `--mw-*` come from Morrowind.ini colours, not pictures. `--quiet-*` and `--map-*` are independent.

## 3. HUD parts
Root: `UiScreenRoot("hud")` + `HudScreen`, ply/hud.rs:94-96. `show_hud` (ply/hud.rs:192-207) hides it whole under a menu, modal or console, or without a player body.

| Part (Name) | Spawn | Position | Hide / fade |
|---|---|---|---|
| `sf-hud-bars` / `sf-hud-bar.<id>` | scr/hud.rs:198-211,405-425 | left 16, bottom 16; 96x8 by css:378-383 (fallback 160x10, widgets.rs:496) | always shown |
| Breath bar | same column; ply/hud.rs:67-69,173 | under the three bars | only while short of breath |
| `sf-hud-compass` (`HudSlot("hud.compass")`), `-heading` | scr/hud.rs:212-230 | right 16, bottom 16; text "NE 045" | always shown |
| `sf-hud-crosshair` | scr/hud.rs:231-246 | 50%/50%, 4 px | `drive_hud`: first person, not locked (ply/hud.rs:181-186) |
| `sf-hud-prompt`, glyphs, `-ring` | scr/hud.rs:247-329 | top 56% | `sync_prompt` :462 |
| `sf-hud-prompt-list` | scr/hud.rs:330-346 | top 60% | same, with rows |
| `sf-hud-marks` / `sf-hud-mark.<id>` | scr/hud.rs:552-591 | right 16, top 16 | `HudMarks` map |
| – level-up mark | rpg/level_up.rs:190-204 | in marks | while a level is ready |
| – spell name | rpg/cast/readied.rs:360-384 | in marks | `name_shown_s` timer, no fade |
| `sf-hud-replies` (`ReplyPanelParts`) | scr/replies.rs:75-134 | bottom 4%, centred | `tick_reply_panel` :139, alpha fade |
| `sf-toasts` / `sf-toast` (`ToastStack`, `ToastView`) | uib/notify.rs:393-466 | bottom 12%, raised by `lift_toasts` :362 | `tick_toasts` :332, fades |
| Subtitles | **are toasts** (rpg/dialogue/script_audio.rs:59; also barks, exchanges) | toast column | same |
| `sf-enemy-target-*` (`EnemyBarNode`) | cb/bar_nodes.rs:128-163 | projected above the enemy; 96x6 | `draw_bars` :200, alpha; hold and fade tunables (sf_combat/src/hud.rs:8-18) |
| `sf-enemy-boss-*` | same | bottom 72, centred, 560x10 | shown while a boss is engaged, no fade |
| `lock marker` (`LockMarker`) | cb/marker.rs:107-117 | projected; copies the crosshair's look | `place_marker` :157 |
| `sf-lock` (lockpicking screen) | scr/sweet_spot_screen.rs:120 | bottom 8% | open/close |

- **Toasts, enemy bars and the lock marker are separate roots, not HUD children.** `show_hud` does not hide them, and a HUD-wide opacity or scale on the HUD root would miss them.
- Enemy bar roots are `UiStyleRoot`, themeable by `#name` only; css has no rule for them.
- Toasts carry neither `UiScreenRoot` nor `UiStyleRoot`, so the theme sheet does not reach them.
- Bevy UI has no node opacity here (bar_nodes.rs:7-9): fading must multiply each colour's alpha. Only toasts, replies and target bars do that.

**Existing settings**
- No HUD hide, opacity or scale row for the player.
- `CombatHudSettings {enemy_bars, poise}` (cb/bars.rs:38-50) has no `ui.setting` row; in the game crates I found it only in the sparring lab.
- `camera.edges.*` rows are screen-edge effects, not HUD nodes.

## 4. Scale and text size
| Field | State |
|---|---|
| `UiSettings.text_scale` | No production writer, no setting row, always 1.0 |
| `hud_scale`, `menu_scale`, `classic_windows` | declared (uib/lib.rs:170-174), **no reader or writer** |
| Bevy `UiScale` | read for pointer maths only; **never set** |
| `high_contrast` | works in the composer; no setting, and no variant sheet in the theme |
| `reduce_motion` | works (row `ui.motion.reduce`, rpg/feel.rs:31) |

- **Follow `text_scale`:** book/scroll reader (uib/reader.rs:540-567), journal (scr/journal.rs:489-543), message boxes and toasts (notify.rs:112). Boxes and toasts already drawn keep their old size; new ones take the new size.
- **Ignore it: every other stock screen and the HUD.** `label`, `label_in` and `button` use `ScreenColors::font(1.0)` = fixed 18 px (scr/widgets.rs:120-189); the theme sets `:root` 20 px (css:20).
- Carry uses `vh` (scr/carry.rs:144, css:463-497): scales with screen height, ignores text size.
- Setting `UiScale` would scale every `px` node, HUD and menus alike. `vh`, `vw` and `%` box sizes would not grow, so larger text meets unchanged boxes. Separate HUD and menu scales need new code.

**Where larger text could be cut**

| Place | Constraint |
|---|---|
| Main menu version | 280x50 box, css:153-160 |
| Main menu entries | 128 px wide, css:136-140 |
| Journal, book, scroll | fixed art-sized boxes, pages 360x480 (css); text repaginates, but the 48 px nav row and 280 px index are fixed |
| Dialogue | 900x560, side 220 (scr/dialogue.rs:285,352); log and topics scroll |
| Container | 920x540 (scr/container.rs:302) |
| Trade | 1100x600, column 320 (scr/trade.rs:521,547) |
| Window inventory | 560x520, clips (scr/inventory.rs:1391,658); cells clip names (:1568) at 0.6 size |
| Options | 60% x 70%, max 1280x900; clips at scr/options.rs:1375,1475; rows scroll |
| Save/load | 720 wide, max 800 high, scrolls (scr/saveload.rs:39-45) |
| Service list | 640 wide, scrolls |
| Message box | max width 560, wraps, height free |
| HUD prompt and marks | no wrap limits; long names could reach the edges |

At 1080p with a UI scale of 2 the logical screen is 960x540, so trade, journal and dialogue would not fit.

## Could not determine
- Real pixel sizes of installed art (`scroll.dds`, `menu_icon_equip.dds`, splashes, videos).
- Whether the loading screen gets the theme: `sf_ui_screens` never mentions `UiStyleRoot`, and I did not read `LoadingScreen`'s own definition (scr/loading.rs:1-84).
- Whether the theme's 20 px `:root` size overrides `RichTextTheme`'s 18 px on reader text. text_measure.rs:40-44 warns this would desync pagination.
- What options.rs:1375 and 1475 clip exactly.
- Specs `menus.md` and `combat-hud.md` were not compared; everything above is from code.