# Handoff: call-outs (lane solid, 2026-12-25)

**Try it:** `cargo run -p sf_sample callouts`. Walk up to the two blue foes until one shouts, run behind the grey wall on the right and wait, step out again, then fight one down. Look for: words over the head of who speaks; "Where did you go?" when you hide, "Found you!", "Gone, then.", "That hurt badly!", "You killed them!". The switch is `ai.callouts.enabled` (Ctrl+F3, "Shouts in fights and searches"); off, only the first shout is left. **Nobody has seen it yet.**

Row `call-outs` of `NEXT.md`, branch `claude/after-call-outs`, from `claude/after`. Slices 1 to 3 of 4 are built. CI never ran it.

- Spec: `superfargoth/docs/specs/call-outs.md` (sources, record, slices as built). Page: `docs/reviews/sheet-call-outs-2026-12-25.html`, two questions, no answer yet: how talkative (the sample has B), and whether Morrowind shows "lost you" and "gave up" as subtitles.
- When: `sf_ai/src/callout.rs`, `sf_ai_bevy/src/callouts.rs`. Who and what: the bark queue, `sf_rpg/src/barks`. Words over a head: `sf_ui_bevy/src/over_heads.rs`. The sample: `src/shouts.rs`, `records/callouts.ron`, `tests/it/callouts.rs`.
- One more call-out needs: a record and a rule in `records/callouts.ron`, its words in `l10n/en/sample.ftl`.

**Next:** slice 4, Morrowind: register `CALLOUT_KIND`, call `AiCallouts::read`, a file with `Hurt` to `bark.hit` and `Finds` to `bark.attack` in option B's numbers; the wall is answered there already (`Heard` in `mw_rpg_bevy/src/dialogue/barks.rs`) but `barks.occluded_mul` is 1 until it was heard.

**Known**
- The words show through walls: one who speaks near you behind a wall gives its place away.
- `barks.tick_budget_ms` (0.2 ms of wall clock) puts a line off on a slow machine; after 1.5 s it is dropped.
- The brutes hit each other when both strike at you; then "That hurt badly!" comes without a blow of yours.
- One who gives up on a target that a script made forgotten while searched for says "gave up" too. A spell's harm counts as far as its host tells it (`AiDamaged::harm`).

**Lines for the shared lists.** ROADMAP: call-outs `[~]`, slice 3 of 4. `visual-checks`: scene `callouts` of the sample, awaiting owner. `docs/ledger/ai.md`: 2026-12-25 call-outs as records on awareness, blows and deaths (`call-outs.md`); a speaker gap of 4 s swallows "found you" when a search lasts a few seconds. CHANGELOG: foes in the sample say that they lost you, found you, gave up, are hurt or lost a friend.
