# AI debug labels: what every NPC is doing, where, and why (`sf_ai_bevy`, AIL)

Spec AIL-S (2026-12-01). Research: `docs/research/ai-debug-labels-2026-12-01.md` (AIL-R). The test level that shows
them (the AI lab) is specified game-side: `bevyrrowind/docs/specs/test-levels.md` "AI lab". Lane roadmap
`docs/roadmaps/ai.md` rows AIL-*.

## Goal

A tester (the owner) standing in the AI lab sees, over every NPC near the camera, one line saying what it is doing and
where it is going, and one saying why (who asked: its record, a schedule window, free time, a script, a quest), a path
line to where it is going, and the label's colour saying how finely it is simulated (tier). One NPC, the selected one,
keeps today's full plan overlay (AI3). Today the overlay covers only the selected NPC, speaks HTN names, and says
nothing of where or why (research §1).

## Reuse check (rules 0-2)

- **Bevy 0.20.1:** `Gizmos::text_sections` (`bevy_gizmos-0.20.1/src/stroke_text.rs:253`) draws immediate-mode
  stroke text with one colour per section, no state to sync; ASCII 32-126 only, size in world units.
  `Camera::world_to_viewport` (`bevy_camera-0.20.1/src/camera.rs:580`) and the view's projection give the scale for
  a constant pixel height. Chosen: gizmo text, as AI3 and AI26 already do; no UI tree.
- **Crates:** `bevy_mod_billboard` targets Bevy 0.14 (no 0.20 path); nothing else for AI labels (research §3).
- **Ours:** `gizmos.rs` (AI3, the selected overlay), `perception_gizmos.rs` (AI26: every observer within a draw
  distance, the precedent for an all-NPC overlay), `AiSelected`, `overlay_lines`, `AiDirectives`, `sf_ai::Tier`.

## Industry comparison

| Ours | UE (Gameplay Debugger, AI Debugging, research §4) | Verdict |
|---|---|---|
| Full overlay on one selected NPC | one selected actor, picked by pointing + a key | match (pick key: game side, the lab) |
| Short label over every NPC in range | a short label over the pawn (controller and pawn class) | match, but ours says what the tester needs (doing / where / why), not class names |
| Constant pixel height text | HUD canvas text with a shadow (screen space) | match in size; no shadow (stroke gizmos have none): gap, logged in the industry audit if the owner finds labels hard to read |
| Range + nearest-N cull | navmesh debug culled by distance (`ai.debug.nav.DrawDistance`, U) | match |
| Recording / replay | Visual Logger | gap kept: P2 (ai.md Industry comparison) |

## 1. What a label says (framework text, `sf_ai_bevy::labels`)

`label_lines(stack, tier, names) -> [String; 2]`, plain strings so tests check them exactly; `names` is the game's
hook (§3). From the directive the stack **serves** (`DirectiveStack::serving()`, `sf_ai/src/directive.rs:535`: what
fills `TraceEntry::directive`; none: line 1 `idle`, line 2 `no directive`):

- **Line 1, doing what -> where:** an exhaustive `match` on `DirectiveKind` (`directive.rs:52-70`; append-only, so a
  new kind fails to compile until it has a line): `GoTo(to)` -> `go to <place>`; `StayNear { home, .. }` -> `stay
  near <place>`; `UseNear { place, want, .. }` -> `use <want tags> at <place>`, and once a slot is claimed `<op>
  <slot tag>` (e.g. `sitting seat`) from the running operator (`overlay_lines`' operator); `Use(id)` -> `use
  <names.object(id)>` (`PlacementId`); `Follow(a)` / `Fight(a)` -> `follow` / `fight <actor hex>`; `Escort { who, to
  }` -> `escort <actor hex> to <place>`; `Custom(id)` -> `custom <id>`. `<place>` = `names.place(location)`.
- **Line 2, why:** `<source>` as its serde snake name (`record`, `schedule`, `ambient`, `memory`, `script`, `quest`;
  `snake_name`, so a new unit variant prints without a change here), then:
  - `: <names.origin(origin)>` when the origin is set and is not the actor's own record (Morrowind record packages
    carry the NPC's id as origin, `mw_ai/src/packages.rs:183-185`; a schedule its pattern id, `sf_ai/src/
    schedule.rs:490`);
  - for `ambient`, the framework's own words: `: shelter` (`sf_ai::free_time::is_shelter`, `free_time.rs:171`) or
    `: lamp round` (`is_round`, `:178`); ambient directives carry no origin;
  - ` until HH:MM` for a `Limit::Until` (time of day on the AI calendar's day length) or ` for N min` for
    `Limit::For`.
  E.g. `schedule: shop until 20:00`, `ambient: shelter`, `record for 120 min`, `record`.
- **Colour (the whole label):** by tier: Full (tier 2), Reduced (tier 1), Logical (tier 0, drawn only when its body
  is spawned). Palette = `perception_gizmos.rs`' existing dev colours (world gizmos read no `ui.theme`: the theme is
  CSS for the UI tree, `sf_ui/src/records.rs` `ThemeDef`). Selected NPC: white, plus today's full overlay above.
- **ASCII:** the stroke font draws ASCII 32-126 only and leaves a blank advance for anything else (`StrokeFont::
  advance`, "used for unsupported glyphs"); `label_lines` writes `?` instead, so a dropped character shows.

## 2. Drawing (`sf_ai_bevy::labels`, feature `debug`)

- Console variable `ai.labels` (bool, off by default; the lab's scene turns it on with `--set ai.labels=true`).
  Console variables are tunables (`sf_console_bevy/src/lib.rs:4`), so `--set` reaches it; it and `ai.labels.*` go in
  the game `CATALOG` (else `FailOnRefusals` warns "declared but not in ... CATALOG").
  Drawn only with Bevy's gizmo plugin (headless tests have none), after transform propagation, like `gizmos.rs`.
- **Who:** every `AiActor` with a spawned body (`GlobalTransform`) within `ai.labels.range_m` of the active camera,
  nearest first, at most `ai.labels.max`; the selected NPC always (it may be farther).
- **Where:** above the head (the body's height, as `gizmos.rs` `TEXT_LIFT`), facing the camera, scaled each frame
  so the text is `ai.labels.text_px` pixels high at the 1080p reference (perspective: world height = px x distance x
  2 tan(fov/2) / viewport height; scaled with the viewport like the UI's `text_px`).
- **Path line:** from the feet to the destination of line 1: the corners of the body's `NavCorridor.corridor`
  (`sf_nav_bevy/src/corridor.rs:125`, `Option<PathCorridor>`) when it has one, else a straight line; none for
  `idle`, `Follow` and `Fight` (no place).

### Tunables (`ai.labels.*`, scope `Dev`, all `Guess`; registered by `AiPlugin`, game catalog entry)

| name | default | range | unit | help |
|---|---|---|---|---|
| `ai.labels.range_m` | 40 | 5-200 | m | labels drawn within this distance of the camera |
| `ai.labels.max` | 16 | 1-128 | count | at most this many labels, nearest first |
| `ai.labels.text_px` | 14 | 8-48 | px at 1080p | label text height on screen |
| `ai.labels.pick_px` | 64 | 8-400 | px at 1080p | `pick_actor` takes the head nearest the point within this |

Rebuilt from the `Tunables` store on change (`AiLabelSettings`); a headless test sets `ai.labels.max = 1` through the
store and checks `labelled(...)` picks one actor.

## 3. Game hook (`sf_ai_bevy::AiLabelNames`, resource holding a `Box<dyn LabelNames>`)

`trait LabelNames { fn place(&self, &Location) -> String; fn origin(&self, &RecordId) -> String; fn object(&self,
u64) -> String; }`. Default (no game hook): `place` = worldspace id + rounded metres, `origin` = the record id,
`object` = the id in hex. The framework never names a game's places or records (litmus test). Morrowind's hook
(`mw_walkers_bevy`): `place` = the cell name, the interior's name, or the nearest slot or door within
`mw.ai.labels.place_near_m` (game tunable, 3 m, `Guess`; `chair`, `door to <cell>`), else the cell name; `origin` = the schedule pattern's short name (`mw.shop` -> `shop`),
a script's or quest's id; `object` = the placement's record id.

## 4. Selecting without the console

`AiSelected` is today set by `ai.select <id>` or a console click, and the click selects nothing in the game (BG-107,
AI-20 failed). The framework adds `pick_actor(camera, viewport_point, actors) -> Option<ActorKey>`: the labelled
actor whose head projects nearest the point within `ai.labels.pick_px` (tunable, 64 px, `Guess`); the game binds it
(the lab: a key that picks at the screen centre, `test-levels.md` "AI lab"). UE picks the same way (point + key).

## Tests (AIL-1)

- `label_lines`: one exact pair per source (record, schedule with `Until`, ambient, memory, script, quest), per kind
  (`GoTo`, `StayNear`, `UseNear` before and after a claim, `Use`), empty stack, a `Limit::For`, a non-ASCII name.
- `labelled`: range and nearest-N order, the selected one kept past the range; the tunable override above.
- `pick_actor`: nearest projection within the radius; none outside it.
- Nothing is drawn headless (no gizmo plugin): the systems run and draw nothing.

## Build rows

- **AIL-1:** §1-§4 in `sf_ai_bevy` (`labels.rs`, console var, tunables + game catalog, `pick_actor`) and the
  Morrowind `LabelNames` in `mw_walkers_bevy`; tests above.
- The lab level and its keys: `test-levels.md` "AI lab" (AIL-2a, AIL-2b).

## Review (AIL-REV, 2026-12-01, against code at `f0c31e66`)

Fixed in this file: kinds are `GoTo(Location)` and `Use(PlacementId)` (not struct variants), and `Follow`, `Escort`,
`Fight`, `Custom` had no line (now an exhaustive match); "top served entry" is `DirectiveStack::serving()`; Morrowind
record packages' origin is the NPC's own id, not the package kind (the hook claimed `AI_W -> wander`): the why line
omits it; ambient directives carry no origin, so shelter / lamp round come from `free_time::is_shelter` / `is_round`;
the stroke font leaves unsupported glyphs blank (not `?`), so `label_lines` substitutes; `--set ai.labels=true` works
because console variables are tunables, and they need catalog entries. Game-side lab fixes: `test-levels.md` "AI lab"
review note.

## As built (AIL-1, 2026-12-01)

`sf_ai_bevy/src/labels.rs` (every build): `label_lines(stack, names, world, activity)`, `actor_label`, `labelled`,
`pick_actor`, `destination`, `world_height`; `LabelNames` takes `&World` (a game reads its indices) and has an
`activity(world, entity)` hook that replaces a `UseNear` line once the body holds a slot; `Record` directives omit
their origin (it is the actor's own record); `Limit::For` prints the minutes left; a suspended stack reads `busy` /
`<top source> waits`; actor and placement hex are the low 32 bits. `labels_draw.rs` (feature `debug`): an exclusive
`collect` fills `AiLabelFrame`, `draw` turns it into gizmos; `pick_in_view(world, point)` for the lab's key. Console
variables need no catalog entry (the catalog check skips location-less tunables, `perf/tunables.rs:239`); the
`ai.labels.*` list, `sf_ai_bevy::slots` (was missing) and `mw_walkers_bevy::labels` are in `CATALOG`. Morrowind hook:
exterior places print the grid square (`exterior x,y`): region names live in `mw_rpg_bevy`'s record tables.
