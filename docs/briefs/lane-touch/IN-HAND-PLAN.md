# The map and the journal in the hands: what the code has, and the cut (2026-12-23, by reading only)

Rows 2 and 3 of `docs/briefs/lanes/touch.md` on `claude/orders`. "Inferred" = not read directly or run. Design: `superfargoth/docs/specs/map-in-hand.md`.
Paths: `mw_X` = `bevyrrowind/crates/mw_X/src`, `sf_X` = `superfargoth/crates/sf_X/src`. Lines are of 244244c1d.

**Main finding: `book.read` would not look held, nor would a `map.read` copied from it.** Its default `FollowHand` motion hangs the prop on the right hand's
animated bone (`sf_interaction_bevy/object_use.rs:689`); that hand gets an IK target only in a clip window or while leaving a grasp (`:734-748`), and there is no
clip. Only the left hand would reach (`:778`; inferred). Needed: one generic prop motion that holds the prop at a point relative to the body; both hands then reach by `:778`.

## What exists
- Two-hand IK of the player: `mw_player_bevy/grip.rs:75-150` feeds `UseHands`. `slot_use.rs` is the walkers', not the player's. First-person arms copy the body while hand IK
  is on (`fp_arms.rs:133-136`), but have their own projection: a plain world sheet may not line up (inferred).
- Starting a use on a prop of one's own without a physics body: `lead_in.rs` `run` (~203) is the pattern (`StartUse` on a spawned prop). `held_host::place` writes `HeldAttach`, read
  by the physics carry only: a sheet needs a small placing system from `UseProp`. A `StandIn` stops at its `length_s`: not for reading.
- No sheet mesh, no `map.read`, no page light, no camera seam that faces a page (`PlayerCamera`, `sf_camera_bevy/lib.rs:237`).
- Map key: `UiAction::OpenMap` -> `toggle` (`mw_rpg_bevy/map_ui.rs:266`) -> `UiScreenRoot("map")` + `MapScreen`. Closed by the key or Back only. The world runs on.
- End on move, jump, hit: `HoldEnd`, `sf_interaction_bevy/held.rs`, tied to placed objects: share the logic.
- No UI is drawn on a mesh anywhere. Pieces: UI-only `Camera2d` (`mw_exterior_bevy/exterior.rs:1339`), `UiTargetCamera` (`sf_combat_bevy/marker.rs:188`), a runtime image as a material's
  texture (`mw_exterior_bevy/level.rs:583`), mips as in `sf_water_bevy/caustics.rs`. A custom pointer on the image should be picked (inferred); hover and wheel of the map read `PointerId::Mouse` only
  (`sf_ui_screens/map_screen.rs:420`).
- Journal: view-model `JournalScreen` (`sf_rpg_ui/screen.rs:73`), pages `LinePaginator` (`book.rs:123`), screen `JournalUi` (`sf_ui_screens/journal.rs`), data `impl JournalSource for Rpg`
  (`mw_rpg_bevy/dialogue.rs:670`), follow `JournalIntent::Track` -> `TrackAsked`. Opened by a raw key J (`dialogue.rs:1830`). It pauses the world (`:1364`); reaches run on game time, so paused
  hands would freeze (inferred).
- Books: `ReadOpen` (`mw_rpg_bevy/reading.rs:68`) -> `open_text` (`:157`) -> `RichReader` (`sf_ui_bevy/reader.rs`).
- `claude/lane-menu` changes `reader.rs`, `text_measure.rs`, `journal.rs`: have it in `main` before S7. Nothing in-hand is built on other lanes.

## The cut, one commit each (S1, S2, S4, S5 are shared by map and journal)
1. **S1** a prop motion held relative to the body (`sf_interaction`, `sf_interaction_bevy` `object_use.rs`). Test: made-up class, both hands on their grips, the prop follows a turning body.
2. **S2** the player's "hold to read" host (new module in `mw_player_bevy`), records `map.read` and its prop class, a small level with scene and visual check, switch `map.hand.enabled` off (H2, the first look).
   Test: open -> `ActiveUse`, both hands' weight 1, close removes everything. Risks: arm reach by race, a weapon or torch in the hand, first person.
3. **S3** `MapScreen` takes any pointer (hover, wheel). Small, can go first.
4. **S4** a page surface: UI root -> image camera -> material, mesh UV -> pointer, stick moves it, redrawn on change only; mips as a commit of their own. Test: UV -> pixel -> the pin is hit.
5. **S5** reading camera (a pose that fills `page_fill`) and interruptions (hit, move, jump, fall, water). Tests: the framing maths, each cause closes it.
6. **S6** the map key: switch on -> in the hand, off -> today's screen; page light. Test: both arms, the switch in the catalog.
7. **S7** the journal: design section first, then `journal.hand.enabled` off, `JournalUi` on the page image, `book.read` with S1's motion. Test: turn a page, follow a quest through the page.
8. **S8** books and notes through `open_text` on the same host.

To settle in S7's design, from opened sources (decided by the agents, owner to confirm): whether time runs on, as with the map; where the quest list and the follow button go on a two-page book.
