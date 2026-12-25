**FIRST, changed 25th 11:25. BG-576 is solved by the relay (splashes were born but 1 to 3 cm and nearly clear; its new sizes in `records/fx/rain_splash.ron` come with its next push): do not touch that file. Yours is BG-577:** lit particles (smoke, splashes, mist) get no light of the sky by day. `Weather::lights` (`sf_fx_bevy/src/pool.rs`) reads the camera's `AmbientLight`, which the sky keeps at 0 once the sun is above -4 degrees, so only the low sun lights them: brown smoke, splashes darker than the ground under a grey sky. Wanted: the same light of the sky that surfaces get (`sf_render_order_bevy/src/light.rs`), day and night, no second constant. The water's spray (`sf_water_fx_bevy/src/lib.rs`, about line 245) reads the same value: check it too. A headless test: at noon under a grey sky the light handed to the particles is not 0. Into `claude/after` by 13:15.

**Second, 25th 11:55, right after BG-577. The owner on the flames and smoke they see in the game (Morrowind's own flat sprites): "flames and smoke and so on should look realistic yes. right now it looks like shit".** Realistic is the goal. From Morrowind come only the place, the size of the source, the warm colour and how strong it is; not its sprites and not its few big discs. Wanted: fire that reads as fire on a torch, a candle, a fire pit and a brazier, with smoke that curls, thins and is lit by fire and sky, sparks, heat haze (built, `after-haze`), a glow that fits the light it throws. Shader discs with guessed numbers are not enough: read how shipped games do it (flipbooks from a fluid simulation, blending between frames with motion vectors, temperature to colour, soft edges, light in the smoke from several sides), opened sources only. Pictures: free ones whose licence you opened (CC0 first), or made by a small offline fluid simulation of ours; none of Morrowind's in git. The recipes of `renzora/engine` (`assets/particles`, MIT or Apache-2.0, provenance of its pictures unconfirmed) are fine as starting numbers. All of it in effect files; one scene with torch, candle, fire pit, chimney and a switch old / new. The relay's new flames for Morrowind's own fires (`mw.particles.stand_ins`) come into `claude/after` by 13:15: go on from them, tell the relay's files apart by its handoff. First version in `claude/after` by 16:30, better ones until 19:00.

# AFTER V1 (2026-12-24, afternoon): rain, smoke and fire on the new particles
**Two runs are at work since 18:52 (11:52 UTC) on the 24th.** The one that fired at 18:33 (11:33 UTC) has rows 1 to 4 below and the branch `claude/after-particles`; its scene of fires, `level-fire`, is already written. The one that fired at 18:52: stop on that branch, push nothing there, and take the row `splashes` of `NEXT.md` (branch `claude/after-splashes`; its needs of `sf_fx` small and generic). Later runs: ignore this paragraph.
`AFTER-V1.md` first. Repairs on #21 (`claude/lane-touch`) come before this; nothing of this goes onto that branch. Branch for this: `claude/after-particles`. "lane DONE" does not end the lane.
**The owner wants** rain and Morrowind's own emitters (torch flames, chimney smoke, steam, braziers) on the GPU particle system (`sf_fx`, `sf_fx_bevy`, `bevy_hanabi`; `superfargoth/docs/specs/particles.md`, wiki and ledger `particles.md`). It is off in the game until its look: keep it so.
1. **Morrowind's emitters.** Today `bevyrrowind/crates/mw_assets/src/particles.rs` moves them on the processor. Convert a model's emitter into an effect of `sf_fx` (rate, life, speed, size, colour, gravity, texture, blend) in the adapter; what the effect format lacks is added to it generically. The old path stays as the other arm of one switch. Tests on made-up emitters: same count, life and extent as the old path. Many of the same (a hundred torches), far ones and unseen ones must cost little: count them.
2. **Smoke and fire that look modern**, as effect files: soft edges where a sprite meets a wall, light from the scene, bending with the wind, a flame that glows by the emitter classes (`emitters.md`). Read first how shipped games do it (opened sources).
3. **Rain.** `sf_precip_bevy` already draws rain and snow on the graphics card without simulation, and roofs stop it. Check in code and sources whether moving the drops gains anything, and write the answer down; if not, they stay. Missing for certain: splashes on the ground, on water and on roofs, drips from edges, mist in heavy rain. Build those on `sf_fx`, from the rain's own strength, wind and shelter map.
4. One synthetic scene: torches, a chimney, a fire, rain from drizzle to storm on the panel, old and new side by side by a switch.
The cloth lane (`gaps.md`) writes the shared wind: read whatever `main` has today, and do not build a second one.

---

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
