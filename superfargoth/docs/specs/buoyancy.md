# Buoyancy: things that float (ROADMAP 3.7)

Status: spec (BY-S, 2026-11-27), nothing built. Research: [buoyancy-2026-11-27](../research/buoyancy-2026-11-27.md)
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
| UE5 Water `UBuoyancyComponent` (E) | spherical pontoons, cap volume, `FBuoyancyData` 1st/2nd-order vertical damping, linear + quadratic drag, angular drag, `MaxBuoyantForce`, water velocity pushes, enter/exit events | pontoons, cap volume, linear (damping-ratio) + quadratic drag on velocity relative to the water, angular drag, force bounded by full submersion, entry message | **match** |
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

**Per pontoon, per fixed tick** (60 Hz, `PhysicsParams::hz`, `body.rs:231`), with `h` = surface height at the
pontoon's XZ minus its centre height, from one `sample_many` per floater:
- Submerged fraction: `d = clamp(h + r, 0, 2r)`, `frac = d^2 (3r - d) / (4 r^3)` (spherical cap over sphere).
- Mass share `m_i = m V_i / V` (`m` = simulated mass, `PhysicsWorld::mass`, `world.rs:415`; `V` = sum of volumes).
- Body density `rho_b` = the floater's density when the host gives one, else `m / V`. Hosts give one because the
  simulated mass is clamped to `PhysicsParams::mass_range` (0.2-60 kg, `body.rs:234`): a 0.5 m3 crate at the
  adapter's 400 kg/m3 simulates at 60 kg, and `m / V` = 120 would float it far too high.
- Buoyancy (up, +Y): `F_b = m_i g (rho_w / rho_b) frac`. With `rho_b = m / V` this is `rho_w g V_i frac` (Archimedes);
  bounded at full submersion by construction (UE `MaxBuoyantForce`).
- Relative velocity: `v_rel = v_point - v_water`, `v_point = v + w x (p - com)` (rapier's world COM), `v_water` =
  the sample's `velocity` (river flow + wave orbital speed, FL-5a). Flow carries floaters through drag.
- Linear drag, sized from a heave damping ratio so every pontoon size settles in a few bobs: `omega_i =
  sqrt(3 g rho_w / (4 rho_b r_i))` (heave frequency at half draft, research §5.3), rate `lambda_i = 2 zeta omega_i`,
  `dv = -lambda_i frac v_rel dt`, with `lambda_i dt` clamped to 1 (explicit drag never reverses `v_rel`; maths guard,
  const). Applied on all three axes (drift and heave alike).
- Quadratic drag: `a = 0.5 rho_w C_d pi r_i^2 |v_rel| v_rel / (rho_b V_i)`, `dv = -a frac dt`, clamped so `|dv| <=
  |v_rel|` (same guard).
- The pontoon's impulse is `m_i (F_b / m_i dt + dv)`, applied at the pontoon's world point.

**Per body**: angular drag `w *= 1 - min(1, lambda_ang f_sub dt)`, `f_sub = sum(V_i frac_i) / V`. Righting moments
come from pontoon offsets; a one-pontoon item has none and floats in whatever orientation it lands (UE does the
same with one pontoon). A sample of `None` (no water) or a non-finite height gives a pontoon no force.

**Density** decides: below `rho_w` a body floats, above it sinks with water drag and rests on the bed. Items: the
adapter's mass rule density (Morrowind clutter 400 kg/m3, `physics-adapter.md:29`; metal heavier per its rules).
Corpses: `buoyancy.corpse_density` on the adapter side (BY-7), default just under water so torsos ride at the surface
(research §5.5: living bodies 980-1050, all men of a 1977 study float at full lungs; OpenMW corpses rise).

## Pontoons from a body (no bake)

`PhysicsWorld::pontoons(id, &PontoonParams) -> Option<Vec<Pontoon>>` (sf_physics, new module `pontoons.rs`) reads
the body's single collider (one per body: a part or a compound, `cook.rs:166-172`), so items, ragdoll bones
(capsules) and primitives need no host plumbing and the placement's scale is already in the shape:
- `V` = the collider's volume (parry mass properties at density 1); `com` = rapier's local centre of mass.
- Longest local AABB extent `< buoyancy.pontoon.single_below_m`: one pontoon at `com`, volume `V`.
- Else a grid over the local AABB: start at 1x1x1 cells and repeatedly double the axis whose cell is longest,
  while that cell is longer than `single_below_m` and the cell count stays `<= buoyancy.pontoon.max_count` (a 2 m x
  0.5 m x 0.5 m plank: 4x1x1; a 1 m crate: 2x2x2; a 1 m capsule bone: 2 along its axis). Per cell, a regular
  4x4x4 lattice of points tested with parry
  point containment gives the cell's inside fraction and centroid; empty cells are dropped; volumes are scaled so
  they sum to `V` exactly; then all centres shift by `com - weighted centroid`, so the pontoons' centroid is the COM
  (no spurious torque at rest).
- Cost: at most 8 x 64 containment tests per body, once, when the floater is attached (research §5.1: the
  `water.pontoons` bake is not needed). BY-9 measures it; bake only if it shows up.
- `None` for bodies that are not dynamic or have a mesh or heightfield collider.

## Force path (`sf_physics`, new module `push.rs`)

`apply_impulse` (`world.rs:512`) releases a held body and disturbs it; `set_velocity` (`:481`) disturbs: both wrong
for a per-tick force. A new module adds an `impl PhysicsWorld` block (the fields it needs, `engine`, `to_local`,
`live`, are `pub(crate)`, `world.rs:152`, `:239`, `:247`; only a `mod` line in `lib.rs`), no edits to `world.rs`,
carry, throw or contact code:
- `push_at(id, impulse: Vec3, at: WorldPos) -> bool`: rapier `apply_impulse_at_point(.., wake_up: false)` on a
  `BodyKind::Dynamic` body; no `release`, no `disturb`; a sleeping body is left alone. Impulses are one-shot `F dt`
  (research §5.2), so nothing persists into the next tick and nothing needs a reset (rapier user forces would).
- `damp_angular(id, factor: f32) -> bool`: scales the angular velocity, no wake, no disturb (precedent:
  `resist_rolling`, `world.rs:777`).
- `put_to_sleep(id) -> bool`: rapier `sleep()`; the world's own bookkeeping after the next step marks it asleep and
  at rest (`world.rs:829-837`).
- Waking uses the existing `wake(id)` (`world.rs:530`: disturbs, then wakes): the water moving a resting body is a
  real disturbance.

## The floaters system (new crate `sf_buoyancy_bevy`)

Thin Bevy crate: `bevy_app`, `bevy_ecs` (std), `sf_physics`, `sf_physics_bevy`, `sf_water`, `sf_tunables(_bevy)`,
`sf_world`, `sf_coords`, `glam`, `workspace-hack`. Chosen over a `physics` feature on `sf_water_bevy`: that crate is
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
- **Per floater**: skip if its worldspace isn't the active world; per body skip non-dynamic, held and sleeping
  bodies (`kind`, `is_sleeping`, `world.rs:1064`, `:457`); world pontoon centres from `pose` (`WorldPos`, so origin
  rebases need nothing); `sample_many`; BY-1 maths; `push_at` per pontoon; `damp_angular` per body.
- **Sleep rule**: floaters sleep like any body when rapier's thresholds hold (calm water). A sleeping floater whose
  bodies were submerged when it slept is woken (`wake`) when the water at its pontoons moves faster than
  `buoyancy.wake_water_speed_mps` (waves picking up, flow). Placed items that were never disturbed stay asleep where
  they were authored, even under water (the world's `undisturbed` rule, `world.rs:821`, Bethesda's placed objects
  likewise): a sunken chest stays sunk until something touches it; once disturbed, it floats.
- **Budget**: at most `buoyancy.pontoons_max` pontoon samples per tick (water.md's 32 floaters x 8 = 256). Floaters
  are ranked by distance to `PhysicsFocus` (`lib.rs:189`); past the budget the farthest are `put_to_sleep` and get
  no forces; a frozen one wakes only once it ranks within `(1 - buoyancy.budget_hysteresis)` of the budget.
  Target: 256 samples <= 0.1 ms CPU (BY-9 measures; the per-sample cost is unmeasured, research §5.4).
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
| `buoyancy.drag.quadratic_cd` | 0.47 | 0-2 | Ratio | Reference (sphere drag coefficient) |
| `buoyancy.drag.angular_per_s` | 1.0 | 0-10 | 1/s (None) | Guess |
| `buoyancy.pontoon.min_radius_m` | 0.01 | 0.002-0.1 | Meters | Reference (research §5.3: omega dt 0.72 at 1 cm, stable < 2) |
| `buoyancy.pontoon.single_below_m` | 0.5 | 0.05-2 | Meters | Guess (UE: one pontoon for small props) |
| `buoyancy.pontoon.max_count` | 8 | 1-8 | Count | Industry (water.md, UE samples use 4-8) |
| `buoyancy.wake_water_speed_mps` | 0.05 | 0-1 | m/s (None) | Guess |
| `buoyancy.pontoons_max` | 256 | 0-2048 | Count | Guess (water.md 32 x 8) |
| `buoyancy.budget_hysteresis` | 0.1 | 0-0.5 | Ratio | Guess |
| `mw.buoyancy.corpse_density` (adapter, BY-7) | 970 | 900-1100 | kg/m3 (None) | Reference (research §5.5, 980-1050 living; just under water so corpses rise, OpenMW) |

Consts (maths, not tunables): `g` = `-PhysicsParams::gravity.y` (`body.rs:183`), the drag no-reversal clamps, the
4x4x4 lattice.

## Build rows

One deliverable + its test each. Tests are sanity for feel (settles, no NaN, nothing through the bed), exact for
maths. Owner looks register in `bevyrrowind/docs/visual-checks/water.md`.

- **BY-1** maths, `sf_water/src/buoyancy.rs` + `buoyancy_tests.rs` (Bevy-free): cap fraction, per-pontoon impulse
  (buoyancy, linear + quadratic drag, clamps), angular factor, its tunables. Test (`test -p sf_water`): fraction 0 /
  0.5 / 1 at `h` = -r / 0 / +r (1e-5); a 1-DOF integration of one pontoon at rho_b 500 on flat still water settles
  at half draft +-2 % within 10 s and |v| < 1 mm/s after; rho_b 2000 keeps sinking; zero drag when `v_point =
  v_water`; drag never reverses `v_rel` at dt 1/60 with r = min radius; non-finite height gives zero.
- **BY-2** pontoons, `sf_physics/src/pontoons.rs` + tests: `PhysicsWorld::pontoons`. Test (`test -p sf_physics`):
  box 0.2 m -> 1 pontoon at the COM; box 2x0.5x0.5 -> 4x1x1; crate 1 m -> 8; capsule (r 0.1, half 0.4, 1 m tall) -> 2
  along Y; a `BodyShape` hull fixture; volumes sum to the collider volume within 0.1 %, weighted centroid within 1 mm of
  rapier's COM, every radius >= min; mesh collider -> `None`.
- **BY-3** force path, `sf_physics/src/push.rs` + tests: `push_at`, `damp_angular`, `put_to_sleep`. Test: an awake
  10 kg body gets dv = impulse / m after one step (1e-4); a sleeping body stays asleep and unmoved; a held body stays
  held (not released); `undisturbed` unchanged by `push_at`; `put_to_sleep` -> asleep after the next step.
- **BY-4** the floaters system, new crate `sf_buoyancy_bevy` (manifests: hakari, deny, `bevy_variants.sh`): plugin,
  `Floater`, order, sleep rule, budget. Headless test (rapier world, one flat water body in a test `FloatWater`,
  fixed box bed): a 400 kg/m3 crate settles with its submerged pontoon volume at 40 % of
  `V` +-2 % (the pontoon model's draft: equal to `m / rho_w`, not the box's height ratio) within 10 s, then |vy| < 1 cm/s over 2 s (no
  jitter) and it sleeps; a 2000 kg/m3 box rests on the bed (above it, no NaN); with the budget at 8 pontoons, the
  farthest of two 8-pontoon crates is frozen and wakes when the near one is removed.
- **BY-5** drift: headless test in the same harness, a guide river (FL-5a body) carries a floating box downstream at
  the river speed +-10 % after 5 s, cross-flow < 5 cm; on still water it stays within 1 cm over 10 s.
- **BY-6** game items (`mw_environment_bevy/src/float.rs`, like `swim.rs`; `impl FloatWater for Water`): every
  dynamic item body that becomes awake in a worldspace with water gets a `Floater` with the adapter's density
  (physics-adapter mass rules); headless test with real cooked crate and barrel fixtures; owner check scene (things
  bob and drift, nothing jitters on calm water) in `visual-checks/water.md` + index line.
- **BY-7** corpses: limp ragdoll bones (`RagdollInstance::bodies`, `sf_ragdoll/src/instance.rs:87`; ragdoll code
  read only) get one `Floater` per ragdoll entity at `mw.buoyancy.corpse_density`. Headless test: a ragdoll dropped
  in deep water ends with its torso within 0.3 m of the surface after 10 s, no NaN, joint error < 5 cm. Line added
  to the BY-6 scene.
- **BY-8** `EnteredWater` message: test, a crate dropped from 2 m emits exactly one message with speed within 5 %
  of `sqrt(2 g h)`; none while it bobs.
- **BY-9** measurement (`#[ignore = "measurement: ..."]`): 32 floaters x 8 pontoons on the twin ocean, us per tick
  (samples, maths, pushes) and the pontoon build cost per body; ledger line; budget verdict here.

## As built

(none yet)
