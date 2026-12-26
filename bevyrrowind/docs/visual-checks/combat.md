# Visual checks: combat

Open visual checks: melee combat (CB-*; superfargoth `docs/specs/combat.md`, `docs/specs/combat-adapter.md`). Index and how-to:
[`../visual-checks.md`](../visual-checks.md).

## Combat arena (`levels/arena.ron`, scene `level-arena`)

40 m floor; the player starts 3 m in front of a training dummy (Fargoth, scaffold `TrainingDummy`: never moves or attacks, health 100,
refills at 0); a second dummy 10 m to the left; a 1 m ledge. Cameras `behind`, `chain` (side view). Each hit on a dummy is logged
(`training dummy: hit N <tier> from the <side>, health h/100`).



### CB-1 re-check (CB-1r): the swing feel gate: Morrowind swings, step-in, hit feel, both views (anim C4, combat C4w, C29, C-G)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): FAIL on Q2.** Q1 yes (they read as attacks, but Morrowind's swings look poor: replace later); Q2 the step-in is a slide (BG-137, BG-123 not fixed); Q3 yes; Q4 yes. Hits still miss up close (BG-124 reopened).
- `owner_launch.sh scene level-sparring --sound` (10:00, clear; camera `behind`; F to draw). **Scene kit (TK-8):** the top line is
  the scene's only text; **Insert** (pad L3+R3) opens the panel, Esc closes it: tabs Fight (next move, knockdown blow, hit
  feel, sword clips, view readout), Armour (dummy armour, poise pools, dummy poise, my armour, my load), Bars (boss, poise meter) and
  Checks (this sitting's questions, Yes / No / Skip + a note, saved to `scene-verdicts.toml`). Quick keys with the panel closed:
  Alt+5 next move, Alt+6 knockdown blow, Alt+7 dummy armour, Alt+8 my armour, Alt+9 poise pools; each change shows a toast.
  **Tab** view; LMB light x3, R heavy x2. The old letter keys (K N L U M J I V Z) are gone.
  Tunables `mw.combat.clips.*` (rates, cancels, step-in) live in the console `set` / dev panel. Ask every question in third, then first person.
- (1) Does each swing (light chain, heavy) read as a real attack, and is the retimed set (K) better than raw? (2) Started a step too far,
  does the swing step in and connect, never shoving through the dummy or sliding? (3) Does the dummy react as the blade arrives, and does a
  hit feel like a hit (N off for contrast; the armour or flesh sound)? (4) Is LMB x3 a fluent chain with no stall between swings? (5) Fight
  tab, Particle effects on: does a swing into the grey wall (stone), the white post (wood), the dark box (metal) and the orange box (nothing
  named; both 6 m behind the start, to its left) each throw up what fits, where the blade meets it?
- Reachable: `mw_exterior_bevy` `real_install_the_sparring_gate_is_reachable` (level, dummies, the iron longsword the blade
  was measured on, hit sounds, the dummy's armour materials, partner reach) + `mw_bake`
  `the_sword_sheet_plays_morrowind_swings_cooked_from_their_keys`; on the baked clips `swing_contact_tests`
  `every_in_window_overlap_lands_both_ways` and `the_step_in_closes_only_the_gap_beyond_the_blade`. First fight (owner
  2026-12-01): **FAIL**: Q4 chain OK; Q2 the player slid forward during attacks (BG-123); Q3 hits often not registered both
  ways (BG-124); Q1 not answered. Scene overlay judged unusable (BG-125).
- **Fix built, awaiting owner (re-ask 2026-12-01).** What changed: the hit test now uses the drawn sword's real blade (it
  stuck out sideways from the hand) and checks fast and grazing swings finely; the partner only swings when its blade can
  reach you (1.4 m); the step-in only closes the distance your blade can't reach (each swing kind its own) and at most a
  short step at about walking pace (was up to 0.75 m at 2.4 m/s). A swing started from well out of reach now falls short.
  Same launch and keys; this fix needs no re-bake (the sheet cooks at load). Ask in third, then first person:
  (1) Do your swings land on the partner whenever the blade visibly meets it, and only then? (2) Do the partner's swings
  hit you whenever its blade visibly meets you? (3) Started a step or so away, is the forward glide gone, leaving at most one short
  step in (the feet may still slip a little over it: foot planting is a later fix, BG-137)? (4) Does the reach feel right: in range you hit without stepping, out of range you fall
  short rather than lunge?

### CB-10: Heavy armour shrugs off light hits; poise breaks into a stagger (C3a, C3a-mw)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): PASS** (1-4 yes: heavy shrugs then breaks, bare flinches, off = every hit staggers and on is better, recovers).
- Same launch and sitting as CB-1r (`level-sparring`, 10:00, clear, camera `behind`, F to draw). Panel rows (Armour tab; TK-8): **Dummy armour**, the
  sparring dummy's armour (own: none on Fargoth / bare / full heavy), **Poise pools** on/off for everyone; the Dummy poise readout shows its
  poise (current/max: bare 40 + a tenth of Strength + Endurance, full heavy 60 more) and confirms each press. Ask every question in third, then first person (Tab).
- (1) Dummy armour full heavy: do light swings land (sound, hit feel) without staggering the dummy, until a run of hits breaks it into a
  clear stagger? (2) Dummy armour bare: does it flinch on almost every hit? (3) Poise pools off: does every hit stagger as before poise, and is "on" the
  better fight? (4) After a break, does the dummy recover and shrug again a moment later (not stagger-locked)?
- Reachable: `mw_exterior_bevy` `the_poise_keys_switch_the_override_and_the_line_confirms_each` (keys, line) + `mw_player_bevy`
  `the_poise_override_dresses_sparring_dummies_and_switches_pools_off` (bare 40 / heavy 100 before attributes, refill, off = no pool)
  + `real_install_the_sparring_gate_is_reachable` (the real dummy's outfit gives a pool). Status: awaiting owner (2026-12-01).

### CB-3c: Knockdown and get-up; backstep (C2c)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): FAIL on Q1.** Q1 a ~2 s lag between the blow and lying on the ground, for the player and NPCs (BG-167; log: `no physics layer: the down clip plays`, back up 2.7 s after the blow); Q2 yes (blows pass, roll out of the get-up); Q3 works, but the backstep clip looks awful (animation pass later).
- Bake first (`bevyrrowind bake`: new knockdown and backstep slots). Same sitting as CB-1r (`level-sparring`, 10:00, clear, camera
  `behind`, F to draw); stand in the partner's reach. **Knockdown blow armed** (Fight tab, Alt+6) arms it (the switch reads ON, back to OFF
  once it lands); **Shift** tapped with no direction backsteps, with a direction rolls. Ask every question in third, then first person (Tab).
- (1) I, then take the partner's next blow unguarded: does the player fall (Morrowind's knockdown clip), stay down a moment and get up
  on its own, with no pop or slide? (2) While you are down and getting up, do the partner's blows pass without hitting you (the player's protection; an enemy
  that lies can be struck since 2026-12-26), and can a Shift press roll out of the get-up? (3) Does a neutral Shift tap step back out of a swing, quick and short, facing the partner?
- Reachable: `mw_exterior_bevy` `the_knockdown_key_arms_the_blow_and_the_line_confirms_each` + `mw_player_bevy`
  `the_armed_knockdown_blow_lands_once_then_disarms`, `a_knocked_down_fighter_is_held_until_the_physics_layer_hands_it_back`,
  `a_neutral_dodge_tap_backsteps_and_a_directed_one_rolls` + `mw_bake` `the_sword_knockdown_and_backstep_play_baked_clips`. No physics
  layer takes the player's body yet (combat-adapter.md "As built C2c2": the layers need a walker's mover), so the fall is the clip alone. Status: awaiting owner (2026-12-01).
- **Verdict 2026-12-01 night (exe main 1bb3fbec, level-sparring): PASS (Q1 re-check).** "I fall right away (like a slump), lie down a few moments and get back up"; log: every knockdown `taken by the physics layer`, Delirium down 1.8-3.3 s, gets up with `Knockout@tail`.
- **Re-check after BG-168 (2026-12-01 night):** Delirium now takes the player's and the partner's knockdowns. Same steps; Q1 becomes: does
  the body fall at once along the blow (physical, no ~2 s lag), lie a moment, then get up with no pop or slide where it landed? Log:
  `delirium: took over ... knockdown` then `handed back (Fallen)`, never `no physics layer`. Reachable: `mw_delirium_bevy`
  `hand_back_places_the_action_body`, sparring `a_knocked_down_fighter_is_held_until_the_physics_layer_hands_it_back` (asked placed).

### CB-17a: Townspeople to strike: flinch, knockdown, death (C17a)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): FAIL on Q2.** Q1 yes (they flinch); Q2 they fall, but ~2 s after the hit (BG-167); Q3 yes (die and stay a corpse); Q4 no visible difference, unsure.
- Same sitting as CB-1r (`level-sparring`, 10:00, clear, camera `behind`). Two townspeople stand 4 m east of the start; F to draw
  near them makes them fighters (they never strike back: no AI yet). **Knockdown blow armed** (Alt+6) arms it, now also for them (switch
  reads ON, back to OFF once it lands). Ask every question in third, then first person (Tab): one townsperson each.
- (1) A light hit: does the townsperson flinch toward the side it was hit from, then stand again? (2) Knockdown blow armed, then hit: does it fall
  (Morrowind's knockdown clip), stay down a moment and get up on its own, with no pop or slide? (3) Keep hitting: does it die (fall
  into the death, then go limp) and stay a corpse where it fell? (4) Sheathe and walk ~10 m away: after ~5 s, does the living one
  go back to standing on its own, with no pop?
- Reachable: `mw_exterior_bevy` `real_install_the_townspeople_to_strike_are_reachable` (both records are `NPC_` level actors within
  the 6 m promote radius of the start, dressed) + `mw_player_bevy` `tests_npc` (promoted, struck, reaction next tick, dies via the
  walkers' Kill; the armed knockdown blow on a fighter; demoted after 5 s). The death is the knockdown fall, then the walkers' death
  pose and limp ragdoll (not Delirium's fall: it takes only walkers). Status: awaiting owner (2026-12-01).
- **Verdict 2026-12-01 night (exe main 1bb3fbec): PASS (Q2, Q3 re-check).** "They fall down as well", "they die die"; log: knockdowns at 30 N·s taken, the death `died, its body the physics layer's`, `lies dead, pose frozen` 3.2 s later. Q4 not re-asked (unchanged).
- **Re-check after BG-168 (2026-12-01 night):** Q2 and Q3 again: the fall and the death are now Delirium's (a fall along the blow at
  once; a death sags, falls and goes still, no limp ragdoll on top). Reachable: `tests_npc`
  `a_fighter_death_taken_by_the_layer_leaves_no_limp_ragdoll`.

### CB-21: Heavy hits make the body give physically (physics stagger, AN41a)
- **Verdict 2026-12-02 ~00:00 (exe wt/hit-detect 8615c82b, level-sparring): FAIL.** Owner: "the characters are not pushed from the hit of the weapon. The delirium has barely any effect when it should be physical." Log: 2 stagger requests all session (Large only), none Medium. BG-175; also BG-173 (hurt limbs bent, not the visible pose), BG-174 (reach, swing angle, combat camera). Not re-tested until BG-175 is reviewed.
- Scene `level-sparring` (10:00, clear, camera `behind`), F to draw, poise pools off (Armour tab, Alt+9) so every hit reacts at its
  tier. Strike the sparring partner or a townsperson: light x3 (the third, the chop, is a Medium hit), heavy x2 (the second is
  Large). Live switch: Stagger tab (kit rows, see below) "Large hit stagger" / "Medium hit stagger" sliders, 0 = the stagger clip
  alone (today's look), the toast confirms each change. Third person, from 2-4 m.
- (1) On the chop and the heavies, does the upper body give along the blow while the stagger plays, then come back to the clip with
  no pop? (2) Do the feet stay planted and the stagger's steps and timing look unchanged? (3) Is it better than with the slider at 0?
  (4) Is the give too floppy (arms hanging) or too stiff?
- Reachable: `mw_delirium_bevy/tests/tint_hit.rs` (a fighter on the real skeleton: a Large hit -> one request -> a pooled
  Delirium body -> shown on the upper body, 8.7 deg at most off the clip, ends after 0.7 s; intensity 0: nothing) + `mw_player_bevy`
  `hit_tint` tests (Medium/Large ask, the store's value reaches the trigger); the sword sheet's chop is Medium, heavy2 Large
  (`mw_combat/data/movesets/sword_1h.ron`); the partner (`fargoth`) and the townspeople (`vodunius nuccius`, `elone`) are `NPC_`
  records (a beast race would play the fallback kick instead). Not run in the game yet.
  Kit rows (to add to `levels/sparring.kit.ron` with the sparring lab merge, row count +2): `( name: "Stagger", rows: [
  Slider( id: "stagger_large", label: "Large hit stagger", tunable: "mw.tint.large.intensity", min: 0, max: 1, step: 0.1 ),
  Slider( id: "stagger_medium", label: "Medium hit stagger", tunable: "mw.tint.medium.intensity", min: 0, max: 1, step: 0.1 ) ])`.
  Status: FAIL; superseded by CB-22 (Delirium v2, 2026-12-03).

### CB-22: Every blow pushes the body through Delirium (Delirium v2, BG-175)
- Scene `level-sparring` (10:00, clear, camera `behind`), F to draw, Armour tab: Poise pools off (Alt+9). Strike the sparring partner:
  light x3, heavy x2, from 2-4 m, third person. Live switch: kit tab "Push", slider "Hit push" (0 = the reaction clip alone, the look
  before; 1 = Delirium), "Push per blow" (N s at average strength); the toast confirms each change.
- Built: every landed, unguarded blow carries the rules' push (Strength, weapon, the defender's Agility and stamina; lights ~35 N s,
  heavies 52-63 at average stats) onto Delirium's partial ragdoll at the struck part; at Delirium's hard hit (50 N s) the whole body
  goes to Delirium with its melee answer (flinch or balance steps), then back to the clip. Spec `docs/specs/delirium-reactions.md`.
- (1) Does every light blow shove the upper body along the blow, then bring it back to its stance with no pop? (2) Do the heavies
  throw the whole body into physics (stagger steps, catching its balance or falling), then back to fighting cleanly? (3) Better than
  Hit push 0? (4) Too weak or too strong?
- Reachable: `mw_delirium_bevy/tests/tint_hit.rs` (real skeleton: a 35 N s blow -> one request -> pooled Delirium body, upper body
  gives, ends; 70 N s -> the takeover holds the fighter; scale 0: nothing), `mw_player_bevy` `hit_tint` tests (every tier asks, the
  store's scale reaches it), `mw_combat` push tests. Log lines: `hit push: N N·s asked`, `delirium: tint on .. took N N·s on <part>`,
  `delirium: tint on .. broke (..): promoted`. Status: FAIL (owner 2026-12-03): no light blow ever shows a reaction and Hit push makes no difference on lights (BG-195); heavies take the whole body but the reaction is not in line with the swing, needs tuning (BG-196). (2026-12-03).

### CB-23: Bodies fall and land on the real world (Delirium v2 D4)
- Scene `level-sparring` (10:00, clear, camera `behind`), F to draw, Armour tab: Poise pools off (Alt+9). Walk east to the two
  townspeople: the first stands on a 0.4 m blue ledge (walk up from the west), the second before a grey wall. Strike each from the
  west: heavies (R), and once each the knockdown blow (arm it in the kit: Alt+6, "Knockdown blow armed", then hit).
- Built: a body Delirium takes now collides with the world's own collision around it (ledges, walls, steps, terrain) instead of an
  invisible flat floor at its feet. Spec `docs/specs/delirium-reactions.md` D4.
- (1) Knocked off the ledge, does the townsperson fall to the floor below and lie on it (not hovering at the ledge's height, not
  sinking)? (2) Struck into the wall, does the body stop against it and slide or fall along it (no arm or head through it)? (3) Do
  both get up where they landed, standing on the floor (not in the air, not in the wall)?
- Reachable: `mw_exterior_bevy` `sparring_lab` `the_townspeople_stand_by_a_ledge_and_a_wall_the_ground_query_sees` (the level's
  collision as the game inserts it; the takeover's query finds the ledge top, its edge 0.5 m behind townsperson-1, the wall 0.75 m behind
  townsperson-2), `mw_delirium_bevy/tests/tint_hit.rs` (real skeleton: knockdown off a 0.5 m step, patch adopted, placed on the lower
  ground; a stagger adopts its patch), `mw_delirium` `takeover_real_install` (step, wall). Log line: `delirium: <e> on the real
  ground: N triangles, floor ±z m`. Status: PASS (owner 2026-12-03): bodies don't pass through walls or floors. Reactions to heavies need tuning (BG-196). Knockdown key in the old text was wrong (I = inventory; it is Alt+6). (2026-12-04).

### CB-19: Roll by armour weight (C27)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): FAIL.** Q1 the roll gets shorter and slower up to bonemold, but ebony allows no roll either (BG-169); Q2 owner: the heaviest sets should still roll, a Souls fat roll, from Strength against armour weight, never no roll (DECISIONS 2026-12-01); Q3 no difference: staggered by everything in ebony (BG-170).
- Bake first (`bevyrrowind bake`: new `dodge.roll.mid` / `.heavy` slots). Same sitting as CB-1r (`level-sparring`, 10:00, clear,
  camera `behind`, F to draw). **My armour** cycles the player's armour through real full sets: own / bare / glass / bonemold / ebony /
  daedric (Armour tab "My armour", Alt+8); the My load readout shows its worn weight and the roll class ("light / medium / heavy / over roll") and confirms each press.
  Numbers only: the body keeps its look. Ask every question in third, then first person (Tab).
- (1) Mash Shift with a direction in glass, then bonemold, then ebony: is the roll shorter and slower to recover at each step, each
  still worth using? (2) Daedric ("over roll"): Shift does nothing (no roll, no backstep); is that a fair price for the heaviest
  set? (3) In ebony, do the partner's light blows land without staggering you, where bare they stagger you at once?
- Reachable: `mw_exterior_bevy` `the_player_armour_key_cycles_the_sets_and_the_line_confirms_each` (key, line) +
  `real_install_the_player_armour_sets_are_reachable` (every id an armour record; 45 / 81.4 / 206 / 309; light / medium / heavy / over
  at Strength 50) + `mw_player_bevy` `the_player_armour_override_dresses_the_player_and_sets_its_load` (pieces, weight, load class,
  refill). The class depends on the player's Strength; the line shows the live one. Status: awaiting owner (2026-12-01).

### CB-18: Enemy health bars: target bar with damage trail, boss bar, poise meter (C30)
- **Verdict 2026-12-01 evening (exe main 7406906a, level-sparring): PASS on Q1-Q2** (damage chunk lingers then drains; bar fades); Q3-Q4 not tested (panel not clickable, BG-128).
- Same sitting as CB-1r (`level-sparring`, 10:00, clear, camera `behind`, F to draw). Panel rows (Bars tab): **Partner is a boss** marks the
  sparring partner as a boss (its bar moves to the bottom with a name), **Poise meter** turns the poise (stance) meter under the bars on and
  off; the line confirms each press. MMB locks (third person; first person has no lock: hit or swing at it). Ask every question in
  third, then first person (Tab).
- (1) Hitting the partner, does the bar over its head show how much each hit took (a pale chunk that lingers, then drains)? (2) Stop
  hitting (unlocked): does the bar go away a few seconds later, fading, in both views? (3) Partner is a boss: does the boss bar at the bottom read
  at a glance, with no second bar over its head? (4) Poise meter on: can you tell a poise break is close from the meter?
- Reachable: `mw_player_bevy` `the_sparring_partner_can_be_locked_hit_and_marked_a_boss` (the game's combat setup: the lock key
  locks the partner and the bars show it, a player hit shows it, the boss mark gives the named boss bar and no target bar) +
  `mw_exterior_bevy` `the_boss_and_poise_meter_keys_flip_and_the_line_confirms_each` + `sf_combat_bevy` `tests_bar_nodes` (nodes
  follow the view-model, over the enemy through the player camera). Status: awaiting owner (2026-12-01).

### CB-6: Spammable roll: press during a move rolls at once, mashing chains (roll-chain, 2026-11-25)
- Bake first (`bevyrrowind bake`: roll rate changed). `cargo dev scene level-sparring` (cameras `behind`, `side`), F11, F to draw.
- Feel for: mash Shift: rolls chain every ~0.58 s with no dead time (was ~0.9-1.3 s, presses dropped); Shift pressed during an
  attack's recovery rolls on the press, not on release; from standing, a tap still rolls on release and a hold still sprints;
  holding Shift through a roll keeps sprinting after it; the roll reads quicker (rate 1.25 -> 1.6, same ~4.5 m travel,
  i-frames 0.02-0.40 s); no pop when a roll restarts on itself.
- Tune: `mw_combat/data/movesets/sword_1h.ron` roll (`rate`, `Accept` 0.25, cancels 0.56-0.60), tunable `move.input.tap_hold_s`.
  Clip is still UAL1 `Roll` (Morrowind has none). Measurement: `mw_bake` `roll_root_travel_against_time` (ignored test).
- Status: confirmed 2026-11-25 (owner: "roll is good"). Source: gameplay-roadmaps roll-chain (`docs/research/gameplay-2026-11-25/anim-diagnosis.md` §2).

### CB-5: First-person melee with soft aim (C4 soft-aim part, 2026-11-10)
- `cargo dev scene level-arena`, F11 player, Tab to first person, F to draw. The dummy stands 3 m ahead (just at the soft-aim reach:
  step ~0.5 m closer). Keys as CB-1; Q (lock) does nothing in first person.
- Feel for: LMB swings where you look; with the dummy up to ~30 deg off the crosshair and within ~3 m the swing bends onto it in its
  first ~0.1 s (the view never turns for you); turning the mouse mid-swing doesn't drag the blade (it lands on its line, the view
  leaves the arms); locked in third person then Tab: the lock (dot) goes. Third person unlocked: swings bend onto a near dummy too.
- Tune: `LockConfig::soft` (reach, cone, window; `sf_combat_bevy`), the sheet's `Turn`/`NoTurn` windows (`sword_1h.ron`).
- Known gaps: the body faces the stick, not the view, while walking (an attack snaps it to the view); no view-model arms (FP-2);
  look limits during a swing: CB-5b. Status: awaiting owner.

### CB-5b: First-person attack look limits (C4b, 2026-11-10)
- As CB-5 (`level-arena`, F11, Tab, F). Run it twice: view model off (default) and on (dev console `on viewmodel`).
- Feel for: LMB, then whip the mouse sideways: the view stops ~45 deg off the body (soft, eased in ~0.1 s, no snap) and the arms
  and blade stay on screen; up/down stops at ~-45 / +20 deg; the stop lifts as the swing's recovery starts (light1 ~0.57 s) and
  the view moves on without a jump; chained lights move the stop to each new swing; a roll (Space) never limits; Tab to third
  person: no limits. With the view model on the arms draw ~1.24x larger: judge whether 45 / -45..20 still frames them.
- Tune: `look` per attack in `sword_1h.ron` (yaw, pitch, ease); default off if it feels like a wall. Status: awaiting owner.


### CB-3b: Guard in both views; guard break (C2b, 2026-11-10)
- Bake first (`bevyrrowind bake`: new slots `guard.sword_1h.{raise,idle,break}`). `cargo dev scene level-sparring` (cameras `behind`,
  `side`), F11, F to draw, then hold right mouse (or L1): the guard (UAL2 Sword_Block raise into a crouched hold). Third person, then
  Tab to first person, view model off and `on viewmodel`.
- Feel for: guard up within ~4 frames, the hold pose steady while held (loop seam: no pop), down on release. Facing the dummy its
  hits are guarded: hit-stop, no reaction, health -3.5 (not -10), stamina bar dips ~13 then refills at half rate; turn your back or
  side past ~80 deg: a normal hit. Third person the guard turns to the stick or faces a lock; first person the body follows the
  mouse at 360 deg/s (a fast flick leads, the guard catches up), pitch held to -45..20 like attacks. Drain stamina (roll, attack)
  then block: the guard breaks (UAL2 Idle_Shield_Break), and still held, comes back up after it. Sheathed: right mouse does nothing.
- Tune: `mw_combat/data/movesets/sword_1h.ron` `guard` (raise, arc, Turn rate, look), hit rows `guard_damage`, `mw_combat`
  `GUARD_ABSORB` / `GUARD_STABILITY`; clips in `bevyrrowind/base/animation/sources.ron`. Known gaps: no guard-hit recoil clip (an
  Additive flinch, not wired to the avatar's hit springs yet), no guard walk (stationary), no HUD guard cue.
- Owner 2026-11-12: **partial**. The held guard is a looping clip that visibly jumps (not a still hold); stamina refills too fast to
  test the guard break. Clips judged poor overall (Quaternius): regenerate (3.8 clip factory). Break not yet judged.


## CB-20 Fat roll, sprint on press, rumble (scene `level-sparring`, 2026-12-17)

Needs a bake first (two new clip slots). Panel: Armour tab, "My armour" (glass = light, bonemold = medium, ebony = heavy, daedric = over); "My load" names the roll.

1. Does Shift sprint at once when you run, and does a quick tap still roll, also locked on and from a crouch without standing up first?
2. Are the four rolls clearly different, daedric dropping on its back and slow to get up?
3. Pad: a thud when the daedric body hits the ground, a lighter one in ebony, none in glass and bonemold?

Reachable: `mw_combat` `tests::roll::the_sword_rolls_by_load_class`; `sf_action_bevy` `sneak_tests::`; `mw_exterior_bevy` `real_install_the_sparring_gate_is_reachable` (real sets and classes).

### CB-24: The player's death and the way back (player death D1)
- Scene `level-sparring` (10:00, clear, camera `behind`). Make one manual save first (Esc, Save). Then in the kit panel switch on
  "Next hit on me is lethal" (no key), draw the sword (F) and let the sparring partner hit you.
- Built: the hit kills for real; input locks, the camera shows the body in third person (try it from first person too), after a
  short beat the screen fades to a death screen: Load the most recent save (names the save), Choose a save, Main menu. Loading puts
  you back alive and in control. No save works while dead. Spec `docs/specs/player-death.md`.
- (1) Does the body fall and the view go to third person without the controls moving anything?
- (2) Does the screen wait for you (no countdown) with the entries readable, the first one naming your save?
- (3) After Load the most recent save, are you alive, controllable, with the death screen gone?
- (4) Is Choose a save the usual save list, and does Back from it return to the death screen?

### SK-1: Skill gain from use (S9)
- Scene `level-sparring`, camera `behind`. Draw the sword (F) and hit the sparring partner many times; raise the guard (block) against its swings; take a few hits; run and jump for a while.
- Built: each landed hit, held blow, blow taken, second of running or swimming and jump trains its skill at OpenMW's use values; a raise shows a quiet toast "Your <skill> skill increased to N." and counts toward the level (no level-up screen yet). Reach: `mw_player_bevy` `skill_use::tests::a_scripted_fight_counts_its_skill_uses`; the scene's player carries the Morrowind sheet.
- (1) After a few dozen sword hits, does a toast say your weapon skill increased?
- (2) Does running for a minute or so raise Athletics?
- (3) Is the toast quiet (one line, not in the way)?
- Falls: walk to the yellow stairs at the west edge (x -14, z 19: 50 steps), climb to the 8 m orange deck (the 0.4 m ledge never hurts; damage starts near 5.7 m), jump off a side, repeat. Health drops on landing; a hard landing that does not knock you down trains Acrobatics. Reach: `mw_exterior_bevy` `level::sparring_lab::tests::the_fall_ledge_is_climbable_and_hurts`.
- (4) Does the stair flight climb without sticking, and does the drop take health?
- (5) After a few landings does a toast say Acrobatics increased (a knockdown landing trains nothing)?
- Sneak: hold Ctrl and stay within 7 m of the sparring partner (hostile, in sight). Only observers with a reason to watch count; a passer-by never does, so the sheathed townspeople should give nothing.
- (6) After some seconds of sneaking near the partner, does a toast say Sneak increased?

### LV-1: Level up (BG-340)
- Scene `level-sparring`, panel (Insert) tab Level up: Fill the level tally. No new key.
- Built: a full tally shows a quiet "Ready to level up" line top right and one message; Esc lists "Level up" after Resume; its screen offers the attributes (name, now -> next, xN), three picks (a fourth replaces the last), Confirm raises them and the level. The panel rows Offer in the pause menu / after sleep / after wait / Quiet mark are the data rows `level.offer.*`, `level.cue`. Reach: `mw_exterior_bevy` `level::sparring_lab::tests::the_level_up_rows_fill_the_tally_and_move_the_offer`, `pause_menu::tests::the_pause_menu_level_up_entry_opens_the_screen_and_three_picks_apply`.
- (1) After Fill, does a quiet line show top right, and is it not in the way?
- (2) Does Esc list Level up after Resume, and do three picks plus Confirm raise the picked stats and the level?
- (3) After Confirm, are the line and the entry gone?
- (4) With Offer in the pause menu off and Offer after sleep on, is the entry gone and does resting offer it instead?

### CB-7: The sparring partner duels (C6e)
- Scene `level-sparring` (10:00, clear, camera `behind`). Draw the sword (F) and fight the sparring partner 3 m ahead.
- Built: it walks in, keeps a ring while it waits its turn, strikes with lights (chained up to three) and now and then a heavy
  (more often against a raised guard), and guards or dodges some of your swings (mid skill). Tactics file
  `bevyrrowind/base/combat/tactics/sword_1h.ron`. The bout still refills you; "Next hit on me is lethal" still kills.
  Reach: `mw_player_bevy` `a_player_out_of_reach_is_closed_on_then_struck`, `a_seeded_minute_of_duel_stays_sane_and_repeats`.
- (1) Does it come to you and strike from where its swing can land (no swings at air from afar)?
- (2) Does it give you room to answer between its attacks (no non-stop pressure)?
- (3) Does it sometimes guard or dodge your swings?
- (4) Is its sidestep around you readable (not jittery)?

### CB-25: A target spell in flight (C8a)

- `bevyrrowind scene level-spell-range` (19:00, clear, camera `range`; the scene turns `magic.bolt.enabled` on, it stays off in the game).
  The player stands with a target spell readied, one townsperson 10 m ahead, a wall 3 m right of that line.
- Do: X casts straight ahead; Tab for first person (in third person your own body hides the target); turn right and cast at the wall.
  Insert: spells on/off, light radius, ball glow, and "Fill" (magicka does not come back awake; it heals the target too).
- Questions: (1) Does the spell fly from you to the target and vanish where it hits, target and wall? (2) Is the light at the
  model's middle free of glare, the model still readable? (3) Does the model face the way it flies? (4) Does its light pass over floor and wall?
- Log: `level: the player knows [..]`; a hit is `cast: <spell> flies at <n> m/s`, then `cast: <spell> ends: Character(..), lands on Some(..)`;
  the wall is `ends: World, lands on None`. `cast: .. it flies as a ball` = no model. No sound or impact yet.
- Reach: `mw_exterior_bevy` `level/known_tests.rs` with a made-up spell and target; the level's own ids (`fireball`, `vodunius nuccius`)
  only on an install (`real_install_the_ranges_spell_flies_and_its_target_lives`). Status: awaiting owner.

### WR-1: Gear that breaks in a fight (BG-395)

- `bevyrrowind scene level-gear-wear` (10:00, clear, camera `behind`; the scene turns `mw.rules.item_wear` on, it stays off in the game).
- Built: hits wear your sword, blocked blows your shield, blows you take the piece of armour they meet. At 0 the piece comes off, a message
  says so, it stays in the bag and cannot be put on again. You start in nearly worn-out iron: sword, tower shield, cuirass, helmet, boots.
- Do: draw (F), hit the partner until the sword breaks; hold right mouse until the shield breaks; then let it hit you. Open the bag and try to
  put a broken piece back on. Insert: the wear on / off. Gear that broke stays broken until the next launch.
- Expect: the sword goes after about 5 hits, the shield after about 3 blocks. A blow meets one of eight places and only three wear armour, so
  the armour takes longer. Nearly worn-out gear hits and protects like new. There is no smith: the repair is not in this scene.
- Ask (yes/no): (1) Do you notice at once that a piece broke, and which one? (2) Does it leave your hand or body cleanly, and does the fight go
  on without a hitch? (3) In the bag, is it clear why it cannot be put on? (4) With the wear off on the panel, does nothing break any more?
- Reachable (headless, made-up records under the level's ids): `mw_exterior_bevy` `gear_wear_lab_tests` (level, panel, the scene's switch, the
  gear on and in the hands, ordinary blows break all five, none goes on again); `mw_rpg_bevy` `wear_tests` (the message, the bag's refusal, the
  switch off). `real_install_the_gear_goes_on_worn_out` needs an install and has not run yet.
- Not seen by the builder: no window and no Morrowind data on that machine. Status: awaiting owner.

### CB-26: Bow, crossbow and throwing knives (C8b) (looked at 2026-12-26: passed but for BG-666 to 668)

- First `bevyrrowind bake` (each weapon's draw, hold and loose are new clip sections). Then `bevyrrowind scene level-archery` (12:00, clear, camera
  `range`; the scene turns `combat.ranged.enabled` and `magic.bolt.enabled` on, both stay off in the game). A bow and 200 arrows are equipped, a crossbow,
  200 bolts and 50 throwing knives are in the pack; townspeople stand 5, 15 and 40 m ahead, 5 m ahead on the right a wooden wall (orange) and a stone one (grey).
- Do: F draws the bow; hold LMB about a second, let go; Tab for first person; shoot at each target and at the wall. Hold RMB to aim, with and without
  LMB; lock a target (middle mouse) and aim past it with RMB. Then Insert, first row ("In hand"): the crossbow (its bolts come with
  it), click once, hold and let go; the knives, click quickly, hold and let go, also at 15 m. X casts. Insert: shooting on/off, the aiming camera (beside the body, distances, blend, first-person narrowing), drop, launch height, wait of a peaceful target, "Drink" (no key drinks yet), "Fill" (health of the living, magicka).
- Questions: (1) Bow, crossbow and knives: does what flies end where the middle of the screen was, near and at 15 m, in both views, and does the
  bow's pose hold still while the button is held? (2) Crossbow: do a click and a held aim both feel right, and is the reload (2.5 s, the ring closing
  in) the right length? (3) Knives: is the hand empty until the next one is ready, and does a quick click (half strength) against a held throw feel
  right? (4) Do the camera's ways over the shoulder, closer with RMB, and back feel right, and do the drink and the spell cast still look right?
- Log: `level: the pack holds ..`; a hit is `shot: <arrow> flies at <n> m/s, drawn to <s>, <d> damage`, then `shot: <arrow> ends: Character(..)`; the
  wall is `ends: World`. `flight: .. flies as a stick` or `.. does not load` = no model. `shot: nothing flies: ..` says why.
- New since 2026-12-24, what misses stays and can be taken (awaiting owner). Do: shoot and throw at the orange wall, straight on and along it, near and from the
  back; take one with E; F5, walk off, F9. Insert: "What misses stays in the wall" on / off, how many may lie (64).
  Ask: (a) Is it as deep in the wall as you expect? (b) Does it land without a gap, a jump or a second arrow beside it? (c) Does the prompt find the
  thin shaft, also from the side? (d) After save and load, is every one still where it was, once?
  Log: `shot: <arrow> sticks as <id>` (`falls`: in something that moves); `.. breaks: <model> has no body` = nothing to take.
- New since 2026-12-24, stone turns it away (awaiting owner; same switch). Do: shoot and throw at the grey wall, straight on and along it; take one from the ground.
  Ask: (a) Does it come off the wall as far and as fast as you expect, and tumble right? (b) Is there a stop or a jump between hit and bounce? (c) Does it
  come to rest believably? Values are guesses, `projectiles.ron` `Bounce(..)`: a saved file counts at the next shot. Log: `shot: <arrow> bounces as <id>`. Real walls name no surface yet: there everything sticks.
  Reach: `archery_tests.rs` `the_wooden_wall_keeps_the_arrow_and_the_stone_one_turns_it_away`.
- New since 2026-12-24, what hits somebody stays in the body (awaiting owner; on in the scene, off in the game). Do: shoot the near one from the front, the side
  and in a limb; watch it walk; shoot until it dies, search the body. Insert: "What hits somebody stays in the body", "Got back .." (4 = all).
  Ask: (a) Does it sit in the limb you hit, deep enough, without floating? (b) Does it follow every movement and the fall? (c) Is a quarter got back right?
  Log: `shot: <arrow> stays in <id>`, `, to be got back`. Reach: `shot_body_tests.rs` (made-up records).
- New since 2026-12-24, what hits the gate or the box goes along (awaiting owner; on in the scene, off in the game). Do: shoot the yellow gate left of the near
  one, open and close it; shoot the orange loose box, walk into it; take one off each. Insert: "What hits the gate or the box stays in it".
  Ask: (a) Does it keep its place while the gate swings and the box slides? (b) Does the prompt still find it after that?
  Log: `shot: <arrow> sticks as <id>`; switched off `falls`. Reach: `archery_tests.rs` `an_arrow_in_the_gate_or_the_box_goes_along`.
- Not there yet: arrow on the string, the sound of the flight and of what it hits; a knife that spins (its model flies as an arrow's does). A struck townsperson may fight back; the dead stay dead.
- Reach: `mw_exterior_bevy` `level/archery_tests.rs` with made-up records and clip lengths; the level's own ids only on an install
  (`real_install_the_ranges_ids_are_what_they_should_be`, ignored). Status: awaiting owner.

### CB-28: An enemy who shoots (C8e) (passed 2026-12-26)

- First `bevyrrowind bake` (as CB-26). Then `bevyrrowind scene level-archer` (12:00, clear, camera `start`; the scene turns `combat.ranged.enabled` and
  `mw.combat.ranged.npc.enabled` on, both stay off in the game). A sparring partner with a bow and 60 arrows stands 15 m ahead, a wall 2 m ahead on the right.
- Do: stand still for a few arrows; walk and sprint across; step behind the wall; run up to it. F draws your sword. Insert: it shoots on/off, skill,
  how long it aims at full draw, drop. Nobody dies here, both fill up again.
- Questions: (1) Do you see in time that it draws, and is there time to dodge? (2) Does its aim feel fair standing and running, and which skill is right?
  (3) Does the body draw, hold, let go and turn to you believably? (4) Close by it backs off and shoots on: is that the enemy you want for now?
- Known: it shoots into the wall (no look first), its draw has no sound, no arrow lies on the string. Out of arrows it runs up and swings the bow.
- Log: `shot: <arrow> flies at <n> m/s`, then `ends: Character(CharacterId(1))`. Reach: `archer_tests.rs` over the real level file.

### CB-29: Blows at a higher and a lower target (BG-456, BG-434)

- `bevyrrowind scene level-sparring` (10:00, clear, camera `behind`; the scene turns `combat.lean.enabled`, `combat.lean.view_pitch.enabled` and
  `combat.assist.early_buffer.enabled` on and sets `combat.soft_aim.cone_deg` to 45; in the game off, off, off and 30). Insert, tab Blows: first switch "Sparring partner fights" off, for peace.
- Do: F draws. Ahead to the right stands a blue deck, 0.75 m high. The high target stands on its left edge: strike it from the floor. Up the yellow
  stairs, across to the far edge: the low target stands on the floor below. Light x3 and heavy at each, lean on and off, then Tab and again.
- Questions: (1) Lean on: does the blow visibly go up to the high one and down to the low one, and land? (2) Lean off: does it go over the low one?
  (3) Turn 45 against 30 degrees: does a blow at somebody half beside you turn to them without feeling pulled? (4) Early click on: does clicking a
  little too fast still give the full chain of three? (5) First person, "blows go up and down with the look" on: look at the low one and strike,
  then look straight ahead and strike: does the first land and the second pass over, and does the blade hit where you look? Off again: better or worse?
  (6) Light hits that show (`combat.flinch.enabled`, on in the scene; run `bevyrrowind bake` first). Armour tab: Dummy armour "full heavy", My armour
  "ebony"; partner fights on. Does the dummy's upper body give at each light hit, away from the blow, while its swing goes on and its feet stay?
  Do you see it on yourself in third person, and in first person on arms and view, without your aim being pulled? Too much, too little?
- Known: in first person with that switch on the lean no longer finds the target for you; you aim. Somebody more than 45 degrees beside is still
  missed. The early click is also a player's option; the panel switches it on without
  touching that option, and with the option on the panel cannot switch it off.
- Log: `combat hit` / `combat whiff` with height, depth and side.
- Reach: `mw_exterior_bevy` `level/sparring_heights_tests.rs` walks to both and strikes once (light1, a made-up blade path) in both views: with the lean
  both land, without it the high one does and the low one does not; in first person with the look's switch, looking at the low one lands and looking
  ahead does not. Light hits: `sf_combat_bevy/src/tests_flinch.rs`, `mw_player_bevy/src/tests_flinch.rs` (both views). Status: awaiting owner.

## CB-WORDS: spells made of words (magic.md M1)

- `bevyrrowind scene level-spell-words` (14:00, clear, camera `range`; the scene turns `magic.words.enabled` and `magic.bolt.enabled` on, both stay off in the game).
- Do: X casts Ember Dart; pick Great Ember, Mending Breath (hold X) and Ember Ward with the next-spell key or in the magic window. First cast in peace; then switch the attacker on the left on, on the panel (Insert, "Attacker"), and be struck with and without Ember Ward. "Fill" on the panel (Insert) gives magicka and health back.
- Known: the arm keeps its own time, so Great Ember leaves after the arm is down (M3); no sound of their own yet.
- Your own spell: magic window, first row "Make a spell" (or the panel's button). In a fight the row says why not.
- Do you find it, and do you understand which word comes next? Is each way of casting clear? Does the ward answer whoever strikes you? Do you understand when a cast was broken?
- Reachable: `mw_exterior_bevy` `level/known_tests.rs` `the_spell_words_level_teaches_its_four_spells`, `level/spell_words_tests.rs` (bolt, attacker, ward, costs); `mw_rpg_bevy` `cast/words_tests.rs`.

## CB-SHAPES: spells that strike a whole shape at once (magic.md "Travel shapes")

- `bevyrrowind scene level-spell-shapes` (14:00, clear, camera `middle`; the scene turns words, target spells and their particles on, all stay off in the game).
- Do: the next-spell key goes through Ember Ring, Ember Breath (hold X), Ember Ray and Ember Fall. "Fill" on the panel (Insert) gives magicka and health back.
- Can you see where each strikes? Do the sizes feel right? Is it right that only Ember Fall can burn you?
- Known: the particles are balls along the shape, not a flame or a beam of their own; no sound; no sign of where Ember Fall will land before it does.
- Reachable: `mw_exterior_bevy` `level/known_tests.rs` `the_spell_shapes_level_shows_whom_each_shape_strikes`; `mw_rpg_bevy` `cast/words_tests.rs`; `sf_combat` `field_tests.rs`.

## CB-REACTS: the world reacts to magic (magic.md "The world reacts")

- **IN-FIRE** `bevyrrowind scene level-fire-things` (20:00, clear, camera `row`): set a crate alight with the use key, put it out with Water Dart,
  snuff and light the lamps, break the lit lamp on the ground. Reachable: `fire_things_tests.rs`. Questions: the panel (Insert).
- `bevyrrowind scene level-world-reacts` (14:00, clear, camera `row`; the scene turns `magic.world.enabled`, the words, the bolts and the particles on; all stay off in the game).
- Do: X casts, the next-spell key or the magic window picks. Ember Dart on a crate, wait; Water Dart on one that burns; Ember Dart on the green lawn behind the crates (a grass fire); Frost Dart on the floor, walk over it; stand beside a fire until you burn, step into the puddle; on the panel (Insert) let the one on the right come and strike them with Frost Dart; then rain; "Everything as at the start" begins again.
- Known: ice and wet ground show by particles only, no surface changes its look; a burnt crate stays whole; no sounds of their own; states are not in saves.
- Can you tell what burns, is wet, is frozen, has burnt out? Does fire spread at a good pace? Is ice clear and worth using? Do water, puddle and rain put fire out as you expect?
- Reachable: `mw_exterior_bevy` `level/world_reacts_tests.rs`. Status: awaiting owner.
