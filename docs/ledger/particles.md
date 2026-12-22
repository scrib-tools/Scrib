# Ledger: particles (effects from text files, bevy_hanabi)

Format: `date | tried | result | verdict | commit or doc`. Newest first.

2026-12-22 | Plays and stops in one message queue instead of two; the game wired (`mw_fx_bevy`), off | Two queues lose the order within a frame: stop k then play k ended the new one. One enum keeps it (`requests_of_one_frame_keep_their_order`, real renderer on llvmpipe). Not run in the game, no ms | Kept; `fx.enabled` off until the owner's look and a cost in the running game | particles.md Request
2026-12-22 | The falls' spray on the shared fog functions, drawn on llvmpipe before and after (its test's adapter filter opened for the run, not committed) | Same numbers both ways: against a fog of 0.29 the mist keeps 0.41, droplets 0.31. The mist misses the test's 0.06 on llvmpipe with the old shaders too, so that test still skips CPU adapters | Kept; whether a GPU passes was not run | 1b69deb8
2026-12-22 | bevy_hanabi 0.20 without a GPU (llvmpipe, Mesa 25.2.8): 24 assets of `sf_fx_bevy`, one picture | Compute and drawing run; all 24 drawn in their places, 15 pipelines, six tests in 12 s. A pipeline whose shader has not arrived yet shows as `Err(ShaderNotLoaded)` for some frames: no failure | Renderer tests accept CPU adapters | dc7feb50
2026-12-22 | The first burst of a new shader: hanabi's `is_ready` leaves out the drawing pipeline | `ready.rs` watches hanabi's render pipelines from the render world; a 0.3 s burst is seen on its first play | Kept: only the first burst of a shader waits | dc7feb50
