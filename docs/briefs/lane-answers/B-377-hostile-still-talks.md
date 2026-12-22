# BG-377: an NPC who attacks you still offers a chat
**Goal:** someone hostile to the player offers no quick replies and cannot be talked to until the fight is over.

**Cause (read).** Nothing in the dialogue host reads who is hostile.
- An open offer ends only when its line is cut, time or distance runs out, the speaker is gone or mute, or a window opens:
  `ReplyOffers::tick` (`superfargoth/crates/sf_rpg/src/replies.rs:399`). `run_replies` (`mw_rpg_bevy/src/dialogue/replies.rs:178`) adds nothing.
- `talk_on_activate` (`mw_rpg_bevy/src/dialogue.rs:1524`) opens the window on anyone alive; its doc says hostility is "not modelled yet".

**OpenMW** (`apps/openmw/mwclass/npc.cpp:924-956`, branch openmw-49, opened today): alive and in combat with, or pursuing, this actor: no
talk, `FailedAction("#{sActorInCombat}")`. Combat with somebody else does not stop it. Leave the guard's own arrest talk alone.

**Change**
1. Engine, `sf_rpg/src/replies.rs`: `ReplyHost` gets `fn hostile(&self, speaker, player) -> bool`. `offer` refuses with a new
   `ReplyRefused::Hostile`; `tick` ends the offer `Cancelled` (beside `session_open`), so no "ignored" line is said.
   In `run_replies` call `offers.tick` before the picks, or a key pressed on the same tick still answers.
2. Game, `dialogue/replies.rs`: `Replies` reads `Option<Res<AiHostilities>>` (headless apps have none):
   `h.hostile(speaker, PerceptTarget::Player(HOST_KEY))`, as `rest.rs:209-213`. Both keys are the placement id (`walkers.rs:728`, `dialogue.rs:1360`).
3. Game, `dialogue.rs`: a gate system `.in_set(ActivationSystems::Gates)` over `PendingUses::uses_mut()`: a use by `PLAYER` that
   `runs_default(DefaultAction::Dialogue, verb)` on a living hostile NPC gets `refuse(TagId::of("in_combat"))`. Skip `from_script`
   uses; a dead body stays searchable (`is_dead_body`).
4. `UseRefused` is only logged (`mw_interaction_bevy/src/report.rs:94`, its one reader): for this reason push a toast,
   `gmst_text(db, "sActorInCombat", ..)` (`dialogue/persuasion.rs:66`), as `dialogue/barks.rs:330` does.

**Tests**
- `test -p sf_rpg --lib tests_replies::`: a `hostile` field on `World`; extend `each_cancel_reason_ends_without_a_cue` and `refused_with_...`.
- `test -p mw_rpg_bevy --lib dialogue::replies`: greet, make the guard hostile, one tick: no offer; the second guard still offers.
- `dialogue::tests::an_approved_use_of_an_npc_talks_and_a_refused_one_does_not`: a hostile and a calm NPC through the new gate.

**See it:** greet someone in the Balmora Mages Guild, cast the touch spell while the replies show: they go at once, and E gives the message.
**Not verified:** nothing compiled; how long hostility lasts after a fight. **Risk:** low. **Not here:** BG-376.
Wiki `engine/rpg-and-scripting.md:57-62`; spec quick-replies.md; ledger `dialogue-quests.md`.
