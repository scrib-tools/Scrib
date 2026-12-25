# Old branches (row `old-branches`, branch `claude/after-old-branches`)

**For the owner:** `scene level-gait-lab`: flat ground, you in third person. Insert opens the panel. Row "Moves": Morrowind's (as now) or
the new ones of 7 December; row "Pace": walk, jog or sprint. Pick, close the panel, move, unarmed. Look for: does the body face where
you go, do the feet stay put, do the elbows and the back look natural, is it better than Morrowind's?
**You saw these same clips on 7 December and turned them down** (elbows high and wide, a stiff run, a feminine walk:
`docs/reviews/loco-session-postmortem-2026-12-07.md`). They have not changed; new is only that they stand against Morrowind's moves. They
are off everywhere (`anim.gait.new_loops`).

## As built, 25 December
- `sf_anim/src/symmetric.rs`, `ClipRules::symmetric`: both steps of a loop the same. Keyed only when set: other clips keep their keys.
- `sources.ron`: `loco.new.walk|jog|sprint.cycle` (three `loco3` files); slot words `symmetric`, `foot_lock_rule`. Old slots untouched.
- The humanoid graph: `gait.new`, and four `.set` state machines (walk and run, unarmed and spell stance) that play it or
  Morrowind's. The switch is a graph word, `switch: Some("<tunable>")` on a `Bool` parameter (`sf_anim_bevy/src/param_switch.rs`):
  a mod adds another with a graph file and slots, no Rust. The blend (0.2 s) is in the graph file.
- Level `gait-lab` (check ANIM-20): the clips' row is the tunable; the pace is `level/gait_lab.rs`. The game's own walk key (CapsLock, held)
  stays; the lab only saves holding it.
- Tests that came along: `mw_player_bevy` `tests_facing` (the body faces its travel at every gait), `mw_bake` `mirror_real_install` (BG-244's
  acceptance test, ignored until the repair).
- `GRAPH_FORMAT` 24: every graph compiles again at the next bake.

**Changed from the plan:** no style class and no `styles.ron`. A class swaps clips the compiled graph has, and since 9 December the
shipped graph plays Morrowind's walk and run: `loco.walk.cycle` is in no compiled graph, so the class would have changed nothing.
So "off" is Morrowind's clips, not the November loops; the step's phase is not matched across the switch (Morrowind's blend is in no sync
group, and putting it in one would change today's motion). Weapon stances, sneaking and swimming keep their clips, as on the old branch.

## On the laptop
`bevyrrowind bake`, with the `scrib-motiongen` library holding `generated/loco3/` (made by `loco-batch3.toml`). Without those files
the slots drop and the switch does nothing.

## Left
- The owner's look (ANIM-20). If it fails again: take out the switch, `gait.new` and the `loco.new.*` slots; the level stays for the next set.
- `gait_takes.rs` (`e490df1de`) is not ported.
- BG-244 (mirrored clips misplace unpaired joints) is confirmed and still not repaired.
- `parked/depth-only-skip-material` was in already; merged with `-s ours`, nothing to do.
