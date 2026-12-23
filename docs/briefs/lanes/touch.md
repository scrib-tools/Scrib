# Lane `claude/lane-touch`: new rows (owner, 2026-12-23, 12:37: priorities for version 1)

`COMMON.md` first. These rows are not done, so "lane DONE" in the pull request does not end the lane. The rules for the machine and for delivering are those of
your old order (`docs/briefs/lane-touch/ORDER.md`; if you removed it: `git log --all -- docs/briefs/lane-touch/ORDER.md` finds it). First let your READY hash get its green run,
then go on on top of it. One commit-sized slice at a time, READY after each row.

1. **A weapon breaks a crate** (row C14 of `docs/roadmaps/combat.md`, never built). Today only the developer key, a bash of a lock, fire, falls and throws write `PropDamage`
   (`sf_interaction_bevy/src/destroy.rs`); a swing or an arrow passes through a crate, a barrel, a pot. Build it in the engine: a melee sweep and a projectile that meet a
   breakable object damage it once per blow, by the weapon's damage and kind and the object's material, with the culprit named (noise, crime and spill already hang on it).
   Which objects break and how much they hold stays data. Bare hands too, weaker. The blow is seen: the impact cue of the material, the pieces, the loot.
   On by default: it is a repair, the owner has asked for it more than once. Tests over made-up content from the attack key to the loot on the ground. Also a crate in the
   touch lab, and what a mod writes to make one more object breakable.
   With it: baskets break (BG-156), pieces keep their size while they fade (BG-155), a carried or thrown object breaks where it is (BG-139, check that it is on main).
2. **The map as a real object** (ROADMAP CHAIN-5b; design `superfargoth/docs/specs/map-in-hand.md`, nothing built): H2 first, the sheet held in both hands in a small test
   level, then MAP3b2 and MAP3b3. The owner has confirmed the direction, no new sheet. No new clip, no new key: the map key opens it.
3. **The journal as a real object**: a book held in the hands and read on its pages, on the same parts as the map (`book.read` in `bevyrrowind/base/records/object_use.ron` is the
   grip). A short design section first (pages, turning, finding a quest, following it, text that stays readable at night and on a small screen, gamepad), then the build. What it
   shows is the existing journal's view-model, no second copy of the logic. Books and notes found in the world after it, on the same parts.

2 and 3 stand behind one switch each, off until the owner's sitting on the 25th; the flat screens stay as they are and as an option. For each say exactly how to try it.
`claude/lane-screens` owned the map screen: from now on what is held in the hands is yours, the flat screens stay theirs. The combat lane owns `sf_combat`: keep your change
there small and generic, and say in the pull request which files you touched.
