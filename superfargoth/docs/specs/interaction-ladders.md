# Ladders (IN43)

As built 2026-12-22 for the player. (decided by the agents, owner to confirm)

- **Reuse check, comparison.** Source's `LadderMove` (source-sdk-2013 `gamemovement.cpp`) puts the player in a ladder move type and
  moves it along the wish against the ladder's normal, with no fixed path. Here a ladder is a chain with two ends, because
  characters need ends for a navmesh link. No crate does this for our controller.
- **Record**: a slot of kind `Ladder((chain, rung_spacing))` with a verb and two `entrances` (`Bottom`, `Top`), in the object's frame.
  The chain is where the feet go, bottom to top, about a body's radius off the rungs. Example: `touch/ladder` in the game's
  `records/touch.ron`. One more ladder needs: a file. `rung_spacing` is not read yet (no hands).
- **Core** `sf_interaction::ladder`: `LadderRide` (place on the chain, speed), its ends, the way the climber faces. No player types.
- **Shell** `sf_interaction_bevy::ladder`: a use claims the slot (one rider), the body glides onto the nearer end, forward and back of
  the stick as the view has them go up and down, a push past an end steps off at that entrance if `EndPoseFree` allows it. A jump
  lets go; so do a forced move (a hit), a teleport, a lost claim or def. A second use gets off within `interact.ladder.end_m` of
  an end. Every step is one `LadderReport`.
- **The body** is `sf_action_bevy::Carried`: put at a point each tick, no gravity, steering or collision, drawn between ticks, sensed as
  standing (so a fall counts from the let-go). The climb lane's `Operated` goes with it. Its `traversal_to` did not fit: it belongs
  to a warp move with one fixed end and a clip.
- **Save**: `Carried::rest` is the nearest free entrance; `ActionBody::resting` is what a save writes.
- **The game** (`mw_interaction_bevy::ladder`): refused with a text while carrying, sitting, when someone is on it, and any other use while
  climbing.

| Tunable | Default | Range | Source |
|---|---|---|---|
| `interact.ladder.speed_mps` | 1.2 | 0.3-4 | Guess |
| `interact.ladder.down_mul` | 1.3 | 0.5-4 | Guess |
| `interact.ladder.enter_s`, `.exit_s` | 0.35 | 0-2 | Guess |
| `interact.ladder.end_m` | 0.6 | 0-3 | Guess |

**Left.** No climb animation: the body slides up in its standing pose. A drawn weapon stays drawn. `EndPoseFree` is not set by the
game, so a blocked top is not noticed. Characters do not use ladders (the nav link from the two entrances). No real ladder is
bound; their chains are to be measured from the models.
