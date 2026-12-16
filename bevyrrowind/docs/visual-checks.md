# Visual checks

The owner's eyes judge rendering work (CONTRIBUTING.md "Tests and visual checks"). Agents take a few
sanity screenshots, then add an entry here with status **awaiting owner**
and move on. The owner confirms in batched passes.

This file holds **open** checks only (awaiting, partial, deferred). Bugs, rejected checks and known bugs included, are lines in
[`docs/bugs.md`](../../docs/bugs.md) (owner 2026-11-29); their entry in `visual-checks/<system>.md` stays as the repro. Closed ones (confirmed,
retired, decided) move to [`archive/visual-checks-closed.md`](archive/visual-checks-closed.md). Keep entries short:
run line, what to look for, status. History goes in the spec, not here.

## How to do a visual pass

Since 2026-10-19 the session runs the pass: it copies a current release exe (`target/release`, built with
`--features solari,dlss`; check the build's features first) plus the DLSS DLLs and `scenes.ron` into
`%TEMP%\bw-owner<N>`, so repo builds never block it, then launches **one window per check** for the owner and
says what to expect (memory: owner-visual-confirmation). The session launches every window and every A/B
variant (`--off ...`, `--dlss ...`) itself; the owner never types commands or relaunches with flags (owner
2026-10-21). The old `play\` folder is gone. Running it yourself:

1. **Open a terminal in the newest `%TEMP%\bw-owner<N>` folder.**
2. **List the scenes:** `.\bevyrrowind scene --list`.
3. **Open one:** `.\bevyrrowind scene <name>` (a unique prefix works:
   `.\bevyrrowind scene ghostfence-f`). The console prints the equivalent
   `view` command line and what to look for; the window shows the same in
   its top-left overlay. Add any `view` flag after the name for an A/B run,
   e.g. `.\bevyrrowind scene balmora --off farfield` or
   `.\bevyrrowind scene dlss-run --dlss performance`.
4. **Look, fly, flip.** A scene opens at its camera and hour with the clock
   paused. Keys:

   | key | does |
   |---|---|
   | WASD, Q/E, mouse | fly (free camera; Shift runs at 80 m/s) |
   | F1 | show/hide the help overlay |
   | F2 | sun shadows on/off |
   | F3 | perf panel: off, compact, full (frame, main/render/GPU, bound by; CW-17) |
   | Shift+F3 | terrain far shadows on/off (shadows past the cascades) |
   | F4 | DLSS: off, quality, balanced, performance, DLAA (exe built with `dlss`; on by default as `auto` since 2026-10-12, start with `--dlss off` for native) |
   | F5 | far-field level tint (L1 green, L2 blue, L3 purple) |
   | F6 / F7 | terrain LOD colors / terrain wireframe |
   | F8 | streaming rings overlay |
   | `[` / `]` | hour -/+ 0.5 (Shift: 0.1) |
   | P | pause/resume the clock |
   | T | time-lapse (x600; again for normal x30) |
   | F9 | print the camera as `--camera "..." --hour h` and copy it to the clipboard |
   | Delete | dev build: break the breakable you aim at (crate, barrel, urn, sack, pottery; IN38b1: state and log only, the model goes with IN38b2) |
   | F12 | screenshot to `play\shots\<scene>-<time>.png` |

   Not switchable live (decided at startup, compare two runs): `--off
   farfield` (alias `lod`), `--off terrain`, `--off sky`, `--off envmap`,
   `--off near`, `--off far`, `--off nif`, `--off lights`, `--off
   particles`, `--off farshadows` (terrain far shadow), `--off denoiser`,
   `--lod-tint`, `--far-tint` (initial state of F5), `--terrain-lod`,
   `--wire`, `--rt`, `--prepass`, `--resolution WxH`. Several `--off` parts go comma-separated: `--off farshadows,lights`.
5. **Mark the result** in this file: change the entry's `Status:` line to
   `confirmed` or `rejected: <what you saw>`, optionally with a camera from
   F9 or a screenshot from F12. A rejected entry becomes a line in `docs/bugs.md`; agents pick bugs up there.

Scenes live in `bevyrrowind/base/scenes.ron` (name, cell, camera, hour, flags,
what to look for). The exe reads `scenes.ron` from the current folder first,
then next to the exe, then its built-in copy, so a scene can be tweaked in
`play\scenes.ron` without a rebuild. From the repo: `cargo dev scene <name>`
(Bevy dynamically linked), and `cargo run -p bevyrrowind --features
dev,solari,dlss -- scene <name>` for the RT/DLSS scenes.

Synthetic scenes (framework examples) isolate one system on generated data;
they run from `D:\Gamedev\Bevyrrowind\superfargoth` with cargo (no exe in
`play`). See "Synthetic scenes" at the end.

### Entry format

`ID: title` — kind (game location / synthetic), launch command, what to look
for, A/B, status, source session. Status is one of `awaiting owner`,
`confirmed`, or `rejected: <note>` (then the bug gets a line in `docs/bugs.md` and
the index line goes; the entry stays as the repro).

---

---

## Open checks index

One line per open ID: `ID | status | file | title`. Entries live in [`visual-checks/`](visual-checks/); closed ones in [`archive/visual-checks-closed.md`](archive/visual-checks-closed.md). Add a new entry to the right system file and a line here.

### Awaiting owner (149)

GF-4 | run 3 2026-12-15: dots gone, blue near and far, no jump; FAILED on fog; fix built (same fog as the land, Fog glow slider), awaiting owner run 4 | [rendering](visual-checks/rendering.md) | The Ghostfence glows blue on its own, near and far; no dots without a source (BG-292, BG-294): `scene ghostfence-far`, panel (Insert) emitter switch, Forcefield nits, floor and tint sliders, fog switch (2026-12-15)
EM-1 | works, values later (owner 2026-12-14: classes = classic at start values, sliders drive flames to white, nothing wrongly blown out) | [rendering](visual-checks/rendering.md) | Emitter classes: `scene emitters-census-fire` first (fire, sparks, candles), then `emitters-balmora-night`; Alt+5 classic/classes, flame and glow sliders; do flames glow hot, smoke stay as before, lanterns stay lit by day
LOOK-1 | switches work, taste later (owner 2026-12-13: ACES liked for contrast, lacks colour, crushes blacks a bit) | [rendering](visual-checks/rendering.md) | The high-contrast look by eye: tonemapper (Alt+7), bloom (Alt+8), exposure, contrast, saturation in the Look tab; `scene level-sky-light`, then `balmora-sky-light` (2026-12-13)
TR-AT1 | answered 2026-12-15: plain ground has no repeat at 10 m, a visible one at 100 m; cliffs keep hex; paving goes plain (hex cuts the stones), new look on paved streets awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Terrain anti-tiling per layer and on cliff sides: `scene tx2-west-gash`, hillside at 07:00; panel (Insert) "Ground layers": per layer / all plain, "Cliff sides": hex / plain (2026-12-14)
TR-AT2 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Paving stones whole: `scene paved-street`, Caldera's cobbles, dry, 10:00, eye height; no toggle needed (2026-12-15)
TR-BL1 | passed 2026-12-15 | [terrain-water](visual-checks/terrain-water.md) | Object-terrain blending: `scene terrain-blend`, Suran's corner at noon, 5-8 m from a curved wall; panel (Insert) switch on / off, sliders band, noise, minimum height, distance (2026-12-15)
WA-34 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Foam carried by the water (FO-2) against foam made in place: `scene level-river` and `scene wa-seyda-noon --water-wind 14`, panel section Foam
WA-33 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | The new foam (FO-1) against the foam before, on the river lab and on the Seyda Neen coast: `scene level-river` and `scene wa-seyda-noon --water-wind 14`, panel (Insert) "Foam" first row, then the texture row (2026-12-16)
WA-32 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Which part of the water's light is the plain colour on the ripples (BG-314): `scene level-river`, panel "Show only", step through it on such ripples, then change the hour (2026-12-16)
WA-31 | failed 2026-12-16 (plain dark blue, BG-314) | [terrain-water](visual-checks/terrain-water.md) | Ripples that reflect downwards show water and sky, not a flat grey: `scene level-river`, panel "Ripples" first row off / on, change the hour (2026-12-16)
WA-30 | passed 2026-12-16 | [terrain-water](visual-checks/terrain-water.md) | The river's ripples follow the current on the one water and calm down into the lake (RF-6b): `scene level-river`, panel (Insert) "Ripples": off / on, strength, size, speed (2026-12-16)
WA-29 | passed 2026-12-16 ("it's amazing"; not the foam) | [terrain-water](visual-checks/terrain-water.md) | One water: lake, outlet, river, island, rocks, side river, delta as one simulated mesh (RF-6b, rough): `scene level-river`, panel (Insert) "The surface shows" (2026-12-16)
WA-28 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | The Odai's current follows its bed (RF-1): `scene wa-odai`, panel (Insert) "Current": one speed / the bed's (2026-12-16)
WA-26 | passed 2026-12-15 | [terrain-water](visual-checks/terrain-water.md) | Caustics on one plane + mips, HDRP's form (U5-P2): `scene wa-caustics`, docks at noon, from above then 1 m under; panel (Insert) "Caustics depth": planes / one plane + mips (2026-12-14)
WA-25 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Caustics drawn on half their planes a frame (U5-P): `scene wa-caustics`, docks at noon, from above then 1 m under; live toggle Ctrl+F3 Water "Caustics: every plane every frame" (2026-12-06)
UI-1 | awaiting owner | [player-ui](visual-checks/player-ui.md) | UI fix pass 1: message box cursor, dialogue keyword hover/plain names; `view "Seyda Neen" --open-ui message` (2026-11-29)
UI-2 | awaiting owner | [player-ui](visual-checks/player-ui.md) | Inventory: icons at once, equip/take off by click, equipped frame, F draws the equipped dagger; `view "Seyda Neen" --open-ui inventory` (2026-11-29)
PH-18 | awaiting owner | [physics](visual-checks/physics.md) | objects bump into the player (player capsule, slice 11), props stay still on room entry (slice 12), carry vs own capsule; Census Office, player mode (2026-11-29)
WA-18 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Swimming at the Seyda Neen docks (SW-1..SW-12): `scene wa-seyda-swim`, F11; dive Ctrl / rise Space / let go floats up, breath bar + drowning, climb out at the dock lip, Swift Swim + Water Breathing potions via console (2026-11-28)
PH-17 | awaiting owner | [physics](visual-checks/physics.md) | movement + carry feel after physics-before-movers reorder (IN11b), Seyda Neen day (2026-11-25)
WA-17 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Things float on the sea (buoyancy BY-6): `scene wa-seyda-noon`, throw dev balls with V into the sea; they float half under, ride the waves smoothly, drift slowly; A/B `buoyancy.enabled` (2026-11-27)
GC-2 | owner 2026-11-23: sparse, half buried, little sway; fixed (z offset, density, bend), awaiting owner | [groundcover](visual-checks/groundcover.md) | vanilla grass and ferns scattered from land textures, scenes `gc-ascadian`, `gc-grazelands`, `gc-bittercoast`, A/B `--off groundcover` (2026-11-22)
GC-M2 | awaiting owner (owner look 2) | [groundcover](visual-checks/groundcover.md) | mesh plants: per-clump sway, tip flutter, visible gust fronts, scenes `gc-ascadian`, `gc-grazelands` (2026-11-23)
GC-3 | owner 2026-11-23: carpet good, could be denser (density from industry standard) | [groundcover](visual-checks/groundcover.md) | grass blades carpet (`bevy_grass`), scene `gc-blades` (2026-11-23)
GC-M4 | owner 2026-11-23: working well; grass too bright green, same grass everywhere, thin near the camera | [groundcover](visual-checks/groundcover.md) | no groundcover under statics, blades at 150/m², scene `gc-blades` (2026-11-23)
GC-3n | awaiting owner | [groundcover](visual-checks/groundcover.md) | denser blades near the camera (near tier), scene `gc-blades` (2026-11-23)
GC-3e2 | owner 2026-11-24: much better, density + colour good, taller (done) | [groundcover](visual-checks/groundcover.md) | a blade style per region tinted by its ground (no uniform bright green), scenes `gc-blades`, `gc-blades-grazelands`, `gc-blades-bittercoast` (2026-11-24)
GC-T | owner 2026-11-24: nice, more exaggerated -> GC-T3 knee spread (relaunched) | [groundcover](visual-checks/groundcover.md) | trampling: plants and blades lean away from feet and bodies and spring back in ~2 s, scenes `gc-blades`, `gc-blades-grazelands`, `gc-blades-bittercoast` (2026-11-24)
LF-2b | owner 2026-11-22: reads natural, faces too smooth (wants hard edges); near faces get a jagged sawtooth (bug) | [worldgen](visual-checks/worldgen.md) | eroded fault scarps on `x10s` (`lf2b-scarps`): facets, chutes, debris cones, 25-143 m throws by region, no gully dents on faces (2026-11-22)
LF-2 | owner 2026-11-22: blades, not cliffs; rework LF-2b | [worldgen](visual-checks/worldgen.md) | placed fault scarps on `x10s` (`lf2-scarps`): tilted-block scarps with talus fans, relay ramps, repair ramps (2026-11-22)
ST-5 | awaiting owner | [streaming](visual-checks/streaming.md) | Far shadow map keeps its centre while walking (re-centres every 512 m), `scene ridge-shadows-morning` (2026-11-22)
WG-LOD | confirmed (owner 2026-11-22) | [worldgen](visual-checks/worldgen.md) | terrain shading decoupled from mesh LOD (normals, crevices, cliff rock from the finest resident level), `terrain.shade.*` A/B (2026-11-22)
RG-3 | owner 2026-11-22: one family, too smooth (river boulders); sharp families next | [worldgen](visual-checks/worldgen.md) | rock lab `scene level-rock-lab`: sf_rockgen boulders, 4 classes x 0.5-12 m, flat + slope, triplanar pack rock textures, LOD tint (2026-11-22)
RG-4 | owner 2026-11-22: "amazing", snap off (now default); columnar fixed, owner "fine" | [worldgen](visual-checks/worldgen.md) | rock lab sharp families: talus, jagged, columnar, scoria, slab; crease normals, edge snap (2026-11-22)
RG-8a | owner 2026-11-23: "good" (first look) | [worldgen](visual-checks/worldgen.md) | rock lab formations row: hoodoo, pinnacle, sea stack, volcanic neck, arch (`--camera forms`); boulder aspect spread (2026-11-23)
RG-9d | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab `--camera bedded`: bedded class, hard beds as ledges over recessed soft ones (batch with RG-9b/RG-9c)
RG-9f | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab `--camera spatter`: spatter class, flattened lava clots welded into one lump (batch with RG-9b-9e)
RG-9g | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab `--camera tor`: tor formation, rounded corestones stacked, shifted and turned (batch with RG-9b-9f)
RG-9e | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab `--camera entablature`: entablature class, fans of thin columns leaning in different directions (batch with RG-9b/RG-9c/RG-9d)
RG-9c | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab `--camera tafoni`: tafoni class, cavities of many sizes on sides and under overhangs (batch with RG-9b)
RG-9b | awaiting owner | [worldgen](visual-checks/worldgen.md) | rock lab typology: frost_block, bomb, column_segment, beach_column, soft_block, ventifact, river_cobble, crust_plate (`--camera typology`) (2026-11-27)
TN-1 | awaiting owner | [worldgen](visual-checks/worldgen.md) | Balmora 2.0 medina: Hlaalu buildings, walls and arches from the settlement tool on the 10x terrain (`x10s-b2`), no grading yet (2026-11-24)
TN-3 | works (tweaks later) | [worldgen](visual-checks/worldgen.md) | Balmora 2.0 on `x10hs-b2w`: low shores (height curve), Hlaalu culture pack, kit house per MU building, town streets, temporary garden trees (2026-11-24)
TN-4 | pass (owner 2026-11-26) | [worldgen](visual-checks/worldgen.md) | Regional roads meet Balmora 2.0's streets on `x10hs-b2w`: cut at the first town street and snapped onto it, no doubled ribbon, no gap; the 4 m road meeting a ~2 m lane accepted for now (2026-11-26)
WG-E2 | partial (owner 2026-11-27: 1-2 yes, 3-4 unclear, 5 unseen; floating trunk mushrooms) | [worldgen](visual-checks/worldgen.md) | scatter v2 forest structure on `x10hs-b2w-e2` (after `wt/ecosystems` merges): stands, clearings at roads and towns, size spread, understorey layers (built 2026-11-27, `worldgen-scatter.md`)
WG-E3 | awaiting owner | [worldgen](visual-checks/worldgen.md) | scatter v2 rocks on `x10hs-b2w-e2` (after `wt/ecosystems` merges + a bake): size spread, talus fans and outcrop debris, rocks seated, 18 rock classes by place and regime, pack models beside generated library rocks (built 2026-11-27, `worldgen-scatter.md` Rocks, `rockgen.md` (e), (f))
WG-P-look | planned (after WG-P3b) | [worldgen](visual-checks/worldgen.md) | generated wilderness sites: fitting ground, nothing floating or buried, enough to find between towns, natural clearings; contents next? (specced 2026-11-26, `sites.md`)
WG-LU-look | planned (after WG-LU3) | [worldgen](visual-checks/worldgen.md) | rural land use: fields as worked land, strips following slope and roads, gates at ways, no trees in fields, kept town in farmland (specced 2026-11-26, `worldgen-landuse.md`)
TN-2 | rivers parked (refactor) | [worldgen](visual-checks/worldgen.md) | Balmora 2.0 on `x10s-b2w`: Magna Urbis rivers + lakes (water mesh bodies) and regional roads (draped ribbons), town planned on true terrain (2026-11-24)
WG-SHARP | owner 2026-11-22: rework (prefers x10s base; LOD-change bug) | [worldgen](visual-checks/worldgen.md) | sharp terrain stack: WG-X7b triplanar cliff rock + crevices, Phase 3a runtime strata/Voronoi/ridges (`worldgen.sharp`), Phase 3b macro cliff pass (`x10cs`) (2026-11-20)
WG-G | awaiting owner (G1 seen: hitches, no visible detail → G2) | [worldgen](visual-checks/worldgen.md) | generated island in the game renderer, GPU erosion detail, `view world:` (2026-11-19)
WG-X | seen 2026-11-19: base OK; empty, 26 fps, sprayed flora, blobby relief | [worldgen](visual-checks/worldgen.md) | Vvardenfell 10x same map: additive volcano arms, then textures, settlements, flora (2026-11-19)
WG-V | awaiting owner | [worldgen](visual-checks/worldgen.md) | 3D worldgen viewer `worldgen-view`, S2 arms A0-A3 (B0-B3 next) (2026-11-18)
WG-S2 | partial (owner 2026-11-18: parallel "motherboard" channels in A1/A2; wants 3D) | [worldgen](visual-checks/worldgen.md) | 10x Vvardenfell erosion look test: hillshade sheets A0-A3 in `target/worldgen/s2/` (images, no game run) (2026-11-18)

EX-4 | planned (after X1-X3) | [weather-sky](visual-checks/weather-sky.md) | Overcast and storm by day (X2 weather EV bias, X3 cloud ambient): `view "Balmora" --day 173 --hour 15 --weather overcast` / `thunderstorm` vs `clear`; `set exposure.weather.k 0/1`
EX-5 | planned (after X1-X3) | [weather-sky](visual-checks/weather-sky.md) | Dusk at sun -4° (X1 twilight hold): `view "Balmora" --day 173 --hour 18.5 --weather clear` / `overcast`, no dip under the night
EX-6 | planned (after X1-X3) | [weather-sky](visual-checks/weather-sky.md) | Night reference 03:30 unchanged by X1-X3: `view "Balmora" --day 173 --hour 3.5`, clear / overcast / thunderstorm
EX-1 | awaiting owner (fix E1+E1b built 2026-11-17: tune `sky.moon.sky_scatter`, `sky.night.glow_ratio` live; floor 4.5 default) | [weather-sky](visual-checks/weather-sky.md) | Night darkness, three launch-flag arms vs today (`view "Balmora" --day 173 --hour 3.5 --weather clear`; `--night-ambient 2`, `--exposure-floor 4.5`, both halfway)
WA-16 | PASS 2026-11-26 evening (new bug: no swim animation plays; docs/reviews/owner-sitting-2026-11-26-evening.md) | [terrain-water](visual-checks/terrain-water.md) | The player swims (FL-5c, the rule now reaches the player's body): `view "world:.../x10hs-b2w"` river 55 into lake 161; swim at neck depth, float without drift in the lake, climb out; log `swim: body ... starts swimming` (2026-11-26)
WA-15 | planned (after FL-7) | [terrain-water](visual-checks/terrain-water.md) | Wading rings + short wake, flow unchanged (FL-7): `view "world:.../x10hs-b2w"` river 55 (WA-13 camera), third person; A/B `--off wadewake` (2026-11-26)
WA-14 | planned (after FL-6b) | [terrain-water](visual-checks/terrain-water.md) | Waterfall: curtain, plunge foam, mist (FL-6b): scene `wa-river-fall` (x10s-b2w), noon + dusk; A/B `--off waterfalls` (2026-11-26)
WA-12 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Lens droplets after surfacing (W-LENS): `scene wa-waterline`, free camera 2 s under then up, a quick dip, half in; first + third person; live toggle Ctrl+F3 Water "Lens droplets" (2026-11-28)
WA-11 | soft line passed 2026-12-16; storm and view from below awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Waterline through the lens (U4a-e, U2): `scene wa-waterline`, free camera down through the surface, then F11 + Tab third person; live toggle Ctrl+F3 Water "Waterline" / "Water surface from below"; storm as a second launch `--weather thunderstorm` (2026-11-28)
WA-10 | partial (2026-11-17 recheck: rings + no rain underwater pass; Bitter Coast must stay green, only visibility was wrong; storm sea still meek, no crest foam/spray (Sea of Thieves session); U4 waterline open) | [terrain-water](visual-checks/terrain-water.md) | Storm sea + underwater + rain rings (W-SEASTATE, U3, R1): `scene wa-seyda-noon --weather thunderstorm` (2026-11-17)
WA-8 | awaiting owner | [terrain-water](visual-checks/terrain-water.md) | Shore foam follows the wave energy, none on calm inland water (W-FOAM-GATE): `view "Balmora"` Odai, `scene wa-seyda-noon` beach (2026-11-17)
WA-7 | confirmed with follow-up (owner 2026-11-17: no regression, no visible change; F3 GPU numbers missing) | [terrain-water](visual-checks/terrain-water.md) | Water chain gated by visible water (CW-10a): release, `view "Balmora"` street then the river bank at noon, `set water.gate.visible on`, F3 GPU water passes before/after; turning toward/away from water: no pop, reflections valid (2026-11-17)
WA-6 | partial (2026-11-13: storm sea far too tame; moving white shore band in rivers/lakes, still seen 2026-11-15) | [terrain-water](visual-checks/terrain-water.md) | The sea follows the weather (W-WIND): `scene wa-seyda-noon`, BRP weather thunderstorm and back to clear (`time_scale` 120); smooth roughening and calming, no pop or re-roll; A/B `--off seawind` (2026-11-13)
WE-18 | planned (after CL-8) | [weather-sky](visual-checks/weather-sky.md) | Summit inside a deck (CL-7, CL-8): `scene summit-vivec --weather ashstorm` / `overcast`, walk down out of the base; fog-like view, no smear; A/B `--off cloudinside` (2026-11-26)
WE-19 | planned (after CL-8) | [weather-sky](visual-checks/weather-sky.md) | Summit above a deck, sea of clouds (CL-7, CL-8): `scene summit-vivec --weather foggy --hour 7`; lit tops, ridges poke through, valley fog only through holes; A/B `--off clouddecks` (2026-11-26)
WE-22 | passed 2026-12-14 (run 4) | [weather-sky](visual-checks/weather-sky.md) | Per-weather cloud shapes (CL-7): `scene level-cloud-lab`, one panel: a button per weather (starts on Cloudy), Deck sliders follow the weather, back-to-the-preset; edit `weather/clouds.ron` live; each weather its own shape, Thunderstorm anvil, Windy wind, rain decks soft
SW-PUD1 | passed 2026-12-15 (run 2, scene `puddles`) | [weather-sky](visual-checks/weather-sky.md) | `owner_launch.sh scene puddles`: Caldera's cobbles in rain, 15:00; panel (Insert) switch new / old film, sliders water level, hollow depth, distance: water in the gaps, tops dry with their relief
WE-23 | run 2 2026-12-14: edges sharper (yes), storm fog too thick (BG-286), no rain in the lab (BG-287); next: RDR2 reference tuning | [weather-sky](visual-checks/weather-sky.md) | Cloud contrast levers: `scene level-cloud-lab`, panel Image tab: tonemapper, exposure, eye adaptation, distance haze, weather fog, cloud checkerboard, cloud history; run 2: Catmull-Rom history + local rain fog on by default, fixed without a look, owner to confirm
WE-20 | awaiting owner | [weather-sky](visual-checks/weather-sky.md) | Cloudscape clouds old vs new (CL-1..CL-5): `scene level-cloud-lab` (test level, 8 km plate + marker towers, 07:16, cloudscape deck), N old/new, 1-6 decks, slider panel of cloudscape's cloud controls incl. wind (H, 0 reset); run 2: not yet cloudscape, owner tunes live; shape, types, shadows under their clouds, edge shimmer, undersides (2026-11-29)
WE-21 | planned (after CL-5) | [weather-sky](visual-checks/weather-sky.md) | Silver lining A/B (CL-5): `view "Balmora" --hour 18.5 --weather cloudy`, face the sun; `set sky.cloud.silver_lining subtle` / `strong` (2026-11-26)
WE-15 | partial (2026-11-13: clouds still goofy; bigger shape pass later) | [weather-sky](visual-checks/weather-sky.md) | Storm cloud shape (S3): `scene we3-ridge` 14:00, BRP thunderstorm over Ascadian Isles, look E/SE; domed tapering cells, anvil shelves, ragged base, sloped edge, not an extruded footprint; A/B `--off cbshape` (2026-11-13)
WA-5 | partial (2026-11-15: shore waves visible but faint bulges, crests do not bend; open sea small at 14 m/s; contact foam bad; FPS very low, unmeasured) | [terrain-water](visual-checks/terrain-water.md) | Gerstner shore waves over the real bed slope: `scene wa-seyda-noon`, `--water-wind 14`, `30`, `scene wa-bittercoast`; A/B `--off shoredepth` / `--off shorewaves`
WE-13 | confirmed with follow-up (2026-11-13: smooth rain fade, curtain visible, shimmer behind it much better, some left) | [weather-sky](visual-checks/weather-sky.md) | Local storm seen from outside: storm cell under its clouds, narrow ragged border, no ground-to-sky wall (CW-1 + S2; A/B `--off stormshape`)
SH-20 | partial (2026-10-30: smooth now; which lamps cast looks random, player and torches cast none; fixes built 2026-11-01: SH-21); owner 2026-11-15: shadow code changed since, may be stale, re-check | [shadows](visual-checks/shadows.md) | Character lamp shadows update per frame within 16 m (`--off movershadows` A/B)
SH-21 | partial (2026-11-01: torches cast; flicker, cut faces, choppy: SH-20b in progress); owner 2026-11-15: shadow code changed since, may be stale, re-check | [shadows](visual-checks/shadows.md) | Lamp and torch shadows on the player and torch-bearers; shadowed-lamp pick by view visibility (2026-11-01)
SH-23 | awaiting owner | [shadows](visual-checks/shadows.md) | Sun shadow early-out: Balmora noon, dusk, night, leaf light-through and contact shadows identical before/after (2026-11-09)
SH-24 | awaiting owner | [shadows](visual-checks/shadows.md) | Balmora at night: statics still cast into cached lamp shadows with GPU-culled statics, A/B `--off cpuculltag` (perf-push P3, 2026-11-12)
SH-25 | confirmed | [shadows](visual-checks/shadows.md) | Balmora street at night (`scene lamp-turn`): lamp shadows already there after a 180° camera turn and when walking toward lamps, no fade-in; note NPC shadow flicker among lamps (lamp-select, 2026-11-15)
SH-26 | confirmed 2026-11-16 | [shadows](visual-checks/shadows.md) | Balmora street 16:00 (`scene cascade-hold`): far sun cascades held between redraws; no popping, swimming or edge gaps when walking and turning; far NPC shadows may step (orch-11-15c, 2026-11-15)
SH-28 | confirmed 2026-11-16 (owner: "seems good", noon; dusk fade not separately checked; opt-in CW-3a, perf not yet measured) | [shadows](visual-checks/shadows.md) | Lamp shadow day gate: noon lamps under awnings, dusk fade-in, night unchanged (`BEVYRROWIND_LAMP_DAY_GATE=1`)
SH-29 | confirmed 2026-11-16 (owner: "seems all good"; opt-in CW-3b, perf not yet measured) | [shadows](visual-checks/shadows.md) | Point shadow face culling: no pop-in when spinning near a lamp, no seam gaps (`BEVYRROWIND_POINT_FACE_CULL=1`)
SH-30 | confirmed 2026-11-16 (owner: "everything looks right": rain 16:30 -> dusk fade -> night moon; opt-in CW-8, perf not yet measured) | [shadows](visual-checks/shadows.md) | Sun/moon shadow gate: dusk-rain fade, ashstorm, overcast noon look, dim moon (`BEVYRROWIND_SUN_SHADOW_GATE=1`)
SH-31 | confirmed with follow-up (owner 2026-11-17: Census + Balmora, no flicker, same on/off, face views drop; Balmora crash fixed same day); open: lamp shadows fade in too close | [shadows](visual-checks/shadows.md) | Lamp shadow cache: Census Office and Balmora 22:00, `set shadow.lamp.cache.enabled on`: same shadows as off when settled, crisp NPC shadows near lamps, no flicker or seam gaps, lamp face views near 0 when still
SH-32 | confirmed 2026-11-19 (owner: "seems to be working (fps higher)"; opt-in, handoff `docs/briefs/shadow-atlas-handoff-2026-11-19.md`) | [shadows](visual-checks/shadows.md) | Single-encoder batched point shadow pass (`shadow.lamp.batched_pass` + `shadow.lamp.cache.enabled`, CW-13a Slice A1): Balmora 22:00 and Census Office, shadows identical on/off, no SH-21a character flicker, `encode/pass:shadow_point_light/count` <= 1 (2026-11-19)
SH-33 | awaiting owner (opt-in CW-13b Slices A2-A3; `shadow_a3_atlas` all 4 arms `faster` U=0.0) | [shadows](visual-checks/shadows.md) | 2D Point Shadow Atlas (`shadow.lamp.atlas.enabled=on`, `max_lamps=48`): Balmora 22:00 and Census Office, 19-24 simultaneous shadowed lamps without SH-27/SH-31 close fade-in, seam-free 6-face projection, smooth mover/torch shadows, clean live toggle (2026-11-20)
SH-34 | confirmed 2026-11-22 (owner: vanishing gone; torch carrier flicker fixed by `CarriedLight`) | [shadows](visual-checks/shadows.md) | Balmora 22:00: lamp shadows of the player and NPCs stay attached while walking and turning, no vanishing or strobing between lamps; statics keep their sharpness when an NPC enters a lamp (shadow-review, 2026-11-22)
SH-35 | owner OK 2026-11-29 (BG-2, ROADMAP 1.38 F1; on by default, `shadow.sun.step`) | [shadows](visual-checks/shadows.md) | Sun-shadow lab (`scene level-shadow-lab`, 15:30 clear, clock running, Tab A/B): with the stepped sun, edges of thin casters 100 m from the origin hold still between small jumps; continuous, they crawl (2026-11-29)
SH-36 | owner FAIL 2026-11-29 (BG-70, BG-71, ROADMAP 1.38 F2; on by default, `shadow.lamp.cache.settle_handover`) | [shadows](visual-checks/shadows.md) | Lantern corner of the shadow lab (`scene level-shadow-lab-lantern`, 22:00 clear, B carry / I sway, Tab A/B): shadows follow a carried or swaying lantern and stay on, no fade, when it is put down (2026-11-29)
SH-37 | awaiting owner (BG-72, BG-73, ROADMAP 1.38 F3; on, no switch) | [shadows](visual-checks/shadows.md) | In context (`scene shadow-door-balmora-guild-night`, 22:00 clear; a lab cannot stream cells): lamp shadows ready on the first frame inside the Mages Guild, streamed buildings in lamp shadows, no ghosts after flying away and back (2026-11-29)
SH-38 | owner 2026-11-29, no visible difference A/B, no pop (BG-3, BG-4, BG-75, ROADMAP 1.38 F4; on, `shadow.lamp.atlas.screen_tiers`) | [shadows](visual-checks/shadows.md) | Cage corner of the shadow lab (`scene level-shadow-lab-cage`, 22:00 clear, Tab A/B): bar shadows on a wall from 2 m, screen tiers (1024) vs old distance tiers (512); plus BG-4 in Balmora at night (2026-11-29)
SH-39 | owner FAIL 2026-11-29 (BG-76, ROADMAP 1.38 F5; preset, `shadow.sun.split_lambda`) | [shadows](visual-checks/shadows.md) | Shadow lab up close (`scene level-shadow-lab-sun-near`, 12:00 clear, Tab A/B): sun shadows of a figure 2 m away, first cascade to 11 m (λ 0.92) vs the old 18.5 m (0.8) (2026-11-29)
SH-40 | owner FAIL 2026-11-29, temporal better, default reverted (BG-77, ROADMAP 1.38 F6; `shadow.filter.stable`) | [shadows](visual-checks/shadows.md) | Shadow lab kernel view (`scene level-shadow-lab-kernel`, 15:30 clear, clock held, Tab A/B): sun shadow edges under DLSS, stable kernels vs the per-frame temporal one (2026-11-29)
SH-41 | owner FAIL 2026-11-29, temporal better, default reverted (BG-77, ROADMAP 1.38 F6; `shadow.filter.stable`) | [shadows](visual-checks/shadows.md) | Shadow lab cage at night (`scene level-shadow-lab-cage-kernel`, 22:00 clear, Tab A/B): lamp shadow edges under DLSS, stable kernels vs the per-frame temporal one (2026-11-29)
SH-42 | owner 2026-11-29, no visible difference, default reverted (BG-78, ROADMAP 1.38 F7; `shadow.sun.hold.movers`) | [shadows](visual-checks/shadows.md) | Shadow lab movers (`scene level-shadow-lab-movers`, 15:30 clear, clock held, Tab A/B): a turning arm and a sliding block 17 m away, held cascade redrawn for movers vs the old every-4th-frame hold (2026-11-29)
SH-43 | owner FAIL 2026-11-29, A loses a lamp's shadows, default reverted (BG-79, ROADMAP 1.38 F8; `shadow.lamp.bias.texel`) | [shadows](visual-checks/shadows.md) | Shadow lab contact corner (`scene level-shadow-lab-contact`, 22:00 clear, clock held, Tab A/B): small things on a table by a candle and a figure's feet under a street light, texel bias + 5 cm near plane vs the old 8 cm bias + 25 cm near plane (2026-11-29)
SH-49 | PASS 2026-11-30 (A more complete than B) (local-shadows v2 before default; `shadow.lamp.v2`, off by default) | [shadows](visual-checks/shadows.md) | Balmora street at 22:00 (`scene lamps-v2-street`, Tab A new / B old): lamp and torch shadows from the start, walkers' shadows smooth, nothing pops or goes missing, A at least as complete as B
SH-50 | PASS 2026-11-30 (A more complete than B) (local-shadows v2 before default) | [shadows](visual-checks/shadows.md) | Eight Plates tavern (`scene lamps-v2-tavern`, Tab A new / B old): table and chair shadows from the start, patrons' shadows smooth, A at least as complete as B
SH-51 | PASS 2026-11-30 (A more complete than B) (local-shadows v2 before default) | [shadows](visual-checks/shadows.md) | Addamasartus cave (`scene lamps-v2-cave`, Tab A new / B old): post and rock shadows from the start, no speckles on rock, A at least as complete as B
SH-52 | awaiting owner (BG-119; `light.attach.emitter`, on by default) | [shadows](visual-checks/shadows.md) | Shadow lab attach corner (`scene level-shadow-lab-attach`, 22:00 clear, Tab A light at the glass / B at the hook): light pool centred on the lantern, frame and cap cast, no dark patch, no speckles
SH-48 | PASS 2026-11-30 (texel arm to default; holder shadow -> BG-119) (BG-79 re-check; `shadow.lamp.bias.texel`, off by default) | [shadows](visual-checks/shadows.md) | Shadow lab contact corner re-laid (`scene level-shadow-lab-bg79`, 22:00 clear, Tab A texel bias + lamp model out / B old): bottle, cup, book cast candle shadows in A; B's dark patch under the street light gone in A; no speckles
SH-47 | owner FAIL 2026-11-30 (A: no close shadows, shadows missing vs B; BG-79; `shadow.lamp.fixture_out`, off by default) | [shadows](visual-checks/shadows.md) | Shadow lab contact corner (`scene level-shadow-lab-near`, 22:00 clear, Tab A 5 cm / B 25 cm near plane): the cup and book by the candle cast a candle shadow only in A; nothing else changes
SH-46 | owner PASS 2026-11-30 re-run (first run FAIL: old viewer + items dynamic); nitpick BG-116 carried item's shadow steps (local-shadows v2 in context; `shadow.lamp.v2`, off by default) | [shadows](visual-checks/shadows.md) | Census Office (`scene census-lamps-v2`, Tab A new / B old lamp shadows): lamp shadows there from the start, nothing flickers or goes missing moving around, A at least as complete as B
SH-45 | owner PASS 2026-11-30 (local-shadows v2 with world statics + a mover, BG-112) | [shadows](visual-checks/shadows.md) | Shadow lab lantern corner (`scene level-shadow-lab-lantern-v2`, 22:00 clear, Tab A new / B old): statics' shadows from the start, the red post's shadow slides smoothly past the lamp, others steady, all there after B
SH-44 | owner PASS 2026-11-30 (re-run 3, after the GPU-preprocessing completeness fix) (local-shadows v2 L3a; `shadow.lamp.v2`, off by default) | [shadows](visual-checks/shadows.md) | Shadow lab lantern corner (`scene level-shadow-lab-lantern-v2`, 22:00 clear, Tab A new / B old lamp shadows): standing lantern shadow from the start (SH-36), carried and put down with no fade or flash
GI-1 | partial (2026-11-02: runs clean, but `flip gi` barely changes the room) | [gi](visual-checks/gi.md) | Dynamic probe GI in the Census office (`--off gi` A/B)
GI-2 | partial (2026-11-02: no artifacts seen; effect too weak to judge leaks) | [gi](visual-checks/gi.md) | DDGI visibility-weighted probe sampling: no leaks through the office floor/walls, bounce in corners (`--off gi` A/B)
GI-lampbody | awaiting owner | [gi](visual-checks/gi.md) | Lamp bodies don't light twice at GI hits (less hot bounce right around lamps, room fill kept) and interior ambient floor 0.1 (corners not pitch black) (`flip gi` A/B)
GI-sky-1 | "very nice" in Balmora (owner 2026-12-13), water under bridges fixed (BG-279, confirmed 2026-12-13): the default can go on | [gi](visual-checks/gi.md) | Blocked sky light and eye adaptation at clear noon: a deep dark hall, an alley, an eave, a bridge (`level-sky-light`, Alt+5 sky light, Alt+6 eye adaptation)
PH-16 | confirmed for console kill (2026-11-05); hit deaths unseen until C6 | [physics](visual-checks/physics.md) | A killed human NPC falls and stays dead under Delirium (console `kill`); beasts and creatures keep the clip + limp ragdoll
LT-reach | rejected 2026-11-05 (default back to 4 x) | [lights](visual-checks/lights.md) | Lamp reach follows shadow state: no light through walls, no ring or pop at pool edges, GI visible next to lamps (`flip gi` A/B; old reach `--range-unshadowed 4`)
FF-7 | PASS 2026-11-26 evening (no difference between A and B, no holes) | [rendering](visual-checks/rendering.md) | Far impostor trees look the same with the alpha test in the prepass only: `scene impostor-depth-ab`, Tab switches A (new) / B (stock) live; no holes, missing trees or flicker (BW-2c, 2026-11-26; first run: no fault in A, same-look not judged across two launches)
DL-5 | awaiting owner | [rendering](visual-checks/rendering.md) | Interior `--rt --off denoiser` runs without `sky_motion` validation crash
RO-16 | 2026-11-06: ground better (fix 1, N1), moonlight OK (N3); night too lit (closer to OpenMW), Secunda not visible; fix 2, N2 unconfirmed; noon not checked | [rendering](visual-checks/rendering.md) | Terrain "veil" at grazing angles, blue-grey at night: name the console switch that lifts it (`scene ro16-terrain-veil`)
RO-17 | parked (owner 2026-11-06) | [rendering](visual-checks/rendering.md) | Tree leaves reflect as one flat panel in the light colour, leaf texture lost (2026-11-05)
TX-lab | confirmed with follow-up (2026-11-15: N and M work well; lab lamp too bright, only visible at night) | [rendering](visual-checks/rendering.md) | Texture lab: swatches + cooked statics under low sun and orbiting lamps, N / M flip normal / ORM maps live (also `flip normalmaps` / `flip orm` anywhere); info panel says per swatch which maps exist, are bound, their format and tangents (`scene level-texture-lab`)
TX-5 | confirmed with follow-up (2026-11-15: depth works; POM swims on some rocks at grazing angles, fix later) | [rendering](visual-checks/rendering.md) | Parallax occlusion on statics from `_nh` height: depth in cobbles / bricks at grazing angles, no swimming, no smearing at silhouettes; L in the lab / `flip parallax` A/B (`scene level-texture-lab --lab-textures ...`, Balmora; re-bake with packs)
TX-6 | confirmed | [rendering](visual-checks/rendering.md) | Balmora 08:00 and night: statics shade the same with `--off flatnormal` vs default (tangents everywhere + shared flat normal map, fix B2, 2026-11-15)
TX-3 | PASS 2026-11-30 run 2 (run 1 FAIL: visibility ordering, fixed 807306ca) (textures.md S4d, ROADMAP 1.20; first GPU run of the streamer's level copy) | [textures](visual-checks/textures.md) | Texture-stream lab (`scene level-texture-stream-lab`, 12:00 clear, `--set texture.stream.enabled=true`): 16 level-chart panels at 3-200 m; near panels sharpen with no pop or black frame, Up/Down fly, B halves the budget (nothing missing), N tinted/neutral (2026-11-30)
SS-matclass | awaiting owner | [rendering](visual-checks/rendering.md) | Static material classes: every static looks as with `--off matclass` (textures, cutout edges, two-sided leaves, glow) in Balmora and Seyda Neen
SC-scene | owner: matches sc-noscene (2026-11-11); floating foliage + shadow flicker are not from --scene; 883 batch-full warnings; perf: ~2-3 ms SLOWER on (batch overflow; re-measured 2026-11-17 on the walk-once base: walk parity, standing -0.22 ms, ledger statics); on by default since owner play 2026-11-17 (PP-5) | [rendering](visual-checks/rendering.md) | Static scene (`--scene`): every static present, no double draw, nothing jumps after a 256 m walk; doors/lights stay entities
SC-lamps | awaiting owner (static scene on by default since 2026-11-17: lamp shadows of statics at night not yet checked on their own) | [rendering](visual-checks/rendering.md) | Lamp shadows of `--scene` statics at night: present, steady, recapture after a new cell (scene sc-scene-night)
RO-B | confirmed by owner 2026-11-16 (fix smoke-2: volume lighting, sum-of-lights saturation, exposure-relative fully lit) | [rendering](visual-checks/rendering.md) | Lit smoke shading + dynamic plume Aabb sort over sky and objects
PH-11 | partial (2026-10-30: still a walkable hole in the office floor, PH-12) | [physics](visual-checks/physics.md) | Physics fixes: no falls on load, still clutter, steady carry
WE-5 | confirmed with follow-up (2026-10-30: shelter too generous, cap to a few metres; clouds maybe high) | [weather-sky](visual-checks/weather-sky.md) | Ash/blight storm ignores terrain and objects, wrong ...
AL-2 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Walk loop, turns
AL-3 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Ramps and stairs
AL-5 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Props push
AL-7 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Idles, reactions, other rigs
AL-8 | confirmed with follow-up (2026-10-27: camera solved; hands on the lip + clipping: B2b next) | [anim-lab](visual-checks/anim-lab.md) | Waist mantle, player (climb clip on the body)
AN-7 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Capsule steady under a walker
AN-3 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Footsteps on the feet
AN-2 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Walkers stop within a step
AN-8 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Creature capsules fit the creature
AN-9 | awaiting owner | [anim-lab](visual-checks/anim-lab.md) | Planted foot holds through the heel roll
AN-10, AN-13, AN-14 | retired (2026-10-30: superseded by delirium) | [anim-lab](visual-checks/anim-lab.md) | Get-ups
DE-1 | confirmed 2026-11-19 (no-game fork numbers; hand-back jump fixed); earlier confirmed with follow-up (2026-10-27: floor slide fixed, push in F11 only; a crouched landing sinks ~1.5 s, later) | [anim-lab](visual-checks/anim-lab.md) | Delirium takeover: click-to-push, catch steps, blend-out to the idle, fall + roll-over + get-up
AL-TRUNK | confirmed in the browser 2026-11-12 (arms clear the chest, trunk upright); in-game mantle/combat clips not yet looked at | [anim-lab](visual-checks/anim-lab.md) | Matched retarget pose: retargeted clips keep Morrowind's trunk curvature (upright vs before), mantle/combat no worse
AU-3 | partial (2026-10-30: greets only very close; NPCs don't stop or turn) | [audio](visual-checks/audio.md) | NPC greetings, idle chatter, lip-sync level
AU-5 | confirmed through IN-33 q2 (owner 2026-11-26: door sounds work; superseded by IN-33, was rejected 2026-10-30: no swing, no sound, prompt only) | [audio](visual-checks/audio.md) | Swinging-door sounds
KM-1 (was IN-1) | awaiting owner | [player-ui](visual-checks/player-ui.md) | Keymap controls, rebind, gamepad, sneak hold vs toggle
IN-32 | partly confirmed 2026-11-26 (q4 "Sit" prompt, q8 bed E breaks nothing); q1-q3, q5-q7 awaiting owner | [interaction](visual-checks/interaction.md) | Activation through the interaction contract: talk, container, take, door unchanged; chair prompts "Sit" (IN32c)
IN-19 | PASS 2026-12-01 (candles; no lantern found; candelabras not snuffable BG-148) | [interaction](visual-checks/interaction.md) | Snuff / relight candles and lanterns: prompt, light and flame out and back, stays out across a cell reload (IN19c)
IN-47b | PARTLY PASS 2026-12-01 (flame, book pass; Lean does nothing BG-149; hold list FAIL BG-150; carry standard BG-151) | [interaction](visual-checks/interaction.md) | Re-check of the owner's prompt findings: snuffed flame gone, one word per key, list names each action, mouse/stick picks a row, owned book held to take (IN19d, IN47f-i)
IN-33 | partly confirmed 2026-11-26 (q1 opens and closes, q2 door sound); q3-q5 awaiting owner | [interaction](visual-checks/interaction.md) | Swing doors: inner doors turn open and closed on E, stop for the player, sound, "Close" prompt, stay open across a cell reload (IN33a-c3; replaces AU-5)
IN-38 | PASS 2026-12-01 (pieces shrink BG-155, baskets BG-156) | [interaction](visual-checks/interaction.md) | Breakables: the dev key `Delete` breaks the aimed crate, barrel, sack or pot; it vanishes (model + collision) and stays gone across a reload (IN38b1-b2)
IN-15 | PASS 2026-12-01 | [interaction](visual-checks/interaction.md) | Break and reset: a broken dock crate stays gone across loads and a day, comes back whole after 10 game days on the next load, never in view (IN15a-c3)
IN-38b3 | PASS 2026-12-01 | [interaction](visual-checks/interaction.md) | Spill: a broken dock barrel or crate drops its contents (bottles, gold, a shield) on the dock, E takes them, they stay across a load (IN38b3)
IN-1d | FAIL 2026-12-01 (owner, in game: pieces are flat squares, not parts of the pot: BG-138, plan interaction-fragments.md; pieces spawned where the pot had been placed: BG-139 fixed) | [interaction](visual-checks/interaction.md) | Break debris: a crate bursts into ~8 textured planks, a pot into ~5 shards, they settle and shrink away (IN1c, IN1d1-d2)
IN-OU | PASS (owner 2026-12-07: tankard and chair approved; same from the activity record, "everything is exactly as before") | [interaction](visual-checks/interaction.md) | Object-use lab `level-object-use`: an NPC picks up a cup, carries, drinks, puts it down, pulls the chair out, sits, stands, pushes it in, in a loop (OU5)
IN-OU-grip | FAIL (owner 2026-12-03: props float, player keeps that; BG-209..213) | [interaction](visual-checks/interaction.md) | Grip lab `level-grip-lab`: each prop (cup, bottle, book, hammer, bucket, broom) held in third person on its guessed grip, an NPC hands over the bucket (Alt+5), object_use.ron reloads show on the toast (OU5a)
IN-POSE | FAIL 2026-12-07 (NPC idle after the chair pull-out, dormant in the free camera; eased stool sit-down unsatisfying; fix on wt/pose-live) | [interaction](visual-checks/interaction.md) | Pose lab `level-pose-lab`: the player and an NPC sit (chair, stool, bench, prayer stool, bed edge), lie (bed) and lean (counter; wall spot NPC only) and leave cleanly; eased sit-down where a piece has no clip
IN-60 | normal round better after the jolt fixes (owner 2026-12-08: "yeah it's better"); interruptions still FAIL on the look (BG-258..260), chair shake open (BG-262) | [interaction](visual-checks/interaction.md) | Object-use lab `level-object-use`: interrupted while he sits or drinks (F near him, F again), the NPC starts his round again and chair and cup end where they belong
IN-VILLAGE | awaiting owner | [interaction](visual-checks/interaction.md) | The village `level-village`: 18 people live their day by themselves (Alt+5 day speed, Alt+6 morning, Alt+7 evening, Alt+8 night, Alt+9 who does what)
IN-LIFE | PASS (owner 2026-12-08; a shield clips the face in a yawn: BG-261) | [interaction](visual-checks/interaction.md) | Street life `level-street-life`: six NPCs make everyday gestures that fit the weather, the hour, a fire and a roof (Alt+5 weather, Alt+6 hour, Alt+7 gestures off / on)
LW-7 | PASS 2026-12-01 (Q4 not tried; BG-152, BG-153 seen) | [crime](visual-checks/crime.md) | Stolen goods: a held Take of an item Arrille owns files a theft; Arrille refuses to buy it back and takes it; an honest item still sells (LW-WIRE, LW-WIRE2; 2026-12-01)
LW-8 | PASS 2026-12-01 | [crime](visual-checks/crime.md) | Arrest in Balmora: with a console bounty a guard offers pay / jail / resist; paying takes gold, jail fades to the prison and releases; a Sadrith Mora guard ignores Balmora's bounty (LW14b, LW15b; 2026-12-01)
PM-1 | confirmed with follow-up (2026-10-30: mouse sliders, mute icon, Main menu button) | [player-ui](visual-checks/player-ui.md) | Escape menu and options (volume live and saved)
SV-2 | confirmed with follow-up (2026-10-30: thumbnails missing) | [player-ui](visual-checks/player-ui.md) | Save/load screens from the pause menu (save, overwrite, load, delete)
MM-1 | confirmed with follow-up (2026-11-11: flow works; look crude, text over grey boxes, not Morrowind/OpenMW) | [player-ui](visual-checks/player-ui.md) | Release start: intro logos, main menu with no world behind it, New game
OP-1 | confirmed with follow-up (2026-11-11: works; a plain list, needs real widget art); S2b1 description pane awaiting owner | [player-ui](visual-checks/player-ui.md) | Options rows: mouse-drag sliders, checkboxes (S2a, PM-1 follow-up)
LK-1 | owner: issues (submenus overlap) | [player-ui](visual-checks/player-ui.md) | Look pass L1: OpenMW frames on windows, boxes, framed buttons
LK-2 | owner: issues (Continue style) | [player-ui](visual-checks/player-ui.md) | Look pass L2: title menu as OpenMW image buttons, version text
FG-12 | confirmed 2026-11-23 (cost pending): A1-A3 per-pixel sun visibility (LSO, AS, bloom now off; earlier: AS blocky, LSO dark disc, bloom shimmering) | [weather-sky](visual-checks/weather-sky.md) | Sun glow shows through terrain (low sun behind a ridge, 2026-11-22)
FG-13 | awaiting owner | [weather-sky](visual-checks/weather-sky.md) | Sky shafts: rays between the clouds toward a low sun, `scene level-cloud-lab` (07:16, tower camera 300 m, face the sun), K on/off (2026-12-14; run 2: cloud fronts masked too)
FG-14 | PASSED 2026-12-15, run 4 (owner: "solved now. not blocky anymore"); run 3 failed (distant rain was the wrong cause: "no difference between the two"), run 1 failed | [weather-sky](visual-checks/weather-sky.md) | No stepped white patch on the far ridge (BG-291): `scene ridge-patch`, panel (Insert) "Cloud edge on the ridge" new / old (2026-12-15)
WE-24 | PASSED 2026-12-16 (owner: "1-2-3 yes"), values kept: underside 0.2, shadow 1.0, eye 0.35; run 2 awaiting owner: clouds half as tall, lower and closer together ("very high", "very distinct cells from each other") | [weather-sky](visual-checks/weather-sky.md) | a thunderstorm darkens the land, sun in the gaps: `scene storm-light`, panel (Insert) new / old and sliders (2026-12-16)
WE-25 | PASSED 2026-12-16, by dusk ("it's great") and at night after the flash cap ("lighting is now very nice"); glow 2.3 kept | [weather-sky](visual-checks/weather-sky.md) | `scene lightning`, panel (Insert) Strike near / far and sliders (2026-12-16)
FG-15 | PASSED 2026-12-15 (owner: "1- yes 2- yes 3-4- it's good, so that is fixed.") | [weather-sky](visual-checks/weather-sky.md) | Foggy weather lies in the valleys, seen from the hills and from inside: `scene valley-fog`, panel (Insert) "Valley fog" new / old (2026-12-16)
AI-11 | owner 2026-11-26: OK | [ai](visual-checks/ai.md) | perception lab: light vs dark lane, cover wall gaps, hearing stripes 4/8/14 m, scenes `level-perception*` (2026-11-25)
AI-12 | owner 2026-11-26: OK (Suspicious steps, looks, walks back; Alerted static = expected until AI29/combat) | [ai](visual-checks/ai.md) | sneaking (Ctrl) hides you: dark lane upright vs sneak, lit lane, sprint, behind; scene `level-perception-light` (2026-11-25)
AI-13 | Q1 PASS 2026-11-26 evening (stops and greets); new defect: the greeter walks a semicircle back to the player (docs/reviews/owner-sitting-2026-11-26-evening.md) | [ai](visual-checks/ai.md) | NPCs greet the player: stop, turn, Hello bark, no second greeting until ~8 m away, Seyda Neen noon, dev build (MA4c2, 2026-11-26)
AI-14 | Q1 pass 2026-11-26 (far sliding accepted), Q3 awaiting owner | [ai](visual-checks/ai.md) | far NPCs run at tier 0 (`tier0: N logical`), no jump while watched, no pop when they wake, none vanish; Balmora noon (AI10c2, 2026-11-26)
AI-15 | Q3 pass 2026-11-26, Q1-Q2 awaiting owner (village never unloaded) | [ai](visual-checks/ai.md) | NPCs keep where they stood and their facing after you leave (~300 m) and come back, none missing; Seyda Neen noon (AI10c3a, 2026-11-26)
AI-16 | Q3 pass 2026-11-26 evening (no double); Q1-Q2 not answered | [ai](visual-checks/ai.md) | an NPC that walks across a cell border stays when the cell it came from unloads, no jump at the border, no second copy where it started; Seyda Neen noon, `actors: N re-homed` (AI10c3b2, 2026-11-27)
AI-17 | awaiting owner | [ai](visual-checks/ai.md) | a far NPC that walks into the loaded town while bodiless appears out of view, no pop, no twin; Balmora noon, `ai.tier0: N bodies spawned into loaded cells` (AI10c3c2b2, 2026-11-27)
AI-18 | FAIL 2026-12-01 (not inside, BG-162) | [ai](visual-checks/ai.md) | an NPC sent through the lab's load door (Alt+8) waits at the door while seen, crosses out of view, is inside The Eight Plates once, no twin left; `ai.links: N crossed, M held seen` (scene level-ai; AI12h 2026-11-29, in the lab AIL-4 2026-12-01)
AI-19 | FAIL 2026-12-01 (BG-160, BG-161, BG-128) | [ai](visual-checks/ai.md) | NPCs answer you by temperament in the AI lab: the scholar asks then cries out when crowded, the guard walks up to a drawn sword, the shopkeeper calls out at you by its bed, the lamplighter looks at a snuffed lamp (scene level-ai --sound, 2026-12-01)
AI-20 | FAIL 2026-12-01 (no sit pose, same seat twice BG-165; no navmesh BG-166) | [ai](visual-checks/ai.md) | bake first; an NPC told to sit (Alt+9) walks to a free lab seat, sits and stays; a second NPC takes another seat (scene level-ai; AI14h 2026-11-29, in the lab AIL-4 2026-12-01)
AI-21 | PARTLY PASS 2026-12-01 (bed circling BG-159, labels BG-163) | [ai](visual-checks/ai.md) | AI lab: labels say what each NPC does, where and why; the shopkeeper walks to its bed at its edge, commoners shelter under the shed in a storm (scene level-ai, AIL-3, 2026-12-01)
AI-22 | FAIL 2026-12-01 (BG-158, BG-128) | [ai](visual-checks/ai.md) | AI lab: the lamplighter lights the six lamps at dusk and puts them out at dawn (scene level-ai, AI27g, 2026-12-01)
AI-3 | awaiting owner | [ai](visual-checks/ai.md) | perception gizmos (cones, bands, LKP, light, noise rings) + NPCs noticing and searching, Seyda Neen noon and 23:00 (2026-11-25)
AI-1 | awaiting owner | [ai](visual-checks/ai.md) | AI debug overlay (`ai.select`, `ai.trace`, plan gizmos) on a synthetic trace, example `ai_overlay` (2026-11-09)
NV-1 | confirmed by owner 2026-11-18 (Balmora: `nav.stats` good, `nav.draw tiles` streams and follows terrain after detail-mesh + terrain-origin fixes) | [ai](visual-checks/ai.md) | Baked navmesh tiles over Seyda Neen (`nav.draw tiles`, `nav.stats`), slice NV4c (2026-11-17)
NV-2 | confirmed by owner 2026-11-18 (Balmora) | [ai](visual-checks/ai.md) | NPCs walk smoothly on the fixed tick at low and high fps; wake, knockdown, ball hits without pops, slice NV7a (2026-11-17)
AI-2 | confirmed by owner 2026-11-18 (Balmora: no one frozen, follow drawn paths, log OK) | [ai](visual-checks/ai.md) | Balmora wanderers plan HTN wander/idle and walk navmesh paths, pathgrid only as fallback, slice MA3 (2026-11-18)
RG-1 | awaiting owner | [streaming](visual-checks/streaming.md) | Nothing pops in after a door fade or the loading screen lifts (reveal gate W1; `reveal:` lines)
DR-5 | confirmed with follow-up (owner 2026-11-17: door in/out fine; F3 drop not read) | [streaming](visual-checks/streaming.md) | Interiors park the exterior (`set stream.interior.disable_exterior on`): door in and out unchanged, F3 entities/main ms drop indoors
NS-3 | confirmed with follow-up (owner 2026-11-17: moonrise, per-moon glows; open: glow behind the disk, black inner circle on Masser) | [weather-sky](visual-checks/weather-sky.md) | Masser and Secunda
SW-8 | confirmed with follow-up (owner 2026-11-17: trail fixed after the viewport fix; crouch/NPC/1P not reported; small creatures leave no trace) | [weather-sky](visual-checks/weather-sky.md) | Legs and bodies carve deep snow (depth view from below): Skaal Village `surface set snow 1`, wade, crouch, NPC passing, first person
RO-22 | awaiting owner | [rendering](visual-checks/rendering.md) | Near/far handoff band: no gaps or doubles with GPU-culled statics, A/B `--off cpuculltag` (perf-push P3, 2026-11-12)
CB-5 | awaiting owner | [combat](visual-checks/combat.md) | First-person melee: swings where you look, soft aim bends onto the dummy, no lock in first person (scene level-arena, 2026-11-10)
CB-5b | awaiting owner | [combat](visual-checks/combat.md) | First-person attack look limits: the view stops ~45 deg off the body mid-swing, released at recovery; view model on and off (scene level-arena, 2026-11-10)
PL-6 | awaiting owner (2026-10-30: hard-landing lock removed until fall damage) | [player-ui](visual-checks/player-ui.md) | Recovery delay after jumping down from a high box (2026-10-30)
WALK-0 | awaiting owner | [player-ui](visual-checks/player-ui.md) | A/B ladder on the player's walk: speed_match, stride_warp, foot_placement, lean, side_lanes off one at a time (3.4c A0)
FP-1 | awaiting owner | [player-ui](visual-checks/player-ui.md) | First person shows body, arms and weapon with the head hidden (2026-11-10)
FP-1b | awaiting owner | [player-ui](visual-checks/player-ui.md) | First person: the player's shadow keeps its head under sun, lamps and a torch, raster and RT (2026-11-10)
FP-2 | awaiting owner | [player-ui](visual-checks/player-ui.md) | First-person view model (`flip viewmodel`): weapon and arms at the body FOV, never in walls, lit like the world, no DLSS/TAA smear; shader-compile log line (2026-11-10)
PP-4 | unblocked 2026-11-23 (menu flow v3 built, check with MF-1) | [rendering](visual-checks/rendering.md) | Graphics page: Esc > Options > Graphics in Balmora 22:00, overall + group rows live behind the menu, Custom, restart badges, saved across a restart (T5d, 2026-11-16)

### Partial (12)

SH-15 | partial | [shadows](visual-checks/shadows.md) | 8 cached lamp shadows
DR-1 | partial | [streaming](visual-checks/streaming.md) | Through a door into an interior
DR-2 | partial | [streaming](visual-checks/streaming.md) | Back out
LT-2 | partial | [lights](visual-checks/lights.md) | Dark interior keeps its lights
PH-7 | partial | [physics](visual-checks/physics.md) | Item body shapes
PH-9 | partial | [physics](visual-checks/physics.md) | knockdown and get-up
WA-1 | partial (2026-11-12: still flat at the shore (normals scaled with displacement), bad foam, no rain or wake ripples; Phase 4) | [terrain-water](visual-checks/terrain-water.md) | Open sea, W2 FFT ocean
IV-1 | partial | [player-ui](visual-checks/player-ui.md) | Take items and Fargoth's ring; inventory layout, hover, drop, paper doll missing
IV-2 | confirmed with follow-up (2026-10-30: icons only on hover, E should close) | [player-ui](visual-checks/player-ui.md) | Container window: the ring barrel outside the Census office (ring), move both ways, Take all closes
GF-1 | partial (2026-11-19 run 2: far fence visible, much darker than the rest from afar, tweak later; sky objects are RO-18) | [rendering](visual-checks/rendering.md) | Ghostfence appears complete, never late
GF-3 | passed (owner 2026-12-15: "the ghostgate seems fixed now") | [rendering](visual-checks/rendering.md) | Far fog and haze on the Ghostfence and other blended surfaces (BG-16), `scene ghostfence-far`, Features panel switch `sky.translucent_fog.far_media` (2026-12-15)
CB-3b | partial 2026-11-12 (held guard loop jumps; stamina refills too fast to test the break; regenerate clips) | [combat](visual-checks/combat.md) | Guard (hold right mouse / L1) in third and first person: front hits guarded (no reaction, stamina dip), back hits not, guard break at 0 stamina; body follows the view in first person (scene level-sparring, 2026-11-10)
PL-7 | partial (owner 2026-11-11 re-test: feet on the ground OK; stop pops a leg back + hip rise, arms point back on slopes, head too tilted; locomotion rethink) | [player-ui](visual-checks/player-ui.md) | Player foot placement on slopes and stairs, K A/B (P-IK1, 2026-11-11)

### Confirmed with follow-up (19)

TR-REL1 | confirmed by owner 2026-12-15, run 3 ("much better"; height 20-30 cm -> game value 0.25 m; follow-up: GPU cost bench before turning it on, off by default) | [terrain-water](visual-checks/terrain-water.md) | Ground relief from pack height maps: `scene tx2-west-gash`, panel (Insert) "Ground relief": on / off, slider 0-0.5 m; F7 wireframe
WA-22 | confirmed by owner 2026-11-29 (follow-up BG-86 swimmer too high) | [terrain-water](visual-checks/terrain-water.md) | Water Walking in the water lab (WW-1, WW-2, WL-2): `scene level-water`; F11, N, walk off the deck on the water, N to drop in, N while swimming to be lifted, not under the roof (2026-11-29)
WA-23 | confirmed by owner 2026-11-29 (follow-up BG-86 swimmer too high) | [terrain-water](visual-checks/terrain-water.md) | Wading slows you down (WD-1a, WD-1b, WL-2): `scene level-water`, Water Walking OFF; F11, run down the ramp into the pool until you swim, then back out: gradual slowdown, no jolt at the swim entry (2026-11-29)
WA-24 | confirmed by owner 2026-11-29 (follow-up BG-87 waterline wonky) | [terrain-water](visual-checks/terrain-water.md) | Particles under the water take its fog (WT-4b, WT-5): `scene level-water-fog`, camera under the pool, Tab A water fog / B air fog on the bubbles; F11, swim to the waterline: the torch above keeps the air look (2026-11-29)
WA-21 | confirmed by owner 2026-11-29 (follow-ups BG-88 ledges, BG-89 NPC on the water, BG-90 no drowning overlay) | [terrain-water](visual-checks/terrain-water.md) | Swimming in a flooded interior (IP-1..IP-3): `scene wa-interior-swim`, Vivec Foreign Quarter Underworks from its door's arrival; F11, swim, dive, climb out, stay under (2026-11-29)
WA-20 | confirmed by owner 2026-11-29 (follow-ups BG-91 grain, BG-92 fast caustics, BG-93 no clouds under water; Q4 open) | [terrain-water](visual-checks/terrain-water.md) | Underwater light shafts (U6a-c): `scene wa-shafts`, 4.5 m under by the ship moored at the Seyda Neen docks, noon, clear; toward the sun, down, then the docks; live toggle Ctrl+F3 Water "Underwater light shafts" (2026-11-29)
WA-19 | confirmed by owner 2026-11-29 (noon, storm subtle, dusk none; follow-up BG-92 too fast) | [terrain-water](visual-checks/terrain-water.md) | Caustics on the shallow bed (U5c, U5d): `scene wa-caustics`, docks at noon, from above then 1 m under; again `--weather thunderstorm` and `--hour 18.5`; live toggle Ctrl+F3 Water "Caustics under the water" (2026-11-29)
DL-3 | confirmed with follow-up | [rendering](visual-checks/rendering.md) | Ray-traced Census Office with Ray Reconstruction
WA-2 | confirmed with follow-up | [terrain-water](visual-checks/terrain-water.md) | Shore and region optics, W3
RO-A | confirmed with follow-up | [rendering](visual-checks/rendering.md) | Translucents cast no shadows; distant lights and rai...
DJ-1 | confirmed with follow-up | [player-ui](visual-checks/player-ui.md) | Talk to Fargoth, Sellus greeting; resizable window wished
DJ-2 | awaiting owner | [player-ui](visual-checks/player-ui.md) | Dialogue action buttons, Persuasion submenu modal (written 2026-11-08, untested)
PUI-SV3 | awaiting owner | [player-ui](visual-checks/player-ui.md) | Trade screen over the dialogue: Barter with Arrille, stage, haggle, accept, cancel (TR2)
PUI-SV4 | awaiting owner | [player-ui](visual-checks/player-ui.md) | Training list over the dialogue: top 3 skills, prices, refusals, buy +1 and 2 h pass, Back (A3)
DJ-15 | PASS 2026-12-01 (UI readability -> ui-adapter U-P9) | [player-ui](visual-checks/player-ui.md) | Quick replies under a greeting: 2-3 timed replies, a pick answers, "I'd like a word." opens the window, ignore fades (scene level-talk-lab, DQ-39d)
DJ-11 | FAIL 2026-12-01 (BG-129..131) | [player-ui](visual-checks/player-ui.md) | Checks and gated options: Arrille's Mercantile gate shows have/need, the Speechcraft check its odds, a failure stays locked until the skill rises, the skill interjection (scene level-talk-lab, DQ-42b)
DJ-16 | FAIL 2026-12-01 (BG-132, BG-133) | [player-ui](visual-checks/player-ui.md) | Two NPCs talk to each other: turns with gaps, read close by and not from afar, walking up catches the end, a rumour teaches a topic (scene level-talk-lab, DQ-45c)
DJ-7 | FAIL 2026-12-01 (voices PASS, barks BG-134) | [player-ui](visual-checks/player-ui.md) | Voice barks: each lab NPC greets in its Morrowind voice with a subtitle, `7` theft seen / `8` fight starts get the nearest NPC's line, no back-to-back repeat (scene level-talk-lab, DQ-25b)
SV-1 | confirmed with follow-up | [player-ui](visual-checks/player-ui.md) | Quicksave / quickload; load sometimes spawns below the floor
PP-1 | confirmed, follow-up | [rendering](visual-checks/rendering.md) | F3 perf panel (CW-17, release build): numbers refresh, bound-by matches the feel, flipping a CW switch moves them (2026-11-16)
PP-2 | confirmed, follow-up | [rendering](visual-checks/rendering.md) | Graphics presets live: Shift+F4 cycles extremely_low..ultra in Balmora night and day, F3 follows, custom after a hand change (T5b, 2026-11-16)
SW-7 | confirmed with follow-up (owner 2026-11-15: night puffs good, "much better", drift with the wind liked; look rework still open) | [weather-sky](visual-checks/weather-sky.md) | Kick-up puffs (W7): Skaal Village `surface set snow 1` walk/run/sprint: white-blue powder puffs at each foot-down, bigger when running, lit like the snow (shadow, night); Ghostgate `surface set ash 1`: grey-brown puffs drift downwind; `--off kickup`
SW-6 | confirmed with follow-up (owner 2026-11-17: ramp good); open: shin trails, ash depth, SW-6b drip lines | [weather-sky](visual-checks/weather-sky.md) | Knee-deep snow + footprints (W6a/W6b): Skaal Village `surface set snow 1`, walk: snow raised 0.45 m near the camera, easing out by ~43 m, feet sunk, prints cut to the ground with lips, no smear with DLSS; live `off trails` / `off cover`

### Confirmed, entry not yet archived (6)

RO-23 | confirmed by owner 2026-11-16 (fix smoke-2: self_lit in exposed units) | [rendering](visual-checks/rendering.md) | Carried-torch handles unnaturally bright at night (fully lit in nits at EV 7, night floor EV 3.5 = ~11x)
RO-18 | confirmed by owner 2026-11-26 ("all good", `ghostfence-far`; cause: released scene slots kept drawing; the 2026-11-11 precombine sighting not seen again) | [rendering](visual-checks/rendering.md) | Grass and foliage floating in the sky, swapping as a batch every ~200 m (2026-11-11)
RO-24 | confirmed by owner 2026-11-26 (no more rocks indoors; outside no regression seen; lamp shadows present, look unchanged; cost unmeasured) | [rendering](visual-checks/rendering.md) | Exterior statics drawn inside interiors (ROADMAP 1.29) + lamp shadows from scene statics
PP-3 | confirmed | [rendering](visual-checks/rendering.md) | F3 perf panel graphs (CW-17b, release, Balmora 22:00): frame-time graph coloured by bound with 8.3/11 ms lines, thread bars, full: pass/stage bars + sparklines (2026-11-16)
PP-5 | confirmed 2026-11-17 (owner play: "very smoothly and very fast", 110 fps; every gate on by default, lamp cache off) | [rendering](visual-checks/rendering.md) | CW gates on by default: play with `--tunables tunables/cw-gates-on.toml`, F3 open, flip each gate in the console; verdict per gate (2026-11-17)
SW-5 | confirmed (owner 2026-11-17: shelter bug gone after the shelter-audit fix); ash not rechecked | [weather-sky](visual-checks/weather-sky.md) | Snow and ash cover: Ghostgate `surface set ash 1`, Skaal Village `surface set snow 1`; flat tops covered, walls/slopes bare, patchy at 0.4, none under roofs or on characters, snow glints; A/B `--off cover`

### Inconclusive (2)

SH-16 | confirmed with follow-up (2026-11-15: GTAO works, barely visible; AO only darkens indirect light, grows with GI) | [shadows](visual-checks/shadows.md) | Shadow reset A1
SH-19 | inconclusive | [shadows](visual-checks/shadows.md) | Shadow reset B2

### Deferred (38)

DL-2 | deferred | [rendering](visual-checks/rendering.md) | Super Resolution at 1440p
SK-2 | deferred | [weather-sky](visual-checks/weather-sky.md) | Night and moon
ST-3 | deferred | [streaming](visual-checks/streaming.md) | Paced model loads arrive in time
ST-4 | confirmed 2026-11-16 (owner: "no popping whatsoever, even when flying fast"; doors fine; opt-in CW-2, perf not yet measured) | [streaming](visual-checks/streaming.md) | Selection gates: no terrain cracks, far-field holes or late cells (`BEVYRROWIND_SELECT_GATE=1`)
SC-2 | deferred | [streaming](visual-checks/streaming.md) | The cutoff fades, never pops
SC-foliage | owner: OK in Balmora (2026-11-11) | [rendering](visual-checks/rendering.md) | Cutout candidates (foliage, fences, grates) drawn from the static table, and no candidate that should fade softly gaining hard edges
SN-2 | deferred | [characters](visual-checks/characters.md) | Guar from its cooked skinned product
SN-3 | deferred | [characters](visual-checks/characters.md) | Dark elf head morphs
CH-1 | deferred | [characters](visual-checks/characters.md) | The M3 lineup
CH-3 | deferred | [characters](visual-checks/characters.md) | Balmora street with NPCs standing in place
CH-4 | deferred | [characters](visual-checks/characters.md) | Census and Excise Office staff
CH-5 | confirmed 2026-11-16 (owner: "everything seems fine, no smear, no issues"; opt-in CW-7, perf not yet measured) | [characters](visual-checks/characters.md) | Skip unchanged skins: poses correct, no DLSS smear on resume (`BEVYRROWIND_SKIN_SKIP_UNCHANGED=1`)
SB-1 | deferred | [character-gear](visual-checks/character-gear.md) | Lineup close-up at elbows and knees, walking
SB-2 | deferred | [character-gear](visual-checks/character-gear.md) | Armored NPC
SB-3 | deferred | [character-gear](visual-checks/character-gear.md) | Beast tails with greaves
SB-5 | deferred | [character-gear](visual-checks/character-gear.md) | Walkers in Balmora
HI-3 | deferred | [character-gear](visual-checks/character-gear.md) | Torch-bearer at night
AP-2 | deferred | [character-gear](visual-checks/character-gear.md) | Flame atronach and ancestor ghost particles
AP-3 | deferred | [character-gear](visual-checks/character-gear.md) | Archers hold bows
PH-10 | deferred | [physics](visual-checks/physics.md) | kinematic hit reactions and tail spring bones
PH-4 | deferred | [physics](visual-checks/physics.md) | Carry, drag and throw
NS-2 | deferred | [weather-sky](visual-checks/weather-sky.md) | Stars fade in at dusk
NS-4 | deferred | [weather-sky](visual-checks/weather-sky.md) | No red streaks at night
WE-9 | fog fix confirmed 2026-11-06; causes 1 (hour keys, re-seen) and 3 open | [weather-sky](visual-checks/weather-sky.md) | Forced fog and rain seem to go away at night: hour keys wrap to the same day (live force undone), fog unlit by the night ambient floor, rain drops unlit at night
MF-1 | confirmed 2026-11-23 (owner: works fine) | [player-ui](visual-checks/player-ui.md) | Menu flow v3: one window at a time, fixed frame, footer, Advanced page
FS-1 | confirmed 2026-11-23 (owner: works fine; per-feature costs not reported yet) | [rendering](visual-checks/rendering.md) | Features panel (Ctrl+F3): live feature switches, flip delta, quick A/B
CB-6 | confirmed 2026-11-25 (owner: "roll is good") | [combat](visual-checks/combat.md) | Spammable roll: mashing chains every ~0.58 s, press during a move rolls at once, tap/hold sprint kept (scene level-sparring, 2026-11-25)
PL-10 | confirmed 2026-11-25 (owner round 2: "slope thing is all good") | [player-ui](visual-checks/player-ui.md) | Slope lean small and only while moving, head level, arms hang forward (scene level-flat-slopes, 2026-11-25)
PL-11 | PASS 2026-11-26 evening | [player-ui](visual-checks/player-ui.md) | Sneak crouches standing still, stays crouched held and after a stop (view "Seyda Neen" --hour 12, ROADMAP 2.1f, 2026-11-26)
ANIM-1 | partial | [anim](visual-checks/anim.md) | loco2 walk/jog picks from the AN5b short list (clip-preview --browse): not answered (tool UI rejected, ANIM-6b; overlay redone AN46e, ask again after ANIM-6b); feet put on strafes (AN1d): yes 2026-11-26; no pelvis dip walk->jog: not judged (no walk input on the keyboard); jog and sprint clips "still wonky"
ANIM-6b | awaiting owner | [anim](visual-checks/anim.md) | clip-preview --browse: three-line overlay, a large SAVED / NOT SAVED line on every verdict key, Tab details (AN46e), then G: takes side by side, N drops one, Y/M on the last two, next group opens (AN10); the old overlay was rejected 2026-11-26 ("terrible", wall of text, no sign a verdict was saved)
ANIM-9 | awaiting owner | [anim](visual-checks/anim.md) | sit1 sit/stand candidates (clip-preview --browse G): sit down / stand up front and left, seated rest + fidget loops per seat family-band, old chair (AN26a); skipped 2026-11-26 (same tool as ANIM-6b), overlay redone (AN46e): ask after ANIM-6b
ANIM-11 | PARTIAL 2026-11-26 evening (bench works; the stool and a chair pushed in at a table fail; docs/reviews/owner-sitting-2026-11-26-evening.md) | [anim](visual-checks/anim.md) | The player sits on a chair: sits down without a snap, rests on the seat, stands up clear, side entry (view Census and Excise Office; AN26c2); owner 2026-11-26: FAIL, E on "Sit" does nothing on any seat (the use reaches the default action, the sit never starts, no log line)
ANIM-12 | planned (after AN34 + AN35) | [anim](visual-checks/anim.md) | Attacks and hit reactions on Morrowind clips: wind-up reads, strike snaps with overshoot, recovery without a pop, short flinch that frees you (scene level-sparring)
ANIM-13 | awaiting owner (2026-12-01) | [anim](visual-checks/anim.md) | Missing moves as key-pose clips: J in level-sparring cycles backstep, guards (1H, 2H, shield), parry, riposte, parried recoil, kick, jumping chop; both views
ANIM-14 | awaiting owner | [anim](visual-checks/anim.md) | bed1 lying loops (clip-preview --browse G on bed1/_kimodo): asleep on the back, calm and restless, 8 takes each (AN30a); the body lies ~8 cm into the floor until the bake lift; after ANIM-9
ANIM-15 | pass (owner 2026-12-02 evening: bed and chair fixed; nitpick BG-182, a foot steps on the chair before the turn) | [anim](visual-checks/anim.md) | Life lab (scene level-life, MQ19): an NPC lies down on a bed and gets up (generated bed pieces), sits on a chair and stands, and stops at a ledge whose jump down shows a red "missing" label; pieces join without a pop
ANIM-16 | awaiting owner (2026-12-02) | [anim](visual-checks/anim.md) | Animation hot reload (dev build, scene level-life): saving the clip list swaps the chair loop and fills the missing ledge move in the open scene, with a "reloaded N clips" line
ANIM-17 | PASS (owner 2026-12-03) | [anim](visual-checks/anim.md) | Automatic key poses (dev build, scene level-life, cameras beds/chairs): a second Elone lies on a green bed and sits on a green chair with clips made from automatic key poses, beside the hand-fitted chain; is she as good?
ANIM-18 | FAIL (owner 2026-12-03: UniMate creatures slide, jump, BG-194) | [anim](visual-checks/anim.md) | Creature lab (dev build, scene level-creature, cameras guar/nixhound/mudcrab): a guar, a nix-hound and a mudcrab each on Morrowind's clips (blue post) and on UniMate clips made for its own skeleton (green post), idle/walk/attack with foot placement; are the green ones believable, feet planted, any better?
ANIM-19 | PASS (owner 2026-12-03, re-check 2: hold loops still, no pop; no walk-in yet, BG-200) | [anim](visual-checks/anim.md) | Everyday actions (dev build, scene level-life-actions, MQ23): 28 NPCs each loop one action (stretch, yawn, wave, talk, warm hands at a fire, lean on a wall or a bar, sit on a bench or a bed edge...); reject / maybe / keep per numbered action
ANIM-21 | PASS raw takes (owner 2026-12-07: 18 keep, 1 maybe, 5 reject of 24; at least two keeps per move), not wired yet | [anim](visual-checks/anim.md) | Turns, walk starts, stops and the 180 walking pivot, raw takes (`clip-preview --browse` on generated/pivots1)
ANIM-22 | PASS (owner 2026-12-08, BG-265: turns end in the idle's pose; a slim microstutter left, "will do for now"); before that PASS (owner 2026-12-08: "it's good"; its jolt into the idle, BG-257, fixed and PASS the same day, f029d276) | [anim](visual-checks/anim.md) | Turns in place `level-turns`: five NPCs turn on their spot with the kept clips, 90, 175, 120, 140 and 70 degrees, both ways (Alt+5 clips on / off)
ANIM-23 | PASS (owner 2026-12-08: "I think it's alright for both. The hips is not very noticeable but I think it works."; seen on the player only) | [anim](visual-checks/anim.md) | Body lab `level-body-lab`: you on a ramp and stairs, the hips stay up instead of sinking to the lower foot (Alt+5), and the body leans into starts, stops and turns (Alt+6); both on by default since
ANIM-4 | OK 2026-11-26 | [anim](visual-checks/anim.md) | NPCs turn chest/neck/head to you within range, let go at the side or unseen, no flip behind (view Census and Excise Office / scene anim-look, wk-balmora + F11)
CB-1r | FAIL 2026-12-01 evening (step-in slides BG-137, close hits miss BG-124) | [combat](visual-checks/combat.md) | Swing feel gate: hits land both ways where the blades meet, no forward slide, reach feels right; Morrowind swings (K retimed / raw), hit feel (N on/off), LMB x3 chains, both views (Tab) (scene level-sparring)
CB-10 | PASS 2026-12-01 | [combat](visual-checks/combat.md) | Heavy armour shrugs off light hits until poise breaks into a stagger; L dummy armour (own / bare / full heavy), U poise on/off, both views (Tab) (scene level-sparring, same sitting as CB-1r)
CB-3c | PASS 2026-12-01 night (re-check after BG-168; backstep clip look BG-171 left) | [combat](visual-checks/combat.md) | Knockdown and get-up: I arms the partner's knockdown blow, the player falls (Morrowind's knockdown clip) and gets up (invulnerable, roll-out); neutral Shift tap backsteps; both views (Tab) (scene level-sparring, same sitting as CB-1r; bake first)
CB-17a | PASS 2026-12-01 night (re-check after BG-168) | [combat](visual-checks/combat.md) | Townspeople to strike: near the drawn sword they flinch when hit, fall to the armed knockdown blow (I) and get up, die after a few hits; sheathed and left alone they stand again; both views (Tab) (scene level-sparring, same sitting as CB-1r)
CB-21 | FAIL 2026-12-02 (no physical push from weapon hits, BG-175) | [combat](visual-checks/combat.md) | Heavy hits make the struck body give physically in the upper body along the blow while its stagger plays, then come back: the chop (third light) and the heavies on the partner and the townspeople, a live slider per tier (0 = today's look) (scene level-sparring, poise pools off)
CB-22 | FAIL (owner 2026-12-03: lights show nothing, BG-195; heavies need tuning, BG-196) | [combat](visual-checks/combat.md) | Every blow pushes the body through Delirium: lights shove the upper body and it comes back, heavies throw the whole body into physics then back to fighting; live slider "Hit push" 0 = the clip alone (scene level-sparring, poise pools off)
CB-23 | PASS (owner 2026-12-03; reactions need tuning, BG-196) | [combat](visual-checks/combat.md) | Bodies land on the real world: a townsperson knocked off a 0.4 m ledge lies on the floor below, one struck into a wall stops at it, both get up where they landed (scene level-sparring, the townspeople)
CB-18 | PASS (Q1-2) 2026-12-01 | [combat](visual-checks/combat.md) | Enemy health bars: the bar over the partner shows each hit's chunk (trail) and fades a few seconds after you stop; V makes it a boss (named bar at the bottom, none over its head); Z the poise meter; both views (Tab) (scene level-sparring, same sitting as CB-1r)
CB-19 | FAIL 2026-12-01 (ebony no roll BG-169, armour no stagger effect BG-170) | [combat](visual-checks/combat.md) | Roll by armour weight: M cycles the player's real full sets (bare / glass / bonemold / ebony / daedric), the roll shortens and recovers slower per class, daedric can't roll; heavier sets shrug off light blows; both views (Tab) (scene level-sparring, same sitting as CB-1r; bake first)
INV1 | failed 2026-12-14 run 1 (layout readable not pretty; body not far enough left, corner camera inside hand; 1,000-item grid a mess: BG-283/284/285) | [player-ui](visual-checks/player-ui.md) | Character screen: body framed left, tabs/grid/detail/footer right, scene level-inventory
INV-4 | confirmed for the drop (owner 2026-12-16: several drops side by side, "yeah nice"); taking back not tried | [player-ui](visual-checks/player-ui.md)
INV-P1 | confirmed (owner 2026-12-16: "pictures are good, angle is good") | [player-ui](visual-checks/player-ui.md)
INV-5 | confirmed for the message (owner 2026-12-16: "yeah nice", BG-311); no ingredient with an effect was eaten yet | [player-ui](visual-checks/player-ui.md)
INV-6b | looked at 2026-12-16, "good work here", nothing said about the body itself | [player-ui](visual-checks/player-ui.md)
INV-W1 | confirmed with follow-up (owner 2026-12-16: "very nice, I love that the camera follows the hover"; full body by default, tight corner fails, own background and studio light: W2) | [player-ui](visual-checks/player-ui.md)
INV-W2 | confirmed with follow-up (owner 2026-12-16: stage and light "yes it's good", tight corner "works perfectly now"; first coloured piece is slow, "okay for now"; wants an idle animation) | [player-ui](visual-checks/player-ui.md)
INV-W3 | confirmed with follow-up (owner 2026-12-16: "it feels in one place, slide is nice and sound is good", scrollbar and see all "good"; a white frame pops during the slide, BG-312; wants a marker on the current slot row; a click on a slot equips its first item, "a tad weird") | [player-ui](visual-checks/player-ui.md)
INV-C2 | confirmed (owner 2026-12-16: "the UI feels good")
INV-C1 | confirmed with follow-up (owner 2026-12-16: the scrollbar should glide into its wide form, fast: W2) | [player-ui](visual-checks/player-ui.md) | Inventory Carry view: 1,000 items clean, readable, quick to cross; scene level-inventory (2026-12-15)
INV-W4 | confirmed (owner 2026-12-16, after the second round: "everything is perfect"; before it: All as the start "yes", right click "works", weapon in the hand "yes", idle "it's good", the default background preferred; a slot the mouse rested on should stay chosen: built; the white flash was worse, bag to character only: real cause fixed, BG-312) | [player-ui](visual-checks/player-ui.md)
INV-W5 | confirmed (owner 2026-12-16, after the second round: "everything is perfect"; before it: drag on "yes", drag off "yes"; a drop beside the body should count too: built) | [player-ui](visual-checks/player-ui.md)
