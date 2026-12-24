# UI adapter (Morrowind → sf_ui)

Status: draft (2026-10-11), design only; built at M5 with the framework UI. Names of data files
were read from the installed BSAs; formats marked "verify" must be checked on data first.
Crates (proposed; `mw_ui` exists since 2026-11-08 with `book` and `message` (MessageBox formatting), not compiled yet): `mw_ui` (Bevy-free: book markup, MessageBox formatting, topic linking,
`.fnt` reader), a `ui.frames` step in `mw_bake`, the classic theme as files in Bevyrrowind's
built-in mod, `mw_script` (MessageBox lowering), `mw_openmw_lua` (later). Framework spec:
`../../../superfargoth/docs/specs/ui.md`.

## Goal

Give the framework UI what it needs to feel like Morrowind without copying 2002 layouts: the
**classic theme** (parchment, bronze frames, original menu art, a Magic Cards-style face),
book and scroll rendering from BOOK markup, dialogue topic links, MWScript message boxes and
menu gating, and a later compatibility shim for OpenMW-Lua UI mods. The framework's modern
theme and both layout presets work unchanged (rule 6: not a 1:1 port). GPL reuse from OpenMW
is allowed here; the framework never sees Morrowind names.

## Themes

- `mw_classic` (default for Bevyrrowind) and the framework's modern minimal theme, both in the
  theme picker; both presets (PC-dense, controller-first) for each.
- `mw_classic` = a `ui.theme` record + `ui/themes/mw_classic/theme.css` (tokens as CSS
  variables: parchment and dark-wood surfaces, bronze borders, the vanilla text colors from
  GMSTs where they exist, e.g. the `fontColor_color_*` family; verify) + generated frame CSS
  from the bake step below. Everything stays CSS-overridable by mods in load order.

## Fonts: bitmap `.fnt` → TrueType

- Vanilla ships `Fonts/Magic_Cards_Regular.fnt`, `century_gothic_font_regular.fnt`,
  `century_gothic_big.fnt`, `daedric_font.fnt`, each with a `*_0_Lod_A.tex` glyph image.
  They are 8-bit, codepage-bound bitmaps (Win-1250/1251/1252 per localization) that blur
  when scaled. `bevy_text` loads TTF/OTF only and re-rasterizes per size, so the industry
  answer is **vector fonts with fallback chains, not converted bitmaps** (OpenMW reached the
  same conclusion and recommends TrueType replacements; openmw.readthedocs.io "Fonts").
- Defaults (bundled in the built-in mod, all user-replaceable through the VFS):
  - Body/headers: **Pelagiad** by Isak Larborn (SIL OFL; the community Magic Cards
    replacement, isaskar.github.io/Pelagiad), falling back to a readable serif and then the
    system UI font (`FontSource::Families`), so non-Latin scripts still render.
  - Daedric: **Ayembedt** by Georg Duffner (OpenMW's suggestion; **license to verify** before
    bundling; else trace `daedric_font.fnt`, below).
  - Century Gothic (stats, numbers): an OFL geometric sans; candidates to pick by screenshot.
  - The modern theme uses an OFL humanist sans, with the XAG sans-serif option in both.
- Optional "authentic glyphs" bake step (later, not M5): read `.fnt` + `.tex` (format: verify;
  OpenMW's font loader documents it and is GPL-reusable here), trace glyphs to outlines, write
  an OTF into the bake store. Only if players ask; never needed for correct rendering.
- No SDF: screen-space text is re-rasterized per size; world labels are screen-space nodes.
- Text encoding: ESM strings must be decoded with the install's codepage before they reach
  Fluent/parley (an `mw_records` setting, not implemented yet).

## Menu art for `mw_classic`

From `Morrowind.bsa` (checked by listing the archive):

| Use | Textures |
|---|---|
| Window frames (8-piece: 4 corners + 4 tiled edges) | `menu_thick_border_*`, `menu_thin_border_*`, `menu_head_block_*` (+ `_middle`), `menu_button_frame_*`, `menu_icon_frame_*`, `menu_rightbuttonup_*` / `menu_rightbuttondown_*` |
| Scrollbars | `menu_scroll_*` (arrows, elevator, bars, scroller pieces), `menu_scrollbar` |
| Bars | `menu_bar_{red,blue,green,yellow,gray}`, `menu_small_energy_bar_*` |
| Main menu buttons | `menu_{newgame,loadgame,savegame,options,credits,exitgame,return}{,_over,_pressed}`, title `menu_morrowind` |
| Journal and books | `tx_menubook` + `tx_menubook_{next,prev,close,take,journal,topics,quests,...}_{idle,over,pressed}`, `tx_menubook_bookmark`; scrolls `scroll`, `scroll_0[1-3]`, `scroll_open_0[1-3]`, `scroll_take`, `scroll_close`, `scroll_fleur` |
| Icons and markers | `menu_icon_{barter,equip,magic,...}`, `menu_map_*`, `compass`, `menu_compass_large`, `menu_on_dot`/`menu_off_dot`, `menu_number_inc/dec`, `menu_divider` |
| Other | `tx_cursor`, `tx_menu_*` fills/bevels, `levelup\*.dds` class art, `bookart\*.dds`, loose `Splash\` loading screens |

- **Frames (as built, L1a):** `mw_bake::ui_frames::pack` puts each 8-piece set (+ optional centre) into one
  RGBA image, insets = piece thickness; `mw_boot_bevy::ui_frames::mount` runs at start (not a bake: pieces are
  tiny, an HD pack is picked up on the next start), a top VFS layer with `ui/themes/morrowind/frames/*.png` and
  `frames.css` (`.mw-frame-thick` 4 px, `-thin` 2, `-button` 4, `-head` 2 + tiled middle; `sliced(..)`, sides
  `tile(1.0)`), imported first by the theme sheet. Missing set: skipped with one line. Linear: UI images take
  `ImagePlugin`'s default sampler (linear), no mips. Measured 3.7 ms (release, owner's install, all 4 sets). Rule 0: Bevy's `TextureSlicer` takes one image; no crate
  packs pieces (bevy_flair parses `sliced`); MyGUI composes 8 sub-widgets at runtime, Unity/UE atlas 9-slices.
- **Frames by role (as built, L1b):** `FrameSet.roles` adds selectors to each generated rule: thick =
  `.sf-window` + `#sf-message-box-panel`, thin = `.sf-box`, button = `.sf-framed` + `#sf-message-box-button` (the
  message box lives in `sf_ui_bevy`, no `UiClass`). theme.css styles the inside: windows `--mw-panel` (Bevy draws
  `BackgroundColor` at z 0.00 under `ImageNode` at 0.04, so both show), padding 8; boxes clear, 4; framed 136x24 min.
  Bronze CSS borders gone except the HUD bars (their class is rewritten by the bar sync: follow-up). No captions yet.
- **Main menu image entries (as built, L2):** title order Continue (only with a save; ours, text), New game, Load (only
  with a save: hidden, not disabled, as OpenMW), Options, Quit; no Credits (no screen). New/Load/Options/Quit take
  `textures/menu_<newgame|loadgame|options|exitgame>{,_over,_pressed}.dds` only when all three exist (else the label);
  theme.css: no window, 128x64 entries, -16 px overlap, column centred 24 px off the bottom, version `Bevyrrowind <ver>`
  bottom-right 280x50. Focus starts on the first entry (OpenMW: loadgame). Reuse check: bevy_flair 0.9 can swap
  `background-image`/`-bevy-image` per `:hover`/`:active`/`:focus-visible`, but CSS can't know which files exist, so
  label fallback would need a generated per-id sheet; the framework slot keeps art and fallback in one place.
- `_idle/_over/_pressed` variants map to `:hover`, `:active` and `:focus-visible` rules, so
  gamepad focus shows the "over" art.
- Classic = OpenMW exactly (owner 2026-11-11): its window layouts as well as the art (OpenMW MyGUI `.layout` files, GPL-3,
  portable with a citation); the modern preset takes its layouts from UI overhaul mods (SkyUI-Community, modern-morrow).

## Menus and front end

Framework: `superfargoth/docs/specs/menus.md` and `video.md`; research
`docs/research/menus-video-art-2026-11-11.md`. The adapter fills the framework hooks:

- **Backdrop** (`base/records/backdrops.ron`; the first that is sharp, else drawn, menus.md section 2): `video/menu_background.bik` (OpenMW's name, what menu
  mods ship), then the `[Movies] Options Menu=` file from `Morrowind.ini` (vanilla `mw_menu.bik`, 885 frames,
  640×480, silent: vanilla's own animated menu), then `textures/menu_morrowind.dds` (OpenMW's static fallback),
  then the plain theme background. Videos probe by header, so a mod's other container plugs in once a decoder
  exists for it. OpenMW `apps/openmw/mwgui/mainmenu.cpp` @ 97722d48.
- **Title image**: none over a video (the art is in it); `menu_morrowind` over a plain background.
- **Intro videos**: `[Movies] Company Logo=` then `Morrowind Logo=` (`bethesda logo.bik`, `mw_logo.bik`);
  **new game**: `New Game=` (`mw_intro.bik`, with sound). Missing files are skipped.
- **Loading screen**: a random file under `splash/` (recursive, loose over BSA), as OpenMW `loadingscreen.cpp`.
- **Menu music**: `music/special/morrowind title.mp3` (vanilla) through the music bus; to verify against OpenMW.
- **Textured buttons** (`mw_classic` theme): main menu entries classed by id get `menu_{newgame,loadgame,options,
  exitgame,return}` art, `_over` for `:hover`/`:focus-visible`, `_pressed` for `:active`, with the localized
  label hidden (art carries the text) only when the art exists; Continue uses `menu_return`. Frames come from the
  `ui.frames` bake above (needs `-bevy-image-mode: sliced` through bevy_flair: verify in that slice).
- **Graphics page** (menus.md S4): the `Quality` preset (Low..Ultra) becomes the `sf.graphics_preset` driver with
  levels as `ui.setting_preset` data; a curated subset of `Off` parts (`mw_game_core/src/perf.rs`) become
  per-feature settings (shadows, soft/contact shadows, SSAO, bloom, GI, clouds, froxel fog, far field, actors'
  shadows); upscaler and RT from `RenderSettings`. All `Restart` first, made `Live` one by one later.
  *As built (tunables T5d, 2026-11-16):* `mw_exterior_bevy/src/graphics_page.rs`: the overall `sf.graphics_preset` and
  the 8 `sg.*` groups as `ui.setting` rows (levels in `sf.tunable_preset` records, `graphics_presets.ron`), live behind
  the pause menu, saved per machine; per-feature rows (the `Off` subset, upscaler, RT) not yet.
- **Vanilla page layout** (owner 2026-11-11): with the vanilla/classic option the options screen mirrors OpenMW's
  settings window categories and their option sets (map: `docs/research/openmw-settings-window-2026-11-11.md`: Prefs, Audio, Controls, Video [Video, Detail Level, Water, Lights, Shadows], Scripts, Language); the
  modern option keeps the framework pages. Same settings and screen, only the grouping.

### Map (MAP5)

Framework: `superfargoth/docs/specs/map.md` ("Adapter contract"). Built 2026-12-22: the plain screen with tiles, arrow and one target
(`map_ui.rs`, wiki `engine/map.md`); places and their names are wired, cover and save not yet. Decided by the agents, owner to confirm: it opens
centred on the player, 2 km wide; the arrow shows the camera's heading, as the compass; indoors it stays where the player went in;
no map (test level, generated world) = a toast, no bake = the map opens and says what to run; Q / E and LB / RB zoom.

- **Layer:** one `MapLayer` for the Vvardenfell exterior (bounds from the generated world; mod worldspaces later).
- **Places:** every named exterior cell becomes a `MapPlace` (name and `match_name` = cell name, discover `Inside`
  the cell's footprint, kind from a data table of name rules: city, town, stronghold, dungeon, shrine); places never
  reveal fog. Travel stops point at them (travel-adapter "Stops get a place"). Regions: `REGN` records, geometry from
  each exterior cell's region field rasterised by `map.regions`.
- **Style:** `mw.map.style.painted` (parchment hillshade, ink coast and roads, game icons); a vanilla height-relief
  profile is open question 1 of map.md.
- **Reveal:** Classic: exploration only, reveal cell = one exterior cell, painted on entry, no compass. Modern:
  `map.reveal.radius_m` plus `RevealRecord`s from bought region maps and guides (owner Q3, 2026-11-25), compass on,
  places only (`QuestMarkers::None`).
- **Scripts:** `ShowMap "prefix"` -> `Discover { NamePrefix }` (built: `map_ui.rs` `show_map`), `FillMap` -> `Discover { All }` (labels, not fog;
  OpenMW file + commit cited in MAP3c); `EnableMapMenu` -> the map screen availability flag (chargen).

## Books and scrolls: markup → rich text

- BOOK text is simplified HTML (verify the tag set over every BOOK record): `<DIV ALIGN=...>`,
  `<FONT COLOR=... SIZE=... FACE=...>`, `<BR>`, `<P>`, `<IMG SRC=... WIDTH=... HEIGHT=...>`
  (images under `bookart\`); the original engine ignores unknown tags. OpenMW adds
  `<BODY BACKGROUND>` (MR 2064); support it so OpenMW-era books work.
- `mw_ui::book` parses with a tolerant tag tokenizer (no HTML engine; OpenMW's parser may be
  reused, GPL) into an IR: blocks (alignment), runs (color, face → theme family, size → `em`
  step), images (block or inline), explicit breaks. Unknown tags dropped and counted.
- Bevy side: one `Text` per paragraph, `TextSpan` per run, `InlineImage` (an `InlineBox`) for
  images. Pagination for the two-page book (`tx_menubook`) measures with parley at the current
  scale, re-paginates on scale or font change, and keeps the reading position as a character
  offset. Scrolls are one column. The controller preset shows books as a single page with
  page-turn on shoulder buttons.

## Dialogue and journal

- Topic links: INFO text is linked against the topics the player knows (case-insensitive,
  longest match first; Aho-Corasick, `aho-corasick` crate, MIT/Unlicense), plus explicit
  `@topic#` markers (none in Morrowind.esm dialogue, counted 2026-10-21). Each link is a `TextSpan` (framework spec,
  "Dialogue hyperlinks"). Text macros (`%PCName`, `%PCRace`, ...) are expanded by `mw_rpg` first (`rpg-adapter.md`).
- `Choice` in dialogue results renders as choice buttons in the dialogue screen.
- **How much the speaker likes you** (decided by the agents 2026-12-23, owner to confirm): under the name, a thin bar and
  "NN/100" in the text's own colour; NPCs only; no word, mood icon, odds or red and green.
  - Read in source: OpenMW `5ce1fd46`, `apps/openmw/mwgui/dialogue.cpp` 789-832 `updateDisposition`: NPCs only, range 100, bar and
    text from the same `getDerivedDisposition`, every frame (`onFrame`); `openmw_dialogue_window.layout`: the bar lies above
    the topic list, the number on it.
  - Search summaries only, the pages could not be opened from the build machine: Oblivion shows the number, 0 to 100, in the
    middle of its persuasion wheel (gamepressure.com, "How to persuade"); Baldur's Gate 3 players report that a trader's attitude
    is mostly not shown (Steam discussion 6045572598933100318). Nothing found on Kingdom Come 2 or Bannerlord.
  - Choice: the number stays, since the original gives it and Persuasion asks the player to act on it; it sits by the name, whom it
    is about, not over the topics.
  - As built: `sf_rpg_ui` `Standing`, `DialogueView::set_standing`; `Rpg::standing` (the disposition the lines, the odds and the
    barter terms read), set by `Rpg::refresh_actions`: after each step, each trade request and every frame. Only another value
    redraws. Switch `ui.dialogue.standing`, off in the game until the owner's look, on in `level-talk-lab` (DJ-19).
    Not here: OpenMW also ends a paid-off witness's crime modifier at this place.
- Journal uses `tx_menubook` in `mw_classic`; quests, topics index and search come from the
  framework's journal screen.

## MWScript UI calls

- `MessageBox "fmt" [vars...] ["button"...]`: `std::format`-style substitution (specifiers
  verified against OpenMW, "As built" below). No buttons → a timed notification (duration from text
  length, GMST-driven; verify which). Buttons → a modal on the Modal layer; the script polls
  `GetButtonPressed` (−1 until chosen, then the index once). The transpiler lowers this to the
  `mw` library calling `ui.message` / `ui.message_box{ text, buttons }` with a per-script
  pending-choice slot that is saved with script state.
- `MenuMode` → "a menu-layer screen is active". `EnableInventoryMenu`, `EnableMagicMenu`,
  `EnableMapMenu`, `EnableStatsMenu`, `EnableRest` → screen availability flags in a view-model
  (character generation gating). `EnableNameMenu`, `EnableRaceMenu`, `EnableClassMenu`,
  `EnableBirthMenu`, `EnableStatReviewMenu` → content-pack chargen screens. `ShowMap`,
  `FadeIn/FadeOut` → map reveal and the framework's fade overlay.

### As built (MessageBox formatting)

Status: written 2026-11-08, compiled + unit tests + pedantic clippy 2026-11-09; UNTESTED in game (owner test pass 2026-11-10).
`mw_ui::message` (Bevy-free), ported from OpenMW `ca5e2576` (`misc/messageformatparser.cpp`,
`interpreter/miscopcodes.hpp`, `compiler/lineparser.cpp`; module docs cite lines).
- `format_message(fmt, &[MessageArg])` → text + `MessageReport`; `message_box(fmt, values,
  buttons)` → `Message { text, buttons, report }` (≤ 10 buttons); `message_box_from_args`
  also does OpenMW's compile-time split; `placeholders(fmt)` gives the value kinds (`Str`,
  `Int`, `Float`) the lowering needs at parse time.
- OpenMW formats with C++ `std::format`, not `printf`: flags `- + space 0 #`, width,
  `.precision`; `s S d i f F e E g G a A`; floats are `f32`; `%g`/`%f` 6 digits; exponents
  `e+07`; `%a` without `0x`; `%d` truncates; `0` on `%s` is the fill char (`000ab`). Unknown
  conversion → the char alone (`%x` → `x`, takes no value); trailing `%` dropped.
- Arguments: one per placeholder, before the buttons, so a `%s` takes a quoted string as its
  value. Button count = quoted arguments after the values (max 10), labels = that many from
  the front, quoted or not (OpenMW issue 8129). Defines (`^PCName`) are expanded after
  formatting by the caller.
- Lowering (2026-11-08, UNTESTED): `mw_script`'s parser splits the args by the format's placeholders (`%s` text, others expressions, then quoted strings and bare words as `Arg::Str`/`Arg::Word`); `Host::message_box(fmt, &[MessageArg])` gets them raw and `mw_rpg`'s runner calls `message_box_from_args` (mw_script's own formatter deleted).

## OpenMW-Lua UI compatibility (`mw_openmw_lua`, after the core game)

Treat OpenMW's Lua docs as the API spec:

- `openmw.ui` layout tables (`type`, `props`, `events`, `content`, `name`, `layer`,
  `template`, `external.slot`) → elements built from framework widgets. `ui.create` returns an
  element; `element:update()` diffs the table per node, keyed by `name`, into fine-grained
  setters, which avoids OpenMW's whole-tree re-parse (#9291) but can't make per-frame rebuilds
  free; document that.
- Widget types (`Widget`, `Text`, `TextEdit`, `Image`, `Flex`, `Container`) → nodes, text,
  text input, `ImageNode` (`ui.texture{ path, offset, size }` → image rect), flexbox.
- Absolute props (`position`, `relativePosition`, `size`, `relativeSize`, `anchor`) →
  `PositionType::Absolute` with `Px`/`Percent`; `anchor` → `UiTransform` translation in
  percent of the node's own size.
- Layers `HUD`, `Windows`, `Notification`, `MessageBox` → Hud, Menu, Notification, Modal.
- `I.MWUI.templates` (boxes, borders, padding, text styles) → classes in `mw_classic`'s CSS
  plus small templates. `ui.showMessage` → notification. `I.UI.setMode/addMode/registerWindow`
  → screen push and replacement in the registry. `I.Settings.registerPage/registerGroup/
  registerRenderer` → the settings registry (custom renderers as Lua widgets in a slot).
- Events (`mouseClick`, `mouseMove`, `focusGain/Loss`, `keyPress`, `textInput`) → picking
  observers, `InputFocus`, `FocusedInput`. Callbacks run synchronously in the UI schedule slot
  (no one-frame lag, OpenMW #9233).

## Verification

- Parse every BOOK record: zero panics, unknown-tag counts reported, every `IMG` resolves in
  the VFS. Snapshot tests for a few books (alignment, colors, images).
- `ui.frames` bake test: every 8-piece set packs, insets match piece sizes.
- Screenshots: `mw_classic` inventory, a book, dialogue with links, the main menu, at 100 %
  and 200 % text, in both presets; compare against vanilla (black-box oracle) for mood only.
- A vanilla MessageBox with buttons (from a chargen or quest script) works by gamepad.

## Parity audit 2026-11-29

Owner 2026-11-29: "Our UI is terrible. Icons only appearing on hover, moving around etc. We're far from having a
parity with OpenMW." Ours vs OpenMW (`C:\ref\openmw` @ 4e718b5, paths under `apps/openmw/`) vs a modern reference
(Skyrim + SkyUI, Cyberpunk 2077, BG3, Elden Ring; sourced 2026-11-29 from web pages and search results, mostly
community pages and mod descriptions, no official statements; claims we could not source were removed). Fixed
the same day (UI-1): icons only on hover (`GridPane::bind` bound cells before their nodes existed), dialogue link
hover and dead links (BG-47/48), walk-away (BG-49), message-box cursor (BG-46).

| Screen | OpenMW | Ours (2026-11-29) | Gap the player feels |
|---|---|---|---|
| Inventory | 42 px grid, icons always (fallback icon), equipped/enchanted frame art (`mwgui/itemwidget.cpp:171-190`); Use = drop on the paper doll = equip/eat/read (`inventorywindow.cpp:463-483, 705-720`); drop by clicking the world while holding (`hud.cpp:178-196`); count dialog default max, Ctrl = 1, Shift = all (`inventorywindow.cpp:302, 339`); tabs + name search (`sortfilteritemmodel.cpp:246`); tooltip stats, charge, owner; encumbrance x/capacity | virtual grid (vertical scroll), tabs, tooltip with compare (game fills no stats), split + drag merge; Use = potions only; no equip, unequip, drop, read, eat; no paper doll; `equipped` class not themed; no search/sort shown; carried total only | **1: can't equip, drop or use most items (BG-45)** |
| Magic, Stats | spells window (select spell, powers, enchanted items), stats window (attributes, skills with progress, level, faction, bounty) (`statswindow.cpp:50-291`) | none | **2: no way to see or pick spells, attributes, skills** |
| Gamepad (all) | "controller menus": button overlay per window, L1/R1 tabs, L2/R2 cycle Map/Inventory/Spells/Stats, right stick scrolls, inventory X = drop (`controllerbuttonsoverlay.cpp`, `inventorytabsoverlay.cpp`, `inventorywindow.cpp:975-1090`) | pad bindings per screen (d-pad focus, A/B/X/Y, LB/RB tabs), focus on boxes; cursor hidden on pad use; button legend built, off (KM-6); no window cycling | **3: the legend waits for the owner's look (BG-46)** |
| HUD | bars, weapon + spell icons with condition/charge bars, effect icons, sneak, minimap + cell name, enemy health bar, drowning bar (`hud.cpp`, `openmw_hud.layout`) | bars, breath, compass scaffold, first-person crosshair, use prompt | **4: no equipped weapon/spell, effects, enemy health** |
| Menu pause | every GUI mode pauses the world (`scripts/omw/ui.lua:14-17`, `datetimemanager.cpp:259`) | only the pause menu; inventory, journal, container run the world (player controls pause) | **5: you can be hit while in the inventory** |
| Container | take, take all (closes), Dispose of Corpse, pickpocket model, owner in tooltip (`container.cpp:229-330`) | two panes, move, X count, take all closes; owned flag only | Dispose of Corpse, owner line |
| Barter | +/- balance (repeat), Max Sale, Offer refusals (`tradewindow.cpp:388-535`) | list panes, stepper, accept/cancel (PUI-SV3 awaiting owner) | check first |
| Dialogue | link/over/pressed colours, services in the topic list, disposition bar, choices pre-select nothing on pad (`dialogue.cpp:690`) | links fixed (UI-1); action buttons; hover = background, not `color_link_over`; disposition bar built, off until the look (DJ-19) | classic look: hover colour |
| Message boxes | 3 stacked toasts, timed by length; modal boxes pause, cursor only for them (`messagebox.cpp`, `windowmanagerimp.cpp:663`) | toasts + modal; cursor fixed (UI-1) | none known |
| Windows | movable, resizable, pinnable, places saved (`windowmanagerimp.cpp:1994-2056`) | fixed centred frames | classic look only; DJ-1 wish |
| Journal | book, quests active/all, letter index, pad (`journalwindow.cpp`) | same shape | none known |

Modern references that could be sourced (rule 3):
- Icons and columns: [SkyUI](https://www.nexusmods.com/skyrimspecialedition/mods/12604) lists coloured item-type icons,
  extra data columns and status icons for equipped, stolen and enchanted items (via a search result; the page itself
  blocked fetches). Our "no reflow on hover" rule has no modern source; it follows from the UI-1 bug.
- Compare: Elden Ring shows it only on request, R3 on the equipment screen, with blue numbers for better and red for
  worse ([Gamepur](https://www.gamepur.com/guides/can-you-compare-armor-stats-in-elden-ring-answered)). Cyberpunk marks
  a weapon's power comparison with a green or red arrow on the item icon, per a
  [2020 community guide](https://www.sportsgaming.win/2020/12/cyberpunk-2077-weapons-guide.html).
- Pad legend: Cyberpunk button prompts follow the last-used input device, shown by community reports of the glyphs
  flipping when keyboard and pad are both active ([Steam guide](https://steamcommunity.com/sharedfiles/filedetails/?id=3246735746));
  BG3's Input Mode defaults to Automatic and switches with the UI ([PCGamingWiki](https://www.pcgamingwiki.com/wiki/Baldur's_Gate_3)).
  Cursor hidden while a pad drives: no source found for either game (a BG3 community mod,
  [Controller Cursor Auto-Hide](https://www.nexusmods.com/baldursgate3/mods/26951), exists to add it); that part is our own call (BG-46).
- World pause: Skyrim pauses game time in any open menu ([UESP](https://en.m.uesp.net/wiki/Skyrim:Time)) but not in
  conversations ([TV Tropes](https://tvtropes.org/pmwiki/pmwiki.php/Main/PauseScumming) via search result); Cyberpunk's
  menus pause by default, implied by the [Live Transparent Menus](https://www.nexusmods.com/cyberpunk2077/mods/38808) mod
  that removes the pause. Witcher 3 removed: players report its inventory does not advance in-game time but is "not a
  pause menu" ([GameFAQs](https://gamefaqs.gamespot.com/boards/702760-the-witcher-3-wild-hunt/72085523)), too unclear to cite.
  OpenMW pauses every GUI mode (table above).
- Removed as unsourced: "safe default + Esc/B cancel on boxes" and "modern games don't move windows".

**Build order** (one deliverable + test each, ui-pass session): U-P1 icons + stable rows (done 9656fc30); U-P2 equip /
unequip by Use and click, equipped frame themed (built 2026-11-29, UI-2; the avatar holds the equipped weapon, worn
armour/clothing don't change the body's look yet); U-P3 drop to the world; U-P4 world pause in inventory-class menus (built 2026-11-29: inventory, container, journal);
U-P5 pad: cursor hidden on pad (modern reference unsourced), button legend; U-P6 magic window; U-P7 stats window; U-P8 HUD weapon/spell/effect
icons and enemy health; **U-P9 in-world talk UI readable and pad-complete** (owner 2026-12-01, DJ-15 passed on behaviour,
"the UI is barely visible"): the quick-reply panel, subtitles, barks, exchange lines and check/odds rows get size,
contrast, backing and placement from the theme (Modern), with gamepad glyphs and D-pad/face-button picks on every one
(ui.md "Gamepad-complete everywhere"). Then search/sort row, Dispose of Corpse, count shortcuts, classic hover colours.

## Gamepad in play (CHAIN-6, 2026-12-23)

Decided by the agents, owner to confirm. Everything a player does in play works with only a pad: on a button, on a stick, or
from the pause menu (Start). Only buttons that were free are used; no key changes. Defaults: `mw_controls_bevy` `Control::def`;
the test `every_play_action_has_a_pad_way` holds the rule, `no_two_pad_defaults_clash_in_play` that no button does two things.

| Pad | Does | | Pad | Does |
|---|---|---|---|---|
| left stick, right stick | move (light: walk), look | | RB, RT | light, heavy attack |
| A | jump | | LB | guard |
| B | dodge (tap), sprint (hold) | | LT | cast the readied spell |
| X, d-pad right | use, second verb | | d-pad left | ready the next spell |
| Y | inventory | | d-pad down | draw or sheathe the weapon |
| L3, R3 | sneak, lock on | | d-pad up | first or third person (tap), zoom (hold, with the right stick) |
| Select, Start | map, pause menu | | Start, then an entry | character, magic, journal, rest, save, load |

- **D-pad down draws and sheathes** because it was the only button free on foot. While quick replies or the verb list are up they
  own the d-pad and swallow the press. The quick item ([combat-adapter.md](combat-adapter.md) "Host details", row C32c, not built)
  had guessed the same button: it needs another one. `OpenMW` readies the weapon on X
  ([bindingsmanager.cpp:367-386](https://github.com/OpenMW/openmw/blob/4e718b5/apps/openmw/mwinput/bindingsmanager.cpp#L367-L386)),
  which is Use here.
- **D-pad up** (`Control::ZoomHold`, engine `sf_camera_bevy` `CameraZoomHold`): let go within `camera.zoom.tap_s` (0.25 s, OpenMW's
  `camera.lua` at 4e718b50) it switches the view, on the release; held longer the right stick up and down zooms the third-person
  camera, `camera.zoom.stick_rate` wheel notches a second. The look holds still from the press on, so a push meant for the zoom
  never turns the view; a short press always switches, whatever the stick does. In first person nothing zooms and the look goes on.
  Works while locked on. Tab stays a row of its own (Toggle POV) and switches on the press; its pad slot is empty.
- **The journal** is an entry of the pause menu, between Magic and Rest, as the character and magic windows are; the menu closes and
  the journal opens, B goes back to play. `OpenMW` has it on LB (same file), our guard. J is a row of the key bindings now, still J by
  default, with an empty pad slot the player can fill; Shift+J stays the development key. A script's text that names the journal's
  key shows the bound input, and the plain word where there is none (`dialogue/key_words.rs`).
- **Each menu can name its buttons** in a line at the bottom (`ui.legend.enabled`, on since the interface pass, not yet seen by the owner: KM-6; `ui.md` "Input").
- **In menus the right stick scrolls** (engine action `scroll_stick`, `ui.md` "Input"; `OpenMW` does the same) and pans the map. The
  mouse cursor hides while the pad is in use and comes back with the mouse or a key (`mw_player_bevy/src/menu_cursor.rs`).

## Character window (U-P7, built 2026-12-22)

Full screen, quiet, world paused; three columns from records, one line about the focused row (decided by the agents, owner
to confirm). The way in is the pause menu's Character entry; Escape or B closes. No default key on any device: a new key is
the owner's decision. The action is in the key bindings screen, unbound, for a player who wants one. Not built: an entry from
the inventory screen (its buttons are all taken), factions, bounty, a pad shortcut between windows.

## Magic window (U-P6, built 2026-12-22)

The character window's screen with rows to choose from: powers in the first column, spells by school in the other two (OpenMW
groups Powers, Spells and Magic Items, [spellview.cpp:95-138](https://github.com/OpenMW/openmw/blob/4e718b5/apps/openmw/mwgui/spellview.cpp#L95-L138);
by school is ours, decided by the agents, owner to confirm). A row: name, cost, the chance only when it can fail; the
readied one has a mark. The focused row's lines: why it would do nothing now, then each effect with its attribute or skill,
points, seconds, area in metres and range. Choosing a row readies it and the window stays open. The way in is the pause
menu's Magic entry; no key. Abilities and diseases are not listed, as in OpenMW. Magic items (2026-12-22, headless
tests, only while `magic.items.enabled` is on) stand under the powers: those with charge ("20 / 50", rounded down so that one short
of a use reads so) and, apart from them, scrolls with their count; OpenMW has one group and shows cost/charge
(`spellmodel.cpp` 108-165, ca5e2576). One not worn is not quiet, since choosing puts it on; of two equal ones the worn one is
taken (decided by the agents, owner to confirm). Not built: deleting a spell, search, favourites, icons, percent and level units (every
magnitude reads "points"). Under Sound a refused spell shows its cost without the raise (`CastPlan::Refused` has none).

## Inventory (Morrowind)

Framework design: superfargoth [inventory.md](../../../superfargoth/docs/specs/inventory.md) (2026-12-14, not built). It
supersedes the Parity audit's build order for the inventory (U-P3, the inventory part of U-P5); the classic look
"OpenMW exactly" is not the aim (owner 2026-12-09: full screen or in the world). OpenMW rules read at `4fd7f014`
(paths under `apps/openmw/`).

**Data files** (`bevyrrowind/base/records/inventory.ron`, labels from GMSTs where they exist, else Fluent):
- `inv.category` + a game mapping `mw.item_class` (record type, optional subtype -> category). Defaults follow OpenMW's
  filter (`mwgui/sortfilteritemmodel.cpp:200-232`: armour and clothing = apparel, potions and ingredients = magic,
  enchanted items also magic, misc/repair/lockpick/light/apparatus/book/probe = misc) and its type order for sorting
  (`:25-60`: weapon, armour, clothing, potion, ingredient, apparatus, book, light, misc, lockpick, repair, probe; then
  name, enchantment, condition, value, weight, `:75-171`). Replaces `inventory_ui.rs:151-211` (`item_info`'s type
  list and `tabs`).
- `inv.slot_layout` for the 19 slots (`mwworld/inventorystore.hpp:33-53`), and `mw.equip_kind` rows (armour, clothing,
  weapon type -> candidate slots, whole stack or not), from `mwclass/armor.cpp:84-110`, `clothing.cpp:65-100`,
  `weapon.cpp:84-107`, `light.cpp:112-120`. Replaces `mw_rpg/src/equip.rs:41` `SLOT_NAMES` and `:89`
  `MwEquipKind::slots`; the rules (first free slot, rings rotate `mwworld/actionequip.cpp:20-120`, no shield with a
  two-hander `armor.cpp:380-392`) stay Rust.
- `inv.stat`: weapon damage (chop/slash/thrust), armour rating, condition, enchant charge, value, weight; the screen
  records leave the Rust string `inventory_ui.rs:55-65` for the same file.
- `inv.belt`: modern default per inventory.md; classic arm = one 10-slot belt on keys 1-0 (`mwgui/quickkeysmenu.cpp:41`,
  `mwinput/bindingsmanager.cpp:223-225`), item, magic item or spell per slot.

**Rules (adapter, Rust):** `Use` = potion `ActionApply` (built), ingredient `ActionEat` with sound `Swallow`
(`mwclass/ingredient.cpp:72-81`), book/scroll `ActionRead` (`actionread.cpp:25-55`: refused in combat, first read
teaches its skill once); stacks merge as OpenMW's `stacks` (`mwworld/containerstore.cpp:366-399`: same id, full charge,
same soul, full condition, no script). Capacity = Strength x `fEncumbranceStrMult` (`mwclass/npc.cpp:998-1006`);
load = carried weight - Feather + Burden (`mwclass/actor.cpp:50-58`). Over capacity: modern arm graded (inventory.md
"Weight"); classic arm no movement and message `sNotifyMessage59` (`npc.cpp:873-880`, `windowmanagerimp.cpp:1085`).
Drop: a loose placement through the spill path (`mw_interaction/src/breakable.rs:391` `LooseItem`, `mw_rpg_bevy`
`breakable.rs`), taken back by the normal take (`inventory.rs`). Natural recharge and soul-gem recharge
(`mwmechanics/recharge.cpp:23-80`) show as the charge bar; recharging is not part of the inventory slices.

## Industry comparison

J9 (superfargoth `industry-audit.md`), 2026-10-12, docs only (`.sessions/j9rest.md`).
The UI stack is compared in superfargoth `ui.md`. Adapter-level: remasters
and source ports replace bitmap fonts with vector fonts (OpenMW recommends
TrueType replacements; the Skyrim/Fallout Scaleform era already used vector
fonts) and keep a "classic" skin next to a modern one (OpenMW's vanilla-like
skin plus community UI mods; SkyUI for Skyrim). Ours: TrueType with fallback
chains, classic + modern themes, book markup as rich text (**match**). No gap.

## Open questions

1. Ayembedt's license (bundle, or trace the vanilla Daedric `.fnt`).
2. Which OFL faces replace Century Gothic and serve the modern theme: pick by screenshot.
3. Whether `mw_classic` should also restyle the HUD with the vanilla bar and compass art or
   keep the framework HUD layout with classic colors only. Default: vanilla art, modern layout.
