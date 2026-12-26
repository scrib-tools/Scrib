# Rest and wait

The player passes hours by resting (sleeping) or waiting: the pause menu's Rest / Wait entry, or a bed's Sleep (`interaction.md` "Beds, lean
spots and rest (IN3)"). A screen asks for the hours, a fade covers the skip, the world's clock and the stats move on.

## Goal and reuse check

Rule and screen are the framework's (`sf_rpg::rest`, `sf_ui_screens::rest_screen`); what the conditions are and what
a night restores are the game's (`mw_rpg_bevy::rest`, `mw_stats`). No new engine system: the clock skip (`GameClock::skip`,
`Rpg::pass_time_ms`), the AI fast-forward (`AiTimeSkips`), the fade (`FadeCutHooks`) and stat ops (`StatOp::Rest`) existed.

## Sources

OpenMW `4e718b5` (`C:/ref/openmw`):
- `apps/openmw/mwworld/worldimp.cpp` `World::canRest` (underwater or walking on water, in the air without a bed);
- `apps/openmw/mwgui/waitdialog.cpp` `WaitDialog::setPtr` (verdict), `startWaiting` / `onWaitingProgressChanged` (the
  fade and the hours), `setCanRest`;
- `apps/openmw/mwmechanics/actors.cpp` `Actors::restoreDynamicStats`, `getEnemiesNearby` (ported before in `mw_stats`).
Skyrim's Wait menu also runs 1-24 hours (source of the default `rest.max_hours`).

## Rules

1. Refused, in this order, each with its own line and an OK button only: under water; in the air (a bed lifts this one);
   an actor hostile to the player within `rest.enemy_radius_m`. Dead actors never count.
2. Allowed: **Rest** is offered on a bed, or where the place allows sleeping; else **Wait** only.
3. The hours run 1 to `rest.max_hours`: a slider with a button for less and one for more, or left and right from any entry. The
   screen says the time now and the time after them, to the minute. Going back passes nothing; there is no Cancel row.
4. A chosen rest closes the screen and starts a blackout; at its cut the time passes (Rpg's calendar globals, then the
   clock and the AI's skip; no fade, as in tests: at once), the player's sheet gets `StatOp::Rest { hours, sleep }`, and
   `RestEnded` follows. Sleep restores health and magicka (`0.1 x Endurance`, `0.15 x Intelligence` per hour) and
   fatigue; Wait only fatigue (`mw_stats` `derived.rs` `rest`).
5. `RestEnded` asks for an autosave, unless somebody broke the rest off (`AutosaveTrigger::Rest`, `save.autosave.on_rest`; `mw_saves_bevy`).

## Tunables

| Name | Default | Unit | Source |
|---|---|---|---|
| `rest.max_hours` | 24 | count (1-168) | OpenMW wait dialog slider; Skyrim Wait |
| `rest.enemy_radius_m` | 102.4 | m (0-500) | OpenMW actors processing range 7168 units |

## Reaching it (owner 2026-12-20)

No dedicated key (CONTRIBUTING "avoid keys; use the panel"). Rest and wait are reached through the world and the pause menu:
- **Pause menu entry "Rest / Wait"** (`sf_ui_screens` `PauseChoice::Rest`, second after Resume; Morrowind and OpenMW have
  no such entry, so it follows Resume): closes the menu and writes `RestOpen`, anywhere, nature included. The screen
  offers Rest and Wait where sleeping is allowed (`RestPlace.sleep_allowed`, default true until BG-331 feeds it) and
  Wait only where it is not. Refusals stay: enemies near, in the air, under water.
- **Beds**: Sleep (`RestRequested`) opens the same screen with Rest offered.
- **Seats** (Wait while seated, wait-only mode): not built. A seated body has no focus target or verb list (the use
  holds the claim and the aim is the slot's); offering a verb there needs a seated-offer path in `focus.rs` plus a
  `wait` verb that writes `RestOpen`, more than a data row. Open until the owner asks for it.

## As built (2026-12-20)

`sf_rpg/src/rest.rs` (rule, plan, `interrupt_at` seam), `sf_ui_screens/src/rest_screen.rs`, `mw_controls_bevy`
(no rest key: removed 2026-12-20), `mw_exterior_bevy/src/pause_menu.rs` (the entry), `mw_rpg_bevy/src/rest.rs` (host), text in
`bevyrrowind.ftl` (`rest-*`). Tests: `sf_rpg` `rest::`, `sf_ui_screens` `rest_screen`, `mw_rpg_bevy` `rest_tests`
(refusals, dead foe, radius and hours tunables, Wait only, bed request, clock, stats exact against `mw_stats`, every key
in the text), `mw_saves_bevy` `a_rest_that_passed_asks_for_an_autosave`.

## Visitors (2026-12-25; way B, chosen by the owner)

Somebody may come by and break off a sleep. Off in the game: `rest.visitors.enabled`.
- **Record `sf.rpg.visitor`** (`sf_rpg/src/visitors.rs`): `who` (a list of `sf.rpg.loot`, whose items are people or creatures; none: the
  place's own, which the game answers), `chance` (of a hundred hours), `areas` (the same for
  single areas, by the id the fact `world.region` gives; 0: a safe one), `awake` (also while waiting), `when`, `away` (metres), `hostile`.
  One more visitor is a file.
- **Draw**: a pure function of records, facts, plan and seed (the clock's time when the rest begins, so a load gives the same night).
  Each record rolls once an hour from its own stream; the first who comes sets `RestPlan::interrupt_at`.
- **Place** (`sf_player_bevy/src/stand.rs`): felt out stride by stride over the floor, ahead first, behind last. Water deeper than
  `rest.visitors.wade_m` ends the way (the game hands its water in as `visitors::WaterOver`). No place: nobody comes.
- **Gone again**: a visitor is stamped `Ephemeral`; when the place is loaded `world.reset.ephemeral.*` (24) hours later they are gone, dead or alive.
- **Warning**: the rest screen's note says that a place is not safe where `VisitorTables::risk` of somebody hostile over a night of
  `rest.visitors.warn_hours` from now reaches `rest.visitors.warn_from`. The same odds as the draw; whether there is room to stand is not asked.
- **Game** (`mw_rpg_bevy/src/visitors.rs`): facts, a region's own list by the player's level, the placement (kept by saves), the fight.
- Tunables: `rest.visitors.often` (1), `rest.visitors.radius_m` (0.6 m), `rest.visitors.step_m` (0.8 m), `rest.visitors.wade_m` (0.5 m),
  `rest.visitors.warn_from` (0.1),
  `rest.visitors.warn_hours` (8), all guesses.

### Industry comparison (researched 2026-12-25, after the first slice)

Read in the source of open rebuilds; the odds for eight hours are worked out from it.
- **Morrowind** (OpenMW `6b464b5`, `mwgui/waitdialog.cpp:195-220`, `:262`; defaults in `opencs/model/world/defaultgmsts.cpp:1799`): sleep outdoors
  only, one roll a sleep, `rollDice(h) < 0.25 h`: 25 of a hundred; always at 70 % of the hours, so never in a sleep of three hours or
  less. `1..=iNumberCreatures` (1) of the region's list, 220 units (about 3 m) in front, another side if a wall is between. **It saves before the sleep.**
- **Daggerfall** (Daggerfall Unity `509126a`, `PlayerEntity.cs:485`, `:547`, `FormulaHelper.cs:1904`): 12 rolls in each 144 minutes, 1 in 24 by night
  and 1 in 36 by day in the wild, about 80 and 65 of a hundred; settlements by night only, dungeons only once alarmed, never while
  swimming; at least 10 m away outdoors (8 m in a dungeon).
- **Baldur's Gate, Icewind Dale** (GemRB `ca0f85f`, `core/Map.cpp:2922`): each area has a chance by day and one by night, a list, a cap; one
  roll a rest; the count follows the party's level in Baldur's Gate; each creature has its own line and sound.

What it says about ours: 4 of a hundred hours is 28 of a hundred nights of eight hours, close to Morrowind's 25 (no longer a guess); per
area, by day or night and by level are conditions of the record; 8 to 14 m is Daggerfall's distance, not Morrowind's. Corrected: a rest that was
broken off asks for no autosave, which would keep the attack as the last save. Still different: Morrowind's 24 hours are 25 of a
hundred, ours 62, since every hour rolls.

### Reuse check

No crate for it; the draw is `sf_rpg::loot`'s streams and conditions, the place `sf_player_bevy::stand`. Code of the three above is not ported.

### Owner

Page: `docs/reviews/sheet-night-visitors-2026-12-25.html`. **Answer, 2026-12-25, 18:00:** "B (woken in time); how often: DEPENDS ON THE AREA (data per
region, not one night in four everywhere); warning line on the rest screen: yes; peaceful visitors: yes, later."
The numbers per region in `visitors.ron` are ours (1 to 12 of a hundred hours; no source has them), owner to confirm.

## Not built

- Level-up on rest (no levelling yet); "until healed"; other actors' stats while the player waits.
- Per-cell no-sleep (Morrowind `RESTING_IS_ILLEGAL`): `RestPlace` is the input, nothing feeds it because the running
  game does not know the player's cell.
- Lie down first, then the menu (IN3b sequencing).
