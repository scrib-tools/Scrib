# Ships (lane `ship`, branch `claude/after-ship-float`)

**To see it:** `cargo run -p sf_sample ship` (the engine's sample, made-up content). One starts on the deck of a wooden ship on a swell. No switch: without a ship in
the level nothing of it runs, and no level of Morrowind has one. Look for: does it ride the waves calmly, does one stay on the deck, can one walk while it rolls?
Researched: spec `superfargoth/docs/specs/ships.md`, page `docs/reviews/sheet-ships-2026-12-25.html` (three ways to sail, two questions, no answer yet).

## Works (row `ship-float`)
- `sf_ship`: a ship as data (parts, what displaces water, mass, dry rooms). `sf_ship_bevy`: `launch` and the rooms that follow the hull.
- Level word `ships` (`sf_level/src/ships.rs`). One more ship needs an entry in a level file.
- `Layer::VESSEL` (`sf_physics`): ground for whoever is aboard, no force from characters, keeps its mass (items are clamped to 60 kg), hits the bed and docks.
- `WorldspaceWater::set_moving_dry`: dry rooms that move, beside a level's own.
- Tests: being run; see the next commit.

## Known, not done
- The sea is still DRAWN inside the hull: only the query knows the room is dry. That is V3 of `water-volumes.md` (cut the drawn sea by the dry rooms); `set_moving_dry` has them.
- `ships` holds the whole ship in the level file; a record kind, so that levels share one ship, is a small step.
- The other game reads the level word but launches nothing: call `sf_ship_bevy::launch` in its level host (`mw_exterior_bevy`, `BuoyancyPlugin<Water>` is there already).
- Not saved. No splash, wake or sound. Nobody has seen it, no cost is measured.

## Next
1. `ship-sail`: `sails`, `keel`, `rudder`, `anchor` in `ShipDef`; forces in `sf_ship` (pure), applied with `PhysicsWorld::push_at` in the set `BuoyancySystems::Apply`, wind from
   `sf_wind`. Drag of the pontoons is the same in all directions today; the keel adds the sideways part. Its tests are in the spec, "Slices" 2.
2. The drawn sea out of the hull. 3. `ship-crew`. 4. `ship-aboard` (IN11c3a: ride with pitch and roll; a ladder on the hull).

## Lines for the shared files
- CHANGELOG: Ships float: a hull from a level file rides the waves, its hold stays dry, one stands on its deck (`cargo run -p sf_sample ship`).
- SYSTEMS: a row "Ships": ships.md, `sf_ship`, `sf_ship_bevy`.
