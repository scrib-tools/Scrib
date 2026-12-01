# Delirium upstream vs our pinned fork (2026-12-01)

Read: github.com/PVCPC/delirium-physics default branch, HEAD `23aea85bc761c11b6d3798725ef42364e31ffeb4` (0.9.3, 2026-11-22), cloned read-only;
diffed `crates/delirium/src` against `bevyrrowind/vendor/delirium/src` (fork `cb8ccec`, crate version 0.7.0) after normalising CRLF and `kv!(n)` slot numbers.

## Headline

1. **The "walks while the upper body is hit" featurette exists and we already have it.** It is "Partial ragdolls" in upstream `CHANGELOG.md` 0.7.0
   (commit f4ff84d): "the body parts you pick (`lb` legs and pelvis...) play your animation exactly, root motion and all, while Delirium's physics moves
   the rest... a zombie keeps running while shots knock his upper body back. DropKeyframes lets them go on a big hit and he falls. Pair it with Hold
   `ub=14:1:1` and Follow `ub=1`... Not the game's". Code: `crates/delirium/src/partial.rs` (189 lines) + `Agent.keyframe/hold/follow/incoming`.
   `partial.rs` is byte-identical to ours apart from kv slot numbers, and `pub mod partial;` is in our vendored `lib.rs:101`. `mw_delirium` does not use it yet
   (takeover.rs only sends messages). No video is linked from the repo; the README GIFs (`docs/moves.gif`: ice, drunk, flinch, stagger) do not show it.
   Demo harness: room `!button` "partial legs" / "partial circle" / "partial boxer" (`crates/delirium-room/src/main.rs:4552`, `partial_clip` ~3010).
2. **Everything else since 0.7.0 is GTA IV / RDR2 / room work**, not engine behaviour we lack. The engine crate changed in only 52 files, and after
   normalising only `ragdoll.rs`, `collision.rs`, `nm.rs` (+ trivial `nmrs.rs`) differ in substance.

## Partial ragdoll (what we can use now)

- `partial::Partial::new(Mode::Legs | Mode::Upper)`; `start/step/stop/hit/die` (`partial.rs`).
  - `Legs`: parts `0..=kv6` (6 is a hard-coded constant in the map, not a game number) are pinned (`unpin_part` on release) to the incoming animation
    pose; `ub` is held with `STUMBLE_HOLD`-class strength (hold `ub` kv126 = 14 in our table) and `follow ub 1.0`. Upper body is physics, balancer-supported.
  - `Upper`: the reverse (hold `ub` 27 = animation drives up top, Delirium legs).
  - Events: `Knocked` (hit >= `HARD_HIT` = kv79 = 50, or head drifts > kv10 = 0.45 m from the animated head), `Stumbled` (legs keep running, `lb` held,
    velocity kicked in), `Fell` (pelvis low / head near pelvis / >5 s: host then sends `catchFall`), `Recovered`, `Resumed`, `Dropped` (death, legs fade over kv20 = 0.8 s).
  - The host must feed `agent.incoming` every frame (the animation pose, once per frame) and call `step` at 60 Hz.
- Data: kv slots 5, 10, 18, 20, 27, 79, 80, 126, 141 are in the fork's `kv-own.txt` (open stand-ins); 6 and 127 are map constants. No game files. Runs now.
- Effort: zero porting. A ~150-line `mw_delirium` driver: pose in -> `Partial::step` -> events.
- Caveat: `modding.md` L474/L491: while keyframed draw your clip, NM only follows underneath; draw NM's pose only when it ragdolls.

## Features upstream has that our copy lacks

| What | Where (read) | Data needs | Effort |
|---|---|---|---|
| `Rules::Rdr2` solver mode: friction cone (`mu`), warm-started limit/contact rows, `rage_drag`, `contact_b`, pass-after position, rigid drives | `ragdoll.rs` diff (`pub enum Rules {Gta4, Rdr2}`, `lim_warm`, `G11.mu`) | Stand-ins would be guesses: the constants are RDR2-derived and RDR2 content (`crates/rdr2-data`) needs an RDR2 install | Whole `ragdoll.rs` (+865 lines); not a cherry-pick; no behaviour we need |
| Rope tether `tether_rope`, `set_part_scales`, `set_vel`, `Pull` row | `ragdoll.rs` | none | Small, but room features (leashes, animals) |
| Contact edge law (`edge_law`, ghost-edge drop) | `collision.rs` | open | Small, improves trimesh edge contacts; optional |
| `fit_capped` snap (joint snaps to skeleton when > `SNAP`) | `ragdoll.rs` | none | Helps odd skeletons (relevant to our rig fit); medium |
| `step_group(..., extra: &mut [Member])` | `nm.rs` 1297/1319 | none | Tiny; used by animals |
| Animals / quadruped brain (horse, cow...), object brain (living chair), model bodies | `CHANGELOG` 0.9.0/0.9.3, `crates/rdr2-data`, room | RDR2 install for horse; others bodies only | Room crates, out of scope |
| Player bump (`nm_player_bump`), walls, scene save/replay, `get_up_needs_floor`, `carry_pushes` | 0.8.0 changelog | `bump.rs` is already in our copy; `playerbump.rs` data crate is in the fork; walls/replay are SDK-level | Check SDK in the fork (we use `delirium` crate directly) |
| Rig fixes (`nm_rig_joints` <4 spine bones, `nm_rig_check`) | 0.8.0 | none | Only if we use the SDK rig API; we do not (own skeleton glue) |

Not in upstream at all: any injured/limp/drunk-walk behaviour beyond what we have. `learned.rs` (`walk.net` learned walk under a stick, the Playroom's "drunk" control)
and behaviours `injury`, `injuredOnGround`, `stumble`, `staggerFall`, `teeter`, `bodyRelax` exist identically in our copy (`docs/modding.md` L753-796).
Learned-walk net files (`walk.net`, `getup.net`) are in the upstream repo root, not in our vendor.

No performance/threading change in the engine crate since 0.7.0 (`nm_world_step_agents` linear-time crowd step was already 0.7.0 and `Ragdoll::step_group` is in our copy);
0.9.x speedups are renderer/model-body side (100 model Homers 18 -> 65 FPS, hidden pieces have no colliders). Bevy integration: only a `bevy` feature on `delirium` (we already patch to 0.20).

## Licence

Upstream: `LICENSE` = GPL-3.0-only plus a section-7 Unreal Engine (free-of-charge) permission; workspace `license = "GPL-3.0-only"`. Our vendored crate: `GPL-3.0-only`. Compatible; copying files adds no new obligation. README: "reverse-engineered port of Euphoria as it runs in GTA IV... written with AI coding tools".

## Recommendations

1. **Wire `partial::Partial` into `mw_delirium` for fighters that keep moving** (hit while running/walking, Mode::Legs; boxer-style Mode::Upper for guard-up fighters). Zero porting: the code and open numbers are in our vendor. `Knocked` -> existing `shot`/`catchFall` handoff; `Dropped` -> death. Tune `breaks`/`keep_running` per NPC. This also gives the player a hit reaction without losing control (feed the player's own clip as `incoming`). This is the featurette.
2. **Knockdowns and deaths stay on the existing takeover path**; use `Partial::hit` thresholds (`HARD_HIT` 50 -> kv79) as the "big hit" test that hands over to `shot` + `catchFall`, and `die` for fade-out. Ask for nothing from upstream.
3. **Injured / drunk / fatigued walking:** Mode::Legs plus a lowered `hold ub` strength gives a hurt upper body on moving legs; for a limp, keyframe one leg only (`a.keyframe` takes arbitrary part indices) and leave the other on physics or `injury`. A true drunk walk is `learned.rs` + `walk.net` (needs the net file; upstream ships it; training `--learn-walk` was done on Ubisoft LaFAN1 data, check licence before shipping it). Do not take `Rules::Rdr2`.
