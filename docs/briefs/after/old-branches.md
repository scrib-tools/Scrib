# Old branches (row `old-branches`, branch `claude/after-old-branches`)

**For the owner:** the walk, jog and sprint made on 7 December, whose body looks where it goes, are back behind one switch,
`anim.gait.new_loops` (off: nothing changes). Turn it on in any place while walking, unarmed, in third person: does the run go
straight, do the feet stay put, is it better than what plays now? Nobody has seen them in the game. The flat test level
(`level-gait-lab`) is not built yet.

## As built, 25 December
- `sf_anim/src/symmetric.rs`, `ClipRules::symmetric`: both steps of a loop the same. Keyed only when set: other clips keep their keys.
- `sources.ron`: `loco.new.walk|jog|sprint.cycle` (three `loco3` files); slot words `symmetric`, `foot_lock_rule`. Old slots untouched.
- The humanoid graph: `gait.new`, and four `.set` state machines (walk and run, unarmed and spell stance) that play it or
  Morrowind's. The switch is a graph word, `switch: Some("<tunable>")` on a `Bool` parameter (`sf_anim_bevy/src/param_switch.rs`):
  a mod adds another with a graph file and slots, no Rust. The blend (0.2 s) is in the graph file.
- `GRAPH_FORMAT` 24: every graph compiles again at the next bake.

**Changed from the plan:** no style class and no `styles.ron`. A class swaps clips the compiled graph has, and since 9 December the
shipped graph plays Morrowind's walk and run: `loco.walk.cycle` is in no compiled graph, so the class would have changed nothing.
So "off" is Morrowind's clips, not the November loops; the step's phase is not matched across the switch (Morrowind's blend is in no sync
group, and putting it in one would change today's motion). Weapon stances, sneaking and swimming keep their clips, as on the old branch.

## On the laptop
`bevyrrowind bake`, with the `scrib-motiongen` library holding `generated/loco3/` (made by `loco-batch3.toml`). Without those files
the slots drop and the switch does nothing.

## Left
- The level `gait-lab` with its panel (clips on the tunable; pace walk, jog, sprint: `apply_pace` of `d6c0c632f`
  `level/gait_lab.rs`), its `scenes.ron` entry and visual check (from `origin/wt/loco-regen:bevyrrowind/levels/`; no keys).
- Tests of the branch: `tests_facing.rs` (`3f9a852fe`), `mirror_real_install.rs` (`66abed95b`), `gait_takes.rs` (`e490df1de`).
- BG-244 (mirrored clips misplace unpaired joints) is confirmed and still not repaired.
- `parked/depth-only-skip-material` was in already; merged with `-s ours`, nothing to do.
