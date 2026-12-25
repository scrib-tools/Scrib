# Ships (lane `ship`, branch `claude/after-ship-aboard`)

**To see it:** `cargo run -p sf_sample ship` (made-up content). One starts behind the wheel of a wooden ship at anchor on a swell. E takes a place, the walking
keys work it, E or a jump lets go: anchor at the bow (W raises), sail height left of the mast (W lowers it), its angle right of it (A, D), wheel aft (A, D).
A gap in the rail on either side: one jumps off there and climbs back by the ladder below (E, then W up, S down).
Options, Game, "Sail with the wheel only" (off): at the wheel W sails, S slows and stops, A and D steer; anchor and sails look after themselves.
Look for: is it clear what each place does, do they answer at a good pace, does it lean without lying down, does one get back aboard?
Researched: spec `superfargoth/docs/specs/ships.md`, page `docs/reviews/sheet-ships-2026-12-25.html`. The owner, 25 December: by hand is the default, the wheel
only as a choice, no sinking yet.

## Works
- `sf_ship` (pure): a ship as data: parts, what displaces water, dry rooms, sails, rudder, anchor, `stations`; `sail.rs` its forces; `alone.rs` the wheel only.
- `sf_ship_bevy`: `launch`, dry rooms that follow the hull, `crew` (stations through `sf_interaction`). Tunables `ship.wheel_only`, `ship.wheel_only.pull`.
- Level word `ships`; one more ship, place or ladder is an entry in a level file. A ladder is a station that works nothing.
- Without a ship nothing of it runs. No level of Morrowind has one.

## Tests (Linux, 25 December; CI never ran)
On the merge with `claude/after`: `sf_ship`, `sf_ship_bevy` and the sample's `ship::` and `playtest::` by name; clippy of the three crates just before that merge.
Wheel only: 1.9 m/s after 10 s from anchor, stopped 20 s after letting go. Ladders: overboard, up, down again, on both sides of a ship on the swell.
The sample's other tests, one merge earlier: 191 green, one red (`playtest::it_runs_the_same_in_another_process`, its program was rebuilt meanwhile), green since. Not run: `mw_*` tests (none changed), `cargo deny`, `cargo hakari` (`sf_ship_bevy` got
`sf_tunables`, `sf_tunables_bevy`). Nobody has seen any of it.

## Known, not done
- The sea is still DRAWN inside the hull: only the query knows the room is dry (Next, 1).
- By hand, a ship under sail leaves behind who fell off; with the wheel only it stops by itself.
- People of the game neither stand on deck nor man a station (the sample's people are fixed bodies).
- No picture of how far sail and anchor are; the prompt does not say which way to push.
- Sail area, glide, rudder, paces, the 0.5 of `pull` are guesses nobody has felt. No cost measured. Not saved. No splash, wake or sound.
- `ships` holds the whole ship in the level file; a record kind would let levels share one.
- The other game reads the level word but launches nothing: call `sf_ship_bevy::launch` in its level host (`mw_exterior_bevy`).

## Next
1. The drawn sea out of the hull (V3 of `water-volumes.md`), not begun. `WaterParams` (`sf_water_bevy/src/material.rs`, twin in `water_common.wesl`, filled by `params`
   in `lib.rs`) is shared by the water draw, its motion vectors and the waterline: a count and a few turned boxes in it, `discard` inside them at the top of `fragment` in
   `water_material.wesl` and `water_velocity.wesl`, for rooms that are boxes. The sample writes them from each ship's `GlobalTransform` and `dry`.
2. A person of the game on deck; IN11c3a (ride with pitch and roll).

## Lines for the shared files
- CHANGELOG: Ships float, sail by wind, keel, rudder and anchor, and are worked by hand from places on deck (`cargo run -p sf_sample ship`).
- CHANGELOG: Overboard and back: a gap in the rail and a ladder on either side; as a choice in Options one sails with the wheel only.
- SYSTEMS: a row "Ships": ships.md, `sf_ship`, `sf_ship_bevy`.

MERGED: `claude/after-ship-aboard` (ladders, wheel only). The lane's next branch: `claude/after-ship-dry-sea` (Next, 1).
