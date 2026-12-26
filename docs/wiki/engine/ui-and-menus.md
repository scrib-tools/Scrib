# UI and menus

## What it does
Game UI is data-driven: screens, slots, themes and settings are mod records, styled by CSS, input-routed through a
screen stack. The framework ships stock screens (dialogue, journal, inventory, trade, options, pause, main menu);
the game supplies models, a Morrowind theme and the front-end flow. A Quake-style dev console and a Features panel (Ctrl+F3) exist beside it.

## How it works
- **Core (Bevy-free)**: `superfargoth/crates/sf_ui/src/lib.rs:1` : record kinds `ui.screen/slot/column/theme/preset/
  setting` (`records`), `UiRegistry` (resolved once per mod set, conflicts reported), `ScreenStack` (layers, Common UI
  model; `input_target` `stack.rs:148`, `pauses_game` `:157`), `ViewModel`/`ListModel`, settings store, keymap, l10n.
- **Bevy glue**: `SfUiPlugin` (`sf_ui_bevy/src/lib.rs:204`): resources `UiRegistryRes`, `ScreenStackRes`,
  `UiSettingsStore`; input router (`router.rs`) gives one `bevy_enhanced_input` context per screen and activates only
  the stack target's, above gameplay priority; named UI actions and rebinding (`actions.rs`, `keybinds.rs`); a game's own keys beside an open window, at rest while a key is chosen (`game_keys.rs`); toasts
  (`notify.rs`; the column rises above a shown node marked `UnderToasts`, such as the quick replies, and above a `ClearOfToasts` one, the prompt and its list, where it would reach into it); profile sync (`profile.rs`).
- **CSS**: `sf_ui_css` is the only crate linking `bevy_flair`. `UiCssSourcePlugin` (`plugin.rs:36`, before
  `AssetPlugin`) and `UiCssPlugin`; `compose.rs:80` builds one root sheet per (theme, preset, mod set): framework,
  preset, theme, one layer per mod, player sheet. Screen roots get `preset-*`, `theme-*`, `input=kbm|gamepad` classes.
- **More than is shown**: `sf_ui_screens/src/scroll_mark.rs` `spawn` gives any scrolling list a thin mark at its edge, there only while something is out
  of sight; it takes no pointer. Used by the talk's list.
- **Pages in the world** (`sf_ui_bevy/src/page.rs:60` `Page`): any screen on a flat rectangle of an entity. `Pages::open` (`:168`)
  gives a camera (for `UiTargetCamera` on the screen's root) and an image (for the host's material). The page keeps its size in UI
  pixels at any `UiScale` or image size. Drawn only for a while after opening and after a change on it (`draw_on_change` `:336`; the module docs
  list what it does not notice). `PagePointer::aim` (`page/pointer.rs:39`: a ray or a stick) puts the one mouse pointer on the image
  (`drive_pointer` `:166`), Bevy's own mouse input is off meanwhile. No page open: nothing runs.
- **A page in the hands** (`sf_held_page_bevy/src/lib.rs` `HeldPages::take`): a `sf.interact.page` record (`sf_interaction/src/held_page.rs`)
  as a sheet both hands hold through its object use, read by the camera (`CameraFrame`) and the mouse. The host puts its screen on
  `surface.camera` and pushes it. Refused while the body runs a use or carries something. The mouse is the window's while a screen above the page's takes
  the input (a message box) and over a node with `CoversPages` (a tool's panel). Closing the screen, or whatever `hands_busy` and `watch` name, puts it away (also another screen above it on its
  own layer, `Ended::Covered`: a second menu over the map or the journal closes them; a message box is a layer above and does not); despawning the sheet is all of it (`put_away`). The game readies the body on `PageTaken` (`mw_player_bevy/src/held_page.rs`). Screens on one: the [map](map.md) (`map.hand.enabled`), the journal (`journal.hand.enabled`).
- **Text size** (`ui.size.text`, Options > Interface): one pass over every `TextFont`, `sf_ui_bevy/src/text_size.rs` `enlarge_text`
  (`PostUpdate`, set `UiTextSizeSystems`, after the sheets, before Bevy measures) and `restore_text` (`First`). Never multiply a font by `text_scale` yourself: only a
  measurer that predicts the drawn size does. A box that holds text is `sf_ui_screens/src/widgets.rs` `text_px(px)` (rem, follows `RemSize`), never
  `Val::Px`; a label whose words may be long takes `breaks_words()` beside it (buttons have it).
- **Interface size** (`ui.size.interface`, Options > Interface): `sf_ui_bevy/src/interface_size.rs` alone writes `UiScale`, times `window_growth` on more than 1920x1080 (fonts in `vh` leave that part out), limited by the window
  (`ui.size.min_width_px`, `ui.size.min_height_px`: 107 % at most on 1280x720) and held while a slider is dragged; fonts in `vh` get it in `text_size.rs`.
  A test sets `UiSettings.interface_scale`, never `UiScale`: it is overwritten. The clip test's `RESIZED` lists name the faults of other interface sizes.
- **Clip test**: `sf_ui_screens/src/tests_sizes.rs` opens every screen of the table `demo::sizes` (a new screen gets a row there) at 75 to 150 % in everyday
  and long words; `demo::clip` `clip_faults` finds text cut, spilled or off the screen. `KNOWN` names the faults left and the words they show in. It does not see text over text, nor a word broken inside.
  A line that wraps and is only as wide as its children spaces them by margins, not `column_gap`: taffy sums the two in different orders and breaks it by a rounding error (`hud_edit.rs`).
  The same table runs under the game's sheets, 1920x1080 and 1280x720: `mw_boot_bevy/src/ui_theme_sizes_tests.rs`. A window's maximum is
  `widgets::WINDOW_MAX_WIDTH/HEIGHT` (vw/vh): a percentage does nothing on a root that is not absolute.
- **A list and what is chosen in it** (`sf_ui_screens/src/list_screen.rs` `ListScreen`): groups of rows, and picture, notes, numbers and parts of the focused one. Magic uses it.
- **Pictures without a graphics card**: `mw_boot_bevy/examples/ui_pictures.rs` draws every screen of the same table under the game's sheets, in ten states (mouse, keys, pad,
  long names, sizes), and lists what a program can see wrong; how to: `docs/briefs/ui/pictures.md`. `tools/ui-pictures-page.py` makes one page of them.
- **Books and the journal measure what the sheet draws**: `text_measure.rs` `SheetProbe` / `SheetFonts` read the sheet's inherited font back.
- **Books, notes and the journal** cover the screen as open paper on a dark ground, in shares of its height; letters 2.2vh (the sheet's `font-size` on
  the paper). Journal: `sf_ui_screens/src/journal/book.rs` (`JournalLayout::Screen`: tabs and Back above; `Book`: on a page in the world, ribbons); a list lies on the left page. Books:
  `sf_ui_screens/src/reading.rs` `spawn_reading`, which the game calls, around `RichReader::filling` and `turning_only` (page number, no turning buttons on one view, the wheel turns; Take and Close stand in the line of keys).
- **Fallback fonts**: a sign the theme's font lacks comes from the fonts in `framework/ui/fonts/fallback/` (VFS; one more = one more font file, licences go one folder up), for any
  text: `sf_ui_css/src/plugin.rs` `load_fallback_fonts` -> `FallbackFonts` -> `sf_ui_bevy/src/font_fallback.rs` (ui.md "Fallback fonts").
- **Stock screens**: `SfScreensPlugin` (`sf_ui_screens/src/lib.rs:127`): widgets, keyed row reconciliation, dialogue,
  journal, inventory, container, trade, service list, keybinds, save/load, pause, main menu, options, HUD. A screen is
  a `UiScreenRoot` entity plus its component, pushed on the stack; intents leave as events (`PauseMenuEvent`, ...).
- **A closed screen runs nothing, an open one nobody touches neither**: `sf_ui_screens/src/open.rs`, one row per screen in `screens!` (component, its
  `*Parts`, own causes). Its systems go `.in_set(New::<Row>)` (makes nodes: the screen came), `Told` (input: a message in `Arrived` came) or `Moved`
  (draws: the component, words, colours, keys, focus or stack changed, and one frame more). Whatever else a system reads is a cause in the row:
  time while it runs, `laid_out` for computed sizes, `key_pressed` for glyphs. A draw system that borrows its screen mutably each run stays awake.
  A loading bar without a known progress runs each frame. `tests_idle.rs` `ROWS` opens every screen: a new one gets a line. The HUD's parts run on a change.
- **The UI at rest starts one system** of `sf_ui_bevy`, `track_input_mode`, and none of `sf_ui_css` (`sf_ui_css/src/rest.rs`). There `styles_moved` also holds
  back the nine sets of `bevy_flair` that work on marked nodes; its first three, which look for what changed, run every frame.
  Everything else has a run condition: `sf_ui_bevy/src/rest.rs`, or beside its system (`readers_moved` for an open book, `lines_live`, `parts_moved`, `display_moved`, `profile_due`).
  A new system there gets one too, or `tests_idle.rs` `at_rest_no_system_starts` names it.
- **Fixed words of the stock screens** (`ScreenLabels`, `ServiceLabels`: "Reset page", "Take all", "You pay {n}"): English in the struct's `Default`, their
  Fluent ids in one table, `sf_ui_screens/src/stock_words.rs`, filled from `UiLocalizer` in `PreUpdate` whenever it changes; a message no mod ships leaves
  the word as it is. No list in the game. One more word = field, row, line in the game's `.ftl`; without the row the crate does not compile, without the
  line `mw_rpg_bevy` `stock_words_tests` names it. `leave.rs` `questions` words the two leave questions again while the pause menu is open. An open
  screen shows a new language only where it reads its labels each frame (questions, values); buttons and titles made at opening wait for the next one.
- **Themes**: `ui.theme` records of every loaded mod (the game's: `bevyrrowind/base/records/ui_themes.ron`), taken by `mw_boot_bevy/src/ui_theme.rs` `add`
  (`UiRegistry::set_looks`; again after a saved record file in dev builds). `based_on` puts the base's sheets first in the same layer
  (`UiRegistry::theme_chain`); an unknown base or a circle is left out and warned once. The pick is `ui.theme.active`
  (Options, Interface): `sf_ui_screens/src/theme.rs` `ThemePlugin` writes `UiSettings::theme`, offers the choices (`options_from: "ui.themes"`) and
  turns the framework's focus ring off for a theme with `shows_focus`. An id nobody defines shows the game's own (`sf.tunable` record) and stays
  stored. A mod's `[ui] styles` sheets come from `mw_boot_bevy::mods::ui_sheets`. `ThemeDef::fonts`, `icons`, `sounds`, `presets` have no reader.
- **Frame sets**: `ui.frames` records, picked by `ui.frames.active` (Options, Interface; `default` = the highest `prefer`). `ThemePlugin` writes `UiSettings::frames`; a sheet
  path of a theme with `{frames}` in it follows (`sf_ui_css/src/plugin.rs` `composition`). The game makes one sheet per set at start (`mw_boot_bevy/src/ui_frames.rs` `golden_sheet`).
- **Full screens** (`superfargoth/docs/specs/ui-style.md`, the rules): `sf_ui_screens/src/kit.rs` `full_screen`, `list`, `row`, `tab`, `tip`; a theme styles their role
  classes (`widgets.rs` `role`). A `ui.theme` record may name more `sheets` after its `stylesheet`: `quiet` has `kit.css` and one per screen.
- **The theme `quiet`** (the default): `bevyrrowind/base/ui/themes/quiet/theme.css` on top of the game's sheet; served at `ui/themes/quiet/theme.css` because
  the base folder is mounted whole, so one more theme is a sheet there plus a record. No frames, book, scroll or worn-mark art: plates, inward outlines (no
  room taken), gradients; the page text boxes keep the base's sizes. A picture of the base goes with `-bevy-image: initial` (`background-image: none` sets
  nothing in bevy_flair 0.9). `styles_loading` in a record gives the loading screen the sheet (`theme.rs` `style_loading`); without it the sheet's `.sf-loading*`
  rules reach nothing. Still pictures: item icons until the drawn item is ready, pictures in books, videos, the main menu's own looks.
- **The game's sheet**: `ui/morrowind/theme.css` plus tokens read from `Morrowind.ini` (`ui_theme.rs` `tokens`) and the packed frames (`FRAMES_IMPORT`).
- **Phases**: Boot (intro videos, `mw_exterior_bevy/src/intro.rs`, first launch only, marker `intro_seen`), Frontend
  (main menu, no world), Loading, Playing (`phase.rs:67`). Release start (no subcommand) goes Frontend; `view`/`scene`
  skip to Loading.
- **Main menu**: `main_menu.rs`: Continue (newest save that loads, checked first, [saves](saves.md)), New game, Load, Options, Quit. Two looks, option
  `ui.main_menu.look` (`sf_ui::MainMenuLook`, a class on the root, live: `follow_look` makes a new root). **`classic` (default)**: `menu_*.dds` buttons
  (text without all three files), centred at the bottom, lit by hover or visible focus. **`modern`**: text at the lower left, sizes and colours are the `--menu-*`
  tokens (vh); one focus for keys, pad and a moving mouse (class `focused`, marker, scrim); `MainMenuEntry::detail` is a second line, `picture`
  shows only while the entry is lit. Until the player moves or chooses, a new model focuses its first enabled entry (`touched`).
- **What Continue opens**: `mw_exterior_bevy/src/menu_saves.rs`: classic: Continue and Load by the folder's file names (`any_save`). Modern: `VerifyRequest(Newest)` at open and when the save list closes; its answer gives
  the entries, the line (`mw_saves_bevy::menu::continue_line`) and the picture (`PictureRead`, `save.thumbnail.on`). No answer yet: no
  entries for at most `ui.main_menu.wait_s`, then the others, and Continue joins. No file is read on the frame.
- **Menu background**: `ui.backdrop` records (`base/records/backdrops.ron`, mods add theirs) chosen by `sf_ui::pick_backdrop` under the option
  `ui.backdrop.mode` (Automatic, Drawn, Original) and the files' real sizes; the classic look takes the first `first_found` one, cover fit, no size test; host `mw_exterior_bevy/src/menu_backdrop.rs` (header reads on
  the IO pool, looped `VideoPlayer`, fall-through, fit). Nothing chosen: the gradient of the theme's `.sf-main-menu`. Limits: `ui.backdrop.*`.
- **Rest and wait**: `sf_ui_screens/src/rest_screen.rs` on `kit::full_screen`, one column: note, hours over a slider with less and more (`on_rest_slider`, `RestScreenPart`), the rows Rest and
  Wait; `RestChoice::Cancel` is only the OK of a refusal. Texts: `mw_rpg_bevy/src/rest.rs` (`hours_line` words the time now and the end, `time_in`).
- **Pause menu**: `pause_menu.rs`: Esc opens (HUD screen is the input target of play), a full-screen column: Resume, Save, Load, Options, Main menu, Quit; aside,
  smaller (`PauseMenuModel::aside`): Level up while one is ready, and the windows the device in hand has no key for (`WINDOWS`, `follow_device`). "I am stuck" and the
  HUD's edit mode are actions of the options (`base/ui/options.ron`, `host_actions`).
  Main menu and Quit (a release run saves first for both, `leave.rs`, [saves](saves.md)); `pause = "WhileOpen"` pauses `Time<Virtual>`. The inventory, container and journal records pause too (not `journal_page`, the journal in the hands)
  (U-P4, as OpenMW and Skyrim); dialogue, trade and message boxes keep the world running. Options from `ui.setting` records, stored in
  `profiles/<name>.toml` (`Machine` scope: `<user data>/machine.toml`), written on menu exit.
- **Graphics page** (tunables T5d): `mw_exterior_bevy/src/graphics_page.rs`: rows = `ui.setting` records keyed by the
  preset drivers (`sf.graphics_preset`, `sg.*`), Extremely low..Ultra, Custom shown not picked (`OptionRow::stepped`
  skips `sf_ui::CUSTOM_LEVEL`). A pick sets the driver at `User` (applied live next frame by `drive_presets`);
  `sync_rows` shows the drivers' effective levels and a restart badge on rows touching `Restart` tunables. The picks
  (not command-line or console values) are `Machine` settings, read at start as `User` requests (interactive runs).
- **Screen flow** (menus.md §7): a Menu screen `covers` the ones below it on its layer: they are hidden and not
  pickable (`sf_ui_bevy` PostUpdate: `despawn_closed_roots`, `order_screen_roots`, `hide_covered_roots`, before UI
  layout); closed roots despawn there (`UiSeenOpen`, also one that opened and closed within the frame; opt-out `UiKeepWhenClosed`); handlers act only on the input target
  (`sf_ui_screens::on_target`). The options are a full screen of the kit (`options.rs` `spawn_options`): title, tabs and the
  mouse's Back in the head; the rows at the left with Reset page (asks first), Apply and Revert (while a row is staged) below them; the description
  at the right. Apply is also `UiAction::Context1` (F, pad West) from any row; its key stands on the button. Rows honour
  `enabled_if`/`visible_if`/`order`/`format`. Graphics > **Advanced** lists player-scope feature switches
  (`mw_exterior_bevy/src/advanced_page.rs`, [feature-switches](feature-switches.md)).
- **Apply, keep or revert** (`sf_ui_screens/src/options/apply.rs`): a record with `apply = { Confirm = { keep_seconds = 15 } }` (15 without the
  field, 0: no countdown) is staged until Apply, then on trial in the store (`SettingsStore::begin_trial/keep/revert/trial_left`,
  `sf_ui/src/settings.rs`; counted down in real time by `sf_ui_bevy/src/settings.rs` `tick_setting_trial`). The files keep the old value until
  Keep. A consumer only reads `SettingChanged` (apply and revert are both one). Run-time option lists: `options_from = "<id>"` in the
  record, `SettingsStore::offer_options("<id>", list)` from the app, again when it changes. menus.md §7 "MF-5".
- **What stands on which option page**: `ui.option_page` records (id = the settings' `page`): `order` of the tab, `groups` with the setting keys in
  them, `hidden` (no rows, the values count). A setting named there stands there whatever its own record says (`UiRegistry::option_place`),
  the others on their own page and group, after those. The game's file `bevyrrowind/base/records/option_pages.ron` stands over the framework's
  `superfargoth/base/framework/records/option_pages.ron`. Headings: `set-group-<id>`, shown where a page has several groups.
  `UiRegistry::set_option_pages` (`sf_ui/src/registry.rs`) takes them in `pause_menu.rs`, again after a saved record file.
- **A setting without a row** (`SettingDef::replaced_by`): an old file's value goes to the setting that has one. The mutes: a volume of 0.
- **Key bindings** open from the built-in action `sf.keybinds` (page `controls`), its only way in. A full screen of the kit (`sf_ui_screens/src/keybinds.rs`):
  one row per action; every row and the heads take the same shares of the width (`SHARES`), so nothing has a fixed width. The groups are the
  `ui.option_page` record `keybinds` (`KEYBINDS_PAGE`; rows `<context>.<action>`, headings `set-group-<id>`); an action it does not name follows
  under its context. A new action: a line there (test `every_action_stands_in_a_group`, `mw_controls_bevy/src/lib.rs`). Reset all asks first and is
  dead while nothing is changed. No key cancels a capture (Escape can be bound); it runs out after `CAPTURE_TIMEOUT`.
- **Display page** (`sf.window_mode`, `sf.monitor`, `sf.resolution`, `sf.vsync`; per machine): rows and window sizes in
  `superfargoth/base/framework/ui/display.ron`; rules and the plan in `sf_ui/src/display.rs` (Bevy-free), run on the `Window` by
  `sf_ui_bevy/src/display.rs` `DisplaySettingsPlugin`; the game adds it in `mw_exterior_bevy/src/display_page.rs`. The saved window is
  set in `cleanup`, before the OS window exists, on the release start only; every other run keeps the window its flags say until
  a row changes. Mode first, then the monitor, then the size, a frame each. No exclusive fullscreen. Log line `display:`. menus.md §7 "S3".
  `sf.monitor` holds a name (`Monitors`: numbered from the left when shared); absent = `auto`, still chosen. The saved monitor gets the window in the first
  frame (winit lists none before). One monitor: greyed out by `trait: "multi_monitor"`, which `SettingsStore::set_trait` feeds; any app may report others.
- **Talk screen** (`sf_ui_screens/src/dialogue.rs`, `quiet/talk.css`): fills the window, words left, clear middle, answers right. The host's
  actions are one line (`DialogueView::step_action`: left, right); one with options opens a page in place of the topics and stays open after a try
  (`activate`). `ActionOption::value` stands at the right of its row. Topic names the speaker has nothing on are plain text, as in
  `OpenMW`; a hovered link is lit only while the pointer is on it (`on_dialogue_unhover` -> `pointer_left`; BG-47/48).
  `DialogueView::notice(text)` adds a line nobody says (`EntryKind::Notice`, class `notice` as the journal's); it is scrolled to
  unless the step brought a spoken line, which is read from its top.
  Beside the name, how much the speaker likes the player: `DialogueView::set_standing(Option<Standing>)`, a bar and its number
  (`ScreenLabels::standing`), no focus, no clicks, no gap without one. Switch `ui.dialogue.standing`, read by the host; off in the game.
- **Item grids** (`inventory.rs` `GridPane::bind`, shared by inventory and container): a cell is bound only once its
  nodes exist (a cell spawned this frame binds next frame), rows spawn at their place; icons show at open (IV-1).
  Use on a weapon/armour/clothing/tool toggles equip (`mw_rpg_bevy/src/item_use.rs`, `MwEquipRules`); the avatar's
  `EquippedHeld` follows the hands (weapon, shield, or a light, lit day and night); equipped cells get the `equipped` class (theme: `menu_icon_equip.dds`).
- **Console**: `sf_console` (Bevy-free: commands, typed variables with `SetBy` priority, completion) and
  `sf_console_bevy` (`ConsolePlugin` `lib.rs:34`, `ConsoleSubmit`, `ConsoleVarChanged`). Game front end:
  `mw_devtools_bevy/src/console.rs`: backquote opens it in `view`/`scene` only; `render.*` variables, `on/off/flip`
  switches, any other line runs as MWScript.
- **Reading** (`mw_rpg_bevy/src/reading.rs`): `ReadOpen` (a book's use in the world, Use in the bag) opens the `reading` screen: `RichReader` with the
  record's text, macros expanded by `Rpg::text_for`, key names by `dialogue/key_words.rs`. Its Take writes the plain `TakeRequest`. A text whose record has a skill
  raises it by one at the first opening (`teach`: `StatOp::RaiseSkill`, source `Book`), once per record and character (`BooksUsed`,
  saved; emptied by `apply_identity`); at 100 it is used up for nothing. The open page pauses the world, so the raise and its toast may
  come when it closes. No page sounds, no refusal in a fight.
- **Book text and messages**: `mw_ui` (Bevy-free): BOOK markup to `RichDoc`, MessageBox formatting (ported from OpenMW).
- **Followed quest in the journal** (`sf_ui_screens/src/journal.rs`): with an open quest on the page, a button under the
  list tracks it or stops, sent out as `TrackAsked`; the game applies it (`mw_rpg_bevy/src/quest_track.rs`). What is
  followed and what may be comes from `JournalSource::{tracked, is_tracked, can_track}`; the default offers no button.
- **Sneak eye** (`sf_ui_screens/src/stealth_eye.rs`, part of `hud.crosshair`): drawn from `StealthEyeView`, which `mw_player_bevy/src/sneak_use.rs`
  writes with the Sneak skill's own look at the observers (walkers and fighters, at any distance for the eye); four states, `Searched` with a pupil that looks about (`ui.stealth.glance_s`); off (`ui.stealth.enabled`), scene `level-sneak-eye`.
- **Two layouts of the journal** (`JournalLayout`): `JournalUi::new` is the window, `JournalUi::book` (`journal/book.rs`) an open book that fills
  what it is drawn on (a page in the world): ribbons Journal / Quests / Topics, an open list on the left page, one page at a time beside it. Its parts have their own names (`sf-journal-open`, `-leaf`, `-foot`, `-ribbon`) because the themes give the window's their pixels.
  Both follow the world's revisions (`quests`, `journal`, `topics`), the followed quest and `JournalSource::labels_version()`, never `is_changed()`:
  a source whose words can change must raise that number (`Rpg` does where `dialogue/words.rs` and `services::sync_clock` replace its words and calendar).
- **The journal in the hands** (`journal.hand.enabled`, live, off; `mw_rpg_bevy/src/dialogue/journal_open.rs` `toggle`): J and the pause menu's Journal put
  `JournalUi::book` on the page record `journal` (`object_use.ron`, use `book.hold_open`), screen `journal_page`: time runs on. Free camera, no body, or hands that can't
  hold a page: the window, screen `journal`, which pauses. `--open-ui journal` is always the window. While it is open no talk can begin (`menu_open`), as with the map: a script's greeting waits, a guard's arrest puts what is in the hands away and talks (`talk_requests.rs` `talk_on_request`; under the window it is dismissed). Nobody has seen it yet (2026-12-24).
- **I am stuck** (Options, Gameplay: the action `player.stuck`; while dead, in a fight, seated or climbing a notice says why not): message `FreePlayer`, `mw_player_bevy/src/unstuck.rs`.
  The place comes from `sf_nav_bevy/src/free_place.rs` (`nearest_free_place`: rings around the body, the navmesh's nearest point, room for
  the capsule, `sf_controller/src/standing.rs` `open_way` back to the body: no wall between, no gap in the ground). Without a mesh the ground
  alone decides. None: `last_ground` if elsewhere, else the arrival spot, else (came in right here) the nearest place through anything (`Way::Any`), else a message.
  Asked again within `again_s` near where it was put (a pit): the arrival spot first. The fall one was in is forgotten (`put_back`, the fall guards' too). Tunables `nav.free_place.*`.
- **A book or note of the world in the hands** (`reading.hand.enabled`, live, off; `mw_rpg_bevy/src/reading.rs` `open_text`): `RichReader::filling`
  (`sf_ui_bevy/src/reader.rs`: as large as its node, own part names `sf-reader-leaf`, `-foot`) on the page record `book` or `note`, screen `reading_page`: time
  runs on. The copy is not drawn meanwhile (`Lifted`, given back when the screen goes). From the bag or without free hands: the window. Nobody has seen it yet (2026-12-24).
- **Notices and subtitles** (`sf_ui_bevy/src/notify.rs`): `Toasts` (part `hud.toasts`, upper left in play) and `Subtitles` (`hud.subtitles`, lower middle, at most two), each a column under no screen, a `UiStyleRoot`, or no sheet's font reaches it. Colours: the sheet (`#sf-toast`, `#sf-subtitle`), else `NotifyColors`; `fade_lines` (`Last`) fades whichever it is.
  The game writes `ScreenOverPlay` (`mw_player_bevy/src/hud.rs` `show_hud`): over a full screen notices move to the lower middle and no subtitle shows; a script's `Say` is a notice there (`dialogue/notices.rs` `spoken`).
- **HUD layout** (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`; ui.md "HUD layout"): a part's node carries
  `HudPart(id)`, its record is `ui.hud_part` (`framework/records/hud_parts.ron`), an arrangement is `ui.hud_layout`. `HudLayout`
  settles player over chosen over record; `place_parts` (`PostUpdate`, after the theme) moves and scales, `fade_parts` (`Last`) and
  `unfade_parts` (`First`) multiply colours. A part nobody arranges is never written. `HudBoxes::drawn(id)` gives its box. The game
  loads the records in `mw_player_bevy/src/hud.rs` `add_layout`. A point projected into `Val::Px` is divided by `UiScale`.
  - *Player's file* (`sf_ui/src/hud_file.rs`): `<profiles>/<profile>.hud.ron`, one `HudLayoutDef` in the words of the records.
    Read when `UiProfile` arrives or names another file (`load_player`), written only by `HudLayout::keep(layout, profile)`
    (temporary file, then rename). One that does not read is left alone; `keep` moves it to `<profile>.hud.broken.ron` first.
  - *Setting* `ui.hud.layout` (row in `bevyrrowind/base/ui/options.ron`): the `ui.hud_layout` under the player's own. The record
    gone: the game's own (`sf.tunable`), else the parts' defaults (`HudLayout::chosen`). `sf_ui_screens/src/hud_layouts.rs`
    offers the records as `hud.layouts`, a missing one marked.
  - *A part a record makes* (`sf_ui_screens/src/hud_shown.rs`): a `ui.hud_part` with `shows` (`Mark`, `Bar`, `Text`, `Image`) gets
    a node `.sf-hud-part.<id, dots as dashes>` under each HUD root, made and taken away by `sync_shown_parts` as `HudLayout`
    changes (`HudParts::shown_part(id)`). `sync_hud` and `sync_hud_marks` fill it and leave its bar or mark out of the common
    column. `label` and `sample` are for the edit mode. A mod's own `.ftl` is not read by the game.
  - *Edit mode* (`sf_ui_screens/src/hud_edit.rs` `HudEditScreen`, draft and undo in `sf_ui/src/hud_edit.rs` `HudEdit`): spawn it on
    the record `hud_edit` (`bevyrrowind/base/records/screens.ron`). Shows its draft by `HudLayout::set_player`, writes by `keep`, puts
    back on removal (`on_hud_edit_gone`). Boxes: `HudBoxes::arranged` (physical pixels). `UiNavEvent::repeated` tells a held
    direction. Opened by the options' action `ui.hud.arrange` (`sf_menu_bevy/src/pause.rs` `open_hud_edit`), the options stay under it.
    Mouse: observers on `HudEditBox`; a pointer's `distance` is in window pixels, times `scale_factor() / UiScale` it is physical.
    Lining up: `sf_ui/src/hud_edit.rs` `snapped`. HUD nodes over a menu (toasts) are `Pickable::IGNORE`, or they take its presses.
- **Followed quest on the HUD** (`sf_ui_screens/src/quest_line.rs`, `QuestLinePlugin`): slot `hud.quest`, its own node under
  the HUD root (a foreign child of `sf-hud-marks` is dropped by `KeyedChildren::sync`). The game writes `QuestLineView` and
  counts `changes` up for news; `quests.hud.*` say when it shows (`sf_rpg_ui/src/tracked_line.rs`). Off in the game (DJ-17).

- **Player view rows** (Gameplay page, group `view`): mouse and controller sensitivity, invert up and down, field of view: `ui.setting` rows of
  `base/ui/options.ron` named after their tunables (`mw_rpg_bevy/src/player_options.rs`), to the camera in [locomotion-and-action](locomotion-and-action.md).

- **Pause menu's host** (`sf_menu_bevy/src/pause.rs` `add`, both games): keeps the play screen open if the game wants it, opens the menu on its
  `OpenMenu` when the game's condition says yes, lists the `ui.menu_entry` records (`UiRegistry::menu_entries`; `aside` = under the others, `action` = left out while the device in hand has a key for it), carries out Quit, Main menu,
  Options. A game leaves out or greys an entry in `PauseMenuSystems::Offer`, carries out its own in `::Answer`.
- **Leaving** (`sf_menu_bevy/src/leave.rs` `add`, both games): exit save, its notices, the window's close button (`close_when_requested` off).

- **Play by gamepad**: the game's actions are `Control` rows of the `gameplay` context (`mw_controls_bevy/src/lib.rs`), each with
  its pad button, stick, or a named other way (a pause menu entry); the layout is in `ui-adapter.md` "Gamepad in play". D-pad up is `Control::ZoomHold`: tap switches the view, hold and
  the look stick zoom (locomotion-and-action.md); Toggle POV keeps Tab and an empty pad slot. The journal
  opens by its action (J, no pad button) or the pause menu's Journal entry (`mw_rpg_bevy/src/dialogue/journal_open.rs`, `JournalOpen`).
- **Line of keys (mouse, keys, pad)**: `sf_ui_screens/src/legend.rs`: one bar of its own at the bottom (`sf-legend`), over the input target (a message box too),
  never for the HUD layer; a click on a hint is its key (`UiActionPress`, `sf_ui_bevy/src/router.rs`), "Select" only on a pad; the buttons come from `UiKeymap`. `ui.legend.enabled`,
  on by default. Every stock screen, books and message boxes give a list from their live state: in `legend_of`, or `legend()` beside the screen's
  input function (change both together). A button that does nothing now is left out. The worn view's line begins beside the body (`LineStart`).
  A new screen: `legend()`, an arm in `legend_of`, a line in the table `STOCK` (`tests_legend.rs`), which
  `tests_pad.rs` also opens, moves in, confirms and closes with a pad alone.
- **Right stick in menus**: `UiAction::ScrollStick` → `UiScrollEvent { screen, pages }` each frame, real time, `ui.scroll.stick_speed`
  (`sf_ui_bevy/src/scroll.rs`). `scroll_areas` moves any `Overflow::scroll_y` node of the open screen: a text without focusable
  parts, else the focused list, else the first. Screens that move their content themselves (item grids, map) read the event in
  `sf_ui_screens/src/stick_scroll.rs`. The cursor in menus follows the device in use: `sf_player_bevy/src/pause.rs` `MenuCursor`.

- **Words over a head** (`superfargoth/crates/sf_ui_bevy/src/over_heads.rs`): `WordsOverHead` on a body keeps one text node over it (`#sf-words-over-head`), through the camera a game names (`WordsOverHeadPlugin`); who sets it takes it away. The sample's shouts use it.

## Bevy features used
`bevy_ui`, `bevy_enhanced_input` (contexts), `bevy_flair` (CSS), `bevy_text`, `DirectionalNavigationPlugin`
(gamepad focus, `sf_ui_bevy/src/lib.rs:211`), `Time<Virtual>` pause.

## Switches and counters
Console variables (`help`, `vars`); settings `sf.intro_videos` (`first_launch`/`always`/`off`); `--off` parts do not
touch UI. `ui_frames` (`mw_boot_bevy/src/ui_frames.rs`) holds the Morrowind frame art.

## Known limits
No Credits screen. Options changes apply only where a consumer reads the store (audio, graphics and the rows of `options.ron` do); the
rest are stored. No console in screenshot or benchmark runs. Visual state of menus is owner-judged (`visual-checks`, MM-1).

## Death screen (2026-12-18)
`sf_ui_screens/src/death_screen.rs`: backdrop fade (0..1 from the app), window at 1, entries Load most recent save (absent without a
save), then those in `DeathScreenModel::offers` (default Choose a save, Main menu; `Respawn` "Respawn" for a game whose dead
return, as `sf_sample/src/death.rs`); Back ignored, no timeout. Its life is `sf_death_bevy/src/screen.rs`
(`DeathWindow::keep` in one system of the game's, after `DeathSystems`, behind `death_screen_waits`; `load_chosen`); the game hands in the offers and the
last save's line (`mw_saves_bevy::death`, the sample's `death.rs`). Record "death" (Menu layer, no pause); Fluent `death-*`. Spec `player-death.md`.

## Specs
`superfargoth/docs/specs/ui.md`, `menus.md`, `console.md`, `journal-ui.md`, `ui-text.md`;
`bevyrrowind/docs/specs/ui-adapter.md`.

## Inventory: the Carry view (C1, 2026-12-15)

`InventoryScreen::with_layout(InventoryLayout::Carry).with_data(data, sort)`: a full-screen view (`sf_ui_screens/src/carry.rs`:
`spawn` the layout, `sync_carry` all but the grid). The grid, focus and input are the window layout's (`inventory.rs`), with
quiet cells (`GridPane::spawn_quiet`: icon, count above 1, one marker, no name) and one focus frame moved to the focused cell.
Cells are `ui.inventory.cell_px` of a 1080 px high screen and scale with it (`InventoryGridStyle::quiet`).

- **Data** (`sf_ui_inventory/src/records.rs`): `inv.tab`, `inv.sort`, `inv.category` (rank, verbs, headline stat; a verb with `needs` shows only while that on/off tunable is on), `inv.stat` ->
  `InventoryData`. Defaults `base/framework/records/inventory.ron`, Morrowind's rows `bevyrrowind/base/records/inventory.ron`
  (tab labels are GMST ids). A saved file reaches an open screen (`reload_data`).
- **Scroll:** the window follows the focus on keys, pad, a new order or category only (`InventoryGrid::frame`); hover and click go
  through `point_at` and never scroll; a stack that leaves hands focus to the one now at its place (`settle_focus`).
  The wheel glides (`glide_by`, `ui.inventory.scroll_ease_s`); the scrollbar strip drags and jumps (`GridScrollbar`).
- **Container screen** (`sf_ui_screens/src/container.rs`): on `kit::full_screen`: one head with both names (your load under yours), their grid,
  the focused item's panel, your grid. Text sizes: `themes/quiet/loot.css`.
  Both panes use the bag's quiet cells (`GridPane::spawn_quiet`, size `ui.inventory.cell_px`), each scrolls alone. The panel is the
  bag's (`carry.rs` `Detail::sync` over a borrowed `Shown`); the comparison is asked with `ContainerIntent::Focused` and answered by
  `mw_rpg_bevy/src/inventory_ui.rs` `compare_loot` (`InventoryView::compare_with`: a stack id belongs to one holder). The keys stand in
  the line of keys. `ContainerScreen::owned` puts "(owned)" in the heading, "Steal all" in the line of keys and
  the class `owned` on the heading (`mw_crime_bevy` `say_owned` sets it); its pane shows contents / limit. A move in is asked of
  `mw_rpg_bevy/src/inventory.rs` `can_store`; a refusal is a toast with the game's message.
- **Item size** is a player option: `bevyrrowind/base/ui/options.ron`, rows whose id is a tunable's name
  (`mw_rpg_bevy/src/player_options.rs` gives the rows, `sf_ui_bevy/src/tunable_rows.rs` `TunableRowsPlugin` sets the tunables, for any game; `keep_tunable_rows` leaves only rows with a declared tunable, each at the value in force, as `sf_sample/src/options.rs` does); one more such option is one more row and its words. Benchmark and screenshot runs insert `IgnoreKeptOptions`
  (`mw_exterior_bevy/src/exterior.rs`, the graphics page's condition): no row's kept value applies at start there.
- **Key glyphs** follow the keyboard (`KeyQ` reads A on AZERTY): `Keymap::key_names`, filled by `sf_ui_bevy/src/device.rs`
  `read_key_names` (Windows layout, real window only) and `learn_key_name`; use `Keymap::glyph` / `input_glyph`, never `sf_ui::glyph`.
- **Reserved inputs:** `Keymap::reserve("ui", "mouse:Left")` (`sf_ui_bevy/src/actions.rs`): no menu action takes the click; a
  saved binding that has it falls back to its default, a capture waits for another input.
- **Saved bindings against new defaults:** a default the profile does not name gives way to the same input saved on an action it conflicts
  with (`Keymap::load_tables`, `register`): that action starts unbound there, one warning a start; it is not written to the profile, so
  freeing the input brings the default back at the next start. A `required` action keeps its last input and the conflict shows. "Keep
  both" writes both actions down.
- **A context switched off while its button is down** (`require_reset`): the switch runs before `EnhancedInputSystems::Prepare`, else play
  hears the button for one frame (`mw_rpg_bevy/src/dialogue/replies.rs` `sync_context`, `mw_controls_bevy/src/lib.rs` `sync_list_context`).
- **A key capture ends by itself** after 5 s without a valid input, in real time (menus pause `Time<Virtual>`): a pad player's way out of
  a keyboard slot.
- **Verbs:** A does the category's first verb (none: nothing is offered), RS click / C cycles the sorts. Split, pick up and
  drag are the window layout's only.
- **Load (INV7, 2026-12-20):** the bar shows carried / limit once the game calls `set_capacity`: `inventory_ui::feed_capacity`
  (the sheet's `Role::CarryCapacity`); carried = every piece in the bag (`mw_rpg_bevy::stats::feed_carried` -> `Inputs::carried`).
  In play the body's `ActionMoveLimit` (`mw_player_bevy/src/encumbrance.rs`, rule `mw_combat::load::LoadParams::move_limit`,
  tunables `inventory.load.*`) refuses Sprint, scales speed and sprint/jump stamina (inventory.md "Weight").
- **An item's magic** (`mw_rpg_bevy/src/item_magic.rs`): `ItemMagic::over(&catalog)` adds how it is cast, charge left of full and the effects
  to `ItemInfo::line` (several lines) in every window that lists items; words from the magic window's `Page::item`. While the switch of
  its kind is off, or nothing carries it there (a target spell while `magic.bolt.enabled` is off; ammunition), the first line says it does nothing yet. A new item window wraps its catalog too.
- **Game side** (`mw_rpg_bevy/src/inventory_ui.rs`): `CarryCatalog` (number and line of text), `compare_focus` (against the worn
  item), `note_new` (marker from `ItemsTaken`, cleared on focus), `CarryMemory` (last tab and sort, this session). The
  container window has no tabs; the trade window has its own rows and the same tabs without Equipped.
  Both describe their panes with `CarryCatalog` and compare the focused item, of either side, with the worn one
  (`compare_loot`, `dialogue/trade_screen.rs` `compare`: `InventoryView::compare_with`).
- **Feel** (C2): a screen writes `UiFeelEvent { action, variant, on, from }` (`sf_ui_bevy/src/motion.rs`); the `ui.feel` row of the
  action says motion verb (`sf_ui/src/motion.rs`: Slide, Pop, Fly, Fall, Shake, Fade), the tunable with its seconds, and the cue.
  `<action>.<variant>` (`ItemInfo::feel`, else the category) overrides per kind. `UiMotion` is a `UiTransform` in real time, put
  at rest when removed; `GridPane::bind` removes it when a cell takes another stack. `UiCue` -> `mw_rpg_bevy/src/feel.rs` -> audio.
- **Every other screen** (`sf_ui_screens/src/feel.rs`): rows `screen.open`, `.move`, `.choose`, `.back`, `.refuse`, each also `.<screen id>`. The body of a
  screen (`ScreenBody`, set by `kit::full_screen`) glides in; what follows from a press is not told again; the bag is left out.
- **Two views, one place (W2):** header tabs + slide (`slide.rs`), the Wear view on `sf_stage_bevy`'s stage (whole body until a slot is
  pointed at or chosen: `InventoryScreen::wear_aimed`), page-turn cues (`FeelDef.sounds`), the scrollbar's glide
  (`GridScrollbar.mix`, `ui.inventory.scroll_glide_s`; reduced motion jumps). **See all** (R / pad Y on a slot): `InventoryScreen::see_all`
  -> `InventoryView::set_fit(slot)` (field `fits.<slot>`), chip `sf-carry-fit` (`InventoryButton::ClearFit`), R clears; the Character tab
  returns to the slot. A meal with no effect shows the game's `sNotifyMessage50` as a toast (`mw_rpg_bevy/src/item_use.rs`
  `show_fizzle_message`; toasts sit above the open inventory); drops of one pause use `drop_place_beside` (`sf_player_bevy/src/drop.rs`, the sample too) (`items.drop.spacing_m`).
- **Answers:** the host calls `InventoryScreen::answer(stack, InventoryOutcome)`; `Refused(key)` shows on the item's line.
- **Hold to repeat:** `repeat_held_verb`, only for `Verb::repeats()` (Use). Carry cells act on the press (`ActivateOnPress`).
- **Wear view** (W1, 2026-12-16): the same `InventoryScreen`, `switch_view()` swaps the parts (`sf_ui_screens/src/wear.rs`) and keeps the model;
  action `switch_view` (T, pad LT). Slots, names and empty icons: `inv.slot_layout` rows; what fits: `ItemInfo::fits`, filled by `CarryCatalog`
  from `MwEquipRules::slots_of`, and only for a category that offers `Equip`. `CarryMemory` reopens the last view and slot.
- **Stage (W2a, 2026-12-16, replaces the camera framing):** `mw_rpg_bevy/src/wear_camera.rs` `stage_the_body` puts a `StageView` (`sf_stage_bevy`) on
  the `sf-wear-stage` node (`WearStage` on the root) while Wear shows and takes it away on Carry or close; the game camera never moves. The body is
  drawn again as `StageCopy`s (`sf_character_bevy/src/stage.rs`) by a camera and lamps of its own (`inv.light_set` `stage`, `stage.*` tunables),
  so no wall is in the way; `StageBackdrop` on `sf-wear-dim` darkens the place (`stage.backdrop.dim`). The player avatar with `OnStage` is shadow
  only in the world's view (`mw_player_bevy/src/avatar.rs`). `BodyBones` gives a bone's place in body space (x = the body's right = -x of the
  engine); `framing_shot(db, slot, bone)` is the first `inv.framing` row (a slot's own first) whose bone exists; the last shot stays while a body
  is rebuilt. The picture is live; a change of parts is drawn into a second image (the two take turns) and the node changes over on the first frame whose
  parts all have a compiled pipeline (`DrawProbe::{drawable,left}`), so clothes show one drawn frame after the body has them (one more with the render
  thread) and never half. At most `stage.wait_s` (5 s), then a warning says what was missing. The glide is in real time: the pause doesn't
  stop it. One more shot: an `inv.framing` row with its slots and bone.
- **"All" entry (inventory C, 2026-12-16):** an `inv.slot_layout` row with `all: true` (framework records, order -1) is the column's first entry, not a slot (`InventoryScreen::on_all`, `wear.rs`): the
  view opens on it, the camera shows the whole body (`wear_aimed` is false there), its list (`settle_all`) is every row with an Equip verb and a slot it fits, grouped by that slot's place in the column, worn first, arranged only on entering or when the set of pieces changes (wearing one moves none). It draws in a grid in the Wear view's item cells, windowed by hand (`AllList::frame`), with the bag's scrollbar (`list_thumb`). Click/Enter/pad A: `Wear{stack, slot}` with the slot it is worn in, else the first free slot it fits (`target_slot`); X takes off the focused worn piece; R is not offered; shoulder buttons = up/down. Mouse rest on a slot shows it and leaving returns to the chosen entry (`WearState::back`). Group names are not drawn (no header rows in the grid).
- **Drag and drop (W3-D, 2026-12-16):** `sf_ui_screens/src/wear_drag.rs`, mouse only. A list item let go on a slot it fits or anywhere on the stage is
  worn (`drop_intent`; glow = `body_takes`); a worn piece let go away from the body or on the list comes off. The host answers `BodyAsk` with the piece
  under the press and the places the body covers (`mw_rpg_bevy/src/wear_camera/body.rs`, `sf_character_bevy/src/pick.rs`). A slot the mouse rests on
  stays chosen (`rest_on_slot`). The stage's camera is never on the window (`sf_stage_bevy` `build`), or the UI moves to it (BG-312).
- **Idle on the stage (W3-B, 2026-12-16):** `mw_rpg_bevy/src/stage_idle.rs` picks an `inv.stage_idle` row and drives the stage's double
  (`StageDouble`, [animation](animation.md)) in real time; one more way to stand = a row. Switch `ui.inventory.stage_idle.on`.
  What the player holds is out there whatever the world shows: `pick_row` sets `StageReadiness` (drawn with a weapon in the main hand,
  at ease without), and the double's stance and torch arm come from `HeldRules::graph_params` at that readiness, not from the world's graph.
- **Wear view, W3-A (2026-12-16):** one full-screen dim `sf-inventory-dim` on the root behind both pages (`ViewSlide::dim`, `WearStage.dim`): still while pages slide;
  `StageBackdrop` blends it from the bag's scrim to the chosen `inv.backdrop` row (`BackdropChoice`; add a background = a row: colour, image, glow colour/strength/reach, `dim`
  factor). The leaving page is placed one width from the arriving one (`slide::advance_leaving`, after `UiMotionSystems`). Slot mark: node `sf-wear-mark`, style `.sf-wear-mark` in the
  theme with `--quiet-mark-color/-width` (kind = which `border-*-width` sides the rule sets). A click on a slot selects; right click / X (`Context3`) takes off what it wears.
- **Drop** (INV4): an `inv.category` row lists it under `more` (`SideVerb`), which can never be the main action. `UiAction::Context1` -> `InventoryIntent::Drop` (a stack opens the shared count dialog, `CountFor`) -> `DropItemRequest` -> `item_drop.rs` `apply_item_drops`: place (`drop_place`, `items.drop.*`), bag to overlay in one step, answer. `LooseMark` lets another host (crime: stolen lots, blob `mw.stolen`) keep its mark on the placement and `shrink` it when one piece of a dropped stack breaks (`breakable.rs` `take_out` lays the rest again as a new placement). The pieces keep their condition, charge and other properties (`mw_interaction` `LooseItem`); `name_lying` adds a filled gem's soul to the use prompt's name. A change to a dropped item never stamps it (`PlacementOverlay::mark_change`); an item with no model is refused (`inventory-refuse-no-model`).
- **Eat** (INV5): the `ingredient` category lists Use as "Eat"; `item_use.rs` `apply_item_use` branches on INGR: `mw_effects::map_ingredient` (OpenMW 0.49.0 `rollIngredientEffect`, first effect only, roll 0 to 99 from the seeded rolls, a miss uses the piece up, no first effect or no MGEF refuses). Sound `Swallow` through the `inventory.use.ingredient` feel row.
- **Pictures** (P1b): `ItemInfo::{model, keywords}` -> `ItemPicture` on the node (`set_picture`, `sf_ui_screens/src/inventory.rs`) -> `sf_item_pictures_bevy` `show` (PostUpdate, after the layout) -> `Pictures::ask` (`sf_picture_bevy`). Game side `mw_rpg_bevy/src/item_pictures.rs`: model path, rows, texture stamp, folder `<cache>/pictures`. One more kind of item: an `inv.icon_rule` row. Container and trade windows keep their icons. A query of "the" camera says which (`tools/camera-census.mjs`).
- **On the body** (INV6b): `item_use.rs` `wear_equipped` writes the worn items (no hands, no ammunition) to the avatar's `CharacterState::worn`; the character rebuilds
  behind the old outfit. Starting clothes: `Rpg::give_starting_outfit`, at a new game and once for a save whose `mw` player blob is older than v2 (`mw_saves_bevy`).

Test scene `level-inventory`. Look: `.sf-carry-*` and `--quiet-*` in the theme sheet.

**Character creation** has two screens over one flow record (`sf.chargen.flow`, `base/records/chargen.ron`): tabs (`sf_ui_screens/src/chargen_screen.rs`, the default) or,
with `show: windows`, one window after another with Back (`sf_ui_screens/src/chargen_windows.rs`; order: `sf_rpg/src/chargen/walk.rs`). Host: `mw_rpg_bevy/src/chargen_screen.rs`, `chargen_windows.rs`. Console: `chargen screen [tabs|windows]`.
The windows' events name their window, and typing goes out before the press that came with it (`chargen_windows_input`), so a late event never lands in the next window; the review's OK leads to the window that lacks a pick.
The race window (`layout: portrait`, `chargen_figure.rs` in both crates): a slider turns the figure, `stepper: true` shows a list as a line with arrows. The screen keeps the angle (`ChargenWindowsScreen::turned`), the host yaws the body, not the root: the stage's camera and lights go with the root.
A window may have `ways` to its pick: then it opens as a menu (`pick`: its list; `build`: a form record `sf.chargen.form`, `base/records/chargen_class.ron`, values and swapping in `sf_rpg/src/chargen/build.rs`; `questionnaire`: questions that find the pick, a record `sf.chargen.questionnaire`, `base/records/chargen_questions.ron`, asked by `sf_rpg/src/chargen/questions.rs`; the player's own come from `Morrowind.ini`, `mw_rpg_bevy/src/chargen_questions.rs`; without them the way is not in the menu). Host: `mw_rpg_bevy/src/chargen_ways.rs`; the made class is the pick `draft:class` until the character is taken (`chargen_made.rs`). On the screen, `ChargenWindowPart::Buttons` (menu, form, chooser, a question's answers) stacks the window: text and fields over columns of buttons, and `done: None` is a window without Done. The menu has one only while the pick is in no list (a class of their own, whose name it says): `chargen_ways.rs` `kept`.
In the tabs, Confirm leads first to a tab the player never opened when it must be seen (`ChargenTab::must_see`; the host: every required text step, so the name).

**Text fields**: Bevy's `TextInput` (its plugin is in `DefaultPlugins`). While an `EditableText` has the focus and the keyboard is in use, `sf_ui_bevy/src/router.rs` `Typing` leaves it the letters, Backspace, left and right; up, down, Enter and Escape still reach the screen. First user: the creation screen (`sf_ui_screens/src/chargen_screen.rs`).

**Typing with a pad** (`ui.typing.enabled`, on; `superfargoth/docs/specs/pad-typing.md`): Confirm on a focused `EditableText` while the pad is in use makes the router send `UiTypeText` instead of `Activate` (`sf_ui_bevy/src/router.rs` `PadTyping`). `sf_ui_screens/src/type_screen.rs` opens the Modal screen `sf.typing` with its own copy of the text (`sf_ui/src/typing.rs` `Typist`); Done writes it into the field, Back does not. The letters are `ui.type_keys` records (`base/framework/records/type_keys.ron`), `ui.typing.keys` names the one in use (Options, Controls; the choices are the records, `type_screen.rs` `offer`); the game hands them in with `TypeKeys::set_records`. No screen record or no letters: Confirm activates the field.

**Level-up screen and HudMarks** (BG-340): `sf_ui_screens::level_up_screen` fills the screen on `kit::full_screen`: a `kit::row` per stat (name, value, `ListDetail`, pickable) with Confirm fixed under them, at the right the class's picture (own pixels at most) and what the focused stat does; the mouse focuses too, a picked row is `selected` with a mark, a pick past the count replaces the last, Back closes and `HudMarks` a quiet top-right line any system keys by id (`level-up-mark`); the host is `mw_rpg_bevy::level_up`, the pause entry follows `LevelUpState.menu_entry`. Test scene `level-sparring`, panel tab Level up.

**Enemy bars are themeable** (a5c40628, BG-126): each part of the target and boss bars carries the name `#sf-enemy-<target|boss>-<part>` under `sf_ui_bevy::UiStyleRoot`, which `sf_ui_css` gives the theme sheet, so a sheet rule restyles it. A colour the sheet writes becomes the bar's base colour (`BarColor`); the fade multiplies that base, never replaces it.

**Loading screen**: the host is `sf_menu_bevy/src/loading.rs` (`LoadingScreenPlugin`: a random picture of `LoadingPictures`' folder, progress from streaming or, without it, from the reveal gate, silence, its place under the fade's black). The game hands in `splash/` (`mw_exterior_bevy/src/loading_screen.rs`) and ends the phase itself (`phase.rs`); a game that does not stream uses `ends_when_drawn` with `sf_world_bevy::RevealGatePlugin`, as the sample does.

- **A save whose place is gone** (its mod was taken out): `Streaming::is_unavailable` ends `Loading` at the main menu (`mw_exterior_bevy/src/phase.rs` `loading_done`), as a failed load does.

**Character window** (U-P7): `sf_ui_screens::sheet_screen` is generic, on `kit::full_screen`: columns of sections of `kit::row` (name, value, a thin progress line), at the right `list_screen::write_detail` for the focused row (`SheetRow::over`, the lines of `detail`, `blocks`); a changed value has the class `better` or `worse` (`person.css`). The host is `mw_rpg_bevy::character_sheet`. Sections are `sf.stats.section` records (`sf_stats::page`, `bevyrrowind/base/records/character_sheet.ron`), two columns. A stat's words: Fluent `stat-<key>-about`; a skill's words and governing attribute: its `Skill` record. The Level row lists what each attribute would gain (`LevelingModel::offer`); while `LevelUpState::menu_entry` holds it has the key `level_up`, and choosing it writes `LevelUpAsk(OfferTrigger::Menu)`: the level-up opens over the sheet. Opens from the pause menu's Character entry; the `character` action has no default input (rebindable: a player who binds it opens and closes the window with it); the world pauses. `toggle` opens it only with a player sheet, no Menu or Modal screen and no loading screen. The focused row scrolls into view (`widgets::scroll_to_focus`, shared by every `ScrollArea`).

**Magic window** (U-P6): the same `sheet_screen`, with rows that can be chosen: a `SheetRow` with a `key` sends `SheetRowChosen { screen, key }` on click or confirm; `chosen` draws the mark at its start (`sf-sheet-mark`, class `chosen`), `muted` makes it quiet (class `muted`, colour in the theme sheet). The mouse focuses the row it comes over, not one that scrolls under it at rest. Host `mw_rpg_bevy::magic_window`, opened by the pause menu's Magic entry, no key; the world pauses. Groups are `sf.effects.book_section` records (`sf_effects::page::arrange`, `bevyrrowind/base/records/magic_window.ron`), the screen's record is `bevyrrowind/base/records/screens.ron`. A pick is `PickSpell` (`mw_rpg_bevy::cast::readied`): `Readied` shows it at once, the book's selection follows on the next fixed tick (after closing). A quiet row's first line says why: it only flies (`magic-not-yet`, cannot be picked), no effect of it is built (`magic-no-effect`), or the caster is refused now (`spell-*`); the last two can be picked. Items cast by hand (`CastItems::iter`, none while `magic.items.enabled` is off) are listed by the sections that name what a cast costs (`items: [Charge]` or `[Piece]`), a row per stack with the charge left of the full one or the count; the pick is `PickItem`, which wears the item in the paused world too. Their row key is `ITEM <stack>`: ids are lower case, so no spell has it. Several `SheetScreen`s can exist: each host filters on its `UiScreenRoot` id.

**Repair screen** (off with `self_repair.enabled`): the same `sheet_screen` again, no part of its own: host `mw_rpg_bevy::self_repair_screen` over `self_repair`'s session, both end together (`follow`). A piece's row key is its stack's number, so choosing it is one try. A sheet's focus is a place, not a key: a host whose rows come and go moves it after writing the model (`settle`: the row it was on, else the one now there, else the last, else Close). The result stands in every row's `detail`, so the mouse never hides it.

**Composing screen** (spellmaking, off with `spellmaking.enabled`): `sf_ui_screens::compose_screen` is generic: a full screen of three columns: options at the left, those in already on a plate (a question takes their place), entries in the middle with the open one's values and Done/Remove under it, a name field, totals and Make at the right; no Close button, Back leaves; the app fills `ComposeScreenModel`, the screen sends `ComposeIntent`. `ComposeScreen::settle` moves the focus when parts appear or go (a question's first answer, an entry's first value, back to where it came from). It takes Back itself (`UiHandlesBack`): question, values, then `Close`. A held left or right repeats one step at a time (`NavRepeat`). The host is `mw_rpg_bevy::dialogue::spellmaking_screen` over `spellmaking`'s session; both end together (`follow`), and the world goes on as in the conversation under it. Shared by several screens (`widgets.rs`): `text_field`, `spawn_slider`, `column`, `line`, `scroll_box`.

**Making screen** (alchemy, off with `alchemy.enabled`): `sf_ui_screens::craft_screen` is generic (a list of items with a notebook's pages last, places, result lines, a name field, an amount, Make; an empty `amount` takes its line away, as while too little is chosen; the app fills `CraftScreenModel`, the screen sends `CraftIntent`; a page asks with `CraftIntent::Page(key)`, one that is not `ready` is quiet and does nothing; an item with `taste` has a button for it under what the middle says; an empty `name_label` takes the name away); the host is `mw_rpg_bevy::alchemy_screen` over `crate::alchemy`'s session. The screen and the session end together: a session without its screen on the stack is closed (`follow`), so Back needs no handling. A name field reads its typing only once the model has reached it (`CraftScreenParts::seen`), or the empty new field would count as an emptied name. A press focuses its part (`on_craft_press`): a text field sends no `Activate` on a click.

**An action in the options** (`ui.setting` with `kind: Action`): a row with its label and description and no value; pad, keys or a click send
`OptionsChange::Activate(<key>)` (`sf_ui_screens/src/options.rs`), and the app does what the key stands for. The options opened from the main menu and
from the pause menu tell their phase (`sf_ui_screens/src/open_options.rs` `open_options`), so `visible_if: [(phase: "frontend")]` keeps a row out of the
game. The game's one: `setup.again` (`mw_exterior_bevy/src/prepare_again.rs`), with the trait `setup` that only a run without a command sets.

**The first start** (opened by a start without a command, `bevyrrowind/apps/bevyrrowind/src/setup_window.rs`; Morrowind's half: `mw_boot_bevy` `first_start.rs`, `setup_app.rs`, `base/records/setup_steps.ron`; `bevyrrowind/docs/specs/setup.md`): what has to be there before the game can run. Steps are `ui.setup_step` records
(`sf_ui/src/setup.rs` `SetupStepDef`: a `Folder` that holds any of `holds`, else it is refused; what it lacks of `expects` is only told, `SetupRun::lacking`; or `Work` over a verb the host registers, with its stages and weights), so one more is a file.
`SetupRun` checks and runs them (work and looks on threads, choices in a file of the player's, `own_file.rs`); `progress.rs` `Progress` is what a worker counts into,
`Estimator` the bar and the time left (`ui.setup.*`). `sf_ui_screens`: `setup_screen.rs` is a view (page, events), its words `SetupLabels`; `setup_run.rs` `SetupPlugin`
with the resource `SetupDriver` answers it and sends `SetupEvent::{Finished, Quit}`. The page scrolls as one, its buttons stay; a dropped folder comes by `FileDragAndDrop`.
A folder the host was given comes before the player's own, that before the usual places; work that failed or was stopped stays open whatever its check says, unless the player started with the failure and the content is the same (`SetupVerbs::made_from`); `SetupPlan::again` does
finished work over; no step records is a failure (`SetupPlan::faults`).
**Parts of a step's work** (`sf_ui/src/setup_parts.rs`): `Work(parts: [...])` names each part's `work` (a stage, or work the verb tells with
`Progress::begin_work` / `end_work`, which may run side by side) and `steps` (the kinds of product it owns), `can_wait` and `without`. `SetupRun::parts` gives each its state,
clock, size (`SetupVerbs::stocks`, from the host) and failures (`Progress::failed(step, line)` goes to the part that owns the kind). The last time and the failures are kept in
`SetupChoices::parts`. A step without parts is listed as one. The game's parts: `base/records/setup_steps.ron`; `mw_boot_bevy/src/parts.rs` `Telling::during` wraps each work in `bake.rs` `run`
and `Telling::failed` tells what failed; the sizes are `sf_bake` `Store::sizes`. A new chain or step of the bake needs its name in one part: `bake_tests.rs` runs a whole bake of an empty game and says which has none.
**Prepare again** (one part): `SetupRun::prepare_again`, for a verb with `SetupVerbs::looks_over`, never while anything runs. The verb reads `Progress::to_look_over` (kinds of product) and does it as
stage `LOOK_STAGE`; the part is Running meanwhile. Kept as `PartKept::again` until a run came to its end with the look, so a stop or a kill asks again. In the game `bake.rs` `look_over` over
`sf_bake` `Store::look_over`: a bake takes a stored object as good without reading it, so the look reads each, deletes what is damaged (read twice, wrong twice) and first takes the profile's finish and
fingerprint away; the bake then makes what is gone. What cannot be read stays and is told on the part.
**Skip for now:** `SetupRun::leave` / `take_back` for a part with `can_wait`, until its work begins (`PartNow::can_leave`); kept in `SetupChoices::parts` (`PartKept::left`), a wrong entry is told and ignored.
The verb asks `Progress::wants(work)` right before each work and answers `SetupCheck::DoneButLeft` once it went without some; a stage's `holds` says what each costs the bar. The bake: `Telling::unless_left`,
then `sf_bake` `Store::save_without`: old products of the left steps (`mw_bake::early::steps_of`) stay listed, a mark only `Store::ended_without` knows stands in place of the fingerprint, no finish is stamped.
Leaving a part after a stop calls the rest ready only where the verb itself said that the work ended (`SetupRun::ended`).
**The start page** (`sf_ui_screens/src/start_page.rs`, its systems in `start_page_view.rs`, its words `StartLabels`): `StartPage` is a view over `StartPageModel`
(title, version, whether the game can start, the run under way, `Vec<PartNow>`); presses come out as `StartPageEvent`, the host answers. Home has the large button (Play, else Prepare,
else Cancel), Details a row per folder of the game (`SetupFolder`: label, path, what it lacks, "Another folder") and one per part, Mods a row per `StartMod` (`start_mods.rs`; plain rows with names for ids).
All buttons are lines of `StartAct` (`StartPage::lines`), keyed by the part's or mod's id: the focus goes with a mod that moves and the list scrolls to it. One more button is a line there, its text and its intent.
The host writes the model only when something differs, clocks in whole seconds: a page at rest starts no system.
It stands on `kit::full_screen`; Back is a key or a click on the line of keys, named on Details and Mods only (`legend.rs`). At home the rows and the buttons scroll as one, so a small window with large words shows all. A page without a button only scrolls.
To see it: `cargo run -p sf_ui_screens --example start_page`, a made-up host with its states on the panel (`examples/start_page/harbour.ron`).
**The start page's driver** (`sf_ui_screens/src/start_run.rs`, `StartRunPlugin` with the resource `StartDriver`): over a `SetupRun` (`SetupRun::start_looking`: checks off the frame) and a `StartModHost`
it writes the model when something differs, answers the presses and sends `StartEnd::{Play, Quit}`. A wanted folder, "Another folder" and "Add mods" open the `SetupScreen` folder page as screen `setup` over it.
"Another folder" is `SetupRun::change_folder`, from `Ready`, `Failed` and `Finished`; Back (`keep_folder`) is the state there was, also after a refused folder. A good one: all is checked again, the mods are read anew
(`StartModRun::follow`) and take over what was switched or moved and not saved (`ModList::carry_over`). "Save and play" checks,
prepares what that finds, then plays. `start_mod_host.rs`: the host gives the mods folder, the profiles folder, its own mods (`fixed`), a `read` (run on a thread) and maybe a way to open a folder; the folder is watched
(`ui.setup.mods_settle_s`). Save reads the profile anew, changes only `enabled` and `known`, writes whole or not at all; one that does not read is told and left alone. "Prepare again" for one part is
offered where the verb looks over (`SetupRun::part_by_part`), never while something runs.
**The game's start page**: off as shipped. A start without a command opens it with `ui.setup.start_page = true` in `<user data>/tunables.toml`, or once with `--setup page`; a start with a command never does
(`apps/bevyrrowind/src/main.rs` `start_page`, `Setup::opens_page` and `start_page_on` in `mw_boot_bevy/src/first_start.rs`: the base records' value, then the player's file, before there is an app). `setup_app.rs` `add_page` is
the app: `StartRunPlugin`, the screen record `start`, the player's tunables, and the mods of the selected profile (`mod_host`; the builtin mod, the install's data and weather and `morrowind.esm` are fixed). Play starts the
program again with `--setup skip`, which goes to the game whatever the switch says. The page's tunables are known to every app that reads the player's file (`mw_devtools_bevy/src/perf/tunables.rs` `add`), or a value there would end the game.

**Barter and the service lists** fill the window: `sf_ui_screens/src/trade.rs` (theirs, the deal, yours) and `service_list.rs` (rows, the focused one), hosts in
`mw_rpg_bevy/src/dialogue/`. What each part shows: `superfargoth/docs/specs/services.md` "Screens"; state: `docs/briefs/ui/services.md`.
