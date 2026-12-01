# Visual checks: interaction

Open visual checks: smart objects, activation, furniture use, doors (IN). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

### IN-32: Activation through the interaction contract, behaviour unchanged (`owner_launch.sh view "Seyda Neen, Census and Excise Office"`; IN32c1/c0/c2)
- Kind: game location, player mode, default flags. Proof in `last.log`: `interact: N furniture defs loaded` (N > 0) and `interact: indexed M furniture placements in` (M > 0).
- Ask (yes/no): (1) Face Socucius, press E: does the dialogue open as before? (2) A chest or crate, E: does its container window open as before? (3) A loose item, E: is it taken as before? (4) A chair: does the prompt read "Sit"? (E now sits the player since AN26c2 508a628a: the sitting itself is anim's check ANIM-11, same scene.) (5) The door out, E: one fade to Seyda Neen as before?
- Second scene, activators (IN32d: `ACTI` placements now have collision and can be focused; before, none had either): `owner_launch.sh view "Seyda Neen, Arrille's Tradehouse"`. Proof in `last.log`: `interact: indexed M furniture placements in` (M > 0). Ask (yes/no): (6) Go up to the bed on the top floor and walk into it: are you blocked (before: you walked through it)? (7) Looking at the bed: does a prompt with its name "Bed" show? (8) Press E on it: nothing breaks (no jump, no slide; lying down waits for the hold list and AN30 clips)?
- Owner 2026-11-26 (dev exe at 1c699df9, both scenes): (8) yes ("I press E on bed, broke nothing"). (4) yes by the log (`activate: Sit (furn_com_rm_chair_03 ...)`, 12 presses on 3 seat records); the sit itself failed (ANIM-11: E on "Sit" does nothing; the sit fix S1/S2 is this lane's). (1)-(3), (5)-(7) not answered.
- Status: partly confirmed 2026-11-26 (q4, q8); q1-q3, q5-q7 awaiting owner.

### IN-33: Swing doors open and close (`owner_launch.sh view "Seyda Neen, Arrille's Tradehouse" --sound`; IN33a-c3)
- Kind: game location, player mode, default flags, sound on (the door sounds are part of the check). Proof in `last.log`: `interact: 1 swing doors indexed in` (the one inner door, `in_c_door_arched`). Inner doors used to show "Open" and do nothing (AU-5, rejected 2026-10-30: "no swing, no sound"): they now turn on their hinge, and the door sound is back because the door swings, so AU-5 is judged here.
- Ask (yes/no): (1) Face the inner door, press E: does it turn open about its hinge edge, without a jump at the start or the end? (2) While it opens and again while it closes: do you hear a door sound each time, coming from the door? (3) Look at the open door: does the prompt read "Close" (and "Open" once it is shut)? (4) Open it, stand in the doorway where the leaf passes, press E to close: does the door stop at you instead of pushing or passing through you, and finish closing once you step away? (5) Leave it open, go out to Seyda Neen and come back in: is it still open?
- Second scene if wanted (three swing doors): `owner_launch.sh view "Balmora, Eight Plates" --sound`, proof `interact: 3 swing doors indexed in`, same five questions.
- Known, not part of this check: NPCs do not use doors yet (AI14), locked inner doors are not gated yet (crime LW6), a door seen from far outside its cell's active ring is drawn at its rest state only.
- Owner 2026-11-26 (dev exe at 1c699df9, Arrille's Tradehouse with sound, proof `1 swing doors indexed`): (1) yes ("Door opens and closes"). (2) yes ("the sound of door worked (just tried)"; cues `door heavy open` / `door heavy close` in the log), so AU-5 passes with it. (3)-(5) not answered.
- Status: partly confirmed 2026-11-26 (q1, q2); q3-q5 awaiting owner.

### IN-19: Snuff and relight candles and lanterns (`owner_launch.sh view "Seyda Neen, Arrille's Tradehouse"`; IN19c, re-registered after IN47)
- Kind: game location, player mode, default flags, any hour (interior). Proof in `last.log`: `interact: N LIGH records, M snuffable fire lights` (M > 0) and `interact: K lights indexed in` (K > 0).
- Reachable (headless, real install): `mw_interaction_bevy` `tests_reach.rs` `the_tradehouse_lights_offer_take_and_snuff_then_relight_and_list_both` (the room's 6 carryable lights: the 4 candles are Arrille's and show `E Snuff  Q Take` with Q held to take; the 2 lanterns show `E Take  Q Snuff`; Relight on the same key after Snuff; held E lists Take and Snuff). Reload: `tests_light.rs` `snuff_and_relight_are_saved_and_a_saved_state_is_restored`.
- Do: face a candle, tap E, then E again; face a lantern, tap Q, then Q again; snuff one, walk out to Seyda Neen and back in.
- Ask (yes/no): (1) On a candle the prompt reads `E Snuff`, and on a lantern `E Take  Q Snuff`; after snuffing, the same key reads Relight? (2) After Snuff, does the light it cast on the walls and table go out, with nothing else of the candle or lantern missing? (3) Relight: does the light come back as before? (4) Snuffed, out to Seyda Neen and back in: is it still out?
- Known, not part of this check: the flame and glow particles stayed after Snuff (BG-102, fixed by IN19d, asked in IN-47b); the fire's loop sound keeps playing; NPCs don't react to the darkness yet.
- History: blocked by the owner 2026-11-27 (exe main 5b29ccaa: E was Take on every carryable light, Snuff unreachable, BG-41); fixed by the contextual actions IN47a-e, which the owner passed 2026-11-29.
- Status: **awaiting owner** (re-registered 2026-12-01).

### IN-47b: Re-check of the four prompt findings + owned book (`owner_launch.sh view "Seyda Neen, Arrille's Tradehouse"`, then `view "Balmora, Eight Plates"`; IN19d, IN47f-i)
- Kind: game locations, player mode, default flags, any hour (interiors). Exe: `wt/interact` at or after `21ead46f`. Proof in `last.log`: `interact: N LIGH records, M snuffable fire lights` (M > 0); each action logs `interact: <gesture> on <id> (verb ...)`.
- Reachable (headless): real install `mw_interaction_bevy` `tests_reach.rs` (the room's lights offer Take + Snuff, held E lists both; `an_owned_book_in_a_shop_holds_its_read_to_commit`: Arrille's `bk_LivesOfTheSaints` shows `E Carry  Q Read`, Q held to take); `mw_exterior_bevy` `npc_slots_reach_tests.rs` (the Eight Plates' seats are in the baked defs). The fixes themselves: `tests_light.rs` `the_hook_hides_the_flame_particles_while_unlit` (BG-102), `tests_data.rs` `a_two_seat_bench_shows_sit_once` (BG-103) and `the_hold_list_names_each_action_once` (BG-104), `tests_input.rs` `mouse_travel_over_the_open_list_picks_the_row_it_points_at` (BG-105). No real-content test for the counter's Lean (the defs test `tests_defs.rs` builds it from the counter model).
- Do (Arrille's): snuff a candle and relight it; face the counter; hold E on a candle, move the mouse down a row, let go; face the owned book (record `bk_LivesOfTheSaints`), tap Q, then hold Q. Then (Eight Plates): face a bench.
- Ask (yes/no): (1) Snuffed, are the flame and its glow gone, and back on Relight? (2) The counter shows Lean only on E (not on Q too), and an Eight Plates bench shows Sit only once? (3) The held-E list names each action on its own row (Take, Snuff), and moving the mouse or right stick picks the row it points at? (4) On the owned book, does a tap of Q do nothing, and holding Q fill the ring and then take it?
- Status: **awaiting owner** (registered 2026-12-01).

### IN-38: Break a crate or a pot with the dev key (`owner_launch.sh view "Seyda Neen"`; IN38b1 + IN38b2, BG-42 fix)
- Kind: game location (dev build), player mode, default flags, daytime, the crates and barrels on the docks (chargen's: a new game's census officer hides them, a dev start keeps them). Proof in `last.log`: `interact: breakables: N records (Barrel .., Crate .., ...)` with Crate and Barrel listed, then per press `interact: dev break: ... blunt on chargen_crate_01` (or another dock crate) and `break <id> stage 0: Live`.
- Reachable (headless, real install): `mw_exterior_bevy` `breakables_reach_tests::seyda_neen_dock_crates_are_breakable`: all 4 dock crates and 4 barrels listed, each gets the destructible def the index hook attaches.
- Do: face a dock crate or barrel (not a chest), press `Delete`; then another; then leave the area and come back.
- Ask (yes/no): (1) Does the aimed crate or barrel vanish at once, model and collision (you can walk through where it stood), with nothing else around it vanishing? (2) After leaving and coming back, is it still gone?
- Known, not part of this check: debris and spill have their own checks (IN-1d, IN38b3); chests, quest crates and decorative urns don't break; pots indoors not re-asked here.
- Status: **awaiting owner** (fix built 2026-11-29, BG-42). Was blocked, owner 2026-11-27 (exe main 5b29ccaa): no CONT in the table (`breakables: 64 records (Pottery 31, Glass 30)`).


### IN-15: A broken crate stays broken, then comes back after 10 days (`owner_launch.sh view "Seyda Neen"`; IN15a-c3)
- Kind: game location (dev build), player mode, default flags, daytime, a dock crate or barrel (as IN-38). Proof in `last.log`: `interact: dev break: ... on chargen_crate_01` (or another dock crate), and after each `day` line the console's new date.
- Reachable (headless): dock crates break over the real install (`mw_exterior_bevy` `breakables_reach_tests::seyda_neen_dock_crates_are_breakable`); a break is stamped at the game clock with the 10-day wild window from the tunables (`mw_interaction_bevy` `tests_breakable.rs` `damage_is_stamped_at_the_game_clock_and_an_override_shortens_its_reset`; every cell counts as wild until towns get their own rule); a load a day later keeps it broken and the first load after 10 days brings it back (`sf_world_bevy` `tests.rs` `a_broken_crate_stays_broken_across_a_load_and_is_back_after_its_window`); the console's `day +n` moves that same clock.
- Do: break a dock crate with `Delete`; save, load. Console `day +1`; save, load. Console `day +10`, look at the spot; save, load.
- Ask (yes/no): (1) After the first load, is the crate still gone? (2) A day later, after a load, still gone? (3) Right after `day +10`, while you look at the spot, does nothing pop back in front of you? (4) After the last load, is the crate back whole, in its old place?
- Known, not part of this check: towns are not yet tidied sooner than the wild (10 days everywhere); leaving and coming back resets only once the cells unloaded, a save and load is the sure reload.
- Status: **awaiting owner** (registered 2026-12-01).

### IN-1d: Debris of a broken crate, barrel or pot (`owner_launch.sh view "Seyda Neen"`; IN1c + IN1d1-d2)
- Kind: game location (dev build), player mode, default flags, daytime, the crates and barrels by the docks, then a loose clay pot indoors (Arrille's Tradehouse). Proof in `last.log`: per first break of a base `interact: debris: mw_debris:<base> cut, N pieces (Bounds)` (`Radius` = no visuals were found: flat-coloured cubes, report it).
- Do: face a crate, press `Delete`; then a barrel; then the pot. Stand 2-3 m away.
- Ask (yes/no): (1) Does the crate burst into a handful of planks (about 8) wearing the crate's own texture, flying away from you and settling on the ground? (2) Do the pieces stay out of the ground and out of each other (no jitter, no pop at spawn)? (3) Does the pot break into thinner shards (about 5, no lid) in its own clay look? (4) Do the pieces shrink away within about ten seconds?
- Known, not part of this check: pieces are boxes cut from the bounds (no authored chunks; packs may add some later), the texture is stretched over each box, no break sound or dust yet.
- Status: awaiting owner.
