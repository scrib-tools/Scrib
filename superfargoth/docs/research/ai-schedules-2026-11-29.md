# Town schedules: how shipped games do them (AI11-R, 2026-11-29)

Research for AI11 (`ScheduleRules`, window-edge pushes, quest safety) and MA8 (vanilla schedule pack). Sourced per
CONTRIBUTING rule 1: every claim cites a page found in this run. **U** = only a search summary or abstract was read,
not the full page (this run had web search but no page fetch). No claim is from memory.

## Findings

**1. A schedule is a list of time windows, each naming a place and what to do there.**
- Skyrim: a package's schedule is month, day of week, date, start hour and minute, and a duration in minutes (the
  Creation Kit shows decimal hours and sets it in whole-hour blocks); either date and month or day of week, not both.
  Known bug: a weekday window crossing midnight starts its after-midnight part a day early. [UESP PACK] (U)
- Gothic: a daily routine is `Rtn_Start_<id>`, a list of `TA` / `TA_Min(npc, start, stop, state, waypoint)` entries;
  the windows of a human NPC must tile all 24 h. [GMC TA externals, Inside Gothic DailyRoutine, worldofgothic
  tutorial] (U)
- Cyberpunk 2077: a community is NPC entries (one template each) with periods (time-of-day windows saying how many
  NPCs stand where) and phases that quests switch between setups. [RedModding wiki, Creating Communities] (U)

**2. Edges: the next window's behaviour takes over, interrupts sit above and the routine resumes.**
- Skyrim takes the first package of the stack whose schedule and conditions are valid. [CK Package (Form)] (U)
- Gothic: when time reaches another routine entry, the current state is cancelled gracefully and the next one
  starts; damage or a conversation assigns another state, and the routine resumes afterwards. [Inside Gothic
  DailyRoutine] (U)

**3. Out of view, games place NPCs where their schedule says and skip the walk.**
- Skyrim: an unloaded actor's travel is skipped and the actor is put where its package for that hour wants it; after
  a wait, the engine updates loaded NPCs' positions for at most one hour. [Nexus mod pages 34169 and 69326, Nexus
  forum on travel packages] (U, community sources)
- Exult (Ultima VII engine): NPCs out of sight teleport into the right part of their routine. [Exult forum] (U,
  community source)

**4. Quests: quest orders sit above the routine, and the Radiant lesson is restraint.**
- Skyrim: a quest alias's package stack sits above the actor's own stack, aliases are ordered by quest priority, and
  scene packages sit above both. [CK Package Stack, Bethesda Tutorial Quest Aliases] (U). One forum post claims the
  reverse order; the CK pages win.
- Oblivion's Radiant AI was dialled back before release because, unchecked, NPCs broke the world (towns killed off,
  shops emptied). [GamesBeat "Dimming the Radiant AI in Oblivion", Steam discussion] (U). Bruce Nesmith: in Skyrim a
  relative can take over a killed NPC's role or quest. [FRVR on Nesmith] (U)
- Warhorse (Kingdom Come: Deliverance): the AI team did not want quest NPCs to drop their daily cycle and stand
  waiting for the player. They use behaviour objects (smart areas such as a pub, smart objects such as a door) that
  own the behaviour done there. [Černý et al., arXiv 1508.00377; Smart Areas, ICAART 2014] (U, abstracts and
  excerpts)

**5. AAA depth (press only).** RDR2 routines are scripted (waking, working, sleeping). [mein-mmo, Business Insider]
(U). KCD2 has nearly 2,400 NPCs, about half in one city, and runs on AI LOD. [GDC 2026 session listing] (U)

**6. Morrowind has no schedules.** Its NPC records carry only `AI_W` / `AI_T` / `AI_E` / `AI_F` / `AI_A` packages,
in priority order [UESP NPC format, AI Package Fields], and our port of OpenMW's `AiSequence::fill` maps exactly those
(`mw_ai/src/packages.rs`, OpenMW 5f3aafb `aisequence.cpp:492-534`). The Living Cities mod adds schedules to towns.
[UESP Living Cities] (U)

**Bevy and crates.** Bevy has none (game time is our `sf_sky_bevy::GameClock`). Crates [search]: `bevy_ingame_clock`
(its own clock), `bevy_cronjob` (wall-clock cron, its docs disagree on local time vs UTC), `saddle-world-day-night`
(git only, a `TimeActive` marker by hour). None reads our clock, and none pushes onto a directive stack: build our own
on `GameClock` + `DirectiveStack`.

## What this means for AI11 (for the AI11-S spec)

- **Keep** `sf.ai.schedule { days, from, to, directive template, place }` (finding 1): it matches Skyrim's and
  Gothic's window plus place. Time to the minute, as Gothic `TA_Min`; days as day-of-week only (no dates: Skyrim's
  midnight bug comes from mixing the two). A window may cross midnight; it belongs to the day it starts on.
- **Windows need not tile the day.** Outside every window the record directives serve, as Skyrim falls back down its
  stack; ours already does, since `Record` sits at the bottom. Gothic's tiling rule is a pack lint, not an engine
  rule.
- **Edge = push the window's directive with `Limit::Until(end)`** (already in `sf_ai`: "schedule windows"), source
  `Schedule`, and let it expire at the end. Reactions, scripts and quests rank above it, so an interrupt resumes the
  routine by itself (finding 2, Gothic). **Graceful edge:** an actor busy on a slot (seated, talking, trading)
  finishes or leaves the slot before the next window's walk starts (Gothic's "cancelled gracefully"); this is spec
  work for AI11-S plus AI14.
- **Tier 0 and fast-forward: one rule, no teleport.** Shipped games skip the walk when out of view (finding 3). Ours
  is better: tier 0 walks routes logically (AI10), and `sf_ai::fast_forward` steps every event of the span in order
  (`logical.rs` 450-462). So a 3 h wait gives the same window pushes, in the same order, as playing it out. The
  schedule's edges must therefore be events tier 0 can step, not a frame-time system: AI11-S states this, and its
  test is "a 3 h wait = the same stack as 3 h of ticks".
- **Place says where, the place's slots say what** (finding 4, Smart Areas): a window names an anchor or slot tag;
  what the NPC does there is the activity row (row 6, `UseSlot`, AI14) and AI27's free-time pick. The schedule does
  not pick idles.
- **Quest safety** (finding 4): ranking `Quest > Script > … > Schedule` matches Skyrim's alias stack over the actor's
  own. The Morrowind-specific risk is that vanilla scripts assume NPCs stay put (finding 6), so the adapter's
  exclusion validator stays (ai-adapter "Schedules for vanilla NPCs": scripted, position-addressed, essential and
  own-cell-dialogue NPCs). The framework part is one hook: `ScheduleRules` may veto an actor, and the validator
  reports per pattern.
- **Spec size:** `ai.md` is 56 KB (guideline ~25 KB). AI11-S should write schedules as its own spec file
  (`superfargoth/docs/specs/ai-schedules.md`) and leave a link in the "Directives" section.

## Sources

- UESP, Skyrim Mod:Mod File Format/PACK: https://en.uesp.net/wiki/Skyrim_Mod:Mod_File_Format/PACK
- CK wiki, Package (Form): https://ck.uesp.net/wiki/Package_(Form) ; Package Stack: https://ck.uesp.net/wiki/Package_Stack
- CK wiki, Bethesda Tutorial Quest Aliases: https://skyrimck.uesp.net/wiki/Bethesda_Tutorial_Quest_Aliases
- Gothic Modding Community, TA externals: https://muczc1wek.github.io/gmc/zengin/scripts/externals/ta
- Inside Gothic, Daily Routine: https://ataulien.github.io/Inside-Gothic/DailyRoutine
- worldofgothic.de routine tutorial: https://worldofgothic.de/download.php?id=1162
- RedModding wiki, Creating Communities: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/creating-communities
- Nexus Mods, Skyrim SE mods 34169 and 69326: https://nexusmods.com/skyrimspecialedition/mods/34169 ,
  https://www.nexusmods.com/skyrimspecialedition/mods/69326 ; forum on travel times:
  https://forums.nexusmods.com/topic/11185138-unpredictable-travel-times-for-actors-with-travel-ai-package
- Exult forum: https://exult.sourceforge.io/forum/viewtopic.php?p=14821
- GamesBeat, Dimming the Radiant AI in Oblivion: https://gamesbeat.com/dimming-the-radiant-ai-in-oblivion/
- Steam discussion (Oblivion Remastered): https://steamcommunity.com/app/2623190/discussions/0/604154725799039368
- FRVR on Bruce Nesmith: https://frvr.com/blog/news/elder-scrolls-designer-explains-that-radiant-ai-is-an-enormous-investment-for-bethesda-but-every-improvement-actually-makes-it-less-noticeable-to-players/
- Černý et al., Using Behavior Objects to Manage Complexity in Virtual Worlds (IEEE
  TCIAIG 2017): https://arxiv.org/abs/1508.00377
- Černý, Plch, Marko, Ondráček, Brom, Smart Areas (ICAART 2014): https://www.scitepress.org/Papers/2014/49211/
- GDC session, Supporting Thousands of NPCs in KCD & KCD II: https://schedule.gdconf.com/session/supporting-thousands-of-npcs-in-kingdom-come-deliverance-kingdom-come-deliverance-ii/915120
- RDR2 press: https://mein-mmo.de/en/3-npcs-red-dead-redemption-2-einen-tag,286499 ,
  https://businessinsider.nl/red-dead-redemption-2-following-npcs-for-full-day-video-2018-11
- UESP, Morrowind NPC format: https://en.uesp.net/wiki/Morrowind_Mod:Mod_File_Format/NPC ; AI Package Fields:
  https://content1.uesp.net/wiki/Morrowind_Mod:Mod_File_Format/AI_Package_Fields ; Living Cities:
  https://en.uesp.net/wiki/Morrowind_Mod:Living_Cities
- Crates: https://docs.rs/crate/bevy_ingame_clock/0.2.1 , https://lib.rs/crates/bevy_cronjob ,
  https://julien-blanchon.github.io/saddle-world-day-night/
