# Crime and stealth around lockpicking: verification pass (2026-12-20)

Builds on `docs/research/gameplay-2026-11-25/crime.md` (not repeated). Marks: **[F]** page fetched and read in this run;
**[S]** only a search-result summary of that page was read (page itself blocked or not fetched; weaker). Blocked in this run
(HTTP 403/402): UESP, Nexus, Fandom (Hitman, TES), Windows Central/GamesRadar bodies. Anything not marked is not claimed.

## 1. Pickpocketing

Standard practice: a separate short interaction with a visible risk (timer or meter) tied to the victim's awareness; failure
means the victim reacts, not just a bounty; skill widens margin, never removes risk.

- **KCD2 (2025)** [F mein-mmo]: hold the button to search, longer search finds more but a red indicator means the victim is about
  to notice, so you break off early. Theft phase: item slots (some identified, some "?"), each interaction costs time, return to
  the door before the timer ends. Failing to reach the door = nothing stolen and the victim does not notice (3-minute cooldown on
  this bonus). Sleeping or drunk targets easiest; unconscious or dead targets are searched without the minigame.
- **KCD (2018) wiki** [F kingdomcomedeliverance.wiki.gg, original game, not KCD2]: low visibility/conspicuousness by day, noise near
  zero at night, torch is a handicap; repeatedly targeting the same person raises their awareness; if victim or witness sees you
  they raise the alarm and you are pursued as a thief. Perks: Crowd Control (less discovery in crowds), Friendly Neighbour (friends
  will not call the guard, reputation still drops), Hidden Pockets (keep items if searched).
- **KCD2 balance** [S comicbook/psu on patch 1.2, March 2025]: Warhorse rebalanced pickpocket and lockpick difficulty by patch;
  no separate auto/skip option found.
- **Skyrim (2011)** [S UESP Skyrim:Pickpocket, older formula]: one percent roll, base about 15 + skill - (target skill / 4),
  lowered by item weight and value, flat sneak bonus, Light Fingers perk adds, +25% on sleeping target, 90% cap that potions cannot
  raise; failing against hostile NPCs only starts a fight, no bounty. Nexus rework mods: PickPocketRedone-NG = timing needle
  minigame before the inventory opens, failure can be silent or alert the NPC and add bounty (mod 180992 [S]); mod 161163
  "Fortunes and Real Trouble" = optional timed pickpocketing, success tied to infamy [S]; mod 121206 = cap rises with skill to 99% [S].
- **Starfield (2023)** [S Gfinity/Windows Central summaries]: Theft skill must be unlocked first (Social tree, separate from
  Security which owns locks), ranks add odds, a stealth meter reads HIDDEN/SEEN, failure can mean sentence, bounty or a fight with
  some factions; peeking into a pocket is not an offence.
- **OpenMW/Morrowind** [F modding-openmw.com]: "Pickpocket Rebalance" sets max chance to 100 and `fPickPocketMod` 0.3 to 0.05 so heavy
  or valuable items become stealable; [S Nexus Morrowind page] item weight is ignored by the engine. (Source `pickpocket.cpp` on
  git.cijber.net timed out; read it from our OpenMW checkout before porting.)
- **Cyberpunk 2077**, **Oblivion Remastered**, **Thief**, **Dishonored**, **Hitman**, **AC Shadows**, **RDR2 robbing**: no pickpocket
  mechanic confirmed in this run. Not verified.

## 2. Traps

Standard practice: detection is passive (proximity + perception, no input), disarm is a skill roll or minigame with a
consumable tool, failure triggers the trap; traps are physical triggers that anything can set off.

- **BG3 (2023)** [F bg3.wiki/wiki/Traps]: most traps are found by a passive Perception check when a character comes near an active
  undetected trap, each party member rolling independently; some use Arcana or Investigation (DC 15); Dungeon Delver feat gives
  advantage. Disarm = Sleight of Hand + Trap Disarm Toolkit, DC 10+; success keeps the kit, failure consumes it and triggers the
  trap, no retry with another kit (retry costs Inspiration). Alternatives: switch off by nearby mechanism, destroy, block. Triggering
  often starts turn-based mode. Only the Alarm Machine trap alerts others; no general trap noise on that page.
- **Skyrim** [S UESP Skyrim:Traps and talk page]: triggers are physical objects or invisible proximity zones; pressure plates cannot
  be disarmed but can be avoided by hugging walls or jumping; tripwires usually fire one-shot traps (rocks, maces, rams), also
  avoidable by jumping; Sneak perks stop pressure plate triggering; followers, NPCs and some creatures can trigger devices.
  Vanilla traps do not appear to make noise; a Nexus trap-fix mod [S] adds a detection event (boulders and explosions loud,
  maces and bear traps slight).
- **KCD2, Cyberpunk, Oblivion Remastered, Starfield traps**: not verified.

## 3. Stealth feedback and noise

Standard practice: per-observer graded meter over the NPC (white, yellow, red), a player-facing visibility cue, noise as its own
stimulus by stance and gear; a failed action's noise is investigated, not an instant alert.

- **AC Shadows (2025)** [F gamerant]: perception meter fills while in line of sight; white = time to react, yellow = they investigate
  you or the area, red = detected. Distance, stance and time of day change fill speed; prone is silent, crouch some noise, sprint loud;
  a heard sound makes the enemy turn to look.
- **Cyberpunk 2.0 (2023)** [F cyberpunk.net]: enemies detect you faster when you walk or sprint; enemies that do not hear a silenced shot
  but see the impact investigate the source. (Combat enemies, not police specifically.)
- **KCD2** [F mein-mmo]: visibility from uncovered clothing (dark, non-shiny, night helps), conspicuousness from plain clothing,
  noise from stance and metal armour; opening locks and doors makes noise; a broken pick is noisy, perk makes it 75% quieter
  ("Stiller Schloesserknacken"). Guides [S] say a broken pick attracts nearby NPCs.
- **Oblivion Remastered (2025)** [S Gfinity, OpenCritic/TheGamer]: eye now opens gradually as you near detection, not just
  visible/hidden; boot weight now affects noise at any level. Lockpick: Security milestones now set how many pins fall rather than
  how many stay up, and players call that a regression [F opencritic.com/news/16324].
- **TLOU2 (2020)** [F gamingbolt]: Naughty Dog added a middle awareness state ("vague awareness"): an enemy who sees an ally die from
  a silent kill knows someone did it but not your position, and voices guesses; TLOU1 had only unaware or fully aware. [S] enemies
  split up to search; running resets behaviours.
- **Splinter Cell** [S]: Conviction swapped a HUD gauge for black-and-white screen shadow, and players complained the visibility
  cue was unreadable; Blacklist returned to a back-mounted light gauge.
- **Skyrim (2011)** [S UESP Muffled Movement]: detection value from sound, visual and noticer-skill factors falling with
  distance; eye icon animates open to closed but does not show who sees you. **Mods that make failures noisy** [S Nexus]: Noisy Thief
  29732 (taking items and breaking a pick can alert nearby NPCs, chance from weight and skills), ELAF Actions Make Noise 110513
  (chests, doors, levers noisy, by material, softened by Lockpicking perk), Un/Lock spells 133449 (ranged spell impact and pick
  break make noise), Immersive Automatic Lockpicking 111263 (alerts nearby NPCs if you are detected; high Sneak turns a
  hostile response into a trespass fine).
- **Thief/Dishonored** [S Prima, Steam]: nearby guards grow suspicious from noise even if you are hidden; takedowns are audible;
  Dishonored 2 guards react to sound rather than know your position. Thin sources.

## 4. Witness to guard loop, recognition, disguises, trespass, frisking

Standard practice: witness is visible and interruptible; recognition is a separate tier from "saw something"; a disguise helps
until a trusted-by-law observer (enforcer, lawman) sees through it; trespass gives a warning or escort before violence.

- **RDR2 (2018)** [F gameranx, F shacknews]: white witness icon = saw but did not recognise you; red = recognised. Witnesses run to
  lawmen; threatening them usually works, killing works if far, nearby bystanders can become new witnesses. No witness, or none who
  recognised you, means no bounty. Masks (bandana, fence hoods, "crime" outfit equipped from the horse) avoid recognition but you can
  still be wanted and Honor drops. Wanted level shows a red search area on the map; lie low until the icon greys. Bounty payable at any
  post office; bounty hunters spawn 12 in-game hours after an unpaid crime; town lockdown after 12 violent offences in 60 minutes
  lasts about 6 hours. [S one guide] lawmen recognise through masks: single source.
- **KCD2 (2025)** [F mein-mmo]: witnesses report to guards or confront you; stolen items carry a red hand marker that fades with time
  or distance; when arrested guards search you (Hidden Pockets perk: 33% that stolen items go unfound; Common Man lowers search
  chance); outcomes: fine, talk, intimidate, flee, fight, pillory/stocks/branding. Player reports [S Steam threads] of unmarked
  private areas and trespass false positives at night: the failure mode is unclear zones.
- **Cyberpunk 2.0 (2023)** [F cyberpunk.net, F pcgamer]: NCPD chases on foot or by car by wanted level, roadblocks, MaxTac; officers at
  crime scenes start pursuits; at launch police spawned behind you the moment a crime occurred. The official page says nothing about
  witnesses reporting: **the earlier note's "civilians report after about 10 s" is unconfirmed.**
- **Hitman** [F Wikipedia, Hitman (2016)]: disguises let you enter restricted areas; Enforcers see through them; illegal actions seen
  compromise a disguise; a trespassing 47 is escorted out; an alert guard tries to arrest first and fires if you resist or run;
  entering restricted areas can include a frisk to discard weapons. [S Hitman fandom] enforcers show a white dot; a suspicious
  enforcer follows briefly and becomes a witness if you break line of sight or commit another act; blend-in spots hide you
  except when guards are investigating a body or a disturbance. [S] in World of Assassination, trespassing in hostile areas may go
  to combat instead of escort: unconfirmed.
- **Oblivion (2006)/Remastered** [S UESP Oblivion:Crime]: a witnessed crime adds bounty and a guard tries to arrest at once (no report
  walk). CrimeTweaks mod [S Nexus 558] reduces instant reactions: only nearby guards alert, fewer respond, horses no longer report.
  Remaster-specific crime changes: not confirmed.
- **AC Shadows, Skyrim witness/trespass details**: not verified (UESP blocked).

## 5. Accessibility

Standard practice: remap hold/press, assist difficulty tiers, QTE simplify or skip; a dedicated lockpick skip or auto-unlock is
**not** found in any source read.

- **AC Shadows (2025)** [F news.ubisoft.com]: remap any input and choose hold, press or double-press; Quick Timed Events can be
  simplified or skipped; Guided Mode removes gameplay; four stealth difficulty settings; gameplay captions show stimuli and sources.
  No minigame option listed.
- **KCD2**: no auto-lockpick option found [S]; difficulty handled by patches. Oblivion Remastered: no skip found.
- Mods fill the gap: Immersive Automatic Lockpicking (111263 [S]) replaces the minigame by an auto roll with noise cost.

## 6. Earlier [M] claims in crime.md: verdict

| Earlier claim | Verdict | Source |
|---|---|---|
| KCD2 hold-to-search timer that reddens; sleeping/drunk easiest | Confirmed; add: failing to reach the door = nothing taken, victim unaware | mein-mmo [F] |
| Pick snap noisy, perks quiet them | Confirmed (perk 75% quieter) | mein-mmo [F] |
| KCD2 stolen marker fades by time/distance | Confirmed (red hand) | mein-mmo [F] |
| KCD2 guards search/confiscate | Confirmed on arrest; Hidden Pockets 33% | mein-mmo [F] |
| RDR2 white eye vs red eye; stop witness by threat; chain witnesses | Confirmed | gameranx [F], shacknews [F] |
| RDR2 mask hides from civilians, lawmen see through | Partly: masks help, you can still be wanted; "lawmen see through" is one guide only | gameranx [F] |
| Cyberpunk civilians report after ~10 s | **Unconfirmed**; official page lists pursuit and crime-scene officers only | cyberpunk.net [F] |
| TLOU2 "searching" state | **Corrected**: the added state is "vague awareness" (knows someone did it, not where) | gamingbolt [F] |
| AC Shadows white/yellow/red meter | Confirmed; add noise by stance | gamerant [F] |
| Hitman disguise recognition by role / enforcers | Confirmed (enforcers); escort on trespass confirmed for 2016 | Wikipedia [F] |
| Skyrim pickpocket = percent roll | Confirmed, 90% cap, weight/value lower it | UESP [S] |
| Skyrim immediate bounty on witness, no report walk | Not re-verified for Skyrim; Oblivion immediate arrest [S] | UESP [S] |
| Traps: passive detection BG3 | Confirmed, with disarm and failure rules | bg3.wiki [F] |
| Forced entry modern | Mods only found (Nexus 2446 crime for bashing locks [S]); no shipped game confirmed | Nexus [S] |

## 7. Not verified

Cyberpunk, Hitman, Thief, Dishonored, AC Shadows pickpocketing; KCD2 traps; Skyrim witness and trespass warning rules from a
primary page; Hitman World of Assassination trespass behaviour; RDR2 robbing details; Oblivion Remastered pickpocket and crime
changes; exact KCD2 timer values; OpenMW `pickpocket.cpp` formula (host timed out).

## 8. Sources

- https://mein-mmo.de/en/kingdom-come-deliverance-2-picking-locks-sneaking-pickpocketing-a-big-guide-for-thieves,1223739 [F]
- https://kingdomcomedeliverance.wiki.gg/wiki/Pickpocketing [F, original game]
- https://bg3.wiki/wiki/Traps [F]
- https://gameranx.com/features/id/164435/article/red-dead-redemption-2-how-wanted-levels-work-how-to-avoid-bounties-crime-guide/ [F]
- https://www.shacknews.com/article/108138/how-the-wanted-and-bounty-systems-work-in-red-dead-redemption-2 [F]
- https://cyberpunk.net/en/news/49060/update-2-0 [F]
- https://www.pcgamer.com/cyberpunk-2077-20s-revamped-police-force-is-finally-good-enough [F, truncated]
- https://gamerant.com/assassins-creed-shadows-enemy-detection-explained/ [F]
- https://news.ubisoft.com/en-us/article/1Y0Q8goho9gJzCV2UBjyUJ/assassins-creed-shadows-accessibility-spotlight [F]
- https://www.gamingbolt.com/the-last-of-us-part-2-ai-is-smarter-in-reacting-to-stealth-than-first-game [F]
- https://en.wikipedia.org/wiki/Hitman_(2016_video_game) [F]
- https://opencritic.com/news/16324/-i-think-its-bugged-oblivion-remastered-players-arent-happy-with-lockpicking-right-now [F]
- https://modding-openmw.com/mods/pickpocket-rebalance-openmw [F]
- [S] https://en.uesp.net/wiki/Skyrim:Pickpocket, https://en.uesp.net/wiki/Skyrim:Traps, https://en.uesp.net/wiki/Oblivion:Crime,
  https://en.uesp.net/wiki/Skyrim:Muffled_Movement, https://hitman.fandom.com/wiki/Alert_Levels,
  https://hitman.fandom.com/wiki/Suspicion_Meter
- [S] Nexus: https://www.nexusmods.com/skyrimspecialedition/mods/180992, /161163, /121206, /29732, /110513, /133449, /2446, /111263,
  https://www.nexusmods.com/oblivionremastered/mods/558
- [S] https://www.windowscentral.com/gaming/starfield-pickpocketing-how-to-unlock-and-how-it-works,
  https://www.gfinityesports.com/guides/starfield-pickpocketing-guide,
  https://www.pcgamer.com/splinter-cell-blacklist-game-director-talks-stealth-goggles-abusive-insta-fail-missions,
  https://comicbook.com/gaming/news/kcd2-kingdom-come-deliverance-2-update-patch-notes-1-2/
