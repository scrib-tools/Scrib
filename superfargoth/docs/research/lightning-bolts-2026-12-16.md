# Lightning bolts: shape, animation, strike choice, light (2026-12-16)

Scope: the visible bolt and where it falls. Flash timing, Nubis, Sea of Thieves clouds and the flash guideline are in
`local-weather-storm-light-2026-12-15.md` and not redone. "S" = a source states it; "I" = our inference.

## Answer to the owner's three questions
- Animated? Yes, but not as a slow growing leader. S: a stepped leader moves about 2e5 m/s (secondary figure, see 2), so a 3 km channel
  forms in about 15 ms, under one 60 Hz frame. I: the bolt appears whole on one frame, then restrikes and decay do the animating.
- Where it falls: today a hash picks a spot on a 2 km grid (`sf_weather/src/frame.rs`, `world_strikes`), no target. Below: a rolling-sphere
  pick over cheap candidates, still a pure function of (seed, clock).
- Research: yes now, below. A Bevy 0.20 crate with a Reed and Wyvill bolt exists (`bevy_elements`), so we adapt it, not write one.

## 1. Bolt shape
- Reed and Wyvill 1994 (SIGGRAPH, `10.1145/192161.192256`): a particle-style stepped-leader skeleton. S via the `bevy_elements` research note
  that read it in full (`docs/research/lightning.md` line 7, bevy_elements 2502eac), not read by me: segments rotated about the seed segment,
  angle about 16 deg mean (Uman), branch p 0.025 per segment, branch 10-20 segments, branch angle 0.18-0.75 rad, branch width 0.45-0.6 of
  parent, core `I = m e^-(d/w)^n` plus Gaussian glow. Cost: CPU, a few hundred segments, one-off per strike.
- Sea of Thieves (SIGGRAPH 2018 talk, Ang, Catling, Ciardi, Kozin): Houdini builds strike meshes from a randomised L-system, keeps the longest
  branch, stores per-vertex "on main branch" and "distance from origin", a vertex shader animates the strike. S, but only through a search
  summary; the ACM PDF returned 403 and the SIGGRAPH PDF timed out, so unconfirmed in the original. Baked meshes, run-time shader animation.
- NVIDIA D3D10 SDK "Lightning" sample: recursive subdivision of line segments on the GPU, drawn as camera-facing billboards with a gradient,
  plus a blur glow pass (https://developer.nvidia.com/w/SDK/10/direct3d/samples.html). Whitepaper `Source/Lightning/doc/lightning_doc.pdf`
  not read. It does not name Reed or Kim and Lin.
- Kim and Lin 2004 (Pacific Graphics) dielectric breakdown: S via the same bevy_elements note: needs a Laplace solve, "hours" on large grids.
  Not for run time. Space colonisation, Horizon, Ghost of Tsushima, RDR2, Just Cause, Witcher 3, Unity VFX: no primary source found,
  unknown. Unreal: Niagara ribbon renderer as a beam with Jitter Position, short lifetime so it flickers (Epic docs, beam how-to).
- Bright enough to bloom: HDR emissive well above 1 after exposure; `bevy_elements` uses 50,000 cd/m2 core scaled by the camera exposure
  and clamped to stay finite in Rgba16Float (visual.rs:19-22, 104-107). I: our existing bloom does the rest.

## 2. Animation
- S (Wikipedia "Lightning"): median flash 0.52 s, typically 3 or 4 strokes, return stroke up to a third of c. Not read: stroke gap about
  60 ms (Rakov, quoted in the bevy_elements note, line 11). Stepped leader about 2e5 m/s (one of several figures, 1e5 to 4.8e5; secondary,
  from an arXiv search summary, unopened). Dart leaders follow the first channel in most flashes (Kim and Lin via the note).
- What `bevy_elements` does (bolt.rs:236-300): one polyline, no growth; stroke times 0, then 1-3 restrikes 40-80 ms apart, amplitudes
  0.1-0.25, exponential decay tau 43 ms, envelope averaged over the frame so a stroke between frames is never skipped; restrikes redraw the
  main channel only, branches only on the first stroke.
- Ours today: `flash_at` has 3 strokes, decay 0.35/0.65 mix, hashed phase. Same idea, no mesh. I: keep it, feed the same envelope to the mesh.
- I: show the whole channel from frame 0. If a descent is wanted, reveal by vertex distance-from-origin over 1-2 frames (the Sea of
  Thieves per-vertex distance idea), a cheap shader uniform.

## 3. Where it strikes
- Real rule, S (Wikipedia "Lightning rod"): the leader steps toward the nearest grounded object; objects within the critical (striking)
  distance are likely hit; rolling sphere method, 46 m radius standard near the ground. S (Wikipedia "Lightning"): the field is strongest on
  grounded tops closest to the cloud base. A search summary says the best conductor wins, not only the tallest (unverified blog).
  The IEEE r = 10 I^0.65 formula I could not source: unconfirmed.
- Games: Breath of the Wild, metal weapons and metal blocks attract strikes (Zelda wiki, via search, not opened); players bait it. Others
  unknown. `bevy_elements`: strikes are a seeded Poisson process, uniform in an 8 km disc around the camera, attached at terrain height
  (strikes.rs:11-14, 185-197), a `StrikeLightning` message lets gameplay script one. No target logic.
- I, deterministic version: for strike i, draw K (say 8) candidate xz points from `hash(seed, i, k)` within the radius. Score = ground height
  + object top (bounds from a tag or a tall-object list), plus a bonus for tagged conductive things; pick the highest, break ties by hash. This
  approximates a rolling sphere (the highest point within 46 m wins). Terrain heights come from the heightfield, so peers agree. Gameplay
  targets (a tagged metal object near the player) override by message, as `StrikeLightning` does.

## 4. Rust, Bevy, others
Our `Cargo.toml` has `bevy = "0.20"` and `bevy_hanabi = "=0.20.0"`. No lightning, polyline or trail crate.
crates.io search for lightning, bolt, ribbon, trail, electric, beam, polyline: only the rows below are relevant.
Hanabi 0.20.0 (MIT or Apache) supports ribbons (`Attribute::RIBBON_ID`, src/lib.rs:1209, 1393; README "Trails / Ribbons"), a GPU particle path.

## Reuse table
| Project | Method | Licence | Bevy | What we take |
|---|---|---|---|---|
| bevy-coven/bevy_elements 0.8.1 (2502eac) `src/lightning/bolt.rs:133-250` | Reed and Wyvill polyline, seeded, pure CPU | MIT or Apache-2.0 | 0.20 | `generate`, `grow`, `Strokes` (about 300 lines, only needs `mix64`). Port with notice. |
| same, `visual.rs:172-232, 234-248` | crossed additive ribbons, ramp texture, unlit StandardMaterial | same | 0.20 | `ribbon_mesh`, ramp, `layer_color` idea; check fog and exposure against our pipeline |
| same, `strikes.rs`, `visual.rs:372-380` | Poisson strikes, PointLight 300 m up, shadows off | same | 0.20 | Only the idea; ours is already deterministic. |
| greysquirr3l/bevy_procedural_lightning (45241f3) | midpoint displacement, Hanabi particles | MIT or Apache-2.0 | 0.17 | Nothing: old Bevy, 0 stars, weaker model. |
| bevy_hanabi 0.20 ribbons | GPU ribbon particles | MIT or Apache-2.0 | 0.20 | Already a dependency; not needed for one polyline. |
| keijiro/SpektrLightning (Unity) | lightning mesh | none stated | none | Unusable, no licence. |
| Godot 2D lightning addons, Unity shaders (MIT) | 2D or shader-only | MIT | none | Not read; 2D, skip. |
| Community Shaders / Skyrim lightning mods | none found with a bolt implementation | n/a | n/a | Nothing found. |

## 5. Light
- S: `bevy_elements` uses a shadowless PointLight 300 m above the strike, 1e8 lm, range 5 km, tint (0.85, 0.92, 1.0) (mod.rs:28-32,
  visual.rs:372-380). Ours: shadowless DirectionalLight at the strike azimuth (fx.rs).
- I: stay directional with shadows off. The sky is a dark storm with sunlit gaps, so the sun's cascades already own the shadows; the
  flash is 100-300 ms, a shadow update per strike (reuse the cascade matrices, flash direction) is the only cost trick I would try, only if
  the owner asks. Screen-space shadows, fog scattering: no source read, unknown. Light in fog: the existing in-cloud glow carries it.

## Recommendation
Shape: port `bolt.rs` (Reed and Wyvill, MIT/Apache) into a Bevy-free `sf_weather` module, seed from (world seed, strike index).
Draw: the ribbon mesh and additive unlit material from `visual.rs`, HDR value from exposure so bloom takes it.
Animation: whole channel on frame 0, the `Strokes` envelope drives both ribbon and our existing flash; restrikes redraw the main channel.
Strike: K-candidate highest-point pick (section 3), tag override by message. Light: keep our shadowless directional flash.
Ours: the candidate pick, the data hookup, tunables. Reused: bolt generator, strokes, mesh. Unknown: Sea of Thieves details, games' targeting.
