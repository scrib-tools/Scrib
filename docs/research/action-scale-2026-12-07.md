# Can the action pipeline scale? (2026-12-07, after the tankard)

Question (owner): a seated NPC scoots its chair to the table; a baker; "can we SCALE this". Read from the code and tried on
the generator; nothing here was seen in the game. No web research in this pass.

## What each layer can do today

| Layer | State | Evidence |
|---|---|---|
| Clip generation (key poses, MotionBricks, `clean`) | scales | trial below: 7 clips from data alone, 9 s |
| Adding a clip to the game | data (`sources.ron`), hot re-baked; by hand: file + sha256, slot line, mark times copied from the take | wiki engine/animation.md "Adding a clip" |
| Grips, prop classes, uses | data (`object_use.ron`), hot-reloaded | interaction-object-use.md |
| Order of actions | Rust, only in the lab: `UseHeld` is written by `object_use_lab.rs` alone, `StartErrand` by `grip_lab.rs` alone | grep 2026-12-07 |
| Jobs (IN42) | `WorkstationDef` parses; no `sf.interact.job` kind, nothing runs one | `sf_interaction/src/def.rs:202` |
| Seat and prop together | do not know each other: `npc_hold.rs`, `held_host.rs`, `errand.rs` never read `WalkerSlotUse`; the pick-up (`layer: full`) and the seat pose use the same montage slot | `slot_use.rs:89` |
| Moving the chair while seated | not possible: the sitter is pinned to the seat frame copied at the sit-down, and a chair use runs only before the pose or after it | `slot_use.rs` `SlotGoal::Hold`, `Enter`, `Exit` |
| Player and NPC | two seat paths (`sf_interaction_bevy/src/seat.rs`, `mw_walkers_bevy/src/slot_use.rs`) | interaction.md "Same path for player and NPC" |

## Trial: baker and scoot-in (`animation packs/generated/trial-baker`, recipe inside, local only)

Knead and roll (enter, loop, exit each) and a 0.20 m seated scoot-in: 10 key poses, every hand 0.0 cm off its grip, 7 takes
generated in 9 s, no grade gate tripped. The look is not judged. Three generator gaps measured on the cleaned takes:

1. Hands wander between keys: the rolling pin's hands are 29 to 41 cm apart over the loop (a pin is rigid). `clean` pins
   feet, not hands: it needs the same for hands on the prop's path between the keys.
2. A loop stops at its seam: `clean` eases both ends to rest (wrist 0.00 m/s there, median 0.37). It needs a loop mode.
3. The scoot's feet slide with the body (0.20 m, lifted 0.0 cm): it needs a step key.
