# water-volumes: state (row of `NEXT.md`, lane tools, branch `claude/after-water-volumes`)

**For the owner to try:** scene `level-raised-water`, switch "Raised water and dry room" on its panel (Insert): swim in a pool 5 m up, let the
chute carry you down into the basin, dive to the orange room and walk in through its open door: dry floor, breath, clear sight.

Built 25 December: V1 (shapes, query), V4 but `carry`, V5 as a level of its own. Spec with what was built otherwise and why:
`superfargoth/docs/specs/water-volumes.md`; wiki `docs/wiki/engine/water-bodies.md`. CI never ran; nobody has seen it; no milliseconds.

## What works
- `sf_water/src/volume.rs`: closed meshes at any tilt and height, sheets closed by a depth, dry rooms; they can move (`place_volume`).
- Level words `volumes`, `dry` (`sf_level/src/volumes.rs`): Box, Slope, Pipe, Mesh. One more needs: a line in the level file.
- `sf_water_host_bevy/src/volumes.rs`: hands them to the water, draws the tops; both games call it. Switch `water.volume.enabled` (live; on, as
  nothing exists until content names one), `water.volume.reach`.
- Under water the look is now also that of a body drawn on its own mesh (`sf_water_bevy/src/medium.rs` `held_by`; before: the sea's).

## Tests
Linux, 25 December, all green: `sf_water` whole (307, V1 only), later its named ones (42); `sf_water_host_bevy` whole (8), `sf_level` 20 named; the sample's
`it foreign::` (6: a person walks up the stairs into the high pool and floats there; the room and its door are dry); `mw_exterior_bevy --lib level::` (298).
Clippy of `sf_water`, `sf_level`, `sf_water_bevy`, `sf_water_host_bevy`, `sf_sample`, `mw_exterior_bevy`, all targets. Censuses, catalog, wiki refs.
After them `claude/after` was merged once more: only clippy of the water host, the sample and `mw_exterior_bevy` ran on that.
Never run: `cargo hakari`, `cargo deny` (one manifest names two Bevy crates more). No test that a body rides the chute or that breath returns in the room:
only that the query says so.

## Known, not done
- V3: a sea is drawn through a hold that is only half under it; the water outside an open door is not seen from inside (accepted default).
- V2's raster: no foam or ripples round things in a volume. `carry` per volume (the current already carries swimmers and waders).
- Nothing in the engine moves a volume with a ship yet; Morrowind's adapter for the reference mod's node names is not built.

## Lines for the shared files
- CHANGELOG: Water in any closed shape at any height and dry rooms under water: level words `volumes`, `dry`; scene `level-raised-water` (WA-49).

MERGED: `claude/after-water-volumes`. Next: V3 (dry rooms clip the drawn sea), then V2's raster.
