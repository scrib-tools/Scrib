# Visual checks: shadows

Open visual checks: sun, lamp and contact shadows (SH-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Distant shadows (superfargoth `weather/distant-shadows.md`, "Near-term visual fixes", bug A)

The shadows session (2026-10-12) moved the sun's cascades to 504 m (2048² after shadows2; 4096² cost +1.4 ms)
and added a terrain far shadow past them. Screenshots: `shots\shadows\`
(`before_*`, `after_*`, `north_1830_on/off.png`). Cost measured +2.5 ms at
1440p (over budget; being cut).

### SH-55: A lamp under a roof at noon (`bevyrrowind scene level-lamp-porch`, 12:00, clear; BG-120, built 2026-12-25, off by default)
- Kind: test scene. Two equal lamps over the same table, post and crate: right under a roof, left in the sun. Tab switches live as in SH-54.
- Questions: (1) under the roof, does the lamp cast shadows of table, post and crate with A? (2) in the sun, do you miss anything with A?
- Reached: `the_porch_lamp_hangs_in_the_shade_and_its_twin_in_the_sun` (`mw_exterior_bevy`).
- Status: run by script 2026-12-25 (dev build of b607c174c), opens without an error, the switch takes both values. At noon the lamp's light is
  hardly there under the roof and the pictures of A and B look the same, so it is not in the owner's list: the level first needs a stronger lamp or an earlier hour.

### SH-54: A lamp at noon (`bevyrrowind scene level-shadow-lab-lamp-day`, 12:00, clear; BG-120, built 2026-12-25, off by default)
- Kind: test scene. Tab switches live: A = lamps judged by what the eye sees (`shadow.lamp.day_gate.by_sight`), B = the old rule.
- Look for: the wall, crates and stool in front of the lamp while switching.
- Questions: (1) do you see any difference between A and B? (2) does the lamp's light itself stay the same?
- Reached: `by_sight_a_strong_warm_lamp_holds_no_map_at_noon` (`sf_sky_bevy`), made-up lamps; not the street light of this level.
- Status: awaiting owner. Not run in the game yet.

### SH-53: Sun shadows glide while the sun turns (`bevyrrowind scene level-sun-turn`, 15:30, clear; BG-522, built 2026-12-23, off by default)
- Kind: test scene. Insert opens the panel: first row = what the shadow texels turn about (`shadow.sun.anchor`), second = how far the sun turns at once (`shadow.sun.step_deg`).
- Look for: stand still at the posts; first the game as it is (a jump about every second), then the camera setting with 0.02 and with 0.
- Questions: (1) no jumps left? (2) edges calm, not crawling or jagged? (3) which value is best?
- Status: awaiting owner. Not run in the game yet.

### SH-9: Many shadowed lights indoors (shadows F6)
- Kind: game location. Run: `.\bevyrrowind view "Seyda Neen, Census and Excise Office" --camera "1.0,4.2,5.5,2.7,3.0,-4.0" --point-shadows 8`
  (desk, chair, chandeliers, two NPCs at 6-10 m); compare `--point-shadows 1` (High today) and `--point-shadows 4` (Ultra).
  Also `view "Balmora, Council Club"` walking past the braziers.
- Look for: with 8, the desk, chair legs and NPCs cast shadows from several lamps at once; chandeliers throw patterns on
  the ceiling and floor; no light leaks through walls into the next room. Walking or turning the camera: no shadow pops
  (the shadowed set is picked by importance incl. lights behind you, with hysteresis and a 0.3 s crossfade);
  candle flicker doesn't make shadows jump between lights.
- Cost: uncached Bevy maps, ~1.9 ms per light (census bench: 4.8 / 6.6 / 12.2 / 21.7 ms for 0 / 1 / 4 / 8), so the
  presets are unchanged until cached maps (superfargoth `docs/specs/shadows.md` slice 2). Owner: is 8 the look you want?
- Status: **rejected 2026-10-19 (owner, 8 shadows):** some shadows flicker, e.g. the thin cable holding a chandelier (thin casters in the cube maps; check cache recapture + candle flicker). Was: (shf6 saw 1 vs 8 at the camera above: 8 adds table/chair/chandelier shadows, clearly moodier).
  Since shf6b (slice 2) maps come from a cache (`--off shadowcache` for Bevy's own): also look for NPC shadows
  following them, no shadow left behind when a door opens or an item is moved, no 1-3 frame flicker of actor
  shadows when a light recaptures. Not yet seen by an agent (no screenshots).

- Source: shf6 (shadows F6 slice 1).


### SH-13: Point-light (lamp) shadows (owner report)
- Kind: game location. Run: `.\bevyrrowind scene lamps-handoff` (Balmora, 22:00).
- Seen by owner 2026-10-19 (round 5): lamp shadows only visible a few metres from the lamp; some have a grainy,
  dithered pattern; walking guards cast a shadow that isn't their outline; some shadows flicker.
  Suspects (unverified): budget of 1 shadowed light at High with a 15-25 m fade (dithered fade = the grain),
  `shadow_importance` switching which light casts (flicker), skinned casters or 1024² cube faces + bias (guards).
- Owner 2026-10-19 (round 9, lt-cave): grain varies, some lamp shadows are clean and others very grainy (per-light: budget fade dither vs. the fully shadowed light?).
- Owner 2026-10-20: shadows overall "only showing when super close from the object". Note: since 2026-10-19 the
  app no longer adds the parked cube-cache plugin, so the one shadowed lamp redraws its 6 faces every frame.
- Status: known bug: Phase 1 shadow pass (1.4). Audit 2026-11-01: now 8 maps at 512², fade 35-45 m; reach = the lamp's range
  (4 × radius); grain = 512² + 1-tap lamp filter (`--off lampfilter`); "random" picks = ranking by camera distance (audit §2).

### SH-14: Contact-shadow bands at object edges (owner report)
- Kind: game location. Run: `.\bevyrrowind view Balmora --camera "-280,+12,200,-295,+1,180" --hour 15 --weather clear`,
  turn the camera; A/B `--off contactshadows`.
- Seen by owner 2026-10-20: thin shadow bands around object edges that move with the camera angle; gone with
  `--off contactshadows` (confirmed cause). Ours march 0.5 m with 0.1 m thickness (Bevy default 0.3 m), Medium 8 /
  High 16 steps (`exterior.rs` `Quality::contact_shadows`). Fix direction: shorter rays, or contact shadows for
  close contact only, as engines use them; then recheck SH-7's grounding.
- Status: **fixed 2026-11-20 (awaiting owner re-check):** replaced stock Bevy's dual-fetch fixed-world-length contact shadow marcher (`pbr_functions.wesl`) with a single-fetch Bend-style screen-space-clamped marcher (`min(length, max(0.03, view_dist * 0.05))`, distance-aware thickness, normal start bias, sub-pixel + 28 m/60 m early-outs, and smooth ray-end / thickness / screen-edge feathering). Re-check Balmora daytime edge bands and close-up prop/boot grounding.

### SH-15: 8 cached lamp shadows (shadows v2 V1, shadows2)
- Kind: game location. Run (release): `.\bevyrrowind view "Seyda Neen, Census and Excise Office"`, walk up to the
  desk and the NPCs; then `.\bevyrrowind scene lamps-handoff` (Balmora 22:00), walk the street past torch-bearers.
  A/B: `--point-shadows 1` (old High), `--off shadowcache` (Bevy redraws every face).
- Look for: lamp shadows from several lamps at once, out to ~30-40 m (was a few metres); no flicker when walking
  close to a lamp or when NPCs walk by; NPC shadows follow them without 1-frame gaps; no shadow left behind
  where an object streamed out (≤ 2 s is by design); no shadow "swimming" with a carried torch.
- Owner decides: High's lamp count (8 now; walk ~+2 ms vs 0 lamps, perf.md "Shadows v2").
- Status: partial (owner 2026-10-21, census, 8 lamps): flicker at first, stable once the maps are captured; shadows
  pop in a few metres ahead (end of the hall gets its shadows only when walking through the door): shadowed-set
  changes are visible. Goes to slice A/B (budget + light lab).

### SH-16: Shadow reset A1 (lamp contact off, sun out of interiors, GTAO)
- Kind: game location. Run (release): `.\bevyrrowind view "Seyda Neen, Census and Excise Office"`; `.\bevyrrowind
  scene lamps-handoff` (Balmora 22:00, walk the street); `.\bevyrrowind view Balmora --camera "-280,+12,200,-295,+1,180"
  --hour 15 --weather clear` (SH-14's spot), turn the camera. A/B `--off ssao`, env `BEVYRROWIND_LAMP_CONTACT=0` (lamp contact shadows are on since 2026-11-01).
- Look for: no thin view-dependent bands at object edges near lamps (SH-14), the sun's own contact shadow short
  (0.3 m); soft darkening in room corners, under tables/crates and where walls meet the floor, without dark halos
  around NPCs or a grainy crawl under TAA/DLSS; indoors nothing lit or shadowed from the sun's direction; at night
  torch-bearers' own lights cast moving shadows (within High's 8); outdoors sun shadows, cloud shadows and rain
  occlusion under roofs as before.
- Status: inconclusive 2026-10-21 (bw-owner10): owner can't judge AO / contact shadows without live on/off toggles
  (and is unsure contact shadows work at all); needs the dev console (ROADMAP 1.13, queued).
- 2026-11-01: console toggles exist: backquote, `flip ssao`, `flip contactshadows` (dev builds). Status: awaiting owner.
- 2026-11-01 (owner, dev console): both flips recompile pipelines (expected: view key bits) but `flip
  contactshadows` shows no difference at all and `flip ssao` only a faint darkening here and there. Code trace
  (camera components, sun flag, pipeline key, shader march) finds every link present; Bevy's AO only scales ambient
  and sky light, never direct sun or lamps, so sunlit scenes show little by design. Contact shadows, code audit
  (2026-11-01): every link is upstream Bevy 0.20.0 verbatim (`contact_shadows.rs`, view bind group and offsets,
  `light.rs` flag build, `mesh_view_types.wesl`, the directional block in `pbr_functions.wesl`, the hit maths in
  `ssr/raymarch.wesl`); the RO-11 patch is the identity without DLSS; the march was measured at 0.8 ms per light
  (shadows.md "Reset A1"), so it runs. No defect found; the likely answer is magnitude: Bevy's 0.3 m world-space ray
  and 0.1 m thickness are tuned to its 1 m demo scene, and High's first cascade (1.4 cm texels, PCSS) already
  resolves contact, so the march adds nothing a flip can show. Owner A/B that isolates them: `view Balmora --camera
  "-291,+1.7,187,-297,+0.9,179" --hour 16 --off shadows` vs `--off shadows,contactshadows` (no sun shadow maps:
  short dark bases under props and feet must appear in the first run). Console vars `render.contactlength` /
  `render.contactthickness` built 2026-11-01. Owner, same evening: contact shadows are visible, but only outdoors
  by day. That is the configuration, not a bug: only the sun has `contact_shadows_enabled` (the moon spawns with
  Bevy's default, false, despite shadows.md "sun and moon"; the sun is out of interiors since A1; lamps and torches
  get none unless `BEVYRROWIND_LAMP_CONTACT=1`). Owner 2026-11-01, Census office with `BEVYRROWIND_LAMP_CONTACT=1`:
  lamp contact shadows work and the cost feels acceptable. Status: confirmed; decision pending on making them the
  default (High/Ultra) and on a screen-space ray length (UE style) for unshadowed lamps.
- Owner 2026-11-15 (Census office, `flip ssao`): GTAO works but is "barely visible", a very subtle difference on/off. Expected: Bevy (like UE) applies AO to ambient/indirect light only, and our interiors are lit mostly by direct lamp light over a flat ambient; AO shows more once probe GI carries the indirect fill (GI-1/GI-2: "too weak"). Status: confirmed with follow-up.

### SH-19: Shadow reset B2 (lamp shadows on 2x2 hardware PCF)
- Kind: game location. Run (release): `.\bevyrrowind view "Seyda Neen, Census and Excise Office" --camera
  "1.0,4.2,5.0,1.0,3.6,-6.0"`, then walk to the desk and the NPCs; also `view Balmora --hour 22` by lamps.
  A/B: `--off lampfilter` (lamps back on the preset's Temporal filter, the old look).
- Look for: lamp shadow edges (table legs, chandeliers, NPCs on the floor) as soft as before under TAA, no stair-step
  aliasing or crawling/shimmer on the edges while walking; the sun's shadows outdoors unchanged. Agent screenshot
  pair at that camera looked identical at full-screen scale; motion is the open question.
- Owner decides: keep 2x2 for lamps (-0.1 ms GPU per shadowed lamp at 1440p) or `--off lampfilter` as default.
- Status: inconclusive 2026-10-21 (bw-owner10): owner can't judge the lamp filter without live on/off toggles; needs
  the dev console (ROADMAP 1.13, queued).

### SH-20: Character shadows update very infrequently (owner report)
- Kind: game location. Run: `.\bevyrrowind scene lamps-handoff` (Balmora 22:00) and a daytime street with walkers;
  watch the shadow of a walking NPC.
- Seen by owner 2026-10-21 (bw-owner10, SH-17/18 pass): NPC shadows move in coarse steps, so the shadow animation
  looks choppy while the NPC itself is smooth.
- Cause (charshadows 2026-10-21, confirmed in code, not yet at runtime): lamp shadows only. Shadow reset B3's skip
  rule in vendored `bevy_pbr` light.rs hashes a skinned caster by its root on a ≥ 20 cm grid (joints ignored) and
  refreshes ≤ 2 faces/frame, so a walker's lamp shadow redraws ~5-8 Hz and an idler's never animates. Not the cube
  cache (`POINT_SHADOW_CACHE` off since B3, so `--off shadowcache` is a no-op) nor the anim budget.
- Fix (render-opt 2026-10-28): `ShadowMoverRefresh` in vendored `bevy_pbr/src/render/light.rs` redraws close-up animated character shadow faces (within 16 m of active camera, up to 4 mover faces/frame) on the same frame outside the LRU budget; A/B `--off movershadows`.
- Status: awaiting owner (2026-10-28).
- Owner 2026-10-30 (Census office, release build): indoors the player and NPCs cast no shadow from lanterns or torches
  at all (none moving with them, none at the feet). Exterior check (scene lamps-handoff) still pending. Status: awaiting owner.
- Owner 2026-10-30 (scene wk-balmora, day): sun shadows follow the NPCs and the player smoothly. Lamp part (scene
  lamps-handoff) still pending; interiors showed no lamp shadows on characters (note above). Status: awaiting owner.
- Owner 2026-10-30 (`scene lamps-handoff`, dev copy): every lamp shadow now animates smoothly (fixed), but which lamps cast
  looks random; one lamp shadowed an NPC and not the player; no held torch ever cast a shadow. Leads: the shadowed-lamp
  budget picks (High count still an owner pick, ROADMAP 1.4), player body excluded as a lamp caster?, torch-bearers
  (decision 3 says they cast within the budget; LT-3). Status: partial (smooth yes, consistency no).
- Audit 2026-11-01 (`superfargoth/docs/research/shadows/2026-11-01-audit.md` §1, confirmed in code): the player's meshes and
  held-torch lights have no `RenderLayers` (layer 0) while lamps and NPCs sit on the worldspace layer, so lamps never see the
  player as a caster and torch lights see only layer-0 meshes (the player). Review (Opus) added: the budget ranks lights
  by `Visibility` only, so other-worldspace or behind-camera lights take slots and never render (audit §1). Slices 1-2 there.

### SH-21: Lamp and torch shadows on characters; shadowed-lamp pick (shadow-fixes 2026-11-01)
- Kind: game location. Owner copy `%TEMP%\bw-owner-2026-11-01`: `02-census-office.cmd` (walk under a lantern),
  `03-lamps-handoff.cmd` (Balmora 22:00, torch-bearers), `01-new-game.cmd` (Seyda Neen night: lamps by the door).
- Look for: the player's own shadow under lanterns and lamps indoors and out (was never cast); a torch-bearer's torch
  shadows the bearer, the street and passers-by (was nothing); the shadowed lamps are the ones lighting what you see,
  stable while turning (were "random": slots went to lights of the next cell and behind the camera); no new popping.
- A/B: `--point-shadows 1` / `12`; the log line `point shadow on ...: its render layers ... meet no shadow caster's`
  must not appear (one `warn!` per bad light).
- Status: awaiting owner (built 2026-11-01, tests pass; spec `shadows.md` "Shadow fixes as built").
- Owner 2026-11-01 (first build): shadows do move with every held torch (win); but a lot of flickering, some shadows cut in
  half, character shadows choppy again (SH-20 regressed). Cause (code): a moving torch's six faces take the mandatory arm of
  the vendored refresh rule every frame, zeroing the 2-face LRU budget for every other lamp, and faces of one lamp refresh
  on different frames (the cut at a cube-face seam). Fix slice SH-20b (per-light grouping, separate budgets) in progress.
  Status: partial.
- Owner 2026-11-12: the shadow on the player still flickers hard close to some torches and lamps. Next session.
- Owner 2026-11-15 (texture lab, X orbit lamp at night): lighting/shadow pops off abruptly during the orbit (owner unsure it is when the lamp goes behind an object; the lamp is invisible); not diagnosed (see TX-lab).
- Owner 2026-11-15 (Balmora at night): (a) shadows on a moving NPC flicker when it walks among many lamps; (b) turning the
  camera or walking closer, shadows visibly fade in after the move. Code read (orchestrator, unverified): (b) the budget ranks
  only lamps with `ViewVisibility` (`sf_sky_bevy/src/shadow_budget.rs` module docs), so a turn swaps the shadowed set and new
  holders fade in; Clockwork picks slots by contribution at the camera incl. off-screen lights (clockwork-code-2026-10-25.md
  item 6). (a) likely the per-frame face-refresh budget (SH-20b) spread over many lamps. Fix slice queued after H1.

### SH-22: Exterior fps halves after leaving the Census office (owner report, perf)
- Kind: game location, dev build, 1280x720, High. `run_dev.ps1 view "Seyda Neen, Census and Excise Office"`, walk out the front door.
- Seen 2026-11-02: ~100 fps inside, ~50 outside (BRP frame time); same with `--off gi`, so not the GI. A Seyda Neen
  exterior start read 65-80 fps near spawn (other spot). Owner suspects the 2026-11-01 shadow work (d06b120 +
  uncommitted: visible-light budget, lamp contact shadows on by default, DLSS-space contact shadows).
- Rough A/B 2026-11-02 (manual walk-out, 23:00, torch-bearers moving, BRP fps over ~2 s; indicative only):
  default ~20 ms; `off contactshadows` ~20 ms; `--off movershadows` ~17.8 ms; `--point-shadows 0` ~11.9 ms.
  => point-light (lamp/torch) shadows cost ~8 ms here. Next: a proper `perf suite` run (perf.md) from a fixed
  camera outside the door at night, profiling build, `--point-shadows` default vs 0 and `--off movershadows`, GPU pass ms.
- Status: known bug: point shadows suspected, not measured properly (owner pass 2026-11-02).

### SH-23: Sun shadow early-out looks identical (vendored `bevy_pbr`, 2026-11-09)
- Kind: game location, release build of the patched tree vs one with the directional hunks reverted (shaders are
  embedded: no runtime switch). Runs: `view Balmora --hour 12`, `--hour 18.5` looking west under trees (RO-15 spot),
  `--hour 22` (moon shadows); each also with `--off contactshadows`.
- Look for: before/after identical: sun and moon shadows, contact shadows at wall bases and under props, leaf
  light-through (backlit canopy glow, trunk shadow on it), faces turned from the sun, nothing new at dusk as the sun sets.
- Cascade debug view (`DIRECTIONAL_LIGHT_SHADOW_MAP_DEBUG_CASCADES`): no game switch sets it; unchanged by construction
  (overlay never 0, so it still fetches everywhere), naga-validated only. Perf A/B: `test-pass-2026-11-10.md` "Rendering".
- Status: awaiting owner (naga-validated, never run). Source: sun-shadow-early-out; spec `shadows.md` "Reset B2 as built".

### SH-24: Statics still cast into cached lamp shadows with GPU-culled statics (perf-push P3, 2026-11-12)
- Why: near statics now carry `NoCpuCulling` (Bevy's lamp scan no longer sees them); the lamp shadow cache lists them
  itself and bakes them at capture (`superfargoth/docs/specs/shadows.md` "Caching", As built 2026-11-12).
- Kind: game location. Run: `scene hi-balmora-night` (Balmora 21:30, torches), then `scene lamps-handoff` (22:00) and walk
  the street; A/B with `--off cpuculltag` (old CPU culling).
- Look for: lamp light on walls, stairs and props throws the same static shadows as with `--off cpuculltag` (rails,
  barrels, awnings, door frames), no shadow missing for a second after a cell streams in, no static shadow that
  lingers or doubles; torch-bearers and NPCs still cast moving shadows over them.
- Status: awaiting owner.

### SH-25: Lamp shadows stay through a camera turn (lamp-select, 2026-11-15)
- **Verdict 2026-11-15: keep** (owner). Follow-up queued: retain off-screen holders in vendored `extract_lights` instead of pinning, to win back the +0.34-0.7 ms.
- Why: owner 2026-11-15 (SH-21 b): after turning the camera or walking closer, lamp shadows faded in. The budget only
  ranked lamps in the frustum (and weighted lamps ahead), so every turn swapped the shadowed set. Now it picks all
  around the viewer and a holder keeps its cached map off screen (`superfargoth/docs/specs/shadows.md` "Light selection").
- Kind: game location. Run: `bash bevyrrowind/tools/owner_launch.sh scene lamp-turn` (Balmora street, 22:00, clear,
  walkers with torches; same spot as `hi-balmora-night`).
- Look for: stand among several lamps, turn 180° and back (fast, then slowly), look somewhere, turn, look elsewhere:
  the lamp shadows are already there, nothing fades in after the turn. Walk toward lamps: shadows only strengthen
  with distance (35-45 m band), no half-second fade on arrival except when a nearer lamp really takes a slot from a
  farther one (8 slots on High).
- Also say what you see (not fixed here): (1) a walker passing among several lamps: shadows on it still flicker
  (cause and standard fix in the ledger 2026-11-15; next slice); (2) a far lamp ahead with no shadow while lamps
  behind you have one (the nearest 8 all around win now); (3) orbiting the third-person camera: any shadow swap.
- A/B: `--point-shadows 12` (more slots: fewer takeovers), `--point-shadows 0` (none). No switch back to the old rule.
- Status: awaiting owner (tests pass; perf A/B in the ledger).

### SH-26: Far sun cascades held between redraws (ROADMAP 1.22 F3, 2026-11-15)
- Why: perf (owner 2026-11-15, after the SPUD read): sun cascades are the longest render encode. Low to High now use
  3 cascades as before (2 measured no win with the hold); cascades 1-2 keep their fit and map until the camera moves 4 m, turns 3°,
  the sun moves or 4 frames pass (`SunCascadeHold`, `sf_sky_bevy/src/cascade_hold.rs`). Held fits are padded, so far
  shadows are ~8-11 % coarser.
- Kind: game location. Run: `bash bevyrrowind/tools/owner_launch.sh scene cascade-hold` (Balmora street, 16:00, clear, walkers).
- Look for: walk and turn (fast, then slowly): no popping or swimming on houses and terrain, no shadow gap at the screen
  edges after a fast turn; near shadows (0-20 m) as sharp as before; NPC shadows past ~18 m (cascade 0) may step a little (4-frame refresh).
- A/B: `--off cascadehold` (redraw every frame = old setup); `--sun-cascades 2:205` (2 cascades, opt-in). Walk -1.0 ms (ledger perf 2026-11-16).
- Status: confirmed 2026-11-16 (owner: "shadows look good"). Seen in the same run: lamp shadows fade in at ~10 m on some buildings at night, logged as SH-27.

### SH-27: Lamp shadows fade in close at night (owner 2026-11-16, bug)
- Seen: Balmora at night, some buildings: a lantern's shadow (the "complex" one, cast by the house) only appears within
  ~10 m of the viewer and fades in, although the lamp shadow fade is set to 35-45 m (`LAMP_SHADOW_FADE`, `mw_environment_bevy/src/render.rs:32`).
- Likely cause (not verified): the budget. High gives 8 cube maps (`POINT_SHADOWS_DEFAULT`, `render.rs:27`) to the
  lamps ranked by `importance` (`sf_sky_bevy/src/shadow_budget.rs:115`); in a street with more lanterns than 8, a lamp wins a
  slot only once it is among the nearest, then fades in over 0.3 s. To confirm: `--point-shadows 16` (does the
  distance grow?), `RUST_LOG=bevy_pbr::shadow_refresh=debug`.
- Standard fix direction: many lamp shadows in a shared atlas, resolution by screen size (UE, Frostbite, Decima), so far lamps
  keep a low-res map instead of none. Hard problem H2; owner picks.
- Status: logged, not fixed.

### SH-28: Lamp shadow day gate (CW-3a, ROADMAP 1.25, built 2026-11-16, opt-in)
- Run: `view "Balmora" --hour 12 --weather clear` and again at `--hour 19` (dusk) and `--hour 22`, each with and without
  `set shadow.lamp.day_gate on` (console, live; exe `target/profiling/cw3a.exe`, or a dev build). Lamps must light exactly the same
  in both; only their shadow maps change (`sf_sky_bevy/src/shadow_budget.rs`, contrast gate).
- Look for: at noon, lanterns under awnings/arcades (direct sun is counted even where the receiver is in shade): is a
  missing lamp shadow noticeable there? At dusk (~19-20 h): do lamp shadows fade in smoothly, no popping? At 22 h: no
  difference between the two runs.
- Status: confirmed 2026-11-16 (owner: "seems good", noon run; dusk fade not separately confirmed).

### SH-29: Point shadow face culling (CW-3b, ROADMAP 1.25, built 2026-11-16, opt-in)
- Run: `view "Balmora" --hour 21 --weather clear`, High, with and without `set shadow.lamp.face_cull on` (console, live; exe
  `target/profiling/cw3b.exe` or a dev build; vendored `bevy_pbr/src/render/point_face_cull.rs`). Stand 3-6 m from a street
  lamp with NPCs walking under it; spin 180/360 deg fast in third and first person; look straight up and down under it.
- Look for: a lamp shadow popping in or showing an old pose for a frame as it enters the screen; shadows cut or missing
  along a cube seam (45 deg diagonals from the lamp, straight below it); any difference against the same spin with the switch off.
- Status: confirmed 2026-11-16 (owner: "seems all good"). Owner noted ~17 ms average in some areas (dev build, night, only face culling on; dev builds link Bevy dynamically, not a bench number).

### SH-30: Sun/moon shadow gate (CW-8, ROADMAP 1.25, built 2026-11-16, opt-in)
- Run: `view "Balmora"` with `set shadow.sun.gate on` (console, live; exe `target/profiling/cw8.exe` or a dev build;
  `sf_sky/src/sun_gate.rs`, vendored `DirectionalLightShadowFade`). (1) 16:30 clear -> rain -> clear: shadows full until
  ~17:20, then fade over a few seconds, no pop, no hard far-terrain shadow left. (2) Ashstorm 08:00: weaker or fading
  shadows, look right? (3) Overcast noon: shadows stay (overcast dims sun and sky fill alike). (4) Night, dim moon: no moon shadows.
- Owner question (look, not perf): should overcast look diffuse (cloud cover turning direct sun into sky fill)? Then the
  gate would also drop overcast shadows by day.
- Status: confirmed 2026-11-16 (owner: "everything looks right"; run: rain from 16:30 through dusk to night; ashstorm and the clear->rain transition not run). Overcast-diffuse look: owner no strong opinion, maybe later if cheap, not today.

### SH-31: Lamp shadow cache (CW-4 S3, ROADMAP 1.25, built 2026-11-17, opt-in, first run on a GPU)
- Run (release build): `scene census` and `view "Balmora" --hour 22 --weather clear`, High; `set shadow.lamp.cache.enabled on`
  (console, live; alias `BEVYRROWIND_LAMP_CACHE=1`); F3 full: views by kind and `views/lamp_face/count` before/after, gauges
  `lamp_cache/*`. Code `sf_sky_bevy/src/lamp_cache.rs` + vendored `bevy_pbr/src/render/point_shadow_cache.rs`.
- Look for: lamp shadows identical to the switch off once settled (walls, furniture, crates); a short fade-in when a lamp
  first gets its slot (captures); NPCs and the player keep crisp, current shadows walking past a lamp and across a cube
  seam (45 deg diagonals, straight below), no flicker among several lamps (SH-21a); an item picked up or a door swung next
  to a lamp leaves a ghost for at most ~2 s; flipping the switch both ways shows no pop. Lamp face views should drop to
  near 0 standing still with nobody near a lamp.
- Status: awaiting owner.
- Owner 2026-11-17 (Census, dev build 02:37; the live switch-on no longer panics): no flicker; everything looks the same on
  and off; lamp face views drop when on. Status: Census confirmed; Balmora 22:00 next. Follow-up for later (not the cache,
  on and off alike): lamp shadows fade in too close: entering the Census and walking down the hallway, shadows visibly fade
  in a few metres ahead. Needs the lamp-shadow distance/fade retuned.
- Balmora 22:00 first crashed on the switch-on (`unwrap()` on `None`, vendored `texture_attachment.rs`; fixed same day, own
  patch "CW-4: load-only depth attachments"). Owner 2026-11-17 rerun: no crash, shadows stay crisp, look the same as off.
  Status: confirmed (Census + Balmora). Open: the close lamp-shadow fade-in above.

### SH-32: Single-encoder batched point shadow pass + lamp shadow cache (CW-13a, Slice A1, built 2026-11-19, opt-in)
- Why: CW-4's lamp shadow cache fixed SH-21a character flickering among many lamps but regressed render busy (+0.94 ms)
  because Bevy's `Core3dShadows` schedule opened 5 command encoders per drawn face (up to 45/frame). Slice A1
  (`shadow.lamp.batched_pass`, vendored `bevy_pbr` `record_batched_point_shadows`) batches all active point/spot shadow
  faces into 1 command encoder (−0.70 ms vs base / −1.38 ms vs unbatched cache on `balmora_walk_night`; −0.37 ms `faster`
  on `census`; `encode/queue/command_buffers` 70.6 → 39.0).
- Kind: game location. Run (profiling/release build with DLSS):
  `bash bevyrrowind/tools/owner_launch.sh --profiling view "Balmora" --hour 22 --weather clear --set shadow.lamp.cache.enabled=on --set shadow.lamp.batched_pass=on`
  and `view "Seyda Neen, Census and Excise Office" --set shadow.lamp.cache.enabled=on --set shadow.lamp.batched_pass=on`.
- Look for: walk past street lamps and torch-bearing NPCs in Balmora at 22:00 and through the Census Office; toggle
  `set shadow.lamp.batched_pass off` / `on` live in the console (`` ` ``): shadows on walls, props, NPCs and the player
  must look identical on/off with no missing casters, corrupted depth, seam cuts, or SH-21a character shadow flickering.
  F3 full panel should show `batched_point_shadows` (~0.15–0.22 ms GPU) and `encode/pass:shadow_point_light/count` ≤ 1.
- Owner decides: confirm visuals + whether to flip `shadow.lamp.cache.enabled` and `shadow.lamp.batched_pass` on by default
  before starting Slices A2–A3 (2D Shadow Atlas to remove the 8-lamp ceiling / SH-27 close fade-in).
- Status: **confirmed 2026-11-19 (owner):** "it seems to be working (fps higher)." Follow-up: flip defaults after review / 6-repeat confirmation if desired, then proceed to Slices A2–A3 (`docs/briefs/shadow-atlas-handoff-2026-11-19.md`).

### SH-33: 2D Point Shadow Atlas (CW-13b, Slices A2–A3, built 2026-11-20, opt-in)
- Why: replaces the 8-lamp cube array (and Bevy's 42-cube limit) with a buddy-allocated Static (4096²) + Live (2048²)
  2D Shadow Atlas (`shadow.lamp.atlas.enabled`, default off; `shadow.lamp.atlas.max_lamps`, default 48; contact shadows
  capped at `shadow.lamp.contact_max = 8`). Interleaved A/B `shadow_a3_atlas` (2560x1440 DLSS Quality, 18/18 quiet &
  focus-clean): all 4 comparisons formally **`faster`** (U=0.0): `balmora_walk_night` 10.63 → 9.79 ms (`atlas8`, −0.84)
  / 9.87 ms (`atlas48`, −0.76, 19 lamps + 2 torches); `census` 6.85 → 6.32 ms (`atlas8`, −0.53) / 6.52 ms (`atlas48`,
  −0.32, all 24 interior lamps simultaneously, 1% low 85 → 121 fps).
- Kind: game location. Run (profiling/release build with DLSS):
  1. `bash bevyrrowind/tools/owner_launch.sh --profiling view "Balmora" --hour 22 --weather clear --set shadow.lamp.atlas.enabled=on --set shadow.lamp.atlas.max_lamps=48`
  2. `bash bevyrrowind/tools/owner_launch.sh --profiling view "Seyda Neen, Census and Excise Office" --set shadow.lamp.atlas.enabled=on --set shadow.lamp.atlas.max_lamps=48`
  (Also test live console toggle `` ` ``: `set shadow.lamp.atlas.enabled off` / `on`.)
- Look for:
  1. **No close fade-in (SH-27 / SH-31):** walking down Balmora streets at night and down the Census Office hallway,
     distant street lanterns and hall lamps already cast shadows ahead of you without popping in 5–10 m away.
  2. **Face projection & seams:** walk around and directly under street lamps, torches, and chandeliers; verify shadow
     directions match light positions on all 6 faces (especially ±Z / 45° cube seams, straight down, and overhead), with
     no tile-edge bleeding or missing faces.
  3. **Dynamic movers & carried torches:** NPCs walking past lamps and torch-bearing guards cast smooth, current shadows
     without SH-21a flickering, stale silhouettes, or static depth disappearing behind them.
  4. **Tier transitions & live toggle:** walking toward/away from lamps across 10 m / 22 m shows no distracting shimmer
     or pop on tier resizes; toggling `set shadow.lamp.atlas.enabled off` / `on` live switches cleanly between 2D atlas
     and stock cube maps without crashes or visual glitches.
  5. **F3 full panel:** `point_shadow_atlas` (~0.07–0.11 ms GPU), `shadow_atlas/lamps` (19–24), `shadow_atlas/static_occ_pct`,
     `shadow_atlas/render/live_direct` (single pass).
- Owner decides: confirm visuals + whether to flip `shadow.lamp.atlas.enabled` on by default (High/Ultra/Medium) and
  whether to tune `shadow.lamp.atlas.max_lamps` / tier distances (`10 / 22 / 45 m`).
- Owner 2026-11-20 (first look): "a lot of shadows flashing when I move around: shadows appear, then disappear", outdoors and in the Census interior. Cause: atlas rects sampled before anything was drawn into them (ledger 2026-11-20 "SH-33 fix"); fixed the same day.
- Owner 2026-11-20 (second look): shadows still disappeared when getting close to lamps and flickered before disappearing while moving. Full audit found and fixed 5 P0 + 4 P1 root causes: `prepare_light` wiping `shadow_render_phases` without invalidating `LightKeyCache` (leaving `dirty_specializations` clean so `queue_shadows` dropped all visible casters and cleared tiles empty), non-draw frames (Half/Far skip, 12-face cap, Linger) flipping `mover_only` off/on and triggering phase wipes, tier resize clearing `c.baked` and racing `release_retiring` ahead of GPU confirmation, moving torches publishing culled/unwritten faces, wrong `view_backward` in face frusta, `fs_blit` missing `guard_ratio` across mismatched Static/Live tile sizes, live-toggle `shadow_normal_bias` mismatch, idle `AtlasPointShadowMap` change churn, full-atlas un-admitted lamps leaking stock scans, and pre-bias seam early-out (ledger 2026-11-20 "SH-33 full audit fixes").
- Owner 2026-11-20 (third look, after full audit fixes): zero flickering in Balmora 22:00, shadows smoothly fade in at range. Follow-up built same day: flipped `shadow.lamp.atlas.enabled` ON by default, added live 4-tap IGN-rotated RGSS PCF (`shadow.lamp.atlas.soft_pcf_radius = 1.0`, `0` for crisp 1-tap A/B), upgraded contact shadows (`SH-14` fix, ~2.5× less depth bandwidth), and fixed `RO-20` far-terrain hill swimming (`far_shadow.wesl`).
- Status: **awaiting owner** final sign-off on Balmora 22:00 + Census interior + daytime `SH-14` / `RO-20` (and live A/B `set shadow.lamp.atlas.soft_pcf_radius 0` vs `1.0`).

### SH-34: Lamp shadows on characters after the atlas review (shadow-review, 2026-11-22)
- Why: review of CW-13b found two causes of shadows that come and go with the viewer's position: the Live Atlas ran
  full (2048², 893 failed allocations per walk: no mover drawn on that face) and a 12-face cap delayed near mover
  draws. Fixed: Live Atlas 4096², lamps with a mover within 16 m of the camera draw every frame.
- Kind: game location. Run: `bash bevyrrowind/tools/owner_launch.sh --profiling view "Balmora" --hour 22 --weather clear`
- Look for: (1) walk the lamp-lit streets among NPCs: your own and the NPCs' lamp shadows stay attached and never
  vanish or reappear as you move or turn; (2) NPC shadows 10-20 m ahead move smoothly, no strobing between lamps;
  (3) wall and prop shadows do not change sharpness when an NPC walks into a lamp's light; (4) F3: `shadow_atlas/
  alloc_failures` stays 0, `live_occ_pct` well under 100.
- Owner decides: flicker gone or not (say where and what flickers if not); are SH-13 / SH-21 still there.
- Owner 2026-11-22 (first look): position-dependent vanishing gone; a torch-carrying NPC's shadows flicker slowly; many stutters (recorded: 29/min in every arm, streaming, not lamp shadows: `.sessions/stutter-diagnosis.md`). Torch cause: a slow sway settled the torch into the static path, each settling faded its shadow out and in. Fix: `sf_sky_bevy::CarriedLight` on held lights (always the moving path), set at the `HeldTorch` spawn.
- Owner 2026-11-22 (second look, build of 17:01): "Torch is fixed yes".
- Status: **confirmed 2026-11-22** (vanishing and torch flicker); SH-13 / SH-21 not re-judged.

### SH-35: Stepped sun direction, no shadow crawl as the sun moves (BG-2, ROADMAP 1.38 F1, built 2026-11-29, on)
- Built: the sun/moon light holds its direction until the sky's sun has turned 0.1 deg, then jumps (`sf_sky/src/sun_step.rs`,
  `shadow.sun.step`, `shadow.sun.step_deg`); before, it turned every frame and shadow edges crawled.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab` (synthetic `levels/shadow-lab.ron`; camera `far`, the
  cluster 100 m from the floating origin; 15:30, `--weather clear`; the clock runs at the game's rate, `T` speeds it up).
  Tab switches arm A "stepped sun" / B "continuous sun" (one line at the bottom names the live arm).
- Look at: the posts', pickets' and pergola lattice's shadow edges on the ground, 30 s per arm; then fly west to the near
  cluster at the origin (or `--camera near`).
- Questions: (1) A: edges hold still between small jumps (about one a second), no crawl or shimmer? (2) B: edges crawl or
  shimmer at the far cluster (the bug reproduced)? (3) A: is the jump itself visible as a tick or pop (at `T` x4 too)?
  (4) Near cluster: A and B look the same or A better?
- Status: **owner OK 2026-11-29** (worktree exe 3022cf7f): stepped sun "much better", no shimmer seen.

### SH-36: A moved lantern's shadow follows it, no gap when put down (BG-70, BG-71, ROADMAP 1.38 F2, built 2026-11-29, on)
- Built: the lamp cache judges a move by the lamp's own position (1 mm, floating-origin shifts removed), not a vote of its
  casters; a put-down lamp keeps its moving-path shadow until its cached one is captured (`shadow.lamp.cache.settle_handover`).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-lantern` (synthetic `levels/shadow-lab.ron`, camera
  `lantern`, 22:00, `--weather clear`). `B` carries the lantern 2 m along the wall and puts it down (again: back), `I` sways
  it slowly in place; the bottom line names the lantern's state. Tab: A "hand-over" / B "old put-down".
- Look at: the crate, stool and post shadows on the wall and the ground while carried, swaying and about 1 s after it stops.
- Questions: (1) While carried or swaying, do the shadows follow the lantern (never left at the old place)? (2) A: when it is
  put down, does the shadow stay on with no fade-out or flicker? (3) B: does it fade out and back in about a second after the
  lantern stops (the old behaviour reproduced)?
- Status: **owner FAIL 2026-11-29** (worktree exe 3022cf7f, owner options sg.shadows medium): the standing lantern cast no shadow until carried (B key); no difference between Tab A and B. Owner: the original bug showed in rooms with many objects (Seyda Neen Census and Excise Office).

### SH-37: Streamed scenery in lamp shadows, lamp shadows ready behind the door fade (BG-72, BG-73, ROADMAP 1.38 F3, built 2026-11-29, on)
- Built: a cell commit, stream-out or placement promotion recaptures the lamp shadow faces its box meets
  (`sf_world_bevy::StaticCastersChanged`); grass stays out of lamp shadows; at a door the fade holds black (warm-up, no
  capture cap) until the arrival's shadowed lamps are captured, at most the reveal gate's 1.5 s.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene shadow-door-balmora-guild-night` (Balmora, 22:00, clear; in front of
  the Guild of Mages' lower door). In context: a test level cannot stream cells, so no lab shows BG-72. Wait ~10 s, Space
  walks in, Space at the door walks back out; then F11 and fly ~500 m east along the street and back.
- Questions: (1) Inside, are lamp shadows there on the first frame after the fade (none filling in)? (2) Back out, do
  buildings on both sides of the street cast lamp shadows? (3) After the flight, is any lamp shadow missing or floating
  where nothing stands? (4) Does the door fade feel longer than before?
- Status: **awaiting owner**.

### SH-38: Lamp shadows sharp up close, sized by screen size (BG-3 blocky part, BG-4, BG-75, ROADMAP 1.38 F4, built 2026-11-29, on)
- Built: lamp shadow tiles follow the lamp's size on screen (up to 1024, was 512 within 10 m by distance), the kernel
  keeps its world size across tiers, scene batches take only the faces their instances meet, the preset's lamp count is
  the cap again (High 48) and the High lamp atlas is 8192² (`shadow.lamp.atlas.screen_tiers`).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-cage` (synthetic `levels/shadow-lab.ron`, camera
  `cage`, 22:00, `--weather clear`, High). A bar lattice 0.9 m in front of a wall, a street light 1.6 m behind the bars,
  the camera 2 m away. Tab: A "screen tiers" (1024 tile) / B "old distance tiers" (512 tile, the old kernel).
- Look at: the bar shadows on the wall, camera still, then a few steps back and forth.
- Questions: (1) A: are the bar shadow edges smooth, with no visible stair steps? (2) Is B blockier than A (bigger steps
  along the bars) while the soft edge looks about as wide? (3) Walking back a few metres in A, does the shadow stay put
  with no pop or flicker when the tile changes size? (4) In Balmora at night (any street), do building lamp shadows
  show from 20-30 m instead of appearing only within ~10 m (BG-4)?
- Perf, later (owner's go): one `perf ab` on `balmora_walk_night`, arms `shadow.lamp.atlas.screen_tiers` true/false;
  expected GPU +0.1-0.3 ms at worst, main ~0, +192 MB VRAM on High (spec "F4 as built").
- Status: **owner 2026-11-29, High, exe acda27be: (1)+(2) no visible difference between A and B ("more or less the same"); (3) yes, no pop.** Q4 (Balmora) not run. Same run: the standing lantern again cast no shadow until B carried it (SH-36 FAIL confirmed on High, owner screenshot ShareX bevyrrowind_NKXrQufOuH.jpg); `I` (lantern sway) also opens the inventory (BG-94).

### SH-39: Sun shadows sharp next to the player (BG-76, ROADMAP 1.38 F5, built 2026-11-29, on)
- Built: High and Ultra split the sun cascades at λ 0.92: the first cascade ends at 11 m (was 18.5 m), texels 1.27 cm
  (was 2.15) on High, same 2048² maps, count and distance (`shadow.sun.split_lambda`, preset data).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-sun-near` (synthetic `levels/shadow-lab.ron`,
  camera `close`, 12:00, `--weather clear`, High; sun stepped). A 1.8 m box 2 m away, the near posts 3-4 m.
  Tab: A "tight first cascade" (0.92) / B "old split" (0.8).
- Look at: the box and post shadows on the ground beside the camera.
- Questions: (1) A: are the shadow edges next to the camera clean, with no visible blocks? (2) Is B visibly blockier
  than A? (3) Walking 10-15 m away in A, is the step into the second cascade not distracting?
- Status: **owner FAIL 2026-11-29** (worktree exe 3022cf7f, --quality high): A (λ 0.92) "a bit worse than B, especially from afar"; no seam or jump. Revert High/Ultra to the old split; a finer near cascade must not coarsen cascade 1.

### SH-40: Sun shadow edges hold still under DLSS (BG-77, ROADMAP 1.38 F6, built 2026-11-29, on)
- Built: under DLSS the shadow filter no longer re-rolls its taps every frame. The sun's soft shadows turn their taps
  by the shadow-map texel under them (fixed in the world), the blocker search is unrotated (`shadow.filter.stable`,
  on; off = the old per-frame temporal kernel).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-kernel` (synthetic `levels/shadow-lab.ron`,
  camera `kernel`, 15:30, `--weather clear`, High = DLSS Quality; the clock is held, the sun does not move).
  Tab: A "stable kernels" / B "temporal kernel".
- Look at: the soft edges of the lattice, picket and post shadows on the ground, camera still, then strafing slowly.
- Questions: (1) A, camera still: do the shadow edges hold perfectly still? (2) A, strafing: do they stay still on
  the ground (no fizz, no crawl)? (3) B: do the same edges visibly fizz or boil? (4) A: is any fixed grain or grid in
  the soft edges acceptable?
- Status: **owner FAIL 2026-11-29 (High, TAA, exe acda27be): B (temporal kernel, the old one) looks "so much better"; A's fixed grain is very noticeable.** Both arms hold still, nothing crawls, nothing boils or fizzes in B either. Revert the default to temporal (`shadow.filter.stable` off), keep A behind the switch.

### SH-41: Lamp shadow edges hold still under DLSS (BG-77, ROADMAP 1.38 F6, built 2026-11-29, on)
- Built: the lamp shadow filter (4 taps in the atlas) turns by the lamp tile's texel instead of a per-frame,
  per-pixel noise (same switch as SH-40).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-cage-kernel` (camera `cage`, 22:00, `--weather
  clear`, High = DLSS Quality). Tab: A "stable kernels" / B "temporal kernel".
- Look at: the soft edges of the bar shadows on the wall, camera still, then strafing slowly.
- Questions: (1) A: do the bar shadow edges hold still, camera still and strafing? (2) B: do they visibly fizz?
- Status: **owner FAIL 2026-11-29 (exe acda27be): B (temporal) "definitely looks better", no fizzing in either arm.** First run (owner's saved sg.shadows medium, BG-95): the street light cast NO lamp shadow at all, Medium has 16 lamp shadows, so a bug. Rerun with every sg.* forced High (`--set sg.<cat>=high`, log: 8 set): the bar shadows show; "still no lamp casting its own shadow" (the standing lantern, as SH-36). Revert the default to temporal with SH-40.

### SH-42: Moving shadows smooth at mid distance (BG-78, ROADMAP 1.38 F7, built 2026-11-29, on)
- Built: the far sun cascades still keep their maps between redraws, but one that a moving or animated caster can
  shadow is redrawn every frame (`shadow.sun.hold.movers`, on; off = the old hold: movers redrawn every 4th frame).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-movers` (synthetic `levels/shadow-lab.ron`, camera
  `movers`, 15:30, `--weather clear`, High; clock held). An arm turns on a post and a block slides, 17 m away (the second
  sun cascade). Tab: A "movers redraw" / B "old hold".
- Look at: the shadows of the arm and the block on the ground, camera still.
- Questions: (1) A: do both shadows move smoothly with their objects? (2) B: do they visibly judder or lag behind?
  (3) A: do the still shadows around them (post, near cluster) stay unchanged?
- Status: **owner 2026-11-29 (all sg.* forced High, exe acda27be): no visible difference between A (movers redraw) and B (old hold).** No visible win for a per-frame redraw cost: per the verdict rule, the switch stays and the default goes back to the old hold unless a perf ab shows the redraw is free.

### SH-43: Small things keep their lamp contact shadows (BG-79, ROADMAP 1.38 F8, built 2026-11-29, on)
- Built: lamp shadows bias by the size of a texel of the lamp's own tile instead of a fixed 8 cm, the near plane is 5 cm
  instead of 25 cm, and the lamp's own model casts nothing into its own shadow (`shadow.lamp.bias.texel`, on; off = old).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-contact` (synthetic `levels/shadow-lab.ron`, camera
  `contact`, 22:00, `--weather clear`, High; clock held). A table with a cup, a book, a bottle and a thin plate beside a
  candle, and a standing figure, under a street light. Tab: A "texel bias" / B "old 8 cm bias".
- Look at: where each thing meets the table top or the ground (cup, book, bottle, plate rim, the figure's feet).
- Questions: (1) A: do the shadows touch the objects and feet, with no lit gap? (2) A: do the cup and book next to the
  candle cast a candle shadow, and B not? (3) A: are the table top, the bottle and the ground free of speckles or stripes?
  (4) A: does the street light's lantern or the candle throw no stripes of its own model?
- Status: **owner FAIL 2026-11-29 (all sg.* forced High, exe acda27be): "wildly different shadows between A and B"; close to the candle the shadows disappear in A and B.** Owner screenshots ShareX/Screenshots/2026-11/texel/ (4, 21:29): in A the table and the figure cast one shadow each; in B the same objects also cast a second, larger shadow to the lower right (stair-stepped edges) and the lattice wall has a shadow at its base, both missing in A: A appears to lose a whole lamp's shadows (suspect: the texel-scaled bias grows past the casters on a coarse tile, or the own-fixture exclusion drops casters). Diagnose before any default.

### SH-49: Rebuilt lamp shadows on a Balmora street at night (local-shadows v2 before default, built 2026-11-30)
- Built: no new code; v2 (SH-44..46 passed in the lab and the Census Office) on a real street, before it becomes the
  default. Perf already measured (ledger perf.md 2026-11-30: v2 +0.40 ms median on this street).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene lamps-v2-street` (Balmora, 22:00, clear; starts on A). Tab: new / old
  lamp shadows. Free camera (F11) to walk the street and turn.
- Reachable: `mw_exterior_bevy` `v2_real_world_scenes_have_lamps_npcs_and_statics_near_their_cameras` (ignored, install): 5 lamps within 30 m, 5 NPCs carrying a torch, 98 statics. Log: `local shadows v2: on`.
- Questions: (1) A: are the lamp shadows of walls, railings and crates there from the start? (2) A: do walkers' shadows
  (from lamps and their own torches) move smoothly, with no steps or flicker? (3) A: walking and turning, does nothing
  pop in late or go missing? (4) Is A at least as complete as B?
- Status: PASS 2026-11-30 (owner): 1 yes, 2 yes, 3 nothing pops in or goes missing, 4 "A is more complete. B still has
  the 'some lights don't cast shadows' issue".

### SH-50: Rebuilt lamp shadows in a tavern (local-shadows v2 before default, built 2026-11-30)
- Built: as SH-49, in the Eight Plates (Balmora): candles and lamps over tables, patrons walking between them.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene lamps-v2-tavern` (starts on A). Tab: new / old. Free camera (F11).
- Reachable: `mw_exterior_bevy` `v2_real_world_scenes_have_lamps_npcs_and_statics_near_their_cameras` (ignored, install): 11 lamps within 20 m, 5 NPCs, 63 statics.
- Questions: (1) A: are the shadows of tables, chairs and things on them there from the start? (2) A: do the walking
  patrons' shadows move smoothly with them? (3) A: does nothing pop in, flicker or go missing as you move? (4) Is A at
  least as complete as B?
- Status: PASS 2026-11-30 (owner): 1 yes, 2 yes, 3 nothing pops in, flickers or goes missing, 4 "A is more complete".

### SH-52: A lamp lights from its glowing glass, its holder casts (BG-119, built 2026-11-30, on by default)
- Built: lamps whose model has no light node (the street light, candles, sconces, chandeliers: 42 of 138) now light
  from their glowing part, found once at the bake (`mw.lamp.emitters`); only that part (glass, flame) stays out of the
  lamp's own shadow, the holder, frame and bracket cast it. The street light's light moves 0.36 m down, into its lantern.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-attach` (lab, camera `attach`, 22:00, clear; starts
  on A). Tab: A "light at the glass" / B "light at the hook" (`light.attach.emitter`). Needs a fresh `bevyrrowind bake`.
- Reachable: `mw_exterior_bevy` `the_attach_corner_and_its_scene`; app `shadow_lab_lamps_attach_points` (install: the
  street light's emitter inside its glass); `mw_bake` `lamp_emitters_real_install` (install, all 138 models). Log:
  `assets: 138 lamp emitters from the bake`.
- Questions: (1) A: does the light pool on the ground and the wall sit centred on the lantern's glass, where B's comes
  from the hook above it? (2) A: do the lantern's frame and cap throw shadows (the lantern no longer looks see-through to
  its own light), with no large dark patch on the ground under it? (3) A: are the ground and the wall free of speckles
  or flicker around the lantern?
- Status: awaiting owner.

### SH-51: Rebuilt lamp shadows in a cave (local-shadows v2 before default, built 2026-11-30)
- Built: as SH-49, in Addamasartus: rock walls and a wooden lantern post lit only by torches and lanterns.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene lamps-v2-cave` (starts on A). Tab: new / old. Free camera (F11).
- Reachable: `mw_exterior_bevy` `v2_real_world_scenes_have_lamps_npcs_and_statics_near_their_cameras` (ignored, install): 6 lamps within 20 m, 6 NPCs, 87 statics.
- Questions: (1) A: are the post's and the rocks' shadows there from the start? (2) A: is the rock free of speckles or
  stripes? (3) A: moving down the tunnel, does nothing pop in, flicker or go missing? (4) Is A at least as complete as B?
- Status: PASS 2026-11-30 (owner): "all good and as usual, more complete in A".

### SH-48: BG-79 re-check, close lamp shadows and the street lantern (built 2026-11-30, off by default)
- Built: no code change; the contact corner re-laid so each question has one cause (bottle's top 14 cm from the flame,
  street light 3 m east). SH-43/SH-47's "A misses shadows B has" was B's street lantern hiding its own light (its light
  sits at the hook, the lantern hangs below it); A's candle shadows were filled by that street light (ledger 2026-11-30).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-bg79` (lab, camera `contact-wide`, 22:00, clear,
  rebuilt lamp shadows on). Tab: A "texel bias, lamp model out" / B "old bias" (`shadow.lamp.bias.texel`).
- Reachable: `mw_exterior_bevy` `the_bg79_recheck_corner_and_its_scene`; lists per arm `sf_sky_bevy`
  `the_shadow_lab_contact_corner_per_bias_arm`.
- Questions: (1) A: do the bottle, the cup and the book each throw a candle shadow onto the table (B: the bottle's short,
  the book's missing)? (2) Does B show a dark round patch on the ground under the street light that A does not have?
  (3) A: are the table top, the bottle and the ground free of speckles or stripes? (4) Apart from these, do A and B look alike?
- Status: PASS 2026-11-30 (owner): 1 yes, 2 yes, 3 yes, 4 "mostly: the shadows of the objects on the table in B are a bit
  botched" (B worse, as expected). New: the street lantern's holding piece casts no shadow at its base in either arm
  (A leaves the whole model out, B's light sits at the hook inside 25 cm): goes to BG-119 (only the glowing part stays
  out of its own shadow once the light moves there). Next: `shadow.lamp.bias.texel` default on + DECISIONS line.

### SH-47: Things right next to a lamp cast its shadow (BG-79, built 2026-11-30, off by default)
- Built: `shadow.lamp.fixture_out`: the lamp's near plane drops from 25 cm to 5 cm and its own model is left out of its
  shadow (so a lantern's cage doesn't stripe the room); unlike SH-43 the 8 cm depth bias stays. Rebuilt lamp shadows on.
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-near` (synthetic `levels/shadow-lab.ron`, camera
  `contact`, 22:00, clear). Tab: A "near plane 5 cm" / B "old near plane 25 cm".
- Reachable: `sf_sky_bevy` test `with_the_fixture_out_a_caster_close_to_the_lamp_casts_and_the_cage_does_not` (a caster
  0.15 m from the lamp listed only with A; the lamp's own cage out).
- Questions: (1) A: do the cup and book next to the candle throw a candle shadow onto the table, and B not? (2) Apart
  from that, does A look like B (no shadows lost, no new stripes or speckles)?
- Status: **owner FAIL 2026-11-30** (16:52 dev exe, after the crates merge): (1) no close shadows in A, (2) A misses
  shadows B has. The fixture-out arm loses shadows like SH-43's texel arm did; both turn on the `LampFixture`
  exclusion (the near plane alone was ruled out for SH-43), so that is the suspect (BG-79).

### SH-46: Rebuilt lamp shadows in the Census Office (local-shadows v2 in context, built 2026-11-30, off by default)
- Built: v2 (SH-44, SH-45 passed in the lab) in a real interior: 27 lamps, 93 world statics (`STAT`, static layer),
  124 items and 12 containers left to the caster scan (dynamic, drawn once while they stay put).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene census-lamps-v2` (streamed interior, census camera). Starts on A
  (new). Tab: new / old lamp shadows. Free camera (F11) to move around.
- Reachable: `mw_exterior_bevy` test `census_office_has_lamps_and_static_casters` (ignored, real install). Log: the
  `local_shadows/*` gauges show static fill > 0.
- Questions: (1) A: are the lamp shadows (walls, furniture, items) there from the start? (2) A: moving around the room,
  does nothing flicker, pop in late or go missing? (3) Is A at least as complete as B (Tab)?
- Status: **owner FAIL 2026-11-30** (09:47 exe, `--single-cell`): (1) no shadows, (2) no flicker but no shadows,
  (3) no, B has them. Cause: the old viewer marks no statics, and placed items were dynamic (ledger 2026-11-30). Fixed
  (streamed path, items static at rest); re-run awaiting owner. Owner also asks (2026-11-30): far shadows (~20 m) must
  not appear only when close, near ones (tens of cm) must not vanish; no sudden appearance, ideally no visible fades.
- Re-run 2026-11-30 (16:52 dev exe, after the crates merge): **owner PASS** (1) yes, (2) nothing flickers or goes
  missing, (3) yes, "very good, less blocky". Owner nitpick, "could become quite important": the shadow of an item
  being carried moves in steps, not smoothly, while v1 was smooth (BG-116). BG-116 fix re-checked 17:47 exe: owner PASS, carried item
  "much better", NPC shadows smooth too.

### SH-45: Rebuilt lamp shadows with world statics and a mover (local-shadows v2, BG-112, built 2026-11-30)
- Built: the lantern corner's boxes are now world statics (the lamp's saved static layer; before, every lab box was
  a dynamic caster and only the live path was tested), and a red post slides 1.5 m either side of the lamp between it
  and the wall (a moving caster drawn over the static layer, crossing the lamp's cube face seams). Game side: Morrowind
  STAT placements and level geometry are marked static at spawn, NIF-animated nodes movable (spec §3.1).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-lantern-v2` (camera `lantern`, 22:00, clear).
  Starts on A (new). `B` carries the lantern and puts it down. Tab: new / old lamp shadows.
- Reachable: `mw_exterior_bevy` test `the_lantern_corner_has_world_statics_and_a_mover_between_lamp_and_wall`; live
  log (dev run): static atlas 69 % full (was 0 %), 3 mover faces redrawn a frame, no other draws.
- Questions (A): (1) Do the crate, stool and post shadows show from the start? (2) Does the red post's shadow slide
  smoothly on the wall, with no cut, jump or gap as it passes under the lamp? (3) While it slides, do the other
  shadows stay still, with no flicker? (4) After `B` (carry, put down), are all shadows still there?
- Status: **owner PASS 2026-11-30** (09:36 exe): (1) yes, (2) yes, (3) yes, (4) yes.

### SH-44: Rebuilt lamp shadows in the lantern corner (local-shadows v2, L3a, built 2026-11-30, off by default)
- Built: lamp shadows redrawn by one rule (a face redraws only when what it would draw changed, and keeps its last
  draw until the new one is confirmed), one queue, no timers (spec `superfargoth/docs/specs/local-shadows.md` v2).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-shadow-lab-lantern-v2` (synthetic `levels/shadow-lab.ron`,
  camera `lantern`, 22:00, `--weather clear`). Starts on A (new). `B` carries the lantern 2 m along the wall and puts it
  down (again: back). Tab: A "new lamp shadows" / B "old lamp shadows". Don't use `I` (opens the inventory, BG-94).
- Reachable: `mw_exterior_bevy` test `the_lantern_corner_switches_the_v2_lamp_shadows_live`; host tests in
  `sf_sky_bevy/src/local_shadows_tests.rs` (standing lantern, carry and put down).
- Questions (A): (1) Before you touch the lantern, do the crate, stool and post cast shadows? (2) While carried, do the
  shadows follow it? (3) When put down, do they stay on with no fade-out, flash or flicker? (4) Any flashing or shadow
  missing anywhere else in the corner?
- Status: **owner PASS 2026-11-30** (re-run 3, 09:17 exe): (1) yes, the crate, stool and post cast shadows from the start; (2) yes, they follow the carried lantern; (3) yes, they stay on with no fade; (4) no flashing. Fix: (2026-11-30: faces drawn at load before Bevy's preprocess compute pipelines were compiled came out empty yet counted complete; live log now shows them redrawn ~110 frames later). Previous: **owner FAIL 2026-11-30 (re-run, exe after dd3a98d7)**: (1) no: the lantern lamp in front of the camera still casts no shadow at start; (2) yes, shadows appear at once when carried; (3) yes, they stay on when put down; (4) no other missing or flashing shadow. Previous cause of the first FAIL: shadow faces drawn at load were confirmed without casters whose meshes were not uploaded yet (vendored `light.rs`, now pending); `B` carried the candle (BG-110, fixed). Previous: **owner FAIL 2026-11-30** (dev exe after 5177f85f, sg.shadows medium): A: the contact-corner lamp (over the figure) and the cage lamp cast shadows; at start the lantern-corner lamp casts no shadow at all and other lamps' shadows are partly missing (the cage corner wall's shadow short); after Tab twice (v1 then back to v2) every shadow is there (owner screenshots ShareX bevyrrowind_e2BREDviUq.jpg, bevyrrowind_9G4Tse6WkQ.jpg). `B` moved nothing (lantern carry broken, logged as a bug); `I` still opens the inventory (BG-94).
