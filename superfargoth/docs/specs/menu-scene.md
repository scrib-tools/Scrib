# Menu scene: the player's character in a small prepared place behind the main menu

Status: 2026-12-26, MS-1 being built. Part of [menus.md](menus.md) (phases, backdrop, the menu itself).
Research: [games](../research/main-menu-character-games-2026-12-26.md), [techniques](../research/main-menu-character-techniques-2026-12-26.md).
Uses: [test-levels.md](test-levels.md) (the level file), [pipeline-warmup.md](pipeline-warmup.md), [save.md](save.md).

## Owner

Page: `docs/reviews/sheet-main-menu-2026-12-26.html` (local, never committed: it shows Morrowind's textures). Answers of 2026-12-26, typed in
the coordinator's window ("for now"):

1. A fixed place: "fixed place but different time of day, weather etc. we'll cook one place for balmora, one for vivec, etc etc".
2. The character stands, with small everyday movements. 3. Seen from the front, the face in the light. 4. Hour and weather as the save left them.
5. No danger in the picture. 6. No save: a landscape from the game, nobody in it. 7. Who is shown: the one played last.
8. First the picture of the last save, then it comes to life. 9. From the running game: a black moment, then the same menu as after a start.

The point behind them (2026-12-26): "we can't wait for the main menu to load long, because it's just a transient space. so it must load really
really fast, hence the idea of simple scenes, not the whole world."

**Must not come back** (MM-1, rejected 2026-10-30): the paused game itself behind the menu, the same spot for everybody, no title, nobody in it.
"A menu over the live world is not a main menu: Morrowind shows a title image or video, not the game." So: a composed picture, the name large,
the character placed in it, a camera chosen for it.

Asked after the page, answered 2026-12-26: the first picture is "a still picture with a fade" (section 5); after Continue a "loading picture I
guess (with the "tips")" (section 6). On the shaders: "shouldn't we cook them when loading the game (and not when loading the save)?" Yes (section 7).

## Goal

- The menu is usable at once and never waits for its scene.
- The scene is a small level file and one record. Anybody adds one without code; the engine knows no place, town or game.
- Opening the menu also prepares what Continue needs, so that Continue gets faster than today.

## What the time goes into today

From the logs of four real starts (22 to 26 December, RTX 4060 laptop; `m2-454-game`, `duel-1`, `b4-old` in `target/night/`,
`target/play/oldsave-look.err.log`). Read, not measured for this spec.

| Part | Seconds | Seen by the player as |
|---|---|---|
| First log line to the window | 3.9, 5.1, 5.5, 5.7 (what runs before the first line is not logged) | nothing on the screen |
| Continue to play | 8.6, 10.1, 14.4, 9.4 | loading screen |
| of it: the save read and applied | 2.6, 3.8, 4.4, 2.5 | |
| of it: the shader catalog, from Continue on, beside the rest | 8.5, 10.1, 11.7, 8.5 | what the reveal waited for |

**The finding:** the catalog (about 350 pipelines) starts on entering `Loading` (`mw_exterior_bevy/src/catalog_warm.rs`, `OnEnter(AppPhase::Loading)`).
In the start of 26 December the player spent 2 min 19 s in the menu and nothing was prepared in that time. A cold driver cache held one
reveal for 34.6 s, 32.1 of them pipelines.

## Targets

| From | To | Target, warm | Source |
|---|---|---|---|
| Window | menu usable, first picture on screen | 0.5 s | `ui.main_menu.wait_s`, today's own limit |
| Menu usable | scene live | 2 s; after 5 s without it the picture stays | Guess. Under 10 s attention holds, about 1 s keeps the train of thought ([Nielsen](https://www.nngroup.com/articles/website-response-times/)); test levels need 1.0 to 1.9 s for their assets |
| Continue, menu open for 10 s before | play | 6 s, aim 3 s | today's numbers without the catalog: save 2.5 to 4.4 s, cells 3.65 s in one log |
| First log line | window | 1 s (slice MS-7) | the longest wait with nothing on the screen |

No platform rule with a number for start times was found. Cold shaders: the picture stays, the menu works, the scene comes when it is ready.

## Industry comparison

| Who | Does | Us |
|---|---|---|
| Half-Life 2 | [background maps](https://developer.valvesoftware.com/wiki/Menu_Background_Map) (search summary): small maps chosen by chapter, a still image until loaded | the same shape: small scene, chosen by the save, picture first |
| Kingdom Come 2 | live places [depending on where Henry is](https://gamerant.com/things-kingdom-come-deliverance-did-better-than-sequel/) (one reviewer) | plus the character |
| Character Select, Skyrim | [characters from saves in one lobby cell](https://github.com/mattski5543/skse_charselect) (GPL-3.0-or-later): starts a throwaway game, then repairs what it changed | the character's look is read, no game is started, nothing to repair |
| Meitou, Kenshi client | [reads only Continue's save, nearest of 40 authored views, else a default](https://github.com/VlcekM/MeitouClient/pull/2423) | the same choosing rule, by place names |
| Just Cause 3 | the hero rests in the last region and stands up into play (search summary) | not possible with a prepared place; the owner chose speed |
| Xbox guidance | [menus at 30 or 60 Hz, less when idle](https://learn.microsoft.com/en-us/xbox/sustainability/xbox-game-energy-efficiency-essentials); [motion behind menu text can be turned off](https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/117) | sections 4 and 7 |

## Reuse check

- **Level file** (`sf_level`): cameras, spawns, `placed` content records, land, water, lights, wind, cloth, hour, weather. It is the scene format.
  Not a second format. `level.` console commands and `level.save` edit one while standing in it (`sf_level_edit_bevy`).
- **The body without a world:** `mw_rpg_bevy/src/chargen_figure.rs`: a `Character::Recipe` with an `AnimPreview` (real time, no events).
- **Save:** Continue's own check, `VerifyRequest(Newest)`, already reads and decodes the save when the menu opens (`menu_saves.rs`);
  `sf_save::read_section` reads one part.
- **Shaders:** `Precache` tags, `CatalogWarmup`, `RevealGate` (`sf_world_bevy`).
- **First picture, fall-back:** `ui.backdrop` and its host `menu_backdrop.rs`.
- Bevy has states, not a front-end scene; no crate does this. A Bevy scene file (BSN) has not shipped.

## Design

### 1. The scene is data

```ron
define(kind: "ui.menu_scene", id: "balmora", value: (
  level: "menu/balmora",            // base/levels/menu/balmora.ron
  camera: "menu", stand: "hero",    // a camera and a spawn of that level
  for: ["town:balmora", "region:west_gash"],
  order: 10,
  idles: [(clip: "loco.stand.cycle"), (clip: "idle.fidget.3", every_s: (12.0, 30.0)), (clip: "life.shiver", weather: ["rain", "snow"])],
))
```

- `for` holds open words; the engine compares them and never reads a meaning into them. The word `new_player` is the scene without a save;
  one scene has `default: true`. Clip names above are examples: the slice takes those the bake has.
- The game gives a save's words from narrow to wide (`MenuPlace(Vec<String>)`). Morrowind: the town, then the region. Indoors and underground
  they are those of the way out. The first word that a scene names wins, then the lowest `order`; no match: the default; no scene at all: today's backdrop.
- One more needs: a level file and a record. A mod adds or patches either.
- **Limits** (`menu.scene.*`, Guess, declared with range): objects 300, lamps with shadows 4, no navmesh, no colliders, no AI, no scripts.
  A scene over a limit loads and warns.

### 2. Making one for a real town

`level.cut <name> <radius>` in the running game writes a level file from where one stands: the placed records within the radius, farther ones only
if they are large in the menu camera's view, the ground as a height file, the camera, a spawn in front of it. Then it is an ordinary level to edit.
It takes the still things only: no people, creatures or loose items.

Missing words in the format, added generic: `land.heights: "<file>"` (a height grid with its layer map; today land is made of shapes).
**To check first in MS-4:** that `placed` draws Morrowind's statics and not only lamps and furniture, and what a cut of Balmora weighs.

### 3. Phases

- `MenuStage { Off, Up }`, a state beside `AppPhase`. `Frontend` stays a phase without a world: no streaming, player, saves, scripts, clock.
- A computed state `SceneDrawn` = `WorldAlive`, or `Frontend` with `MenuStage::Up`. Only what draws moves to it: sky, weather look, terrain, water,
  surface, wind, cloth. What plays stays on `WorldAlive`. `sf_app_bevy` owns both.
- Order in `Frontend`: menu and first picture, then the save check, then the scene, then the catalog. Each starts when the one before no longer needs the disk.
- Leaving for `Loading`: the scene goes away completely before the world is built, never both. Test: entity and asset counts after
  menu, play, menu, play as after the first round (as F2's).
- *Main menu* from the running game (answer 9): black, today's teardown, then `Frontend` as after a start.

### 4. What is in the picture

- **Character:** head, hair, race, clothes and armour from the save, weapon put away. The menu's save answer carries them (`MenuHero`, filled by the game's own hook). A save
  that names a missing item shows the character without it.
- **Hour and weather** from the save's clock and weather, held still; clouds, rain, flames and cloth move. In the dark a soft light on the character,
  part of the level (`lights`), never brighter than the place allows by the scene's own value.
- **Pace:** at most `menu.max_fps` 60, and `menu.idle_fps` 30 after `menu.idle_after_s` 60 without input. There is no frame limit today.
- Nobody dangerous can appear: a scene has no people but the hero.

### 5. The first picture

The scene's own still picture from the same camera, taken once when the scene is cooked, for four hours and two kinds of sky, without the
character. The live scene fades in over it, the same place from the same spot, and the character comes with it. (Not taken: the save's own picture,
which shows the character's back somewhere else; the last picture the menu showed.)

### 6. After Continue

What still loads: the save applied, the cells around it, the shaders not yet done. Until then a loading picture of the game, as today, with a **tip**
on it. The tips are a content file: one more is one line, a mod adds its own. `LoadingModel` (`sf_ui_screens/src/loading.rs`) has a line for
it; whether a list of tips exists is not checked (MS-5).

### 7. Prepared while the menu stands

1. The scene's own shaders first (tag `menu_scene`); the scene waits for those only, never for the catalog.
2. The catalog starts with the first frame of the game, behind the intro and the menu, on half the compile threads
   (`stream.warmup.ahead_share`); `Loading` takes over what is left with all threads and does not start again. A pipeline is planned for a view, and
   a menu has no 3D camera: a small one with the game camera's settings stands in until the catalog is through. If a graphics setting changed
   meanwhile, the loading screen plans the catalog once more for the new view. Terrain and water need a live sample to be planned (`catalog builtin "terrain" not yet`): the scene gives one,
   a scene without water gets one off camera.
3. Not ahead in the first version: the save applied, cells loaded. Reason: a second world in memory beside the scene. Looked at again with MS-1's numbers.

Options: `ui.backdrop.mode` gets *Scene*; *Automatic* takes it once it is passed. Reduced motion: the still picture. `menu.scene.on` is **off in the
game** until the owner has passed the look and its cost.

## Slices

Each is one commit-sized piece with its test. None starts before the coordinator gives a build slot.

| | What | Done when |
|---|---|---|
| MS-1 | The catalog starts with the game, in the background; one log line with the times of the table above | headless: started before `Loading`, not again in it; the next real start shows Continue's new time. Useful without any scene |
| MS-1b | Our own translation of the shaders is kept on disk, so that a warm start does not repeat it (perf ledger 2026-12-15, BG-300: 42.7 s of translation against 5.2 s of driver work, summed over threads, one run) | measured again first; design in [pipeline-warmup.md](pipeline-warmup.md) (W5, W8) |
| MS-2 | `MenuStage`, `SceneDrawn`, the record, the host, the frame limit, on a synthetic level `menu-scene-lab` with a stand-in body | headless: the two rounds leave nothing behind; a broken scene falls back. **Owner's first look** (rough) |
| MS-3 | The choice by the save's words, hour, weather, the real character | headless with made-up saves: town, region, indoors, no match, missing item. Real install: each word of a real save resolves |
| MS-4 | `level.cut`, height file, Balmora | the cut file opens as a level. **Owner's look at Balmora** |
| MS-5 | First picture, and Continue's picture with a tip | headless: the order of pictures; nothing black in between |
| MS-6 | Scene for a new player, Vivec, Seyda Neen, then one per region; Load Game shows the save one rests on for 0.5 s | files only, apart from Load Game |
| MS-7 | The window before the data: it opens with the first picture while records load | the log line: window within 1 s. Own diagnosis first; touches the whole start |

Order: MS-1, MS-1b, MS-2, MS-3, MS-4, MS-5, MS-6. MS-7 can go at any time and is worth more to "really fast" than any part of the scene.

## Risks

- Drawing plugins that quietly expect a player or a streaming world: MS-2 finds them on the synthetic level, before any town.
- Compiling while the menu stands costs heat and may stutter: MS-1 looks at the menu's frame times in its log line.
- Some mix of place, hour and weather will look bad: the owner looks at three (day, dusk, rain), not at all.
- Shared files, to be claimed first: `sf_app_bevy`, `phase.rs`, `catalog_warm.rs`, `sf_level`.
