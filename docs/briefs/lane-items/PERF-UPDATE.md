# `Update` systems of saves, audio and weather: slices, best first (read against the code 2026-12-23, nothing run)

Small gain: about 0.10 of 7.03 ms traced. One commit per slice, a test that counts runs with a probe system in the set.

Bevy 0.20.1, from source: a set's condition is evaluated once, before its first system. Several `.run_if` are all evaluated: write one closure per set.
`on_message` keeps its own cursor, a skipped system's cursor may lag: nothing is lost if the condition reads every message the set reads. Read all
cursors before `||`. A change seen by the condition is still seen by the skipped system.

1. [x] **`mw_saves_bevy`** (10 systems to 0). `menu.rs:103`: `open, host, checked, relist, pictures::arrive, checks::arrive` in one set, `display` stays outside.
   Runs when `UiRegistryRes` exists and: unread `OpenSaveLoad`/`SaveLoadEvent`/`VerifyDone`/`SaveDone`, a `SaveLoadScreen` entity, check rows or a running check, `shots.read` not empty
   (not `shots.on` alone: it would stay true for ever). `death.rs:41`: both resources, and dead now, dead last frame (`Local`), `stack.is_open(DEATH)`, a `DeathScreen`, unread `DeathScreenEvent`.
2. [x] **`mw_audio_bevy`** `script_sound.rs:63` (4 to 0): unread `LoadDone`/`ScriptSay`/`ScriptMusic`, the switch differs from a `Local<Option<bool>>`, or `lines` not empty.
   Left out: `add_footsteps` as required components (it panics if an archetype with `Mover` exists; a test names the system).
3. [x] **`sf_weather_bevy`** `lib.rs:307` (`apply_lightning`, `draw_bolts` to 0): `PendingThunder`, `BoltPool` become resources; runs with a live flash, lightning in the frame, thunder pending, the pool not
   spawned or warming, or `pool.outdoors` differing from the precipitation switch. Check first: the order against the writers of `Precip.enabled` (`exterior.rs:1889`, `1919`).
4. [x] **`sf_audio_bevy`** (14 systems to 5 and 2 conditions; `play_cues` waits by itself, or every step on a road would wake the other seven; the contacts' clock is moved by `fade_voices` in a frame `play_contacts` skips). As planned: the eight request handlers in one set. Runs on an unread request, a voice without a sink, changed volumes/mute/outdoors, `mixer.outdoor` moving, ambience
   beds, an unstarted emitter, a slide. Pitfall: `play_contacts` advances its clock every frame (`contacts.rs:153`); after a pause `wait(gap - dt)` first, then `tick(dt)`. `log_events` becomes a helper at the writers.
5. [x] **Less work, same systems:** `region_one_shot_sets` compares in place instead of building a `Vec`; `duck_buses` asks only the voices on a bus a rule waits for.
   `surface::advance` marks `WorldSurface` changed only for a step, a new grid or a clock set back (it compares the generation and `t_h`; nobody reads that mark yet).

Not worth it: single small systems whose condition costs as much (`gate_fade`, `keys`, `notices`, `emit_cues`, door sounds). `evaluate` and `update_map` less often is the only larger gain, but it changes the look: a switch, off.
