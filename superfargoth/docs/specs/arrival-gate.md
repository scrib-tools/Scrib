# Arrival gate: finished loads reach the renderer a few MiB a frame

Built 2026-12-25 (`sf_arrivals_bevy`, `sf_world_bevy/src/arrivals.rs`), written down the same day after the code. Off as shipped;
no frame time measured. How it works now: `docs/wiki/engine/streaming.md`.

## Goal

A fast walk across cells finishes many texture and model loads in one frame, and all of them are uploaded in that frame. The gate
lets them through under a byte budget, so the work is spread over the next frames and none of them is long.

## Owner

"do the most we can to improve the FPS, implement everything we can" (2026-12-22). It changes no look, so there is no page with options.
Open: its cost and gain in the running game (`ab stream.arrivals.paced false,true`), before it may be on.

## Industry comparison

Opened 2026-12-25. All three put a limit on the uploads of one frame and let the rest wait; they differ in the unit.

| Engine | Limit | What waits |
|---|---|---|
| Unity ([`QualitySettings.asyncUploadTimeSlice`](https://docs.unity3d.com/ScriptReference/QualitySettings-asyncUploadTimeSlice.html)) | CPU time, 1 to 33 ms a frame | texture and mesh data, through a ring buffer of fixed size |
| OpenSceneGraph ([`IncrementalCompileOperation.cpp`](https://github.com/openscenegraph/OpenSceneGraph/blob/8cead3e3340e521726127e1c7aa802c1a37b6214/src/osgUtil/IncrementalCompileOperation.cpp), lines 459-461, 684-701) | half of the frame time that is left, at least 1 ms, and at most 20 objects | whole sets: a model joins the scene when its set is compiled |
| Bevy 0.20 ([`render_asset.rs`](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_render/src/render_asset.rs), lines 405-470; read in our vendored copy) | bytes a frame, soft: one asset larger than the budget still goes | the asset, but the entity that uses it is already drawn |

We take Bevy's unit and rule (bytes, soft) and OpenSceneGraph's place: the wait comes before the object is in the scene. A limit in
time adapts to the machine and would be the next step if one number does not suit both presets.

## Reuse check

Bevy's own limiter does the same one step later and is off here: a mesh instance collected while its upload was held back was never
rebuilt, objects vanished (`docs/ledger/streaming.md`, 2026-10-11). Turn the gate into Bevy's limiter once Bevy collects such
instances again. The in-flight caps of the scheduler ([streaming](streaming.md), "Scheduler and budgets") limit what is asked for, not
what arrives together. No crate was searched for: the gate is one future and a queue, 230 lines with its tests.

## Design

- The loaders of `.ktx2` and `.sfmesh` await `ArrivalGate::admit(bytes)` before they return: a held asset is simply still loading.
- First come, first served. A load dropped while it waits leaves the line. No budget: nothing waits.
- `stream.arrivals.paced` (off), `stream.arrivals.mib_per_frame` (8, a guess). No budget behind a held reveal or in a burst.
- Gauges `stream/arrivals/bytes`, `waiting`, `waiting_bytes`.
- Not covered: `.dds` and `.tga` (Bevy's loader), the far field's and the precombines' files, a cell's static scene.

## Verification

Counts in headless tests: `sf_arrivals_bevy`, `sf_world_bevy` `tests_arrivals.rs`. Then the bench above: p99 and frames over 25 ms of
the Medium walk.
