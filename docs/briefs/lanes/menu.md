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
