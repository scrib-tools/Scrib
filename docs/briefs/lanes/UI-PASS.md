# The interface pass: every screen, one by one (owner, 2026-12-25, 02:40). Before every other row, for all lanes
The owner, after playing: "Windows that frankly look like they've been put together hastily. A lot of the UI doesn't match Morrowind (and that's okay) but doesn't have a specific design either (and that's not). [...] Nothing homogeneous. [...] we should send a lot of agents to check all these UI items one by one and fix that."
This file wins over `COMMON.md`, `AFTER-V1.md` and your lane's file. It counts for **version 1**. Your unfinished row waits: push it, write its handoff, go on with it when your screen is in.

## What was found (pictures of the 23rd, code of batch 18)
- The game starts in the old look: theme `morrowind` and main menu `classic` are the defaults (`bevyrrowind/base/ui/options.ron`, `base/records/tunables.ron`). `classic` plays the original's small video at any size (`base/records/backdrops.ron`, `first_found`). The theme `quiet` and the main menu `modern` are built, off, and nobody has seen them.
- Windows float at chance sizes and places (the trade window at the lower right, the loot window lower middle), with their lists in three different layouts; long item names run over the next column; subtitles are in a second, white monospaced font.
- The white text at the upper left is the developers' line and key sheet: `bevyrrowind/crates/mw_devtools_bevy/src/live_ab.rs` `spawn_overlay`, `overlay`, shown in every dev build unless a test scene has a panel.

## The design is decided: "quiet" (owner, 2026-12-15, after Red Dead Redemption 2; `superfargoth/docs/specs/inventory.md`, `menus.md`)
Full screen, or an object in the world (books, maps); never small windows floating over the game. Near-black ground, thin lines, one accent for what is chosen, much empty room, few words; strength in motion and sound. Morrowind's own art (item icons, class and birth sign pictures, book pages, title) stays and is shown large and sharp, never enlarged small frames. It need not match the original.
**The old look stays as a choice in Options; quiet is the default from now on.**

## Branches
`claude/ui` = the pass, from `origin/ci/batch18` (250c1871c), kept by lane `menu`. You: `claude/ui-<your part>` from `claude/ui` (not there yet: from `origin/ci/batch18`, merge it in when it comes). A finished screen: merge `origin/claude/ui`, run its tests, push your head to `claude/ui` yourself (refused: fetch, merge, again; never force). `[skip ci]` always; only `menu` starts CI, by one pull request from `claude/ui` into `main`. Same signs as ever: `At work:`, `Free:`.
**Dates (Bangkok): the rules and shared parts by 05:30, your first screen in `claude/ui` by 09:00, everything by 13:30, only repairs until 16:00.** What is not finished stays out.

## Who has what (a file has one owner; ask nobody, change only yours)
| Lane | Part (branch `claude/ui-...`) | Files |
|---|---|---|
| menu | `kit`: the rules, the shared parts, the defaults, the main menu | `sf_ui_screens/src/widgets.rs`, `main_menu.rs`, both `theme.css`, `options.ron` defaults |
| solid | `pause`: Escape menu, leaving, death, save and load | `pause_menu.rs`, `saveload.rs` and their hosts |
| life | `options`: Options and key bindings | `options.rs`, `keybinds.rs`, the pages in `options.ron` |
| items | `loot`: crate and body, amount box, tooltip, bag and worn view in one style | `container.rs`, `inventory.rs`, `carry.rs`, `wear.rs` |
| screens | `talk`: the talk screen, persuasion apart from the topics, quick replies | `sf_ui_screens/src/dialogue.rs`, `mw_rpg_bevy/src/dialogue/persuasion.rs` |
| answers | `services`: barter, training, repair, spells, travel, each its own screen, apart from the topics | `trade.rs`, `service_list.rs` and their hosts |
| touch | `books`: books, notes, letters, the journal; its side panel goes | `reader.rs`, `journal.rs` |
| gaps | `creation`: character creation with the game's own pictures (race, class, birth sign) | `chargen_screen.rs`, `chargen_windows.rs` |
| people | `person`: character sheet, level up, rest and wait | their screens in `sf_ui_screens` and hosts |
| climb | `magic`: magic, map, alchemy, repair by hand, lockpicking | `compose_screen.rs`, `map_screen.rs`, `craft_screen.rs` and hosts |
| tools | `hud`: HUD, prompts, notices, message boxes, subtitles, loading screen; **the developers' text at the upper left off in play, F1 brings it, in dev builds too** | `hud.rs`, `notify.rs`, `loading.rs`, `live_ab.rs` |
| playtest | `pictures`: see below | `sf_ui_screens/src/demo*` |
| combat | not a screen: "Hits one can feel", below | `sf_combat*` |

## Each screen, in this order
1. **Look at it as a player.** Every state: empty, one thing, fifty, long names, hover, chosen, disabled, by mouse, by keys, by pad, 1280x720 and 2560x1440, text at 75 and 150 %. Write what is wrong into `docs/briefs/ui/<part>.md` on your branch, one line each.
2. **Look how two or three good games do this very screen** (sources opened in this run; Red Dead Redemption 2, The Witcher 3, Skyrim with SkyUI, Baldur's Gate 3, Kingdom Come 2). One line each: what you take.
3. **Ask of every item: does it belong here?** What has a key or a screen of its own does not stand in another menu. Fewer things, clear groups.
4. **Fix it with the shared parts only.** No colour, size, gap or font of your own: a missing part is asked of `menu` by a line in your file, and built in your screen until it comes. Look values are theme tokens, words are Fluent, lists of entries are records, screens stay in the engine.
5. Nothing changes its size or place on hover. No text over text, none cut without its full words nearby. Mouse, keys and pad do the same things. The clip test (`tests_sizes.rs`) passes with nothing new in `KNOWN`; `tests_idle.rs` too.
6. The words: short, plain, as a person writes; no sentence that repeats the button.

What the owner named, each to be closed by its lane with one line in the handoff: too many items in the Escape menu (`solid`: only what one does with a paused game, the rest has keys or its screen; "I am stuck" and the HUD layout go into Options); the books' side panel (`touch`); the blurred video behind the main menu (`menu`); items that change on hover and are hard to read in a crate or on a body (`items`); no art in character creation (`gaps`); Options as a whole (`life`: what a player looks for first, developer's rows out of sight, no "Mute" row under every slider); the white text (`tools`); barter, training and persuasion mixed with the topics (`screens`, `answers`). These are examples: find the others like them.

**For `solid`, after the Escape menu (03:40): BG-563.** Found in the game with batch 18: a tutorial box of the game one has left stands over the main menu when a load ends there, and takes every click until "Ok". `tear_down` clears the boxes (`mw_exterior_bevy/src/teardown.rs:89`), so this one is opened after it; who opens it is not looked into (suspect `mw_rpg_bevy/src/dialogue.rs:2023`). Leaving a game leaves nothing of it on the screen: test with a box asked for in the same frame as the leaving and in the one after.

**Seen in the real game (25th, 04:15; `main`, theme `quiet`, menu `modern`, 2560x1440): every screen opened once, no crash, no log error.** Close yours, a line each in your handoff; already gone in your new screen: say so.
- `people`: rest and wait: "1 hour" stands alone, nothing shows that it can be changed, or how.
- `items`: worn view: the line of keys says "Enter Take off" and "X Take off". An empty chest: a blank left side with no word that it is empty, "Steal all" still offered; the tooltip of the first thing covers the next two icons.
- `screens`: the last topic is cut in half by the Goodbye button (Marayn Dren, Guild of Mages).
- `answers`: training: "Destruction 45 -> 46" breaks inside the arrow beside the refusal, each row says the skill twice. Spells for sale: one that cannot be cast now ("cannot be cast yet", 224 gold) can seemingly still be bought (not tried): say it before the buying and do not take the gold.
- `tools`: idle remarks of people nearby ("Sniff.") stand as subtitles under an open talk, training and the pause menu. HUD layout: "Replies" and "Boss health" lie on each other in the default arrangement.
- `solid`: the rows of the pause menu stay readable above and below the quit question.
- `climb`: repair by hand with nothing damaged says "You have nothing left that needs repair", as if something had been repaired. The race power Ancestor Guardian says "This does nothing yet" to a new character: a power without effect says so in one quiet place, not as its description.
- Second round, 04:33. `answers`: travel names each place twice ("Ald-ruhn, Guild of Mages" / "Ald-ruhn, Guild of Mages, 0 h") and says "0 h"; "Nothing on offer." is in the tree among four offers; repair and travel are still small windows over the person.
- `people`: "You are ready to advance. Level up from the menu." stays under the level-up screen itself.
- `solid`: death: the save's place, day and time stand below "Main menu", far from "Load the most recent save", which they belong to.
- `tools`: the idle remark also stands over the death screen, the greeting under repair: no subtitle of a bystander over any full screen.
- **Third round, the first one with `claude/ui` itself (60d4a2588, 05:25, real art, 2560x1440): every screen opens and closes, no log error.** `answers`: nothing; the barter it opened was the old one, yours came into `claude/ui` after that build (the coordination named it as a fault for a while: wrong, ignore it). The same holds for `life` and `people` (Options, rest and wait): the next build shows them.
- `screens`: the picture strip between the columns of the talk shows the player's back, not the person talked to.
- `climb`: map: "Mouse Right Pin" stands above the line of keys, over the map, in another style; the place's name cannot be read over the drawn map.
- `menu`: key caps are filled white in the bag and the crate, outlined on all other screens: one kind only (`items` drops its own; there Esc stands in the middle of the line instead of beside Enter).
- `tools`: a spoken line or notice still stays on top of repair, level up and death; while a journey loads only the HUD is there, no loading words.
- `climb`: the four red size tests of spellmaking are repaired in `claude/ui` (2014a1c5f, 09:18): nothing left to do there, thank you. The full check of fd8925491 with it runs since 09:22.
- **Third full check of `claude/ui` (#42 at 9c630c435, 07:37): every test and lint green.** Only the policy part is red, one cause: the content census, `menu`'s line below. Keep it so: your part's tests by name before each push into `claude/ui`. The next full check starts about 08:30.
- `menu`, blocks the merge: the policy part of #42's check (07:05) is red in the content census: `sf_ui_screens/src/feel.rs:20-23` names four records in Rust (`screen.move`, `screen.choose`, `screen.back`, `screen.refuse`). As the census says: a field on the record that names its moment, or, if these are the engine's own words for four moments and a file may answer each, `// content: code (<reason>)`. `node tools/content-census.mjs --check` before the push, every lane.
- Switches that are on now and have no measured cost (a warning, not red): `combat.flinch.enabled`, `combat.lean.enabled`, `combat.hud.taken.enabled`, `fx.enabled`, `fx.hits.enabled`, `ui.legend.enabled`, `camera.talk.on`: the relay measures them on trial build 3 or 4. `combat`: `combat.sound.enabled`, `combat.sound.swing.enabled`: `// cost: none (<reason>)` only if it is true.
- `menu`: the pull request is there (#42, thank you). `READY` as the first word of its text only when the coordination says so, about 13:30. Yours still: the hard edge in the main menu's ground, one kind of key caps on every screen.
- **07:00: all 13 lanes at work, every part in `claude/ui`.** Trial build 3 is made from 94332a107 (06:49), the next one about 10:30: what is to be seen in it is in `claude/ui`, compiled and tested, by 10:15.
- `touch`, after your books (BG-569): the scene `level-first-person` (`bevyrrowind/base/scenes.ron`) opens as a flying view, so it cannot show the first person until F11 is pressed. It opens with the player's body on the ground, in first person, by the scene's or level's own data: look how the scenes that already start with a body say it. If the format has no word for it, a general one with a test. `level-sun-turn` may stay a flying view: its shadows are looked at from far off. In `claude/ui` by 13:00.
- **Fourth round, trial 9dcbe184e (06:05, real art, 2560x1440): Options (all five pages), key bindings, menu, talk, level up open and close, no log error.** `answers`: barter: a row marked "not traded" is taller than the others, its name hangs lower than its icon and the words at the right (Arrille's first three rows and the last). `life`: the game still had the old small key bindings window; your full screen one stands on `claude/ui-options` only: bring it into `claude/ui` as soon as its tests are green (before: last row cut by the frame, heads not over their columns). `people`: nothing, your new level up came after that build. `menu`: main menu: a hard vertical edge in the dark ground, left of the middle. `screens`: the player's back also on the persuasion page.
- `combat`, the same round: sparks on metal are seen as the blow lands. The dust on a plain wall is in none of three pictures 0.55 to 0.75 s after the click, though its emitter starts and its sound plays: too faint, too short, or hidden by the body; find out which. (The wood post is fine: sound and burst on every blow that touches it.)
- **Fifth round, trial build 3 (92fa837c9, some parts on 94332a107; 07:10, real art, 2560x1440): all screens open and close; one crash (Magic, two `TextLayout`), already gone with f27775535.** Bag, worn view, journal, books, chest, barter, services, rest, saves, Escape menu, death: nothing to name.
  - **`menu`, the first thing the owner sees, so before everything but the red policy line: the main menu has neither a title nor a picture in the real game**, only a near-black gradient with a hard vertical edge left of the middle. Every row of `backdrops.ron` wants 1280 px (video) or 1920 px (picture); a plain install has neither, so "Automatic" shows nothing, and that is right: nothing small is enlarged. So the menu must be finished without a picture: the game's name, large and sharp, from the content's own data (not written in Rust), and a ground the theme draws, without an edge, that looks meant. A sharp picture or video from a mod still goes behind it. Test: a data folder without any backdrop shows name and entries. In `claude/ui` by 10:15.
  - `screens`: nothing to do for `playtest quests/m2` (named here for ten minutes): the answer "1. Sign me up" is drawn and chosen, only the test player's row matcher (`sf_playtest/src/screen.rs:54`) forgives the number or the capitals, not both. The relay repairs it on `night/batch18`; do not touch that file.
  - `gaps`: creation, Class: the chosen class (Spellsword) is cut in half at the lower edge of its list: the chosen row is scrolled into view whole.
  - `life`: Options, Graphics: the last visible row ("Ground relief") is cut in half, also with the scroll mark: a list ends at a whole row.
  - `climb`: the box "Mouse Right / Pin" lies over the line of keys, its cap dark on dark (yours on `claude/ui-magic` may have it already: then bring it in). Alchemy with nothing chosen says "Brew 1 of 0": say what to choose, no numbers.
  - `people`: "You are ready to advance. Level up from the menu." still stands under the open level up (your cf344fea1 is not in `claude/ui` yet). The picture there is right.
  - `solid`: the quit question's text touches the edge of its box; the scripts' question box has room around it: use the same box.
- **Fifth round, trial 5dba9ef0a (25th 10:13, real art, 2560x1440): every screen the script knows opens and closes, no log error (recharging not opened).** Two sightings from one picture each; look in the code first, a few lines or none, features go on:
  - `screens`: talk to somebody who sits and cannot turn (Arrille), from behind: the picture strip shows the back of the head. If the talk camera only takes the player's side, it goes to where the face is seen.
  - `gaps`: creation, Race: no figure in the middle about a second after opening; Face, Class and Review have one. Late or missing?
- Switched off on purpose, change nothing: `alchemy.enabled`, `self_repair.enabled`, `magic.bolt.enabled` wait for the owner's look.

**Pictures for every lane, ready now:** `claude/ui-pictures` has the command (`docs/briefs/ui/pictures.md` there): your screen in ten states in about 5 seconds, with a list of cut and overlapping texts. Use it before you call a screen finished.

## `menu`: the rules first, by 05:30
`superfargoth/docs/specs/ui-style.md`, two pages at most: the grid of a full screen (title, body, line of keys), three text sizes, gaps, the row of a list, the cell of an item, the tooltip and its place, buttons, tabs, bars, focus, disabled, motion in and out, sound. Each rule = a token or a shared part in `widgets.rs`, with a page of the demo that shows them all. Then flip the defaults: theme `quiet`, main menu `modern`, no enlarged small video. Give each part its own sheet file if the theme can load several, so that thirteen lanes do not edit one; if not, one marked section each.

## `playtest`: pictures of everything
The cloud can draw the interface without a graphics card (Mesa llvmpipe). One command that opens every screen of the demo table with made-up content and writes a picture of each state named in 1; a page `docs/reviews/ui-pictures-2026-12-25.html` with before and after, one row per screen, self-contained, under 8 MB. First version (all "before") by 06:00, new after each merge into `claude/ui`, last by 13:30. The other lanes use the command. Morrowind's own art is not in the cloud and is never committed: made-up pictures stand in for it.
From a picture an agent may state faults one can point at (cut, overlapping, another font, off the grid, missing). Whether it is beautiful, only the owner says.

## `combat`: hits one can feel
The owner: "the cave fight felt very hard without changing my stats. It also lacks feedback: we don't have a lot of info to know when we actually hit (FX, sound?)". Branch `claude/ui-hits` from `origin/ci/batch18`, into `claude/ui` like the others, READY 13:30. Your shot host waits.
1. Find out what plays today when a blow lands, is guarded, or misses: sound, stop, shake, particles, the struck body, the foe's bar; in both views, and whether each really reaches the game (`HitMaterial`, `sf.combat.hit_feel`; ledger `combat-feel.md`). A table: built, on, heard or seen by whom.
2. Then all of it for every hit: a clear sound by what is struck and with what, apart from guarded and missed; a burst by material (blood, sparks, wood, dust) at the point struck, through `sf_fx`, a record per material; the struck one flinches (`combat.flinch.enabled` on by default now); the foe's health bar moves and shows what was taken. One live switch for each, on in this branch, because the owner asked for it.
3. The first fights of a new character (40 health): why six deaths in two and a half minutes? `combat.lean.enabled` on by default in this branch. Then by data only (what the foes of the first cave do per hit, how often, how many at once; the difficulty steps in Options): the aim is that a careful player wins most first tries and a careless one dies. Say which numbers changed, from what to what; the test player's wins before and after.
