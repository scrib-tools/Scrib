**Source limits.** Only GitHub could be opened. Nexus, Microsoft, PlayStation, FFXIV and the WoW wiki were all unreachable.
- **[O]** = I opened the source.
- **[S]** = search-result text only, page not opened. Recheck before a spec quotes it.

**Not found:** RDR2's main menu layout, any shipped Continue row with a picture, per-element HUD hiding in Cyberpunk, Nexus mod licences. No repo edits, no cargo.

## A. Main menu

**OpenMW** [O] [mainmenu.cpp](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/mainmenu.cpp), [backgroundimage.cpp](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/backgroundimage.cpp), [videowidget.cpp](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/videowidget.cpp)
- `video/menu_background.bik` wins if present. It loops and keeps its own aspect, with black bars.
- Otherwise `textures/menu_morrowind.dds`, **forced to 4:3** whatever the image's size. A 16:9 replacement is squashed unless `stretch menu background` is on (default false), and then it distorts on other aspects.
- Buttons: `textures/menu_<id>.dds`, `_over`, `_pressed`. Ids: return, newgame, savegame, loadgame, options, credits, exitgame.
- Button textures are normalised to 64 units high, so HD ones keep their size. The column is centred, 24 units from the bottom.
- There is no Continue. Focus starts on Load if a save exists, else New.

**MGE XE** [O] uses the same .bik path and stretches it to the whole screen: [videobackground.cpp](https://github.com/Hrnchamd/MGE-XE/blob/master/src/mge/videobackground.cpp).

**Morrowind replacers**
- [O] Ashes of Apocalypse ships `Textures/menu_morrowind.tga` plus `.dds` button triples, so accept both extensions: [manifest](https://github.com/Mindwerks/aoa/blob/HEAD/manifest/aoav10.md5).
- [S] [59939](https://www.nexusmods.com/morrowind/mods/59939): 4K `menu_morrowind.dds`.
- [S] [56364](https://www.nexusmods.com/morrowind/mods/56364): 4K, side bars on 16:9.
- [S] [45174](https://www.nexusmods.com/morrowind/mods/45174?tab=description): optional 2048x1152, wants stretch on.
- [S] [49562](https://www.nexusmods.com/morrowind/mods/49562?tab=docs): 16:9 menu and logo video.

**Skyrim**
- [O] The menu is `interface/startmenu.swf`; the backdrop is `meshes/interface/logo/logo.nif` plus smoke on black. Continue shows only when a save exists and loads the newest. Beyond 16:9 the logo shrinks by (16/9)/aspect. [opensky notes](https://github.com/jjgroenendijk/opensky/blob/HEAD/docs/skyrim/ui/main-menu.md)
- [O] Third-party measurement: right-aligned list ending at 94.7% of width; chosen entry white with 28 px capitals at 1080; neighbours smaller and about 61% grey. [skyrim-argonia](https://github.com/jtattersall09403/skyrim-argonia/blob/HEAD/docs/research/ui/skyrim-menus-measured.md)
- [S] Replacers install those same two paths: [PGMM](https://www.nexusmods.com/skyrimspecialedition/mods/199810).

**Continue details** [S]: Victoria 3 shows save name, country and in-game date on hover ([wiki](https://vic3.paradoxwikis.com/User_interface)).

**Text and contrast**
- XAG 101 [S]: body height (lowest descender to highest ascender) at least **26 px on console, 18 px on PC** at 1080p; doubled at 4K. [devdocs](https://devdocs.xbox.com/build/game-principles/accessibility/xag-deep-dives/xag-101-text-display). Third-party notes [O] agree: [RoyalNoob](https://github.com/RoyalNoob/game-ui-design-skill/blob/HEAD/docs/session-2026-10-20.md).
- XAG 102, same notes [O]: 4.5:1 standard, 3:1 large or disabled, 7:1 high-contrast mode.
- Over a picture, measure contrast against the least contrasting area behind the text. Focus must be highly visible; WCAG asks 3:1 between focused and unfocused. Quoted in [Svet notes](https://github.com/IgorKonovalov/Svet/blob/HEAD/docs/references/in-game-menu-ux.md) [O].

**Recommend** (my values, at 1080 lines)
- Backdrop: video, then image (.dds or .tga). Read the real aspect: *cover* for 16:9 or wider art; *fit* over a blurred or dark fill for 4:3. Never stretch.
- One column, at most 6 entries: Continue, New, Load, Settings, Credits, Quit. 96 px from the side, 54 px from the bottom.
- Entries 40 px, 60 px pitch; details 28 px; version text 22 px.
- Focus: full white plus a marker, others about 65%. Check 4.5:1 on a scrim, not on the art.
- Continue: hidden without a save, else focused first. Second line: place, in-game day, play time. Thumbnail only while focused.

## B. HUD editing

**WoW Edit Mode** [O], Blizzard's Lua: [constants](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_APIDocumentationGenerated/EditModeManagerConstantsDocumentation.lua), [system](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_EditMode/Shared/EditModeSystemTemplates.lua), [settings](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_EditMode/Shared/EditModeSettingDisplayInfo.lua), [snap](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_EditMode/Shared/EditModeUtil.lua)
- Stores point, relativeTo, relativePoint, offsetX/Y and `isInDefaultPosition`. Offsets are divided by the element's scale when applied.
- Layout types include preset, account and character; **5 per type**.
- Grid spacing 20 to 300, default 100. Snaps to grid, screen and other frames, corners first.
- Arrow keys move 1, Shift 10. One button resets one element's position.
- Sizes mostly 50–200% in steps of 10. Opacity 50–100% (unit frames), 0–100% (objective tracker). Objective text size is separate, 12–20.
- [S] Layouts convert to and from share strings: [API](https://warcraft.wiki.gg/wiki/API:C_EditMode.ConvertLayoutInfoToString).

**FFXIV**
- [O] 4 layouts; each entry holds X, Y, scale and alpha. X/Y look like percentages relative to screen centre, marked uncertain by the reverse engineers: [ClientStructs](https://github.com/aers/FFXIVClientStructs/blob/main/FFXIVClientStructs/FFXIV/Client/UI/Misc/AddonConfig.cs).
- [S] Pad: D-pad picks, right stick moves ([guide](https://www.akhmorning.com/resources/controller-guide/customising-your-hud/)). `/hudreset` resets the current layout, `/hudreset all` every layout. A default button resets one element.

**OpenMW** [O]
- Windows are saved as fractions of the screen: [windowmanagerimp.cpp](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/windowmanagerimp.cpp). They move and stretch when the aspect changes.
- HUD widgets are pinned to corners in a layout file: [openmw_hud.layout](https://github.com/OpenMW/openmw/blob/master/files/data/mygui/openmw_hud.layout).
- Lua UI offers `relativePosition` plus `anchor`: [docs](https://github.com/OpenMW/openmw/blob/master/docs/source/reference/lua-scripting/user_interface.rst).

**Others** [S]
- Elden Ring: HUD On / Auto / Off ([settings guide](https://samurai-gamers.com/elden-ring/recommended-game-settings/)).
- RDR2: radar off in Display; hold D-pad down for compass or expanded ([guide](https://gamingbolt.com/red-dead-redemption-2-guide-10-tips-and-tricks-you-need-to-know)).
- SkyHUD: toggle, scale and position per element, by config file rather than MCM ([manual](https://www.docdroid.net/file/download/Dkp02tK/skyhud-reference-manual-050b-pdf.pdf)).
- Guild Wars 2: one four-step interface size ([wiki](https://wiki.guildwars2.com/wiki/Graphical_user_interface)).

**Safe area:** 5% per edge, 96 x 54 px at 1080p ([design issue](https://github.com/gobha-me/moth-and-lantern/issues/71) [O]).

**Recommend**
- Store per element: anchor (one of 9, screen and element sharing it), offset in 1080-line units from the *safe-area* edge, scale, opacity, visibility (Always / Auto / Never), `is_default`. Unmoved elements follow later default changes.
- On drop, choose the nearest anchor. After a resolution or aspect change, clamp on screen without rewriting the saved offset.
- Element scale 50–200%, step 10, default 100. Opacity 20–100%, step 5, default 100; use Never to hide.
- Grid 20 px (10–100), snap on: screen centre and edges, then neighbours, within 8 px. Nudge 1, fast 10.
- Safe area 0–10% per edge: default 5% on TV or pad, 2.5% on desktop.
- Pad: D-pad picks, stick moves, triggers scale. The bindings are the owner's call.
- Reset one element, reset all (with confirm), undo, cancel.
- 3 shipped presets (Full, Quiet, None) plus 5 player layouts. Text files give sharing; strings can wait.

## C. UI scale versus text size

**Shipped**
- Cyberpunk 2077: separate toggles, Larger HUD Elements and Larger Fonts [S] ([CDPR](https://www.cyberpunk.net/en/news/49591/update-2-1-accessibility-features)). The `BigFont` bool is in its scripts [O] ([script](https://github.com/CDPR-Modding-Documentation/Cyberpunk-Scripts/blob/HEAD/scripts/cyberpunk/UI/fullscreen/perks/perksMenuTooltips.script)). It covers only some text, a trap to avoid.
- The Last of Us Part II: HUD scale Default / Large [S] ([PlayStation](https://www.playstation.com/en-gb/games/the-last-of-us-part-ii/accessibility/)).
- God of War Ragnarök: UI text Small / Default / Large / X-Large, icon size separate [S] ([PlayStation](https://www.playstation.com/en-us/games/god-of-war-ragnarok/accessibility/)). Another regional page lists Default to XX-Large.
- Forza Horizon 5: menu text up to 150% [S] ([review](https://caniplaythat.com/2021/11/04/forza-horizon-5-accessibility-review-can-i-play-that/)).
- OpenMW: scaling factor 0.5–8.0, default 1.0; font size 12–18, default 16 [O] ([GUI.rst](https://github.com/OpenMW/openmw/blob/master/docs/source/reference/modding/settings/GUI.rst)).

**Guidance,** quoted in [bevy_gooey research](https://github.com/dark-incorporated/bevy_gooey/blob/HEAD/docs/research/options.md) [O]
- XAG 101: resize to **200% of the minimum** (not of your default) without losing content, function or meaning; it must reach overlays and dialogs too.
- Game Accessibility Guidelines: let the interface shrink as well as grow. Its example, EVE Online, goes to 150%.
- That project tests fixed steps, because layouts broke at only some values.

**Recommend**
- **Interface size:** 75, 100, 125, 150%; default 100. Scales everything.
- **Text size:** 75, 100, 125, 150, 175, 200%; default 100. Scales text and button glyphs only; boxes grow, wrap or scroll.
- Final text = base x interface x text x (output height / 1080), never below 18 px body height per 1080 lines (26 on TV or pad).
- Base: body 28, secondary 26, headings 40. Sizes in A and C are body heights, not font sizes; check the chosen font's metrics.
- Subtitles separate. Live preview. Headless test: every screen at every text step, no clipping.