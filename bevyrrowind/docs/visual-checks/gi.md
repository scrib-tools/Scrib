# Visual checks: global illumination (`superfargoth/docs/specs/gi.md`)

### GI-1: Dynamic probe GI, Census office (slices 1-2)
- Kind: game location, High preset, raster. Run: `.\bevyrrowind view "Seyda Neen, Census and Excise Office"`;
  A/B live with the console (backquote) `flip gi` (or start with `--off gi`). Log: `gi: volume AxBxC probes at S m (worldspace ...)`,
  then `gi: probe_update N ms, ...; lights 21 (0 changed), sun no` once per second.
- Look for: warm bounce on walls, ceiling and under tables near the candles and lamps (stronger than `--off gi`);
  a carried torch's bounce follows it within a few frames; no black or flat-coloured box over the room, no flicker
  or crawl; after a door into another interior, that room lights without a dark flash once the fade lifts. Known limits: light
  leaks through thin walls, a volume fitted to the cell bounds (outside it: today's ambient).
- Status: partial (owner 2026-11-02): toggling GI barely changes the room; with `--ambient 0 --range 1.5` the difference exists but is mild (a bit more in dark areas). Diagnosis: `.sessions/gi-weak.md` (cell ambient + unshadowed long-range lamps swamp a physically small bounce). Exterior fps drop is not the GI (SH-22).

### GI-2: DDGI visibility sampling, Census office (slice 3)
- Kind: game location, High preset, raster. Run (dev exe): `powershell -File bevyrrowind/tools/run_dev.ps1 view "Seyda Neen, Census and Excise Office" --resolution 1280x720`;
  A/B with `flip gi` in the console or a second run with `--off gi`. Log: `gi: volume traced, sampled by the PBR shader (DDGI probes)`,
  then `gi: probe_update N ms, 512 probes, 32768 rays, atlas 105x21 tiles; ...` once per second; no `naga`/`wgsl`/validation error.
- Look for: no light leaking through the floor or walls of the office (no glow under walls, no bright patches in the
  rooms next to a lamp's room); bounce reaches the corners and under tables; no black blotches or blocky 2 m steps;
  compare `--off gi`. Known limits: hard switch to today's ambient at the volume's edge, no specular occlusion yet.
- Status: partial (owner 2026-11-02): no blotches or flicker seen, but the GI is too weak to judge leaks; revisit once it is visible.


### GI-lampbody: lamp bodies don't light twice at GI hits, ambient floor 0.1, Census office
- Kind: game location, High preset, raster. Run (dev exe): `powershell -File bevyrrowind/tools/run_dev.ps1 view "Seyda Neen, Census and Excise Office"`;
  stand with the chandelier (or a lantern) in view and A/B with `flip gi` in the console. Log: no `naga`/`wgsl`/validation error.
- Look for, GI on: the warm bounce on the ceiling and walls right around a lamp is less hot than before (the flame mesh
  no longer adds to its own point light in the probes), while the room fill elsewhere stays; the lamps themselves still
  glow exactly as with GI off. Unlit corners are dim but not pitch black (interior ambient floor 0.1).
- Tune live: `render.gi_ambient 0` / `0.1` / `0.2` compares the floor; report the value you like.
- Status: awaiting owner.

### GI-sky-1: outdoor sky light blocked in enclosed places (gi.md O1, with the undersides)
- Kind: test scene, dev build. Run: `bash bevyrrowind/tools/owner_launch.sh scene level-sky-light` (brief first: `--brief scene level-sky-light`).
  Grey ground at clear noon, clock stopped, no NPCs. Second look: a hall 24 m deep, open at one end, on the left of the start; eye adaptation on
  (`exposure.mode auto`, `exposure.expected.day` 2.4 for open ground), `gi.sky.floor` 0.1 (default 0.25). Also an alley, an eave, a bridge, a roof on four posts.
- Keys: Alt+5 sky light, Alt+6 eye adaptation (both start on); Ctrl+Backspace opens the panel: strength, floor, how far the eye opens.
- Do: walk to the back of the hall, wait 5 s, turn round, walk out; again with each key off.
- Questions: From the sun, is the inside of the hall dark enough? At the back, do your eyes open up enough? Is the daylight outside blown out the way you
  wanted? Any flicker, halo or sudden change while walking?
- First look (owner 2026-12-09, e8af9da9, exposure fixed, floor 0.25, no hall): "still not where I wanted it to be. I expected blown out light and dark
  patches, to have a significant eye adaption in dark areas (maybe these areas are not big enough to be very dark)"; "not sure what the stall is".
- Reachable (headless, `level/sky_light_tests.rs`): the level loads, its parts are shelter casters and the ground is not, the camera is a surface
  weather camera, the keys flip `gi.sky.enabled` and `exposure.mode`. Not proven: the look; the GPU pass on a level (the alley test with a GPU is `the_alley_is_darker_than_open_ground`).
- Second look (owner 2026-12-09, 70b9b7d2): "okay now it works inside the tunnel". The four questions were not answered one by one.
- Status: works in the test level (owner 2026-12-09); open: a real town (Balmora, noon, broken clouds), then the default can go on.
- Real town (2026-12-13): `scene balmora-sky-light`, Balmora noon `--weather cloudy`, eye height by the Odai bridge (ph-balmora-colliders'
  camera lowered; canal and stairs in view, arches not checked), same flags and kit as the level. Reachable: `mw_devtools_bevy` `look_reach_tests`.
- Balmora look (owner 2026-12-13, 5e8bb2d8): "sky occlusion is very nice but it's messing up the water big time (especially under the
  bridges)" (BG-279). Diagonal bands on a house wall seen in the same run (BG-280; owner: not gone with Alt+5, so not the sky occlusion).
- Water fix 10ba7a3f (owner 2026-12-13): "yes it's fixed".
- Status: confirmed in a real town; `gi.sky.enabled` on by default 2026-12-14 (owner); next: cost per preset (`perf ab`).
