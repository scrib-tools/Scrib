# Ships: hulls that float, sail and carry people

Status 2026-12-25: slices 1 to 3 (`ship-float`, `ship-sail`, `ship-crew`) built, slice 4 (`ship-aboard`) built but for people of the game, slice 5 not. Research of 2026-11-25:
`docs/research/gameplay-2026-11-25/ships.md` (reuse it). Decks and based movement: [interaction-vehicles.md](interaction-vehicles.md).
Floating: [buoyancy.md](buoyancy.md). Dry rooms: [water-volumes.md](water-volumes.md).

## Industry comparison

| Source opened 2026-12-25 | How it does it | Ours |
|---|---|---|
| Crest, [BoatProbes.cs](https://github.com/wave-harmonic/crest/blob/master/crest/Assets/Crest/Crest/Scripts/Interaction/BoatProbes.cs) | Weighted force points, each pushed up by its depth under the wave; drag against the water's own velocity, apart for up, side and forward; turning is a torque that also heels the boat; waves shorter than 12 m are left out | The same points (pontoons). Side drag far above forward drag is the keel. The rudder pushes at the stern, so the heel comes by itself |
| Jolt, [BoatTest.cpp](https://github.com/jrouwe/JoltPhysics/blob/master/Samples/Tests/Water/BoatTest.cpp) | Centre of mass moved down by half the boat's height, so that it rights itself; thrust and steering act at the stern and only while that point is under water | Ballast: the floating volume sits higher than the centre of mass. Rudder and keel work only by their wet share |
| Crest, [clipping](https://github.com/wave-harmonic/crest/blob/master/docs/user/clipping.rst) | A hull cuts a hole in the drawn surface; overlapping shapes cut wrongly; what is under water is not cut | Dry volumes, already in the query; the drawn sea has to follow (V3 of water-volumes.md) |
| [SailingSim](https://github.com/nsmoly/SailingSim) | A rough model is enough for a game; one can tack, get stuck in the wind, be blown backwards | The same three things are our tests of `ship-sail` |

Not opened, their hosts are blocked here: Rare's talk, the Sea of Thieves wiki, Kerner's articles on hull triangles. What the
research of 25 November says of them was not checked again; no claim on the page rests on them.

## Reuse check

- Bevy: no physics. Crates: no ship or buoyancy crate for rapier (buoyancy.md, 2026-11-27); not searched again.
- Ours, used as they are: `sf_buoyancy_bevy` (pontoons, water forces), `sf_water::DryVolumes` (moves), based movement of `sf_controller`,
  `sf_interaction` slots, `sf_wind`.
- Hull triangles (Kerner) are not built: a hull's pontoons are a grid the file states. Swap them if the owner misses slamming.

## Owner

- 2026-11-25: "Ships are walkable moving decks (Sea of Thieves)", never a mount; people put no force on a deck; one may always leave.
- Before (`ship.md` on `claude/orders`): levers set the vehicle's values, real buoyancy on our waves, never water inside the hull.
- 2026-12-25: sail a ship as in Sea of Thieves. Page with options: `docs/reviews/sheet-ships-2026-12-25.html`.
- 2026-12-25, the answer: B (all by hand, forgiving) "is the DEFAULT, A too as a choice: \"A too would be nice (boats like mounts)\": wheel only,
  the rest by itself. Sinking: not yet."

## Design

- **`sf_ship`** (no Bevy): `ShipDef`, a file. `parts` are boxes one can stand on; `float` is the box that displaces water, cut in cells; `mass_kg`;
  `dry` are the rooms without water. One more ship needs a file. Later `sails`, `keel`, `rudder`, `anchor`, as values in the same file.
- **`sf_ship_bevy`**: a dynamic body of the parts, a `Floater` with the cells as pontoons, and after each physics step the ship's dry rooms put where
  the hull is. Later the forces of the controls, before the step, as impulses.
- **Controls are numbers**: sail set 0..1, sail angle, wheel, anchor. A thing one uses only changes its number, so a second person, a test or
  the net can do the same.
- Nothing runs without a ship in the world.

### Sail (slice 2)

- **A sail is a flat plate across the mast**: it is pushed along its normal by `0.5 rho A n |w| (w . n)`, `w` the wind the moving ship feels
  (apparent wind), `A` the area times how far it is let down. Nothing else is needed for the behaviour: with the wind `d` from behind the best
  angle is `d / 2`, dead against the wind no angle pulls, and a yard turned wrong pushes the ship back. How far a yard swings is the
  file's (`swing_deg`), so it is data how close to the wind a ship can go.
- **`forgiving`**, 0 to 1 (option B or C of the page is this number): a set sail always pulls ahead at least this share of what a following wind would.
- **The keel is the hull's drag**: `glide` scales the water's drag of the pontoons, `ahead` and `across`. They lie along the whole hull,
  so they also slow its turning, and what is out of the water does nothing.
- **The rudder** pushes the stern sideways by the square of the water's speed past it, as far as it is under water: no way on, no turning.
- **The anchor** catches when it is all the way down and the bed is no deeper than its chain. Then the bow is pulled back, level,
  beyond the slack; more than `holds_n` drags it along the bed.
- `sf_ship::sail` is pure: controls, wind and motion in, pushes at points out. The host gives the wind (`ShipWind`).

### Crew (slice 3)

- **A station is data** in `ShipDef::stations`: `(name, place: (size, at), interact: "<def>", works: [(what: Wheel | Anchor | Set(sail) | Yard(sail),
  by: Ahead | Right, per_s)])`. Its box is solid like a part of the hull. `per_s` under 0 works the other way round.
- **Taking one is a held use** (`sf_interaction_bevy/src/held.rs`): the record's `sf.interact.outcome` is `held: (until: [Jump, Hit])` and adds a state
  (`manned` in the sample); a second verb that `requires` the state removes it. Without `Move` in `until` the stick is free for the station.
- `sf_ship_bevy::crew` (`CrewPlugin`; the host puts `Stations::of(def, name)` on the ship). `work`, in `ActionSystems::Command` after
  `InteractionSystems::Apply`: the stick of whoever holds a station, read against their view, goes to `sf_ship::Station::work` and no longer to
  their feet. The deck carries someone who stands still, so no `Carried`. Everything stays where it was left.
- **Its place** follows the hull: `berth`, before the interaction step, inserts a station the index lacks (start, changed data, a world left and
  entered) and moves the others. A ship that is gone takes them along. Someone carried out of reach lets go.
- The numbers of `per_s` are guesses; nobody has felt them.

### Wheel only (the owner's option A)

- `ship.wheel_only`, off: a choice of the player (a row in the sample's options), for every ship. `sf_ship::alone`, pure.
- Whoever holds a station that works the wheel pushes ahead to go (anchor up, sails down), back to slow and stop (sails up, then the anchor),
  sideways to steer; the wheel comes back by itself. Each control moves at the pace of its own station. The other stations still work.
- Yards turn to half way between the wind the ship feels and the bow, which pulls ahead the most (tested against every other angle).
- A set sail pulls at least `ship.wheel_only.pull` (0.5, a guess) of a following wind, so that nobody is stuck facing the wind.
- A wheel nobody holds is a stop: the ship does not leave behind who fell off. (Decided by the agents, owner to confirm.)

### Aboard (slice 4)

- **A ladder is a station that works nothing**, its record a `Ladder` slot (`sf_interaction_bevy::ladder`). `berth` moves its frame with the hull,
  and the climber hangs on that frame, so they ride along (`reanchor`: a claim ends when its
  object moves too far, and a ship's way is not that). Its foot lies under water, where a swimmer reaches it; its top entrance is on deck.
- The sample's ship has a gap in the rail above each: one walks or jumps off there.
- With option B a ship under sail does sail away from who fell off: not solved.

## Slices

1. `ship-float`: a hull of data floats, rolls, comes to rest; its rooms are dry wherever it goes.
2. `ship-sail`: forces from the wind. Tests: no wind, no thrust; dead into the wind it stops; the anchor holds; left mirrors right.
3. `ship-crew`: wheel, ropes, anchor through `sf_interaction`.
4. `ship-aboard`: walk the rolling deck, fall off, climb back by a ladder on the hull (built); people of the game on deck (not: the sample's
   people are fixed bodies); IN11c3a.
5. The drawn sea is cut out of the dry rooms (water-volumes V3).
