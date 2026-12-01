# AI debug labels: how engines show what an NPC is doing, where and why (AIL-R, 2026-12-01)

Research for the AI test lab (lane roadmap `docs/roadmaps/ai.md`, rows AIL-*): labels over the NPCs of a test scene that
say "doing what -> where / why". Sourced only; **U** = could not be read in full in this run, used only as a pointer.

## 1. What we have (code, 2026-12-01)

- `sf_ai_bevy` `gizmos.rs` (AI3, feature `debug`, console `ai.gizmos`): the **selected** actor only (`AiSelected`, set
  with `ai.select <id>` or a console click, `console.rs:17-21`): ring at the feet coloured by the last plan outcome,
  text above the head from `overlay_lines` (`lib.rs:451`): id, decision tick + tier + outcome, the plan with the running
  step in brackets, the operator and its status. World-space stroke text facing the camera, 0.12 m high, fixed size.
- `perception_gizmos.rs` (AI26, console `ai.perception`, off by default): **every** observer within a draw distance of
  the camera: cones, band colour, LKP, search hold, `AiDebugGoal` line; the selected one adds a ring and all LKPs.
- What the overlay cannot say today: the directive stack's top entry (kind, `DirectiveSource`, `origin` record,
  `Limit::Until`, `directive.rs:113-196`), the destination of a `GoTo`/`UseNear`, the tier (`sf_ai::Tier`
  Logical/Reduced/Full, `alloc.rs:44`) as a colour, the path. So "why" and "where" are missing; "doing what" is HTN
  vocabulary (task/operator names), not the directive a tester reasons with.
- Levels: `levels/perception-lab.ron` (AI47, scene `level-perception`, `scenes.ron:1301`) is the only AI lab.

## 2. Bevy native (0.20.1 source)

- `Gizmos::text` / `text_sections` (`bevy_gizmos-0.20.1/src/stroke_text.rs:211, 253`): immediate-mode stroke-font text
  placed by an `Isometry3d`, **"Only ASCII characters in the range 32-126 are supported"**; `text_sections` colours each
  section separately (one line can carry a tier colour and a source colour). `font_size` is in world units when drawn
  in 3D, so a fixed size shrinks with distance; no shadow or background.
- `Camera::world_to_viewport` (`bevy_camera-0.20.1/src/camera.rs:580`) projects a world point to the viewport: the way
  to keep a label a constant pixel size (either scale the stroke text by distance or place UI text there).
- UI `Text` nodes positioned from `world_to_viewport` give a real font (non-ASCII, shadows via the theme) but need an
  entity pool kept in sync with the NPC set; gizmo text needs no state. Nothing in Bevy draws per-entity debug labels
  for you.

## 3. Crates

- `bevy_mod_billboard` (lib.rs, docs.rs 0.7.0): billboard text in world space; its latest release targets Bevy 0.14
  (per the crate pages), so no Bevy 0.20 path without a fork. Rejected (stuck on an old Bevy); not needed either, the
  gizmo text already faces the camera.
- No maintained Bevy 0.20 crate for AI debug labels found (search 2026-12-01).

## 4. Industry

**Unreal Engine (read in full, UE 5.9 docs):**
- Gameplay Debugger: **one selected actor**: "To select an enemy for debugging press the apostrophe (') key while
  pointing to that enemy onscreen"; categories toggled on the numeric keypad: Navmesh, Basic, Behavior Tree, EQS,
  Perception, "plus 5 categories to use by projects"; `EnableGDT` cheat
  ([using the gameplay debugger](https://dev.epicgames.com/documentation/en-us/unreal-engine/using-the-gameplay-debugger-in-unreal-engine)).
- AI Debugging: the AI category's fields are "Controller Name", "Pawn Name", "Movement Mode (Base)", "Nav Data (Path
  following)", "Behavior (Tree)", "Active task", "Gameplay tasks", "Montage"; Behavior Tree shows the executing branch
  and Blackboard keys; Perception draws sight lines and a "Last Known Location" sphere. "Above the Pawn in the Level,
  you will see the assigned AI Controller Class and Pawn Class": a short label over the pawn, the detail on the HUD
  ([ai debugging](https://dev.epicgames.com/documentation/en-us/unreal-engine/ai-debugging-in-unreal-engine)).
- Settings: "Display" holds canvas padding and text shadow, i.e. the text is HUD-canvas (screen-space) text with a
  shadow, not world geometry
  ([gameplay debugger settings](https://dev.epicgames.com/documentation/unreal-engine/gameplay-debugger-settings-in-the-unreal-engine-project-settings)).
- Navmesh debug is culled by distance (`ai.debug.nav.DrawDistance`, `ai.debug.nav.DisplaySize` in tiles)
  ([console variables reference](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-console-variables-reference?lang=en-US); search excerpt, U).
- Mass Debugger: editor tabs (processors, entities, fragments); `EnableGDT` "to select an entity", i.e. crowds too go
  through one selected entity; no per-entity world text documented
  ([mass debugger overview](https://dev.epicgames.com/documentation/unreal-engine/mass-debugger-overview)).
- Visual Logger records per-actor shapes and text over time for replay (`UE_VLOG`, `GrabDebugSnapshot`)
  ([visual logger](https://dev.epicgames.com/documentation/en-us/unreal-engine/visual-logger-in-unreal-engine); 2015 blog, U). Our `AiTraces` is the
  same idea without the viewport; recording stays P2 (ai.md Industry comparison).

**Other engines and games:**
- Decima: Tim Verweij, "From Byrd Box to Debug Boxes: HTN Introduction and Application in DECIMA" (2026): "how we debug
  our HTN decompositions in-game"; the slides (>10 MB PDF) could not be read: **U**, what a debug box shows is unknown.
- CryEngine 5: manual pages "Modular Behavior Tree Debugging" and "AI Debugging" exist (in-game visualization and
  execution history, `ai_DebugDraw` = 1 turns the AI debug view on, per search excerpts); page bodies not read: **U**.
- The Division (Snowdrop): tools to debug a behaviour tree live, per NPC, in an online instance (GDC 2016, Gillberg;
  [Game Developer summary](https://www.gamedeveloper.com/design/enemy-ai-design-in-tom-clancy-s-the-division), U).
- Labels over **every** agent: an indie devlog shows "debug name and current intent summary" above each agent and notes
  it is what makes groups readable
  ([UtilityBrain devlog](https://lustoverreality.itch.io/adventurous-monster-breeder/devlog/1564520/building-utilitybrain-why-my-ai-debugger-became-one-of-the-most-important-tools-in-my-game));
  GameDev.net "Visual Tools For Debugging Games" draws labels attached to moving objects
  ([tutorial](https://gamedev.net/tutorials/programming/general-and-gameplay-programming/visual-tools-for-debugging-games-r3976)). Weak sources (not shipped AAA), U.
- Cyberpunk 2077 (REDengine), RDR2/GTA (RAGE), KCD/KCD2 (Warhorse CryEngine): no public material on their in-world AI
  debug views found in this run (KCD2 GDC talk is about GOAP + MBT, not its debugger). Nothing claimed.

## 5. What this means for AIL-S (recommendations, not yet spec)

1. **Two levels, as UE does:** a short label over every NPC in range (UE's class label over the pawn; the devlog's
   "intent summary") and the full overlay on one selected NPC (UE's apostrophe pick; our `AiSelected`). Keep
   `overlay_lines` for the selected one; add a two-line label for all.
2. **Label content = the tester's words, not HTN names:** line 1 "doing what -> where" from the top served directive
   (kind + destination place/cell, else the running operator); line 2 "why" from `DirectiveSource` + `origin` + `Limit`
   (e.g. "schedule: <origin> until 18:00", "ambient: storm shelter", "record"). The framework prints only ids and the
   game's names through an adapter hook (no Morrowind names in `sf_*`). Tier as the label colour; a path line to the
   destination (the corridor's waypoints when tier 2, else a straight dashed line).
3. **Readable at a distance:** UE's text is screen-space with a shadow. With Bevy's stroke text, scale the font by
   camera distance (via the view's projection) so it stays a constant pixel height, or use UI text placed by
   `world_to_viewport`. Pick in AIL-S; stroke text is ASCII only, so NPC names outside ASCII need the UI route or a
   fallback.
4. **Declutter:** a draw distance and a nearest-N cap (UE culls navmesh debug by distance; nothing public on label caps
   for crowds); both are dev-tool presentation values, documented as such (`perception_gizmos.rs` precedent).
5. **Selection without the console:** UE picks by pointing at an actor plus a key. The lab needs a key that is not
   bound by the game (check `mw_controls_bevy` defaults) to select the NPC under the crosshair, with a visible
   confirmation (owner rule).
