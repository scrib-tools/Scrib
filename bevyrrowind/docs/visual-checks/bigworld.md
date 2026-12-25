# Visual checks: big-world rendering

Open checks of the forests (BW-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md). Spec:
`superfargoth/docs/specs/big-world-rendering.md`.

### BW-far: a forest from your feet to the horizon (`scene level-forest`; built 2026-12-22)

Status: seen by the owner 2026-12-24, 17:03 (batch 12, Medium, clear): "yes it's very cool", with faults: near trees and pictures differ (BG-554), green too strong at times (BG-555), no wind or rain (BG-556). Off in the game; no repair ordered.
Built: one forest in three kinds of tree, all from the level's own trees, on 32 km of made-up hills. Near you single trees stand: the game's own trees of the Ascadian Isles (`flora_tree_ai_01`, `_02`, `_04`), each at its own size, no wind; a tree whose model the bake lacks is a plain trunk and crown. From there each tree is a flat picture of the same model that turns to the camera. Between about 2 and 4 km the trees leave one by one and the ground draws the forest (cover, colour, height and shade). All three reach farther at a higher render resolution.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-forest` (camera `glade`, 10:00, clear, near trees, tree pictures and far forest on; all three off in the game).
Do: panel (Insert), Go to camera `glade` (the start: a small clearing on a slope, trees all round), `ridge` (a bare top, no trees near it), `clearing`, `skyline`, `overview`, `wood`; switch Near trees, Tree pictures and Far forest off and on to see which is which; try trees, lift and shade. After a start, a jump or a change of trees it fills in from near to far for some seconds.
Look for: a ring of bare ground, or of another brightness or colour, where one kind changes into the next; trees that jump, swell or turn as you walk towards them. The pictures cast no shadow, so ground shadows end with the near trees: known, not asked.
Questions: 1. From the ridge and the overview, one forest to the horizon, with no bare ring and no ring of another colour? 2. `wood`, walking forward: do trees turn from pictures into near trees without a gap or a jump you notice? 3. Is the raised outline of the wooded ridge (`skyline`) acceptable, and does the forest stop cleanly at the clearing and below the bare tops? 4. Is it calm in slow flight, no flicker or jumps?
Cost: console, camera still, once filled in: `ab bigworld.impostor.enabled false,true` (cameras `ridge`, `overview`), `ab bigworld.canopy.enabled false,true`; camera `wood`: `ab bigworld.mesh.enabled false,true`.
Log: `tree model <path>: .. m high, crown .. m, triangles by level [..]` for each of the three, no `its trees are stand-ins`.
Reachable: `mw_exterior_bevy` `forest_lab_tests::`.
