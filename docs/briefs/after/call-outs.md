# Handoff: call-outs (lane solid, 2026-12-25)

Row `call-outs` of `NEXT.md`, branch `claude/after-call-outs`, from `claude/after`. **Nothing to see or hear yet:** slice 1 of 4, the engine decides who says what and when. Ran in the session: all tests of `sf_ai`, `sf_ai_bevy` and `mw_devtools_bevy`, clippy of these and `sf_sample`. CI never ran it.

- Spec: `superfargoth/docs/specs/call-outs.md` (sources, record, slices). Page: `docs/reviews/sheet-call-outs-2026-12-25.html`, two questions: how talkative (A, B, C; recommended B), and whether Morrowind shows "lost you" and "gave up", for which it has no voice, as subtitles (recommended: yes).
- Built: `sf_ai/src/callout.rs` (record `sf.ai.callout`, the states of a hunt), `sf_ai_bevy/src/callouts.rs` (feeds it, sends `BarkCue`). Switch `ai.callouts.enabled`, off. No game or sample loads the record kind yet, so switching it on does nothing until slice 3 or 4.
- One more call-out needs: a record in a file.

**Next**
1. Slice 2, the wall: `BarkHost::muffled(pos)` (default `false`) and `barks.occluded_mul` in `sf_rpg/src/barks/mod.rs`, asked in `run_with_recall` after the range check; bind the tunable where the others are (`mw_rpg_bevy/src/dialogue/barks.rs` `bind_settings`).
2. Slice 3, the sample: register `CALLOUT_KIND` in `sf_sample/src/content.rs`, call `AiCallouts::read`, a host that runs `BarkQueue` with `Says` as its facts (`talk.rs`), words over the head (projection as in `sf_ai_bevy/src/labels_draw.rs:200`), level `callouts` with two brutes and a wall.
3. Slice 4, Morrowind: register the kind, a file with `Hurt` to `bark.hit` and `Finds` to `bark.attack` in option B's numbers.

**Known:** one who gives up on a target that was made forgotten by a script while searched for says "gave up" too. A spell's harm counts as far as its host tells it (`AiDamaged::harm`).

**Lines for the shared lists.** ROADMAP: call-outs `[~]`, slice 1 of 4. `docs/ledger/ai.md`: 2026-12-25 call-outs as records on awareness, blows and deaths (`call-outs.md`); Half-Life 2 and The Dark Mod have the events in code, OpenMW has none for a search. CHANGELOG: the engine knows when a hunter would say "lost you" (off).
