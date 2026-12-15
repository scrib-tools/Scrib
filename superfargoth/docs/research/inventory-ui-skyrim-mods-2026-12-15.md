# Skyrim (and FO4 / Starfield) mod UI and inventory: the visual and mechanical pass (2026-12-15)

Extends [inventory-ui-mods-2026-12-14.md](inventory-ui-mods-2026-12-14.md) (text and code: SkyUI, Wheeler, Soulsy, QuickLootIE,
moreHUD, OpenMW, UIEX; not repeated). Images: `shots/ui-research-2026-12-15/mods/` (untracked), index in `mods/index.json`. Code read
from shallow clones (commit in each row). "Seen" = an image I opened; "inferred" is marked. Spec not edited.

**Not reachable:** every Nexus page (HTTP 403 to automated fetch; not worked around). Owner can open: Untarnished UI
https://www.nexusmods.com/skyrimspecialedition/mods/75188 , Dear Diary Dark Mode .../mods/60837 , Edge UI .../mods/130983 ,
I4 .../mods/85702 , Show Player In Menus (mirror says id 81291). Reddit, Nordic UI (no source or page read at all), YouTube beyond
auto-thumbnail frames. Game-video frames are 480x360 and low quality; marked below.

## Per mod

### TABHOLD / LOOTHOLD / UIHOLD / MAPHOLD / CASTHOLD ("The Hold" suite, SethSaidThat, 2026, Modhold)
The most current full overhaul I found (Modhold UI list dated late 2026). Source: closed as far as read (no repo link on the pages);
UIHOLD runs on Magelight UI or Prisma UI (web UI), "the game still does all the work underneath ... only the look changes"
(https://modholdmods.com/g/skyrim-se/mods/1107/uihold-ui-overhaul).
- **TABHOLD (seen `thehold-suite/02`):** the tab menu is a diamond of four big labels (Skills / Items / Quests / Map) with the extra
  pages as small text above and below, drawn over the **live world with the player standing in it**, a level card and a clock at
  left. No window; the world is the background. Closest match to our "full screen over the framed body".
- **LOOTHOLD (seen `03`; text https://modholdmods.com/g/skyrim-se/mods/1699/loothold-looting-overhaul):** same idea as QuickLootIE,
  plus a card for the picked item: weapon damage next to the equipped weapon, armour rating next to the worn slot, effects, carry
  weight now and after (seen: `147.6 -> 149.6 / 600`), gold per pound, "Owned: taking it is stealing" in red; take-all never
  steals by default; hold E opens the full container. The same card shows for loose things in the world.
- **MAPHOLD (seen `04`):** the world map as a painted map on a wooden war table with props around (candle, horn, shields).
- **CASTHOLD/HUD (seen `05`, `06`):** an 8-slot numbered hotbar at the bottom, party portraits top left, compass bar; HUD of the
  Hold ships 16 themes and a live editor (page text).
- **Praise/complaints:** not read (comments not fetched). Visual language: thin corner brackets, diamonds, letter-spaced caps,
  glyph legend at the bottom (`01`). Few words: names, two numbers, a legend.

### Untarnished UI (Vorganger), Dear Diary Dark Mode (uranreactor), Edge UI (EugeneUI), Nordic UI
Only Nexus search snippets and videos; **no source found for any**. Untarnished is a flat Elden Ring-styled skin built on Dear
Diary Dark Mode; 1.1.6 removed the slide animation of the inventory menus; options include inventory and favourites scroll speed;
the LE port adds weapon stats to the item card (Nexus search snippet, not the page). Edge UI aims "closer to a modern AAA title"
(creator videos' blurbs); the Boosty page says it targets 16:9 and 21:9 only (https://boosty.to/eugeneui, via search result).
- **Seen (video frames, low-res):** Edge UI 0.43: list with columns on the left, the character standing in the world in the
  middle, a small name plate with two counters at bottom right (`edgeui/02`); a favourites panel of small icons with toggles at
  the right edge beside the unobstructed player (`edgeui/01`); dialogue as one subtitle line under the speaker name and one
  choice at the screen edge (`edgeui/03`, `nolvus-untarnished/01` which of the two skins is unconfirmed).
- **Untarnished skin of QuickLootIE (seen `untarnished-quickloot/01,02`, repo below):** flat dark panel, effect-colour icons
  (pink health potion, green stamina, purple poison), VAL/WGT/V/W columns, count `3 / 225`, glyph legend E/R/Q with pictograms
  instead of words. The README says the skin is artwork only: five things change (background shape, row highlight, layout
  offsets, button art, scaling grid), no code.

### Show Player In Menus (derickso, MIT, 160cf34; fork of Parapets' Oblivion-style viewer)
- **Problem:** Skyrim's inventory shows no player. **Seen (`show-player-in-menus/01`):** SkyUI list on the left half, player and a
  follower standing right, in the world, markers in the list (eye = read, diamond = enchanted, star = favourite, hand = equipped).
- **How (code, `src/Event.cpp`):** on menu open it moves the third-person camera state: sets `thirdState->posOffsetExpected /
  posOffsetActual` to an over-the-shoulder offset (`:407`, `:555`), vanity min/max distance (`:398-399`, `:545-546`), sets
  `camera->worldFOV = 90` (`:557`), rotates the player to face the camera with a projection and angle delta (`:478-495`), calls
  `player->Update3DPosition(true)` (`:565`); restores the saved camera state on close (`:587`). Rotates only when the 3D item
  preview is not maximised (`:265-268`). Options: skip in combat, hide floating armour, spin the model with right stick.
- **Verdict for us:** same design as our spec ("game camera blends to a framing, no separate preview scene"); this is community
  proof it is wanted (PC Gamer calls it "100% essential"). Code is Skyrim-camera-state hackery: design only.

### SkyUI look (see first pass for columns and licence)
Seen: `wheeler/04`, `show-player-in-menus/01`, `skyui/01-03`: category icon row on top, filter box, columns, a **3D rotating item in
the world on the right** with a framed three-number card (damage/weight/value), legend bottom left, weight and gold bottom right.
Barter: the merchant stays visible across the counter (`skyui/01`). Weakness visible in `skyui/03`: one long undifferentiated
list; the only help at 1,000 items is sort and filter.

### StarUI Inventory (Starfield, m8r98a4f2) and FallUI (FO4, same author)
Seen (`starui/01`): a compact table (CNT DMG DPS MASS VAL V/M AMMO), sort arrow on a header, **rows tinted by rarity** (gold, purple),
selection tinted cyan, a large 3D item with a small card at the right, legend with COMPARE TO EQUIPPED / SORT / FAVORITE. Text
sources: column header sort, default sort per category, optional secondary key, 40+ columns, bulk transfer of a whole category
to containers and ships, controller sort cycling (https://www.pcgamer.com/rejoice-theres-already-a-starfield-interface-overhaul-called-starui/,
https://allmods.net/starfield-mods/starfield-user-interface/starui-inventory-v1-0-4/ via search; FallUI link: GamesRadar article title only).
Source not read: design only.

### Inventory Interface Information Injector (I4, Exit-9B / Parapets, MIT, 52cc4cb)
Icons and column data are **JSON rules, not code**: `{match: {formType, keywords, formId anyOf...}, assign: {iconSource, iconLabel,
iconColor, subType, subTypeDisplay, materialDisplay, weightClassDisplay, infoDamage, infoArmor, infoValue ...}}`
(`data/SKSE/Plugins/InventoryInjector/Skyrim.json:1-28`, schema `docs/InventoryInjector.schema.json:178-226`). Icon sets ship as
separate packs with their own rule file (`I4IconAddon.json`). Matches our "content is a file, add one more by saving" rule exactly.
**Portable** (MIT) as a format idea: match on keywords + form, assign an icon id and colour, per pack. A fork (codepuncher
InventoryInjectorImproved, GPL-3.0) indexes icons for speed (description only).

### Wheeler (see first pass; images now seen)
`wheeler/01`: 8 sectors, white pictogram + name, four page dots at lower right (pages = several items per slot). `02`: colour per
effect family (potions), centre disc shows the hovered item and its effect text. `03`: the wheel fades in over a moving world
(motion blur visible), centre shows description. `04`: the edit mode opens in the SkyUI inventory. Wheeler icon packs
(Dodowingster Compendium: per-mod SVG icons keyed `FID_<plugin>_<formid>.svg`, repo file names) show icon-by-form-id as the community
pattern.

### Soulsy HUD (first pass; seen `soulsy/01,02`)
Four diamonds (power, left hand, right hand, consumable) with number badges and the next names listed beside; feel settings are four
rows: equip delay 750 ms, long press 1250 ms, slow time on/off, 25 % (`02`).

### QuickLootIE (first pass; seen `quicklootie/01,02`)
7-row list beside the target, VAL/WGT/V/W columns, count `132 / 1387`, three verbs E Take / R Take All / Q Search, marker glyphs.
`02` shows third person with a visible backpack plus bedroll on the character (from another mod): carry shown on the body.

## Mechanics beyond the first pass

- **Item cards compare to what you wear:** LOOTHOLD (damage next to equipped, armour next to the slot), StarUI (compare key).
  Matches our delta bars; confirms the delta should show in the loot card too.
- **Rarity/colour:** StarUI row tint, Untarnished potion icon colours, Wheeler potion colours. Colour = category/effect, not just
  rarity; icon pictograms replace words in legends.
- **3D preview:** SkyUI, StarUI and the Wheeler capture all float the item rotating over the live world, not in a box (seen).
- **Custom categories / favourites:** SkyUI favourites; Wheeler/CASTHOLD hotbars; OUTFITHOLD "dress anyone" exists (page title
  only, not read). Unsourced beyond that: dropped.

## Diegetic and in-world

- **Read the Map (Nov 2026):** no map screen; you carry a map item, pull it out (hotkey or inventory), local map unlocks after 300 s
  in an interior, three doors opened or the area cleared; eight map items sold in general stores
  (https://www.gamingbible.com/news/platform/pc/skyrim-read-the-map-mod-170299-20261110). Seen: the map is a large parchment held
  in front of the player (`read-the-map/01`). Source not read.
- **MAPHOLD** war-table map (seen) is the screen variant of the same idea.
- **Books/eating/looting animation:** Immersive Interactions - Animated Actions (book reading sitting or standing, notes, pickups,
  looting; page via search, Creations JS page not readable); Real Time Reading plays a reading animation and passes game time
  (Step Mods thread via search); Fully Animated Meals and Potions (FNIS, eating and drinking animations per food, 2012-2016 per
  page; seen `animated-meals-potions/01,02`: the item in hand, the WIP shows food-type labels per character); Animated Interactions
  SKSE blends pick-up animations into movement (Patreon page via search). No source read: **design only**.
- **VR body zones (HIGGS, GPL-3.0, 93bf67b):** the HMD-relative **zone spheres** are config: `RightShoulderHmdOffset`/`Radius`,
  `LeftShoulder...`, `MouthHmdOffset`/`Radius` (`src/config.cpp:216-223`). A hand over a shoulder zone, slower than
  `shoulderVelocityThreshold`, stashes the item (`src/hand.cpp:1920-1935`); a consumable at the mouth zone, slower than
  `mouthVelocityThreshold`, is consumed (`hand.cpp:1966-1975`). Players also use VRIK holsters (14 body slots per a guide) and MageVR
  as a physical backpack (search summaries). The pattern "body zone + speed gate + verb" is portable as design to a diegetic
  backpack/eat verb on a flat-screen too (hold an item to the mouth zone = eat, a context verb). HIGGS README says the build needs
  Havok headers it does not provide: code not portable.
- **Carry shown on the body:** `quicklootie/02` (backpack, bedroll, staff on back).

## Juice and HUD

- **Prisma UI framework** (PrismaUI-SKSE/framework, aaef071): HTML/CSS/JS views in game via the Ultralight SDK; 113 mods use it
  (Nexus page via search). **LICENSE.md is custom**: use and study allowed, private modification only, no public distribution of
  modified versions (3.2), depends on the Ultralight licence with revenue limits (3.1), no reverse engineering. **Unusable as code;
  design only.** The lesson: web views let one person ship TABHOLD-class UIs; Magelight UI (MIT, 4 stars) is a second host.
- **TrueHUD (ersh1, GPL-3.0-or-later + modding exception, 727e051):** floating enemy bars, boss bars, widgets (README; no images
  in repo). Portable only as algorithms.
- **Soulsy feel tunables** (seen) are the model for exposing slow time and delays.
- Menu animation/sound mods: nothing sourced beyond Untarnished 1.1.6 removing the slide animation (snippet) and Convenient Reading
  UI speeding book open/page turn (Step Mods via search). Gap.
- **SkyCraft** (chasmlol, MIT, 1,295 stars): a Minecraft-style 9-slot hotbar, hearts and hunger drawn over Skyrim (seen
  `skycraft/01`): proof that a whole HUD paradigm can be swapped by a mod. Not read.

## Patterns that recur
1. **Window-free:** world stays visible; list left, player or item right (Show Player, TABHOLD, Edge, QuickLoot).
2. **Icons + two numbers; words only for the name;** legend with glyphs; colour by effect family.
3. **Context card, not a page:** loot and barter cards compare to what you wear and warn about stealing and weight after.
4. **Data-driven icons/columns:** I4 rule JSON, SkyUI config.txt, StarUI ini.
5. **Hold-open wheel with centre read-out;** tap-latch; slow time as tunable.
6. **Items physical in the world:** held map, backpack on the body, eating animation with the prop.

## Code we can port (our project: GPL-3.0-or-later)
| Mod | Repo @ commit | Licence (read from file) | What exactly | Verdict |
|---|---|---|---|---|
| I4 | Exit-9B/InventoryInjector @52cc4cb | MIT (`LICENSE`) | match/assign rule JSON schema for icons and info columns | portable (format idea; rewrite in Rust/RON) |
| Show Player In Menus | derickso/ShowPlayerInMenus @160cf34 | MIT (`LICENSE`) | camera offset, face-camera rotation, restore on close | design only (Skyrim camera internals) |
| Wheeler | D7ry/wheeler @5124a10 | BSD-3 (first pass) | wheel geometry, hold/latch timer | portable (rewrite) |
| TrueHUD | ersh1/TrueHUD @727e051 | GPL-3.0-or-later + exceptions (README:27-29, `COPYING`) | bar/widget logic | compatible, little to take |
| Open Animation Replacer | ersh1/OpenAnimationReplacer @f4e7688 | GPL-3.0-or-later + exceptions (README:49) | condition-based animation swap, in-game editor | compatible; idea fits our clip-as-data rule |
| HIGGS | adamhynek/higgs @93bf67b | GPL-3.0 (`LICENSE`), "or later" not stated | body zone spheres + speed gate | design only (needs Havok headers) |
| Prisma UI | PrismaUI-SKSE/framework @aaef071 | custom (`LICENSE.md`) | HTML UI host | not portable |
| grid-inventory | skypia0147-dev/grid-inventory @0f1d9ea | GPL-3.0 (`LICENSE-GPL`, README) | Tetris-style inventory | compatible only if "or later" absent: unclear; not read |
| Untarnished QuickLoot patch | kxgcayh/UntarnishedUI-QuickLootIE-Patch | GPL-3.0 (repo metadata) | SWF skins, art only | not useful (AS2) |

## Do not overlook (open-source Skyrim mods for an engine like ours; licence from GitHub metadata unless noted)
- **Open Animation Replacer** (ersh1, GPL-3.0-or-later+exc): animations chosen by configurable conditions, in-game editor.
- **Precision** (ersh1, GPL-3.0-or-later+exc, 9ef45e0): weapon-collision combat hit detection; README says its Havok code derives
  from PLANCK and HIGGS.
- **True Directional Movement** (ersh1, GPL-3.0-or-later+exc, 57b913a): third-person movement/lock-on camera (README license only; behaviour unconfirmed).
- **TrueHUD** (above): contextual combat HUD.
- **Wheeler** (BSD-3) and **Soulsy** (GPL-3, Rust parts): quick access.
- **QuickLootIE** (GPL-3.0-or-later+exc): looting without a screen.
- **HIGGS** (GPL-3.0): VR physical interaction, body zones.
- **LightPlacer** (powerof3, GPL-3.0): lights on objects from JSON.
- **PapyrusExtenderSSE** (powerof3, GPL-3.0): script extension surface.
- **CommonLibSSE** (powerof3 fork GPL-3.0; Ryan-rsm MIT): the reverse-engineered engine API all these use.
- **Valhalla Combat** (D7ry, BSD-3, last push 2024-03): stamina/poise style combat plugin, old.
- **Community Shaders** approved already (GPL-3.0).
- **SkyrimNet** (NOASSERTION), **Mantella** (AGPL-3.0: never take): AI NPC dialogue; read licence before any look.
- **SmoothCam** (mwilsnd, no licence in metadata): third-person camera; unlicensed = design only.

## Gaps
- No image of Untarnished, Dear Diary or Nordic UI proper (Nexus refused); the Edge frames are 480x360.
- No VR, I4 icon-pack, Oblivion or Fallout 4 images; FallUI unread beyond a headline.
- Praise/complaint threads for The Hold suite, Edge, Untarnished not read.
- grid-inventory, OUTFITHOLD, Immersive Interactions, Real Time Reading not read.
