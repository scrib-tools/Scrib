**FIRST, 25th 12:00: the talk screen, before every other row.** The owner called today's "atrociously ugly" and picked from a sketch: "Golden column could work, but it's best to offer the ability to switch to future players", "the bar can be shown but it should be named differently [...] 'disposition' or something like that." Branch `claude/after-talk` from `origin/claude/after`; into `claude/after` by 15:30.
1. **The layout is a file.** Where the person's words, the topics, the services, the bar and goodbye stand, how wide, framed or not, on which side the camera leaves the person: one layout sheet or record per layout, one more layout needs a file and no Rust. Today it is Rust: `SHARES`, `CLEAR`, `ground()` in `superfargoth/crates/sf_ui_screens/src/dialogue.rs`.
2. **`golden column`, the default:** the person stands at the left, seen from the front and lit; at the right one framed column with the words on top, topics and services in the same frame, goodbye at its foot. Nothing over the face. Readable at 720p and 4K, by mouse, keys and pad.
3. **Options, Interface: "Conversation layout"**, changed live. Then the second, `face to face`: the words as a subtitle below, topics beside the person. Then the third, `band`: face above, one wide frame below. The first must be good before the second begins.
4. **The bar** (`ui.dialogue.standing`) on by default, named "Disposition", with its number; today only the number shows (`dialogue-standing` in `l10n/en/bevyrrowind.ftl`).
5. Colours and frames come from the theme; lane `screens` makes the golden one now (`claude/after-golden`), do not touch its files. A scene in the sample with a made-up person and all three layouts on its panel.

# V1, READY by 2026-12-24 20:00, before everything else (owner, 2026-12-24, 17:20): three small rows on #22
"lane DONE" does not end the lane. One slice, one READY hash; what is not ready at 20:00 stays on the branch.
1. **"I am stuck" in the pause menu.** The player was caught in Balmora's archway three times (BG-421) and nothing frees a wedged body. A row in the pause menu, with a yes/no question, puts the player on the nearest ground they can walk on. Engine part: ask the navmesh for the nearest free standing place around the body, not the one it is wedged in (a few metres away, capsule tested for room); no navmesh: `PlayerMode::last_ground`, else the arrival spot (`mw_player_bevy/src/lib.rs`, `guard_fall` about :1188 does that for a fall: share it, do not copy). Works indoors. Not while dead or in a fight. Tests: a body wedged between two walls comes free; nobody lands in a wall, outside a closed room or on a roof.
2. **Ground parallax as an options row.** `texture.parallax.enabled` is a live switch of the dev panel only (`mw_devtools_bevy/src/live_switches.rs`:92, `part_switches.rs`:88; its values are in `mw_assets/src/map_ab.rs`). Give it a player row like `terrain.blend.enabled` has: declared `Scope::Player`, live, kept after a restart, one source of truth with the dev panel. Say in the pull request whether it reaches the terrain's own material or only objects; the owner means the ground, so if the ground has a switch of its own, that one gets the row.
3. **Terrain blending** has its row already (Options, Advanced, generated from `terrain.blend.enabled`). Check that it is easy to find: a plain Fluent label ("Blend objects into the ground") and help line for both, next to each other. The default stays off.
Texts short and plain, no sales words.

---

# Lane `claude/lane-menu`
Your order: `docs/briefs/lane-menu/ORDER.md` on the branch `claude/lane-menu`. If that file is gone, the lane is done: end at once.

# New first row (2026-12-23, 14:30), before what is left of your order: the first start
The owner answered the sheet about the first start (it exists only on the laptop; what you need is here). It counts for version 1: READY by 2026-12-24 20:00.
- **Decided by the owner:** it happens inside the game, no separate launcher. While it prepares, the player sees the progress only. No making of a character there, now or later: that happens in the world.
- **Not yours:** the preparation itself (`bevyrrowind bake`, 19 minutes today, "none of that has ever been optimized"). It is being made much faster at the same time, by others: do not
  edit the steps in `mw_bake`, nor `sf_bake`'s planner and store. Put no number of minutes in any text: the time left is always computed.
- **Before you build:** `bevyrrowind/docs/specs/setup.md` (a draft: correct it with these decisions; downloads, licences and mod list import are not part of this row), the heading "What bakes
  when" of `superfargoth/docs/specs/bake.md`, `mw_install/src/lib.rs` (it already finds Steam, GOG and the registry), the check at the start in `apps/bevyrrowind/src/main.rs` ("no baked products").

What the player gets:
1. A start without prepared data opens this screen instead of the menu. Found: the folder is shown, one button starts. Not found: it says where it looked, and a folder can be picked, typed or
   dropped on the window. A wrong folder is refused at once with the reason. The choice is remembered.
2. One bar, the name of the step in plain words, and the time really left, from what is done and how long it took. When something fails: what failed, and "try again"; what is finished stays.
3. Leaving or closing at any moment is safe; the next start goes on from there. When it is done, the main menu opens by itself without a restart. If that proves too large for the 24th:
   the game restarts itself, and the pull request says so.
4. Nothing changed: straight to the menu. A mod was added or removed: the same screen, for that part only. From Options: "Prepare again".

How it is cut:
- The framework (`superfargoth/`) gets a list of steps as data (a check, an action, required or not), a small type for progress (stage, done, total, seconds; sent from a background thread, with
  a way to stop) and the screen, in the theme, by mouse, keys and pad. It names no game. Morrowind's steps and texts are the adapter's and its files (Fluent).
- `mw_boot_bevy/src/bake.rs` `run` only reports each phase's begin, count and end to that type and asks it whether to stop: small edits, in a commit of their own, because the others change this file too.
- Tests with made-up steps: not found, wrong folder, a failure and another try, stopped and gone on, nothing to do, one more step added by a file alone. A clickable sketch under `docs/reviews/`.
- The command `bevyrrowind bake` stays as it is for developers, with the same progress as lines.
In two slices, each READY for itself: first the steps, the progress and the screen with made-up steps; then the real ones.

# New row (2026-12-23, 22:35), right after the first start: character creation exactly as in the original
The owner's answer to the sheet of 946dbf14f: "we should port the exact same as Morrowind first, then yeah the plan you have for a generic one is okay". So the classic version first, by their order (the rule
"never build the classic side early" does not hold here); the generic one of the sheet (look A, plain dark, then the other ways to a class for any game) comes after it, not before version 1.
- **Reference:** OpenMW, read and ported, file and commit cited: `apps/openmw/mwgui/charactercreation.cpp` (order, going back, what follows what), `race.cpp`, `class.cpp`, `birth.cpp`, `review.cpp`, `textinput.cpp`,
  and the window layouts beside them. Whatever they do, we do: the same questions, fields, order, texts (from the player's own data) and results. Doubt is settled by that source, never by memory.
- **Slice 1, the windows:** name, race (turning head and body, sex, face, hair, skills, specials), class by all three ways (the ten questions, the list, making one's own), birthsign, review with going back to each.
  New Game opens them in the original's order. That order puts the name first; the owner said earlier today that it should come last and now "the exact same": keep the order in the record file, original first,
  so one line changes it.
- **Slice 2, the opening:** the original's own scripts open them, on the ship and in the census office (`EnableNameMenu`, `EnableRaceMenu`, `EnableClassMenu`, `EnableBirthMenu`, `EnableStatReviewMenu` and what the
  chargen scripts need besides). No such instruction was found in our Rust code by name on 2026-12-23: check first, then add them to the script runner. New Game then starts on the ship.
- It is content and adapter work in `bevyrrowind/`; the framework names no game. Today's tabbed screen stays, switchable in the record file, and is what version 1 ships with unless a slice is READY and green by
  2026-12-24 20:00. Tests: each way to a class, going back, the same numbers as OpenMW for a race, class and sign. No looks until the owner's sitting on the 25th.

