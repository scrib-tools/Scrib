# Inventory and character-screen UI in shipped games (research, 2026-12-15)

Purpose: decide the redesign of our character screen and the UI around it, from pictures actually opened, not articles alone.
Images: `shots/ui-research-2026-12-15/games/<game>/NN-*.jpg` (untracked), indexed in `games/index.json` (28 images).
"Saw" = visible in an image I opened (file name given). "Source says" = text read in this run (URL). "Search summary" = only the
search tool's digest of a page I could not open in full: treat as weaker. "Inference" = mine. No verdict on our own rendering.

## Per game

### Red Dead Redemption 2 (satchel, wheel, wardrobe)
- Saw `rdr2/02-satchel-grid`: one narrow centred panel, 4x4 grid of monochrome line-art icons, stack counts as small round badges,
  a row of 8 category icons switched with L1/R1, red frame on the focused cell, ONE name + one sentence for the focused item,
  "Carrying 1 of 5". Legend: three verbs (Discard, Use, Back). Background is a desaturated dark plate. No character shown.
- Saw `rdr2/01-wardrobe-boots`: the clothing screen has no 3D preview window. The game camera drops to the boots and a left black
  panel shows three swatch icons plus the item name; legend View / Save Outfit / Equip / Back. The body is the world.
- Saw `rdr2/03-weapon-inspect`: weapon is held in the character's hands, close camera; stats are six segmented bars
  (Damage, Range, Fire Rate, Reload, Accuracy, Condition), no numbers.
- Saw `rdr2/05-weapon-wheel`, `04-wheel-fishing`: hold-open wheel; the world goes black and white and blurred but stays visible; 8
  icon-only sectors with ammo counts; red arc on the highlight; the centre disc shows name, stat bars, ammo type and "10 / 60";
  tabs Weapons / Items / Horse on R1; hint "Release L1 to equip the cheese".
- Source says (search summary, not opened): satchel opens by holding d-pad right; a forum poster calls RDR2 inventory "mightily
  confusing" ([search result](https://steamcommunity.com/app/1174180/discussions/0/1861616055079861022)). Per Schreier, Rockstar
  tried "trays and webs" and other replacements and ended on a wheel again
  ([TechRadar](https://www.techradar.com/nz/gaming/rockstar-spent-months-if-not-years-trying-a-million-different-things-that-would-replace-the-weapon-wheel-to-make-loadouts-more-realistic-in-gta-6), opened).
- Actions: equip from wheel = hold, stick, release (1 gesture); satchel use = open, pick, X (3).
- Cost of being sourced: `rdr2-case-study.vercel.app` (a UX review of the item wheel) returned 404; no designer interview found.

### Cyberpunk 2077 (2.x)
- Saw `cp2077/01-equipment-body`: live V centred, weapon cards left, clothing slot groups (Head, Upper Body, Lower Body, Special)
  on the right, Quick Access + Cyberdeck bottom right, stats block (Armor, Health, Stamina: icon + number) left. "Backpack" and
  "Cyberware" are two buttons. Carry "37/200" and money top right. NEW tags on items.
- Saw `cp2077/02-backpack-list`: the long list is a SEPARATE screen: filter icon row, sort dropdown, weapon cards four per row with
  a big weapon silhouette, ammo and type; green up / red down arrow on every card against what is equipped; a red-tinted card for an
  unmet requirement. The body is gone here. Components are tile icons with counts, no names.
- Saw `cp2077/04-compare-tooltip`: hover card beside the equipped card; the headline number (DPS) is coloured green with an up
  arrow or red with a down arrow; weight and price at the foot.
- Saw `cp2077/03-quick-wheel`: in play, blurred red-tinted world, 8 slots, a detail card for the highlighted entry on the right,
  one prompt "APPLY".
- Source says: 2.0 "Simplified item tooltips. The most important stats are now represented by bars to make comparison easier";
  "preview clothing and weapons not only at vendors, but also in your inventory"; "Improved D-pad navigation in menus"
  ([CD Projekt](https://cyberpunk.net/en/news/49060/update-2-0)). A GDC 2023 talk exists on the UI system (thousands of UI
  instances; Arkadiusz Antonik) but its abstract is technical only ([GDC Vault](https://www.gdcvault.com/play/1034160/User-Interface-in-Cyberpunk-2077)).
- Search summary: a Pixso critique says inventory fonts are weak and heading sizes do not separate hierarchy.
- Inference: the shipped answer to "body plus many items" is two screens: body and slots here, long list there.

### The Witcher 3
- Saw `witcher3/01-inventory-body`: Geralt full-height right of centre; equipment slot clusters laid out like the body (swords,
  bolts, consumables left of him, armour and horse slots right); the item list is two small columns (Weapons / Armor) at the far left
  under a 5-icon category row; weight "9/60" and coins top-left; button legend at the foot. The list area is tiny here (a few items).
- Source: the 4.0 next-gen patch notes could not be opened (VGC 403); a search digest found no inventory redesign in 4.0
  ([search result](https://gameranx.com/updates/id/417086/article/the-witcher-iii-wild-hunt-next-gen-update-is-live-patch-notes/)).
  The "inventory redesign patch" is therefore UNCONFIRMED; I found no source for it.

### Kingdom Come: Deliverance 2
- Saw `kcd2/01-inventory-list-body-niche` (Russian client): parchment list with shield-shaped category tabs, group headings and
  nine columns of icons and numbers (condition, weight, price...); to the right the character stands in a Gothic niche flanked by two
  grids of coloured slot icons; stat table under it; carry "212/281" in the list footer. Visually the densest screen in this study.
- Saw `kcd2/02-compare-red-deltas`: left panel with flavour text and stat rows plus red "-30, -28" deltas against the equipped
  item; in the same image the labels "Прочность" and the next row overlap (text collision).
- Habr's UI critique (read in full; [source](https://habr.com/en/articles/925516)): list is cluttered and slow to scroll, suggests
  search and a tile view (S.T.A.L.K.E.R.-style); item description sits in different places in inventory / loot / trade; stat names
  hard to tell apart; no notification badges on tabs; hint popups too large and too frequent; hold-to-confirm praised for
  irreversible actions; settings without previews criticised against RE4 remake.
- Saw `kcd2/03-trade-haggle-slider`: haggling is a close-up of the merchant's face with ONE vertical price gauge and 3 prompts, no list.
- Saw `kcd2/04-book-reading`, `05-hand-drawn-map`: see "Diegetic".
- Source (spec, GamePressure, not re-read): overload penalties graded; weight column per item.

### Elden Ring
- NO IMAGE obtained (Interface In Game started a bot challenge after a few requests, PowerPyx blocked hotlinks, Game UI Database 403).
- Source says (search summaries only): equipment and inventory are separate screens with little overlap; sort is hidden behind the
  help function; the menu does not pause the game ([UX Collective](https://uxdesign.cc/the-ux-and-ui-of-elden-ring-42036ad0e24c),
  403, digest via search); quick items: tool belt of 10 set on the equipment screen, pouch of 4 used by holding Y/Triangle plus a
  d-pad direction ([PowerPyx](https://www.powerpyx.com/elden-ring-how-to-use-quick-slots-item-wheel/), opened); defenders say the
  minimalism is livable (Kotaku, via search digest).

### The Last of Us Part II
- NO IMAGE obtained (Steam trailer shots show no menus; Interface In Game blocked).
- Source says: backpack weapon swap = hold Square, release to exit, can be set to toggle
  ([PlayStation accessibility](https://playstation.com/en-us/games/the-last-of-us-part-ii/accessibility/), search snippet).
  Neonakis on the first game's UI: an all-in-one weapon/upgrade menu was "cluttered and slow to use mid-combat", so upgrades moved to
  workbenches in the world; "The overall UI has to feel cool the next hundred times"
  ([PlayStation LifeStyle](https://www.playstationlifestyle.net/?p=313541), opened; TLOU 1, not Part II).

### Baldur's Gate 3
- Saw `bg3/01-party-inventory` (Steam store shot): four party members at once, each a full-height 3D body with slot icons left and
  right, AC badge, a small icon grid and a weight bar; no item names visible anywhere.
- Search summary: criticised for no shared inventory, unreliable "sort by type", controller sorting tedium; a popular mod,
  "Better Inventory UI" ([Dexerto](https://dexerto.com/baldurs-gate/baldurs-gate-3-players-have-one-major-complaint-about-items-2369062), [Everyeye](https://www.everyeye.it/notizie/baldur-s-gate-3-mod-gratis-risolve-problemi-inventario-spopola-pc-686744.html)).
  (Mods are another researcher's topic; I only note the complaint.)

### Diablo IV
- Saw `d4/01-character-screen-2020-wip` (Blizzard, pre-release, "Work in progress"): large 3D hero in the middle, six slot tiles
  each side, stat panel of six icon+number lines, bag grid with four tabs under it. `d4/02-icon-style-tests`: rarity as card tint.
- Source says ([Blizzard Feb 2020](https://news.blizzard.com/article/23308274/iv2020-2), opened): no return of different-sized items
  "to avoid interrupting gameplay with pockets of inventory management"; painterly icons dropped because they read poorly small,
  moving to icons from the 3D models; rarity also shown by border decoration (accessibility).
- Search summary: later complaints of overloaded tooltips and stacked badges; Season 2 added stash search/filter and consistent
  affix order for comparison ([GameSpot](https://www.gamespot.com/articles/diablo-4-inventory-management-will-get-a-whole-lot-easier-with-season-2/1100-6518152/)). Wowhead's summary page opened but body missing.

### Resident Evil 4 remake
- NO IMAGE obtained (the only candidate was a blurred 10-quality thumbnail; Steam shots have no menus).
- Source says: grid attache case, items rotate 90 degrees, "Inventory Tetris"; the remake adds crafting and automation
  ([Gfinity](https://www.gfinityesports.com/guides/resident-evil-4-remake-inventory-system), opened; others search digests).
  Habr praises its settings screen for live previews.

### Zelda: Tears of the Kingdom (and Echoes of Wisdom for scaling)
- NO TotK menu image obtained. Saw `zelda/01-echoes-notebook-grid` (Echoes of Wisdom, shipped): 5-wide icon grid, tab icons with L/R,
  big preview and two sentences on the right. Source says ([GMTK](https://gmtk.substack.com/p/can-i-fix-zeldas-ui-using-unity),
  opened): with 116 echoes the single horizontal row is slow, wrap and sort "only help a little", sticks are poor for grids, a
  radial menu "does not scale to 116" (saw `zelda/02-radial-116-fails`, the author's own prototype, NOT the shipped game);
  fixes tried: acceleration while held, Cross-Media-Bar columns (`03-cross-media-bar-prototype`, prototype), a grid in 5 tabs of
  up to 36 switched with one bumper, a favourites ring of 8.
- Source says ([Nintendo Everything](https://www.nintendoeverything.com/zelda-breath-of-the-wild-and-tears-of-the-kingdom-dev/)):
  Nintendo UI designer D. Shimizu: for TotK "we thought about taking the existence of the UI to the absolute minimum".
- Search summary: TotK added a quick menu, drop without opening the menu, a "most used" sort for fusion items
  ([Nintendo Life](https://www.nintendolife.com/features/26-tweaks-that-make-zelda-tears-of-the-kingdom-better-than-botw?page=2)).

### Dead Space remake
- Saw `deadspace/01-ammo-on-weapon`: ammo count floats as a hologram at the weapon, a cyan light column on the suit's spine; no frame.
- Source says: inventory and conversation are holograms; the author of the diegetic piece warns of clutter and accessibility cost
  ([indieklem](https://indieklem.substack.com/p/19-the-diegetic-dilemma-benefits), opened). A Habr image set also shows Dead Space
  as the diegetic reference.

### Metro Exodus, Firewatch
- Metro: NO IMAGE of UI (Steam shots show none). Search digest: status on the wristwatch, compass on the wrist, backpack as a
  field workshop usable in combat; inventory is the exception, hidden until a button press (search summary, no single source opened).
- Saw `firewatch/01-map-in-hands` (Steam store shot): the paper map in one hand and compass in the other over the vista, no HUD.
  Source says opening the map puts it "instantly in front of your eye", no menu or load
  ([indieklem](https://indieklem.substack.com/p/19-the-diegetic-dilemma-benefits)).

### Persona 5 Royal, Metaphor: ReFantazio (motion and type)
- Saw `metaphor/01-main-menu-typography`: the command menu is giant slanted serif words over painted art; the selected word
  (Equipment) sits in a red paint splash; money and MAG as two tags; Confirm/Back at the corner.
- Saw `metaphor/02-equipment-party-pick`, `03-party-screen`: face-strip rows with two numbers and a rank numeral; the selected row a
  bold colour band; one or two lines of text per screen.
- Saw `p5r/01-dialogue-date-overlay`: date stamp and speech balloon are cut-out graphic shapes; three tiny prompts.
- Source says: Suto took type inspiration from ransom-note Sex Pistols covers; treats programmers as creative partners
  ([dtnext](https://www.dtnext.in/amp/story/edit/exuberant-video-game-menus-designed-with-da-vinci-in-mind-807823), opened). Search
  digests (not opened in full): P5's menus used a 3D model that spins and ends on a pose, with a special tool; P5 avoided colours
  other than red; Hashino calls such menus "actually really annoying" to make and P5's "impossible to read at first"
  ([GamesRadar](https://www.gamesradar.com/games/jrpg/persona-director-and-jrpg-veteran-says-the-amazing-menus-in-metaphor-refantazio-were-really-annoying-to-make-just-as-persona-5s-were-impossible-to-read-at-first)).

### S.T.A.L.K.E.R. (added: Habr's own tile-view example)
- Saw `stalker/01-tile-grid`: items occupy grid cells by their size (long rifles span many cells), drawn as renders of the 3D
  model; ammo boxes show only counts; description panel empty until focus; suit figure small on the right with coloured stat lines.

### Horizon Forbidden West, God of War Ragnarok
- NO IMAGE (Steam shots show no menus; Interface In Game blocked). Search digests only: HFW added inventory resizing and sort
  categories after Zero Dawn complaints; its weapon wheel is direction-based, so a short flick picks the wrong item, and holds fewer
  slots than weapons ([search result](https://steamcommunity.com/app/2420110/discussions/0/4292566217062630703), BGR, Siliconera).
  GoW Ragnarok: nothing sourced. Swap candidate not found; both left as gaps.

## Patterns that recur
1. **Body and long list are rarely on the same screen.** CP2077 splits them (`cp2077/01` vs `02`); RDR2's satchel has no body and the
   wardrobe uses the world camera (`rdr2/01`); W3 and KCD2 put the body beside a SMALL or dense list. D4 and BG3 put body plus a small
   bag grid. (Saw.) Inference: where the item count is large, the list gets the full screen.
2. **Slots are arranged around or beside the body** (W3, CP, D4, BG3, KCD2): the body is the slot map. (Saw.)
3. **Name only for the focused item**; the grid carries icon + stack count (RDR2 02, BG3, STALKER, Echoes). (Saw.)
4. **Stats are bars or a headline number with a coloured arrow**, not tables: RDR2 03, CP 04. KCD2's numeric table is the
   counter-example and gets the criticism (Habr). (Saw + source.)
5. **Quick access is a hold-open wheel with the world still visible** (RDR2, CP, HFW, TLOU2 hold). Wheels hold ~8 per page; more
   goes on tabs (RDR2 R1) or favourites; a wheel with 116 entries is unusable (GMTK prototype image). HFW's direction wheel draws
   "flick picks wrong item" complaints (search digest).
6. **Sort/filter/search are visible controls** (CP backpack: filter icon row + sort dropdown). ER's hidden sort is the cited failure.
7. **Rarity and state are tints and small glyphs**, with a second non-colour cue (Blizzard).
8. **Many items: tabs of <= ~36, categories, search, acceleration on hold** (GMTK; D4 Season 2 added search; KCD2 critics ask
   for search and tiles).

## What makes it feel good (juice)
Sourced juice is thin: no designer gave millisecond numbers for an inventory.
- Saw: the world behind a wheel is desaturated or tinted and blurred, not hidden (RDR2 04/05, CP 03): the transition keeps place.
- Saw: a page turn is a motion-blurred page (KCD2 04); the focused cell has a clear frame (RDR2 02, Echoes 01); selected row is a
  colour band (Metaphor 03); the focused number changes colour with an arrow (CP 04).
- Source says: general UI animation guidance: ~100 ms for small feedback, 200-300 ms for a substantial change, under 500 ms,
  ease-out by default, entrances slightly longer than exits, honour reduced-motion
  ([NN/g](https://www.nngroup.com/articles/animation-duration/), opened). Not game-specific.
- Source says: Persona's menus are expensive: the director calls them annoying to make (search digest); Suto asks what will
  surprise players and what they will talk about (dtnext).
- Source says: "The overall UI has to feel cool the next hundred times" (Neonakis, PSLifestyle): repeated-use feel beats first-look.
- Source says: GDC 2025 had a talk on designing UI sound with intention (J. Bell, search digest only). No sound timing or sample
  design was sourced for any game here: UNCONFIRMED.

## How they avoid text
- Icon + count only in the grid; the focused item gets a name and one line (RDR2 02, Echoes 01, BG3).
- Bars for stats (RDR2 03, CP 2.0 notes); one coloured headline number with an arrow (CP 04); red/green deltas (KCD2 02) but KCD2
  shows what happens when every number is also a label: overlap and clutter.
- Component and ammo tiles with no names (CP 02 left column, STALKER).
- Menu entries as large type or typographic art (Metaphor 01), so the word IS the button and there is no sentence.
- Two-to-three prompts, not a key list (RDR2, KCD2 reading, P5 dialogue).
- Haggling as one gauge on the NPC's face (KCD2 03).

## Body beside the list: for and against
For (saw/source): W3 and D4 make the character the hero of the screen and the slots read as a body map (W3 01, D4 01); CP 2.0
added in-inventory preview of clothes and weapons (CD Projekt); BG3 shows four bodies at once; RDR2 uses the world camera on the part
being changed (01), which is a body-beside-item without a separate view; Blizzard rebalanced the layout around the body.
Against (saw/source/inference): no shipped example puts a big live body beside a dense list of hundreds of items: CP moves the list
to its own screen (02); W3's list area is tiny; KCD2's body is a small figure in a niche and its list is criticised as cluttered and
slow; RDR2's satchel dropped the body altogether. The body is not what you browse with. Our owner's complaints (grid mess, text
over icons, body too centred) match the case of cramming list + detail onto one half beside the body. Inference: body view for
equipping (slots, preview, wardrobe-style camera on the focused slot), a full-width list for browsing, and the slot picker opening
the list filtered to what fits, as the spec already says. Camera-on-walls: RDR2 solved it by not re-framing the whole body, only the
focused part, in the world (01); unconfirmed how it avoids collisions.

## Diegetic books and maps
- Saw `kcd2/04-book-reading`: the book fills the screen as an object on its lectern, page turn motion-blurred, three prompts only.
  Text readable because it is large, dark ink on a lit page, with the rest of the scene darkened.
- Saw `kcd2/05-hand-drawn-map`: a stash map held in the world, thick ink strokes, three or four labels, one red route; only Close.
  The map is an illustration, not a data map: readability by omission.
- Saw `firewatch/01-map-in-hands`: held map + compass, world visible behind; source says it appears instantly and skips a menu.
- Cost (source, indieklem): diegetic UI costs accessibility and risks overload; Risk of Rain 2's in-world display "cannot replace
  a more traditional interface". Habr notes KCD2 still needs HUD bars and a compass in minigames.
- Inference: books and maps work as full-screen props with a darkened world; they are for few, large items, never for a list.

## Other UI (HUD, prompts, dialogue, loot, pause)
- Show only when relevant: KCD2's detection indicator appears only when detection is possible, low energy desaturates the screen
  (Habr captions, and its Zelda stamina example); Shimizu's "UI at the absolute minimum" for TotK.
- Prompts: bottom-right, 2-3 verbs (RDR2, KCD2, P5). Habr praises hold-to-confirm on irreversible actions and criticises large
  full-screen hint popups that repeat.
- Dialogue: P5 shapes the box (cut-out balloon, `p5r/01`); KCD2 trade turns haggling into a gauge (`kcd2/03`).
- Consistent item popup: Habr's complaint that KCD2's description sits left, right or both depending on screen, and a praised
  S.T.A.L.K.E.R. popup "looks the same everywhere".
- Previews in settings (RE4 remake) over text-only hints (Habr).
- Not researched in depth: pause menu, loot pickup toast (no images obtained; TLOU and HFW sources blocked).

## Gaps and challenges to the spec
- Images missing: Elden Ring, TLOU2, RE4 remake, TotK, Metro Exodus inventory, HFW, GoW, Witcher 3 4.0. Reasons: Game UI
  Database 403; Interface In Game bot challenge after ~12 requests (I stopped, no workaround); Fandom 402; PowerPyx hotlinks fail;
  Kotaku, UX Collective, Behance, PC Gamer body, Siliconera, VGC, amara 403. Steam store shots rarely show menus.
- No millisecond timings or sound design from any game. No designer talk found for RDR2's UI. Witcher 3 "inventory redesign patch"
  not found. Habr's critique is of the Russian client; layout is the same in other languages, text lengths differ.
- Spec challenge 1: its table says "KCD2 and Cyberpunk show items beside the body"; true for KCD2, but CP keeps its long list off
  the body screen (cp2077/02). Spec challenge 2: spec design puts body, slots, tabs, list, detail and footer on one screen; no
  shipped game found does that with large item counts. Spec challenge 3: "RDR2 could not be sourced" is closed: wheel with tabs,
  centre disc detail, world desaturation are now seen. Spec challenge 4: spec's per-item columns (weight etc.) mirror KCD2, the
  most criticised list here.
