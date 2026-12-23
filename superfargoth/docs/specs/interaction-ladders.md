# Ladders (IN43)

As built 2026-12-22 for the player. (decided by the agents, owner to confirm)

- **Reuse check, comparison.** Source's `LadderMove` (source-sdk-2013 `gamemovement.cpp`) puts the player in a ladder move type and
  moves it along the wish against the ladder's normal, with no fixed path. Here a ladder is a chain with two ends, because
  characters need ends for a navmesh link. No crate does this for our controller.
- **Record**: a slot of kind `Ladder((chain, rung_spacing, clips))` with a verb and two `entrances` (`Bottom`, `Top`), in the object's frame.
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

## The climb (as built 2026-12-23)

- **Clips**: the record's `clips` names a family: `<clips>.up` (needed: a loop whose root rises), `.down`, `.idle`. None, or no such
  clip: the standing pose, logged once. The game's is `traverse.ladder` (`animation/sources.ron`, bundled CC0 pack).
- **Metres to phase** (`ladder::climb_clip`, `climb_share`): the place on the chain alone gives the phase, so a grip stays where it is.
  A loop's metres are its clip's own root rise times the body's height, so there is no number to keep beside it. Measured in the
  pack: up and down 1.10 m in 1.27 s (0.87 m/s), the root rises evenly while hands and feet hold, a hand moves 1.10 m a loop. At
  1.2 m/s up the loop runs 1.4 times as fast as made, at 1.56 down 1.8 times. Down at `1 - p` is up at `p` (same hands and feet).
- **Still**: the loop holds. The pack's idle has the hands of the loops' first frame only, so it plays just there (at the foot).
- **Player** (`mw_player_bevy::ladder_climb`): the graph's `full` slot, from getting on until it steps off or lets go; no foot probes
  meanwhile. Enter and exit clips are left out: 1.47 s on the spot against a 0.35 s glide.
- **Weapon**: getting on sends `combat::PutAway`; the sheathe clip runs in the `upper` slot below the climb, so what shows is the
  weapon going at the clip's detach key. F does nothing on the ladder; nothing is drawn again after it.
- **Death**: a blow's reaction (stagger, death) is a forced move and lets go. A death without one (poison, a script) did not: the
  game now sends `LetGoOfLadder` for a dead climber.

| Tunable | Default | Range | Source |
|---|---|---|---|
| `mw.ladder_climb.enabled` | true | | Guess |
| `mw.ladder_climb.blend_in_s`, `.swap_s` | 0.2 | 0-1 | Guess |
| `mw.ladder_climb.blend_out_s` | 0.25 | 0-1 | Guess |
| `mw.ladder_climb.idle_near` | 0.06 | 0-0.5 | Guess |

**Left.** Hands do not sit on the rungs: the clip grips every 0.55 m, `rung_spacing` is not read (hand IK). A torch stays in the hand.
`EndPoseFree` is not set by the game, so a blocked top is not noticed. Characters do not use ladders (the nav link from the two
entrances). No real ladder is bound; their chains are to be measured from the models.
