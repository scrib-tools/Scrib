# Roadmap

**The one plan.** What is next is decided here and nowhere else: lane roadmaps (`docs/roadmaps/`), the wishlist, audits and
`docs/bugs.md` feed this list and are not plans. Regrouped 2026-12-21 after the reality check
(`docs/reviews/reality-check-2026-12-21.html`). Every earlier row with its full text, measurements and links is in
[`archive/ROADMAP-to-2026-12-21.md`](archive/ROADMAP-to-2026-12-21.md): grep it by ID ("full row" below means there).

**Rules for this file.** At most ~250 lines. One entry per task, <= ~400 bytes: mark, ID, what is left, where the detail lives. IDs
never change. As-built goes to the spec, history to `CHANGELOG.md`. A task is `[x]` only when its check ran; visible work needs the
owner's eyes (`visual-checks.md`). Bugs live in [`docs/bugs.md`](../../docs/bugs.md); a planned fix pass gets one line here.
Legend: `[x]` done, `[~]` started, `[ ]` not started, `[p]` parked (needs the owner's go to resume).
How things work: `docs/wiki/index.md`; what was tried: `docs/ledger/`.

**Order.** The game comes first: section 3, one milestone at a time. Red CI, crashes and lost data (section 1) go before it; frame rate
(section 2) runs beside it, because a milestone is only done at the frame target. Section 4 waits until milestone 4. World generation runs
beside the game in cloud lanes (section 7, WG rows), never before it. Section 5 goes on in the background. Section 6 is started work that is
not next: it moves when the owner picks a row (picked: water, 2026-12-22, after milestone 2). Stop starting visible work while more than 8 checks wait.

## Owner decisions in force

1. **The next finished thing is the player chain** (2026-12-21): what a player can do, valid anywhere, never a place.
2. **Frame target** (2026-12-21; owner's laptop, RTX 4060, 1440p output, the whole game running): High (DLSS Quality) never over
   16.7 ms median, 20 ms p99; Medium (its own upscaler) 11.1 and 13.3 ms; the aim is 8.3 ms wherever possible. Earlier targets
   (11 ms, then 8.3, then 11.1) are history. `superfargoth/docs/specs/frame-budget.md`.
3. **Off in the real game until validated** (2026-12-21): on in its test scene; off in the game until look and cost passed.
4. **Raster is the main path and meets the target.** Ray tracing is the Ultra tier, a cherry on top once there is a game (2026-10-19).
5. **Shadows: the simple, industry-standard way that works well first**, no extra layers (2026-10-19, 2026-10-21).
6. **Modern rules are the goal; classic rules are a cheap extra, built last** (2026-10-23, ARCHITECTURE §1b). Content mechanics are
   ported from OpenMW; feel systems are modern, each behind a seam.
7. **Dev runs skip the menu and character creation** (`view`, `scene`, `cargo dev`); only the release start path shows them.

Still open, low priority: storm spill past region borders (~2 km vs strict); co-op guest imports a single-player character (default:
create only); UAL2 clip pack purchase.

## 1. Clean house (now)

- [x] HOUSE-1 **Main is green.** The shore port is merged (17e627c1, 2026-12-21): values are tunables, one review, no blocker, off in the
  real game. First green CI run on main 2026-12-21 (50767405990). Open beside it: the shore's open bugs (BG-346, BG-349, BG-350, BG-354, BG-355).
- [~] HOUSE-2 **Unvalidated looks off in the game**: foam, wakes, terrain blending, the shore's sand look (built 2026-12-21). Rivers
  and lakes as simulated water stay on (`water.network.world`, owner 2026-12-21: it should replace the old water). frame-budget.md §3.
- [ ] HOUSE-3 **The owner's sittings**: far more than the cap of 8 wait (about 180 lines in the check files). First sitting: CB-24, IN-LOOT, PUI-SV3, PUI-SV4, TV-1, LV-1, SK-1,
  KM-1. The rest is retired, merged or queued by chain step (`specs/player-chain.md` §3).
- [~] 1.1 **Stability**: crash and door fixes built (owner: DR-4, AU-1, RG-1); one game walk past Balmora's doors. Left: BG-34 (physics
  worlds never freed), door prefetch has no count or memory budget (every door within 24 m loads its interior). Wiki `streaming.md`.
- [ ] 1.37 **Bug-fixing session** (owner 2026-11-27, yes again 2026-12-20): the open lines of `docs/bugs.md`, chain steps first.
- [~] 1.14 **Build churn**: hot crates split along their plans when an edit-test is slow. Parked rest: walkers S3b-d, exterior S4, crate
  graph 2-6. `research/build-speed-2026-12-13.md`, `superfargoth/docs/specs/crate-graph.md`.
- [~] 1.40 **Test scene kit**: a panel per scene (Insert) instead of keys and text; rows TK-1..TK-14.
  `superfargoth/docs/specs/test-scene-kit.md`.
- [~] 1.13 **Dev console**: left are the remaining `--off` parts, TGM/TAI/TFOW/TWF/COE, `set x to y`, click-to-pick (owner: CO-1).
  1.13b faster time-lapse built, awaiting the owner. `superfargoth/docs/specs/console.md`.
- [ ] HOUSE-4 **Select objects through the console** (owner 2026-12-22): BG-107 first (in the game a click selects nothing), then an outline of the
  object's shape in place of the box. `superfargoth/docs/specs/console.md`.
- [ ] HOUSE-5 **All tunables in one easy-to-edit place** (owner 2026-12-22), complete and with a check that keeps it so. Today
  `docs/tunables-index.md` is generated, read-only, and `tunables --md` prints nothing. `superfargoth/docs/specs/tunables.md`.
- [~] Crate update pass (unparked 2026-11-30): loop `wt/crates`, log `docs/ledger/build.md`.

## 2. Frame budget

Spec for all of it: `superfargoth/docs/specs/frame-budget.md` (targets §1, shares §2, gate §5, values audit §7, paying back §8).
**Optimisation comes before new features until V1** (owner 2026-12-23): targets above, walking and standing in Balmora at 1440p.
Last measured High: 15.38 ms median, 17.47 p99, one standing view, 2026-12-14.

- [x] FB-1 **Measure in the running game**: console `ab` and `sweep` built and used in the live game 2026-12-21. Wiki `feature-switches.md`.
- [~] FB-2 **Baselines** (2026-12-22, 1080p, ledger `perf.md`: Balmora standing and walk done; left: Seyda Neen, village, fight): Balmora standing and walk, Seyda Neen, High and Medium; a village and a fight for the game's own share
  (12 windows, ~13 min, needs the owner's go and a free GPU; §4).
- [~] FB-3 **Terrain blending** (1.6b; look passed 2026-12-15 and 12-21): measured in its scene 2026-12-21, GPU +0.23 ms Medium, +0.30 ms High,
  inside its line (0.4 / 0.85). Left: the same `ab` in Balmora, inside an FB-2 window, then on in the game.
- [ ] FB-4 **Medium at its own upscaler**, the passes added since November into the `sg.*` groups (§8 row 1).
- [ ] FB-5 **Values audit** (§7): most expensive pass first, against shipped engines, stepped live; the owner picks the cheapest value
  they cannot tell apart. Order: terrain, sky light, caustics, transmissive, sun visibility, clouds.
- [ ] FB-6 **The gate**: a feature is on by default only with a measured cost inside its line; per-preset bench files and
  `tools/feature-cost-census.mjs` (§5).
- [ ] FB-7 **Nightly check** on the owner's laptop, about ten minutes (§6; owner 2026-12-21: yes): script, scheduler entry, history.
- [~] 1.2 Bench gates at 16.7 ms (2026-12-21); left: the per-preset table (FB-6) and `flight`'s origin-shift spikes. `docs/ledger/perf.md`.
- [~] 1.22 **CPU frame plan** (owner, confirmed 2026-12-20): next F4b one static vertex layout at bake, F5 fewer command buffers, F6
  PostUpdate scans, F7 standing GPU (atmosphere LUT slicing, half-rate SSPR), F8 culling per view (the walk's largest main-thread cost, 2 ms
  over its line: BG-451). Full row; `docs/ledger/perf.md`.
- [~] 1.25 **CPU waste program**: switches CW-1..CW-17 built, on by default except the lamp cache; next CW-4 S3 (static lamp cache),
  CW-5 submit cost, CW-10. Full row; `docs/reviews/frame-waste-audit-2026-11-16.md`.
- [~] 1.28 **Live feature switches**: FS-L4, L6..L8 (lamps, rain, particles) built; next FS-L5, FS-C2 GPU ms per switch, FS-P preset coverage.
  `superfargoth/docs/specs/feature-switches.md`.
- [~] 1.5b **Shader precompilation**: next W4b3 (reveal waits only for the shown set), W4b2, W5 our own pipeline cache (BG-300), W6
  (owner: W0, RG-1). `superfargoth/docs/specs/pipeline-warmup.md`.
- [~] 1.9 **Streaming hitches**: left are image upload bursts (3-7.7 ms), ~3 ms per cell reveal, main mesh bursts (owner: ST-3, ST-5,
  SC-2). Wiki `streaming.md`, `docs/ledger/streaming.md`.
- [~] 1.20 **Texture streaming** (urgent, owner 2026-11-11): streamer built, off; TX-3 awaiting the owner, then on by default.
  Parallax at steep angles on Morrowind's models is accepted as a limit (owner 2026-12-20). Full row; `docs/ledger/textures.md`.
- [ ] 1.39 **meshoptimizer 1.3 re-bake** (owner 2026-12-20: yes): bump the cook and LOD step versions, re-bake, measure load and LOD
  distances, owner LOD look. Full row.
- [~] 1.24 **Upscaler for every GPU vendor** (owner 2026-12-20: important): FSR 3.1 built (U1 to U5), default unchanged, waits for UP-1.
  Spec: `superfargoth/docs/specs/upscaler.md`.
- [~] 1.23 **Lamp shadows by perceptual value** (owner 2026-11-16: "no brainer"): ceiling first, then budget by visible contribution,
  then cached static casters. Full row. (b), the day gate by sight, is built, off (SH-54, SH-55, cost open).

## 3. The game, by what a player lives through

Six milestones, one at a time, valid anywhere in the world, never a place. Proof of one: a scripted player plays it through in the real
game, without the console, and the frame rate is measured on that playthrough; the owner's look comes at the sitting. What breaks in a
playthrough goes before new features. State per step: [`specs/player-chain.md`](specs/player-chain.md).

- [ ] GAME-1 **Start here**: play milestones 1 and 2 through in one go, list what breaks in play order, fix that list first.

### 1. A life starts

The player can: make a character, wake up in the world, save, quit, come back to the same world.

- [~] CHAIN-1 **Character creation** (steps 2, 3; rules, quick start and the screen built 2026-12-22, seen from New Game; the body, arms, height and dialogue follow the choice; a start weapon by class; face and hair steps and a figure of the body merged 2026-12-23, to be seen in New Game): race, class, name, birthsign, appearance; the new game starts from the result. **Needs the
  owner's design first.** Stats side built (`specs/stats-adapter.md`).
- [~] 2.1e **Walk input** (step 4): built and run in the game 2026-12-22: Caps Lock, held by default, toggle in the keybinds screen; a light stick walks by itself.
  Left: a look in the running game (WALK-0 can be judged with it).
- [~] 2.5 **Saves** (step 20): exit save, thumbnails, place label, autosave policy, corrupt fallback; then one "leave, come back" pass with
  every saved part. Wiki `saves.md`, `superfargoth/docs/specs/save.md`.
  Merged 2026-12-22: save on quit, saves named by place, autosave options (SV-3 to SV-5 wait); damaged save fallback, thumbnails (off) and the
  headless "leave, come back" test (SV-6, SV-7 wait). Left: the owner's own "leave, come back" pass.
- [~] 2.2b **Options** (step 18): S3 display page, MF-5 Apply/Revert, S5 pages, more player rows. `superfargoth/docs/specs/menus.md` §7.
  MF-5 Apply/Revert and the S3 display page merged 2026-12-23 (OP-2 waits). Page order as records and the monitor choice merged 2026-12-23. Left: more player rows, frame cap, UI scale.
- [~] 2.2 **Menus and HUD** (step 1): OpenMW-exact classic look L3-L7, new-game video. Themes picked live (TH-1), HUD layouts with an edit mode (HL-1), text and interface size, the first-start setup screen: merged 2026-12-24, headless, awaiting owner. `superfargoth/docs/specs/menus.md`.

### 2. A job from start to finish

The player can: get a quest, find the way with journal and map, solve it, get paid.

- [~] 2.4 **Dialogue, journal, quests** (steps 7, 8): one more quest walked end to end, BG-130's locked option. Following a quest merged 2026-12-23, its HUD line off (DJ-17). Scripts answer a use, followers walk, people attack (batch 4).
  Scripts answer a use, scripted beds offer sleep, people speak first, scripts hide and show people and things (DQ-7, DQ-9), merged 2026-12-23.
  Left: names for doors, items, lights and activators without a script; quest notices are off (DJ-18).
  `docs/roadmaps/dialogue-quests.md`.
- [~] CHAIN-5 **Map screen** (step 17): `sf_map_bevy` into the game, bake, reveal, pins. Rows MAP2b, MAP3a-c, MAP5 in
  `docs/roadmaps/travel.md`; the look in `map-in-hand.md` is confirmed with the owner before the build.
  Merged 2026-12-22: tiles, arrow, places discovered and saved. Cover over unexplored land merged. Pins merged 2026-12-23 (MAP-P1 awaiting owner).
- [ ] CHAIN-5b **Map, then the journal, then books, in the hands** (owner 2026-12-23: a priority, journal and map as real objects; lane touch, for V1). In order: H2, the sheet in both hands in a small
  test level (built, `level-map-hold`, owner look first), MAP3b2, MAP3b3 (built, headless, off: `map.hand.enabled`, awaiting IN-MAP-page; `superfargoth/docs/specs/map-in-hand.md`), the journal as a book (built, headless, off: `journal.hand.enabled`, awaiting IN-JOURNAL-page), books and notes of the world (built, headless, off: `reading.hand.enabled`, awaiting IN-READ-page). The flat screens stay until then.
- [~] 2.1 **Controller, camera, looting** (steps 4, 14): IN-LOOT waits; ownership and theft prompts, container weight built 2026-12-23, look owed.
- [~] 2.3 **Text**: built; left: a script gets the answer of a box with buttons. `superfargoth/docs/specs/ui-text.md`.

### 3. Danger

The player can: win or lose a fight with sword, bow or spell; die, reload, try again.

- [~] 3.5 **Melee** (steps 9, 10): swing feel (CB-1r failed), guard loop, C2c backstep and knockdown, equip screen, moveset by weapon
  (CB-5, CB-5b, CB-7 wait). `docs/roadmaps/combat.md`.
- [~] CHAIN-2 **Cast a spell** (step 12): input, clips, next-spell key and HUD name built 2026-12-22 (A5b b); start spells by skill built (seen only with character creation, CHAIN-1); left: flying spells (C8a), window, visuals. **Needs the owner's brainstorm first** (open-ended, modders
  build their own). Rows A5b, C8d; `superfargoth/docs/specs/effects.md`, `combat-delivery.md`, `ui-adapter.md` U-P6, U-P8.
  Merged 2026-12-22: spells that fly at a target (C8a) and burst over their area (C8c), off behind `magic.bolt.enabled` until seen in the game (CB-25).
- [~] CHAIN-2b **GPU particles** on `bevy_hanabi` (owner 2026-12-06; un-parked 2026-12-22; goes to the first lane that is free): built, off (`fx.enabled`): spells, hits on bodies and walls, splashes, level `level-particles` (FX-1, awaiting owner). Left: the look, the cost, surface names in the collision bake.
  Merged 2026-12-22, off (`fx.enabled`): spells, and weapon hits on bodies. Left: hits on the world, splashes, test level, look and cost. Lane `claude/lane-particles`. Effects are text files a modder can add to. `docs/roadmaps/combat.md`, ARCHITECTURE.
- [~] CHAIN-3 **Shoot and throw** (step 11): projectiles, draw and aim, hit rules. Rows C8a, C8b in `docs/roadmaps/combat.md`. Aim style is the
  owner's call. Merged 2026-12-22 (F5 S1): the held weapon's type picks its moves; its own damage (`mw.combat.weapon_damage.enabled`) is on since 2026-12-23.
  Bows (C8b) merged 2026-12-23 behind `mw.combat.ranged.enabled`, off (CB-26). Crossbows, throwing (S1-S6) and archers of the world (C8e, CB-28) merged 2026-12-23, off. Arrows that stay in walls and ground merged 2026-12-24 (A5; in bodies, doors and crates built 2026-12-25, off). Left: sound, a draw clip, the look.
- [~] 3.5a **Death and reload** (step 13): built, CB-24 waits. `superfargoth/docs/specs/player-death.md`.

### 4. Getting stronger

The player can: loot, sell, buy gear, train, level up, and feel it in the next fight.

- [~] CHAIN-4 **Stats, skills and magic windows** (steps 9, 12, 15): `ui-adapter.md` U-P6, U-P7. Level-up built (LV-1).
  Merged 2026-12-22: the character window (pause menu, Character). The magic window (U-P6) merged. Left: a run in the game, magic items (A6).
  Merged with batch 9, off until the owner's look: spells as sentences of words (`magic.words.enabled`, CB-WORDS), soul trap and recharging (`magic.souls.enabled`): `superfargoth/docs/specs/magic.md`.
- [~] 2.2c **Inventory** (step 15): INV-3 waits; left: P1c prebaked pictures, BG-308 worn armour protects. Reading books and scrolls built 2026-12-22 (plain page; skill books teach since 2026-12-23; page sounds left).
  `superfargoth/docs/specs/inventory.md`. [p] later: a tired or hurt idle in the Character view (owner 2026-12-16).
- [p] **Magic and weapon interface** (owner 2026-12-26: a lane of its own, later, research first): a better way to pick spells and weapons than going through a list one by one, icons for spells, a cast bar, a spell maker that looks like a game (BG-648, BG-650); spell effects that differ and show on who is struck (BG-614, 615, 649).
- [ ] **No placeholder shapes left** (later, owner 2026-12-26 at the thunderstorm's ground fog, BG-673): "we'll have to do a wide research on all the placeholder shapes like that, everywhere in the code. it's outrageous to leave something like that": list every sphere, box, plain dot and stand-in that a player can meet in the game (test levels aside), each with its real replacement; starts with the storm's fog, the leg splashes (BG-659) and the drawn lock (BG-651).
- [ ] **Prettier snow** (later, owner 2026-12-26 at `level-foot-shapes`): "one more pass on the snow to make it prettier : better particles, better "lip" with normals, higher resolution of the snow mesh / terrain mesh next to the camera (we already have that actually), etc." Starts from what the fine ground near the camera does today; research and options first.
- [ ] **Wet clothes** (later, owner 2026-12-26 at `level-wade`): "we should have wetness for the character's clothes too": who wades, swims or stands in rain gets dark, shiny clothes up to the water's line, dries slowly and drips (superfargoth `docs/WISHLIST.md` "Characters carry their own wetness").
- [ ] **Full IK for every four-legged body** (later, owner 2026-12-26 at `level-wildlife`): "we'll need full IK for all the quadrupeds": feet on the ground on slopes and steps, spine and head follow, turning steps; wild animals, mounts and creatures alike.
- [ ] **Humanoit people as an optional download** (later, owner 2026-12-26: "click to install dependency in the launcher like the rest"; "for Morrowind, it would be the OG assets. if people want to upgrade to Humanoit, it's optional. Humanoit is better than google's"): the original bodies stay the default, Humanoit is the upgrade and the target instead of Google's GNM. Its data (MetaHuman, Epic's terms, about 83 MB) is never in our repo or files; terms shown first (`docs/specs/setup.md`). First: who may host the files; a reader for its format (its code is MIT); only slider values are shared, never the finished body.
- [~] 2.7 **Services and rules** (step 16): barter, training, travel built (owner: PUI-SV3, PUI-SV4, TV-1, HD-2). Repair and spell sellers merged 2026-12-23.
  Merged 2026-12-23, off: A6 (worn, cast on use, on strike), alchemy (AL-1), spellmaking, gear wear (WR-1),
  repair by the player (SR-1). Merchants sell their levelled lists. Left: owned chests and shelf wares (BG-504); travel's followers and save section. `superfargoth/docs/specs/services.md`, `crafting.md`.
- [~] 3.5b **Rest and wait**: built, IN-REST and IN-REST-2 wait; left: encounters (BG-332, BG-333). `superfargoth/docs/specs/rest.md`.

### 5. Your own way

The player can: do the same job by fighting, sneaking, stealing, talking or magic, and the world reacts.

- [~] 2.8 **Crime, stealth, locks** (step 14): LW11a part 3 built 2026-12-22 (pick or probe in hand, the roll); both run in the game 2026-12-22; LW11b sweet spot built, off (`lock.by_hand`) until the owner tried it; next a locks scene, LW8 prompt,
  LW11c mastery, LW11d options; witnesses, bounty and pursuit built 2026-12-22 (arrest, pay, jail and resist seen in the game; left: BG-376, BG-378; a theft's witness speaks since 2026-12-23); a witness walks to report, fences as records: merged 2026-12-23, off; then sneak eye. `docs/roadmaps/crime.md`, `crime-locks.md` "The pick seam".
- Also here: NPC reactions (3.10 in section 5), persuasion and dialogue gates (2.4), spells outside a fight (CHAIN-2).

### 6. One evening of play

The player can: two hours without a crash, a dead end or the console, 60 fps on High.

- [~] CHAIN-6 **Gamepad parity** (step 19): ready weapon, zoom, journal, scrolling and every stock screen work by pad, headless (KM-2 to KM-6 awaiting owner); left: cast, rest, the live check (BG-46).
- [~] 2.6 **Sound**: AU-3..5 wait; battle and death music (AU-7), script voices (AU-8) merged 2026-12-23, off; left: UI sounds, voice line of sight and barks, modern beds.
- [~] 3.4b **First person** (step 5): camera feel and arms; FP-1, FP-1b, FP-2 wait, FP-5 failed; a still eye of its own (`first-person-steady-eye.md`, FP-6 passed) with its slider (FP-7 waits), then legs and arms of the own body (BG-644).
  `superfargoth/docs/specs/first-person.md`.
- [~] 3.4c **Locomotion rebuild** (step 4; waits on clips): gait set A3 built (WALK-0, LOCO-2 wait); then starts, stops, pivots, turns.
  Full row; wiki `locomotion-and-action.md`.
- Also here: 1.1 stability, 1.37 bugs (section 1) and the frame budget (section 2).

## 4. The engine sample

Waits until milestone 4 of section 3 is done (2026-12-22); until then its builder helps the game. Its first slice, already begun, is finished.

- [~] SAMPLE-1 **A plain sample** (owner 2026-12-21): grey boxes, one free character, no setting, no art, runs without the Morrowind install.
  First the benchmark scene, later the starter project. It uses `superfargoth/` crates only: what it cannot do without `bevyrrowind/` is
  the list of what the engine lacks. No spec yet: one short spec first.
  Merged 2026-12-22: slices 1 to 3 (`cargo run -p sf_sample`, spec `sample.md`): level, character, camera, a lamp, a door; awaiting the owner's look. Items, a person to talk to and a creature to fight, dying and coming back, save and load, a job with a reward, main menu and pause merged 2026-12-23. Next: options and keys, the benchmark scene.

## 5. In the background: the whole of Morrowind

The whole game is a goal (owner 2026-12-21). Rule ports go on beside the chain when a session is free; never ahead of sections 1 to 3.

- [~] Quests and scripts that break, one by one: `docs/roadmaps/dialogue-quests.md`.
- [~] Magic effects E5 and on, levelled lists, factions, diseases: `superfargoth/docs/specs/effects.md`, `docs/wiki/engine/rpg-and-scripting.md`.
- [~] 3.10 **NPC AI**: next MA2 (packages and script AI become directives), MA4 (hello, fight, flee), AI8-AI13. `specs/ai.md`.
- [~] 3.9 **Navigation**: NV-1, NV-2 wait; next NV5 per class on demand, NV7b, NV9-NV12 (NV9a: walkers and fighters climb, drop and jump, merged 2026-12-23, off, look and cost open). `specs/nav.md`.
- [~] 1.17 **Game clock and calendar**: later, seasons that follow the months. `superfargoth/docs/specs/clock.md`.
- [p] Setup screen (owner 2026-10-26): Morrowind path, mods, bake queue. `specs/setup.md`.

## 6. Started, not next

Kept in one place so nothing is lost. Best-in-class stays the aim for all of it (owner); order is the only lever. A row moves up when the
owner picks it; new visible work here waits for the 8-check cap.

### Water and shore

**Picked by the owner 2026-12-22: finish this slice.** Order: water volumes, water hitting things, river to ocean
seam, shore last (owner). Swimming is built. MWSE-water-volumes is one of the references. New visible work still waits for the 8-check cap.

- [~] **Swash shore port**: on `fix/swash-port`; after the merge: broken arrivals, river inside the square (BG-346, BG-349, BG-350), BG-325 meek
  sea, following square, analytic tiers, cost. Test scenes only until finished. `superfargoth/docs/specs/shore-sim.md`.
- [~] **River to ocean seam**: J7 foam across rims, J8 panel left. `superfargoth/docs/specs/water-seams.md`.
- [~] **RayEngine foam and shore**: foam look failed (WA-42), stopped; the shore steps wait for the owner. Full row.
- [~] Water polish, underwater (U1-U4), water types (FL-1..FL-7): `superfargoth/docs/specs/water-underwater.md`, `water-bodies.md`.
- [~] **Water hitting things** WH-1..WH-4 (splashes, shore spray, wave sounds, wet rock; TIDAL 07 as method only, it has no licence). Full rows. WH-1 (wading) built, off, WA-48.
- [ ] **Water volumes** V1-V5: `superfargoth/docs/specs/water-volumes.md`; two owner decisions open.
- [~] 3.6 **Swimming and underwater**: SW-1..SW-13 built (dive, rise, breath, drowning, climbing out). Left: WA-18, the owner's look, which also
  shows whether the swim clips play (BG-27). `superfargoth/docs/specs/swimming.md`.
- [~] 3.7 **Buoyancy**: BY-1..9 built, WA-17 waits. `superfargoth/docs/specs/buoyancy.md`.
- [~] **Living water on the original map** (the Odai first) and generated rivers: `specs/water-adapter.md`,
  `superfargoth/docs/specs/water-river-flow.md`.

### Sky, weather, light

- [~] Weather polish: SW-5..SW-8, deep snow, WE-5, clouds CL-1..CL-7. Full row; `superfargoth/docs/specs/surface-weather.md`.
- [ ] WP **Island weather and drifting patches** WP1-WP3; valley fog, storm light (BG-288). `superfargoth/docs/specs/weather/patches.md`.
- [~] **Lightning**: left: fog lit on Medium, "Reduced flashes" option. [p] Shadows from flashes. [~] Extra weather presets.
- [~] **Heat haze** (owner 2026-12-16): start from `bevy-coven/bevy_elements`. Full row. HH-1, HH-2a, HH-2b built, off, HAZE-1.
- [~] 1.26 **Exposure and image look**: LOOK-1, EM-1, EX-1 wait; (3)-(5) wait for outdoor GI; look plan 4-6 parked by the owner
  2026-12-14. `superfargoth/docs/specs/exposure-tonemap.md`.
- [~] 1.27 **Light shafts**: FG-12, FG-13 wait, then the cost A/B. `superfargoth/docs/specs/aerial-shadow.md`.
- [~] 1.4, 1.38 **Shadows**: atlas v2 is the default; left: L4 delete v1, SH-13, SH-52 and the fix-pass checks. Wiki `shadows.md`.
- [~] 1.3 Temporal resolve: translucent motion vectors (RO-7). [~] 1.7 Night brightness: SK-2, NS-2..4.
- [~] 1.8 Far field: Ghostfence far copy (GF-1), FF-2, WE-5; ground relief off until its cost bench. [~] 1.12 Owner pass follow-ups.
- [~] GI probe volumes (verification pending, `superfargoth/docs/specs/gi.md`). [~] Albedo de-lighting at bake (TX-delight waits). [ ] Light
  rules L-E, L-F. Bloom and foliage light built (RO-14, RO-15 wait).

### Picked from the papers (owner 2026-12-26)

"Add to the todolist right now". What each is and its sources: `superfargoth/docs/research/papers-*-2026-12-26.md`. Not picked: rapids, sound behind walls, hands in a talk, camera and thin posts.

- [~] PA-1 **Mouths move with the voice**: built, off (`audio.mouth.enabled`), awaiting the look AU-12.
- [ ] PA-2 **Enemies who wait circle you**, take places and change sides (`superfargoth/docs/specs/ai-combat.md`, ring). Medium.
- [ ] PA-3 **Dark room and bright window both readable**: local exposure (`superfargoth/docs/specs/exposure-tonemap.md`). Medium.
- [~] PA-4 **Rain seen beside a lamp** (BG-612): in the fire and rain session.
- [ ] PA-5 **Storm sea**: foam that spreads and softens, rough short waves, spray off the crests; part of the storm plan. Medium.
- [ ] PA-6 **Legs follow the walking direction**: orientation warping is built, no character uses it. Small; look at BG-640 first.
- [~] PA-7 **Less glitter** on wet stone and metal: built, off (`render.specular_aa.enabled`), awaiting the look GLIT-1.
- [ ] PA-8 **New faces**: light through ears and hair, shade in the eyes; first one look at the faces scene. Small.
- [ ] PA-11 **Bounced light keeps up with a carried torch**, no leaks at walls (`superfargoth/docs/specs/gi.md`). Medium.
- [~] PA-13 **Cloth with a soft edge**: built, off (`cloth.sheen.enabled`), awaiting the look CLO-2. [~] PA-14 **Moonlight that feels like night**: built, off (`render.night_vision.enabled`), awaiting the look NV-1.
- [ ] PA-16 **People mind walls when they step aside**. Small.
- [ ] PA-17 **No lamp glow through walls in fog**. [ ] PA-18 **Wet ground mirrors wall and lamp**: cost measured before anyone decides. Both medium.

### Characters and the living world

- [~] 3.1 **Traversal**: vault hiccup, run and Ctrl slide (AL-11 waits). `superfargoth/docs/specs/action.md`.
- [~] 3.2, 3.2b, 3.2c **Delirium, the body-reaction system**: next D5-D13; knockout rule; BG-35. `specs/delirium-reactions.md`.
- [~] 3.3 **Physics follow-ups**: PH-11, PH-18 wait; slice 13. `specs/physics-fix-plan.md`.
- [ ] PH-20 **Simple proxy shapes for collision** (owner 2026-12-26: "later"): a static without a collision mesh of its own collides with every triangle
  of its model; loose items have hulls already. First measure what the full meshes cost in time and memory. Wiki `physics.md`.
- [~] 3.4 **Character checks**: CH-1, CH-3, SB-5, AL-9, PL-3 wait; player IK P-IK3, P-IK4, P-IK6 after 3.4c.
- [~] 3.8 **Clip factory**: no generation for now (owner: logic before more clips). `docs/roadmaps/anim.md`.
- [~] 3.11 **World interactivity**: IN0 core. `superfargoth/docs/specs/interaction.md`. **Priority (owner 2026-12-23): a weapon breaks a crate**
  (C14, built 2026-12-23, headless, awaiting IN-BREAK); lane touch, for V1. With it BG-139, BG-155, BG-156.
  IN49a and b, levers and links (IN34), ladders (IN43), furniture (IN6) and hurting throws (IN36, both off) merged 2026-12-23, scene `level-touch-lab`; levers, buttons and the bell move. Left: first records for real objects.
- [p] 3.11b **NPC life**: stopped by the owner 2026-12-09. `docs/roadmaps/life.md`.
- [ ] Skin shading: one research pass first. Full row. Particles on `bevy_hanabi`: CHAIN-2b, section 3.
- [~] **Groundcover**: blades accepted and on; the rest of its build plan in `superfargoth/docs/specs/groundcover.md`.

## 7. Parked

Parked by the owner until the chain is done (2026-12-21): co-op, ray tracing, ships. World generation is open again since 2026-12-22, beside
the game:

- [x] WG-T1 **Tree generation** (own repo `scrib-worldgen`, talks through files): species as text files, meshes with LODs and wind data; base
  Arbrume (`superfargoth/docs/research/flora-gen-sweep-a-2026-12-20.md`). Checked without eyes: valid meshes, triangle budgets per LOD, same
  seed same bytes, bake time. The looks go on the sitting list. **Stops** (owner 2026-12-22) once a broadleaf, a conifer and a palm bake from text files:
  done 2026-12-22 (scrib-worldgen ff4b5dd0, `docs/specs/trees.md`); the look FAILED 2026-12-23 ("terrible, low poly, wrong textures", far from SpeedTree): not in the game, not in V1; next is a comparison with real models (ledger worldgen). Later: more species, bushes, ferns.

- [~] WG-G1 **A whole generated world from text files** (`claude/lane-world`): one recipe and a seed give heights, climate, rocks and forests, no game
  data. **Stops** (owner 2026-12-22) after rocks and forests are placed and a level to walk in opens (reuse the `world:<folder>` scene cell). Later: rivers,
  roads, settlements. `superfargoth/docs/specs/worldgen.md`. Merged 2026-12-22: ground, rock, climate, rocks and plants in one command, two recipes. Left: the level.
- [~] BW-3 to BW-8 **Forests to the horizon** (`claude/lane-forest`): the far forest drawn in the landscape shader first, then impostors, near trees,
  shadows, streaming, one test level. **Stops** (owner 2026-12-22) after the shader forest in its test level and the flat tree images at middle
  distance, on the impostors of `sf_lod_bevy` with the BW-2b fill fixes. `docs/roadmaps/bigworld.md`. Off in the game until its look and cost pass.
  Merged 2026-12-22: BW-7, BW-8 and near trees as stand-ins (BW-5: no wind, no fade), scene `level-forest` (BW-far); BW-4 tree pictures at middle distance, off (`bigworld.impostor.enabled`). BW-3 open, not needed so far. The baked canopy proxy is parked.
- [p] WG-R1 **Our own trees and rocks in place of Morrowind's** (owner 2026-12-22): once the owner likes what the generators make. A text file in
  `bevyrrowind/` says which generated species or rock class stands for which of the game's models; the original models stay a player's choice.
- [p] The enlarged Morrowind map, and BW-9, BW-10 (the forest tiers in the game).
- [p] **Co-op** N1-N8 (`superfargoth/docs/specs/net.md`). Net-ready rules in CONTRIBUTING still hold.
- [p] **Ray tracing**, the Ultra tier: exterior, Solari sunset patch, `--rt` streamed view, DL-2, DL-4.
- [p] **Ships** on the open sea, storm sea included.

Parked earlier:

- [p] 1.16 **Static scene**: on by default (owner 2026-11-17), no more work on it. `docs/ledger/statics.md`.
- [p] 3.1b **Climbing and parkour**: clean room only; `superfargoth/docs/specs/parkour.md` PK0-PK5 after the first person look.
- [p] 3.4d Locomotion styles. [p] 3.12 ByroRedux ports (14 rows, `docs/reviews/byroredux-ports-plan-2026-11-30.md`).
- [p] Living world AI, rivalries first (AI13). [p] Crowd LOD by vertex animation textures. [~] Cloth: banners, flags, tents, sails built with wind and touch, off (CLO-1); in the game open, capes [p].
- [p] Seamless portals M9a, M9b, far-field M8. [p] Lua/Luau beyond L3, mods demo, `rule-hooks.md`.
- [p] Classic graphics preset and classic rules behind the seams (ARCHITECTURE §1b).

Dropped: 1.15 Godotwind borrow pass (owner 2026-12-20: the shore built that day is much better).

## Recent

One line per session in [`CHANGELOG.md`](CHANGELOG.md) (newest first); older history in `archive/`.
