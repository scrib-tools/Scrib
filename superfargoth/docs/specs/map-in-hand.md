# Map in the hands: the map as an object in the world

Status: **design, 2026-12-16; the held page itself (MAP3b3a) built 2026-12-23, no screen on it yet; H2 built 2026-12-22 (the hold, its records and its test level), awaiting the owner's first look.** Replaces only the *presentation* of [map.md](map.md) "Map screen": reveal fog, baked
tiles, places, pins and the `MapView` view-model stay as specced there. Research: `../research/map-in-world-2026-12-16.md` (its evidence
labels apply). Owner, 2026-12-09 and 2026-12-15: interfaces are full screen or in the world; books and maps are in the world; quiet style.

## Goal

The character takes out a paper map and holds it in both hands; the player reads, pans, zooms and pins on that paper. Same object, same
logic in third and first person, with mouse or gamepad. Readable at night and on a small screen. No new animation clip.

## What the evidence says

- Held maps that get praise open at once and show little (Firewatch). A map with fog, zoom and pins is a lot to read, and the games
  researched that have that much use a screen (RDR2: a pause-menu page, criticised for the steps it takes to reach).
- Nothing found ships "hold, then lean in" as a whole. It is our design, to be judged by the owner, not an industry standard.
- UI on a mesh blurs when it goes through temporal upscaling and when texels don't match pixels (engine forum threads only).

## Design

1. **A real prop.** Opening spawns a paper sheet held in both hands, placed by an `sf.interact.use` record (`map.read`), as `book.read`
   already describes one (two palms, page toward the mouth). The arms reach it by IK over the idle. `book.read` has a grip but no clip
   today, so the idle + IK pose is what we have: **check that it looks held before building on it** (slice H2).
2. **Two distances.** *Glance*: the sheet at chest height, the world around it visible. *Reading*: the camera eases to face the page,
   which fills about 85 % of the screen height; pan, zoom and pins work here. Opening goes straight to reading by default; a setting
   keeps the glance first. Both views use the same camera move: first person starts closer, third person comes over the shoulder.
3. **One UI tree, three targets.** `MapScreen` does not know where it is drawn:
   - *paper*: an image used as the sheet's colour (`RenderTarget::Image` + `UiTargetCamera`);
   - *page overlay*: in reading, once the camera rests, the page is a flat rectangle facing the screen, so the same tree can be drawn
     on the window over the sheet's exact rectangle, after upscaling, at native sharpness;
   - *plain screen*: an accessibility setting, no prop, no camera move.
   Paper-only and page-overlay are the two arms of one live switch in the test scene. The overlay exists only to beat upscaler blur: if
   the paper alone is sharp enough, it is deleted.
4. **Image size** = the sheet's pixel size on screen in reading, capped by `map.hand.image_px_max`, remade when the window changes. Bevy's
   target image has one mip and default sampling (`bevy_image-0.20.1/src/image.rs:1245`): the glance needs mips, made by a render-pass
   chain as caustics do. Redrawn only when something on it changes.
5. **Pointer.** Mouse: a ray on the sheet, `RayMeshHit.uv` (`bevy_picking-0.20.1/.../intersections.rs:23`) times the image size, written as
   `PointerInput` for a custom pointer (`pointer.rs:39`, `:284`). Gamepad: the stick moves that pointer directly. The screen's own code
   sees one pointer whatever the target.
6. **Night.** The sheet is lit by the world, plus a soft light of its own that rises only as far as needed to keep the page readable
   (`map.hand.min_page_luminance`). Sons of the Forest lights its tracker the same way.
7. **Interruptions.** Time runs (co-op ready). Being hit, drawing a weapon, jumping, falling or entering water closes it at once, and so does another
   menu over it. Moving
   closes it in the first version; walking while holding it is later and needs an upper-body layer check.
8. **Content is data:** sheet model, folded look, grip, distances, camera framing, light and sounds are records; another game can make it a
   tablet or a globe. The framework names none of them.

## Tunables (all `Guess` until the owner's look)

As built they are the held page's, for every page: `ui.held_page.*` (`lean_s`, `lean_back_s`, `near_m`, `image_px_max`,
`min_page_luminance`, `close_on_damage`, `start_wait_s`); `page_fill` is the record's `fill`. Only `map.hand.enabled` is the map's. Planned:

`open_s` 0.35, `lean_s` 0.4, `page_fill` 0.85, `image_px_max` 4096, `min_page_luminance`, `close_on_damage` on, `glance_first` off.

## Slices

| ID | Deliverable | Needs the owner? |
|---|---|---|
| MAP1, MAP1b, MAP3a, MAP2a | unchanged (map.md): reveal and discovery, saves, view-model and pins, bake steps | no, exact tests |
| MAP3b1 | `MapScreen` tree, target-agnostic, window target (this is the plain screen) | look at the end |
| MAP3b2 | Image target, mips, virtual pointer (mouse ray and stick). Test: a click at a known UV hits the pin there, on all three targets | no |
| H2a (built) | `prop_motion: before_body(point, at)`: a prop held up before the body, both hands on its grips, turned by `keep`; records `map`, `map.read` (Guess; decided by the agents, owner to confirm). `book.read`'s way could not do it: a prop that follows the hand hangs at the hip over the idle | no, exact tests |
| H2b (built, awaiting owner) | Test level `map-hold`, scene `level-map-hold`, check IN-MAP-hold: a sheet for the player and one for an NPC, one panel switch hold / let go. A level file names any held box (`held:` on an object). The sheet is 0.60 x 0.42 m, goes to and from the hands at once, and the NPC faces the player (decided by the agents, owner to confirm). Known: the player's arms drop at once on letting go (the NPC's ease) | **yes, first look** |
| MAP3b3a (built 2026-12-23) | The generic part, `sf_held_page_bevy`: record `sf.interact.page` (use, sheet, UI size, paper, `fill`, cues; read with the uses), `HeldPages::take`, sheet, camera frame, image as sharp as the screen, mouse on the page, page light (a constant emission after the exposure, `ui.held_page.min_page_luminance`: Guess), and all that puts it away. The game's seam is `mw_player_bevy::held_page`. Refused while the body runs another use | no, exact tests |
| MAP3b3b (built 2026-12-23, awaiting owner) | The map on it: `toggle` in `mw_rpg_bevy/map_ui.rs` behind `map.hand.enabled` (off), page record `map` in `object_use.ron`, the first-person arms in the world's projection by `CameraPose::framed`, check IN-MAP-page in the real game (a test level has no map). No sound: no cue for a book or a sheet exists | **yes** |
| MAP2b, MAP3c, MAP5 | unchanged (map.md) | MAP2b and MAP5 yes |

H2 comes before MAP3b3: if the hands don't convince, the fallback is the sheet alone rising into view with no hands, known to look like a
floating map (Minecraft Bedrock bug reports, snippet), or the plain screen until a clip exists.

## Not now

Maps on tables and walls (Sea of Thieves' map table; same image target), drawing on the map, a folding animation, the local map.

## Owner decisions (2026-12-17)

1. Time keeps running while the map is open.
2. The compass stays on the HUD.
3. The map's style is the painted one (`mw.map.style.painted`).
