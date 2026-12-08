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
  Grey ground at clear noon, clock stopped, exposure fixed (`exposure.mode schedule`), no NPCs. Five spots within 35 m of the start: open ground,
  an alley between two 8 m walls 3 m apart, a house wall under an eave, a bridge to walk under, an open stall (a roof on four posts, no counter).
- Keys: Alt+5 flips the sky light on / off (starts on; the scene line names the live side); Ctrl+Backspace opens the panel with strength and floor.
- Do: walk from open ground (west of the alley) into the alley, under the eave, under the bridge and into the stall; press Alt+5 in each place.
- Questions: Does open ground look the same with it on and off? Are the alley and the space under the bridge believably darker, without looking
  black? Does the stall look open rather than like a closed room? Any flicker, halo or sudden change while walking?
- Reachable (headless, `level/sky_light_tests.rs`): the level loads, its parts are shelter casters and the ground is not, the camera is a surface
  weather camera, the key flips `gi.sky.enabled`. Not proven: the look; the GPU pass on a level (the alley test with a GPU is `the_alley_is_darker_than_open_ground`).
- Status: awaiting owner.
