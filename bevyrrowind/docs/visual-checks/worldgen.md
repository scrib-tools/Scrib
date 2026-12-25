# Visual checks: worldgen

Open visual checks for world generation (WG-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md).
Specs: `superfargoth/docs/specs/worldgen.md`, `../specs/worldgen-adapter.md`.

### RG-3: rock lab, procedural boulders + triplanar rock material (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab`; built 2026-11-22)

Status: owner 2026-11-22: "correct rocks in the same family", but they read like river rocks, "smooth and eroded, big granite boulders": next = sharp/angular families (crease normals, feature-preserving meshing, volcanic classes). Was: awaiting owner. Scene `level-rock-lab` (`levels/rock-lab.ron`, 09:00 clear; cameras `wide` (start), `small`, `big`,
`slope`, `far`, `top`; `--rock-textures a,b` swaps the set). Four columns, one per class (x = -36 block, -12 platy, 12
cobble, 36 chipped), 10 sizes 0.5-12 m on a power law from near (z = 24) to far, plus 2 rocks on the 30 deg slope face
and 2 at its toe per class. Keys: **X** texture (`tx_rock_wg_01` Tamrielic, `tx_ashland_rock_03` and `tx_ac_rock_01`
SaintJ, `tx_bm_rock_01` MVR), **Z** class (all, then one), **R** new seed, **L** LOD tint (green 0, yellow 1, orange 2,
red 3), **M** wireframe, **I** info; console `set rockgen.boulder.<name> <v>` then R (e.g. `resolution 64`,
`lod0_error_voxels 0.1`, `chips 12`). Look for: do the four classes read as natural boulders (no blobs, holes, spikes,
pinched edges), resting on the ground, not floating; is LOD0 (~430 tris) faceted up close (`big`); does the triplanar
texture sit on the rock without visible seams or stretching on vertical faces, and is the texel density right next to
the plate; LOD switches (L, then `far`): dithered, no pops. Log: `rock-lab texture ...: albedo/normal/orm` per texture
(a texture with no cooked companion shows albedo only) and `rock-lab: N rocks generated in S s`. No colliders yet (RG-2).

### RG-8a: hero formations + proportion spread in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera forms`; built 2026-11-23)

Status: owner 2026-11-23 "good" (first look; tuning per formation open).
Scene: row at z = -135 beyond the plateau, x = -84..84 (since RG-9g -105..105, tor added): hoodoo 14 m, pinnacle 30 m, sea_stack 24 m, volcanic_neck 36 m,
arch 30 m span; cameras `forms`, `forms_low`, `arch`; R new seeds, Z steps through classes then formations.
Look for: each reads as its analogue (Bryce hoodoo, aiguille, Old Harry, Devils Tower, Delicate Arch), standing on its
foot, no holes or spikes; boulder columns now mix long, stubby and flat rocks (`set rockgen.boulder.aspect_spread 0` = old).
Known: arch rib faceted; pinnacle tip and neck joints soft at `resolution_max` 128 (192 sharpens).

### RG-9g: tor formation in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera tor`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with RG-9b-9f in the same launch).
Scene: formation row at z = -135, now 6 formations at x = -105..105 (arch at 63, tor at 105); camera `tor` (also in
`forms`); hour 9, clear. Keys R seed, Z steps through classes then formations, I info.
Tor = 4 rounded granite corestones, 10 m tall, stacked on flat joints, each shifted and turned on the one below
(`Tor` preset, Guess). Reachable: the lab places one rock per `FORMATIONS` entry (`rock_lab.rs` placements), and
`formations::tests::tor_blocks_overlap_the_one_below_and_close` finds `tor` in `FORMATIONS`.
1. Does it read as a tor: a stack of rounded blocks, not one smooth lump? (yes/no)
2. Does each block rest on the one below (none floating, none sunk through)? (yes/no)
3. No holes, slits or spikes at the joints between blocks? (yes/no)

### RG-9f: spatter rock class in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera spatter`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with RG-9b-9e in the same launch).
Scene: since RG-9f 21 class columns (eroded x -220..-154, sharp -132..-44, typology -22..132, tafoni 154, bedded 176,
entablature 198, spatter 220; floor 480 m); camera `spatter`; hour 9, clear. Keys Z class, R seed, I info.
Spatter = 5 flattened lava clots welded into one lump (`blobs`, `blob_flatten`, `blob_size_spread`; Guess). Compare with
`scoria` (camera `sharp`). Reachable: the lab places one column per built-in class (`rock_lab.rs` `classes()`), and
`classes_tests::builtin_rows_reproduce_the_recorded_hashes` asserts `spatter` is a built-in row.
1. Do the spatter rocks read as a lump of several welded, flattened clots? (yes/no)
2. Do they sit as one rock (no floating or separate pieces)? (yes/no)
3. No holes, slits or spikes where two clots meet? (yes/no)

### RG-9e: entablature rock class in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera entablature`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with RG-9b/RG-9c/RG-9d in the same launch).
Scene: since RG-9e 20 class columns (eroded x -209..-143, sharp -121..-33, typology -11..143, tafoni 165, bedded 187,
entablature 209); camera `entablature` (also `bedded`, `tafoni`, `typology`); hour 9, clear. Keys Z class, R seed, I info.
Entablature = 3 fans of 6 thin columns each, every fan's columns leaning 25 deg out toward its own side (`column_fans`,
`column_fan_tilt_deg`, `column_fan_size`; Guess). Compare with `columnar` (camera `sharp`): one upright cluster.
1. Do the entablature rocks show groups of thin columns running in different directions (fans)? (yes/no)
2. Do they read as one fractured basalt mass, not separate column bundles stuck together? (yes/no)
3. No holes, slits or spikes where two fans meet? (yes/no)

### RG-9d: bedded rock class in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera bedded`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with RG-9b/RG-9c in the same launch).
Scene: since RG-9d 19 class columns (eroded x -198..-132, sharp -110..-22, typology 0..154, tafoni 176, bedded 198; floor
440 m); camera `bedded` (also `tafoni`, `typology`); hour 9, clear. Keys Z class, R seed, I info. Bedded = a slab-look block split
into 4 beds of random hardness, soft beds recessed by up to 0.06 of the size (`beds`, `bed_recess`; Guess).
1. Do the bedded rocks show horizontal layers, harder beds standing out as ledges over recessed softer ones? (yes/no)
2. Do they read as layered sedimentary rock (sandstone/siltstone outcrop), not stacked separate slabs? (yes/no)
3. No holes, slits or spikes along the bed lines? (yes/no)

### RG-9c: tafoni rock class in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera tafoni`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with RG-9b in the same launch).
Scene: since RG-9c 18 class columns (eroded x -187..-121, sharp -99..-11, typology 11..165, tafoni 187); camera
`tafoni` (also `typology`); hour 9, clear. Keys Z class, R seed, I info. Tafoni = soft_block with cavities of many sizes
weighted to the sides and under overhangs (`pit_side_bias` 0.9, `pit_size_spread` 0.25, pits 0.12 x 0.5; Guess).
1. Do the tafoni rocks show cavities mostly on their sides and undersides, few on top? (yes/no)
2. Do they read as honeycomb/cavernous weathered soft rock rather than scoria? (yes/no)
3. No holes through the rock or spikes at the cavity rims? (yes/no)

### RG-9b: eight typology rock classes in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera typology`; built 2026-11-27 on `wt/ecosystems`)

Status: awaiting owner (needs `wt/ecosystems` merged; batch with WG-E3).
Scene: 17 class columns 22 m apart (since RG-9c 18: eroded x -187..-121, sharp -99..-11, typology 11..165 in the order frost_block, bomb,
column_segment, beach_column, soft_block, ventifact, river_cobble, crust_plate); cameras `typology`, `typology_near`
(also `eroded`, `sharp`, re-aimed); hour 9, clear. Keys Z class, R seed, X texture, I info. Numbers are Guess
(`sf_rockgen/src/classes.toml`). Known: ventifact facets are not biased to one side; HUD class list still names the first 9.
1. Does each new class read as its analogue (frost-shattered block, volcanic bomb, basalt column piece, surf-worn column,
   soft tuff block, wind-cut stone, flat river cobble, lava crust plate)? (yes/no, name the ones that do not)
2. Is any new class too close to its parent to be worth keeping (bomb/river_cobble vs cobble, soft_block/ventifact vs block)?
3. Do all rocks sit on the ground and the widened slope, with no holes or spikes?

### RG-4: sharp rock families in the rock lab (`bash bevyrrowind/tools/owner_launch.sh scene level-rock-lab --camera sharp`; built 2026-11-22)

Status: owner 2026-11-22: "they look amazing, excited to see more types"; edge snap **off** (`Q`, RG-3 bevels, rounded
edges) "much better" than snapped hard edges -> flip `rockgen.boulder.edge_snap` default to false (queued slice);
crease normals (`N`, `rockgen.boulder.crease_deg` 35) no verdict. Columnar skipped (budget bug) -> fixed 2026-11-22 (RG-4b): owner re-look 2026-11-22 "they're fine" (columnar (floor and chips now
rounded once across the columns, LOD0 ~1.4 k triangles instead of the raw net)); snap default now off. Owner asks for parallax on rocks/terrain (queued question).
Scene: one column per class 22 m apart (since RG-9c 18 columns: eroded x -187..-121, sharp -99..-11, typology 11..165, tafoni 187),
cameras `sharp`, `sharp_near`, `eroded`. Keys N crease, Q edge snap, Z class, R seed, X texture, I info.
Look for: flat fracture faces and crisp-reading edges on the sharp classes, scoria pits + darker tint, no holes or
spikes, eroded family unchanged. Known: 1-9 % wrong-way LOD0 triangles on sharp classes with snap on only (0 with snap off).

### WG-S2: 10x Vvardenfell erosion look test (images; `target/release/scrib-worldgen.exe run bevyrrowind/worldgen/vvardenfell-s2.toml`)

Status: partial (owner 2026-11-18): A1 and A2 show many parallel straight lines ("feels like a motherboard": D8 single-flow channels on smooth upscaled slopes); hillshades are hard to judge, owner asked for a 3D scene → WG-S2b routing fix + WG-V viewer. Open `target/worldgen/s2/sheet-*.png` (overview, red-mountain, ashlands,
bitter-coast, west-gash; 12 × 12 km crops, 20 m grid, light 315°/45°, true vertical scale). Arms left to right:
**A0** vanilla ×10 no erosion · **A1** stream power, uniform rock · **A2** per-region rock + Red Mountain as a
concave stratovolcano to ~3.3 km · **A3** A2 + talus/scree. Numbers and crop centres: `target/worldgen/s2/README.md`.
Look for: does any arm read as real land (branching valleys, sharp ridges, a real volcano) rather than blobs? Rate by
elimination (reject / maybe / keep). Is A2's Red Mountain shape right? Does per-region rock (A1 vs A2) or talus
(A2 vs A3) matter? Too little erosion overall? Known: only the macro stage (20 m); no mid-scale hydraulic detail
(WG-3) or runtime detail yet, so close-up texture is missing by design.

### WG-V: 3D terrain viewer (`owner_launch.sh worldgen-view <arm dirs>`; built 2026-11-18, `mw_viewers_bevy::worldgen_view`)

Status: viewer works (owner 2026-11-18, 144 fps); terrain verdict: A2/A3 rejected: "mountain pulled upward (vertices)", many evenly spaced grooves "like a bad definition problem", scale hard to read; "this ain't it at all, rethink entirely". Screenshot: owner ShareX bevyrrowind_c7Yd8shYSQ.jpg. Keys: WASD + mouse, Space/Q up-down,
Shift ×5, wheel = fly speed, **G walk** (1.7 m eye), **1-9 switch arm, same camera**, `[` `]` sun azimuth, `,` `.` sun
elevation, H HUD, F10 quit. Starts 15 km south of the peak at 500 m. Look for: the WG-S2 questions in 3D (real land or
blobs, the volcano's shape, parallel channels); also whether the viewer itself is good enough to judge terrain on
(shadows, fog, LOD pop at 6 / 24 km, no cracks). FPS is vsync-capped; fly mode keeps the camera above the ground, so
switching to a higher arm lifts it.
- Owner 2026-11-18 (viewer with real Etna/Teide/Iceland vs S2b B3, `--plain-terrain`; contour shader path bug: invisible
  terrain, fix running): real terrain has **less mid-detail** than ours; Morrowind-derived B3 is "more rugged (more gullies,
  valleys) for the same scale". → less dissection (wider valley spacing, higher channel threshold, finite time), volcanic
  regions shaped by lava-flow landforms, and real-DEM statistics as tuning targets (WG-M).
- Owner 2026-11-18 (contours fixed; real places + filter pairs + S4 C2/C3): Iceland/Hekla "definitely not"; Etna and
  Teide feel **VAST** (wide views, long slope from the sea); Vvardenfell = flat lowlands with the volcano surging out
  of them, **more vertical/dramatic than real life** (Etna the better ref for the pop); Teide's barrancos/fractures =
  foyadas. Erosion filter: etna 5 "looks amazing", 7 > 6. C2 parametric volcano "great great start": less
  cone-symmetric, gullies too simple/radial, higher, steeper, sub-peaks. Decisions: gentle apron coast → base,
  **summit ~5.5 km**.
- Owner 2026-11-18 (WG-VO V1-V4 vs C2, Etna, Teide): "very promising". Gripes, fine for now: the cones feel like
  "different cones merged together" (artificial); the littoral is very smooth and undeveloped; relief stops being
  interesting down the volcano's slopes. Next: original settlements in place + trees, for a screenshot.

### WG-G: generated island in the game renderer (G1 2026-11-18, G2 2026-11-19)

Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/vo/V3"` (camera
11 km south of the summit, 400 m up). Look for: gullies and ridges down to ~1-2 m when walking; console
`worldgen.filter false/true` shows what the filter adds; hitches while flying vs the `--off gputerrain` arm; clouds
(base ~3.1 km) with the 5.5 km summit through them. Placeholders: flat height/slope colours, no shore foam.
- Owner 2026-11-19 (G1, CPU tiles): runs, fps good, a lot of hitches, erosion not visible. → G2 awaiting owner.

### WG-X: Vvardenfell 10x, same map (2026-11-19, spec `worldgen-adapter.md` "Same map at 10x")

Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/x10v/<arm>"` (arms s55,
s45, s55c; bare base `target/worldgen/x10`). Look for: Red Mountain's height and prominence, the apron (gentle rise from
the lowlands), Morrowind's crater and foyadas still recognisable on top; north side is steep by geometry (coast 10 km).
- Owner 2026-11-19 (bare x10 base, no volcano, no content): "I think it works"; wants the volcano higher with a gentle slope → X1 arms.
- Owner 2026-11-19 (s55): "very nice like that"; s55 is the same-map base. Later: the blobbiness inherited from Morrowind's coarse heightmap (not now).
- Owner 2026-11-19 (x10s Balmora, all of WG-X1-X5, 200k flora): "alright"; textures super repeated, world extremely empty → more
  flora/rocks (`--set scatter.budget=N`, full density 7.2 M), anti-tiling + VCLR tint later. Log: 66-108 fps over 10 s
  windows once loaded, first ~25 s near 8 fps; 890 pending pipelines at the 14.7 s reveal cap (alpha-blend PBR pipelines
  up to 5 s each in the driver), 23,028 shown entities, 707 StandardMaterials, 2.07 GB of textures.
- Owner 2026-11-19 (x10s, flora 1M then full 7.2 M, end of session): 26 fps; still empty; no proper forest (trees not
  snug together), rocks all one size, "sprayed some assets over the terrain like little bits on a donut"; relief still
  smooth and blobby (next big thing); some settlements misplaced (Balmora must sit on both banks of its river).
  Next: study the Chlorophyll engine for vegetation at scale.

### WG-X7a: Terrain ground texture anti-tiling (Mikkelsen 2022 hex-tiling, 2026-11-20)

Status: **confirmed (owner 2026-11-20)**: "world of difference", all live toggles (`terrain.hex_tiling`, `.rot_strength`, `.contrast`, `.scale`) work. Kept on by default.
Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/x10s" --hour 12` (also applies to classic Seyda Neen / Balmora).
Live A/B in console (`~`): `set terrain.hex_tiling off` vs `set terrain.hex_tiling on`; also live: `set terrain.hex_tiling.rot_strength 0` (offset-only vs full rotation `1`), `set terrain.hex_tiling.contrast 7`, `set terrain.hex_tiling.scale 1`.
Look for: repeating tile grid gone across large 10x single-layer expanses (hillsides around Balmora, Ashlands, Red Mountain apron); lighting on bumpy rock/dirt normals stays consistent (no inverted or wobbling highlights from rotated tiles); no seams at hex borders or when crossing 1024 m floating-origin shifts; height-blended layer transitions stay crisp. Check cobblestone/paved roads in Balmora under `rot_strength 1` vs `0`.

### WG-SHARP: Sharp landforms + cliff rock shading + Option A (WG-X7b/c + Phase 3a/3b, 2026-11-20)

Launch on `target/worldgen/x10cs` (dramatic) or `target/worldgen/x10c-sharp` (sharp) and compare vs `target/worldgen/x10s` (smooth base).
- Owner 2026-11-20 (v1 `x10cs` / `x10c-sharp`): "both look nice", spotted seams between terrain tiles / near range → fixed clipmap edge fades (`layer_edge_fade`, morph-blended `terrain_curvature`, `terrain_normal`/`macro_albedo` border cross-fades) and added Option A (per-region geology, routed volcanic lava lobes, `VCLR` macro tint `layers.tint`).
- Owner 2026-11-22: prefers the vibe of the 10x + apron base (`x10s`) from before the cliff change; sharp passes read spiky, not varied; cliffs not real cliffs; terrain not walkable. New bug: **terrain visibly changes shape as the camera gets close** (also in earlier tests). Audit 2026-11-22: `x10c-sharp`/`x10cs` have 49/56 % of land ≥ 35° (Etna 1.8 %, Teide 6.2 %), largest walkable (≤ 46°) region 14/5 % of land vs 60 % on `x10s`; square-grid seam bug in `cliffs.rs` scarp dip. Next: rework (placed landforms, geology-driven runtime detail), LOD-change diagnosis.
Live console (`~`) A/B toggles:
- Shader cliff rock & crevices (`WG-X7b`): `set terrain.cliff.enabled off` / `on`, `set terrain.cliff.slope_start_deg 28`, `set terrain.cliff.slope_full_deg 45`, `set terrain.cliff.crevice_strength 0.45`.
- Runtime sharp strata/Voronoi/ridges (Phase 3a): default now `worldgen.sharp 0` (off, owner 2026-11-22); `set worldgen.sharp 1` (full profile) / `2` (aggressive) to compare; `set worldgen.filter false` / `true`.
Look for:
- **Clipmap / range seams gone:** fly 300–1200 m above terrain and sweep across the ~900–1000 m near-splat ring and clipmap level borders — no hard square lines in normals, shading, crevices, or near-to-far albedo transition.
- **Per-region geology:** Bitter Coast stays low/marshy (quiet scarps), Ascadian Isles has gentle terraced rolling hills, Grazelands reads as flat-topped stepped mesas, West Gash has towering canyon escarpments, Azura's Coast / Sheogorad have sheer rocky sea-cliff headlands.
- **Volcanic lava lobes:** Molag Amur / Ashlands / Red Mountain slopes show downhill-routed dark rocky lava ribbons with raised lateral levees and steep aa fronts.
- **Morrowind `VCLR` macro tint (`WG-X7c`):** subtle regional soil/road/shadow colour variation carried onto both far macro and near ground splats.
- Settlements still sit cleanly on their stamps without floating/burying; no CDLOD culling holes or wet/dry sea glitches.

### LF-2b: eroded fault scarps, taller and fewer, no dents on faces (2026-11-22, lf-2b, spec `landforms.md` As built LF-2b)

Status: owner 2026-11-22, spots 1-3: Ashlands 143 m reads as a natural rise ("alright"); Ashlands 135 m and Molag Amur 100 m "nice and very vertical" (not quite vertical) but very smooth, wants hard edges (cliff bands RG-5/6, lip restore LF-5, assets); Grazelands 33 m: smooth from a distance, close up the face gets a jagged sawtooth (grass teeth along the top and bottom of the rock face; owner screenshots ShareX bevyrrowind_9WHYE0MHrB.jpg far, bevyrrowind_qjvL1Kl8CS.jpg near): bug diagnosed 2026-11-22 (ledger worldgen): full-strength runtime gullies on a face whose base slope (max 38 deg) never reaches the 40 deg steep fade, and the slope-driven cliff rock outlines the gully walls; fix slices queued (material mask from base slope, gully cap on low scarps). Launch `owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/lf2b-scarps" --hour 12`
(A/B: `lf2-scarps` = the LF-2 blades; `x10s` = the base). 32 faults (LF-2: 80), throw 85-143 m in the Ashlands, 85-100 m
West Gash / Molag Amur, 25-33 m Grazelands. Faces cut into triangular facets by ravines (chutes) every 50-300 m, a debris
cone below each ravine mouth, face 60-75 deg by rock, height varying along the face, long tapered ends; this world's
`filter.toml` turns the gully dents off on slopes over 40-50 deg. Places (`--camera` eye, target; engine X, Z):
- Ashlands, 143 m block (capped sediment over tuff): `--camera "179,+40,-1003,-209,+86,-687"`.
- Ashlands, 135 m (tuff over tephra): `--camera "-34,+40,-8980,-105,+81,-8485"`.
- Molag Amur, 100 m basalt face: `--camera "5867,+40,4102,5580,+60,3692"`; West Gash 91 m: `--camera "-6393,+40,-6884,-6893,+55,-6898"`.
- Grazelands, low 33 m scarp (should read gentle): `--camera "9957,+40,-17485,10417,+20,-17681"`.
Look for: does a scarp read as an eroded range front (facets and ravines, fans spreading on the plain) rather than a
wall or a blade; does the height vary along it; are the rock faces smooth of gully dents (gentler ground beside them
still gullied); can you walk up a ravine/fan. Known: rocks still follow fault footprints in lines (diagnosed, not
fixed: flora slope classes); guide spacing 18 m softens the facet edges (runtime lip restore is LF-5).

### LF-2: placed fault scarps on the x10s base (2026-11-22, lf-2, spec `landforms.md` As built LF-2)

Status: owner 2026-11-22: "thin blades of very vertical (and dented) terrain, long and not very high"; rocks "placed badly" along lines elsewhere. Read as walls, not cliff landforms → LF-2b. Was: awaiting owner. Launch `owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/lf2-scarps" --hour 12`
(A/B: same with `target/worldgen/x10s`). 80 scarps on harder-rock outlines, the rest of the land as `x10s` (97.7 % untouched).
Each: flat top tilting gently back (6 deg) from a lip, steep face, a 33 deg scree apron, then the untouched plain; throw 20-47 m.
Places (`--camera` eye, target; engine X, Z = guide x, -y):
- Grazelands, 47 m scarp in two en-echelon segments: `--camera "11382,+60,-11025,11077,+5,-10853"`; relay ramp at (11341, -10416).
- Azura's Coast, relay ramp between two offset 47 m faces: `--camera "16627,+60,-10859,16452,+5,-11160"` (walk up it from the low side).
- Ashlands, 43 m single face (tuff over tephra), tapered tips: `--camera "-1209,+60,-6684,-968,+5,-6430"`; Molag Amur 39 m: `--camera "13325,+60,6298,13672,+5,6252"`.
- Ashlands, a repair ramp (279 m graded corridor N-S, 28 deg, cut/fill <= 25 m): `--camera "-998,+60,-10580,-1298,+5,-10580"`.
Look for: does a scarp read as a cliff band on calm ground (step, lip, apron) or as a bump; are tips and relays walkable;
no new spikes or seams, settlements and coast unchanged. Known: at guide spacing faces show at 40-50 deg (sharp lips need
the runtime lip restore, LF-5); the base's own steepness (33 % of land >= 35 deg) is untouched by design (LF-calm).

### WG-LOD: terrain shading no longer changes at mesh LOD switches (2026-11-22, wg-lodfix)

Status: **confirmed (owner 2026-11-22)**: detailed pass on x10s with the 6-point checklist: "everything looks great". Kept on by default. Launch `owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/x10s" --hour 12`
(Balmora ring, noon sun). Normals, crevice darkening and cliff rock now come from the finest height level resident
around the camera (`shade_levels`), not the mesh LOD. Look for: fly, then walk, toward hillsides and cliffs from ~2 km
down to 20 m: rock patches, crevice darkening and slope lighting should no longer "grow in" or snap at fixed distances
(48, 96, 192, 384, 768 m); detail still sharpens gradually with approach (mip-like), and the silhouette still morphs.
No seams at clipmap borders, no shimmer far away. A/B live: `set terrain.shade.decoupled off` (the old coupling) / `on`;
`set terrain.shade.blend_texels 16|96` (cross-fade width); `set terrain.cliff.curvature_scale_m 1|4` (crevice scale);
`set terrain.cdlod.morph_start 0.78` (longer morph; cracks possible on slopes, watch for sparkle seams). Known: rock
cover still thins with distance (coarse levels smooth slopes); classic Morrowind terrain uses the same shaders.

### TN-1: Balmora 2.0, medina street wall of Hlaalu buildings on the 10x terrain (2026-11-24, st-m2, scrib-worldgen `settlements.md` Milestone 2)

Status: **awaiting owner** (exploratory first look: no grading, no paving, no bridge yet).
Launch: `owner_launch.sh view "world:D:/Gamedev/Bevyrrowind/target/worldgen/x10s-b2" --hour 12 --camera -2450,+90,1850,-2690,+5,1650`
(`x10s` minus old Balmora; town mod `x10s-b2/mods/balmora2-medina`: 267 Hlaalu buildings, 1403 Hlaalu wall pieces,
13 gate arches, planned by Magna Urbis `medina` on relief scaled 0.25, each piece seated on the real ground at its
vanilla height). Log line: `worldgen town: worldgen.town.medina: 1683 placements, 0 unresolved bases`.
Look for: do houses + walls read as a medina street wall in Balmora's style; houses standing on the ground (not
floating, not buried); doors facing streets; walls closing frontages; arches at lane mouths. Known and expected:
streets are bare generated ground (no paving or grading), the trench walls have no lots (too steep), no bridge
over the Odai, no doors open, streets were planned on flattened relief so some climb steeply.

### TN-3: Balmora 2.0 on the low-shore terrain, Hlaalu-sized plan, streets and garden trees (2026-11-24, world10x)

Status: **works** (owner 2026-11-24 evening: "works"; many tweaks to come).
Launch: `owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w" --hour 12 --camera -2480,+70,2120,-2866,+8,2040`
(`x10hs`: world-wide height curve HC-1, plain 6-8 m over the Odai; town = Magna Urbis medina streets + `hlaalu` culture pack
(kit house sizes, minFrontage 8.4 m), fit `match` (one kit house per MU building, set back up to 6 m, back sunk up to 2 m,
towers last): 734 of 813 plot lots, 801 buildings; MU streets as ribbons (flagstone main, cobble streets, dirt lanes);
temporary garden scaffold: 182 trees, 1117 shrubs on empty plots and slivers (MU garden lots left open as fields).
Log lines: `worldgen roads: guide ...`, `worldgen roads: worldgen/roads/balmora2-medina.json 496 segments`, `worldgen town:`.
Look for: buildings reaching the river front on both banks; houses packed along streets, doors to the street; backs sunk on
slopes (no floating foundations); street ribbons on the ground, not through houses; trees only in empty lots.
Known: regional roads don't join the town (S-2d diagnosis), bridges are gaps (no decks), no corner-lot side doors, squares unpaved.

### TN-4: the regional road meets Balmora 2.0's streets (2026-11-26, worldgen-5, S-2c2)

Status: **PASS** (owner 2026-11-26, all questions together: "yeah it seems alright"; the 4 m road meeting a ~2 m lane is
accepted for now). Both proof lines seen (guide 178 segments, `balmora2-medina.json` 443 segments). The log's one
`ERROR sf_terrain_bevy::gpu_fill: ... Shader import not yet available.` at startup is harmless (an import still loading,
`pipelines ready` 0.28 s later; ROADMAP 1.33).
Launch: `owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w" --hour 12 --camera -2915,+35,2486,-2906,+2,2427`
(the south-west road, 60 m before its join; the two other joins: east road from the south at engine x,z -2501,2422, from the
north at -2355,1897. Regional roads are routed to the town centre, then cut where they first come within 8 m of a town
street and snapped onto it; the town is the chain layout of 2026-11-26: 2335 placements, 443 streets.)
Log lines: `worldgen roads: guide ... 178 segments`, `worldgen roads: worldgen/roads/balmora2-medina.json 443 segments`,
`worldgen town:` (0 unresolved bases).
Look for: the road ribbon runs up to a town street and stops on it (no gap of bare ground); from the join inwards one
ribbon only (no second ribbon on top of or beside the street); the same at the two other joins.
Known: the 4 m dirt road meets a 1.7-2.5 m dirt lane (width step at the join); bridges are gaps; A/B = the old files in
`x10hs-b2w-pre-s2c/` (`roads.json` + `mods/`).

### TN-2: Balmora 2.0 with rivers, lakes and regional roads (2026-11-24, world10x, Magna Urbis water + roads)

Status: **rivers parked for a refactor** (round 3, 2026-11-24, owner: speed good after G-W7, but the river is a ribbon
hovering over the ground, very flat (no visible normals, no particles); later: carve a bed for the mesh, flow reacting to
objects and walking characters). Town: owner reviews Magna Urbis's own plan first (no fit work until then). Round 2: flowmaps
pure white (speed foam), town half empty. Round 1: town bad/unfinished, rivers hover, lakes short of the shore.
Launch: `owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10s-b2w" --hour 12 --camera -2450,+90,1850,-2690,+5,1650`
(`x10s-b2` + Magna Urbis water chain, mode none: 186 lakes, 95 rivers 9-17 m wide; 142 regional road segments; town
`mods/balmora2-medina`: Balmora + Suran Hlaalu kit only, 235 houses fitted to whole lots, 33 `ex_hlaalu_bal_01/02` towers at
wall corners, 2478 Hlaalu wall pieces, 15 gates). Log lines: `worldgen water: 186 lakes, 95 rivers` (+ river speeds),
`worldgen roads: 142 segments`, `worldgen town:`, flora summary `towns (... excluded)`.
Look for: rivers in their beds (round 1: 27 m median hover, now 0.6 m), lake edges under the shore (41 % -> 2.8 % of
outline points short), rivers moving with the flow (flow-advected normals, speed from slope, foam above 1.5 m/s), no rocks
or logs in the town, no Imperial towers, Balmora towers at corners. Known: roads stop at the town edge, bridges are gaps,
no deck on the Odai crossing, lake/river optics borrow the coastal look, terrain detail may poke through narrow beds.
Note 2026-11-26: rounds 1-3 were seen on `x10s-b2w` (launch line above); the chain's current folder is `x10hs-b2w` (HC-1 low shores), where round 4 launches after WG-W1g (`worldgen-hydrology.md` "Verification").

### WG-E2: scatter v2 forest structure on x10s (built 2026-11-27 on `wt/ecosystems`, rows E2i-E2q; spec `worldgen-scatter.md`)
Status: **partial, owner 2026-11-27 (exe main 5b29ccaa, Bitter Coast cell)**: 1 yes, 2 yes (roads; the arm has 0 sites, so town clearings unseen), 3 unsure, 4 hard to tell, 5 not seen (no Grazelands visit). Owner notes: many mushrooms float in the air (trunk fungi placed as ground flora, not on trunks): fix for later (not for the running loops); no groundcover or grass in the generated world (not wired); some trees without foliage (owner: likely the assets). Re-check 3-5 later, Grazelands camera for 5.
Arm: `C:/cargo-target/scrib/worldgen/x10hs-b2w-e2` (a copy of `x10hs-b2w`: roads, water, Balmora 2.0; plus its
`climate/`, `scrib-worldgen climate`, blake3 e8fdcb31). First load writes `scatter/` in the arm (~5 min, 1.5 GB; headless 316 s), later loads read it (~6 s).
Launch: `owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w-e2" --hour 12 --camera -6600,+290,760,-6437,+226,585`
(Bitter Coast forest cell). Other places (`--camera`): Ascadian Isles forest `3900,+660,3900,4097,+568,4097`; road through
forest `-4300,+1000,-8650,-4184,+857,-8765`; Balmora town edge `-2480,+70,2120,-2866,+8,2040` (TN-3's); Grazelands `9700,+130,-19100,9949,+66,-19312`.
Launch flags: `--set scatter.budget=N`, `--set scatter.canopy_stems_per_ha_max=N`. Log: `worldgen flora:` summary + full-radius line.
Known: the climate makes most of Bitter Coast (76 %) and Ascadian Isles (84 %) shrubland and Grazelands 77 % desert
(WG-E1 data, not the scatter); forest per class is under target where flagged (`worldgen flora: calibration:` lines).
1. In the Bitter Coast and Ascadian Isles, do trees stand in stands with crowns snug together, not overlapping?
2. Are there clearings at roads and towns, with a fringe of smaller trees and shrubs at their edge?
3. Are big trees in the stand cores and smaller ones at edges and in gaps?
4. Is there understorey in gaps and at edges, thinner under closed canopy?
5. Does Grazelands read as open land with scattered trees, not a thin spray?

### WG-E3: scatter v2 rocks on x10s (built 2026-11-27 on `wt/ecosystems`, rows E3a-E3m + RG-P1..P6 + RG-9a-g, RG-9k; specs `worldgen-scatter.md` Rocks, `rockgen.md` "(e)", "(f)")
Status: **awaiting owner; first look 2026-11-27 (exe main 5b29ccaa, West Gash camera, before RG-9k): "doesn't look good at all, very sparse", placement questions deferred; density fix for later (owner: not for the running loops)** (launch after `wt/ecosystems` merges to main and `bevyrrowind bake` has written the rockgen
libraries; log `worldgen rocks library: 21 classes baked`). RG-9k changed the scatter inputs, so the arm's first load
reruns the passes and rewrites `scatter/` (~5-9 min, once). Arm: the WG-E2 folder `x10hs-b2w-e2` (its `scatter/` product
serves both checks). It has no `geology/` product: no placed fault scarps, talus only from faces >= 50 deg, each region's
largest unit share (West Gash capped sediment, Red Mountain basalt flow); its climate product sets each rock's weathering
regime (frost, arid, semi-arid, temperate, wet: RG-9k). Pack rock models and library rocks mix at the default
`scatter.rock.pack_model_share` 0.5. Library rocks are solid (RG-P5b: their convex hull; walk into one to feel it, not a question).
Reachable (`mw_worldgen` `tests_rocks_x10.rs` `rock_placements_on_x10s`, release, `SCRIB_X10S` = this arm,
`SCRIB_X10S_GEOLOGY=none`): 10,509 library rocks, 0 dropped, 18 of 21 classes; chipped, soft_block and tafoni have no
placement here (tuff is no region's largest unit without geology: they are the rock lab's RG-9b/c checks).
Launch: `owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w-e2" --hour 12 --camera -2950,+20,-1300,-2700,+5,-1050`
(West Gash: foot of a steep face, its talus). Other places (`--camera`): densest library-rock km2 (slab, 28 rocks)
`12350,+25,-10650,12500,+3,-10500`; Red Mountain basalt face `1680,+20,-5600,1760,+5,-5900`; Grazelands open ground
`13000,+15,-18500,13149,+2,-18635`; West Gash road beside steep ground `-2281,+6,-4693,-2044,+2,-4128`. Each class's
densest km2 (question 4): bedded `-6650,+25,-10650,-6500,+3,-10500`; entablature `-21650,+25,-28650,-21500,+3,-28500`;
ventifact (arid) `12350,+25,-12650,12500,+3,-12500`; columnar `21350,+25,2350,21500,+3,2500`; beach_column
`17350,+25,-9650,17500,+3,-9500`; river_cobble `2350,+25,4350,2500,+3,4500`; frost_block (25 on the map)
`5350,+25,-12650,5500,+3,-12500`. A km2 holds 3-14 of its class: look around, not only at the centre.
Not in this check: comparing pack models against generated rocks (share and `--off rocklibrary` are restart-only; a live
toggle comes first if question 5 is no); moss, lichen and cover colours (RG-9h, RG-9i: after this check).
1. Do rocks show a clear spread of sizes, many small and few big, not one size?
2. Below steep faces and around big blocks, does debris gather close and thin away (a fan), rather than a spray?
3. Do rocks sit in the ground (partly buried, tilted with the slope), with none on the road or in water?
4. At the class cameras, do the rocks of each place read as their own kind of stone (layered beds, column clusters,
   wind-cut stones), not one shape everywhere?
5. Do the source game's rock models and the generated rocks sit together without one kind looking out of place?

### WG-G1: a world from one recipe, on foot (built 2026-12-22; specs `worldgen.md` WG-G1, `worldgen-scatter.md` "As built")
Status: **awaiting owner.** Rocks need `bevyrrowind bake`'s rock libraries, the viewer the Morrowind install.
Bake (since 2026-12-25 the whole world, water to fields; about 2 minutes): in `scrib-worldgen`, branch `claude/lane-world`: `bash tools/bake-world.sh skerry_sound`
Launch: `bash bevyrrowind/tools/owner_launch.sh scene world-walk` (10:00, clear, on foot; Insert: density, one switch per layer; F11 flies).
The others, baked the same way by their folder's name: scene `world-walk-dry` (`redstep_tableland`), `world-walk-volcano` (`ashmother_isle`).
Stand-ins: a plant without a row in `scatter_models.toml` (`look` in the species file). Log: `worldgen scatter: seed ..., start ...`, no shader errors.
Reachable: `world_walk.rs` `a_baked_folder_streams_its_scatter_and_starts_on_the_ground`, `tests_world_scatter.rs` (start, walkable patch, counts).
1. Do the trees stand together as woods with edges and clearings, not spread evenly?
2. Do rocks lie where they belong (more under cliffs), in clearly different sizes?
3. Is everything on the ground: nothing floating, buried or in the water?
4. Would you walk on to see what is behind the next ridge?
2026-12-25: baked again (34 s), opened and walked by script (`sitting.py world`); every plant of Skerry Sound is a model of the game now.
Since 2026-12-24 (bake Skerry Sound again first): rock groups in clear sizes, rounded kinds at the shore, big rocks on far slopes, one leading
tree per habitat, the game's own models where `scatter_models.toml` names them. Log: `the budget keeps rocks .. of .. (.. near)`.
5. Do rocks read as groups, a big one with smaller ones at its foot?
6. Do the lone big rocks on far slopes look right without small stones round them?
7. Can you tell the woods apart by their tree, and is one kind on the wet slopes too few?
Since 2026-12-25: rivers, lakes, hamlets, farms, tracks, fields. The start is beside Alderstead, between its road and the lake.
8. Do the brooks lie in the ground, with banks, all the way to the lake or the sound?
9. Does Alderstead read as a hamlet: houses along its streets, a track out to the farms, fields round it? (Houses, crops and walls are plain shapes.)
10. Is a house in the air, in the water or on a road? Say which place.
Bridges (bake again first; plain planks on posts, page `docs/reviews/sheet-bridges-2026-12-25.html`):
11. Can you walk over a bridge from bank to bank without a step or a gap?

### WG-P-look: generated wilderness sites (planned 2026-11-26, after WG-P3b; spec `sites.md`)
Not built yet: nothing to launch. Launch then: `bash bevyrrowind/tools/owner_launch.sh view "world:target/worldgen/x10s"`
with the site mod enabled (exact mod flag at P3b); camera at three sites from the `reach` census: a crag ruin, an
ash-plain camp, a roadside shrine; noon, clear weather.
1. Do sites sit on ground that suits them (ruins on crags and islets, camps on open plains)?
2. Is anything floating, buried or cut by a pad edge?
3. Is there enough to find between two towns on foot?
4. Do the clearings read as natural, not as stamped discs?
5. Should these sites get contents (creatures, a container) as the next slice? (Sites are scenery until then: `sites.md`
   open question 3 is decided here.)

### WG-LU-look: rural land use (planned 2026-11-26, after WG-LU3; spec `worldgen-landuse.md`)
Not built yet: nothing to launch. Launch then: `bash bevyrrowind/tools/owner_launch.sh view "<generated hamlet with >= 3
farms, Ascadian Isles class>"` at 10:00, then a kept town (Pelagiad surroundings, outside the anchor band), default
flags. Look at the land between the houses and the farms, then the town's edge.
1. Do the fields read as worked land (crop rows, bare strips, pasture), not as painted patches?
2. Do the field strips and walled closes follow the slope and the roads, with no field on water or a road?
3. Do walls, hedges or fences have gates where the field ways meet them?
4. Are there no trees standing in fields, while woods stay outside them?
5. Does the kept town sit in farmland beyond its band, with no seam at the band edge?
Owner answers already given (2026-11-26): crops not harvestable in v1; fields may reach kept towns outside the kept
area; field walls block, are jumpable and have a gate at each way; Magna Urbis's own land-use farms stay off for now.
