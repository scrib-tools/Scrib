# 13 UI/UX: HUD, menus, map, inventory, gamepad, accessibility, photo mode, settings

Written 2026-11-27. Dialogue staging, journal logic and quest markers as design are in 11; combat feedback in 08;
character creation visuals in 10; audio mix in 12; editor, console and profiling tools in 14; saves, platforms and co-op
in 15. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass (presence and wiring
read or grepped, not run or looked at), `D` = docs only. All web sources below were read as search summaries only (**U**).

## Top of the art

- **GTA VI:** accessibility options cover colour-blind modes, text size, HUD and minimap size, subtitles and closed
  captions, GPS turn indicators and reticle
  ([Rockstar support](https://support.rockstargames.com/articles/5g5CmDTne3WcpK7nsWsMR8/grand-theft-auto-vi-accessibility-features),
  U). Press coverage adds high-contrast shaders and camera comfort settings spread over several menus
  ([Player.One](https://www.player.one/gta-6-confirms-high-contrast-shaders-camera-comfort-settings-theyre-spread-across-different-164539),
  U), and a photo studio with lighting tools
  ([TechRadar](https://www.techradar.com/gaming/gta-6-players-hail-the-games-photo-mode-as-a-cinematography-simulator-pro-lighting-tools-help-capture-its-graphically-beautiful-world),
  U).
- **Cyberpunk 2077 2.3:** photo mode gained time of day, frame stepping, letting game time run, and posing changes
  ([patch notes](https://www.cyberpunk.net/en/news/51674/update-2-3-patch-notes), U).
- **RDR2:** a minimal HUD that can be reduced or turned off
  ([GameSpot](https://www.gamespot.com/articles/here-are-red-dead-redemption-2s-hud-options/1100-6461911/), U); with the
  minimap off, dialogue gives directions instead
  ([TechRaptor](https://techraptor.net/content/disabling-the-minimap-in-red-dead-redemption-2-changes-dialogue-to-give-directions),
  U).
- **Ghost of Tsushima:** a guiding wind replaces the waypoint HUD
  ([GDC 2021](https://gdconf.com/news/see-how-ghost-tsushima%E2%80%99s-guiding-wind-came-life-gdc-2021), U).
- **TotK:** a stated aim of cutting the interface to the minimum
  ([designer, via Nintendo Everything](https://nintendoeverything.com/zelda-breath-of-the-wild-and-tears-of-the-kingdom-dev/),
  U).
- **Crimson Desert:** shipped with gaps and patched them: separate save and load menus and toggles in 1.02
  ([Push Square](https://www.pushsquare.com/news/2026/04/crimson-desert-patch-1-02-brings-big-quality-of-life-improvements-headgear-toggle-ps5-pro-upgrade-and-more),
  U), controller remapping only in 1.09
  ([PSU](https://www.psu.com/news/crimson-desert-update-1-09-00-adds-controller-remapping-30-new-species-of-animals-more-full-patch-notes-listed/),
  U).
- **Accessibility bar:** The Last of Us Part II has 60+ features, text-to-speech, a high-contrast render mode,
  navigation assistance and per-need presets
  ([PlayStation](https://www.playstation.com/en-us/games/the-last-of-us-part-ii/accessibility/), U). AC Shadows narrates
  menus and much of the HUD, adds audio description for cinematics and non-visual navigation cues
  ([Ubisoft](https://news.ubisoft.com/en-us/article/1Y0Q8goho9gJzCV2UBjyUJ), U).
- **Platform rules:** Xbox Accessibility Guidelines cover text (101), contrast (102), subtitles (104), narration (106)
  and input (107) ([Microsoft](https://learn.microsoft.com/en-us/gaming/accessibility/guidelines), U). Steam Deck
  Verified needs text at least 9 px high at 1280x800 (12 recommended), glyphs matching the active device, and text entry
  that works on a controller ([Valve](https://partner.steamgames.com/doc/steamdeck/compat), U).
- **Engines:** UE CommonUI routes input to the top-most activated widget and maps glyphs per platform
  ([Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/commonui-input-technical-guide-for-unreal-engine),
  U). Studios also buy HTML/CSS or XAML middleware ([Gameface](https://www.coherent-labs.com),
  [NoesisGUI](https://noesisengine.com), U).
- **Rust and open:** Bevy 0.19 added `EditableText` ([notes](https://bevy.org/news/bevy-0-19/), U) and 0.20 more
  widgets ([notes](https://bevy.org/news/bevy-0-20/), U); the 0.20 sources contain a text-input widget, AccessKit
  adapter and accessibility nodes on headless widgets (file list read). Unicode MessageFormat 2 is stable since CLDR 47
  ([Unicode](https://blog.unicode.org/2025/02/unicode-cldr-47-beta-available-for.html), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. Specs: `superfargoth/docs/specs/ui.md`, `menus.md`,
`map.md`, `ui-text.md`.

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| Screens, slots, themes as mod records; screen stack, input routing | CommonUI | built | `sf/sf_ui/src/stack.rs`, `sf_ui_bevy/src/router.rs` | V | Lua UI parked | - | |
| CSS theming, one layer per mod, error attribution | Gameface | built | `sf/sf_ui_css/src/compose.rs` | V | game sheet not hot-reloaded (TODO in `mw_boot_bevy/src/ui_theme.rs`) | S | |
| Gamepad navigation, device switching, glyphs | all console titles | partial | `sf_ui_bevy` `nav.rs`, `device.rs` | V | glyph names only (no icons seen); no controller-specific layout found; no gamepad-only pass logged | M | art |
| Rebinding, conflicts, hold/toggle | UE, TLOU2 | built | `sf_ui/src/rebind.rs`, `mw/mw_controls_bevy` | V | journal is a hard-coded J, no pad (`mw_rpg_bevy/src/dialogue.rs:84`); key labels ignore layout | S | |
| Look sensitivity, invert, dead zones, FOV | all | missing | constants in `mw_player_bevy/src/lib.rs:106` | V | player cannot change them; against the tunables rule | S | tunables |
| Main menu, pause, loading, intro videos | all | built | `sf_ui_screens`, `mw/mw_exterior_bevy` | V | owner MM-1: look crude; no credits | M | art |
| Save and load menu | all | built | `sf_ui_screens/src/saveload.rs`, `mw_saves_bevy/src/menu.rs` | V | generated names only | S | text entry |
| Options screen, graphics presets, advanced page | Nixxes ports, CP2077 | partial | `options.rs`, `graphics_page.rs`, `advanced_page.rs` | V | no Apply/Revert (MF-5), gameplay page, search, previews or benchmark | M | |
| Display settings: mode, monitor, resolution, vsync, cap, upscaler | all PC | specced | `menus.md` §6, slice S3 | D | no player rows found | M | MF-5 |
| First-run setup screen | launchers | specced | `bevyrrowind/docs/specs/setup.md` (draft) | D | new users need the command line | M | |
| HUD: bars, crosshair, use prompt, slots | RDR2 | partial | `sf_ui_screens/src/hud.rs`, `mw_player_bevy/src/hud.rs` | V | no status effects, spell, enemy bars, HUD options or auto-hide | M | combat, effects |
| Compass | Skyrim | partial | `hud.rs` heading text | V | no strip or places (MAP4) | S | map |
| World map, fog, places, pins | Elden Ring, TotK | specced | `map.md`, MAP1-MAP5 | V | no map code at all; M key action unused | L | bake |
| Minimap, route line, diegetic guidance | GTA, Tsushima | specced | TV19-TV20 (route line, auto-ride) | D | no minimap or wind-style hint designed in detail | M | map, nav |
| Inventory screen | SkyUI, KCD2 | partial | `sf/sf_ui_inventory`, `mw_rpg_bevy/src/inventory_ui.rs` | V | no equip, drop, split, tooltip stats, paper doll | M | equip, 10 |
| Container, barter, service list | all RPGs | built | `container.rs`, `trade.rs`, `service_list.rs` | V | barter and services mostly untested in game (D) | - | |
| Dialogue window, journal | BG3, KCD2 | built | `dialogue.rs`, `journal.rs`, `sf/sf_rpg_ui` | V | cinematic presenter in 11 | - | |
| Books and scrolls | Skyrim, KCD2 | partial | `sf_ui_bevy/src/reader.rs`, `mw/mw_ui/src/book.rs` | V | the game never spawns the reader | S | |
| Toasts, message boxes | all | built | `sf_ui_bevy/src/notify.rs` | V | | - | |
| Stats, magic, level-up, wait/rest, character creation screens | all RPGs | missing | stats and spell list only named in `ui.md` "Screens" | V | blocks the RPG loop | L | stats, effects |
| Nameplates, markers, diegetic screens | Cyberpunk | partial | only the lock reticle, `sf_combat_bevy/src/marker.rs` | V | no anchor widgets or render-to-world UI | M | |
| Text entry, on-screen keyboard, IME | all | missing | no `EditableText` use | V | names, search | M | Bevy widget |
| Subtitles and captions | TLOU2, GTA VI | specced | `ui.md` open question 5, `dialogue-presentation.md` | V | voice lines only logged (`mw_audio_bevy/src/lib.rs:577`) | M | |
| Text, HUD and menu scale | XAG 101, Deck | partial | `UiSettings` (`sf_ui_bevy/src/lib.rs:162`) | V | text scale read by reader, journal, toasts only; HUD and menu scale unread; no rows | M | |
| High contrast, colour-blind, reduce motion | TLOU2, GTA VI | partial | class hooks in `sf_ui_css/src/plugin.rs` | V | no theme variant shipped, motion affects toasts, no player rows, no in-world mode | M | |
| Narration, audio description, navigation assist | AC Shadows, TLOU2 | missing | Bevy widget roles only | D | no labels or speech; Narrator untested | XL | 12 |
| Safe area, ultrawide | consoles | specced | `ui.md` open question 6 | D | ultrawide HUD placement undesigned | S | |
| Localisation | all AAA | partial | Fluent loader `sf_ui/src/l10n.rs` | V | one English file; no language row, CJK fallback fonts or RTL | M | fonts |
| Mod settings and UI extension points | SkyUI/MCM | built | `ui.setting`, `ui.slot`, `ui.column` records | V | scripted UI parked | - | Lua |
| Mod manager screen with conflicts | Larian, Bethesda | specced | `ui.md` "Screens" | V | no screen | M | `sf_mods` |
| Photo mode | CP2077, GTA VI | missing | dev free camera only (D) | V | not in specs or roadmap | M | camera, 01 |
| Rumble, adaptive triggers | DualSense titles | missing | no rumble call in either part | V | settings and event map | S | 08 |
| Tutorials, hints, in-game help | all AAA | missing | - | D | nothing designed | M | |
| Difficulty and assists menu | TLOU2 | missing | rows specced for combat only (`combat-npc.md`) | D | no player page | S | 08 |
| Console, perf and feature panels | engines | built | `sf/sf_console`, `mw/mw_devtools_bevy` | V | | - | |

## Christmas list

- Photo mode with free camera, pause or frame step, time and weather, poses and expressions, lens and grading, HDR
  stills, mod-supplied filters.
- Need-based accessibility presets chosen at first boot, narrated menus and HUD, audio navigation, an in-world
  high-contrast mode, assists for every held or timed input.
- A HUD that appears only when needed, with a per-element editor; guidance by wind, landmarks and NPC directions when
  markers are off.
- A layered map: painted world, interior and city plans, search, filters, routes, shared co-op pings.
- Diegetic devices (phone, journal, map in hand) as render-to-world screens fed by mod data.
- A modern inventory by default: search, compare, favourites, radial quick wheel, live character preview.
- Settings with before/after previews, a VRAM meter, a built-in benchmark and HDR and safe-area calibration.
- A mod manager in the main menu with load order, conflicts and one-click disable.

## What's left

1. Player basics: display page with keep-or-revert, look sensitivity/invert/FOV as settings, journal in the keymap,
   `UiSettings` fed from setting rows. Small, and every tester hits them.
2. Close the RPG loop: host the book reader, equip/drop/split, then stats, magic, wait/rest and character creation.
3. Subtitles, captions and safe area, built with the dialogue presenters (11).
4. Map MAP1-MAP5 and the compass strip; one route model for line, auto-ride and hints.
5. Gamepad-complete pass: icon glyphs, text entry, Deck text minimum as a headless layout test.
6. HUD content (effects, enemy bars, nameplates) as mod slots fed by view-models, per local player (net-ready).
7. Localisation plumbing (language row, fallback fonts) while there is only one English file; owner-judged art pass.
8. Then photo mode and rumble, then narration and the deeper accessibility set.
