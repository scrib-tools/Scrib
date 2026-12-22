# Visual checks: big-world rendering

Open checks of the forests (BW-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md). Spec:
`superfargoth/docs/specs/big-world-rendering.md`.

### BW-far: the far forest, drawn by the ground itself (`scene level-forest`; built 2026-12-22)

Status: awaiting owner.
Built: past the last single trees the ground draws the forest (cover, colour, height and shade measured from the level's own trees), on 32 km of made-up hills. Around the camera single trees stand (plain trunk-and-crown stand-ins, no models yet, no wind), to about 200 m. **Between them and the far forest at about 2 km the ground is bare** (both farther at a higher render resolution): the middle distance is the next slice.
Launch: `bash bevyrrowind/tools/owner_launch.sh scene level-forest` (camera `ridge`, 10:00, clear, `--set bigworld.canopy.enabled=true --set bigworld.mesh.enabled=true`; both off in the game).
Do: panel (Insert), Go to camera `ridge`, `clearing`, `skyline`, `overview`; toggle Near trees and Far forest; try trees, lift and shade. After a start, a jump or a change of trees it fills in from near to far for some seconds. `wood` stands among the near trees; "Drawn while at least this tall" moves their edge.
Questions: 1. From the ridge and the overview, does it read as a forest to the horizon? 2. Is the raised outline of the wooded ridge (`skyline`) acceptable? 3. Does it stop cleanly at the clearing and below the bare tops? 4. Is it calm in slow flight, no flicker or jumps?
Cost: console, camera still, once filled in: `ab bigworld.canopy.enabled false,true`; near trees, camera `wood`: `ab bigworld.mesh.enabled false,true`.
Reachable: `mw_exterior_bevy` `forest_lab_tests::`.
