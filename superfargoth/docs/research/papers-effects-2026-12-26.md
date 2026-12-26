# Papers against our code: particles and weather effects (2026-12-26)

For agents. Outside claims are from documents opened on 2026-12-26. "Ours" is the working tree of that day (the fire session was
editing `sf_fx*`). "p." = PDF page. A paper's ms are on its hardware, not the RTX 4060 laptop. Fog, shafts, bloom: see
`papers-light-2026-12-26.md`. Fire sheets, splashes, lamps on rain: see [fire](../../../docs/research/fire-2026-12-26.md).
Paths are under `superfargoth/crates/`.

Links: [Smolder26] https://advances.realtimerendering.com/s2026/content/AlexanderMueller_Smolder_Siggraph26.pdf .
[GG23] https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-23-high-speed-screen-particles .
[WBOIT] https://jcgt.org/published/0002/02/09/paper.pdf . [MBOIT] https://momentsingraphics.de/I3D2018.html .
[idTech6] https://advances.realtimerendering.com/s2016/Siggraph2016_idTech6.pdf .
[Tat06] https://advances.realtimerendering.com/s2006/Chapter3-Artist-Directable_Real-Time_Rain_Rendering_in_City_Environments.pdf .
[Lag2a] https://seblagarde.wordpress.com/2012/12/27/water-drop-2a-dynamic-rain-and-its-effects/ .
[Garg06] https://cave.cs.columbia.edu/old/publications/pdfs/Garg_TOG06.pdf . [Garg07] https://cave.cs.columbia.edu/old/publications/pdfs/Garg_EGSR07.pdf .
[NVRain] https://developer.download.nvidia.com/SDK/10/direct3d/Source/rain/doc/RainSDKWhitePaper.pdf .
[SoT18] https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf .
[KimLin] http://gamma.cs.unc.edu/LIGHTNING/lightning.pdf .
[Nubis22] https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf .
[GG19] https://developer.nvidia.com/gpugems/gpugems2/part-ii-shading-lighting-and-shadows/chapter-19-generic-refraction-simulation .
[GoT] https://blog.playstation.com/2021/01/12/how-stunning-visual-effects-bring-ghost-of-tsushima-to-life/ .

## Ranking: what a player sees for the least cost
1. Lamps on falling rain (planned: fire slice 4). Night streets; a light lookup per drop.
2. Flame volume: blue noise, fewer lighting steps when opaque, upscaler check (section 1). Almost free; the code is being written now.
3. Lightning glow per distance and a flash that lights particles (`sf.fx` `Lit`): small, unmeasured.
4. Turn on and measure what is built: rain landing, leaves, heat haze. No new research needed.
5. Upscaler bias mask for particles and rain (already `weather.md` open question 9). Removes smear.
6. Rain on the screen (specced, no code).
7. Leaves and dust pushed by bodies and fires.

## 1. Flames and smoke

**Ours.** Sheets with motion vectors and four-side light (`sf_fx_bevy/src/shaders/fragment_book.wgsl`, `book_lit.wgsl`), on where an
effect names one. `volume` flames: one card a flame, 4-64 steps, 3D value noise 64^3 (`noise.rs`, `volume_lib.wgsl`,
`fragment_volume.wgsl`), ends at scene depth, emissive, no self-shadow; **off** (`fx.flame.volume`), unseen, unmeasured. First step
offset by static screen noise (`fragment_volume.wgsl`).

**[Smolder26]** (IO Interactive, shipped in 007 First Light; read in full): baked OpenVDB smoke and effects, raymarched in compute.
- Data: sparse 4x4x4 bricks, 4 bits a voxel with min/max per brick, "basically no quality loss"; 2 bits lost shadow detail
  (p.58-64). Empty-space bitmask (p.59). Step size follows voxel size; stop at near-zero transmittance (p.92).
- Lighting is most of the sample cost, density lookup a small part (p.94). Fix: once transmittance falls below a threshold,
  light at half then quarter rate, shared across a wave, each pixel lerping two shared samples by blue noise: about **50 %**
  saved on dense smoke, less on thin (p.95-100).
- Self-shadow and shadows cast: 4 moments, 16-bit, per light volume maps 64-1024 (128 shown), in async compute; sampling about 30 %
  of a regular shadow (p.44-45, 89). Probe GI: one sample position per volume plus a baked low-res occlusion grid (p.60-61, 84).
- Noise: no filter of its own; blue noise offsets the start per pixel under TAA (p.90). FSR needs its reactive mask; DLSS needs
  per-pixel noise kept, half-rate lighting broke it (p.91, 97).
- Half/quarter-res volumes with spatial upsampling: bad upsample and heavy ghosting, dropped (p.92-93).
- Compositing with glass and fog: moment OIT, a single "integration depth" hack they dislike (p.76-82).
- Cost, PS5-like settings, shadows excluded, two shown cases (p.107): RTX 3060 1080p 1.08 and 1.23 ms; RTX 5060 Ti 1080p 0.63,
  DLSS Quality 0.30-0.37, 4K 2.0-2.4 ms. Cost is linear in pixels (p.109).
- First attempt, particles software-rasterised into moments, was dropped: blurry or dotted, costly shadows (p.28-33).

**Difference.** Ours is a much smaller thing: analytic noise, a flame that only emits. It needs no bricks, moments or compute.
- Take now: (a) the noise is static screen noise; use blue noise that changes per frame under TAA/DLSS (p.90; STBN is already
  vendored). (b) Keep full per-pixel resolution, no half-res pass (p.93). (c) Early stop exists (`through < 0.01`).
  (d) Lower steps by screen size before lowering resolution.
- Later, only for thick smoke as volume: transmittance-driven half-rate lighting, baked occlusion, a shadow map. Not for flames.
- Player notices: (a) grain that crawls or rings; a camp fire that fills the view costing frames.
- Cost: (a) one texture fetch. **Verdict: small change (a); needs measurement (near fire, 100 torches); smoke as volume: not yet.**

**Smoke lighting.** Sheets carry four sides; six-way is Unity's (fire doc). No newer paper opened. **Keep.**

## 2. Particle rendering

**Ours.** bevy_hanabi 0.20 GPU simulation. Instances sorted among translucents, cards inside one instance not (`sf_fx_bevy/src/effects.rs:130-138`,
wiki). Add / premultiply / blend. Soft edges from a 960x540 depth copy (`soft_m`, `sf_render_order_bevy/src/scene_depth.rs`). `Lit`:
one CPU light sum **per instance** (sun, moon, sky, point lights; no shadows, no spots). No low-res pass, no OIT, no motion
vectors or reactive mask. On: `fx.enabled`, hit bursts. Models' emitters on GPU: built, off (`mw.particles.gpu`,
`bevyrrowind/crates/mw_assets/src/gpu_particles.rs`).

- **Simulation and soft particles.** GPU simulation with a depth fade is the method of [GG23] 23.4. **Keep.**
- **Low resolution.** [GG23]: particles into a smaller target, max-of-depth downsample, full-res re-draw on edges; saves overdraw,
  costs image processing that loses when the effect is small on screen; halos remain. [Smolder26] p.93: ghosting under temporal AA.
  Our caps (64 instances, 20 000 particles) do not show a need. **Reject until a measured overdraw case.**
- **OIT.** [WBOIT] 2013: weighted average, two targets, no sort, an approximation with stated failure cases. [MBOIT] 2018: moments,
  also for volumes; [Smolder26] p.26: 224 bits a pixel, "very heavy". Player notices: smoke cards popping inside one column.
  **Keep sorting by instance**; WBOIT only if popping is seen.
- **Lit particles.** [idTech6] "Decoupled Particle Lighting": each particle's light is computed into a tile of an atlas at low
  resolution and the pixel shader reads it, so lamps vary across a puff. Ours is flat per instance, and one instance may serve 16
  seats. Player notices: a smoke column beside a torch is one brightness top to bottom. Cheaper step: read the froxel light or
  the view's light clusters per vertex. Cost unknown. **Small change** (per vertex), atlas only if that is not enough.
- **Temporal upscaler.** No mask for particles or rain ([Smolder26] p.91 lists the symptom). Player notices: trails behind sparks
  and streaks. **Build** the bias mask (`weather.md` question 9).

## 3. Rain and snowfall

**Ours.** Three camera boxes of closed-form streaks or flakes, 3 000 / 6 000 / 8 000 (`sf_precip_bevy/src/lib.rs:64`,
`shaders/precip.wesl`), top-down occlusion map, fogged, depth-tested; **on** (`weather.precip.enabled`). Drop colour is the kind's
tint times one brightness from sun height, overcast and flash (`sf_weather_bevy/src/fx.rs`, `precip_brightness`): **no lamps**.
Splashes, drips, mist at landing points: built, **off** (`weather.precip.landing`). Rings in puddles and on water
(`sf_render_order_bevy/src/rain_rings.wesl`). Distant rain curtains in their own volume, on (`sky.far_weather.volume`).

- **Occlusion and structure.** [Lag2a]: top-down depth map for splashes and drop occlusion, layered rain mesh, depth fade; PS3
  256^2 map 0.32 ms and splashes 0.33 ms; a 3 ms budget for all core rain at 30 fps. [Tat06] 3.6: layered screen rain plus
  10-15 000 drip particles and 5-8 000 splashes. Ours is the same or better (world-space drops keep parallax; [Lag2a] states the
  screen method fails looking down). **Keep.**
- **Streak look.** [Garg06]: a streak has speckles and bright bands from the drop's oscillation; a database of about 6 300 pictures
  by view and light direction; only close streaks show it, far thin ones do not. [NVRain] uses a subset (over 300 textures) lit
  by point and directional lights, with glows in fog. Ours is a smooth taper. [Tat06] 3.6.1: drops are brighter than what is
  behind them, and it biases them whiter because physical rain reads too faint. Player notices: rain vanishes at night beside a
  lamp. **Build** lamp light per drop (vertex, clustered, brighter backlit). **Reject** the Garg database for now.
- **Splashes.** [Lag2a]: crown mesh plus droplet sprite; a crown needs a thin water film and lives 10-20 ms, else droplets straight
  from the base; unlit for cost though backlit splashes matter at night. [Tat06] 3.6.3: one filmed milk drop, random size and
  mirroring, backlit by lamps plus an overhead light map. [Garg07] models droplet spread per material from 22 measured materials
  (abstract). Ours: cards along the normal. **Small change**: fire slice 2 crown, lit; per-surface splash by material later.
- **Snow.** No snowfall paper opened. Unconfirmed that ours lacks anything.

## 4. Rain on the screen

**Ours.** Specced, **no rain code** (`superfargoth/docs/specs/screen-rain.md`); the drops after surfacing are built and on
(`sf_water_bevy/src/lens.rs`, `water.lens`). [Tat06] 3.8 treats drops on glass as particles whose slope bends the frame, the
same family as the spec's plan (hold, release, run, film, from GPL code it cites). No better published method found here.
**Build as specced.**

## 5. Lightning

**Ours.** Reed-and-Wyvill bolt as two additive ribbons, one stroke envelope for bolt, a shadowless directional flash, in-cloud glow
and rain; flash capped against exposure, reduced-flash setting (`sf_weather_bevy/src/lightning.rs:1-200`,
`sf_weather/src/bolt.rs`, `strike.rs`). On with thunderstorms.

- [SoT18]: randomised L-system, longest path as main branch, per-vertex branch flag and distance from origin, animated in the vertex
  shader. (`lightning-bolts-2026-12-16.md` had this only from a search summary; now read.)
- [Nubis22] "Superstorm Lightning Effects": intra-cloud and ground discharges, a flash system gives Nubis position and intensity,
  multiplied by a stable mask so only part of the cloud lights; repeats building in intensity.
- [KimLin]: dielectric breakdown shape; glow by convolving with an atmospheric point-spread function, seconds per image. Offline.
- Difference: same core. Missing: intra-cloud flashes without a bolt that wander and build (check `LIGHTNING_GLOW_HEIGHT` use;
  unconfirmed how often ours happen), branch growth over 1-2 frames, shadows from the flash.
- **Keep**; small change: cloud-only flash sequences as data. **Reject** APSF (bloom does the glow).

## 6. Heat haze

**Ours.** A list of plume and hot-ground sources, one fullscreen pass after the upscaler, depth per pixel, no smear of near objects
(`sf_heat_bevy/src/pass.rs`, `shaders/haze.wesl`; spec `heat-haze.md`). **Off** (`heat.enabled`), never looked at, no cost.
[GG19] (Far Cry heat haze): render the frame to a texture, offset the lookup by a normal map, mask so near objects are not
dragged in. We have that and a choice of sources. Gap: no particle can bend the picture (spec says so), and glass or particles
are bent as if at the background. **Keep**; needs the owner's look.

## 7. Falling leaves, dust, ash storms

**Ours.** Leaves: effect per tree kind, gust-driven births, rocking and tumbling, lie on a plane (`sf_fx/src/shed.rs`,
`sf_weather_bevy/src/leaves.rs`), **off** (`fx.leaves.enabled`). Ash and dust: the same precip boxes as wind streaks
(`PrecipLook::Dust`, `sf_weather_bevy/src/fx.rs` `shape`), plus fog, cloud deck and ash on surfaces.

- [GoT] (shipped): leaves land on real terrain and roll, float and flow on water, are parted by characters (a displacement picture
  the particles sample), pushed up by a wind source at campfires; tens of thousands on screen; ambience as one camera-following
  system fed by a biome map instead of hundreds of placed emitters.
- Difference: our ground is a plane per tree; no bodies, no fire updraft, no water. Ours reads one wind field, the right base.
- Player notices: leaves floating over slopes; walking through leaves does nothing.
- Order: terrain height in the update shader; then `sf_wind` sources at fires and moving bodies (field exists); water later.
  **Small change.**
- **Ash storm:** no published storm-rendering method was opened. Unconfirmed. By our own reading: near ground-hugging sheets of
  dust (large soft `Lit` cards on `sf_fx`) are what the drops and fog do not give. **Needs the owner's look first.**

## Blocked: open in Chrome
- Nothing on the asked list failed: Tatarchuk 2006, Lagarde 2a and 2b, Garg and Nayar all downloaded here.
- Rockenbeck, GDC 2021, Ghost of Tsushima wind (members only, not tried beyond search):
  https://gdcvault.com/play/1027350/Blowing-from-the-West-Simulating
- Not searched or not found: a sandstorm talk; a newer smoke-lighting paper; a lens-rain paper.
- Downloaded, not used: Lagarde 2b (surfaces, another domain), NVIDIA Soft Particles (GG23 covers it).
