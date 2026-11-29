# Buoyancy: things that float (ROADMAP 3.7)

Status: spec (BY-S, reviewed BY-V 2026-11-27: claims checked against our code, rapier3d 0.36.1 and parry3d 0.31.1
registry sources; see "Review" at the end), nothing built. Research: [buoyancy-2026-11-27](../research/buoyancy-2026-11-27.md)
(read status per source there). Replaces the sketch that was water.md "Buoyancy" (now a pointer).

## Goal

Dynamic bodies in water float, bob and drift at their density: thrown items, crates, barrels, corpses, at any water
altitude (ocean, lakes and pools above sea level, rivers with flow). Fast CPU, no jitter on calm water, nothing
through the bed. Ships stay frozen (owner 2026-11-25): no vessel slice; the model leaves a per-body seam for a hull
method later. Characters that swim are not floaters (kinematic mover, `sf_water::swim`, FL-5).

## Reuse check (rules 0-2)

- **Bevy 0.20**: no physics, no fluids, nothing to reuse (research §2).
- **Crates**: rapier3d 0.36.1 (ours, root `Cargo.toml:131`) and avian3d 0.7.0 have no buoyancy in their sources;
  parry3d gives volumes and point containment (used here); no maintained Rust or Bevy buoyancy crate (research §3).
- **Own code**: the maths is small; the expensive part, the water query, is ours already
  (`sf_water/src/query.rs:63`, `sample_many` `:67`).

## Industry comparison

| Engine / game | Technique | Ours | Verdict |
|---|---|---|---|
| UE5 Water `UBuoyancyComponent` (E; `FBuoyancyData` API docs 4.27: `BuoyancyDamp`/`BuoyancyDamp2` "scale damping based on Z velocity", `DragCoefficient` "linear drag based on speed") | spherical pontoons, cap volume, 1st/2nd-order vertical damping, separate linear + quadratic drag, angular drag, `MaxBuoyantForce`, water velocity pushes, enter/exit events | pontoons, cap volume, vertical heave damping (damping ratio) + linear and quadratic drag on velocity relative to the water, angular drag, force bounded by full submersion, entry message | **match** |
| Crest `BoatProbes` (E) | force points, max force | same as pontoons | match |
| Unity HDRP `FitToWaterSurface` (E) | kinematic fit, no forces | dynamic bodies | ours richer |
| Kerner, Just Cause 3 (E) | per-triangle hull clipping (boats, ~1 ms per boat) | not built; seam: `FloatBody` takes pontoons, a hull model would be another variant | **gap by choice** (ships frozen) |
| Atlas, GDC 2019 (E) | per-point forces; noisy samples, latency | one water time per tick, swell-only twin (no chop reaches physics) | match, their problems avoided |
| Sea of Thieves, RDR2, GTA V, Cyberpunk, KCD2 (U) | props and corpses float in play; no public source | same behaviour | unverifiable |
| OpenMW (R, `apps/openmw/mwphysics/movementsolver.cpp:156-161` @4337f4cd) | dead and paralysed actors rise at 25 units/s to the swim level; items are not simulated | limp ragdolls float at a corpse density just under water's | modern version of the same outcome |

Gap logged for `industry-audit.md` when BY-4 lands: none beyond the hull method.

## Model

**Pontoons.** A floating body carries spheres in its local frame: `Pontoon { center: Vec3, radius: f32, volume: f32 }`.
`volume` sets the force (the volumes sum to the body's), `radius` sets the waterline geometry: `radius =
max(cbrt(3 volume / 4 pi), buoyancy.pontoon.min_radius_m)`. Clamping the radius keeps the volume, so equilibrium draft
(`m / rho_w`, shape-independent) is unchanged; only very small pontoons get a softer, stable spring (research §5.3).
The maths (BY-1) raises it once more per tick to the stability radius `r_stab = 3 g rho_w dt^2 / (4 rho_b)`, which
keeps `omega dt <= 1` (half the symplectic-Euler limit of 2): `min_radius_m` alone is not enough for light bodies
(at 1 cm, `omega dt` is 0.72 at 400 kg/m3 but 2.02 at 50 kg/m3: unstable). `r_eff = max(r, r_stab)`; maths guard,
const. Every `r` below is `r_eff`.

**Per pontoon, per fixed tick** (60 Hz, `PhysicsParams::hz`, default `body.rs:231`), with `h` = surface height at the
pontoon's XZ minus its centre height, from one `sample_many` per floater:
- Submerged fraction: `d = clamp(h + r, 0, 2r)`, `frac = d^2 (3r - d) / (4 r^3)` (spherical cap over sphere).
- Mass share `m_i = m V_i / V` (`m` = simulated mass, `PhysicsWorld::mass`, `world.rs:415`; `V` = sum of volumes).
- Body density `rho_b` = the floater's density when the host gives one, else `m / V`. Hosts give one because the
  simulated mass of non-ragdoll bodies is clamped to `PhysicsParams::mass_range` (0.2-60 kg, default `body.rs:234`,
  clamp `world.rs:305`; ragdoll bones keep their cooked mass): a 0.5 m3 crate at the adapter's 400 kg/m3 simulates
  at 60 kg, and `m / V` = 120 would float it far too high. Since every term below is an acceleration times `m_i`,
  the clamped mass changes nothing but collision response.
- Buoyancy (up, +Y): `F_b = m_i g (rho_w / rho_b) frac`. With `rho_b = m / V` this is `rho_w g V_i frac` (Archimedes);
  bounded at full submersion by construction (UE `MaxBuoyantForce`).
- Relative velocity: `v_rel = v_point - v_water`, `v_point = v + w x (p - com)` (rapier's world COM; `v` = the COM's
  displacement over the last step / dt when that is within `g dt` of rapier's `linvel`, BY-7b), `v_water` =
  the sample's `velocity` (river flow + wave orbital speed, FL-5a). Flow carries floaters through drag.
- Heave damping, **vertical only** (UE `BuoyancyDamp` damps Z velocity), sized from a damping ratio so every
  pontoon size settles in a few bobs: `omega_i = sqrt(3 g rho_w / (4 rho_b r_i))` (heave frequency with the waterline
  through the centre: `d frac / dd = 3 / (4 r)` at `d = r`, so it holds for the clamped radius too; research §5.3),
  rate `lambda_i = 2 zeta omega_i`, `dv_y = -lambda_i frac v_rel.y dt`. Not on the horizontal axes: at 400 kg/m3 and
  r 5 cm `lambda` is ~19/s, which would stop a pushed crate dead and glue drift to the flow.
- Linear drag, all three axes (UE `DragCoefficient`): `dv = -buoyancy.drag.linear_per_s frac v_rel dt`. The
  horizontal coupling to the flow comes from this term and the quadratic one.
- Explicit-drag guard (maths, const): each term's rate times `dt` is clamped to 1, and the summed `dv` to `|dv| <=
  |v_rel|` per axis, so drag never reverses `v_rel`.
- Quadratic drag: `a = 0.5 rho_w C_d pi r_i^2 |v_rel| v_rel / (rho_b V_i)`, `dv = -a frac dt` (same guard).
- The pontoon's impulse is `m_i (F_b / m_i dt + dv)`, applied at the pontoon's world point.

**Per body**: angular drag `w *= 1 - min(1, lambda_ang f_sub dt)`, `f_sub = sum(V_i frac_i) / V`. Righting moments
come from pontoon offsets; a one-pontoon item has none and floats in whatever orientation it lands (UE does the
same with one pontoon). A sample of `None` (no water) or a non-finite height gives a pontoon no force.

**Density** decides: below `rho_w` a body floats, above it sinks with water drag and rests on the bed. Items: the
adapter's mass rule density (Morrowind clutter 400 kg/m3, `physics-adapter.md:29`; metal heavier per its rules).
Corpses: `buoyancy.corpse_density` on the adapter side (BY-7), default over water so corpses sink and settle on the
bed (owner 2026-11-29: "corpses should not float", BY-7b; 1050 = top of the living 980-1050, research §5.5); the
range keeps floating corpses (OpenMW: they rise) one live setting away.

## Pontoons from a body (no bake)

`PhysicsWorld::pontoons(id, &PontoonParams) -> Option<Vec<Pontoon>>` (sf_physics, new module `pontoons.rs`) reads
the body's single collider (one per body: a part or a compound, `cook.rs:166-172`), so items, ragdoll bones
(capsules) and primitives need no host plumbing and the placement's scale is already in the shape. The collider sits
at the body's origin (the builder sets no pose, `world.rs:298`), so the collider frame is the body frame:
- `V` = the collider's volume (`shape.mass_properties(1.0).mass()`, as `world.rs:303` does at density 1); `com` =
  rapier's local centre of mass (`local_center_of_mass`, as `mass_center` reads it, `world.rs:1078`).
- Longest local AABB extent `< buoyancy.pontoon.single_below_m`: one pontoon at `com`, volume `V`.
- Else a grid over the local AABB: start at 1x1x1 cells and repeatedly double the axis whose cell is longest,
  while that cell is longer than `single_below_m` and the doubled count stays `<= buoyancy.pontoon.max_count`; ties
  go X, then Y, then Z (a 2 m x 0.5 m x 0.5 m plank: 4x1x1; a 1 m crate: 2x2x2; a 1 m capsule bone: 2 along its
  axis). Per cell, a regular 4x4x4 lattice of cell-centred points tested with parry's
  `PointQuery::contains_local_point(pt) -> bool` (parry3d 0.31.1 implements it for `Compound`, `ConvexPolyhedron`,
  `Capsule`, `Cuboid`, `Ball`, `Cylinder`, `query/point/`) gives the cell's inside fraction and centroid; empty cells are dropped; volumes are scaled so
  they sum to `V` exactly; then all centres shift by `com - weighted centroid`, so the pontoons' centroid is the COM
  (no spurious torque at rest).
- Cost: at most 8 x 64 containment tests per body, once, when the floater is attached (research §5.1: the
  `water.pontoons` bake is not needed). Measured (BY-9, release): 0.09-5.5 us per primitive, 136 us per cooked hull (the 512 hull tests): no bake;
  a per-shape cache is the fix if wake bursts show it (As built BY-9).
- `None` for bodies that are not dynamic or have a mesh or heightfield collider.

## Force path (`sf_physics`, new module `push.rs`)

`apply_impulse` (`world.rs:512`) releases a held body and disturbs it; `set_velocity` (`:481`) disturbs: both wrong
for a per-tick force. A new module adds an `impl PhysicsWorld` block (the fields it needs, `engine`, `to_local`,
`live`, are `pub(crate)`, `world.rs:152`, `:239`, `:247`; only a `mod` line in `lib.rs`), no edits to `world.rs`,
carry, throw or contact code:
- `push_at(id, impulse: Vec3, at: WorldPos) -> bool`: rapier `RigidBody::apply_impulse_at_point(impulse, point,
  wake_up: false)` (rapier3d 0.36.1 `rigid_body.rs:1512`; `point` in engine-local coordinates, `to_local`) on a
  `BodyKind::Dynamic` body that is neither sleeping nor settling; no `release`, no `disturb`. The sleep check is
  push_at's own: rapier adds the velocity even with `wake_up: false` (`rigid_body.rs:1451-1458`), so a sleeping
  body would wake later with every skipped tick's impulse stored. Settling bodies (`Live::settling`, locked for one
  step, `world.rs:645-654`) are skipped too (their locked axes would swallow it anyway). Impulses are one-shot `F dt`
  (research §5.2), so nothing persists into the next tick and nothing needs a reset (rapier user forces would).
- `damp_angular(id, factor: f32) -> bool`: scales the angular velocity (`set_angvel(.., false)`), no wake, no
  disturb (precedent: `resist_rolling`, `world.rs:777`).
- `put_to_sleep(id) -> bool`: rapier `RigidBody::sleep()` (`rigid_body.rs:915`: flags asleep, zeroes velocities, pins
  eligibility, `rigid_body_components.rs:1451-1456`). A body alone in its persistent island (the usual floater: water
  is no collider) leaves the active set in the next step's whole-island sleep pass, and the world's bookkeeping then
  marks it asleep, at rest and undisturbed (`world.rs:828-838`, `Slept` event). One touching awake bodies stays in the
  awake island, flagged asleep, out of the solver as a "read-only wall" (rapier `island_manager/persistent.rs:813-815`,
  `substep_groups.rs:84-91`) until its island sleeps; the world still lists it awake meanwhile (no `Slept` yet).
  Harmless for the budget's far bodies; `is_sleeping` is true either way, which is all the floaters system reads.
- Waking uses the existing `wake(id)` (`world.rs:530`: disturbs, then a strong engine wake, which wakes the body's
  whole persistent island): the water moving a resting body is a real disturbance. Never on a settling body: `wake`
  disturbs, and `disturb` unsettles it (`world.rs:541-545`, `:657`).

## The floaters system (new crate `sf_buoyancy_bevy`)

Thin Bevy crate: `bevy_app`, `bevy_ecs` (std), `sf_physics`, `sf_physics_bevy`, `sf_water`, `sf_tunables(_bevy)`,
`sf_world`, `sf_world_bevy` (`ActiveWorldspace`, `stream.rs:226`; already a dependency of `sf_physics_bevy`, so no
new closure), `sf_coords`, `glam`, `workspace-hack`. Chosen over a `physics` feature on `sf_water_bevy`: that crate is
the render plugin (wgpu, pbr), and an optional heavy dependency there makes `test -p sf_water_bevy` resolve a
different closure than the app; the new crate uses only Bevy crates and features the app already builds (BY-4 runs
`tools/bevy_variants.sh`: group [1] only). The water is game-owned (`mw_environment_bevy/src/water.rs:87`, `Water {
world: WaterWorld, .. }`), so the plugin is generic over it, as hosts do for other sources:

```rust
pub trait FloatWater: Resource { fn query(&self) -> &dyn WaterQuery; }
pub struct BuoyancyPlugin<W: FloatWater>(PhantomData<W>);
#[derive(Component)] pub struct Floater { pub worldspace: WorldspaceId, pub bodies: Vec<FloatBody>, /* private: state */ }
pub struct FloatBody { pub id: BodyId, pub pontoons: Vec<Pontoon>, pub density: Option<f32> }
#[derive(SystemSet, ..)] pub enum BuoyancySystems { Apply }
#[derive(Message)] pub struct EnteredWater { pub entity: Entity, pub body: BodyId, pub point: WorldPos, pub speed: f32, pub mass: f32 }
```

- **Order**: `FixedUpdate`, `BuoyancySystems::Apply.before(PhysicsSystems::Step)` (`sf_physics_bevy/src/lib.rs:224`,
  `:271`); the host orders its water step before `Apply` (Bevyrrowind: `crate::water::step`, as `swim.rs:57` does).
  Every pontoon of the tick sees one water time (research §5.3, Atlas's latency problem avoided).
- **Per floater**: skip if its worldspace isn't `ActiveWorldspace` (all floaters when that is `None`; the host
  picks the floater's worldspace, as `swim.rs:83` does for movers); per body skip non-dynamic, held and sleeping
  bodies (`kind`, `is_sleeping`, `world.rs:1064`, `:457`; `push_at` also skips settling ones); world pontoon centres
  from `pose` (`WorldPos`, so origin rebases need nothing); `sample_many`; BY-1 maths; `push_at` per pontoon;
  `damp_angular` per body.
- **Sleep rule.** Rapier sleeps a body whose pose drifts less than ~0.1 m/s (`0.05` normalized threshold, halved
  drift, `rigid_body_components.rs:1362`, `:1486`) for 0.5 s (`:1375`). On a slow swell a floater passes that at
  every crest and trough, so left alone it would sleep there and freeze a tick later: thrash. So the floater keeps
  its own `floated` flag per body (set the first tick a force reaches it awake) and, every tick, calls `wake` on each
  `floated` body (awake or asleep) whose water at any pontoon moves faster than `buoyancy.wake_water_speed_mps`
  (waves, flow); `wake`'s strong reset restarts rapier's timer, so it never sleeps while the water moves. It also
  wakes an awake `floated` body sinking faster than `buoyancy.wake_sink_speed_mps` (BY-7b): a body just denser than
  water sinks under rapier's threshold (a 1050 kg/m3 corpse ~4 cm/s, heave damping on its small bones) and would
  sleep mid-water; on the bed its speed drops and it sleeps. On calm water it sleeps like any body and costs nothing. Placed items that never floated stay asleep where they were
  authored, even under water (Bethesda's placed objects likewise): a sunken chest stays sunk until something touches
  it; once disturbed it floats. This uses `floated`, not the world's `undisturbed`: the world sets `undisturbed` back
  to true whenever a body falls asleep (`world.rs:836`), so it can't tell a chest that never moved from a crate that
  floated and slept. A floater pinned against a bank in a flow stays awake too; the budget bounds what that costs.
- **Budget**: at most `buoyancy.pontoons_max` pontoon samples per tick (water.md's 32 floaters x 8 = 256). Only
  floaters in water compete for it: a body whose submerged fraction was 0 last tick costs one sample at its COM
  and joins the ranking only once that sample is within its bounding radius (`mass_center`'s radius) of the surface;
  an airborne item is never frozen. Floaters in water are ranked by distance to `PhysicsFocus`
  (`sf_physics_bevy/src/lib.rs:189`); past the budget the farthest are `put_to_sleep` and get no forces; a frozen one
  wakes only once it ranks within `(1 - buoyancy.budget_hysteresis)` of the budget.
  Target: 256 samples <= 0.1 ms CPU; measured 0.103 ms median, 0.196 p99 (BY-9, As built).
- **Entry message**: `EnteredWater` when a body's submerged fraction rises from 0 (point, downward speed, mass): for
  splash sound and VFX later. Presentation only; nothing in gameplay reads it.
- **Master switch** `buoyancy.enabled` (the A/B arm; off = no forces, things sink as before).

## Net-ready

Fixed 60 Hz tick; the waves are a function of the twin time, the same on host and clients; floaters are ordinary
host-authoritative dynamic bodies (clients get poses); `EnteredWater` is presentation. Classic seam: the switch (or
not adding the plugin) is the vanilla behaviour (nothing floats); no classic rules are built.

## Tunables

Declared in `sf_water::buoyancy` (maths) and `sf_buoyancy_bevy` (system), `sf_tunables` `Def`s with unit, range,
source; kg/m3 and m/s have no `Unit` variant, so they use `Unit::None` with the unit in the help (precedent:
`swim.current.max_mps`, `sf_water/src/swim.rs:52`).

| Name | Default | Range | Unit | Source |
|---|---|---|---|---|
| `buoyancy.enabled` | true | bool | - | Guess (switch) |
| `buoyancy.water_density` | 1000 | 900-1100 | kg/m3 (None) | Reference (fresh water at 4 C) |
| `buoyancy.heave_damping_ratio` | 0.5 | 0-1.5 | Ratio | Guess (research §5.3: 0.3-0.7 settles in a few bobs) |
| `buoyancy.drag.linear_per_s` | 1.0 | 0-10 | 1/s (None) | Guess (UE `DragCoefficient` analogue; BY-5 checks flow coupling) |
| `buoyancy.drag.quadratic_cd` | 0.47 | 0-2 | Ratio | Reference (sphere drag coefficient) |
| `buoyancy.drag.angular_per_s` | 1.0 | 0-10 | 1/s (None) | Guess |
| `buoyancy.pontoon.min_radius_m` | 0.01 | 0.002-0.1 | Meters | Reference (research §5.3: omega dt 0.72 at 1 cm, stable < 2) |
| `buoyancy.pontoon.single_below_m` | 0.5 | 0.05-2 | Meters | Guess (UE: one pontoon for small props) |
| `buoyancy.pontoon.max_count` | 8 | 1-8 | Count | Industry (water.md, UE samples use 4-8) |
| `buoyancy.wake_water_speed_mps` | 0.05 | 0-1 | m/s (None) | Guess |
| `buoyancy.wake_hold_s` (BY-4) | 1.0 | 0-5 | Seconds | Guess (longer than rapier's 0.5 s sleep time: slow swell crests where the water's speed dips) |
| `buoyancy.wake_sink_speed_mps` (BY-7b) | 0.005 | 0-0.5 | m/s (None) | Guess (well under the ~4 cm/s of a 1050 kg/m3 corpse; resting bodies are ~0) |
| `buoyancy.pontoons_max` | 256 | 0-2048 | Count | Guess (water.md 32 x 8) |
| `buoyancy.budget_hysteresis` | 0.1 | 0-0.5 | Ratio | Guess |
| `mw.buoyancy.corpse_density` (adapter, BY-7, BY-7b) | 1050 | 900-1100 | kg/m3 (None) | Guess (owner 2026-11-29: corpses sink; top of research §5.5's 980-1050 living) |

Consts (maths, not tunables): `g` = `-PhysicsParams::gravity.y` (`body.rs:183`), the drag no-reversal clamps, the
stability radius bound (`omega dt <= 1`), the 4x4x4 lattice.

## Build rows

One deliverable + its test each. Tests are sanity for feel (settles, no NaN, nothing through the bed), exact for
maths. Owner looks register in `bevyrrowind/docs/visual-checks/water.md`.

- **BY-1** maths, `sf_water/src/buoyancy.rs` + `buoyancy_tests.rs` (Bevy-free): cap fraction, per-pontoon impulse
  (buoyancy, linear + quadratic drag, clamps), angular factor, its tunables. Test (`test -p sf_water`): fraction 0 /
  0.5 / 1 at `h` = -r / 0 / +r (1e-5); a 1-DOF integration of one pontoon at rho_b 500 on flat still water settles
  at half draft +-2 % within 10 s and |v| < 1 mm/s after; the same at rho_b 50 and r = min radius stays bounded
  (stability radius) and settles; rho_b 2000 keeps sinking; zero drag when `v_point = v_water`; heave damping
  leaves horizontal `v_rel` untouched (only the linear + quadratic terms act there); drag never reverses `v_rel` at
  dt 1/60 with r = min radius; non-finite height gives zero.
- **BY-2** pontoons, `sf_physics/src/pontoons.rs` + tests: `PhysicsWorld::pontoons`. Test (`test -p sf_physics`):
  box 0.2 m -> 1 pontoon at the COM; box 2x0.5x0.5 -> 4x1x1; crate 1 m -> 8; capsule (r 0.1, half 0.4, 1 m tall) -> 2
  along Y; a `BodyShape` hull fixture; volumes sum to the collider volume within 0.1 %, weighted centroid within 1 mm of
  rapier's COM, every radius >= min; mesh collider -> `None`.
- **BY-3** force path, `sf_physics/src/push.rs` + tests: `push_at`, `damp_angular`, `put_to_sleep`. Test: an awake
  10 kg body gets dv = impulse / m after one step (1e-4, gravity off); a sleeping body stays asleep, unmoved and
  with zero velocity after `push_at` (then woken: still at rest, no stored impulse); a held body stays held (not
  released); `undisturbed` unchanged by `push_at`; `put_to_sleep` on a lone awake body -> `is_sleeping` at once,
  `Slept` event and not in the awake set after the next step.
- **BY-4** the floaters system, new crate `sf_buoyancy_bevy` (manifests: hakari, deny, `bevy_variants.sh`): plugin,
  `Floater`, order, sleep rule, budget. Headless test (rapier world, one flat water body in a test `FloatWater`,
  fixed box bed): a 400 kg/m3 crate settles with its submerged pontoon volume at 40 % of
  `V` +-2 % (the pontoon model's draft: equal to `m / rho_w`, not the box's height ratio) within 10 s, then |vy| < 1 cm/s over 2 s (no
  jitter) and it sleeps; a 2000 kg/m3 box rests on the bed (above it, no NaN); on a test water bobbing 0.1 m at 6 s
  period, a floated crate never sleeps over 20 s; a crate inserted asleep under water (never floated) stays asleep
  and in place over 5 s; with the budget at 8 pontoons, the farthest of two 8-pontoon crates is frozen and wakes when
  the near one is removed, and a third crate falling through the air above the water is never frozen.
- **BY-5** drift: headless test in the same harness, a guide river (FL-5a body) carries a floating box downstream at
  the river speed +-10 % after 10 s (linear + quadratic drag only: the heave term is vertical), cross-flow < 5 cm;
  on still water it stays within 1 cm over 10 s.
- **BY-6** game items (`mw_environment_bevy/src/float.rs`, like `swim.rs`; `impl FloatWater for Water`): every
  dynamic item body that becomes awake in a worldspace with water gets a `Floater` with the adapter's density
  (physics-adapter mass rules); headless test with real cooked crate and barrel fixtures; owner check scene (things
  bob and drift, nothing jitters on calm water) in `visual-checks/water.md` + index line.
- **BY-7** corpses: limp ragdoll bones (`RagdollInstance::bodies`, `sf_ragdoll/src/instance.rs:87`; ragdoll code
  read only) get one `Floater` per ragdoll entity at `mw.buoyancy.corpse_density`. Headless test: a ragdoll dropped
  in deep water ends with its torso within 0.3 m of the surface after 10 s, no NaN, joint error < 5 cm. Line added
  to the BY-6 scene.
- **BY-7b** corpses sink (owner 2026-11-29): `corpse_density` default 1050; BY-7's test becomes: a ragdoll dropped in
  deep water sinks, every bone under the surface, settles on the bed (fastest bone < 0.3 m/s), no NaN, joint error < 5 cm.
- **BY-8** `EnteredWater` message: test, a crate dropped from 2 m emits exactly one message with speed within 5 %
  of `sqrt(2 g h)`; none while it bobs.
- **BY-9** measurement (`#[ignore = "measurement: ..."]`): 32 floaters x 8 pontoons on the twin ocean, us per tick
  (samples, maths, pushes) and the pontoon build cost per body; ledger line; budget verdict here.

## As built

- **BY-1** (2026-11-27) `sf_water/src/buoyancy.rs`: `submerged_fraction`, `pontoon_radius`, `stability_radius`,
  `heave_omega`, `pontoon_impulse(&BuoyancyParams, &PontoonInput, g, dt) -> PontoonImpulse { impulse, fraction }`
  (input: volume, radius, mass share, `rho_b`, depth below the surface, `v_rel`), `submerged_share`, `angular_factor`;
  six `Def`s in `buoyancy::TUNABLES` (not yet in the crate list: BY-4 wires them, like `swim::TUNABLES`). The drag
  clamp sums the per-axis rates (heave on y only) and caps the sum at 1. Tests `buoyancy_tests.rs` (12).
- **BY-2** (2026-11-27) `sf_physics/src/pontoons.rs`: `PhysicsWorld::pontoons(id, &PontoonParams { min_radius,
  single_below, max_count }) -> Option<Vec<Pontoon { center, radius, volume }>>` (re-exported); params are plain
  values, their `Def`s come with BY-4. Collider-to-body pose applied (identity today); `None` also for a body with
  other than one collider or no volume; a grid with no inside lattice point falls back to one pontoon. The split
  test is strict (`> single_below`), so an AABB a hair over 1 m (a decomposed hull) splits once more: 4x1x2, not
  2x1x2. Tests `pontoons_tests.rs` (7).
- **BY-3** (2026-11-27) `sf_physics/src/push.rs`: `push_at(id, impulse, at: WorldPos)`, `damp_angular(id, factor)`
  (factor clamped 0..=1), `put_to_sleep(id)`; each returns false and touches nothing for a body that is not dynamic,
  and the first two also for a sleeping or settling one or a non-finite input. Tests `push_tests.rs` (7: dv = J/m,
  off-centre spin, sleeping/settling store nothing, held stays held, quiet wake stays undisturbed, angular clamp,
  lone body `Slept` after `put_to_sleep`).
- **BY-4** (2026-11-27) new crate `sf_buoyancy_bevy`: `BuoyancyPlugin<W: FloatWater>`, `Floater { worldspace, bodies:
  Vec<FloatBody> }` (`FloatBody::new` / `from_world`; per-body private state: floated, wet, frozen, wake hold),
  `BuoyancySettings` bound live from `TUNABLES` (the 6 maths + 7 system `Def`s), `BuoyancyStats`, set
  `BuoyancySystems::Apply`; the tick itself is plain code in `tick.rs`. Added `buoyancy.wake_hold_s`: a vertical
  bob's water speed dips under the wake threshold for ~1 s at each crest, longer than rapier's sleep time. The tick
  is skipped when the step will be dropped (`PhysicsStats::steps >= max_steps_per_frame`). A body frozen before it
  ever floated still competes. Tests `tests.rs` (6, headless app).
- **BY-5** (2026-11-27) drift tests in `sf_buoyancy_bevy/src/tests.rs` over a real `sf_water::WaterWorld` (one
  straight FL-5a ribbon, 40 m wide, harness `app_on::<W>`): a 400 kg/m3 1 m crate at rest in a 1 m/s river reaches
  vx 0.992 m/s after 10 s (8.25 m downstream, 0 cross-flow); at flow 0 it drifts 0 m. The default
  `buoyancy.drag.linear_per_s` 1.0 couples drift to the flow within the spec's 10 %: no change.
- **BY-6** (2026-11-27) `mw_environment_bevy/src/float.rs`, added by `water::add` when `Physics` exists: `impl
  FloatWater for Water`, `BuoyancySystems::Apply` after `water::step`; `attach` (FixedUpdate, after the step) gives
  each body with a `Woke` this frame, in a worldspace the CPU query has water for (the exterior only), a `Floater`:
  items on their `ItemPivot` at `item_density` (record weight x 0.5 kg over the pontoon volume, weightless 400 kg/m3:
  the unclamped mass), other `PhysicsBody` entities (dev balls) at `None`. Record weights come from `FloatItemsHook`
  around the `Dynamic` and `Light` spawners (`ItemRecords` from `WaterInputs`). Tests `float_tests.rs` (4; shapes
  cooked by `fit_render`, the bake's path for items without authored collision, as real cooked shapes need the
  install): weightless 0.6 m crate rho 400, share 0.388; 90 kg barrel (simulated 60) rho 397.9, share 0.388; anvil on
  the bed; never-woken sunk crate unmoved and asleep; dev ball floats; no floaters in a worldspace without water.
- **BY-7** (2026-11-27) `float.rs` `attach_corpses` (FixedUpdate, after the step): a live `Ragdolls` entry whose
  `Ragdoll` is `RagdollMode::Death` (crumpling or limp: the crumple's powered first second floats too; knockdowns
  don't, they get up) gets one `Floater` of all its bones on the `Animator` entity, each at `mw.buoyancy.corpse_density`
  (970, live: a change re-densities floating corpses), marked `CorpseFloater`, removed with the ragdoll. Needs
  `sf_physics_bevy/ragdoll` (already on in the app). Delirium's corpses (human deaths, default on) are in its own
  physics and don't float. Test: the fixture biped (75 kg, 16 bones) killed 0.5 m over the lake: torso -0.048 m after
  10 s, stretch 0, all bones finite and over the bed; floater gone with the `Ragdoll`.
- **BY-7b** (2026-11-29) `CORPSE_DENSITY` default 970 -> 1050 (`Source::Guess`, range 900-1100 kept, live); the
  Delirium hand-off of Q1 dropped. Two floater fixes it needed (`sf_buoyancy_bevy/src/tick.rs` `float`): (1) drag and
  the sleep rule use the velocity the body moved at over the last step (COM displacement / dt, `FloatBody::last`),
  not rapier's post-step `linvel`: rapier integrates gravity in substeps, so a body these pre-step pushes hold at rest
  reads ~g dt / 2 of downward velocity (-0.078 m/s on the ragdoll) it never moves at, and heave + linear drag on it
  gave ~10 % g of phantom lift, holding the corpse at the surface (gap > g dt, a teleport or pop, keeps `linvel`);
  (2) `buoyancy.wake_sink_speed_mps` (0.005) wakes a floated body still sinking (it slept mid-water at -0.66 m).
  Tests: corpse (120 s) torso -2.86 m on the 3 m bed, fastest bone 0.087 m/s, stretch 0; `slow_sinker_reaches_the_bed_
  and_sleeps` (1050 kg/m3 0.2 m box: bed, asleep, fastest sink 0.116 m/s); the 400 kg/m3 crate's share 0.388 -> 0.396
  (nearer the exact 0.40), BY-4 draft 0.3992.
- **BY-8** (2026-11-27) `EnteredWater { entity, body, point, speed, mass }` (`add_message`, written in `Apply`) for an
  awake body whose `wet` flag goes false -> true: `point` on the surface under the wet pontoons' volume-weighted
  centre, `speed` downward relative to the water from the velocity before the tick's forces, `mass` = density x pontoon
  volume (the simulated mass is clamped). No re-arm timer: a bobbing body stays wet. Test: crate dropped 2 m, one
  message, 6.213 m/s vs sqrt(2 g h) 6.233 over its 1.98 m drop, at (0, 0, 0), 400 kg, none over 10 s of bobbing.
- **BY-9** (2026-11-27) ignored test `floaters_cost_on_the_ocean` (`sf_buoyancy_bevy/src/tests.rs`; release, one run):
  32 one-metre crates (256 samples, the whole budget, all active and awake) on the game's ocean (1 cascade, 64² twin,
  12 m/s wind), 600 ticks. Floaters tick 0.103 ms median, 0.196 p99, 0.357 max; samples alone 0.067 ms (0.26 us each,
  water.md's budget is 2 us), maths 0.004 ms, the rest (probes, ranking, wakes, ~204 pushes, damping) 0.032 ms; the
  host's twin step 0.030 ms. Pontoon build per body at attach: 0.2 m box 0.09 us, 1 m box 2.6 us, capsule bone 5.5 us,
  0.8 x 1 m cooked cone hull 136 us. **Budget verdict:** kept at 256 samples: the full budget is ~1.2 % of the 8.3 ms
  frame, at the 0.1 ms target within run noise, and the samples (65 %) are already 8x under their own budget; no bake.
  Left: hull pontoon builds cost 136 us each, so ~10 cooked items waking in one frame (an explosion) is a ~1.4 ms
  spike; the standard fix is a cache per cooked shape (items share their `Arc<BodyShape>`), not built (no burst seen).

## Review (BY-V, 2026-11-27)

Adversarial pass; every `path:line` and API name above was re-read in our code and the registry sources of
rapier3d 0.36.1 and parry3d 0.31.1; UE `FBuoyancyData` field docs read (4.27 API pages, E). Fixed:
- Heave damping was on all axes: a ~19/s rate would stop pushed crates dead. Now vertical only (UE `BuoyancyDamp`),
  plus a separate linear drag tunable `buoyancy.drag.linear_per_s`; BY-5 measures flow coupling at 10 s.
- `min_radius_m` did not keep light bodies stable (`omega dt` 2.02 at 50 kg/m3, 1 cm): added the stability radius.
- rapier's `apply_impulse_at_point(.., false)` still adds velocity to a sleeping body: `push_at` checks sleep (and
  settling) itself; BY-3 tests the stored-impulse case.
- `put_to_sleep` bookkeeping holds for a body alone in its island; a body in a mixed island stays listed awake as a
  read-only wall until its island sleeps (documented, harmless for the budget).
- Sleep rule: rapier's 0.5 s / ~0.1 m/s rule sleeps floaters at swell crests (thrash); the floater now keeps them
  awake while the water moves, and uses its own `floated` flag because the world resets `undisturbed` at every sleep.
- Budget froze airborne items too; only floaters in water compete now.
- Ragdoll bones are exempt from the mass clamp; collider frame = body frame; grid tie-break; `ActiveWorldspace`
  source and dependency named.
Confirmed unchanged: the heave `omega` formula (holds for the clamped radius), the grid examples, parry
`contains_local_point` on compounds and hulls, `local_center_of_mass`, rapier `sleep()` / strong wake semantics.
