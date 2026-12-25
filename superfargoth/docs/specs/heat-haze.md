# Heat haze: hot air bends what is behind it

Owner, 2026-12-16: "note that we'll need some heat haze too": the air shimmers above fires, lava and hot ground. Row `haze` of the lanes after version 1.
A look feature, off in the game (`heat.enabled`) until the owner passed its look and its cost. Crates `sf_heat` (Bevy-free), `sf_heat_bevy`.

## Reuse check

- **`bevy-coven/bevy_elements`** 0.8.1, read at `2502eac` (`src/heat_haze/{mod,gpu}.rs`, `haze.wesl`, `docs/research/heat-haze.md`; MIT OR Apache-2.0): one
  fullscreen pass, up to 8 fires, each a plume that pushes the picture outward. We **port its plume** (profile, clearance over the flame, rising
  noise) and not the crate: it brings its own camera, units, noise and prepass plugins, keeps the first 8 fires instead of the most visible,
  draws with constants, needs MSAA off, and knows no hot ground. Entry in `THIRD_PARTY_NOTICES.md`.
- Bevy: nothing of its own. The pass follows our lens drops (`sf_water_bevy/src/lens.rs`).

## Industry comparison

Sources opened: Unity's HDRP at `09e812d` (method only, its licence is not ours), the research note above. The sites of Unreal, NVIDIA, arXiv and
Gamedev.net are closed to this session, so nothing is claimed about them or about any one game.

| | HDRP | bevy_elements | Ours |
|---|---|---|---|
| Who bends | any material or particle writes an offset into a buffer (`AccumulateDistortion`) | a list of fires | a list of plumes and hot layers, from records |
| Applied | one fullscreen pass, only where the stencil is set (`ApplyDistortion.shader`) | fullscreen | fullscreen; outside a screen box the CPU worked out: an exact copy |
| Hidden by what is in front | depth test when the offset is written (`Distortion Depth Test`) | depth, whole plume at once | depth, per pixel along the ray |
| What stands in front is not smeared in | looks the offset up again at the bent place; not hot there: no bend | no | the depth at the bent place: nearer than the hot air: no bend |
| Order | before the other post effects (`rendering-execution-order.md`) | before tonemapping | after the temporal upscaler, before bloom and tonemapping |

An offset buffer for particles (a card that bends) is the next step when an effect file needs one; the pass can read it then. Not built: nothing asks.

## Design

**Records** `sf.heat.source`, one more kind of fire = a file entry:
- `Plume`: `radius_m`, `from_m` (where the haze begins above the foot: the flame's tip, the flame itself is never bent), `height_m`, `strength`
  (shift at the profile's peak, as a share of the plume's radius on screen).
- `Layer`: air over a hot surface (lava, embers, asphalt): `depth_m` (the height at which the heat has fallen to 1/e), `bend_mrad` (the most a long
  look through it bends), `path_m` (metres in full heat for 63 % of that).

**Who is hot.** `HeatSource { source, size, area }` on any entity with a `GlobalTransform`; `area` (half sizes, turned with the entity) for a layer. An id
that is no record is warned of once and draws nothing. `HotGround { source, amount, height_m }`, a resource, is one endless layer: the land
under the sun. The host writes the amount.

**Which ones** (Bevy-free, tested): behind the eye, out of the picture or under `heat.min_px`: out. The rest by size on screen times strength,
the first `heat.max_sources` (capacity 16). One that nears the smallest size fades. The list is steady over time, per camera: a source that is there
counts `heat.keep` more than one that waits; one that loses its place fades out over `heat.fade_s`, and one that waits fades in only when a place is free, so
nothing pops, there are never more than the list holds, and of more equal sources than that the same ones stay. On a first look a source is there at once,
less so the nearer it is to the first one left out. What is not seen is forgotten.

**All hot air is relative to the eye** (world axes, origin at the eye), worked out on the CPU: exact far from the world's origin.

**A layer** is integrated in closed form. Along a look the height over the surface changes evenly from `a` to `b` over `L` metres (to the solid scene,
clipped to the area), so the heat passed through is `L d (e^(-a/d) - e^(-b/d)) / (b - a)`, `L e^(-a/d)` where `a = b`; it bends by
`bend_mrad (1 - e^(-heat / path_m))`. That gives by itself what one sees: nothing at one's feet, most at a flat look far away, the feet of far things more than
their heads. The direction is noise fixed to the direction of the look, rising; its grain is an angle, so that far shimmer never becomes finer than a pixel.

**The pass** runs only while something is hot in the picture: no component, no uniform, no draw otherwise. A pixel that nothing bends is copied exactly
(`textureLoad`). Depth is the main pass's, at the render resolution of an upscaler. MSAA above 1, an orthographic camera or a sub-viewport: no haze.

**Tunables** `heat.*` (all Guesses): `enabled` (false; feature switch), `strength`, `max_sources`, `fade_s`, `keep`, `min_px`, `speed`, `grain`.

## Not planned

Plumes that lean in the wind; colour fringes; mirrored sky over hot roads (that is a reflection, not a shimmer). Each needs the owner's wish first.

## Slices

| | What | State |
|---|---|---|
| HH-1 | `sf_heat`, `sf_heat_bevy`: records, choice, pass; numbers from a drawn picture on a software renderer | built 2026-12-24; not looked at, no cost measured |
| HH-2a | The game: level word `heat`, records, scene `level-heat-haze` with its panel | built 2026-12-25, off; not looked at (HAZE-1) |
| HH-2b | Fires of the world by a data file; a choice that is stable over time where more are equally visible than `heat.max_sources` | built 2026-12-25, off; not looked at |
| HH-3 | Hot ground under the sun: the amount from sun, cloud, wetness and the kind of ground, by data | |
| HH-4 | The sample: a campfire and a lava pit, by files | |
