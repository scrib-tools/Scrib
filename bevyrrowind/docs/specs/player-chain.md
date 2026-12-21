# The player chain

Owner decision, 2026-12-21: the next thing that counts as finished is the player chain, a fixed list of what a player can do, valid
anywhere in the game. It is a list of systems, never a place. A row is done only after the owner's look and a yes; the place is only
where the owner tests (Seyda Neen is a test bench, not a scope). Work is ordered by where the chain breaks first. The owner runs the
list as yes/no questions at the end.

State words: **confirmed** (the owner said yes in the game), **built, not looked at** (runs in the game app, no owner look yet),
**partly** (some of it runs or was confirmed), **cannot be done** (no way for the player to do it). Truth taken from the code of
2026-12-21 (branch `fix/swash-port`, gameplay files equal `main`), not from the docs.

## 1. The chain

| # | Can the player ... | State today | Evidence | Missing |
|---|---|---|---|---|
| 1 | Start the game from the main menu (Continue, New game, Load, Options, Quit)? | confirmed, look crude | `mw_exterior_bevy/src/main_menu.rs:423,437`; MM-1 (follow-up: look not OpenMW), LK-1/LK-2 issues; 2.2 | OpenMW-exact look pass (L3-L7); no Credits |
| 2 | Press New game and begin a fresh game? | partly | `main_menu.rs:423` (`apply_baseline`, then Loading); start = outside the Census Office door (`apps/bevyrrowind/src/main.rs:1367-1417`); `mw_stats/src/init.rs:363` `player_start_ops` | Starts a fixed `player` record, no boat, papers or intro; no new-game video wired to a story beat |
| 3 | Make a character: race, class, name, birthsign? | cannot be done | no screen in `sf_ui_screens/src`; ROADMAP 2.x line 107 "not in Phase 2"; the stats side exists (`Chargen` ops in `mw_stats`, `stats-adapter.md` chargen bonuses) | The whole creation flow and its screens; owner design needed |
| 4 | Walk and run in third person? | partly | PL-1 confirmed, PL-10/PL-11 confirmed; PL-7 partly, PL-6, WALK-0 awaiting; `mw_controls_bevy/src/lib.rs` (no walk binding); 2.1e | No walk key or toggle, so only jog and sprint; locomotion rebuild open (3.4c) |
| 5 | Switch to first person and move, look and act? | built, not looked at | Tab binding `mw_controls_bevy/src/lib.rs`; FP-1, FP-1b, FP-2 awaiting; FP-4 mixed, FP-5 run 1 failed on look (hands, camera feel) | Camera feel and arms rework; 3.4b |
| 6 | Enter and leave a building through a door? | confirmed (2026-11-17) | DR-5 confirmed; AU-5/IN-33 q1-q2 confirmed; IN-33 q3-q5 and RG-1 (no pop-in after the fade) awaiting | Swing-door extras; RG-1 look |
| 7 | Talk to an NPC (topics, persuasion, greetings, voice)? | confirmed, with gaps | DJ-1 confirmed, DJ-15 pass; DJ-2 awaiting; DJ-11 and DJ-7 failed (BG-129..131, BG-134 open); 2.4 | Quick replies only on first greeting, unaffordable options not greyed, barks silent |
| 8 | Take a quest, follow it in the journal, finish it? | partly | DJ-1: Fargoth's Ring, journal J, Finished tab, confirmed 2026-10-25 using a dev key (Shift+U gives the ring); `dialogue/local_scripts.rs` (object scripts run, DQ-5b1) | Only one quest looked at; real route (find the ring in the barrel) IV-1 partly; no quest HUD pointer; one more quest must be walked through to call this done |
| 9 | Fight in melee (light, heavy, dodge, lock-on)? | partly | CB-6, CB-10, CB-3c, CB-17a, CB-20, CB-23 confirmed; CB-1r (swing feel) failed (BG-137, BG-124); CB-5, CB-5b, CB-7 awaiting; 3.5 | Swing feel gate failed; first-person melee not looked at; sparring partner tactics not looked at |
| 10 | Block and parry? | partly | CB-3a confirmed; CB-3b partly (guard loop jumps, stamina refill too fast to test the break); `mw_player_bevy/src/defense.rs` | Guard clip loop; parry not in the player's reach checks |
| 11 | Shoot a bow or throw a weapon? | cannot be done | no projectile source in `sf_combat` or `mw_player_bevy`; lane rows C8a, C8b open (`docs/roadmaps/combat.md` Stage 5); CB-12 not written | Projectiles, draw and aim, ranged hit rules |
| 12 | Cast a spell? | cannot be done | rules exist (`mw_rpg_bevy/src/cast.rs`, `CastRequest` line 60), but the only sender is the dev console command (`cast.rs:194-227`); no cast key in `mw_controls_bevy`; no spell window (`ui-adapter.md` Parity audit "Magic, Stats: none") | Cast input, spell choice and menu, HUD spell icon, cast clips, projectile/area delivery; owner brainstorm first |
| 13 | Die and reload from the death screen? | built, not looked at | CB-24 awaiting (scene `level-sparring`); `sf_ui_screens/src/death_screen.rs`; `specs/player-death.md`; IN-DEAD partial, its three bugs fixed headless (BG-342..344) | Owner look |
| 14 | Loot a body and a container? | partly | IV-2 container confirmed with follow-up; IN-LOOT awaiting; `mw_rpg_bevy/src/body_loot.rs`; IN-38b3 spill pass | Ownership and theft prompts, container weight and locks (2.1); Dispose of Corpse |
| 15 | Equip, wear and use items (weapons, armour, potions, food, drop)? | confirmed | INV-W1..W5, INV-C1/C2, INV-P1, INV-4, INV-5 confirmed 2026-12-16; INV-7 passed; INV-3 awaiting; 2.2c | Reading books and scrolls, eating an ingredient with an effect not tried, taking a dropped item back not tried |
| 16 | Trade with a merchant and use a service (training, travel)? | built, not looked at | PUI-SV3 (barter), PUI-SV4 (training), TV-1 (travel) all awaiting; `mw_rpg_bevy/src/dialogue/{trade_screen,service_list_screen,travel}.rs`; headless proof over the real install; 2.7 | Repair, spell merchants, spellmaking, enchanting, alchemy not built |
| 17 | Read the map and travel (open a map, see where I am, fast travel)? | travel yes, map no | Travel: TV-1 awaiting. Map: `sf_map_bevy` has no user in the game (workspace entry only), no `MapScreen` in `sf_ui_screens`; the `ShowMap` script call has no reader (`dialogue/crime_hooks.rs:294`); `docs/roadmaps/travel.md` MAP1-MAP3c | Map screen, bake wiring, reveal in play, pins, compass; `map-in-hand.md` look |
| 18 | Change settings (graphics, audio, controls) and see them applied? | partly | Pages Audio, Interface, Gameplay, Graphics (`bevyrrowind/base/ui/options.ron`, `bevyrrowind/base/l10n/en/bevyrrowind.ftl` `set-page-*`); readers: audio (`sf_audio_bevy/src/settings.rs`), combat assists (`sf_combat_bevy/src/settings.rs`), interface rows (`mw_rpg_bevy/src/player_options.rs`), graphics presets; rebinding applies at once (`mw_controls_bevy/src/lib.rs` header), opened by `pause_menu.rs:389`; PM-1, OP-1, MF-1 confirmed; KM-1 awaiting | No display page (resolution, window mode, vsync); no Apply/Revert (MF-5); some graphics rows only after restart (not checked in this pass) |
| 19 | Play the whole thing with a gamepad? | partly | Pad bindings for move, look, jump, use, dodge, attack, guard, lock-on, sneak, view (`mw_controls_bevy/src/lib.rs` header); menus on d-pad focus (`sf_ui_bevy/src/lib.rs:211`); KM-1 awaiting; BG-46 (gamepad on every screen) open; CB-20 rumble not said | No pad zoom, ready weapon, cast, map, journal, rest; per-screen pad parity unproven |
| 20 | Save, quit, start again, load, and find the world as I left it? | partly | SV-1, SV-2, MM-1 confirmed (2026-10-30 / 2026-11-11, thumbnails missing); `docs/wiki/engine/saves.md`; since then new saved parts: dead actors, drops, containers (IN-15 pass; IN-DEAD, INV-4 partly; AI-15 awaiting) | No exit save, no thumbnails, no place label (2.5); autosave policy unset in the game; a full "leave, come back" round with today's parts not looked at |

## 2. Where it breaks, in order

The first break is step 3, but the work that unblocks the most steps comes first in each group. Each item names its row and spec.

1. **Character creation (step 3, with 2).** Race, class, birthsign, name, appearance; the new game then starts from the result, not
   from the stored `player` record. No ROADMAP row (2.x says "not in Phase 2"). Spec: none; stats side in `stats.md` and
   `stats-adapter.md` (chargen ops built). **Needs the owner's design first** (what is chosen, how it looks, how it starts; the
   parametric-human base plugs in here, parked).
2. **Walk input (step 4).** Walk hold or toggle, analog stick picks walk or jog. Row 2.1e, spec `action.md`. No owner input needed.
3. **Cast a spell (step 12).** Cast input, spell choice, spell window, HUD spell, cast clip, delivery. Rows 2.7 "A5b cast input + HUD
   spell" and combat C8d; specs `effects.md`, `combat-delivery.md`, `ui-adapter.md` U-P6, U-P8. **Needs the owner's brainstorm first**
   (magic is open-ended: modders build their own).
4. **Shoot (step 11).** Projectile source, draw and aim, ranged hit rules. Rows C8a and C8b in the combat lane roadmap (3.5);
   specs `combat-delivery.md`, `combat.md`. Aim style (crosshair, over the shoulder, lock) is the owner's call; the rest follows
   the industry standard.
5. **See and use stats and spells (steps 9, 12, 15).** A stats and skills window, a magic window. No ROADMAP row; `ui-adapter.md`
   U-P6, U-P7. Level-up screen exists (LV-1 awaiting).
6. **Map screen (step 17).** Wire `sf_map_bevy` into the game, bake, screen, reveal, pins. No ROADMAP row; lane rows MAP2b, MAP3a-c,
   MAP5 in `docs/roadmaps/travel.md`; specs `map.md`, `map-in-hand.md`, `ui-adapter.md` "Map (MAP5)". The look (a map in the hand
   or a full screen) was answered in `map-in-hand.md`; confirm with the owner before the build.
7. **Settings completeness (step 18).** Display page (resolution, window mode, vsync) and Apply/Revert. Row 2.2b (S3, MF-5); spec
   `menus.md` section 7. No owner input.
8. **Gamepad parity (step 19).** Pad bindings for zoom, ready weapon, cast, map, journal, rest; every screen reachable by pad.
   Rows 2.1b, 2.2, BG-46; spec `ui-adapter.md` U-P5. Waits on 3 and 6 for the cast and map buttons.
9. **Services beyond barter, training and travel (step 16).** Repair, spell merchants, spellmaking, enchanting, alchemy. Row 2.7;
   specs `services.md`, `crafting.md`. Spell merchants wait on 3.
10. **Saves round trip (step 20).** Exit save, thumbnails, place label, autosave policy; then one owner pass of "leave, come back"
    with every saved part. Row 2.5; spec `save.md`. No owner input.
11. **Quests and dialogue gaps (steps 7, 8).** BG-129..131, BG-134 and one more quest walked end to end in the game; quest tracking
    on the HUD. Row 2.4; specs `quests.md`, `dialogue-quests.md` lane.
12. **Feel (steps 5, 9, 10).** First-person arms and camera, swing feel gate, guard loop, locomotion rebuild. Rows 3.4b, 3.5, 3.4c.
    Clips come from packs and Morrowind's own, so some of this waits on animation.

## 3. Checks already waiting that belong to the chain

At most about 8 per sitting. Grouped by step, IDs and scene names only; the launch brief for each is printed by
`owner_launch.sh --brief`.

| Step | Awaiting check IDs | Scene or view |
|---|---|---|
| 7 Talk | DJ-2, UI-1 | `view "Seyda Neen"`; `--open-ui message` |
| 9 Melee | CB-5, CB-5b, CB-7 | `level-arena`, `level-sparring` |
| 13 Die | CB-24 (and re-look IN-DEAD) | `level-sparring` |
| 14 Loot | IN-LOOT | `level-sparring` |
| 15 Items | INV-3, UI-2 | `level-inventory` |
| 15/9 Stats | LV-1, SK-1 | `level-sparring` (panel tabs Level up, skills) |
| 16 Trade, services | PUI-SV3, PUI-SV4, TV-1 | `view "Seyda Neen, Arrille's Tradehouse"`, `view "Balmora, Fighters Guild"`, `view "Seyda Neen"` (strider) |
| 5 First person | FP-1, FP-1b, FP-2 | `level-arena`, `flip viewmodel` |
| 6 Doors | IN-33 q3-q5, RG-1 | door scenes |
| 4 Walk | PL-6, WALK-0 | locomotion scene |
| 18, 19 Settings, pad | KM-1 | `view "Seyda Neen"`, F10 |
| 20 Rest and time | IN-REST, IN-REST-2 | `level-pose-lab` |

Failed and re-looked rather than waiting: CB-1r, DJ-7, DJ-11, FP-5. Suggested first sitting (8): CB-24, IN-LOOT, PUI-SV3, PUI-SV4,
TV-1, LV-1, SK-1, KM-1.

## 4. Not in the chain

Single quests and scripts that break one by one are the background port lane (rows 2.4, 2.7, `docs/roadmaps/dialogue-quests.md`).
World generation, co-op, ray tracing and ships are parked. Water, sky and weather work goes on in its own lane and does not enter this
list.
