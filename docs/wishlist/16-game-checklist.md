# 16 Game-level checklist: what a 2026 AAA open world has, as a player sees it

Date 2026-11-27. Short names: CD Crimson Desert, CP Cyberpunk 2077 2.x, GTA6, RDR2, ER Elden Ring, KCD2, TotK.
`01`-`15` = the area file that covers a line; **new** = no area file covers it. **Ev:** A = status carried from the
named area file (evidence there, not re-checked here), V = code or spec search this pass, D = docs only. A status is
what a player gets: rules with no way to reach them in play are at most `partial`.

## Top of the art

All sources below were read as search summaries only (**U**).

- **Crimson Desert** (out 2026-03-19): a camp you rebuild, companions sent on timed jobs, fishing, cooking, alchemy,
  mining, hunting, ranching, horse racing, pit fights, arm wrestling, a tavern card game, archery contests, bounties,
  jail, regional reputation, a bank and gold market, home decoration
  ([feature overview](https://allthings.how/crimson-desert-reveals-massive-feature-set-base-building-crime-system-and-more/),
  [life activities](https://gamerant.com/crimson-desert-fishing-ranch-farm-animals-camp-upgrade-cozy-gameplay/),
  [Wikipedia](https://en.wikipedia.org/wiki/Crimson_Desert)).
- **GTA VI:** review coverage says it launched 2026-11-19 (earlier area files cite pre-launch material). Two
  protagonists, witnesses who report details, an in-world social app
  ([Wikipedia](https://en.wikipedia.org/wiki/Grand_Theft_Auto_VI)); scuba, base jumping, billiards, gyms, mini golf,
  jet skis, street and off-road racing, zoos
  ([activity list](https://www.svg.com/2272709/gta-6-side-activities-confirmed-rockstar/)); character switching
  ([reveal coverage](https://www.g2a.com/news/gta-6-news/gta-vi-gameplay-reveal/)).
- **Cyberpunk 2077:** 2.0 rebuilt police chases and progression
  ([patch breakdown](https://pcgamer.com/cyberpunk-2077-2-0-patch-breakdown)); 2.1 added a rideable metro, radio on
  foot, repeatable races, partner hangouts
  ([2.1 notes](https://www.dexerto.com/cyberpunk-2077/cyberpunk-2077-update-2-1-patch-notes-metro-system-new-vehicles-radioport-more-2413780/));
  2.3 AutoDrive, vehicles, photo mode updates ([CDPR](https://www.cyberpunk.net/en/news/51674/update-2-3-patch-notes)).
- **RDR2:** an upgradable camp, hunting and fishing that feed food, crafting and income, poker, five finger fillet,
  honour and bounties ([features](https://www.shacknews.com/article/107643/10-features-and-details-confirmed-for-red-dead-redemption-2),
  [hunting](https://www.gamespot.com/articles/red-dead-redemption-2-details-hunting/1100-6461987/)).
- **KCD2:** hands-on alchemy and forging, reputation per settlement and class, whetting, dice, washing, limited saves,
  a Hardcore mode ([activities](https://www.pcgamer.com/games/rpg/8-kingdom-come-deliverance-2-tips-that-will-help-you-become-bohemias-next-top-knight),
  [forging](https://www.videogamer.com/guides/kingdom-come-deliverance-2-blacksmithing-guide),
  [Hardcore](https://www.gamespress.com/Warhorse-Studios-Unleashes-Hardcore-Mode-into-Kingdom-Come-Deliverance)).
- **Elden Ring:** messages, bloodstains and summon signs shared between players
  ([Bandai Namco](https://en.bandainamcoent.eu/elden-ring/news/elden-ring-introduction-the-multiplayer-system));
  New Game Plus, spirit summons, a summoned mount ([wiki](https://eldenring.wiki.gg/wiki/New_Game_Plus)).
- **TotK:** Ultrahand, Fuse, Ascend, Recall: building and rewriting the world as the core verb
  ([Nintendo](https://nintendo.com/whatsnew/get-to-know-links-four-new-abilities-in-the-legend-of-zelda-tears-of-the-kingdom)).

## Feature table

| Feature (player view) | Best in class | Status | Area, where | Ev | Gap | Size | Depends |
|---|---|---|---|---|---|---|---|
| **Starting** | | | | | | | |
| Title menu, intro, new game, save and load | all | built | 13, 15 | A | save UX is partial (15) | S | |
| Create your character | CP | missing | 10, 13 | A | only class/birthsign data | L | stats, UI |
| Tutorials, hints, in-game help | all | missing | 13 | A | | M | UI |
| Difficulty and assists | TLOU2, KCD2 | partial | 08, 13 | A | no menu | M | |
| Subtitles and captions | GTA6 | specced | 11, 13 | A | voiced lines unreadable | S | |
| Languages | all | partial | 13 | A | | M | string IDs |
| **World** | | | | | | | |
| Streamed open world with far views | RDR2, CD | built | 03 | A | 120 fps target not closed (01) | | |
| Walk into buildings without loading | GTA6, KCD2 | specced | 03, 04 | A | doors fade | L | streaming |
| Day, night, sky, clouds, fog | RDR2 | built | 02 | A | | | |
| Changing weather, wet ground, snow tracks | RDR2 | built | 02 | A | wet clothes specced | | |
| Seasons | KCD2, AC | missing | 02 | A | | XL | vegetation |
| Seas, lakes, rivers | SoT, CD | built | 02 | A | shore partial, waterfalls specced | M | |
| Dense grass and forests | RDR2, HFW | partial | 03 | A | | L | |
| Rich light: bounce, reflections, ray tracing | CP | partial | 01 | A | | L | |
| Convincing faces, skin, hair | GTA6, HFW | missing | 01, 05, 10 | A | the most visible character gap | XL | head packs |
| Worn gear shows on you, cloth moves | CD | partial | 05, 10 | A | player's look ignores equipment | M | |
| Blood, dirt, wounds, scorch marks | RDR2, KCD2 | missing | 01, 10 | A | no decals | M | decals |
| Vast new lands beyond the original | CD | partial | 03 | A | generated world not playable | XL | |
| **Moving** | | | | | | | |
| Walk, run, sneak, jump with good feel | ER | built | 08 | A | weight and pivots partial (05) | M | clips |
| Mantle, vault, ladders | AC | partial | 08 | A | ladders, ledge hang specced | M | |
| Climb anything, glide, grapple | TotK, CD | missing | 08 | A | | L | stamina |
| Swim and dive | TotK, GTA6 | partial | 06, 08 | A | diving: ROADMAP 3.6 (06 says missing, 08 specced) | L | 3.7 |
| Falling hurts | all | specced | 08 | A | falls are free | S | rules |
| Ride a mount | RDR2, ER | specced | 06, 08 | A | | L | |
| Drive, sail, fly | GTA6, CD | missing | 06, 04 | A | route rides only specced | XL | vehicles spec |
| Travel services, fast travel | all | partial | 04, 09, 13 | A | map travel specced | M | map |
| World map, pins, quest guidance | ER, CP | specced | 11, 13 | A | players get lost | M | quests |
| **Fighting, sneaking** | | | | | | | |
| Dodge, strike, lock on | ER | built | 08 | A | clips partial | | |
| Enemies and creatures that fight back | all | specced | 07, 08 | A | nothing placed fights | L | C17 |
| Parries, finishers, many movesets | ER | specced | 08 | A | | L | clips |
| Bosses with phases | ER | specced | 08; `combat-npc.md` C6f | V | no encounter or arena design | L | fighters |
| Bows and magic in battle | ER, KCD2 | specced | 08, 09 | A | casting partial | L | |
| Impact feedback: blood, sparks, rumble | all | missing | 08 | A | | M | decals, VFX |
| Dying: death screen, reload, respawn | all | missing | **new**; only a sparring refill, `mw_player_bevy/src/dummy.rs:20` | V | death has no flow | S | saves |
| Stealth: hide, be spotted, take down | AC, Hitman | partial | 08 | A | detection built; takedowns and HUD specced | M | fighters |
| **People, law** | | | | | | | |
| Townsfolk with daily lives | KCD2 | specced | 04, 07 | A | | L | clock, nav |
| Crowds and traffic | GTA6, CP | missing | 04 | A | traffic may not fit Morrowind; framework still needs it | XL | |
| People notice and react to you | RDR2 | partial | 07 | A | see, not act | L | |
| Chatter and social life among NPCs | RDR2 | partial | 07, 11 | A | | M | |
| Crime, witnesses, bounty, jail | RDR2, KCD2 | specced | 07, 09 | A | | L | fighters |
| Police pursuit with response units | GTA6, CP | missing | 07 | A | | L | crime |
| Reputation and memory | KCD2 | specced | 07 | A | disposition partial | M | |
| Companions | CD, TLOU2 | specced | 07 | A | | L | combat AI |
| Romance, friendship, hangouts | CP | missing | **new** | V | no spec or code | L | companions |
| Wildlife and ecosystems | RDR2 | missing | 07 | A | creatures only wander | L | fighters |
| **Doing things** | | | | | | | |
| Take, carry, loot, break | RDR2 | built | 09 | A | carry partial | | |
| Fire, water, electricity interact | TotK | partial | 09 | A | no flames seen | L | VFX |
| Build contraptions | TotK | missing | 09 | A | | XL | joints |
| Alchemy, smithing, cooking | KCD2 | specced | 09 | A | only drinking potions works; alchemy specced, smithing and cooking missing | L | |
| Hunting, fishing, gathering, farming | RDR2, CD | missing | 09 | A | | L | wildlife |
| Minigames: cards, dice, wrestling, racing | CD, GTA6 | missing | **new**; only theft minigames specced (`crime-locks.md` LW11, `crime.md` pickpocket) | V | no minigame framework | M each | UI, AI |
| Repeatable activities: arenas, races, bounty boards | CP, GTA6 | missing | **new** | V | no activity system | L | quests |
| Random encounters and world events | RDR2 | specced | **new**; road encounters only (TV7) | V | no open-world event director | L | quests, AI |
| Camp or base; companions on jobs | CD, RDR2 | missing | 09 (housing); jobs **new** | A, D | no spec found | L | companions |
| Own and decorate a home | CD, CP | missing | 09 | A | | M | |
| Shops and an economy | KCD2 | partial | 09 | A | no markets, bank, regional prices | M | |
| **Growing** | | | | | | | |
| Skills improve by use | Skyrim, KCD2 | partial | **new**; rules in `mw_stats/src/progression.rs`; uses sent only by haggling and persuasion (trainers also raise) | V | fighting, running, casting teach nothing | S | combat hooks |
| Level up and choose | all | missing | 13; `StatOp::LevelUp` sent only by tests | V | no offer, no screen | M | wait/rest |
| Perks or skill trees (modern progression) | CP, ER | missing | **new**; a non-goal of `stats.md`'s first cuts | V | progression is "modern first" (CONTRIBUTING) with no design | L | stats |
| Find and upgrade gear | ER | partial | 09 | A | loot built, upgrades missing | M | |
| Wait, rest, hunger | KCD2 | partial | 09, 13 | V | rest applied by services; no screen | S | |
| **Story** | | | | | | | |
| Conversations and journal | all | built | 11 | A | | | |
| Quest objectives and tracking | CP | specced | 11 | A | | M | |
| Finish the main story | all | partial | 11 | A | scripts cannot move the world | L | DQ-6.. |
| Cinematic talks and cutscenes | CP, GTA6 | missing | 11 | A | talks specced, cutscenes missing | XL | anim, faces |
| Acted voices and lip sync | CP | partial | 05, 11 | A | | L | faces |
| Phone, letters, social feed | GTA6, CP | missing | 11 | A | in-world form is per game | M | |
| Play as more than one hero | GTA6 | missing | **new** | V | no spec or code | L | saves |
| Choices change the world | KCD2, CP | partial | 11 | A | | L | events |
| **Sound** | | | | | | | |
| Weather and world ambience | RDR2 | partial | 12 | A | no wildlife or crowd bed | M | |
| Sound that bends round walls, echoes | CP | missing | 12 | A | | L | acoustics bake |
| Music that follows the action | KCD2 | missing | 12 | A | shuffle partial | M | combat state |
| Radio, bards, instruments | GTA6 | missing | 12 | A | | M | |
| **Playing it** | | | | | | | |
| HUD, inventory and menus | all | partial | 13 | A | stats, magic screens missing | L | |
| Full gamepad play | all | partial | 08, 13 | A | | M | |
| PC settings, HDR, upscalers | Nixxes ports | partial | 01, 13 | A | DLSS only, no HDR | M | |
| Photo mode | CP, GTA6 | missing | 13 | A | | S | camera, UI |
| Mods that just work | Creation Engine | partial | 14 | A | loader built; manager and docs not | L | |
| Steam Deck, consoles, Mac | CD | partial | 15 | A | Windows only is verified | XL | |
| Never loses your progress to a crash | all | missing | 15 | A | no crash handler or device-lost recovery | M | |
| **Together, afterwards** | | | | | | | |
| Co-op with friends | ER | specced | 15 | A | | XL | net |
| Messages and ghosts from other players | ER | missing | **new** | V | needs an online service; planned co-op is host-authoritative only | L | net |
| Achievements | all | missing | 15 | A | | S | Steam |
| New Game Plus, endgame | ER | missing | **new** | V | | M | quests, saves |
| Discovery rewards and collectibles | TotK, ER | missing | **new**; discovered places specced (13) | V | exploration pays only in loot | M | map |

**Count:** 85 lines: 9 built, 26 partial, 17 specced, 33 missing. Eleven lines are wholly **new** and one more
(camp) partly so. Most lines roll up several area rows, so SYNTH should count features from `01`-`15` and add only
the **new** lines from this file.

**Mismatches between area files, for REVIEW:** diving (06 `missing`, 08 `specced`); NPCs that fight (07 `missing`,
08 `specced`); foliage back-lighting (01 `built` in `mw_assets/src/lib.rs`, 03 `missing` from docs); GTA VI "as
shown" wording now that it is reported released.

## Christmas list

1. A world that offers something every five minutes: an event director that stages ambushes, strays, brawls and
   rumours from live state (who is where, weather, your bounty), never a fixed spawn list.
2. Activities as data: one framework (seat at a table, rules, AI opponent, stake, result event) that cards, dice,
   arm wrestling, races and pit fights are records in, so a mod adds a game without code in the engine.
3. A home that fills with your story: trophies, books you took, companions who live there and go on jobs.
4. Hands-on trades that stay optional: brew, forge and cook as physical actions, with a one-press result once learned.
5. A death that costs something interesting and loads in seconds.
6. Progression you can feel: a perk grants a new verb (a parry follow-up, a water walk), not +5%.

## What's left

1. **Close the play loop (S-M, unowned today):** player death flow; skill uses from combat, movement and magic; a
   wait/rest screen and level-up. None needs new tech, and the first fighting enemy makes all three urgent.
2. **Make something fight (07, 08):** bosses, crime, hunting and companions wait behind it.
3. **Make the world answer (07, 09, 11):** reactions, schedules, quest scripts that move things, guidance and a map.
4. **Spec the unowned systems** before building: modern progression, then an activity and event director (it can hold
   minigames, races, arenas and encounters). Owner decisions first: which activities fit this game.
5. **Make people look and sound alive (05, 10, 12):** heads, equipment on the player, hit feedback, audio acoustics.
6. **Defer until a game needs them:** traffic, driving, phones, multiple heroes, async online, New Game Plus. Keep
   the framework seams (vehicle seats, one body per player, records) open.
