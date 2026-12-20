# How games give access to rest and wait (research 2026-12-20)

Scrib today: beds offer Sleep; a rest screen has Rest and Wait with OpenMW's refusals; a pause menu exists. The owner wants as few
dedicated keys as possible. Sources are search results read in this run (guides and wikis, not designer interviews: none found, so
"why" is unsourced). Oblivion, Gothic, ELEX and KCD1 were not covered; KCD2 only partly.

## Table

| Game | How reached | Rest vs wait | Restrictions | Pad | Source |
|---|---|---|---|---|---|
| Morrowind | T opens one dialog; activating a bed forces Rest | Both in one dialog | Rest refused in towns/owned cells (Wait still works, no regen); both refused near hostiles; owned bed = crime | n/a | [UESP Rest](https://en.m.uesp.net/wiki/Morrowind:Rest), [Wait](https://en.uesp.net/wiki/Morrowind:Wait) |
| Skyrim | Wait key (T / Back-Select) anywhere; beds for sleep | Separate: Wait gives no rest bonus; sleep gives Well Rested | Blocked near enemies or trespassing; Survival: only sleep restores fatigue, indoor beds give the bonus | Back/Select | [UESP Waiting](https://en.uesp.net/wiki/Skyrim:Waiting), [Twinfinite](https://twinfinite.net/guides/skyrim-wait-pass-time-how/) |
| Fallout 3/NV | Wait menu anywhere (per Fallout 4 comparison) | - | - | - | [Fallout 4 guide result](https://fallout.fandom.com/wiki/Waiting) (secondary) |
| Fallout 4 | Must sit on chair/bench/couch (prompt), or use a bed; T key | Sitting = wait only; bed = sleep, heal, Well Rested | Blocked near enemies; mod "Simple Wait Anywhere" removes the furniture rule | prompt shown | [Fallout wiki](https://fallout.fandom.com/wiki/Waiting), [Dot Esports](https://dotesports.com/?p=1207268) |
| Starfield | Sit or lie on furniture, hour slider | Sit = time only; bed = heal + Well Rested (10% XP) | Needs furniture | A / E | [GamesRadar](https://www.gamesradar.com/starfield-wait-pass-time), [Shacknews](https://shacknews.com/article/136881/wait-pass-time-starfield) |
| KCD2 | Bed (owned, free from friends, inn); sleeping any length saves | Sleep only (no wait found) | Owned beds are the reliable ones; Saviour Schnapps saves anywhere | unconfirmed | [Destructoid](https://www.destructoid.com/best-places-to-sleep-in-kingdom-come-deliverance-2/), [GamesRadar](https://www.gamesradar.com/games/action-rpg/kingdom-come-deliverance-2-save-saviour-schnapps) |
| Witcher 3 | Meditation (a menu/key anywhere out of combat) | Pass time + heal in one | Disabled in combat / enemies near, and on a horse | unconfirmed | [allthings.how](https://allthings.how/the-witcher-3-how-to-skip-time-with-meditation/), [Steam thread](https://steamcommunity.com/app/292030/discussions/0/3596571824761564823) |
| Cyberpunk 2077 | Pause menu, Skip Time, hour dial | Wait only | Not in combat or some missions | Menu button | [Twinfinite](https://twinfinite.net/guides/cyberpunk-2077-wait-skip-time-how/), [Shacknews](https://www.shacknews.com/article/121860/how-to-skip-time-cyberpunk-2077) |
| RDR2 | Hold sleep at your camp bunk, hotel room, or a campfire you craft from Items | Sleep to morning/noon/night; fast travel passes time unchosen | Place-bound | hold button | [PowerPyx](https://www.powerpyx.com/red-dead-redemption-2-where-to-sleep-advance-time), [Twinfinite](https://twinfinite.net/2018/10/red-dead-redemption-2-how-to-wait-and-pass-time/) (low quality mirrors, old) |
| Elden Ring | Site of Grace menu, first entry "Pass time" (next day / noon / nightfall) | Rest and time are the grace | Place-bound; time also flows in play | in menu | [Twinfinite](https://twinfinite.net/guides/elden-ring-wait-pass-time-how/), [wiki.gg](https://eldenring.wiki.gg/wiki/Sites_of_Grace) |
| Dragon's Dogma 2 | Innkeeper "Rest", camp kit tent, tavern "Pass the time", free benches, own bed | Rest till morning or nightfall; bench gives less control | Costs gold at inns; kit needed at camps; Esc sits on the Cancel entry | menu | [VideoGamer](https://www.videogamer.com/guides/dragons-dogma-2-pass-time-how-to), [Shacknews](https://shacknews.com/article/139273/wait-pass-time-dd2) |
| BG3 | Campfire icon on screen: Short Rest anywhere; Long Rest needs 40 supplies, teleports to camp, interact with bedroll | Short and long are separate | Supplies as cost | in HUD | [PC Gamer](https://pcgamer.com/baldurs-gate-3-camp), [GGRecon](https://www.ggrecon.com/guides/baldurs-gate-3-camping-short-long-rest-camp-supplies/) |
| Avowed | Interact with an Adra stone camp site | Rest only, free, full heal | Camp is enemy-free; fixed sites; also fast travel | interact | [GamesRadar](https://www.gamesradar.com/games/action-rpg/avowed-party-camp) |
| Outward | Bedroll or tent opens a sleep menu showing % chance of being attacked | Sleep | Wilderness is risky; defeat scenarios | n/a | [GamePressure](https://www.gamepressure.com/outward/how-to-find-a-safe-place-to-sleep/z0c193), [wiki.gg](https://outward.wiki.gg/wiki/Awaken_to_food_being_stolen) |

Mods: Immersive Interactions lets the wait key sit you down ([Nexus 54193](https://www.nexusmods.com/skyrimspecialedition/mods/54193));
Simply Rest Anywhere only frees sit/lie, the wait menu stays the game's ([Nexus 35618](https://nexusmods.com/skyrimspecialedition/mods/35618));
Campfire adds bedrolls, tents and sit/lie at camps ([Nexus 667](https://nexusmods.com/skyrimspecialedition/mods/667), problems seen: bedroll sleep lacking other options, camera stuck in tent). Fallout 4 wait-anywhere mods exist because the furniture rule annoyed players ([Nexus F4 37976](https://www.nexusmods.com/fallout4/mods/37976)).

## Patterns

1. **Sleep is an object, wait is a utility.** Beds, bunks, graces, Adra stones, tents: the place is the way in for restoring. Pure time skip lives in a menu (Skyrim key, Cyberpunk pause menu, ER grace entry).
2. **Fallout 4 and Starfield moved wait onto furniture** (sit to wait); players then modded it back to anywhere. Furniture-only wait is a known irritation.
3. **Restoring ties to cost or risk**: supplies (BG3), gold (DD2), ambush odds (Outward), safe fixed sites (Avowed, ER). Wait without restore is free.
4. **Enemy-near refusal is universal** (Morrowind, Skyrim, FO4, Witcher 3, Cyberpunk).
5. **Pad play favours the world prompt or a pause-menu entry**; a dedicated key exists mainly on PC (T).

## Options for Scrib

A. **Bed/world object only.** Sleep at beds, bedrolls, camps; no wait. Pro: no key, readable, diegetic. Con: no way to wait for night or a shop opening away from a bed; players mod it back in.
B. **Pause menu entry "Wait" (plus beds for Rest).** Like Cyberpunk; no new key. Pro: zero binding, same on pad. Con: several clicks, and it feels less immersive.
C. **Object-first, with a pause-menu fallback.** Sit on a bench or chair or use a bed to get the rest screen (Rest where legal, Wait elsewhere); a pause-menu entry opens the same screen anywhere safe, as Wait only. Pro: one screen, no key, diegetic default plus a fallback. Con: slightly more to build; two routes to one screen.
D. **Dedicated key (Morrowind T).** Pro: fast, familiar. Con: spends a key, against owner direction, and costs a pad chord.

## Recommendation

**C.** The world object is the main door (beds already offer Sleep; add benches and chairs offering Sit, then Wait), and the pause menu keeps a Wait entry so nobody is stuck, as the Fallout 4 backlash shows. Keep the existing screen and OpenMW refusals; no new key. Rest stays tied to beds and camps so cost and risk (ambush odds, supplies) can be added later without moving the entry point.

Open: no designer statements were found on why; Outward interruption rules and KCD2 wait were not confirmed.
