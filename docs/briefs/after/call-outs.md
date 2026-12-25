# Handoff: call-outs (lane solid, 2026-12-25)

**Try it:** `cargo run -p sf_sample callouts`. Walk up to the two blue foes until one shouts, run behind the grey wall on the right and wait, step out again, then fight one down. Look for: words over the head of who speaks; "Where did you go?" when you hide, "Found you!", "Gone, then.", "That hurt badly!", "You killed them!". The switch is `ai.callouts.enabled` (Ctrl+F3, "Shouts in fights and searches"); off, only the first shout is left. **Nobody has seen it yet.**

Row `call-outs` of `NEXT.md`, branch `claude/after-call-outs`, from `claude/after`. All 4 slices are built. **Only slice 1 is in `claude/after`; 2 to 4 are on this branch, after the last cut.** CI never ran them. `claude/after` of 25 December, 21:45 is merged in: the sample's 6 call-out tests are green there. Before that merge, not again after it: the named tests of `sf_ai_bevy`, `mw_rpg`, `mw_mods`, `mw_rpg_bevy`, and clippy on these, `sf_ai` and `sf_sample`.

- Spec: `superfargoth/docs/specs/call-outs.md` (sources, record, slices as built). Page: `docs/reviews/sheet-call-outs-2026-12-25.html`, answered on 25 December: C, talkative, and subtitles where there is no voice. Both are built, in the sample and in Morrowind.
- When: `sf_ai/src/callout.rs`, `sf_ai_bevy/src/callouts.rs`. Who and what: the bark queue, `sf_rpg/src/barks`. Words over a head: `sf_ui_bevy/src/over_heads.rs`. The sample: `src/shouts.rs`, `records/callouts.ron`, `tests/it/callouts.rs`.
- One more call-out needs: a record and a rule in `records/callouts.ron`, its words in `l10n/en/sample.ftl`.

**In Morrowind** (off): switch on `ai.callouts.enabled` (console, or "Shouts in fights and searches"), then hide from a guard you fight. A subtitle such as "Where did they go?"; found again, its own battle voice; struck, its own cry. When: `bevyrrowind/base/records/callouts.ron`; the words without a voice: `bevyrrowind/base/dialogue/callouts.ron`.

**Next:** 0. The fault under "Known", first line. 1. Merge this branch into `claude/after`. 2. The owner's look at the sample's level `callouts`, then in Morrowind. 3. `barks.occluded_mul` is 1 in Morrowind until walls were heard; set it to the framework's 0.5 after that.

**Known**
- **"Ow!" can swallow "That hurt badly!"**, and any other word of the same person within 2 s (4 s in Morrowind): the queue's gap does not look at the urgency. Repair: spec, "Open". Until then `chance` of `sample/hit` turns the cries down.
- The words show through walls: one who speaks near you behind a wall gives its place away.
- `barks.tick_budget_ms` (0.2 ms of wall clock) puts a line off on a slow machine; after 1.5 s it is dropped.
- The brutes hit each other when both strike at you; then "That hurt badly!" comes without a blow of yours.
- One who gives up on a target that a script made forgotten while searched for says "gave up" too. A spell's harm counts as far as its host tells it (`AiDamaged::harm`).

**Lines for the shared lists.** ROADMAP: call-outs `[~]`, built, waits for the look. `visual-checks`: scene `callouts` of the sample, awaiting owner. `docs/ledger/ai.md`: 2026-12-25 call-outs as records on awareness, blows and deaths (`call-outs.md`); a speaker gap of 4 s swallows "found you" when a search lasts a few seconds. CHANGELOG: foes in the sample say that they lost you, found you, gave up, are hurt or lost a friend; in Morrowind too, switched off.
