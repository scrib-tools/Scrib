# Visual checks: player-ui

Open visual checks: player, inventory, saves, input, dialogue and journal, console (PL, FP, IV, SV, IN, DJ, CO). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Player (ROADMAP 2.1; `crates/mw_player_bevy/src/lib.rs`)



### FP-1: First person shows your body and arms, head hidden (`cargo dev view "Seyda Neen"`, 10:00; 3.4b, superfargoth first-person.md)
- Kind: game location, player mode, default flags. Tab to first person; F readies the weapon (if the player carries one), F again sheathes.
- Look for: looking ahead, no face, hair or helmet in view (no inside-of-head polygons at the screen edges); looking down,
  chest, legs and feet; your arms and hands (and the drawn weapon) in their third-person pose, following the clips.
  Tab back: the full body (head included) in third person, no frame with a missing or doubled part at the switch.
- Known for this slice: arms use the world FOV and can clip into walls (view model is FP-2). Report the look-down
  view (neck/collar line, torso). The headless shadow is fixed by FP-1b below.
- Status: awaiting owner (built 2026-11-10, not run here: no display).

### FP-1b: In first person your shadow keeps its head (`cargo dev view "Seyda Neen"`, 10:00, then a lit interior at night; 3.4b)
- Kind: game location, player mode, default flags (raster); optionally `--rt` (solari build) after.
- Look for: under the sun (10:00, stand with the sun behind you on open ground), Tab between first and third person: the
  ground shadow is the same full body, head and helmet included, no flicker or one-frame loss at the switch. Then at
  night next to a lamp (an interior or a lit street), and holding a torch: the head's shadow on the wall/floor in first
  person. Walk through a door: still there on the other side. Nothing of your own head ever on screen in first person.
  With `--rt`: the head casts like the rest of the body there (Solari 0.20's skinned-mesh gap, rendering.md, applies).
- Status: awaiting owner (built 2026-11-10, not run here: no display).

### FP-2: First-person view model: arms and weapon at their own FOV, never in walls (`cargo dev view "Seyda Neen"`, 10:00; 3.4b)
- Kind: game location, player mode. Tab to first person, F readies the weapon, then backquote console `flip viewmodel`
  (A/B in one run; off is FP-1b's look). First GPU run, log line check: no `ERROR` naming `view_model.wesl` or
  `view_model_prepass.wesl` (shader or pipeline creation), and the arms are visible at all with it on.
- Look for: the drawn weapon and hands slightly larger (body FOV 50 vs world 60); stand face against a wall (Census
  office): arms and blade stay drawn, never cut by the wall; arm lighting matches the body/world under the sun (10:00),
  next to a lamp at night and holding a torch (no dark or over-bright arms, shadows on them plausible); turn fast with
  DLSS on and off (F4) and TAA: no smear or ghost trail on the arms; SSAO: a dark halo around the arm silhouette
  (known cost of the depth slice); look down: the shoulder seam where the larger arms meet the torso (spec open
  question 4: accept, blend, or `fov_body = fov_world`?). Report the toggle's default you want.
- Status: awaiting owner (built 2026-11-10, not run here: no GPU).

### FP-4: The new first-person view against the old (`bevyrrowind scene level-first-person`, noon, clear; superfargoth first-person-eye.md FE1/FE2/FE4)
- Kind: test scene, player mode. You start on the ground in first person, facing north; Insert for the panel; its first row switches the old and the new view live, the rows below tune the eye and the feel layers (0 is off).
- Look for: walk the course in order (open floor: turn and strafe; hill; stairs up and down; the corridor and its corner, brush the walls; vault the 1 m wall; mantle the 1.6 m block; stairs to the 4 m platform and drop from its edges at 4, 2 and 1 m). Look down at your feet at times. Flip the first row at the same spot.
- Questions: (1) walking, looking down, strafing and in the corridor, no body part and no cut-open surface in view? (2) the body turns believably with the view? (3) landings, steps and turns have weight without making you sick? (4) the new view is better than the old?
- Status: owner 2026-12-17: 1 yes ("much better", no clipping), 2 "yeah I guess", 3 no ("not sure what I'm supposed to see"; "the feel of the camera isn't great"), 4 yes; second round: arms, sneak height, speed, status overlays.

### FP-5: First person, round two: the camera's feel (`bevyrrowind scene level-first-person`, noon, clear; first-person-eye.md "Round two" FR1)
- Kind: test scene, player mode. You start in first person (Tab switches), Insert = panel (first row: the view before the redesign against the new one; "All camera motion together" turns every layer down, not the sneaking height).
- Look for: run and sprint on the open floor (each foot lifts and tips the view a little, 2.8 cm and 0.4 deg; a nod when the run starts; the view leans into a strafe; it widens as soon as the sprint starts); the stairs up and down; sneak, also under the 1.9 m beam; jump, then drop from 1, 2, 4 and 8 m.
- Run 2 (BG-529), first: (a) panel row "Walking and running", as before against calmer: is the calmer view right? (b) stopping, does the view stay where it is? (c) do empty hands show in a sprint only, and far enough apart?
- Questions: (1) running, do you feel each foot, without it making you sick? (2) running, and drawing or putting away a weapon (F), do you see your hands, and is it clear what they do? (3) dropping from 8 m, no arm in front of the camera, and the landing still heavy enough (it is shallower than before, to stay clear of the arms)? (4) looking down, do arms and body fit together, with no gap and no second sleeve? Also: does the wider view start with the sprint now; attacking, does the blow land when the blade crosses the view; hands while walking empty-handed, wanted or not?
- Known: running while looking steeply down, an arm can still cross the view for a moment (3 cm, measured). The arms are first person's own since (FR2; switch `camera.fp.arms`); a lit torch's flame still sits on the body's torch; spells and shooting do not exist in the game yet.
- Owner on the first half, 2026-12-17: sneaking height right; landing "okay", the arm clipped from very high; wider view "good but it's taking too long to start".
- Status: awaiting owner.

### FP-6: First person, a still eye (`bevyrrowind scene level-first-person`, noon, clear; superfargoth first-person-steady-eye.md)
- Kind: test scene, player mode. You start in first person with the new view on; Insert = panel, its first row switches today's view and the new one live.
- Look for: walk, run, sprint and stop on the open floor; quick looks round standing still; left to right and back; stairs; sneak; drops of 1, 2, 4 and 8 m.
- Questions: (1) is the elastic band gone: stopping, starting, looking round, does the view stay where you put it? (2) does a change of direction go straight there? (3) is the wider view in a sprint right (12 %)?
- Known: this first step has no step and no landing in the view, and no legs looking down: both are the next slices.
- Reach: `an_eye_of_its_own_adds_nothing`, `the_first_person_panel_binds_the_game`.
- Status: passed 2026-12-26: "1- yes, much better. I should have the slider to tweak the movement though. No feedback when I land from a jump too." 2 yes, 3 "yes at 0.15". Arms: BG-644.

### FP-7: First person, how much the view moves (`bevyrrowind scene level-first-person`, noon, clear; first-person-steady-eye.md slice 2)
- Kind: test scene, player mode, in first person. Insert = panel, its first row is the slider, live; in the game: Options, Graphics, Screen, "Head bob".
- Look for: walk, run and jump on the open floor with the slider at 0, in the middle and at the end; the drops of 1, 2, 4 and 8 m.
- Questions: (1) in the middle, do you feel the landing of a plain jump? (2) is the middle right for walking and running? (3) is the end of the slider strong enough?
- Known: the arms in a sprint and the shoulders are as before (BG-644), no legs looking down; both come with the next slice.
- Reach: `a_landing_is_felt_as_the_slider_says`, `the_first_person_panel_binds_the_game`.
- Status: awaiting owner.

### FR-1: Screen edges: sprint, hurt, hidden (`bevyrrowind scene level-screen-edges`, noon, clear; first-person-eye.md "Screen edges")
- Kind: test scene, player mode. F11 drops the player, Tab = first person, Insert = panel (four blows, health nearly dead / full, the three strengths, the hour).
- Look for: sprint in first person (soft blur at the edges, none in third); the four blows (dark red on that side, under a second); health nearly dead (a faint ring that stays); sneak up behind the guard (darker, greyer edges), walk round into his sight (they lift), hide behind the wall (they come back as he loses you); the hour at 23, sneak again.
- Questions: (1) sprinting, is the blur there without getting in the way, and gone soon after? (2) does the red tell you which side the blow came from, and is the one at low health faint enough to play with? (3) do the edges tell you that you are hidden, and lift when the guard sees you? (4) at night, can you still tell that the edges are darker?
- Known: weapon hits have a side, magic effects show all round, falls do no damage in the game yet. Companions' eyes don't count.
- Reach: `the_screen_edges_panel_binds_the_game_and_there_is_someone_to_sneak_past`, `the_hidden_rim_lifts_for_anyone_who_sees_the_player`.
- Status: confirmed 2026-12-17: blur "looks okay", the side of a blow "works, that'll do for now", hidden edge yes, also at night. Blood and speed wanted at 1.5: the defaults since.

### IV-1: Take items and Fargoth's ring (`cargo dev view "Seyda Neen, Census and Excise Office"`) (partial)
- E on a loose item (bottle, plate, book): it vanishes at once and stays gone after leaving and re-entering the
  office (overlay removal); log line `take: <id> (now N)`. Doors, NPCs and statics are unchanged.
- E on the ring barrel (`chargen barrel fatigue`, IV-2): the container window; take the ring. The barrel is
  now solid (containers got collision). Then talk to Fargoth outside, topic `ring`, "Yes": quest Fargoth's Ring
  finishes (J shows it), the ring leaves your inventory. Shift+U (dev ring) still works.
- Known: no theft for owned items, no weight. The barrel now opens the container window (IV-2).
- I (pad Y / Triangle, rebindable on F10's gameplay rows) opens the inventory: record names, counts, DDS icons, tabs All/Weapon/
  Apparel/Magic/Misc; after the barrel it lists Fargoth's Ring. I or Esc closes; you can't walk or press E while open.
  Look for: icons drawn (not blank squares). Read-only: no equip/drop yet. Shot: `--open-ui inventory` (dev sample items).
- Owner 2026-10-25: partial. Inventory opens; layout looks off, hover works poorly, no paper-doll view, no
  drag-to-floor drop. Queued after the physics work (layout, hover, drop, then paper doll).

### IV-2: Container window: the ring barrel outside the Census office (`cargo dev view "Seyda Neen, Census and Excise Office"`)
- The ring barrel (`chargen barrel fatigue`) is outside the office, not in it (exterior Seyda Neen
  -2,-9, near the office). E on it opens the container window titled "Barrel": its stacks left (Fargoth's ring), yours right.
- Click the ring (or A / drag it across): it moves to your pane; click it there: it goes back. X on a stack of more
  than one asks how many. Take all (Y) moves everything and closes the window; E again shows it empty.
- Look for: both grids drawn with icons, the window centred, Esc / B / Close shut it, no walking while open; I then
  lists the ring. Owned containers in the office show the owned heading colour (flag only: no theft yet).
- Known: no weight limit, no locks or traps, levelled entries skipped, organic containers refuse puts silently.
- Owner 2026-10-30: ring flow, move both ways, Take all work. Wanted: item icons show only on hover (must always draw);
  the key that opened the container (E) should also close it; inventory UI wonky overall. Status: confirmed with follow-up.

### SV-1: Quicksave / quickload, save, quit, load (`cargo dev view "Seyda Neen, Census and Excise Office"`) (confirmed with follow-up)
- In player mode take a loose bottle (the ring barrel is outside the office, IV-2), step into the middle of the room, Tab to first
  person, F5: toast "Quicksaved" (log `saved ...\saves\single\<world>\000001-quick.sfsave`).
- Walk elsewhere, take another item, F9: fade, you stand where you saved facing the same way, first person, toast
  "Loaded"; I lists the ring; the barrel gives nothing more; the first bottle stays gone.
- Go outside (door), F9: fade back into the office at the saved spot (cross-worldspace load).
- Quit, start again, F9 straight away: same spot and inventory (newest quicksave of any world).
- Load correctness: F5, take a bottle and knock a crate or basket across the floor, open the inventory (or talk to
  someone), F9: the menu closes, the bottle is back once (no double), the crate lies where it was at the save; you can
  walk and look right away. Jump, F5 mid-air, F9: you land as from the jump.
- Known: F5/F9 rebind on F10 (gameplay rows), no gamepad default. Dev keys moved: far tint Shift+F6, copy camera Shift+F12.
- Owner 2026-10-25: save/load works. BUG: on load the player sometimes spawns too low and falls through the floor
  into the void. Also seen: an invisible hole in the Census Office floor. Both in the physics fix plan (2026-10-26).

### SV-3: Save on quit (release start: `bevyrrowind` with no arguments) (awaiting owner)
- New game, walk somewhere, take an item. Esc, Quit, Yes. Start again, Continue. Then the same with Main menu, and with the window's X.
- 1. Do you stand where you left, with the item, each time? 2. Does the question say the game is saved first? 3. Does the wait feel short enough?
- Proven headless: `leaving_a_release_game_saves_first` (`mw_exterior_bevy`).

### SV-4: Saves are titled by the place you stand in (release start: `bevyrrowind` with no arguments) (awaiting owner)
- Save in a town, walk out into the wild and save again, then save inside a house. Esc, Load: look at the three titles.
- 1. Does each title name the place (town, region, house)? 2. Can you tell your saves apart by it?
- Proven headless: `the_place_label_follows_the_players_cell` (`mw_saves_bevy`). Older saves keep their old title.

### SV-5: Automatic saves and their options (release start: `bevyrrowind` with no arguments) (awaiting owner)
- Esc, Options, Gameplay: set "Autosave Every" to 5. Go through a door, rest an hour, then play on for 5 minutes. Esc, Load.
- 1. Is there an autosave for the door, the rest and the timer, and never more than three? 2. Are the four options clear? 3. Did you notice a hitch when it saved?
- Proven headless: `the_autosave_options_reach_the_save_plugin` (`mw_rpg_bevy`), `a_rest_autosaves_once_and_a_load_drops_it` (`mw_saves_bevy`). A `view` or `scene` run never saves by itself.

### SV-6: A damaged save never dead-ends (release start: `bevyrrowind` with no arguments) (awaiting owner)
Built: Continue, quickload and the death screen go past a save that does not load and name it; the Load screen offers
another. Prepare: copy the saves folder; make two manual saves; cut the newer `.sfsave` short in an editor.
Do: Continue; then Main menu, Load, choose the damaged one. Asks: does a line name the damaged save and the one loaded? Does
Load ask before loading another? Is the wording plain? Reached headless: `continue_goes_past_a_damaged_save_and_never_dead_ends`.

### SV-7: A save shows a picture of the place (release start: `bevyrrowind` with no arguments) (awaiting owner)
- Backquote console: `set save.thumbnail.on on` (off by default; `reset save.thumbnail.on` after). Close it. Esc, Save, New save. Walk elsewhere,
  F5. Esc, Load: look at the two rows. Once more with DLSS or TAA switched (F4), and indoors.
- 1. Is each picture the place you stood in when you saved? 2. Is it free of menus, HUD and console? 3. Are colours and brightness those of the game?
- Hitch: F3 twice (graph), stand still, F5 five times with the switch on, five times off. Does the graph jump higher with it on? Log, per
  save: `save picture: 256x144 after <n> ms`; `too late for its save` means the save went without one (likeliest at the first). GPU time: pass `view_picture`.
- Proven headless: `a_save_gets_the_view_it_asked_for_or_goes_without` (`mw_saves_bevy`), `the_picture_is_taken_after_post_processing_and_before_the_ui`
  (`sf_view_picture_bevy`). The pass itself never ran: no GPU there.

### SV-2: Save/load screens from the pause menu (`cargo dev view "Seyda Neen, Census and Excise Office"`, player mode)
- Esc, Save: the save screen over the paused game, "New save" on top. Confirm it (select, confirm again): toast
  "Saved"; the list gets a row titled "Seyda Neen, Census and Excise Office", subtitle "Day N - 16 Last Seed 9 a.m. ·
  Played ... · Saved <date> UTC" (OpenMW's fields).
- Select that row, confirm, Yes: overwritten (a `.bak` next to it). F5 once: a "Quicksave" row.
- Back: the pause menu. Load: the same saves, newest first; pick one: fade, the menus close, you stand at the save.
- Load screen, a save selected, Delete (or Context1), Yes: the row goes away.
- Known: no typed names (generated, not stored: sf/meta has no name field), no thumbnails, UTC dates.
- Owner 2026-10-30: save, overwrite and load work; thumbnails missing (known gap, now wanted). Status: confirmed with follow-up.

### KM-1 (was IN-1): Keymap controls, rebind, gamepad, sneak hold vs toggle (`cargo dev view "Seyda Neen"`, 10:00)
- F10 opens the keybinds screen (UI + gameplay rows). Rebind Jump (keyboard slot) to J (it asks: J is the journal's; swap), close with F10 or Esc; J jumps,
  Space doesn't. Quit, start again: J still jumps (saved in `profiles/<profile>.toml`, `[bindings.gameplay]`).
- Gamepad (Xbox layout; the whole layout: `specs/ui-adapter.md` "Gamepad in play"): left stick walks (dead zone, no drift),
  right stick looks at a steady rate, A jumps, X uses (door / NPC prompt), B sprints (held), L3 sneaks while held, d-pad up
  switches first/third person.
- Ctrl / B: sneak only while held (default). On the Sneak row press the Hold cell (reads Toggle): one press sneaks,
  the next stands; restart keeps Toggle. Sprint row works the same. Look for: no stuck sneak after closing the menu.
- Labels (uipolish, awaiting owner): rows read Move Forward / Move Back / Move Left / Move Right, Jump, Run, Sneak,
  Activate, Toggle POV, Inventory, Camera Zoom, Look; menu rows Select, Back, Menu Up, Previous Tab... F10 no longer
  toggles clouds (Shift+C does, or console `flip clouds`).
- Status: menu works (owner 2026-10-25); labels fixed (above). Rebind persistence, gamepad, hold/toggle not reported yet.

### KM-2: Draw and sheathe the weapon with the pad (`cargo dev scene level-sparring`, default flags)
- Kind: test scene, awaiting owner (built 2026-12-23, not run: no display). Pad only.
- Do: press d-pad down: the weapon comes out. RB strikes. D-pad down again: it goes away, and RB does nothing.
- Reach: `mw_player_bevy` `the_pads_d_pad_down_draws_and_sheathes` (a real pad button, not a message).
- Questions: (1) Does d-pad down draw, and put away? (2) Is it a good place for it (it was the only free button)?

### KM-3: Open the journal with the pad (`cargo dev view "Seyda Neen"`, player mode)
- Kind: real place, awaiting owner (built 2026-12-23, not run: no display). Pad only, then one key.
- Do: Start, d-pad down to Journal, A: the menu goes and the journal opens. LB and RB turn pages. B: back in play. Then on the
  keyboard: J opens it, J closes it. Key bindings (Options) has a Journal row whose pad slot is empty.
- Reach: `mw_exterior_bevy` `the_start_menu_opens_the_journal` (pad buttons), `mw_rpg_bevy` `j_opens_and_closes_the_journal`,
  `shift_j_opens_no_journal`.
- Questions: (1) Does Start, Journal open it, and B bring you back to play? (2) Is the menu a good enough place, or do you want a
  button for it? (3) Does J still open and close it?

### KM-4: First / third person and zoom on the pad (`scene level-sparring`, player mode)
- Kind: test level, awaiting owner (built 2026-12-23, not run: no display). Pad only, then one key.
- Do: tap d-pad up: first person; tap it again: third person. Hold d-pad up and push the right stick up, then down: the camera
  comes nearer and goes farther, the view does not turn. Click R3 at somebody and zoom again. Then on the keyboard: Tab.
- Reach: `mw_player_bevy` `tests_zoom` (pad buttons and stick through the game's bindings). Values: `camera.zoom.tap_s`, `camera.zoom.stick_rate`.
- Questions: (1) Does a tap switch the view every time, and a hold never? (2) Is the zoom's speed right? (3) Does Tab still switch
  at once?

### KM-5: Scroll menus and pan the map with the right stick (`cargo dev view "Seyda Neen"`, player mode)
- Kind: real place, awaiting owner (built 2026-12-23, not run: no display). Pad only, then the mouse.
- Do: Start, Options, A, then Key bindings: push the right stick down and up, the list scrolls and the focus stays; d-pad down brings it
  back. B until play. Select: push the right stick in circles, the map glides. B. Talk to somebody (X), ask a few topics, right
  stick up: the talk scrolls back. During all this no mouse cursor shows; move the mouse: it is back.
- Reach: `sf_ui_screens` `tests_stick` (a pad's stick through the game's bindings), `mw_player_bevy`
  `the_pad_hides_the_menu_cursor_and_the_mouse_brings_it_back`. Value: `ui.scroll.stick_speed`.
- Questions: (1) Does every long list and text move? (2) Is the speed right, for lists and for the map? (3) Does the cursor go
  and come back at the right moments?

### KM-6: The menus name their keys and the pad's buttons (`cargo dev view "Seyda Neen"`, player mode)
- Kind: real place, awaiting owner (built 2026-12-23, not run: no display). Mouse and keys, then the pad. Changed 2026-12-25: on by default, left edge, also for mouse and keys, a click on a hint is its key.
- Do: Start: a line at the bottom says A Select, B Resume. Go to Load, A: select a save, X Delete joins the line. B, B. Select: the map's line has
  LB and RB for the zoom. Y: the bag has its own line and no second one. Move the mouse in a menu: the line names keys, without Select; click Back in it; press a pad button: its buttons are back.
  Start, Options: on a slider row there is no Select, on a switch there is. Talk to someone: B says Goodbye. Open a chest: X How many?, Y Take all.
- Look for: is each word true and clear, does the line hide anything at the bottom of a menu, does it fit on one line in a trade?
- Reach: `sf_ui_screens` `tests_legend` (`every_stock_screen_names_its_buttons`), `mw_rpg_bevy` `an_override_turns_the_legend_off`.
- Questions: (1) Does each button do what the line says? (2) Does the line cover anything you need?

### SNK-1: An eye says whether the sneaking player is seen (`bevyrrowind scene level-sneak-eye`, noon, clear) (passed 2026-12-26, the dark edges stay)
- Kind: test level, awaiting owner (built 2026-12-23, "searched for" 2026-12-25, not run: no display). F11 drops the player at the start; Insert has the switch and the times.
- Do: sneak. Right of the grey wall: behind the guard, round into his sight, then behind the orange wall and wait. Left: behind the other man,
  then in front of him, close and far (whoever sees you can witness a theft, so the eye is open at any distance). Draw a weapon
  in front of the guard: the eye stays open. Stand up.
- Look for: shut, half open, searched for (further open, the pupil looks from side to side while the guard comes to look), wide open; it opens at once and closes half a second after things got quieter; no eye while standing, swimming or dead.
- Reach: `mw_player_bevy` `sneak_use::tests` (a guard, one who took up arms, a passer-by near and far, a follower, the dead, the switch), `mw_exterior_bevy` `level::sneak_eye_tests`,
  `sf_ui_screens` `stealth_eye::tests`. Off in the game: `--set ui.stealth.enabled=true`. Not checked: the drawn shape, a real person's sight in the level.
- Questions: (1) Can you tell the four apart without looking at it? (2) Does it say what you expect of both men? (3) Is the place right?
  (4) With the eye on, do you still want the dark edges?

## Dialogue and journal (superfargoth `journal-ui.md`, `ui.md`; ROADMAP 2.4 / 2.2; `.sessions/dialogue2.md`)

### UI-1: UI fix pass 1: message box cursor, dialogue links, walk-away (`view "Seyda Neen" --open-ui message`)
- Built 2026-11-29 (ui-pass): BG-46 cursor on a lone message box, BG-47/48 dialogue links, BG-49 walk-away (icons:
  UI-2). Headless tests: `a_message_box_alone_frees_the_cursor`, `dialogue_link_hover_ends_when_the_pointer_leaves`, `dialogue_unavailable_topic_names_are_plain_text`,
  `walking_away_ends_the_conversation`.
- Do: a box "You have found Fargoth's ring..." is up at start: click No. Walk to Fargoth outside the Census office, E, hover a blue word then move off it, click words in his lines.
- Q1: Is the mouse cursor visible on the message box, and gone again for play after you click?
- Q2: Does a hovered keyword stop being highlighted as soon as the mouse leaves it?
- Q3: Is every coloured word in his lines clickable (names he has nothing on are now plain text)?
- Walk-away (BG-49, closes past 6 m) is covered headlessly only: controls pause while talking, so it shows only if he walks off.
- Status: awaiting owner.

### UI-2: Inventory: icons at once, equip by click (`view "Seyda Neen" --open-ui inventory`)
- Built 2026-11-29 (ui-pass U-P1, U-P2, U-P4). Tests: `inventory_icons_show_without_hover`, `inventory_class_menus_pause_the_world_and_dialogue_does_not`,
  `use_equips_and_takes_off_and_the_avatar_holds_the_weapon`, real install `the_dev_sample_weapon_and_shirt_equip_over_real_records`.
- Do: the inventory opens at start with dev items (iron dagger, shirt, ring, bottles, potions). Look before moving the
  mouse. Click the dagger, then the shirt; close (I), press F; open again, click the dagger; close, F.
- Q1: Are all icons there at once, before any hover, and does nothing shift when you hover?
- Q2: After clicking them, do the dagger and the shirt show Morrowind's equipped frame, and does F draw the dagger?
- Q3: After the second click on the dagger, is its frame gone and F no longer draws the dagger?
- Q4 (U-P4): While the inventory is open, does the world stand still (people, water, sky) and go on when you close it?
- Known: worn clothing and armour don't change your look yet; no drop to the ground yet (U-P3).
- Status: awaiting owner.

### DJ-1: Talk to Fargoth on E, ring flow, journal on J (`cargo dev view "Seyda Neen"`)
- Walk (third person) to Fargoth outside the Census office; face him: E opens the dialogue window;
  WASD and mouse look stop while it is open. Ask "ring", answer yes: no ring, disposition drops.
- Shift+U (dev: gives the ring), ask "ring" again, yes: he thanks you; Goodbye or Esc closes; controls return.
- J: the journal opens at the newest spread with both Fargoth's Ring entries (Day 1 headings); quest list (Finished tab) shows
  "Fargoth's Ring" (finished, new marker); topic index R tab has "ring" with his lines. J or Esc closes it.
- Theme (U3 mwtheme): Mystic Cards font, ini palette: speaker/headings pale gold, text tan, links blue, answers
  dark red, topics tan; black translucent panels in bronze borders. Message boxes (`--open-ui message`): framed.
- uipolish (awaiting owner): no bright outline on any button with the mouse; every button (topics, answers, Goodbye,
  journal tabs/rows/< >, Yes/No, keybinds cells) turns lighter on hover and near-white while pressed; with
  arrows/pad the focused one shows the hover colour. Journal: both pages' text inside the parchment (no text
  on the covers or past the bottom), `< 1/2 >` centred on the book's bottom edge, index panel beside the book.
- dialogue3 (awaiting owner): dialogue window and journal open centred. In the Census office (new game, no chargen):
  the guard lists latest rumors/little advice/little secret, Sellus Gravius Caius Cosades + my trade; Socucius only
  imperial legion once a greeting named it (his only topics in the data). Shot: `--open-ui dialogue`. sellus:
  Sellus Gravius greets "I am Sellus Gravius. My background is not important...", not "Where are your papers?".
- Known gaps: frames are flat CSS borders, not the 8-piece menu textures; no HUD; day headings placeholders;
  seen markers not saved.
- Status: flow confirmed by owner 2026-10-25 (E talk, Shift+U ring, journal updates); Sellus greeting confirmed
  2026-10-25 ~23:40. No barter/persuasion yet (expected). Wish (later): resizable dialogue window; check OpenMW's
  recent UI refactor first. Journal layout, outlines and hover (uipolish) not reported yet.

### DJ-2: Dialogue action buttons and the Persuasion submenu (`cargo dev view "Seyda Neen"`)
- Written 2026-11-08 without compiling (UNTESTED; `test-pass-2026-11-10.md`); needs the persuasion-menu host slice too.
- Talk to Fargoth (E): a "Persuasion" button sits above the topic list, same look as the topics; Goodbye stays under it.
- Click it (or pad: up from the first topic, A): the window dims and a centred panel lists Admire, Intimidate, Taunt
  and the three Bribes; bribes you can't afford are greyed and skipped by the pad/arrows.
- With the panel open, topics, links and Goodbye behind it don't react to hover or clicks.
- Esc / B closes the panel, focus back on Persuasion. Picking Admire closes it and Fargoth replies; disposition changes.
- Focused rows show the hover colour with arrows/pad, no bright outline with the mouse (as uipolish).
- Known gaps: no Morrowind theme rules for the new classes yet; clicking the dimmed backdrop doesn't close the panel.
- Status: awaiting owner.

### PUI-SV3: Trade screen over the dialogue (`cargo dev view "Seyda Neen, Arrille's Tradehouse"`)
- Built 2026-11-10 (TR2), headless tests only. Talk to Arrille (E), press Barter: the trade window opens centred over the dialogue.
- Left his stock, right your items, deal bar between; a price on every row; rows he won't buy greyed ("not traded"); no gold rows.
- Pad: d-pad rows and sideways to/from the bar, LB/RB panes, A stages whole, X asks how many, Y accepts, B backs out then cancels.
- Bar: lines per side, totals, both purses, balance; haggle stepper left/right (LB/RB 10%), Reset; a refusal shows on the bar.
- Mouse: hover focuses, click stages, drag a row onto the bar or the other pane, drag a line back; nothing sticks.
- Accept (enough gold): the window closes back to the dialogue; the items and gold moved (I after Goodbye). Barter again: new stock.
- Cancel or Esc: back to the dialogue, nothing moved. Goodbye with the window open is not reachable (it has the input).
- Known gaps: English fallback labels, not the GMST strings; no "deal done" message; no Morrowind theme rules for `sf-trade-*`.
- Status: awaiting owner.

### PUI-SV4: Training list over the dialogue (`cargo dev view "Balmora, Fighters Guild"`)
- Built 2026-11-10 (A3), headless tests only. Talk to Eydis Fire-Eye (named from memory: any NPC with a Training button works), press Training.
- A list opens centred over the dialogue: title "Training", your gold, her three best skills (by her base skill), each with "skill now -> next" and a price.
- Rows she can't teach stay greyed with the reason (her skill not above yours; yours at its governing attribute); rows above your gold greyed "Too expensive".
- A or click a live row: "are you sure?" (2 hours pass), yes: gold drops by the price, "bought" line, the row shows the skill +1 within a tick; the list stays open.
- After: the sky and the hour moved 2 h (HUD/console clock), the skill +1 in the list (there is no stats screen yet); Back returns to the dialogue; Goodbye from there closes all.
- Known gaps: no fade or progress bar (time jumps); the "are you sure?" and toasts use English fallbacks; no Morrowind theme rules for `sf-service-*`.
- Status: awaiting owner.

### PUI-SV5: Spell list over the dialogue (`cargo dev view "Balmora, Guild of Mages"`)
- Built 2026-12-22 (A5), headless tests over made-up records only; the cell is named from memory, any NPC with a Spells button works.
- Do: talk to a spell seller, press Spells, buy one (console `player->AddItem gold_001 1000` first), Back, Goodbye, then the pause menu's magic window; pick it and cast.
- Look for: a row is the spell's name, what it does and its price; a bought spell leaves the list at once and the gold drops once, however fast you click; greyed "Too expensive" when short.
- Questions: (1) Does each row say enough to choose? (2) Is the bought spell in the magic window, and does it cast? (3) Is a long spell's second line readable?
- Status: awaiting owner.

### TV-1: Buy a trip from a strider driver (`owner_launch.sh view "Seyda Neen" --camera "-124,13.6,1002,-122.9,13.2,1003.1" --hour 10`)
- Built 2026-12-16 (TV5, A4). Proven headless in the whole game over the real install: `a_new_player_buys_a_first_trip_in_the_whole_game`
  (two opening messages answered, Darvame Hleran in focus, Travel, Vivec for 12 gold, 2 h later in Vivec). No image was ever looked at.
- You start beside Darvame Hleran with 87 gold. Close the two opening messages, talk to her (E), press Travel, pick Vivec, say yes.
- Questions: 1. Does Travel list four places, each with its price? 2. Does the screen fade, and are you standing in Vivec after it?
  3. Did your gold and the hour change by what the list said? 4. Can the boat near the landing take you on from there?
- Log lines: `travel: departed (..., 12 gold)`, then `travel: arrived (...)`.
- Known gaps: followers stay behind (and cost nothing); no spell sound for the guild guides; an operator who dies is not replaced.
- Status: awaiting owner.

## Dev console (superfargoth `console.md`; ROADMAP 1.13; `.sessions/console.md`)


### PM-1: Escape menu and options (`cargo dev view "Seyda Neen"`, player mode)
- Esc opens the pause menu (Resume, Save, Load, Options, Quit; Save/Load greyed out until the save screens are wired);
  the world stops (NPCs, sky clock, physics). Esc or Resume closes it and the world continues.
- Options: Audio page (Master/Music/Sfx/Voice/Ambience/UI volume and mute); left/right change a value and you hear it
  at once; holding an arrow repeats. "Key bindings" opens the F10 screen on top; Esc returns to options. Leave the
  menus, quit, restart: the volumes are kept (`profiles/<name>.toml`, `[settings.sf]`).
- Quit asks Yes/No (No is focused); Yes exits. Not in free camera or while the console is open.
- Known: frames are flat CSS (no 8-piece textures); screen titles and On/Off are English defaults.
- Owner 2026-10-30: Esc pauses everything; the mixer works but its UI is bad: volume should drag with the mouse
  (sliders), mute should be one small icon per row. Wanted: a "Main menu" button in the pause menu. Status: confirmed with follow-up.



### MM-1: Release start: main menu with no world behind it, New game (`bevyrrowind` with no arguments)
- Build `cargo build -p bevyrrowind --features dev`, run `target/debug/bevyrrowind.exe` (no subcommand).
- **Switch the new menu on first:** Options > Interface > Main menu style > Modern (applies at once; Classic, the menu as it was, is the default).
- Front end (menu lane, 2026-12-22): text entries at the lower left over a drawn dark background, **no world** behind it: no terrain, sky,
  NPCs or HUD, window title stays "Bevyrrowind". Vanilla's small menu video shows only with "Main menu background" (the row under it) on Original
  (Automatic takes it only if it is sharp). One entry is lit, by keys, pad or a moving mouse. Esc does nothing.
- With a save, Continue comes first, already lit, and names the save it opens: place, date and hour, time played. With
  `save.thumbnail.on = true` in `<user data>/tunables.toml` (off by default) and a save made since, its picture is at the lower right while Continue is lit.
- Questions: 1. Is the menu readable and calm at your screen size? 2. Is the line under Continue the save you expected, and what it opens?
  3. Does the picture sit well at the lower right, clear of the version text? 4. Does the menu come up at once, without a visible jump?
- New Game: the menu closes, Seyda Neen streams in outside the Census and Excise Office, the player can walk; Esc opens
  the pause menu. Log: `main menu: new game`, then `app phase: start area resident, in game`.
- Continue / Load Game (F3): arrive at the save's place with no glimpse of Seyda Neen; Load shows the save list over
  the menu (Back returns to it). Log: `app phase: loading`, `app phase: save loaded`, then `start area resident, in game`.
- Pause menu (F2c): "Main menu" between Options and Quit asks Yes/No (No focused); Yes returns to the menu
  with no world left; New game from there starts fresh (log `main menu: new game from baseline`).
- Loading screen (F4): New game, Continue and Load show a random Morrowind splash (`splash/`, a new one each time)
  with a progress bar that only moves forward (a sweep until the first loads), gone the moment the world shows.
- Dev runs (`view`, `scene`) unchanged: no menu, no loading screen, the world at once.
- Intro (I1): first launch plays the Bethesda then Morrowind logo with sound, letterboxed; Esc, Enter or a click skips
  one. Next launch none (`intro: already seen`; delete `<user data>/intro_seen` to replay). Options > Interface.
- Owner 2026-10-30: rejected the menu over the live world (wants title art/video). Owner 2026-11-11: flow confirmed (intro, menu, New game, Continue/Load, Main menu); look crude ("text over a gray box", "a bad html webpage"), nothing like OpenMW or Morrowind. Status: flow confirmed; the new look (2026-12-22) awaiting owner.

### OP-1: Options screen rows on stock widgets (S2a, PM-1 follow-up)
- Same run, Options from the main or pause menu. Audio page: drag a volume thumb, it follows the mouse in 5 % steps,
  the % text and the volume change live; a click on the track jumps there; left/right and the arrows still step it.
- Mute rows are checkboxes (click, Enter or left/right flips; no arrows); greyed rows ignore the mouse; the thumb never
  sticks out past the track. S2b1: a pane right of the rows shows the hovered (else focused) row: label, description,
  disabled reason, "Default: 100%"; hover never moves the keyboard highlight. Fallback colours. Owner 2026-11-11: works; "just a list", keybinds worse (separate window, not centred). Status: confirmed with follow-up.

### HL-1: HUD layout (in play, 2026-12-23, awaiting owner)
- Load a save, Esc (Start) > Options > Interface > Arrange the HUD. Sketch to click first: `docs/reviews/hud-layout-2026-12-23.html`.
- Do: drag the compass to the middle of the top edge and the bars beside it; wheel over the bars; fade one part and hide another; Keep, and look at the HUD in
  play. Then again by keys or pad: Q / E or the bumpers pick a part, Enter / A takes hold, the directions move it, T / LT shows the grid. Restart: it is still so.
- Look for: a named box round every part, hidden ones too; the part jumps onto edges, middle and other parts when dragged near; the panel is never over the picked part.
- Known: a part in the middle of the panel's own edge is under it, pick that one with the arrows of the row Part; crosshair and enemy bars only fade.
- Reach: `mw_exterior_bevy` `hud_edit_reach_tests` (from Esc and from Start to Keep, read by a new game), `sf_ui_screens` `tests_hud_edit` (mouse).
- Questions: 1. Is it clear at once how to move a part? 2. Does the jump help, or get in the way? 3. Is the panel out of your way? 4. Is a held direction too slow
  or too fast?

### TH-1: the Quiet theme (release start, 2026-12-22, awaiting owner)
- Run the game with no arguments. Options > Interface > Theme > Quiet (applies at once; Classic is the default). Sketch: `docs/reviews/themes-2026-12-23.html`.
- Do: walk the options with keys or pad; quit from the pause menu to see its question; load a save (loading screen); open the journal, a book, a scroll and a
  chest. Then Theme > Classic.
- Look for: dark plates with thin lines, no ornamental frames; books as drawn paper; the lit part in amber with a bar or an edge; no splash while loading.
- Known: item icons until the drawn item is ready, pictures inside books, the videos and the main menu (own setting) stay as they are.
- Reach: `mw_boot_bevy` `ui_theme::quiet_tests` (offered, picked and left through the real sheets, on stand-in nodes).
- Questions: 1. Is everything readable, on windows and on paper? 2. Do you always see at once which part is lit? 3. Does the drawn book look like something to
  read, or too bare? 4. Is Classic exactly as before after switching back?

### OP-2: the Display page (ROADMAP 2.2b S3, 2026-12-22, awaiting owner; steered through once by an agent 2026-12-23: all four answers yes on a 1920x1080 monitor)
- The game itself (no arguments, not `view` or `scene`: those ignore the saved window). Options, page Display.
- Do: Window Mode to Windowed, Window Size a step or two, Apply, and answer nothing for 15 s. Apply again and Keep. Switch
  Vertical Sync. Quit, start again. Then back to Borderless, Keep.
- Look for: Window Size is grey while Borderless; a window in the middle of the monitor, its title bar on screen. Log: `display:`, one line a change.
- Reach: `mw_exterior_bevy` `display_page_goes_from_esc_to_another_window_and_back`, `sf_ui_bevy` `tests_display`.
- Questions: (1) Did the unanswered window go back to borderless by itself? (2) Did the kept one have the size you picked?
  (3) Did the second start open in that window at once? (4) Is Borderless again exactly the whole monitor?
- Monitor (2026-12-23, awaiting owner; needs two monitors, best with different scaling): with one connected the row is grey and says why. With two,
  pick the other, Apply, answer nothing for 15 s; again and Keep, once Borderless and once Windowed. Quit, start again. Then unplug it while playing, plug it in.
  Reach: `sf_ui_bevy` `display_a_chosen_monitor_gets_the_window_and_an_absent_one_does_not`, `display_a_saved_monitor_gets_the_window_in_the_first_frame`.
  Questions: (5) Did the unanswered game come back to the first monitor? (6) Is the window in the middle of the other one, at the size picked? (7) At the
  second start, is the jump from the first monitor to the other bothersome? (8) Unplugged, is the game on the remaining monitor, and back after plugging in?

### LK-1: OpenMW frames on the stock screens (look pass L1a + L1b, 2026-11-11)
- Release start on the real install (frames come from its `menu_*` pieces; log `ui.frames: ... skipped []`).
- Windows (options, keybinds, pause, save/load, yes/no modal, inventory, container, trade, dialogue, journal index):
  OpenMW's thick bronze frame, crisp, no blur or seams, over translucent black (world or video shows through).
- Inner boxes (option rows, description pane, save list, item grid, trade lists, dialogue log): the thin frame, nothing over it.
- Framed buttons (Back, Keybinds, Yes/No, Load/Save/Delete, Goodbye, OK, Take All, Accept): button frame, at least 136 px wide, label centred.
  Bare text buttons (option rows, tabs, topics, pause entries) have no frame. Dialogue submenu opaque.
- Loading screen: the footer framed, the bar's fill inside its frame. Main-menu buttons still text (L2 next); HUD bars keep CSS borders.
- Owner 2026-11-11: opening a submenu (e.g. Options) does not hide the menu it came from: both draw on top of each other, unreadable. Logged, not fixed.

### LK-2: Title menu as OpenMW's image buttons (look pass L2, 2026-11-11)
- Same release start as LK-1 (no arguments), on the title screen; art from the install's `menu_<id>{,_over,_pressed}.dds`.
- No panel or frame: a column of New Game / Load Game (only with a save) / Options / Exit art, centred, 24 px from the
  bottom, neighbours an even ~48 px apart, no art clipped. Continue (only with a save) is gold text above, same width.
- Mouse hover or arrows/d-pad show the "over" art, holding the button the "pressed" art. "Bevyrrowind 0.1.0" bottom-right
  (a black shadow may be missing). Without the art, entries fall back to text, none blank. Owner question: keep Continue?
- Owner 2026-11-11: keep Continue, but it must match the other entries' style (or the others align to Continue; prettier later). Logged, not fixed.

### PL-6: Recovery delay after jumping down from a high box (owner report)
- Kind: synthetic. `scene level-anim-ledges`, F11; stand on a high box, Space off it toward the ground, keep W held.
- Seen 2026-10-30: after the impact the character waits before it runs again.
- Cause (code read, not run): rule `land.hard` (`sf_action/src/base_rules.ron`): touchdown faster than 9 m/s down (about a
  4 m drop, reached by jumping off a ~2-3 m box) plays `air.land.hard` Committed with `steer: false` until the clip ends.
  Feel question for the owner: raise the threshold, shorten/cancel the clip on input, or roll out of it (Elden Ring only
  locks on big falls).
- Status: known bug: cause found, tuning queued (owner pass 2026-10-30).
- Owner decision 2026-10-30: a movement lock belongs to damage only; no damage logic exists yet, so `land.hard` no
  longer commits or stops steering (base_rules.ron; test `hard_landing_never_stops_the_stick`). Re-check in a build
  after 2026-10-30 14:00. Status: awaiting owner.

### PL-7: Player foot placement on slopes and stairs (P-IK1, 2026-11-11)
- Kind: synthetic. `cargo dev scene level-flat-slopes` (cameras `ramps`, `stairs`) and `cargo dev scene level-anim-stairs`,
  F11 player, Tab third person, 12:00. K is the A/B (log `walker foot placement on/off`; it switches walkers and player).
- Before: the player got no ground samples (diagnosis `superfargoth/docs/research/ik-feel-diagnosis-2026-11-11.md`):
  feet sank or floated 8-34 cm on ramps and treads, planted feet skated, no hip drop, trunk upright on ramps.
- Walk and run up and down the 10/20/30° ramps and the three stairs; stop and turn sharply on a ramp. Look for: feet on
  the ramp and on each tread (no sinking, no floating; the sim proxy floats a foot ~15 cm on 0.15 m treads at walk:
  say if you see it), planted feet staying put on stops and quick turns, the hips
  dropping onto the lower foot, the trunk leaning uphill; K off brings back the old floating feet.
- Not this slice: a once-per-step hip bob on ramps, worse downhill (walker cause 2, slice P-IK3), now shows on the
  player too. Mantles, attacks and rolls drop the probes (their clips place the feet).
- Status: failed (owner 2026-11-11): the IK overrides the animation, legs spread a lot; the slope lean is far too strong on the player (head very tilted), though AN-21 on Fargoth was fine. Diagnosis P-IK1b.
- Re-test (owner 2026-11-11, later): feet ARE placed correctly on the ground. Wrong: on stopping a leg (often the right)
  pops back brutally and the blend looks odd; sometimes the whole body rises from the hips as if standing up; on slopes
  the arms stay straight and point backwards on steep ones; the head is too tilted (people look a few metres ahead).
  Walking down a steep slope the steps get outrageously long. Owner wants a deep rethink of stops (distance-matched
  stop steps or a Sekiro-like system), not symptom fixes.

### WALK-0: A/B ladder on the player's walk, one op off at a time (3.4c A0, 2026-11-12)
- Kind: synthetic. `cargo dev scene level-flat-slopes` (run `bevyrrowind bake` first: graph format 10), 10:00, camera `overview`
  then `ramps`; F11 player, Tab third person, orbit to the side. Backquote console, one at a time, `on <name>` to restore:
  `off speed_match` (clips at their authored rate: walk 0.92 -> 1, run 1.41 -> 1, the stride warp takes the rest up to its cap, feet may skate), `off stride_warp` (steps at
  authored length), `off foot_placement` (= K: no foot IK, player and walkers), `off lean` (no slope trunk lean; ramps),
  `off side_lanes` (forward lane only: no side/back clip during turns; turn sharply and circle).
- Look for: which switch makes the flat walk and run look right (or least wrong), and on the ramps which one fixes the
  tilted head and long downhill steps. Taste questions: does a stop feel too short or too long; should walking uphill
  slow you down; where should the head look (ahead along the travel, a few metres down the slope, or the camera)?
- Status: awaiting owner.


### PL-9: Player run looks sideways (owner report 2026-11-15)
- Kind: game location, third person, any exterior; run (and sprint) straight ahead, then strafe-run.
- Seen by owner 2026-11-15: "the animation of running is kinda sideways, character runs in diagonal". Not diagnosed. Leads to
  check: run clip root/facing yaw after retarget, `side_lanes` / lean in the walk ladder (WALK-0 A/B), speed-match picking a
  strafe-diagonal clip, body yaw lagging the travel direction. Status: known bug.

### MF-1: Menu flow v3, one window at a time, nothing moves on hover (ROADMAP 2.2b, 2026-11-23)
- Kind: game location, dev build. `view "Balmora" --hour 22`. Esc > Options > Key bindings > Back > Back; then Options from
  the main menu (release start) the same way.
- Look for: only the top window is drawn (pause is gone while Options is open, Options gone while Key bindings is open);
  Back shows the one below at once; hovering rows, changing a value or switching page (Q/E or the tabs) moves nothing;
  long pages and the key list scroll (wheel, arrows); Key bindings sits exactly where Options sat; footer [Key bindings]
  [Reset page] [Back]: Reset page asks Yes/No (No first) and puts only that page back; new page **Advanced** after
  Graphics lists the player feature switches (fog volume, groundcover, bloom...), each live behind the menu, kept after a
  restart. Also judge: the options window is now 60% x 70% of the screen (1152x756 at 1080p, a bit larger than before).
- Status: confirmed 2026-11-23 (owner: "seems to be working fine"). Source: feature-toggles (MF-1a..MF-6). Unblocks PP-4.

### PL-10: Slope lean: small, only while moving, head level, arms hang (lean-fix, 2026-11-25)
- Kind: synthetic. Bake first (`bevyrrowind bake`: graph format 12). `cargo dev scene level-flat-slopes` (cameras `ramps`,
  `stairs`), F11 player, Tab third person, 12:00; walk then jog up and down the 10/20/30 deg ramps; NPC walkers share it.
- Before (owner PL-7 2026-11-11, again 2026-11-25): trunk tipped up to 26 deg, head pitched with it (+23 deg at 30 deg),
  hands ~11 cm behind the back. Now (headless, 30 deg up): walk trunk +5.8, head -0.2, hands 1.1 cm forward; jog trunk
  +2.3, head -2.6. Round 2 (owner: "much better", but the lean showed standing, not walking: the first cut faded out
  at 2.5-6.5 m/s): now none standing, whole from 1.2 m/s; 30 deg up walk trunk +5.8, jog +4.6, head level. Look for: a
  slight lean into the slope while walking and jogging, none standing still, the head ahead, arms hanging naturally.
- Tune: `Lean` in `bevyrrowind/base/animation/graphs/mw_humanoid.animgraph.ron` (up 0.3, max 0.15 rad, rise 0.2-1.2 m/s, counter head 0.9, upper arms 0.85).
  Not changed: the Kimodo walk's own backward arm swing on flat ground (clip style, separate issue).
- Status: confirmed 2026-11-25 round 2 ("slope thing is all good"; round 1: "much better", lean only showed standing). Source: gameplay-roadmaps lean-fix (`docs/research/gameplay-2026-11-25/anim-diagnosis.md` §1).

### PL-11: Sneak crouches standing still (ROADMAP 2.1f, 2026-11-26)
- Kind: real location. `view "Seyda Neen" --hour 12`, F11 player, Tab third person. Owner bug: the crouch only showed
  while walking. Now the resting movement keeps the sneak gait, so the graph plays `sneak_idle` standing.
- Questions (yes/no): 1. Standing still, press sneak (Ctrl): does the character crouch at once? 2. Hold it 5 s without
  moving: does it stay crouched without popping up? 3. Walk, then stop while still sneaking: does it stay crouched?
- Proof line: `player: sneak on` on the press, `player: sneak off` on the release (edge only, `mw_player_bevy/src/avatar.rs`).
- Status: awaiting owner. Source: gameplay-roadmaps-15 (2.1f).

### DJ-15: Quick replies when an NPC greets you (DQ-39d, 2026-12-01)
- Kind: test scene. `bevyrrowind scene level-talk-lab` (camera `talk`, noon, clear): an Imperial guard, Arrille (trader)
  and Elone (scout) from the real records, 20 m apart; F11 walks the player, one line of keys at the top.
- Do: walk up to the guard; when he greets you, pick a reply with 1-4 (D-pad); wait 20 s, then let the trader's offer run
  out; walk up to the scout and walk on past 15 m; later pick "I'd like a word." on the guard.
- Questions (yes/no): 1. When an NPC greets you, do the replies appear under his line without stopping you? 2. Is there
  enough time to read and pick? 3. Does each pick get a fitting answer, and "I'd like a word." open the window?
  4. Does ignoring or walking away feel natural?
- Proof: `mw_rpg_bevy` `every_talk_lab_npc_greets_with_quick_replies` (real install: each cast record's Hello is said,
  opens `guard` / `common` with labelled panel rows) + `a_seyda_neen_guards_greeting_offers_the_guard_replies` (pick,
  answer, window); level actors get `AiActor` + `Mover`, so the walkers' greeting runs on them (`walkers.rs:596`).
- Status: **PASS (owner 2026-12-01: Q1-Q4 yes, "it's a good system")**; the panel is barely visible: UI work, `ui-adapter.md` U-P9
  (readability + gamepad). Source: quick-replies.md (DQ-39).

### DJ-8a: The camera shows who you talk to (2026-12-25)
- Kind: test scene. `bevyrrowind scene level-talk-lab`; F11 walks; panel (Insert) row "The camera shows who you talk to" (`camera.talk.on`).
- Do: in third person talk to the trader; again with a wall behind you, and standing very close; then in first person. Switch the row while talking.
- Questions (yes/no): 1. Does the person stand in the clear middle, with nothing of your own back before them? 2. Is the way in and out
  calm? 3. In first person, does the look settle on them without a jerk?
  4. In the game: talk from behind to someone who sits (Arrille). Do you see their face?
- Proof: `sf_camera` `tests_talk`, `sf_camera_bevy` `tests_talk` (both views, walls, back again), `mw_rpg_bevy` `talk_camera` (the open talk screen).
- Status: awaiting owner. Source: dialogue-presentation.md "As built: the first shot".

### DJ-11: Checks and gated options in dialogue (DQ-42b, 2026-12-01)
- Kind: test scene. `bevyrrowind scene level-talk-lab` (camera `talk`, noon, clear); talk to Arrille, the trader on the
  yellow pad: under his greeting (and "latest rumors") three options: a Mercantile gate, a Speechcraft check with its odds,
  "Never mind.". Scene kit (TK-9): Insert (pad L3+R3) opens the panel; its Lab tab has the buttons **Skills +5** (Alt+5)
  and **Forget checks** (Alt+6); a toast confirms each; its Checks tab asks this entry's questions (Yes / No / Skip + a note).
- Do: read the rows; pick the check (1-9 keys); ask "latest rumors" again; press Skills +5 a few times and watch the rows; Forget checks
  and retry. Past Speechcraft 25 his greeting is followed by your own Speechcraft thought (once per conversation partner).
- Questions (yes/no): 1. Is it clear what a locked option needs and what you have? 2. Do the odds next to the check feel
  honest after a few tries (Forget checks between)? 3. After a failure, does the option stay closed until you raise the skill, then
  reopen? 4. Is the Speechcraft interjection readable and clearly your own thought?
- Proof: `mw_rpg_bevy` `the_talk_lab_trader_offers_checks_and_gated_options` (real install: Arrille's rows with the real
  stats, a pick resolves and answers with its disposition effect, the failed check stays locked, the gate opens and the
  passive speaks once at high skills). Not proven headless: the keys' stat command reaching the sheet in the game.
- Status: FAIL 2026-12-01 (owner, panel clicks dead so answered in chat): Q1 no (impossible options such as "pay 1000 gold" not greyed, BG-131; the Mercantile option could not be picked); Q2 not judged (Skills +5 never changed the odds, BG-130); Q3, Q4 not reachable (same cause). Also: quick replies only on the first greeting (BG-129). Picking the Speechcraft check and "Never mind." worked. Source: dialogue-checks.md (DQ-40..42b); the persuasion odds join with DQ-43a.

### DJ-16: Two NPCs talk to each other, heard near, not far (DQ-45c, 2026-12-01)
- Kind: test scene. `bevyrrowind scene level-talk-lab` (camera `talk`, noon, clear): Fargoth and Hrisskar stand 3 m apart
  on the white pad behind the trader, 16 m off the lane. Panel button **The pair chats** (Alt+7) makes them start their next chat (two
  short chats in turn; a toast confirms). Their lines show as toasts, "Name: line", only while you are in earshot (15 m).
- Do: press The pair chats from the start; walk to about 10 m in front of them (closer, they may greet you, which ends the chat); press it
  again and listen through; then press it and walk up only when the first line is gone.
- Questions (yes/no): 1. Do the two take turns, with natural gaps and no line over another? 2. Close by, do you read every
  line, and from the start position none? 3. Walking up mid-way, do you catch only the end? 4. After the second chat, is
  "Dwemer" among your topics when you next talk to someone?
- Proof: `mw_rpg_bevy` `the_lab_pair_chats_and_only_a_near_player_reads_it` (real install: both records, the shipped chains,
  the cue key: 4 lines in turns heard at 8 m with the toasts, none heard at 30 m, the rumour teaches "Dwemer" near only) +
  `the_talk_lab_stands_the_pair_side_by_side` (the level file). Not proven headless: the level spawn registering the pair
  with the dialogue host (the same path DJ-15's NPCs take) and the wall ray (the lab has no walls).
- Status: FAIL 2026-12-01 (owner): Q1 partly (they do talk in turns, but Fargoth keeps wandering and the two never face each other, BG-132); Q4 no ("Dwemer" not learned, BG-133); Q2, Q3 not answered. Source: dialogue-exchanges.md (DQ-44..45c).

### DJ-7: NPCs speak their Morrowind voice lines (DQ-25b, 2026-12-01)
- Kind: test scene. `bevyrrowind scene level-talk-lab` (camera `talk`, noon, clear, sound on: `owner_launch.sh --sound`):
  the Imperial guard, Arrille and Elone from the real records, 20 m apart. Panel buttons: **Theft seen** (Alt+8) the NPC nearest you saw a
  theft, **Fight starts** (Alt+9) it starts a fight (stand-ins for crime's witnesses and the AI's combat start, not built yet); a toast confirms.
- Do: walk up to the guard and let him greet you; press Alt+8, then Alt+8 again at once; wait ~6 s, Alt+8; then Alt+9. Repeat
  at the trader and the scout.
- Questions (yes/no): 1. Does each NPC greet you in a voice that fits him or her, with the subtitle shown? 2. Do Theft seen and Fight starts
  get a fitting spoken line from the nearest NPC only? 3. Does a quick second Theft seen stay silent, with no line repeated back to back?
- Proof: `mw_rpg_bevy` `every_talk_lab_npc_says_its_voice_lines_on_the_lab_keys` (real install: each of the 5 cast records
  says a voiced Hello, Thief and Attack INFO with its subtitle toast, the key reaches the nearest NPC only, a second Thief
  inside the 6 s concept gap says nothing), with `Random100` set as the game's `Main` script rolls it each frame (most
  Voice INFOs filter on it; `global_scripts` runs `Main` in the game). Not proven headless: the audio presenter playing the file.
- Status: FAIL 2026-12-01 (owner): Q1 yes (greetings play in fitting voices); Q2 no (Theft seen / Fight starts give only the kit toast, no line; log shows every bark cued on one actor and no audio cue, BG-134); Q3 not judgeable (nothing plays). Source: rpg-adapter.md "Voice barks" (DQ-25).

### DJ-17: The followed quest: journal button and HUD line (ROADMAP 2.4, 2026-12-22)
- Kind: real place, `cargo dev view "Seyda Neen" --set quests.hud.tracked_line=always`. The line is off in the game; console:
  `quests.hud.tracked_line always`, `on_change` or `off`, live.
- Do: talk to Fargoth outside the Census office (E), "ring", answer; Goodbye. The line stands top right: "Fargoth's Ring" and its
  journal entry, cut after 3 lines, highlighted for 4 s. J: open the quest, the button under the list says "Stop tracking"; press
  it, then "Track this quest" (mouse, arrow keys or pad). Try `on_change`: the line comes for 4 s after a change, then fades.
- Questions (yes/no): 1. Is the line readable and out of the way? 2. Is a whole journal entry, cut, good enough as the step?
  3. Always on, or only after a change? (which one) 4. Is it right that the game picks the next quest itself until you stop?
- Proof: `sf_ui_screens` `tests_quests` (5), `mw_rpg_bevy` `quest_track` (5), synthetic quests. Not proven headless: the theme's
  font and look, and this walk through real data.
- Status: awaiting owner. Source: quests.md "Tracked quest".

### CR-1: After a crash the main menu says where the report is (`cargo dev`, the release start; superfargoth diag.md "Crash report")
- Kind: the game itself, dev build. New game or Continue, then backquote console `crash.test`: the game ends at once, unsaved.
  Start it again the same way; quit it; start it a third time.
- Look for: the second start shows one line over the main menu, long enough to read and whole on screen, with the path of the
  report; the third start shows nothing. Open the file: your name, your folders and your computer's name are nowhere in it, and
  the graphics card is.
- Reached by: `crash_report::tests::the_next_start_tells_where_the_report_is_once`. Log line: `crash report: the last run did not end by itself`.
- Status: awaiting owner (built 2026-12-22, not run here: no display).

### DJ-18: The player is told what a quest did (ROADMAP 2.4, 2026-12-23)
- Kind: real place, `cargo dev view "Seyda Neen" --set mw.quest.notices=true`. Off in the game; console `mw.quest.notices true` or
  `false`, live.
- Do: Shift+U (the ring), talk to Fargoth (E), "ring", give it back: the log names the ring that left. Goodbye. Console:
  `Journal "<quest>" <stage>` with a quest and stage of your data: a toast.
- Questions (yes/no): 1. Do you see in the talk what you gave and got? 2. Is the journal toast noticed without being in the way?
  3. On by default?
- Proof: `mw_rpg_bevy` `dialogue::notice_tests` (6; reachable: `a_reward_is_named_in_the_talk`,
  `a_scripts_journal_entry_shows_once_outside_a_talk`), made-up records. Not proven headless: the look, this walk through real data.
- Status: awaiting owner. Source: `docs/wiki/engine/rpg-and-scripting.md` "What a quest did, told".

## Inventory (ROADMAP 2.2c, INV1; `superfargoth/docs/specs/inventory.md`)

### INV1: the character screen (`cargo dev scene level-inventory`, 12:00, default flags)
- Kind: test scene (`levels/inventory.ron`, kit `inventory.kit.ron`), awaiting owner. Press I (pad Y): the screen opens. Esc or I closes it. Insert opens the panel: Add 1,000 items, Fill past capacity, Move to a tight corner (then I again), Back to the middle.
- Look for: the camera blends to the player, who stands on the left; tabs, the grid and the detail panel (the focused item) on the right; footer with load bar, money and the verbs legend with the glyphs of the device last used; the blend back on close.
- Reach: `mw_exterior_bevy` `level::inventory_lab` tests (the pack's items are real records; the game's content carries the `inv.framing` rows the camera reads); the I / pad North binding is the default `Control::Inventory`.
- Questions: (1) Does the layout read? (2) Is the body where you expect it, not behind the list? (3) Does the blend in and out feel right? (4) Do the panel buttons work (1,000 items scroll, the corner shows the body close, not inside the wall)?
- Run 1 (2026-12-14), failed: (1) "visible, not pretty"; (2) body should be much further left, corner shows only the hand (camera between wall and hand), "not sure about the general idea"; (3) "alright, could be a bit smoother"; (4) 1,000 items scroll but "a mess, text over the icons". BG-283, BG-284, BG-285.

### INV-4: dropping items (`cargo dev scene level-inventory`, 12:00, default flags)

Built: Drop has its own key (F, pad X) in both views; it is never what a click does. Press I (pad Y), focus the bottles and press F (pad X): it asks how many. Drop two, close the bag, then pick them up. Wear the cuirass and drop it. Kit: Move to a tight corner, then drop a dagger.
1. Do the items lie in front of you on the floor, and never in or behind a wall?
2. Do you get the same number back?
3. Does a worn piece leave the body when you drop it?
4. Do the sound and the motion fit?

Reach: `real_install_every_pack_item_can_be_dropped`. Awaiting owner.

### INV-P1: pictures of the items (`cargo dev scene level-inventory`, 12:00, default flags)

Built: cells, slots and the large picture show the item's model, drawn once and kept on disk; the old icon stands in until then. The pictures of the items. Press I (pad Y) and scroll through the bag, then T (pad LT) for the dressing view. Kit, Pictures: the light sliders, and Draw all again.
1. Can you tell every item apart at a glance, also the dark ones?
2. Do the blades lie well across their cell, point up, and do shield and cuirass face you the right way up?
3. When you open the bag a second time, are the pictures there at once, with no visible swap?
4. Is the large picture of the focused item sharp and well lit?

Reach: `mw_rpg_bevy` `item_pictures::gpu_tests` (every item of the pack has a picture), `sf_item_pictures_bevy` tests. Views are rows `inv.icon_rule` in `base/records/inventory.ron`. Awaiting owner.

### INV-5: eating ingredients (`cargo dev scene level-inventory`, 12:00, default flags)

Built: Use (Enter, pad A) on an ingredient eats one piece; hold to eat again. Press I (pad Y), focus the bonemeal or the scrib jelly and use it a few times.
1. Does the count go down by one each time, with a swallowing sound?
2. Sometimes an effect starts and sometimes nothing happens (the piece is gone either way): is that how it feels?

Reach: `the_pack_ingredients_can_be_eaten` (real install), `eating_an_ingredient_uses_up_one_piece_and_lands_its_first_effect_or_none`. Awaiting owner.

### INV-W1: dressing the character (`cargo dev scene level-inventory`, 12:00, default flags)

Press I (pad Y), then T (pad LT): the dressing view. Up and down change the slot, left and right the item. Wear the helmet, the boots and a weapon. T goes back to the bag. Press Insert, click Move to a tight corner, and look again.
Reach: `inventory_lab_tests.rs` (view, key, icons, fitting items, bones), `mw_rpg_bevy` `wear_camera` (the glide while paused).
1. Is your character well in view on the left, with nothing covering them?
2. Does the camera show the part you chose (head, hands, feet...), and does it glide there without a jerk?
3. In the tight corner, can you still see the part, or the item's picture instead of a wall?
4. Can you tell the empty slots apart from their drawings?

### INV-W2: the body on its own stage (`cargo dev scene level-inventory`, 12:00, default flags)

Press I (pad Y), then T (pad LT): the dressing view. Look at your whole character first, then change slots and wear the helmet, the boots and a weapon. Press Insert, click Move to a tight corner, and look again. Kit, Stage: light, dark and glow sliders.
Reach: `mw_rpg_bevy` `wear_camera::headless_tests` (copies of every part while Wear shows, none after; equip; dim tunable; shot per slot, in body space) and `wear_camera::gpu_tests` (whole body, clear around; clothes and weapons change in 1-2 drawn frames, whole from the first). Not judged: the look. Open: glow colour is white; the stage's light row `stage` equals the picture studio's until the owner tunes it.
1. Is the character whole and well lit, with the place around dark enough to detach from it?
2. In the tight corner, does the view work as in the open?
3. Do clothes change on the body at once, with no blink?
4. Is the place behind dark enough, and does the game's own view stay still when the view opens?

### INV-W3: tabs, page turn, whole body first, scrollbar (`cargo dev scene level-inventory`, 12:00, default flags)

Press I (pad Y): two tabs, Character and Bag, at the top; click the other or press T (pad LT). In the Character view touch nothing first. Press Insert, Add 1,000 items, close the panel, put the mouse on the bar at the right of the list. On a slot of the Character view press R (pad Y): the bag shows only what fits it (chip at the top, R or a click clears; Character returns to the slot). Kit, List: Scrollbar widening; Feel: Change view.
Reach: `inventory_lab_tests.rs` `real_install_every_feel_row_has_its_sound_and_its_time` (the two page sounds and their files), `sf_ui_screens` `slide_tests`, `carry_scrollbar_glides_between_thin_and_wide`, `see_all_cuts_the_bag_to_the_slot_and_the_character_tab_returns_to_it`.
1. Do the two tabs tie the character and the bag together?
2. Does the page slide with a page-turn sound, and does it feel quick?
3. Does the Character view open on the whole body, and go to a piece only when you point at one?
4. Does the scrollbar grow smoothly and quickly to both sides?

### INV-6b: worn pieces on the body (`cargo dev scene level-inventory`, 12:00, default flags)

Press I (pad Y), then T (pad LT): the dressing view. Wear the cuirass, take it off, put it back on. Change the boots. Take off the shirt. Close the bag and look at your character, then look in first person.
Reach: `inventory_lab_tests.rs` `real_install_the_body_wears_the_starting_clothes_and_the_packs_cuirass`.
1. At the start, does your character wear a shirt, trousers and shoes, and are they in the bag?
2. Does each piece show on the body as soon as you wear it, and go when you take it off?
3. Does the change happen without a blink, a jump in the pose, or a weapon vanishing from the hand?
4. With the bag closed and in first person, is the body still dressed the same?

### INV-C2: the bag's motion and sound (`cargo dev scene level-inventory`, 12:00, default flags)

Press I (pad Y). Move through the items, wear the cuirass, drink a potion, hold the key on the potions, press on the book.
Insert: section Feel, one slider per time. Reduced motion: Options, Interface. Reach: `inventory_lab_tests.rs`.
1. Does moving, wearing and drinking feel quick, with nothing to wait for?
2. Do the sounds fit, and is the click on each move quiet enough?
3. Does holding the key drink one potion after another, and stop at the last?

### INV-C1: the inventory's Carry view (`cargo dev scene level-inventory`, 12:00, default flags)
- Kind: test scene (`levels/inventory.ron`, kit `inventory.kit.ron`), awaiting owner; replaces INV1's layout. Insert opens the panel: Add 1,000 items; I (pad Y) opens the inventory, I or Esc closes it.
- Look for: over the dimmed room, category icons and the sort order on top, a grid of icons (a count when above 1, a green dot = just picked up, a ring = worn, no names), the focused item on the right (picture, name, one number with its difference to what is worn, one line), verbs, load and gold at the bottom. C or right stick click changes the order.
- Expected for now: pictures are Morrowind's 32 px icons enlarged (P1), nothing animates (C2), the world behind is only dimmed, the camera stays where it was (W1).
- Reach: `mw_exterior_bevy` `level::inventory_lab` tests (tabs, icons, sorts and verbs over the game's content), `mw_rpg_bevy` `the_carry_view_marks_compares_and_remembers`, `sf_ui_screens` `carry_*`.
- Answered (owner 2026-12-16, two looks): readable yes, C sorts, "the quiet look will do for now".
- Third look (owner 2026-12-16): "everything is much better"; asked for the scrollbar to widen from its centre and for the two category keys beside the band.
- Questions (those two): (1) Does the scrollbar widen to both sides? (2) Do the two keys beside the categories match your keyboard, and is that clear?

### INV-W4: white frame, slot marker, click on a slot, backgrounds, idle, the "All" entry (`cargo dev scene level-inventory`, 12:00, default flags)
Built: one full-screen dim on the screen's root that stays still while the pages slide (BG-312); the two pages always one width apart; the stage leaves with its page, also by key and pad; `sf-wear-mark` on the slot row (theme tokens `--quiet-mark-color`, `--quiet-mark-width`, border sides = bar, box or underline); a click on a slot only selects, right click or X (pad left stick click) takes off what it wears; `inv.backdrop` rows (place, dark, dusk) chosen from the kit's Stage / Background.
Also (slice C): the Character view opens on "All" (whole body, the marker on it, a grid of every wearable of bag and body under the slots, grouped by slot, worn first, the bag's scrollbar; click, Enter or pad A wears or takes off; X takes off the focused worn piece; R is not offered there; the shoulder buttons go up and down the entries; resting the mouse on a slot chooses it and it stays; All brings the whole body back).
Look: I, then T and back several times (also with the keys); click Head, then an item; right click a worn slot; X; Kit, Stage, Background. Not seen by the builder.
Questions: white flash gone both ways; row you are in clear; click on a slot and the quick take-off feel right; which background; the character looks alive, its gestures (empty hands, every 9-18 s; kit, Stage: Living idle on/off, Wait between gestures) neither too rare nor too many; does "All" feel right as the start of the Character view (grid size, the missing group names)?

### INV-3: the focused item's facts line (`cargo dev scene level-inventory`, 12:00, default flags)
Run 1 (2026-12-20), a held *More* on V: owner "not sure having a specific button to compare is good practice"; V also throws a ball (`mw_walkers_bevy/src/physics.rs:891`). Removed; run 2 below.
- Kind: test scene, awaiting owner (2026-12-20, run 2). Open the inventory (I, pad Y); Bag view.
- Do: focus the second dagger, then a potion, then a piece of armour; try the Character view (T) with an item focused.
- Look for: under the item's line, small: Weight and Value (Condition too on a worn-down weapon or armour); no key, nothing to hold.
- Reach: `sf_ui_screens` `carry_facts_line_follows_the_focus`; rows `inv.stat` (`facts`) in `records/inventory.ron`.
- Questions: (1) Are weight and value readable without getting in the way? (2) Does the line follow the focus? (3) Is it there in the Character view too?

### INV-7: carried weight counts (`cargo dev scene level-inventory`, 12:00, default flags)
Passed (owner 2026-12-20: "impossible to sprint when overloaded. default speed when overloaded is fine"). Not seen: the band between heavy and the limit ("Fill to heavy" was not in that build: `no action "fill_heavy"`).
- Kind: test scene (`levels/inventory.ron`, kit `inventory.kit.ron`), awaiting owner (2026-12-20). Insert opens the panel; Pack has "Fill past capacity" and three sliders (heavy from, stamina cost at the limit, slowest over the limit).
- Do: open the inventory (I, pad Y): the load bar shows weight / limit. Close, walk, run and hold Sprint. Panel: Fill past capacity, then the inventory again (bar over the limit), then walk, run and try to sprint; move the "Slowest" slider.
- Look for: before filling, nothing changes; filled far past the limit the body runs at the floor speed (0.3) and Sprint only runs. Stamina cost shows only near a hostile (sprint and jump), not in this room.
- Reach: `mw_rpg_bevy` `adding_an_item_to_the_bag_changes_the_players_load`, `mw_player_bevy` `the_players_load_limits_its_body_and_the_floor_tunable_changes_it`; the fill row is `level::inventory_lab` `fill`.
- Also: press "Fill to heavy" (Pack), then run and sprint: the load sits between the heavy ratio and the limit, so sprint costs more stamina near hostiles but is not refused and the body is not slowed (move "Heavy from" to see the band).
- Questions: (1) Does the bar show your load against a limit, and fill past it after the button? (2) Over the limit, is Sprint refused and the body clearly slower? (3) Does the "Slowest" slider change the speed while you walk?

### INV-W5: drag and drop in the Character view (`cargo dev scene level-inventory`, 12:00, default flags)
Confirmed (owner 2026-12-16: "everything is perfect"). Press I, then T. Drag from the All list onto the body and onto a slot icon (lit slots, body glow); drag a worn piece off a slot icon and off the body back onto the list (weapon, shield, ring, torch); BG-313: opened with the weapon put away, it is in the hand with its stance, also in the Weapon slot's close-up (now further back); Insert, Stage: Background. Known defects, `docs/bugs.md`: none known (the torch is fixed; a list drag beside the body wears too, owner 2026-12-16).
Questions are in `inventory.kit.ron` (INV-W5). The pack has two helmets, two pairs of boots, a robe, a shield, a torch and three rings.

### MAP-P1: pins on the map (`cargo dev view "Seyda Neen"`, 10:00, default flags)
- Kind: in the real world (a test level has no map), awaiting owner (2026-12-22). Needs a baked map: `bevyrrowind bake --only-map` once.
- Do: M. Right click somewhere, then right click the pin. Then move the map with the arrow keys and press Enter, or use a pad: left stick, A. Close and open the map; save, load, open it again.
- Look for: a small red dot with a dark rim where you clicked, staying on its place when the map moves and zooms. Bottom right one line: the button and "Pin" or "Remove pin". The thin ring in the middle is there with keys or a pad only.
- Reach: `sf_ui_screens` `a_right_press_pins_the_spot_and_again_removes_it`, `the_ring_is_there_only_without_a_mouse`; `mw_rpg_bevy` `a_pad_pins_the_middle_of_the_map_and_takes_it_away`; `mw_saves_bevy` `a_pin_survives_save_and_load`.
- Questions: (1) Is a pin easy to see, and to tell from the arrow and the target? (2) Does removing one work where you expect it? (3) Is it clear with a pad that the ring is where the pin goes? (4) Is right click the button you want for it?
- Not seen by the builder.

### DJ-19: how much a person likes you (`bevyrrowind scene level-talk-lab`, camera `talk`, noon, clear)
- Kind: test scene, awaiting owner (2026-12-23). On in this scene, off in the game (`ui.dialogue.standing`). Insert: "How much they like you (talk window)" shows and hides it in the open window.
- Do: F11, walk to Arrille, talk. Persuasion: Admire a few times, a bribe. Barter: buy something at the asked price. Goodbye, then talk again.
- Look for: under the name a thin bar in the text's colour and "NN/100"; both move at once; after Goodbye only part of it lasts. Off: no gap.
- Reach: `mw_rpg_bevy` `admire_moves_the_standing_at_once`, `a_good_deal_moves_it` (made-up records); `mw_exterior_bevy` `the_talk_lab_kit_sends_each_lab_command_and_confirms_it` (the switch is on the panel).
- Questions: (1) Is it clear without a word that this is how much the person likes you? (2) Does it move at once after Admire, a bribe and a deal? (3) Is it quiet enough, and easy to read? (4) Do you want it on in the game?
- Not seen by the builder.

### DJ-20: a light on the person talked to (`bevyrrowind scene level-talk-night`, camera `talk`, midnight, clear)
- Kind: test scene, awaiting owner (2026-12-25). On in this scene, off in the game (`light.face.enabled`).
- Do: F11, walk to Arrille, talk. Insert: "Light on who you talk to, in the dark" switches it during the talk, the slider makes it brighter.
- Look for: a soft warm light on the face from beside the camera; it comes and goes softly; the ground behind stays as it was. By day there is none.
- Reach: `sf_sky_bevy` `face_light::tests`, `mw_rpg_bevy` `the_camera_has_the_speaker_while_the_talk_is_open`, `mw_exterior_bevy` `the_talk_lab_kit_sends_each_lab_command_and_confirms_it`.
- Questions: (1) Can you read the face with it, and does the night still look like night? (2) Does it come and go softly? (3) Is what stands behind the person left as it was?
- Not seen by the builder.

### UI-START: the start page (`cargo run -p sf_ui_screens --example start_page`)
- Kind: test scene over a made-up game, awaiting owner (2026-12-24). No Morrowind needed. The page in the game: UI-START-GAME.
- Do: Insert opens the panel with one row, State: First time, Preparing, Part left for later, Part failed, Mod added, Everything ready. Click through them and use the page's buttons, also with keys or a pad. Quit ends the example.
- Look for: one large button (Play, Prepare or Cancel) that Enter presses. Preparing takes about two minutes and moves; Cancel stops it. Details: "Try again" on the failed part, "Skip for now" on Far coast and Night lamps in First time. Mods: "Add mods" brings two more, one press each; moving "Better ropes" under "Full rigging" changes who loses files (Details of a mod).
- Details starts with the game's folder: "Another folder" takes the next of the file (the second has a long path and lacks something), and every ready part is "To check". No such button in Preparing.
- What has no place in the example (Play, the mods folder) says so on one line at the bottom.
- Its texts are in `superfargoth/crates/sf_ui_screens/examples/start_page/harbour.ron`; press a state again after saving the file.
- Reach: `cargo test -p sf_ui_screens --example start_page` (the panel, all six states, every button).
- Questions: (1) Is it clear in every state what to press next? (2) Does Details tell you enough about a part that failed or was left for later? (3) Can you add, switch and order mods without being told how? (4) Do you want this page at every start of the game?
- Not seen by the builder.

### UI-START-GAME: the start page before the real game (`bevyrrowind --setup page`)
- Kind: the game itself, awaiting owner (2026-12-24). Needs Morrowind; look at UI-START first. Off in the game unless started this way.
- Do: Details, then Mods. Add a mod's folder, press "Save and play"; when the game asks for it, let it prepare. In the game: main menu, Options, Gameplay, "Prepare the world again" leads to the old screen.
- To keep it: `ui.setup.start_page = true` in `tunables.toml` of the user data folder. Then every start opens it, "Prepare the world again" too.
- Look for: the page is there at once and says that it checks; Play leads to the game's main menu and never back to the page; the window closes and opens once in between.
- Reach: `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`.
- Questions: (1) Is the page there at once with your real game? (2) Are your mods listed with the right names, and is the one you switched off gone in the game? (3) Should every start open it?
- Not seen by the builder, and never run over a real Morrowind.
