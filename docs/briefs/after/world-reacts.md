**For the owner:** magic now changes the world, in one test scene: `bevyrrowind scene level-world-reacts`. You know a fire, a water and a frost bolt (X casts, the next-spell key picks). Light a crate and watch the fire go along the row; water stops it; frost makes the floor slippery and people slow; the puddle and rain put fire out. The switch is on the panel (Insert), first row; in the game itself it is off.

# world-reacts (lane items, branch `claude/after-world-reacts`)

**Burning grass is built** (owner, 25th 15:19: "burning grass early"; friends burn too). In the same scene: a fire bolt on the green lawn behind the crates; the fire goes
over all of it and whoever stands in it burns. Outdoors in the game with the switch on, grass burns wherever plants grow, and the plants are gone there for 90 s.
**Look at first:** whether plants really vanish and come back (only tested on a copy of the buffers), and how many flames a wide fire shows (`fx.max_instances` 64).
**Next:** blades of grass (`groundcover.blades.enabled`) still stand on burnt ground; scorched ground has no look; then "After this slice".
Files: `sf_reactions_bevy/src/turf.rs`, `Cleared` in `sf_groundcover_bevy/src/residency.rs`, `grow`, `lawn`, `scorch` in `mw_exterior_bevy/src/reacts.rs`.
Tested: `tests_turf.rs` (sf_reactions_bevy), `cleared_squares_...` (sf_groundcover_bevy), the shipped lawn with the player's own bolt (`world_reacts_tests.rs`), the shipped plants (`reacts.rs`).
Not tested: whether a friend you burn turns on you.

**Researched (2026-12-25, after the building).** Page for the owner, answered: `docs/reviews/sheet-world-reacts-2026-12-25.html` (A as built, B wild, C spells only).
What the comparison changed: every lake, river and sea puts out who burns (`place.water`, `Bathed`), before only a level's puddle did.
All tests of `mw_exterior_bevy`, `mw_environment_bevy`, `sf_reactions_bevy`, `sf_burning_things_bevy` and their clippy were green at 16:00.
Everything before burning grass is in `claude/after`; burning grass came after the last cut (25th, 20:12) and is ONLY on `claude/after-world-reacts`: merge that branch first. Zelda, Divinity, Baldur's Gate 3 and Far Cry 2 could not be opened from here.

**State (2026-12-25):** all steps done, awaiting the owner's look (check CB-REACTS, `bevyrrowind/docs/visual-checks/combat.md`).
**Nobody has seen it:** no window was opened. How fire, steam, drips, ice and burnt crates look, and every number (times, reach, grip, damage), are guesses. **CI never ran.**
Spec: `superfargoth/docs/specs/reacting-world.md`; wiki: `docs/wiki/engine/rpg-and-scripting.md`.

## Built
- Engine: `sf_effects::world` (records `sf.effects.state`, `sf.effects.reaction`), `sf_reactions_bevy`, `MoverParams::grip` and `pace`, `sf_level::Object::tags`.
- Game: `mw_rpg_bevy/src/cast/world.rs` (bolts, bodies), `mw_exterior_bevy/src/reacts.rs` (level objects, rain, the panel's `start_over`).
- Content: `bevyrrowind/base/records/world_reacts.ron` (8 states, 11 reactions, the water and frost bolts), particles `fx/ice_mist`, `smoulder`, `steam`, `wet_drips`. One more state, reaction or bolt: a line there.
- Scene: `base/levels/world-reacts.ron` + `.kit.ron`. The right one of the two dummies is a sparring partner: the panel lets them come at you, so that a slowed body can be seen.
- `level-particles` now allows 128 emitters (`fx.max_instances`): its 64 were full before the four new effects.

## Decided here
- Fire that spreads is `spread.fire`, not `element.fire`: it lights what is dry, but only a bolt dries what is wet. Otherwise a crate just put out would be dried and lit again by its neighbour within two seconds.
- A burnt crate never burns again (until "Everything as at the start"). Burning bodies do not light others.
- Frost on a dry thing does nothing; on bare ground, a puddle or a wet thing it freezes.

## Tested (headless, the shipped files, the player's own casts)
`level/world_reacts_tests.rs`: records without a fault, panel bound; the next crates catch, water stops the row; stone gets wet and does not burn; feet glide on ice; a chilled body is slow, then well again; a dummy burns on and stops in the puddle, so does the player beside a burning crate; deep water puts a body out (who is in it is made up there: the level has no lake); rain puts out; off, nothing lasts.
`weather_pick_tests.rs`: the panel's "Rain" reaches `Rain`, "Clear" ends it (in the fire level, the same row).
**Not tested:** the whole game with this scene (window, renderer); the sparring partner reaching you while slowed; frames with everything burning (cost not measured).

## Known
- Ice and wet ground show by particles only; no surface changes its look. A burnt crate stays whole. No sounds of their own.
- States are not in saves.

## Lines for the shared lists (not written there)
- CHANGELOG: World reacts: fire spreads over wood, water and rain put it out, frost makes slippery ice and slow bodies, all as records; off in the game, on in scene `level-world-reacts`.
- ROADMAP: world-reacts `[~]`, built, awaiting owner (CB-REACTS).

## After this slice
Fire that things catch from hands and lamps is lane `hands` (fire-and-things.md).
States in saves; the game's old fire and frost effects tagged by data; real objects tagged by their material; touch spells, torches and lightning as stimuli; people who react to fire; a look for ice and burnt surfaces.
