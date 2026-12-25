# First and last step of the walk, per stance (for `moves`)

Read 25 December 2026 with Python on the laptop from `xbase_anim.kf` on `base_anim.nif` (people) and `xbase_animkna.kf` on `base_animkna.nif` (Khajiit and Argonians), before scaling by race. Answers point 3 of "For the laptop" in `docs/briefs/after/moves-start-stop.md` (branch `claude/after-moves-start-stop`). Not seen in the game.

**Way in** = `start` to `loop start`, **way out** = `loop stop` to `stop`. **Off the stance** = distance of each foot bone from its place in the first frame of that stance's own idle (`idle2c`, `idle2w`, ...), both measured from the root on the ground.

**The answer**

- **`WalkForward2w`: yes, both ends.** 0.0 cm for both feet at start and stop.
- **`WalkForward2c`: the start yes (0.0 cm), the stop no, for people:** the left foot ends 16.2 cm and the right 8.8 cm away (left 16.0 cm behind, right 8.3 cm ahead). It fits no other stance within 5 cm either; the nearest is `idle1h` (9.4 and 3.1 cm). So for people `2c` can have a first step, but its last step fails the 5 cm rule.
- **Khajiit and Argonians have clips of their own, and there both `2c` and `2w` fit at both ends** (0.0 cm).

**People**

| Clip | Way in | Way out | Off the stance at start (L / R) | at stop (L / R) |
|---|---|---|---|---|
| `WalkForward` | 0.380 m, 0.200 s | 0.326 m, 0.133 s | 0.0 / 0.0 cm | 0.0 / 0.0 cm |
| `WalkForward1h` | 0.393 m, 0.200 s | 0.554 m, 0.133 s | 0.0 / 0.0 | 0.0 / 0.0 |
| **`WalkForward2c`** | **0.622 m, 0.200 s** | **0.115 m, 0.133 s** | **0.0 / 0.0** | **16.2 / 8.8** |
| **`WalkForward2w`** | **0.388 m, 0.200 s** | **0.414 m, 0.133 s** | **0.0 / 0.0** | **0.0 / 0.0** |
| `WalkForwardhh` | 0.753 m, 0.200 s | 0.340 m, 0.133 s | 5.1 / 5.1 | 0.7 / 0.7 |

**Khajiit and Argonians** (every foot 0.0 cm off, at both ends, in all five)

| Clip | Way in | Way out |
|---|---|---|
| `WalkForward` | 0.100 m, 0.200 s | 0.691 m, 0.067 s |
| `WalkForward1h` | 0.314 m, 0.200 s | 0.762 m, 0.067 s |
| `WalkForward2c` | 0.490 m, 0.200 s | 0.762 m, 0.067 s |
| `WalkForward2w` | 0.492 m, 0.200 s | 0.762 m, 0.067 s |
| `WalkForwardhh` | 0.262 m, 0.200 s | 0.762 m, 0.067 s |

**What else the lane should know**

- **The right foot makes the first step and the left foot the last one**, in people's `2c` and `2w` as in the plain walk. In people's `2c` the right foot still moves 36 cm in the way out: both feet are moving there.
- **The speeds jump.** People's loop goes 2.2 m/s; the way in of `2c` is 3.1 m/s and of `2w` 1.9 m/s, the way out 0.9 and 3.1 m/s. The beast folk's loop goes 1.4 m/s; their way out is 0.69 to 0.76 m in two frames of 1/30 s, over 10 m/s.
- `WalkForwardhh` starts 5.1 cm off, both feet by the same vector: the feet stand right to each other, only the root is shifted.
- At the stop of `1h` and `2w` (people) the feet fit exactly, but one bone above them is turned by 46 to 47 degrees against the idle (7 on average over 13 bones); a blend is needed there. Which bone was not looked at.
- **Women** have only `WalkForward` in their own file (`xbase_anim_female.kf`), none of the other four and no idle; its ends were not measured again here.
