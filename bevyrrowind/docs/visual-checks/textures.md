# Visual checks: textures

Open visual checks: texture streaming (TX-3). Older TX- checks (TX-lab, TX-5, TX-6) live in
[`rendering.md`](rendering.md). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Streaming (superfargoth `textures.md` §6, S4)

### TX-3: Textures stream in by distance, no pop, nothing missing (textures.md S4d, ROADMAP 1.20, built 2026-11-30)
- Built: big textures load only their small mip levels (down to 256 px, the floor) and the sharp ones stream in for
  what is near on screen, under a budget; the GPU copies the levels it keeps (first run on a GPU: this check).
- Run: `bash bevyrrowind/tools/owner_launch.sh scene level-texture-stream-lab` (synthetic `levels/texture-stream-lab.ron`,
  camera `start`, 12:00, `--weather clear`, `--set texture.stream.enabled=true`). 16 panels at 3-200 m, each a 4096²
  chart whose every mip level shows its number (red 0, orange 1, yellow 2, green 3, cyan 4 = the floor, blue 5...;
  High caps textures at 2048, so the nearest panels top out at 1).
  Keys: Up/Down fly along the row, B halves the budget, Shift+B automatic budget, N tinted/neutral charts. Bottom line:
  resident / budget MiB, queue, largest upload per frame. Log: `texture.stream:` lines.
- Look at: the near panels in the first seconds, then fly to the far end and back.
- Questions: (1) Do the near panels turn from a blurry cyan 4 to a crisp low digit within a second or two, with no
  black, missing or garbled frame? (2) Flying with Up/Down, do digits step down ahead and back up behind with no
  flicker? (3) B a few times: do the sharpened panels fall back toward 4 while none goes black or vanishes?
  (4) N: do all panels switch at once and stay sharp near?
- Reachable: `mw_exterior_bevy` `level::texture_stream_lab::tests` (headless: 32 charts at their floor in the
  `StreamCatalog` through the VFS source, nearest panel promoted to 0, farthest at its floor, N and B act).
- Status: FAIL 2026-11-30, run 1 (owner): "minimum digit was 4, nothing under 4 even being very close"; floor levels
  changed smoothly with no flicker (Q2 only at the floor); B not judged (nothing above the floor to drop); N switches all
  at once (Q4 yes). Cause: the wanted pass read `ViewVisibility` between Bevy's reset and `CheckVisibility`, so every
  panel looked hidden (no `texture.stream:` line all run). Fixed (Wanted after `CheckVisibility`); re-check all four.
  PASS 2026-11-30, run 2 (807306ca, owner): nearest panels sharpen to 2 = the cap of the owner's saved Medium preset
  (1024 on a 4096 chart; log "sg.textures medium"), no flicker, B: none black or vanishing, N all at once. Log: ~100
  promotions, B demotes and Shift+B re-promotes, no GPU error: first GPU run of the level copy OK.
