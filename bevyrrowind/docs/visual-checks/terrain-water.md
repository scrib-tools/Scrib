# Visual checks: terrain-water

Open visual checks: terrain and water (TR-*, WA-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Haze and dust (superfargoth `weather/distant-shadows.md` "Aerial perspective and haze" N1/N2; ROADMAP M6 F1; `.sessions/m6-f1.md`)

The `--clouds` weather now also sets the atmosphere's aerosol haze and an absorbing dust/ash term (table in
`weather-adapter.md` "Haze and dust"); `--haze <x>` and `--dust <x>` fix them for A/B. The C key's genera use the
fair-weather look. Near fog, ground fog banks and god rays are F2/F3, not this check.

### WA-1: Open sea, W2 FFT ocean (`scene wa-seyda-noon`, `wa-vivec-waterfront`, `wa-bittercoast`, `wa-sunset-sea`, `wa-night-moons`; A/B `--water scaffold`, `--water off`, `--water-wind 2` / `14`; example `water_ocean`)

Status: partial, owner 2026-10-19 (round 12): one sea, no seams, nice transparency and glitter. Issues: (1) moiré in the distance — fixed 2026-10-28 (render-opt: grazing-angle slope mip footprint + full horizon normal-to-roughness variance transfer in `water_material.wesl`), awaiting owner; (2) shore foam band artificial, near pure white, fixed width, 'offendingly ugly'; (3) shore damping wrong: water goes 100 % flat in the last centimetres; want swash (water moving up and down at the shore), wavelets over the first ~20 m rising gradually to full open-sea waves; (4) unsure wave height follows the weather (spec: h0 blend from WindState; verify); (5) no whitecaps on wave crests (spec: Jacobian foam, not visible); (6) owner asks for crest subsurface scattering (light through wave tips). (2)-(6) Phase 4.
Look for: waves read as one sea (swell + chop) and move; sand visible through shallow water, colour deepening
offshore; a thin contact-foam line where water meets sand, rocks, piers and hulls; sun glitter widening with distance,
no sparkle noise; far water hazed like the land (aerial perspective, morning froxel fog); no square seams, cracks or
steps (clipmap rings) and no gap at the horizon; a sunset path on the water; at night moon glints, sea not black.
Known: reflections are the environment map only (SSPR/probe at W4), no shore wave damping yet (W3), the water may read
too milky turquoise (W1 placeholder optics, tuned at W3), whitecaps at storm winds untuned.
- Owner 2026-10-30 (`scene wa-seyda-noon`): distant moiré gone (fixed). Still missing: rain ripples on the water and
  ripples from moving bodies (Phase 4 water polish / PR2 splashes).
- Owner 2026-11-12 (Seyda Neen thunderstorm): (2) shore foam still bad, (3) water fully flat next to the shore: wants
  wavelets from the normals even where vertex displacement stops (fix W-SHORE, check WA-4). Code: the shading normal uses the same shore scales as
  the displacement (`water_material.wesl:207-209`, `shore_scales` chop -> 0 at the line, `water_common.wesl:52`). Rain
  goes over the water but makes no ripples; floating or wading bodies make none either.

### WA-2: Shore and region optics, W3 (`scene wa-seyda-noon`, `wa-bittercoast`, `wa-vivec-waterfront`, `wa-sunset-sea`, `wa-night-moons`)

Status: **region colour confirmed by owner (2026-10-18)**: muddy water at Seyda Neen, bluish toward Suran.
**Unfinished (owner 2026-10-18):** at `wa-vivec-waterfront` the shore foam is a uniform white band everywhere
(not thin and broken); at `wa-sunset-sea` the swell is very small, even with `--water-wind 14` and `20`. Parked:
no more work on these now (owner); pick up with the foam/shore and weather-driven waves work (SU1, WE3). Shots: `shots/w3/` (compare with `shots/w2/`).
Addresses the owner's 6a notes: water no longer milky turquoise (body colour sized like real backscatter, 2-5 %);
colour by region from the cell map (Seyda Neen / Bitter Coast swamp olive-brown, Ascadian lagoons teal, open Inner Sea
deep blue, ash grey-brown, the north steel blue; ≈ 117 m blend between cells); shore foam per region and fainter; waves
calm toward shores and in enclosed water (`water.shore`: signed shore distance + openness, baked at start in ~0.5 s).
Look for: the hue changes between regions without a visible seam; swamp water murky and calm near Seyda Neen; the
shore line is a thin broken foam band, not a white outline; swell dies on beaches, open sea keeps it; no water drawn
under land. Known: from above (`wa-bittercoast`) the swamp reads grey (sky reflection dominates at that angle; SSPR at
W4); at night the water reads lighter than the land (env-map reflection, W4); the shore foam band shape is still the
generic travelling band (wet sand band waits for SU1); waves by weather are WE3.



### WA-5: Gerstner shore waves (W-GERSTNER; `scene wa-seyda-noon`, `wa-bittercoast`; A/B `--off shorewaves`)

Owner 2026-11-12 (`scene wa-seyda-noon`): hard to judge, the waves are never big; asked whether waves follow the weather.
They don't yet: the ocean wind is a fixed 7 m/s scaffold (`mw_environment_bevy/src/water.rs:72` `DEFAULT_WIND`, WA-1 item 4),
and near the shore the 1:20 stand-in slope caps breakers at ~0.15-0.18 m. Owner 2026-11-12 (`--water-wind 14`, then `30`): the open sea responds
and looks nice at 30 (wants whitecap foam on crests, and contact foam around objects reworked); the Gerstner shore waves
are not visible at all (owner suspects the damping). Status: failed so far (not visible); diagnosis W-GERSTNER-DIAG. Status: awaiting owner. Kind: real game locations, High preset, the scenes' own time and weather; windy variant `--water-wind 14`.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-seyda-noon`, then `scene wa-bittercoast`, then `scene wa-seyda-noon --water-wind 14`;
A/B: the same with `--off shorewaves` (the FFT alone fades to flat at the shore). Answers WA-1 swash wish.
Look for: waves rolling in parallel to the beach and washing up and back over the sand (a few metres of run-up, faster up
than down), rising from ripples at the waterline to the open swell over the last ~40 m, crests bending and sets varying
along the shore, foam riding the breaking crests; stronger swash with `--water-wind 14`. Bad: conveyor-belt regularity,
loops or spikes on crests, a seam where they meet the FFT swell, smearing when the camera moves (motion vectors), water
showing through the beach behind the swash, W-SHORE ripples gone.
Fix W-GERSTNER-DEPTH (2026-11-13): the shore waves shoal over the real bed slope baked from `LAND` (was a 1:20 proxy that
capped crests at ≤ 0.19 m). Rerun `scene wa-seyda-noon`, then `--water-wind 14` and `--water-wind 30`, then `scene wa-bittercoast`;
A/B each with `--off shoredepth` (the old proxy). Log line to check: `water: shore bed slope in the wave band p10 .. p50 .. p90 ..`.
Look for: visible crests rolling in (tens of cm at 14 m/s, more on steep shores, gentler on flats), longer shallow wavelengths
(~20-30 m), swash several times stronger on steep beaches. Bad: water flooding over the beach far past the waterline (storm
swash reaches ±2 m on β 0.2 at 30 m/s), crest loops/spikes, crests kinking where the bed changes. Status: awaiting owner.
- Owner 2026-11-15 (`scene wa-seyda-noon --water-wind 14`, after W-GERSTNER-DEPTH): shore waves are there now but faint, a little bulge, not a shore-wave shape; crests do not bend; open-sea waves small even at 14 m/s (owner: too little wind or a wrong sim factor; compare the 2026-11-12 "nice at 30"); contact foam on terrain/objects still looks terrible (WA-1 foam item); FPS very low in this scene (not measured: needs a `--bench` run before any guess); no crash. Status: partial.

### WA-6: The sea follows the weather (W-WIND; `scene wa-seyda-noon`; A/B `--off seawind`)

Status: partial (owner 2026-11-13, `scene wa-seyda-noon`, clear -> thunderstorm over BRP, clock running): the change is too tame to
  see, "waves are still super tame" in a storm (wind map 0-1 -> 1-15 m/s; `--water-wind 30` looked nice, so storms need a
  stronger sea state, or a scale problem). New bug: a white band animated toward the shore in the calmest water
  (rivers, lakes): the shore foam / shore-wave bands are not gated off for enclosed water.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-seyda-noon`; then `bevyrrowind/set {"weather":"thunderstorm","transition_hours":0.2}`
(add `"time_scale":120` to see it sooner), wait ~1-2 min, then `bevyrrowind/set {"weather":"clear","transition_hours":0.2}`.
The sea lags the weather by design (30 s low-pass + 6 s steps). A/B: the same with `--off seawind` (fixed 7 m/s sea).
Look for: a calm, small-waved sea in clear weather; the sea roughening smoothly into the storm (longer, higher swell,
more whitecaps, stronger shore swash) and calming back the same way. Bad: a pop or a re-roll of the wave pattern at any
moment, waves jumping at the shore, floating things (CPU water) bobbing out of step with the drawn waves.
- Owner 2026-11-15 (repeated): the white bands on inland water shores (rivers, lakes) are still there.

### WA-7: Water chain gated by visible water (CW-10a; `view "Balmora"`; switch `water.gate.visible`)

Status: awaiting owner (built 2026-11-17, cw10a-water; not measured).
- Owner 2026-11-17 (dev build, `set water.gate.visible on`): nothing broke, no visible change (expected: it only skips passes). The
  F3 GPU water-pass numbers could not be read: the F3 panel shows no GPU data at all (logged, rendering). Status: look
  confirmed (no regression); perf not seen.
Launch: release build, `bash bevyrrowind/tools/owner_launch.sh view "Balmora"` at noon, F3 GPU passes open. In a street
facing away from the Odai: note `water_velocity`, `water_sspr`, `water_snapshot`, then `set water.gate.visible on`: they should
drop to ~0 (a small `water_gate` probe appears; `water_fft` stays unless you look at the sky or straight down).
Then walk to the river bank: all passes back, same values as off. Turn toward and away from the water repeatedly, and walk
out of a street onto the bank. Look for: no pop, flicker or one-frame flat/frozen water when it comes into view; reflections
(SSPR) and refraction valid on the first frame; no smear behind waves (DLSS motion) on re-entry; foam unchanged. A/B: `set water.gate.visible off`.

### WA-8: Shore foam follows the wave energy, none on calm inland water (W-FOAM-GATE; `view "Balmora"`, `scene wa-seyda-noon`)

Status: awaiting owner (built 2026-11-17, water-inland). Fixes the WA-6 white band on rivers and lakes.
Launch: `bash bevyrrowind/tools/owner_launch.sh view "Balmora"` (the Odai banks at noon), then `scene wa-seyda-noon`.
Look for: on the Odai and inland pools no white band creeping toward the bank; the largest lakes at most a faint band; on the
Seyda Neen beach the band still rides the breaking crests and pulses with the sets (a little weaker than before on small
sets: if too weak, `ShoreSettings::foam_full_breaking` 0.6 goes down). Contact foam and the band's look are unchanged
(the surf + foam rework comes after the research pass).

### WA-9: Surf: breaker foam (SF-1) and breaking wave shape (SF-2) (`scene wa-seyda-noon --water-wind 14`; A/B `--off surffoam`, `--off surfskew`)

Status: failed (owner 2026-11-17, profiling build, `--water-wind 14`): (1) no surf, the water rises and falls gently with a Gerstner bulge (Seyda Neen likely too gentle: SF-2b + a steeper test beach); (2) no patchy breaking seen; (3) foam "frankly quite bad": looks painted, wrong scale; no turquoise glow seen; Seyda Neen water reads murky green; (4) no wet sand trace at the waterline (the swash lace is on the water; the terrain wet band is not built); (5) contact foam = the painted, wrong-scale one. Owner: "I have seen projects doing foam quite well": research the foam LOOK (textured foam), not only where it is born.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-seyda-noon --water-wind 14`, then `--water-wind 30`; A/B the same with `--off surffoam,surfskew`.
Look for: waves steepening with a forward-leaning front as they come in, breaking in patches (not one ruler line), dense white foam on the breaking crest fading behind it into lace with holes, aged foam greyish and see-through, a faint turquoise glow under the breaking crest; lacy foam at the waterline on the uprush; thin foam lines (not halos) at rocks and piers. Bad: white paint bands, foam that slides over still water, spikes or loops at the crest, shimmering lace far away.
Known: on the gentle 1:20 parts the waves stay small (they are faded where they break; SF-2b next).

### WA-10: Storm sea, underwater post, rain rings (W-SEASTATE, U3, R1; `scene wa-seyda-noon --weather thunderstorm`, profiling build)

Status: failed (owner 2026-11-17, first launch): (1) storm sea still not big, "definitely not 2 m"; (2) no rain rings on the
water at all; (3) rain falls underwater; (4) underwater far too murky: visibility a few tens of cm; (5) a gap between the
head going under and the effect starting (Split state draws nothing until all near-plane corners are under; U4 not built);
(6) no waterline "middle line" (U4, expected, owner wants it). Next: one read-only diagnosis of 1-4, then fixes + U4.
Recheck (owner 2026-11-17 22:15, fixes in): rain rings visible (the first launch may have been hidden by wavelets); no rain
underwater, pass. Colour regression: the Bitter Coast fix made the sea bluer, but murky green is right for Seyda Neen (bluer
elsewhere, as before); only the visibility range was wrong. Next: give Bitter Coast its green tint back with coastal
visibility. Storm sea still too meek, with no big crest foam and no sea spray: that goes to a separate storm-sea session
inspired by Sea of Thieves. Open: U4 waterline.

### WA-11: Waterline through the lens (U4a-d, U2; `scene wa-waterline`, `superfargoth/docs/specs/water-underwater.md`)

Status: soft line U4e PASSED (owner 2026-12-16: "waterline is confirmed", width 0.019, dark stripe 0.35, rim 0.22 are the defaults; no fog gap seen in this
scene). Questions 1, 2 and 4 and the storm launch were not answered one by one. The scene's panel (Insert) switches "soft line (new)" and
"thin bright line (before)", with its width, dark stripe and rim as sliders.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-waterline` (Seyda Neen dock end, noon, clear; free camera 0.1 m
over the sea, 5.7 m of water under it), later the same with `--weather thunderstorm` (no live weather switch).
Do: fly the free camera (Space up, Ctrl down) slowly down through the surface, hold it half in, pitch up and down; look
straight up from 1-2 m under. Then F11 (the player drops in) and Tab for third person: orbit the camera through the
surface. Toggle: Ctrl+F3 Features panel, Water: "Waterline" and "Water surface from below" (the row shows on/off).
Yes/no: (1) half in, does one line follow the passing waves (no whole-screen fog flip, no straight line)? (2) is the fog
only below that line (no haze band above it, no second fog layer below)? (3) a soft line, no hard white one? (4) from
below, a bright Snell's window overhead and the water's colour mirrored outside it?
Reachable: app `scenes::waterline_reach_tests` `wa_waterline_camera_drives_the_waterline_in_calm_and_storm` (`--ignored`,
needs the install): this camera over real `LAND`, the weathers' winds from the records, the drive is Waterline on 1200 of
1200 frames, clear (Hs 0.46 m, band 0.86 m) and thunderstorm (Hs 2.27 m, band 4.01 m); the switches: `mw_environment_bevy`
`waterline_switch_registered_and_live`, `below_switch_registered_and_live`. Not proven headless: the picture itself.
Bad: the whole screen fogging at once, a dark or flickering rim, the line smearing or ghosting as waves pass (DLSS),
haze painted over the underwater part.

### WA-12: Lens droplets after surfacing (W-LENS; `scene wa-waterline`)

Status: awaiting owner (built 2026-11-28, `wt/buoyancy`; same launch as WA-11, can share the sitting).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-waterline` (Seyda Neen dock end, noon, clear; free camera 0.1 m
over the sea). Toggle: Ctrl+F3 Features panel, Water: "Lens droplets" (the row shows on/off).
Do: fly the free camera (Ctrl down) ~1.5 m under, stay ~2 s, come up (Space) ~1.5 m over and hold still; then a quick
dip in and out; then come up only half way and hold. Again in third person (F11 + Tab, orbit through the surface).
Yes/no: (1) after 2 s under, drops on the lens that run down in streaks and clear one by one, gone in ~4 s? (2) fewer
drops after the quick dip, gone sooner? (3) the image bent and slightly blurred through each drop (not a flat tint)?
(4) half in, no drops below the waterline?
Reachable: app `scenes::waterline_reach_tests` `wa_waterline_camera_wets_the_lens_on_surfacing` (`--ignored`, needs the
install): this camera on the real clear sea, flown 1.5 m under and back up frame by frame (64 fps, game hysteresis), the
medium gives one dive and one surfacing cue, the lens is fully wet after 2 s under, `min_wet` 0.3 after 0.1 s, and dry
after wet x 4 s; the switch: `mw_environment_bevy` `lens_switch_and_tunables_live`. Not proven headless: the picture.
Bad: a uniform blur or tint, drops that pop off together, drops sliding upward or sideways, a visible grid pattern,
drops still there after ~5 s, any hitch when they start.

### WA-13: Generated river without sea waves, bank shear, joins (FL-1, FL-2; joins after FL-4b; `superfargoth/docs/specs/water-bodies.md`)

Status: joins part awaiting owner (FL-4b, 2026-11-26, below); flow parts planned (after FL-1, FL-2).
Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w" --hour 12 --camera -213,+3,3035,-282,+0,3111`
(guide river 55 entering lake 161, clear; the TN-2 "Odai 2.0" camera used before 2026-11-26 has no guide river: it is a
sea-level arm); A/B `--off waterflowtex` (today's FFT ripples), later `--off flowfield`.
Do: stand on the bank, then a bridge looking downstream; walk to a confluence and to where the river enters a lake.
Look for: streaks drifting downstream at the water's speed, no waves running in random directions, slower calmer water
at the banks than mid-channel, smoother water on fast reaches with white only where it is fastest; at joins the
tributary dissolving into the main river or lake with no hard edge or doubled ripples.
Bad: shimmering in place, a conveyor belt (banks as fast as the middle), pulsing every ~2 s, a seam or a straight cut
where two waters meet, the lake ripples stopping at a line.

**Joins part (FL-4b): one scene with a live A/B, awaiting owner.**
Launch: `bash bevyrrowind/tools/owner_launch.sh scene river-join-ab` (x10hs-b2w, clear, 12:00; camera 14 m above the
bank of guide river 6, 11.5 m wide, 30 m before it enters lake 33. From `water.json`: the river's last 32.5 m lie in
the lake at its level, 317.76 m; mixing zone 28.8 m = 2.5 widths; water 0.5-0.7 m deep; lake link 60 runs on from
the mouth across the lake). Tab switches `water.join.fade`: A = 1 "river fades into the lake (new)", B = 0 "river
ends hard (before)"; one line on screen names the arm.
Proof log lines: `worldgen water joins: 99 river ends: 36 lake, ...` at start; one `[A/B]` line per Tab.
Yes/no: (1) in A, looking down the river into the lake: does the river's water give way to the lake's gradually,
with no straight cut across the mouth? (2) in A, is the lake one clean sheet past the mouth (B shows a river-wide
stripe running on across the lake)? (3) in A, standing still: is the fade zone free of sparkle, crawling or a dot
pattern? (4) from 30 m up over the mouth: still no seam in A?
Known, not part of this check: no carved bed (wade-deep river). Since FL-4c the fade runs on along the lake link
where a river stops at the lake's edge: 22 of this world's 23 river mouths into a lake since the 13 basin lakes got
their lake link (`water.json` rerun 2026-11-27, 99 records: the 86 before, unchanged, + 13 links; heights unchanged);
the last one (river 50) fades fully on its own 27.7 m in the lake.

### WA-14: Waterfall (FL-6b; `world:` x10s-b2w)

Status: planned (after FL-6b).
Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10s-b2w" --hour 12` with the
camera FL-6b writes for the largest fall within 3 km of Balmora 2.0 (scene `wa-river-fall`, registered by that slice);
then `--hour 18` and `--weather overcast`; A/B `--off waterfalls`.
Do: look at the fall from 200 m, walk to the plunge pool, stand beside the curtain, look up.
Look for: a curtain falling from the lip (no sloped ramp of flat water), streaks accelerating downward, aerated white
growing with the drop, a foam ring at the foot spreading on the pool, soft mist near the base that thins with distance.
Bad: a static sheet, upward or sideways streaks, a gap between curtain and lip or pool, mist as hard-edged cards, a
fall popping in or out while walking, a frame hitch near it.

### WA-15: Wading rings and a short wake (FL-7, after R2/R3; `world:` x10s-b2w)

Status: planned (after FL-7).
Launch: same as WA-13 (river 55 into lake 161, noon, clear); A/B `--off wadewake`, `--off ripples`.
Do: third person, wade knee-deep across the river, stop mid-stream, walk upstream, then into a still lake edge.
Look for: rings around the legs while moving and small ones while standing, a short trail drifting downstream and
fading in ~1.5 s, none drifting in the still lake (rings only); the river's own streaks unchanged around the legs.
Bad: rings frozen in place on a flowing river, a long V like a boat wake, the river's streaks bending round the
character, rings far from the legs, any flicker at the grid's edge.

### WA-16: The player swims; rivers carry (FL-5c; `world:` x10hs-b2w, river 55 into lake 161)

Status: awaiting owner (rebuilt 2026-11-26, worldgen-9: the rule now reaches the player's body).
Launch: `bash bevyrrowind/tools/owner_launch.sh view "world:C:/cargo-target/scrib/worldgen/x10hs-b2w" --hour 12 --camera -213,+3,3035,-282,+0,3111`
(on the bank of guide river 55, 13 m wide, 80 m before it enters lake 161: level 134.3 m, 140 ha, 4 m deep 20 m from the
mouth). F11 walks the player.
Proof log line (once the player floats): `swim: body <entity> starts swimming (water 1.6x m above its feet, current ... m/s)`,
and `swim: body <entity> stops swimming` back in the shallows.
Do: walk down the river into the lake until you float, hold still, swim back to the shore.
Yes/no: (1) does walking turn into swimming at about neck depth, and back to walking in the shallows, without popping
between the two? (2) in the lake, do you float at the surface without drifting? (3) can you swim in every direction and
climb out on the shore?
Known, not part of this check: the river is 0.6 m deep (no carved bed yet), so you wade it and its push is about
0.2 m/s; strokes are still the walk animation, no dive, no breath (ROADMAP 3.6).
Bad: walking on the lake bed under water, popping between swim and walk, drift in the still lake.
History: 2026-11-26 FAIL on the first build: "none of that no. rivers are still flat ribbons over the landscape too".
Causes (`.sessions/out/worldgen-9-wa16-diagnosis.md`): the swim system only moved NPC `Mover`s, the player's
`ActionBody` never (fixed); the old camera ("Odai 2.0 reach", `x10s-b2w`) is a sea-level arm with no guide river within
2.4 km; guide rivers lie 0.6 m above uncarved ground (bed carve: ROADMAP `[p]` "generated rivers refactor").

### WA-17: Things float on the sea (buoyancy BY-6; `scene wa-seyda-noon`)

Status: awaiting owner (built 2026-11-27, `wt/buoyancy`).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-seyda-noon` (Seyda Neen coast, noon; free camera over the sea).
Do: press V a few times toward the water: each throws a 3 kg ball (density ~410 kg/m3) that lands in the sea. Watch them
for half a minute. Optional: grab a light item with the left mouse, throw it in with V.
Yes/no: (1) do the balls float, riding up and down with the waves, about half under? (2) is the motion smooth, with no
shaking, popping or sudden spins? (3) do they drift only slowly (no skating away)?
Reachable: `mw_environment_bevy` `float_tests` (`a_thrown_ball_floats_at_its_mass`: the `throw_ball` body gets a floater
and floats; items at their record density). Not proven headless: the real sea at this camera and the item carry path
(need the install). A/B: dev tunables panel `buoyancy.enabled` off = they sink.
Bad: balls sinking or sitting on top of the water, jitter on the waves, items in the sea that never moved now floating.
Corpses (BY-7/BY-7b, death ragdolls sink by default since 2026-11-29): not asked here. Proven headless on the fixture biped (`float_tests`
`a_corpse_dropped_in_deep_water...`), but no reachable corpse in this scene is proven: Delirium takes human deaths (its
own physics, no floating), and a creature with a ragdoll killed by the water needs the install's records and bake.

### WA-18: Swimming at the Seyda Neen docks (swimming.md SW-1..SW-12; `scene wa-seyda-swim`)

Status: awaiting owner (built 2026-11-28, `wt/buoyancy`).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-seyda-swim` (noon, clear; eye just over the sea 3 m off
`ex_de_docks_center`, facing its lowest lip, +0.42 m over the water). Press F11: the player drops in at the eye and swims.
Do: swim about; hold Ctrl to dive, Space to rise, then let go under water; stay down past the breath bar (20 s) and
lose some health; come up, swim to the dock and press Space + forward at the lip. Then the console:
`player->AddItem p_swift_swim_e 1` (and `p_water_breathing_s`), drink it from the inventory (I), swim again.
Yes/no: (1) do Ctrl / Space dive and rise, and does letting go float you back up? (2) does a teal breath bar show under
water, and does drowning hurt once it is empty? (3) does Space + forward at the dock lip climb you out? (4) after the
Swift Swim potion, are strokes clearly faster (and with Water Breathing, no drowning)?
Reachable: `mw_exterior_bevy` `swim_reach_tests` `seyda_neen_docks_are_swimmable_and_climbable` (real cells, bake and
`fSwimHeightScale`: the sea swims the player here, ~53 climb-out `Mantle`s, this camera) and `mw_effects/tests/real_install.rs`
`swimming_potions_reach_their_magnitude_stats` (both `--ignored`, need the install); console `AddItem` reaches the
loadout (`mw_devtools_bevy` `mwscript_lines_run_on_the_player...`), drinking runs `mw_rpg_bevy` `item_use`, the stats
drive `breath_tests` / `swift_swim_tests`. Not proven headless: the swim clips play (graph flag only, SW-6; WA-16 saw none).
Bad: walking on the bed, popping between swim and walk, no way back up, the bar never showing, no climb at the lip.

### WA-19: Caustics on the shallow bed (U5c, U5d; `scene wa-caustics`, `superfargoth/docs/specs/water-caustics.md`)

Status: confirmed by owner 2026-11-29 at noon, clear, High ("superb"; 1, 3, 4 yes; 2 good apart from the speed: BG-92). Storm and dusk set live in the same window over BRP (bevyrrowind/set weather, hour): thunderstorm = "super subtle" (owner: expected), 18:30 clear = basically none (fades as asked). Needed the BG-81 fix (the shader never loaded before e3f511af). Waterline note in BG-87.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-caustics` (Seyda Neen docks, noon, clear; free camera 3.2 m over the
west edge of `ex_de_docks_center`, looking 27 deg down at the 1-2 m shelf beside it). Then the same with
`--weather thunderstorm` and with `--hour 18.5` (dusk, sun 11 deg up): two more launches (no live weather or hour switch).
Do: look at the bed beside the docks, then Ctrl down ~1 m under the surface and look at the same bed; pan toward the
docks' pilings and their shadow. Toggle: Ctrl+F3 Features panel, Water: "Caustics under the water" (the row shows on/off).
Yes/no: (1) bright moving light lines on the bed that follow the waves, from above and from under? (2) strength right
in calm (clear) vs storm (choppier: finer, stronger where the sun gets through), and fading at dusk? (3) none in the
docks' shadow? (4) no shimmer or crawling on the far bed?
Reachable: app `scenes::caustics_reach_tests` `wa_caustics_scene_reaches_the_caustics` (`--ignored`, needs the install):
this camera's body is the ocean at the eye and 1 m under it (2.1 m of water there), High rasters 4 planes of 256^2, the
view ray meets real `LAND` 1.8 m deep 11 m away (depth and view fades 1.0), the shore-baked optics there are coastal
(caustics 1.0), the sun is up and the shadowed key light at noon (68 deg) and 18:30 (11 deg) on `view`'s day 172; the
switch: `mw_environment_bevy` `caustics_switch_and_tunables_live`. Not proven headless: the storm's direct share
(overcast may leave little sun to focus), the docks' CSM shadow, the bed's texture, the picture.
Bad: a static or tiled pattern, caustics on dry sand or above the water, a hard line where they fade, light inside the
docks' shadow, flicker as the camera moves (DLSS).

### WA-20: Underwater light shafts (U6a-c; `scene wa-shafts`, `superfargoth/docs/specs/water-shafts.md`)

Status: confirmed by owner 2026-11-29 on High ("super nice, very pretty"; 1 yes, 3 yes: no shafts in the hull and dock shadow; 4 open: the switch changes the whole water, off foggier and greener: owner asked which is right). Follow-ups BG-91 grain, BG-92 caustics too fast, BG-93 no clouds under water. The scene now forces --quality high (it ran on the saved Medium first: no shafts).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-shafts` (Seyda Neen, noon, clear; free camera 4.5 m under the
sea just north of the ship moored at the docks, looking south toward the sun and 10 deg up into the hull's shadow; the
docks are on the right, 11 m west). High preset (Low/Medium draw no shafts volume).
Do: look toward the sun, then slowly down to the bed, then turn right to the docks and their pilings.
Toggle: Ctrl+F3 Features panel, Water: "Underwater light shafts" (the row shows on/off).
Yes/no: (1) beams of sunlight through the water that follow the waves, without smearing when you turn? (2) they line up
with the caustics on the bed? (3) they stop in the hull's and the docks' shadow (dark columns under them)? (4) looking
down and away from the sun, the water is no darker than with the switch off?
Reachable: app `scenes::shafts_reach_tests` `wa_shafts_scene_reaches_the_shafts` (`--ignored`, needs the install): Under
on all 1200 frames of 2 min of clear-sea waves (Hs 0.46 m; 9.2 m of water there), High volume 160x90x48, switch on by
default, the lens's optics `coastal` (phase_g 0.80), sun 68 deg up and the shadowed key light at noon on day 172, open
water above and no mesh within 1.5 m; on the real meshes (sun ray vs triangles, inside cascade 2's 26.8 m) the view
ray is 47 samples lit and 46 in `ex_de_ship`'s shadow, turned to the docks 70 lit and 11 in `ex_de_docks_end`'s; the
switch: `mw_environment_bevy` `shafts_switch_and_tunables_live`. Not proven headless: the picture, alpha cut-outs.
Bad: beams that swim or ghost behind the camera (history), light inside the hull's shadow, a seam at 64 m (the volume's
far end), the down view darker with shafts on (then lower the body's `phase_g`, spec U6 "Apply").
Also (U3-T, 2026-11-29): launched with `--hour 18.5` (same scene), the beams are dimmer and orange like the low sun above, not
white.

### WA-21: Swimming in a flooded interior (IP-1..IP-3; `scene wa-interior-swim`, `bevyrrowind/docs/specs/water-adapter.md` "Interiors")

Status: confirmed by owner 2026-11-29 (1-4 yes; dark water expected in a dark cell). Follow-ups: BG-88 no climbing onto ledges from the water, BG-89 an NPC walks onto the canal water and gets stuck, BG-90 no damage or drowning overlay.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-interior-swim` (Vivec, Foreign Quarter Underworks; camera on
the arrival marker of the cell's door, on the walkway 0.23 m over the water, looking east at the canal 2 m away). A real
location (the in-context check): flooded interiors exist only in the game's cells.
Do: F11 (walk the player; it spawns on that marker), walk east into the canal, dive, swim back and climb out on the
walkway, then stay under ~20 s.
Yes/no: (1) you float and swim at the water's surface? (2) diving fogs the view in the cell's murky colour, not the sea's
blue-green? (3) you can surface and climb out where the water meets the walkway? (4) staying under, the breath runs out
(then health drops)?
Reachable: app `scenes::interior_swim_reach_tests` `wa_interior_swim_scene_reaches_deep_water` (`--ignored`, needs the
install): 237 flooded interiors, 26 with a dry door arrival and swimmable water (>= 2 m deep, >= 2 m of air over it, on
the cell's visible meshes) within 10 m; here 402 points within 10 m of the eye, the nearest 2.0 m east, deepest 4.34 m
(7.0 m of air); the cell's still pool answers the CPU query at the level 0.00 m (IP-1 `add_interiors`); swim, breath and
the camera medium on that pool: `mw_environment_bevy` `a_flooded_interior_swims`, `breath_drains_under_a_flooded_interior`,
`interior_pool_in_the_query`. Not proven headless: the walk from the marker into the water (distance only), climbing out
(the collision at the edge), the fog colour, the picture.
Bad: walking on the water or through it to the canal bed, the view staying clear under, sea-coloured fog indoors.

### WA-22: Water Walking in the water lab (WW-1, WW-2, WL-2; `scene level-water`, `superfargoth/docs/specs/swimming.md` "Water Walking")

Status: confirmed by owner 2026-11-29 (all four yes; "works perfectly"). Follow-up BG-86: the swimmer floats too high.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-water` (the water lab, 12:00 clear; camera `shore` over the
dry deck looking east at the pool; the one bottom line reads `N: Water Walking OFF`).
Do: F11 (the player drops onto the deck), N (the line says ON), walk east off the deck onto the water and out to the
middle; N (OFF) there; swim north under the low roof, N, then swim out from under it.
Yes/no: (1) with ON you walk on the water off the deck, not into it? (2) N (OFF) on the water: you drop in and swim?
(3) swimming in open water, N (ON): you are lifted onto the surface at once? (4) under the roof N does not lift you
(you stay swimming), and once out from under it you are lifted?
Reachable: `mw_exterior_bevy` `level::water_lab::tests` `the_lab_key_toggles_water_walking` (N lands the game's
`WaterWalking` on the player's sheet, `StatOwner::Player(HOST_KEY)`, and ends it; the line says ON then OFF) and
`water_lab_depths` (deck within step_down of the water, floor past the 3.42 m refusal, roof under a standing head and
over a swimmer's); `a_wet_level_gets_a_pool` (the level is a CPU pool); the walk/lift/drop rule on that pool:
`mw_environment_bevy` `water_walking_keeps_a_walker_on_the_surface`, `water_walking_lifts_a_swimmer`,
`water_walking_ends_in_the_water`, `a_blocked_wader_swims`; the real install carries it (`water_walking_is_reachable`,
`--ignored`: p_water_walking_s). Not proven headless: the full game app's player sheet in a level (the same owner the
potions use), the step off the deck's edge, the picture. Waves: none here (still water), later at Seyda Neen.
Bad: sinking with ON, standing in mid-air or jittering on the surface, being pushed into the roof, no change on N.

### WA-23: Wading slows you down (WD-1a, WD-1b, WL-2; `scene level-water`, `superfargoth/docs/specs/swimming.md` "Wading")

Status: confirmed by owner 2026-11-29 (all four yes). Follow-up BG-86: at the surface the waterline is at the belly, should be near the shoulders. Same launch as WA-22, one sitting: do this one first, with
Water Walking OFF (the bottom line reads `N: Water Walking OFF`; leave N alone).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-water` (12:00 clear, camera `shore` behind the spawn on the
dry deck, facing east). Do: F11, then run (and once walk, once sprint) east off the deck straight down the 6 m wide ramp
into the pool until you swim (1.62 m of water, 8.3 m along it), then swim back up the ramp and walk out.
Expected numbers (game swim entry 0.9 h): knee deep ~0.93 of land speed, hip ~0.75, 0.5 at the swim entry = the stroke.
Yes/no: (1) you slow down gradually as the water gets deeper (no slowdown at the ankles)? (2) no jolt or stutter in speed
where wading turns into swimming? (3) walking out up the ramp you speed up again, never stuck? (4) the legs' animation
slows with you (no running in place)?
Reachable: `mw_exterior_bevy` `level::water_lab::tests` `water_lab_depths` (the ramp reaches 0.5 m, 1.0 m and the
1.62 m swim entry) and `a_wet_level_gets_a_pool` (the lab is a CPU pool); `mw_environment_bevy` `wading_tests`
`a_wader_slows_by_depth` (a mover on floors 0.2-1.0 m deep in a pool slows by the rule), `the_players_body_gets_the_drag`
(the player's `ActionBody` gets it through `swim_bodies`), `a_swimmer_gets_no_drag_and_leaving_clears_it`;
`sf_controller` `water_drag_slows_a_walker`. Not proven headless: the full game app's player in the level walking the
sloped ramp, the gait animation following the planar speed, the feel.
Bad: full speed until the swim, a sudden drop or jump in speed, stuck on the ramp, legs running at land speed.

### WA-24: Particles under the water take its fog (WT-4b, WT-5; `scene level-water-fog`, `superfargoth/docs/specs/water-translucents.md`)

Status: confirmed by owner 2026-11-29 (1-4 yes). Follow-up BG-87: the waterline looks "a bit wonky" from the camera at the surface. Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-water-fog`
(12:00 clear, camera `bubbles` 2 m under the pool's surface past the ramp's foot, looking east). Two bubble emitters
stand on the floor 4 and 14 m ahead (the dock wall behind the far one); a tiki torch burns on the dock above the surface.
Tab switches A (particles in the water's fog, new) / B (in the air's fog, before); one line on screen names the live arm.
Do: look in A, Tab to B and back; then F11 (player at the camera) and swim up until the camera sits at the waterline,
looking toward the torch on the dock.
Yes/no: (1) in A, do the far bubbles fade into the murk like the dock wall behind them (in B they stay too clear)?
(2) do the near bubbles stay readable in A? (3) no bright halo of fog light around the bubbles in A? (4) at the
waterline, does the torch's flame above the surface keep the air's look (no water tint on it)?
Reachable: `mw_exterior_bevy` `level::water_lab::tests::the_lab_translucents_resolve_on_the_install` (real install:
the three props resolve, each mesh carries a particle emitter, bubbles wholly under the water, torch above) and
`a_wet_level_gets_a_pool` (the lab answers the CPU water query the camera medium reads); `sf_water_bevy` `medium_tests`
`the_extract_writes_the_view_medium_of_the_post_camera` (a camera under a pool gets WHOLE, at the waterline PLANE, off
NONE); `mw_assets` `particle_shader_compiles_per_preset` (the particle shader links the view medium); app
`the_water_lab_scene_is_registered` (scene, camera under the water, Tab on `water.translucent_fog.enabled`). Not proven
headless: the full app's underwater post running on this level's pool and the particles drawing there; the bubbles'
particle rise (simulated live).
Bad: B and A look the same; bubbles glow through the murk; a halo; the torch tinted by the water.

### WA-25: Caustics drawn on half their planes a frame (U5-P; `scene wa-caustics`, `superfargoth/docs/specs/water-caustics.md` "As built U5-P")

Status: awaiting owner. Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-caustics` (WA-19's scene: Seyda Neen docks,
noon, clear, free camera 3.2 m over the west edge of `ex_de_docks_center` looking 27 deg down at the 1-2 m shelf).
Toggle: Ctrl+F3 Features panel, Water: "Caustics: every plane every frame" (the row shows on/off). On = every depth plane
redrawn each frame (as WA-19 was confirmed); off = half of them a frame, the others one frame old (saves GPU time).
Do: watch the bed from above for ~10 s with the row on, turn it off, watch again; then Ctrl down ~1 m under and repeat.
Yes/no: (1) off, does the pattern look the same as on (same sharpness, no doubled or ghosted lines)? (2) off, no stepping,
stutter or pulsing in the pattern's motion? (3) from under the surface, same answers?
Reachable: WA-19's `scenes::caustics_reach_tests` (the raster runs here on High, 4 planes); the switch:
`mw_environment_bevy` `caustics_switch_and_tunables_live` (registered, live, reaches the extracted frame);
`sf_water_bevy` `half_the_planes_round_robin_when_not_every_plane`. No lab level has an ocean bed yet, so this reuses
WA-19's proven view scene. Bad: off looks blurrier, doubled or jerkier than on.

### WA-55: Specks and bubbles under water (`water-below-life.md`, `fx.below.enabled`, 2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-source-sea`. Off in the game. Panel: "Under water", switch "Specks and bubbles".
- Do: jump into the pool under the fall, swim fast and slow, stay down until the breath bar is short; then the sea (cameras `under`, `under-fall`, `deep`).
- Questions: (1) Do the specks show that you move, without hiding what is ahead? (2) Do the bubbles alone tell that your air runs out? (3) Do the jump and the fall make a cloud like air in water?
- Reach: `source_sea_tests` (effects exist, panel binds), `below_fx_tests` (who breathes, how often). Status: awaiting owner.
### WA-50: A river from its spring to the sea (`water-falls-rapids.md` slice 1, 2026-12-25)
- Kind: test scene. Run: `bevyrrowind scene level-source-sea` (11:00, clear, camera `fall`). Rapids, a 9 m fall, a pool to dive in, a riffle, the mouth.
- Do: Insert, Go to camera `rapids`, `fall`, `riffle`, `mouth`, `under`; then dive in the pool under the fall and in the sea, look up.
- Questions: (1) One water from spring to sea, no gap, step or seam? (2) Do the rapids look like water over stones? (3) Can you dive in both?
- Reach: `source_sea_tests` (the water rests, one fall, the pool and the sea are deep enough). Status: awaiting owner.
### WA-49: Water in any shape at any height, a dry room under water (V1, V4, V5, 2026-12-25; passed 2026-12-26, old foam there: BG-656)
- Kind: test scene. Run: `bevyrrowind scene level-raised-water` (12:00, clear, camera `overview`). A pool 5 m up on a block, a chute from it into
  the basin, an orange room on the basin's floor with an open door.
- Do: walk up the stairs into the pool, down the chute, dive to the room, walk in. Insert: on / off, Go to camera.
- Questions: (1) Do you swim in the high pool, and does the chute carry you down? (2) In the room: do you stand, breathe and see clearly?
  (3) Does the water of pool and chute look like the basin's? Known: water outside the open door is not drawn as a wall (V3 and the spec).
- Log: `level: 2 water volumes, 1 dry rooms`, no `water: volume` warning. Status: awaiting owner.
### WA-51: A river foams round standing legs, not passed 2026-12-26 (BG-658, BG-659) (`scene level-wade-river`; superfargoth wading.md, `water.reactive.foam_current`)

Status: awaiting owner (built 2026-12-25; headless only, off in the game).
Built: a river, slow where wide and fast where narrow, one person standing in each; foam round who stands in a strong current. Runners' spray: `scene level-wade`.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-wade-river`. Panel (Insert): the foam (0 = as it was), from which current, ripples, cameras.
Questions: on the panel's check WA-51. Reachable: `mw_exterior_bevy` `level::wade_tests::the_fast_stretch_foams...`. Not proven: look, cost.

### WA-48: Legs that wade splash, timing and place passed, the look not, 2026-12-26 (BG-659) (`scene level-wade`; particles.md "Who asks", `fx.wading.enabled`)
### WA-53: Rain on the screen (`scene level-screen-rain`; screen-rain.md, `water.lens.rain.enabled`)

Status: awaiting owner (built 2026-12-25; headless only, no GPU has drawn it; off in the game).
Built: in heavy rain drops land near the edges of the picture, hold, let go and run down with a trail that thins. None in a drizzle, under a roof, or while you aim or fight.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-screen-rain`. You start in the yard in a thunderstorm; porch on the right, tower with stairs on the left.
Panel (Insert): switch, weather, cameras (yard, looking up, porch, its edge, tower), how many drops, clear middle, speed, trails, times.
Questions: on the panel's check WA-53.
Reachable: `mw_exterior_bevy` `level::screen_rain_tests::` (yard wet, porch dry, drizzle dry, gone while aiming, the panel binds). Not proven: look, cost, a fight.

### WA-48: Legs that wade splash (`scene level-wade`; particles.md "Who asks", `fx.wading.enabled`)

Status: awaiting owner (built 2026-12-25; headless only, off in the game).
Built: each foot that goes into shallow water or comes out throws a ring of drops, deeper legs throw water ahead of them, a wet foot drips.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-wade`. You start on the dry deck; the pool gets deeper toward the east, from ankle to chest.
Panel (Insert): "Legs splash", "Who jumps in splashes", "Ripples around people", "How many drops", cameras.
Questions: on the panel's check WA-48.
Reachable: `mw_exterior_bevy` `level::wade_tests::` (the level, its panel, its switches), `mw_environment_bevy` `wading::tests::` (feet ask). Not proven: look, cost.

### WA-54: The storm at sea (`scene level-open-sea-storm`; storm-sea.md D0 to D5, BG-325)

Status: awaiting owner (2026-12-25; built without a screen, never seen, cost not measured).
Built: the open sea under the thunderstorm's own sky, 15:00, sea wind 16 m/s, waves of about 5 m; the storm sea's switches on here, off in the game.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-open-sea-storm` (camera `storm`, 9 m over the water, into the wind and toward the sun).
Panel (Insert): the sea's wind (8, 16, 25), each part on / off, the storm's cover ("Cloud cover", lower = more gaps) and cloud speed (0 holds the gap still).
Questions: the kit's.
Reachable: `mw_exterior_bevy` `open_sea_storm_tests::`, `mw_environment_bevy` `the_storm_sea_scene_shows_sun_and_shade`.

### WA-47: Whitecaps on the open sea (`scene level-open-sea`; storm sea slice 1, BG-325, `water.whitecaps`)

Status: awaiting owner (built 2026-12-21; the GPU pass has run only headless, no look yet).
Built: the fold of the summed FFT cascades is found each frame on the GPU (`water_whitecaps.wesl`) and drawn as white caps over the carried foam, fading behind the crest; off in the game (the base mod's row), on in this scene. Deep water (80 m), no shore, clear weather, 10:00, wind 12 m/s.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-open-sea` (camera `low`, 3 m over the water).
Panel (Insert): Go to camera `low` / `high` (12 m); Whitecaps on / off (live); threshold; choppiness; the sea's wind (try 5, 12, 20, 30).
Questions: (1) Do white caps form on the crests where the swell folds and fade behind them? (2) With more wind do more crests break, with 0 do they stop? (3) Does the toggle take them away and bring them back at once?
Reachable: `mw_exterior_bevy` `open_sea_tests::` (level parses: sea, no land, no shore, seabed 80 m down, cameras at 3 m and 12 m; panel rows bind the game's catalog and the camera row is there; the scene sets whitecaps on, the game's row is off); `sf_water` `whitecaps` and `sf_water_bevy` `whitecap` (fold maths, pass runs headless). Not proven: the look, the cost.

### WA-46: Big seas reach the beach (`scene level-swash`; sea-state-into-square-2026-12-20.md slice 2, shore-sim.md)

Status: PARTIAL 2026-12-21 (run bw-owner-2026-12-21-143538, Medium, ~30-35 fps): (1) bigger with the switch on, "yeah but not by much"; (2) from above no line or jump, "all good"; (3) "no pop"; (4) at 30 m/s "nah still very tame but the waves at sea are also very small" (BG-325: the log said Hs 3.85 m expected). The rim itself passes; the height waits for BG-325.
Built (796ad258): the shore square's waves now come from the open sea's wind instead of a fixed 0.42 m swell: shoaled and bent toward the beach, capped where they break (about 1.5 m on this 2.2 m deep rim, so 12, 20 and 30 m/s all reach the cap). Outside the square the sea grows the same way toward its edge, so the two should meet. Not yet: the fade from the open sea into the square and foam on broken waves arriving (slice 3), whitecaps offshore (BG-325).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-swash` (camera `surf`).
Panel (Insert): "Waves at the rim come from the open sea" on / off (off = the old fixed swell); "The sea's wind outside the square" 12, 20, 30; Go to camera `surf`, `above`.
Questions: (1) Are the waves at the beach clearly bigger with the switch on than off? (2) From `above`, no line or jump where the square meets the open sea? (3) Changing the wind, does the surf change smoothly, no pop? (4) At 30 m/s, does it read as a rough surf zone?
Reachable: `sf_shore` `swell_tests::` (rim height per wind, cap), `sf_shore_bevy` `sea_drive_tests::` (GPU solver follows the wind, finite), `mw_exterior_bevy` `swash_lab_tests::` (panel row binds).

### WA-45: Sand inside the square = outside, and the river through it (`scene level-coast`; shore-sim.md C4, J5)

Status: PARTIAL 2026-12-21 (run bw-owner-2026-12-21-063814): (1) yes, no wet rectangle; (2) yes, the paleness snap is mostly gone, "but there's still a snap (change of mesh?)" (BG-346); (3) "almost": the river inside the square reacts strongly to the character (BG-349) and its tint differs at the square's edge (BG-350, screenshot ShareX 2026-12/bevyrrowind_M8tXp9gBQM.jpg). Also: no foam on the wave tips, waves never aggressive at wind 30 (BG-325); the whole scene feels heavy (perf pass at the end).
Built (after WA-44 failed): the sand beyond the square now starts in the shore's own state, the same damp band near the sea, and the sand's patterns stay put on the ground as the square follows you (0d8f69e1); inside the square the river shades as river, with its flow ripples, up to the square's edge (aa4ca4f7). Known: a small paleness change may remain when the square moves (BG-346, ~0.03 moisture).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-coast` (camera `mouth`, 10:00, clear, Sand look Swash).
Do: look at the mouth, then walk along the beach and sideways so the square follows you; then look where the river enters the square.
Questions: (1) Does the sand inside the square look like the sand outside it, no wet rectangle? (2) As you walk, does the sand stay still, no paleness snap? (3) Does the river look the same inside and outside the square, no seam at its edge?
Reachable: `sf_shore_bevy` `sand_tests::` (dry cells = far state at the same world place, worst < 0.03), `seam_probe_tests::` (river share inside the square), `mw_exterior_bevy` `coast_lab_tests::`.

### WA-44: One sand look on the whole beach (`scene level-coast`; shore-sim.md C4, `terrain.sand_look.style`)

Status: failed 2026-12-20 (run bw-owner-2026-12-20-225514): owner prefers `swash`; inside the square the sand still looks different, wet; its paleness snaps as the camera moves, even sideways; river/square seam still broken. Same run: mouth staircase and black squares gone (02194025), sea waves run onto the beach (BG-324, bf589032). Owner screenshot: ShareX 2026-12/bevyrrowind_iAc63hOQ2h.jpg.
Built: the sand look is one live choice, panel row "Sand look": `swash` (default) Swash's sand on every sand surface, the shore's simulated state inside its square and dry-high / damp-near-the-sea outside, blended over the square's last 3 m; `texture` the sand layer's own texture with only the waves' wetting, gloss and water film inside the square, fading out at its edge; `off` the layer texture alone.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-coast` (camera `mouth`, 10:00, clear).
Panel (Insert): "Sand look" Swash / Texture / Off (a toast confirms each); walk along the beach so the square follows you.
Questions: (1) With Swash, does the sand look the same inside and outside the square, no edge sliding across the beach as you walk? (2) With Texture, does the sand keep its texture everywhere, with only the wet band and film near the water? (3) Which arm do you prefer?
Reachable: `sf_terrain_bevy` `ground_window_tests::ground_window_params_follow_the_origin_and_the_tunables` (arm to shader, maps without a window), `mw_exterior_bevy` `coast_lab_tests::` (panel row in the catalog), GPU probe `coast_lab_probe_tests::` (ignored: look weight per arm, in and out of the square, across its rim).

### WA-43: The shore port on Swash's own beach (`scene level-swash`; audit 2026-12-20 W4, `superfargoth/docs/research/swash-contract-and-golden-2026-12-20.md`)

Status: PARTIAL, run 1, owner 2026-12-24 (batch 12, dev build): 1 "yeah"; 2 "yes, there is the correct "wet sand" line and then something like 2m in the sea, the texture changes abruptly and become clearer" (BG-559); 3 "no but there are still massive hitches when I move along the beach" (BG-334); 4 "it's barely visible honestly" (BG-560). The port stays off in the game.
Built: `levels/swash-lab.ron`, a level that meets Swash's scene contract (72 m square, seaward rim 33 m out and 2.2 m deep, 1:10 underwater levelling to 2.2 m, 1:8.5 foreshore, 0.42 m 7.7 s swell 9 deg off the normal), straight sand beach, grass behind, one rock outcrop 64 m north. Everything of the port on at the start (scene `--set`s): shore, sand, High grid (1536 cells, over any options-menu preset), Swash foam style; the first step waits for the sand and surf pipelines.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-swash` (starts at camera `surf`).
Panel (Insert): "View" Go to camera (`surf`, `swash`, `above`, `sea`); "Shore" shore, sand, ground, sand look, sound, swell, foam, spray wind; "Foam" style; "Sea" the wind outside the square.
Questions: the 4 of WA-43 in the kit (break and white water; run-up and drain with wet sand; no edge at the rims; spray).
Known: the side rims cross the surf (Swash's cay keeps them in 2.2 m water; a straight beach cannot). Drawing fixes of the audit (W1 solver slope, W2 thin-film cover) are the next slice.
Reachable: `mw_exterior_bevy` `swash_lab_tests::` (contract numbers, layers, panel + start values over a Medium menu), `sf_shore_bevy` `render_tests::the_shore_runs_in_the_renderer_and_its_ledger_comes_back` (first step: sand and surf on).

### WA-42: RayEngine's foam look on all water foam (FO-3; `scene level-beach`, `scene level-river`; `docs/reviews/rayengine-water-audit-2026-12-18.md` foam rows)

Status: FAILED, run 1, owner 2026-12-18 (`level-river`; the style switch never toggled): 1 yes, 2 yes, 3 NO: "It's still 'a big splash of white' style. Here it's just that the splashes are elongated and spiky. But the end result is still: you have a white thing that has a well defined border, that gives way to water where it's not drawn. The foam is always spawning at the same place, not moving at all. For example, around a pillar in still water it will form the exact same pattern over and over again." White roll height at its top (1 m): "strange blocky patterns" (BG-326, screenshot `C:/Users/leogloglo/Documents/ShareX/Screenshots/2026-12/bevyrrowind_RNIJCgJR9R.jpg`). "So maybe their foam wasn't the solution. If anything our foam looked a bit better." The cut is the default again; RayEngine's stays a choice. Next: research of foam in games (`superfargoth/docs/research/foam-in-games-2026-12-18.md`).
Built: the foam is drawn as RayEngine draws it (fee796c): bubble walls at two sizes and lace lines, thin foam opens into lace, the thickest foam (breakers, churning rivers, falls' landing) a solid white roll with its slope in the light, the covered part an opaque rough layer of the foam's colour. Where foam is born and how it is carried are unchanged. The roll does not lift the surface yet (only its shading).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-beach` (cameras `beach`, `surf`), then `bash bevyrrowind/tools/owner_launch.sh scene level-river` (cameras `things`, `step`).
Panel (Insert), section "Foam": Foam style (the picture cut / RayEngine's; RayEngine's at launch), Bubble size, White roll height, Foam roughness (RayEngine).
Questions: the 3 of WA-42 in each kit (bubbles and lace where foam thins; a solid white roll where it is thickest; less like white paint than the cut).
Known: the beach is still today's shore (the shore map, shore waves and swash are the next slices, waiting for the owner's go). The colour row (`water.foam.color`) is a setting, not on the panel.
Reachable: `the_beach_labs_panel_binds_the_game`, `the_foam_panels_bind_the_game`.

### WA-41: A beach on an open sea, today's water (`scene level-beach`; the foam and shore port, slice 0, `docs/reviews/rayengine-water-audit-2026-12-18.md`)

Status: run 1, owner 2026-12-18: 1 NO "it's actually going from the shore to the open sea!" (BG-324: the FFT sea travels upwind, every sea); 2 yes, "mostly static"; 3 yes "I think so"; 4 yes, but "it doesn't add foam or spray at the top of the waves; it also never reaches a big stormy sea level, ever" (BG-325; wind taken 12 -> 30 m/s). The scene itself works: the before for the foam and shore slices.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-beach`; cameras `beach` (on the sand, eye height), `surf` (low at the waterline), `headland` (above the rock ridge and its sea stack), `overview`.
Panel (Insert): section "Sea", the sea's wind (12 m/s at launch; 0 = follows the clear weather's breeze); section "Foam", the foam rows of WA-33/34.
Questions: the 4 in the kit (swell in from the open sea, breaking in the shallows; surf foam; crests bending round the headland; the wind row changes the swell live).
Known: today's shore (distance field, Gerstner shore waves) is what the next slices replace. The ground ends at the level's edges (seen from `overview`). Greybox colours: the land is one sand colour, the headland's mounds too, its rocks grey.
Reachable: `the_beach_labs_sea_has_a_swell_an_open_shore_and_dry_sand`, `the_beach_labs_panel_binds_the_game`.

### WA-40: Foam against things in the water (RF-4; `scene level-river`; `superfargoth/docs/specs/water-river-flow.md` RF-4 "Foam against things")

Status: run 1, owner 2026-12-17: 1 yes "but the texture is blurry", 2 yes, but dragged away fast, 3 yes; "it just looks like white paint". Run 2 (2026-12-18): the picture's own greys show in the foam, rows "How much of the texture shows" and "Blur of old foam". FAILED, owner 2026-12-18 run 2: "meh, foam still has the painted look, I don't see a big diff" (spent the sitting on the foam-at-things sliders, Relief, Air under the surface, Blur; carried vs made-in-place switched 6 times).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (the water is there after about a minute); cameras `dock` (still lake) and `things` (post, pier, block in the current).
Panel (Insert), section "Foam": Foam against rocks and posts, How solid that foam gets, Share of it in still water, Trail behind rocks and posts.
Questions: the 3 in the kit (a thin torn line at each dock post in the still lake; more foam and a trail downstream in the river; holes and threads round things and your body, never a solid white line).
Known: the river runs through the post, pier and block, it does not part round them yet. The sea is proven by the headless test only.
Reachable: `things_stand_in_the_river_labs_water`, `the_river_labs_panel_binds_the_game`.

### WA-37: Waterfall spray: droplets and mist (RF-6 Falls; `scene level-river`; `superfargoth/docs/specs/water-river-flow.md` RF-6)

Status: FAILED 2026-12-17 (owner: "the spray isn't spawning at the right location", BG-315: it stood 72 m west of its fall); fixed. Owner, second look the same day: "river is much better now".
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (the water is there after about a minute); cameras `high-fall` (the gorge) and `step` (the main fall).
Panel (Insert), section "Waterfalls": Droplets and mist = the A/B (on at launch); How much spray, How thick the mist is, How high the mist stands.
Questions: the 4 in the kit (droplets and mist where the water lands; drifts with the wind, no hard edge at pool, rock or sheet; lit like the land round it, dull in the gorge's shade, dark at night; believable from afar).
Known: the mist's thickness is a guess (it outshines the droplets about 30 to 1 at the foot). Only the ground shades the spray, not rocks or trees. None on water quality Low or with the eye under water; gone past 150 m. GPU time not measured.
Reachable: `the_river_lab_rests_as_one_water_the_player_can_wade` (the falls spray), `the_gorge_shades_the_high_fall_from_a_low_sun` (lit only from 5 to 67 degrees of sun up, by where it stands), `the_river_labs_panel_binds_the_game`, `fall_spray_tunables_bind_live`, `the_spray_is_drawn_by_the_real_renderer` (drawn, fogged, dark at night).

### WA-35: Water that reacts (RF-5; `scene level-river`; `superfargoth/docs/specs/water-river-flow.md` RF-5)

Status: owner 2026-12-17: "Water seems to react but I'm not sure, need to double check with a debug mode (normal maps?)"; built, awaiting owner again: panel "Where the colour comes from" > "Show only" > "rings and wakes" (only what things in the water do to it: even blue = nothing, colours = slopes, weak ones turned up, dark = not simulated there) and "normals" (the whole surface).
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (the water is there after about a minute). The spawn is on the bank above the lake's outlet; the lake is to the west.
Panel (Insert), section "Water that reacts": the first row is the A/B (on at launch), then How strong, How long rings last, Size of the rings, Splash of a fall, Softness of fine rings.
Do: wade in, swim, walk in the river's shallows; Carry (Q) one of the four things by the spawn and drop it in; watch the two logs and two crates that fall into the lake, the pool and the outlet at the start, and the rocks of the river.
Questions: the 4 in the kit (rings from wading and swimming; wake and parted current round a rock, log or you; a settled thing calms down; no square edge or hard outline round the body).
Known: the window follows you and is 32 m across; rings reach the river, lake and pools as shading only (their meshes are too coarse for height), the sea's surface rises too. A wader at walking speed: slope at the outline 1.5 (the cap), 1.1 one texel out, 0.36 at 0.5 m, 0.13 at 1 m, 0.03 at 2 m (measured, `the_slope_round_a_wader_by_speed_and_depth`).
Reachable: `the_player_in_water_is_listed_every_frame_and_on_dry_ground_it_is_not`, `a_dropped_item_pushes_while_it_falls_and_floats_and_is_at_rest_once_settled`, `reactive_tunables_bind_live`, `the_river_labs_panel_binds_the_game`, `the_river_lab_rests_as_one_water_the_player_can_wade` (the loose bodies lie over water, the things by the spawn on the ground), `every_prop_on_the_grip_lab_table_offers_carry_and_rides_a_carry_use` (Carry on those classes; needs the install), `the_field_runs_in_the_renderer_and_every_water_draws_with_it` (the pipelines, ripples in the drawn texture, sleep). GPU time: `water_reactive`, not measured.

### WA-34: Foam carried by the water (FO-2; `scene level-river` and `scene wa-seyda-noon --water-wind 14`; `superfargoth/docs/specs/water-river-flow.md` RF-4)

Status: owner 2026-12-17 on the river lab: "Foam is better, but not final"; the sea (`wa-seyda-noon`) awaiting owner.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (the water is there after about a minute), then `scene wa-seyda-noon --water-wind 14`.
Panel (Insert), section "Foam": "Foam carried by the water" = the A/B (on at launch); How long foam lasts, Foam from churning water, Foam from breakers and the beach, Foam against rocks and posts.
Do: stand below a step and follow the foam downstream; fly and look for a square edge at about 60 m and 500 m; at the coast watch a breaker run up the beach.
Questions: the 4 in the kit (born where it breaks and churns; drifts and dies; no square or edge; shore better than before).
Reachable: `the_river_labs_panel_binds_the_game`, `the_foam_panels_bind_the_game`, `foam_tunables_bind_live`, `the_water_under_the_camera_is_handed_over_when_it_changes`, `the_field_runs_in_the_renderer_and_every_water_draws_with_it` (real renderer, no window). GPU time: `water_foam_field`.

### WA-33: One foam: the look (FO-1; `scene level-river` and `scene wa-seyda-noon --water-wind 14`; `superfargoth/docs/specs/water-river-flow.md` RF-4)

Status: owner 2026-12-17 on the river lab: "Foam is better, but not final"; the sea (`wa-seyda-noon`) awaiting owner. 2026-12-18 run 2 (river lab, with WA-40): "foam still has the painted look, I don't see a big diff".
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (the water is there after about a minute; foam at the three falls, the riffle, the island) and `scene wa-seyda-noon --water-wind 14` (breakers, the shore, rocks and piers).
Panel (Insert), section "Foam" on both: first row = the A/B, the foam before / the new foam (`water.foam.look`, the new one is live at launch); Foam texture (the pictures of `framework/water/foam`, `water.foam.texture`); How much foam, Pattern size, Softness of old foam, Relief, Air under the surface.
Do: stand by the foam, switch the first row, step through the textures, then move the sliders.
Questions: the 4 in the kit (reads as foam not paint; thin foam breaks into holes and threads; no repeats or seams near and far; each texture different but believable).
Known: the old shore band and the lace are still the sources of the amount (FO-2 replaces them); thin foam covers less than its amount (0.04 at 0.1, measured), say so if it is too sparse; the list of textures is read at start.
Reachable: `the_river_labs_panel_binds_the_game`, `the_foam_panels_bind_the_game`, `flow_tunables_bind_live`, `every_lane_tunable_is_registered_by_the_water_setup`, `foam_tunables_bind_live`, `the_new_foam_links_in_every_water_path`, `the_chosen_file_is_loaded_reloaded_and_swapped`, `a_setting_reaches_the_water_material`, `gpu_foam_matches_its_cpu_twin`.

### WA-30: Ripples along the current on the one water (RF-6b; `scene level-river`, `superfargoth/docs/specs/water-river-flow.md`)

Status: PASSED by the owner 2026-12-16 (yes to all 4); the grey on the ripples is WA-31. Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (as WA-29; the water appears about a minute after the level).
Panel: Insert opens "One water", section "Ripples": off = the lake's waves slid along (before) / on = along the current (new); sliders strength, size, speed (defaults = WA-27's: 0.165, 20 m, 4).
Do: follow the water from the lake to the end pool, switch the row, then look at the island, the side river and the delta from above (cameras `island`, `delta`).
Yes/no: the 4 questions in the kit (run with the water everywhere; calm into lake and pool without an edge; no seams or patches where it turns; strength, size, speed).
Known: the foam is untouched (its redesign is separate). Where fast water lies beside slow water (banks, rocks) ripples may be drawn out, as on the Odai.
Reachable: `mw_exterior_bevy` `the_river_labs_panel_binds_the_game`; `mw_environment_bevy` `flow_tunables_bind_live`; `sf_water_bevy` `ribbon_attribute_only_on_rivers_that_carry_it` (a network's mesh takes this path, the Odai never).

### WA-29: One water from the lake to the pool (RF-6b; `scene level-river`, `superfargoth/docs/specs/water-river-flow.md`)

Status: PASSED by the owner 2026-12-16 ("it's amazing"), rough; foam not ("doesn't look great. never has"): its own work, BG-24 and RF-4. Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-river` (10:00, clear, over the lake, looking down the river; F11 walks).
The land and its springs are lines in `base/levels/river-lab.ron`; the water is worked out from them after the level opens, the bottom line says so while it runs.
Panel: Insert opens "One water"; "The surface shows": water / level / current / agitation (blue lowest, red highest; the bottom line gives the numbers), two foam sliders.
Do: follow the water from the lake over the riffle, the island, the narrow and the step to the delta (cameras `overview`, `island`, `step`, `delta`).
Yes/no: the 4 questions in the kit (lake to river, side river, island and rocks, delta).
Known: the ripples are still the waves the lakes have today, carried by the current; ripples that follow the current anywhere are the next step.
Reachable: `mw_exterior_bevy` `level::land_tests::the_river_lab_rests_as_one_water_the_player_can_wade`.

### WA-38: The Odai's new upper course, first look, rough (`scene odai-spring`, `bevyrrowind/docs/specs/water-adapter.md`)

Status: awaiting owner. Launch: `bash bevyrrowind/tools/owner_launch.sh scene odai-spring` (11:00, clear, beside the brook just above the fall; the ford is 10 m behind).
Needs the bake; the log must say `water network odai: ... read` and `at rest: true`, not "the world keeps its own".
Do: look at the brook and the fall, F11, walk back to the ford on the Balmora road, follow the brook up to the lake and the spring.
Yes/no: the 4 questions in the kit (Insert).
Known: cut banks have the hill's ground, no stones or reeds; the spring just begins; where the brook runs thinner than 2 cm nothing is drawn.
Reachable: `mw_bake` `odai_water_real_install` (kept water: at rest, wet at the six places, road dry, the camera sees brook and fall over the bare ground; rocks and trees not counted).

### WA-39: The Odai meets the sea, first look, rough (`scene odai-mouth`, `bevyrrowind/docs/specs/water-adapter.md`)

Status: awaiting owner. Launch: `bash bevyrrowind/tools/owner_launch.sh scene odai-mouth` (11:00, clear, the east bank).
Do: look down the river to the sea, then walk along the bank. Yes/no: the 2 questions in the kit (Insert).
Known: the mouth is its own later slice. The sea lies under the river wherever its bed is below the sea, so waves can come up through it (as in WA-27), and the river's surface ends on a straight line.
Reachable: `mw_bake` `odai_water_real_install` (the last metres stand at the sea's level from bank to bank; the camera sees them).

### WA-28: The current follows the river bed (RF-1; `scene wa-odai`, `superfargoth/docs/specs/water-river-flow.md`)

Status: awaiting owner. Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-odai` (Balmora's bank, 11:00, clear, looking downstream).
Panel: Insert opens "River"; first row "Current": one speed from bank to bank (before) / follows the river bed (new).
Do: look at the water between the banks, switch the row, then walk about 130 m downstream to the small island.
Yes/no: the 3 questions in the kit (slower banks, faster narrows; both arms round the island; no stretched or swirling ripples).
Reachable: `mw_environment_bevy` `the_bed_shapes_the_current_until_switched_off` (drawn and felt, live switch), `measure_shipped_river_currents`
(the Odai on the installed ground: 0.4-0.6 m/s in the pools, 1.2-2 in the narrows, up to 3 in the island's arms: a little foam there).

### WA-27: The Odai flows (RF-V, FL-2 + RF-3; `scene wa-odai`, `superfargoth/docs/specs/water-river-flow.md`)

Status: PASSED by the owner 2026-12-16, but at the mouth "there's an overlap that looks weird between the two water types, with the waves of the sea poking through the plane of the river": RF-6. The sliders' values (0.165, 20 m, 1, 4) are the defaults. Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-odai` (Balmora's bank, 11:00, clear, looking downstream).
Panel: Insert opens "River" (`levels/odai.kit.ron`); first row "Ripples": the sea's waves (before) / the river's own (new);
sliders for strength, size, how drawn out, speed.
Do: watch ~10 s, switch the first row, then walk downstream past the bridges; the docks and the mouth are at the far end.
Yes/no: the 4 questions in the kit (flows to the sea; even, no pulse or repeat; bridges and docks dry, banks without a gap; no
visible edge at start and mouth). Reachable: `mw_environment_bevy` `shipped_rivers_fall_to_the_sea_and_flow` (the shipped file, 0.80 m/s
half-way, a swimmer is carried), `the_river_panel_binds_the_flow`, `flow_tunables_bind_live`. Expect no foam: the Odai is too slow.

### WA-52: Caustics under a sun with its real size (U5-S1; `scene wa-caustics`, `water-caustics.md` "The sun's size")

Status: passed, the default since 2026-12-26 (owner: "yeah it fixes it. 0.53 works, but high values also work, they just produce softer results. hopefully it's not costly."). The speed (question 2) was not answered. Cost +0.014 ms on the GPU. For BG-297 (fine white noise) and BG-92 (too fast). Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-caustics` (WA-19's
view: Seyda Neen docks, noon, clear, High). Panel (Insert), first row: "sun = a point (the old default)" or "sun has its real size (default)"; the slider under it goes
past the real size. Starts on the real size. Do: watch the bed ~10 s, switch, watch again; then the same from 1 m under.
Yes/no: noise gone? calmer or still too fast? still bright and sharp enough? keep as the default?
Reachable: WA-19's `scenes::caustics_reach_tests`; `the_caustics_kit_binds_registered_tunables`, `caustics_switch_and_tunables_live` (the value reaches the
drawn frame), `each_plane_resolves_with_its_own_sun_disc`. Cost: `ab water.caustics.sun_disc_deg 0,0.53` in the running game.

### WA-26: Caustics on one plane and its mips, Unity HDRP's form (U5-P2; `scene wa-caustics`, `superfargoth/docs/specs/water-caustics.md` "Depth modes")

Status: passed (owner 2026-12-15: "everything works fine. the one plane version is a little less detailed but frankly it's very very good"); noise in both modes: BG-297. Measured -0.49 ms GPU on standing Balmora, so `mip` becomes the default. Launch: `bash bevyrrowind/tools/owner_launch.sh scene wa-caustics` (WA-19's view: Seyda Neen docks, noon,
clear). Panel: Insert opens "Caustics" (`levels/caustics.kit.ron`); first row "Caustics depth": planes (today, the default) or
one plane + mips (the cheaper form, expected ~0.15 of 0.7 ms); two sliders for the one plane's depth and its blur near the surface.
Do: watch the bed ~10 s on planes, switch to one plane + mips, watch again; then Ctrl ~1 m under and repeat.
Yes/no: the 4 questions in the kit (pattern still there and moving; as sharp and bright on the shelf and deeper; same from under;
no blotchy, blocky or shimmering patches). Reachable: `mw_environment_bevy` `the_caustics_kit_binds_registered_tunables`,
`caustics_switch_and_tunables_live` (the mode reaches the extracted frame: 1 plane, 3 mips); WA-19's `scenes::caustics_reach_tests`.
Bench arm: `perf ab ab_caustics_mip balmora --ab water.caustics.depth_mode=planes,mip`.

### TR-REL1: Ground relief from the pack height maps (`scene tx2-west-gash`, kit `terrain-tiling`)

Status: confirmed with follow-up (owner 2026-12-15, run 3: "yeah it's much better", height "20-30" -> `terrain.detail.displacement_m`
0.25 in `base/records/tunables.ron`; follow-up: benchmark the GPU cost, then decide; off by default meanwhile, `terrain.detail.enabled`).
Run history (run 1 2026-12-14: "grid around the camera not fine enough, not pushing vertices enough";
2026-12-15 the detail levels go down to 3 cm under a standing camera, 1.6 cm under 1.5 m, ~11-21 px triangles to the feet, and
the slider reaches 0.5 m). Needs a re-bake first (the layer arrays carry the `_nh` heights). The detail rings (0.25 m at 24 m
down to 3 cm at 3 m) displace by the SaintJ / West Gash layers' height maps; amplitude per layer in `terrain_layers.ron`
(`displacement_m`), default panel slider 0.05 m. Feet and collision follow the base ground: above ~8 cm feet visibly sink into
or float over stones. Do: midday, then low sun if possible; F7 wireframe to see the grid; panel "Ground relief": flip off / on,
drag the slider (0 to 0.5 m), walk toward and past the ~24 m edge, crouch. Look for: stones and ruts rising in geometry close
up, no cracks between rings, no popping, the grid as fine at your feet as further out.
Yes/no: the 4 questions in the kit. Reachable: `mw_bake` `layer_maps::tests::a_height_normal_companion_gives_the_layer_a_height`
(a `_nh` gives a layer height), `sf_terrain_bevy` `layer_displacement_resolves_and_reaches_the_slot_and_the_bounds`,
`mw_exterior_bevy` `the_ground_relief_tunables_bind_live`, `sf_terrain` `cdlod::tests::selection_reaches_the_finest_level_near_the_camera_and_none_beyond_its_range`. Not proven: that the West Gash ground layers hold a non-flat `_nh`
height (a real-content bake test needs the install; check the bake line's counts after the re-bake). The material height
blend reads the same channel, so layer blends may also shift.

### TR-AT1: Terrain anti-tiling per layer and on cliff sides (`scene tx2-west-gash`, kit `terrain-tiling`)

Status: answered 2026-12-15 (owner: no repeat on plain at 10 m, yes at 100 m; cliffs "very noticeable at a distance", so hex stays there). Their two
screenshots show hex cutting paving stones apart: the paved layers are `none` in `terrain_layers.ron`, look at a paved street awaiting owner. For the
perf pass: plain near, hex far. Each ground layer says in
`bevyrrowind/base/records/terrain_layers.ron` whether it is hex-tiled or plain (empty: all hex, today's picture); the side
projections of cliff rock have their own switch. Do: stand still at the start view; flip panel row 1 (all plain) and look
near (~10 m) and far (~100 m); flip row 2 (cliff sides plain) and look at the steepest rock. Yes/no: the 4 questions in the
kit. Reachable: `mw_environment_bevy` `terrain_shading::tests::builtin_terrain_layer_shading_reaches_the_terrain` (the file
parses, the kind is registered, the terrain gets it); `mw_exterior_bevy` `the_hex_sides_switch_binds_live`. Not proven: that
the start view holds a face steeper than `terrain.cliff.slope_start_deg` (28 deg). Bench arms: `--ab terrain.hex_tiling.sides=true,false`;
all layers `none` = `--ab terrain.hex_tiling=true,false`.

### TR-AT2: Paving stones stay whole (`scene paved-street`, kit `terrain-tiling`)

Status: awaiting owner. The paved layers are `none` (plain) in `terrain_layers.ron` since TR-AT1. Do: look at the stones 2-10 m ahead, walk
down the street. Yes/no: the 2 questions in the kit. Reachable: the camera is the `puddles` scene's, whose ignored test
`the_scene_s_camera_sees_cobbles_with_water_in_the_gaps` finds cobbled ground in view and prints the layer's record.

### TR-BL1: Statics blend into the ground they stand on (`scene terrain-blend`, kit `terrain-blend`)

Status: passed (owner 2026-12-15: "the blending works great. well done"); GPU cost not measured: in the later perf pass. Suran's corner at noon, clear
weather, eye height 5-8 m from a curved Hlaalu wall, a tree and rocks in view. Statics at least 0.5 m tall (the model's own
height) take the ground's colour and normal over the first 0.3 m / 0.6 m above their base; the scene's panel (Insert) has the
switch (the row names the live arm) and sliders for band, normal band, edge noise, lowest model and farthest distance.
Do: look at the wall base, the rocks and the tree trunk; flip the switch off and on; move the sliders; walk 20-80 m away and
back. Yes/no: the 4 questions in the kit. Reachable: `mw_exterior_bevy` `terrain_blend_reach_tests` (ignored, needs the bake):
the camera stands 1.7 m above the baked ground, the wall (6.9 m) is in view, the tree and rocks that blend are in view with
the ground under their bases not behind a rise, and no large static stands between camera and wall; the flags themselves
(wall, trees, rocks on, signpost off; a rule line and the minimum height change them live); `mw_devtools_bevy`
`terrain_blend_kit_tests` (every row binds a catalog tunable). Not proven: the look on a device with weather and the presets.
Known limit: `ex_hlaalu_pole_01` (modelled lying, under 0.5 m) never blends.
