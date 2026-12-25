# Ships (lane `ship`, branch `claude/after-ship-crew`)

**To see it:** `cargo run -p sf_sample ship` (the engine's sample, made-up content). One starts behind the wheel of a wooden ship at anchor on a swell. E takes a
place, the walking keys work it, E or a jump lets go. At the bow the anchor (W raises, S drops), left of the mast the sail's height (W lowers it, S raises it), right of
the mast its angle (A, D), aft the wheel (A, D). No switch: without a ship in the level nothing of it runs, and no level of Morrowind has one.
Look for: is it clear what each place does, do they answer at a good pace, does it make way, does it lean without lying down, does one stay on the deck?
Researched: spec `superfargoth/docs/specs/ships.md`, page `docs/reviews/sheet-ships-2026-12-25.html` (three ways to sail, two questions, no answer yet).

## Works (row `ship-float`)
- `sf_ship`: a ship as data (parts, what displaces water, mass, dry rooms). `sf_ship_bevy`: `launch` and the rooms that follow the hull.
- Row `ship-sail`: sails, rudder, anchor and the hull's glide are values of the ship in the level file; `Helm::controls` says how they stand (sail set and turned, wheel, anchor),
  `controls` in the level how they stand at the start. The sea's wind pushes them (`ShipWind`, written by the host). `forgiving` is option B (over 0) or C (0) of the page.
- Level word `ships` (`sf_level/src/ships.rs`). One more ship needs an entry in a level file.
- `Layer::VESSEL` (`sf_physics`): ground for whoever is aboard, no force from characters, keeps its mass (items are clamped to 60 kg), hits the bed and docks.
- `WorldspaceWater::set_moving_dry`: dry rooms that move, beside a level's own.
- A hull's own rooms keep no water off the points that carry it (`FloatBody::hull`, `sample_round_hull`); without that it sank.
- Tests, Linux, 25 December, green: `sf_ship` 2, `sf_ship_bevy` 3, `sf_buoyancy_bevy` 10, `sf_physics` 101, `sf_physics_bevy` 58, `sf_water` 312, `sf_level` 46, the sample's
  `it ship::` (keel 1.90 to 1.17 m deep, at most 5.7 degrees, on the deck in 60 of 60 looks, standing still). Censuses, wiki refs, design check. Not run: walking on the deck,
  the sample's other tests, all `mw_*` tests but `mw_environment_bevy` float 9 (green; three game crates compile; `Layer::WORLD` and `GROUND_LAYERS` now hold `VESSEL`), `cargo deny`, `cargo hakari`, CI.

- Row `ship-sail`, tests by name, Linux, 25 December, on the merge: `sf_ship` 7, `sf_ship_bevy` 6, `sf_water` buoyancy 13, `sf_buoyancy_bevy` 5 of 11, the sample's `it ship::` (18 m in 10 s
  under sail, at most 8.5 degrees of lean, 48 degrees of turning in 10 s at full wheel, one stands within 3 cm of one's place on the deck). Clippy of the six crates, `mw_environment_bevy` compiles.
  Not run: the whole suites of `sf_water`, `sf_buoyancy_bevy`, `sf_level` and the sample, `cargo deny`, `cargo hakari` (`sf_ship_bevy` got the dependency `sf_controller`), CI.

- Row `ship-crew`: `stations` in the level file, `sf_ship_bevy::crew`, and four kinds of use in the sample's `records/objects.ron`. One more place needs an entry in the level
  file. Tests, Linux, 25 December: `sf_ship` 9, `sf_ship_bevy` 10, the sample by module on the merge (`ship`, `use_objects`, `host`, `items`, `making`, `search`) 32: a player finds each place by its
  prompt, works it with the keys, and the ship sails over 10 m in 15 s. Clippy of the three crates. Not run: the sample's other tests, `sf_level`, all `mw_*` (none changed), `cargo deny`,
  `cargo hakari` (`sf_ship_bevy` got `sf_action_bevy`, `sf_interaction_bevy`, `sf_records`, `log`), CI. Nobody has seen it.

## Known, not done
- The prompt does not say which way to push, and no picture on the screen shows how far the sail is down or the anchor up: one sees it on the sail and the turning gear.
- People of the game do not man a station yet; `Station::work` takes numbers, so they can.
- The numbers of the ship in `ship.ron` (sail area, glide, rudder) are guesses that sail well in a test; nobody has felt them.
- The sea is still DRAWN inside the hull: only the query knows the room is dry. That is V3 of `water-volumes.md` (cut the drawn sea by the dry rooms); `set_moving_dry` has them.
- `ships` holds the whole ship in the level file; a record kind, so that levels share one ship, is a small step.
- The other game reads the level word but launches nothing: call `sf_ship_bevy::launch` in its level host (`mw_exterior_bevy`, `BuoyancyPlugin<Water>` is there already).
- Not saved. No splash, wake or sound. Nobody has seen it, no cost is measured.

## Next
1. `ship-aboard`, branch `claude/after-ship-aboard` (IN11c3a: ride with pitch and roll; a ladder on the hull to climb back by; a person who stands on deck).
2. The drawn sea out of the hull (V3 of `water-volumes.md`).

## Lines for the shared files
- CHANGELOG: Ships float: a hull from a level file rides the waves, its hold stays dry, one stands on its deck (`cargo run -p sf_sample ship`).
- CHANGELOG: Ships sail: sail, keel, rudder and anchor are values in the level file, the sea's wind pushes them.
- CHANGELOG: Ships are worked by hand: anchor, sail and wheel are places on deck (`cargo run -p sf_sample ship`).
- SYSTEMS: a row "Ships": ships.md, `sf_ship`, `sf_ship_bevy`.

MERGED: `claude/after-ship-float`, `claude/after-ship-sail`, `claude/after-ship-crew`. The next run takes `claude/after-ship-aboard`.
