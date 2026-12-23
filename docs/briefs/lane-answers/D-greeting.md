# D: ForceGreeting (DQ-9) + a hostile person refuses to talk (BG-377). HEAD 272a04a12; nothing compiled. R = bevyrrowind/crates/mw_rpg_bevy/src, D = R/dialogue
## What OpenMW 4e718b50 does (read)
- `OpForceGreeting` (mwscript/dialogueextensions.cpp:161-190): only refuses a disabled ref, a non-actor, a werewolf player; then `pushGuiMode(GM_Dialogue, ptr)`. No range, distance, sleep, knock-down or hostility rule, nobody walks up. `id->` finds active cells first, then any cell (worldimp.cpp:614).
- Dead: `startDialogue` returns false (dialoguemanagerimp.cpp:147), the window goes. No greeting found: it goes too.
- Any menu open: the dialogue goes on top. Dialogue already open (windowmanagerimp.cpp:1419, dialogue.cpp:471): same window, greeting picked again at once, history kept, `mGoodbye`/choices reset; another person takes the window over. Scripts run while a talk is open (engine.cpp:278), so an unguarded call every tick re-greets every frame; content must guard it (`MenuMode`, a variable).
- E on a person (mwclass/npc.cpp:798-844; brief's 924-956 is another branch): alive and in combat with or pursuing THIS actor = `FailedAction("#{sActorInCombat}")`. `Activate` in a script takes the same path (interpretercontext.cpp:440).
## Brief claims that are wrong or moved
- F "hostile: nothing": no, OpenMW opens. A hostility check would also lose `StopCombat` + `ForceGreeting` in one script tick (the stop lands a fixed tick later). Do not add one.
- F "send a `TalkRequest`": `talk_on_request` (D/talk_requests.rs:38) answers busy with a refusal and forgets, so a one-shot script would lose its talk. Keep a list on `Rpg` and open directly.
- F line numbers: `Builtin` interp.rs:46 ok; forwards now instances.rs:585-596. F "28 results / 49 scripts": not checkable here (no game data).
- B "skip `from_script` uses": no, OpenMW refuses those too. B line numbers: `talk_on_activate` is dialogue.rs:1629, `key` :1463; `ReplyOffers::tick` :399, `run_replies` :178 and the rest hold. `offers.tick` does run after the picks today.
## Decisions
1. Nobody walks up; the window opens where the person stands. The talk must survive our 6 m rule (`close_when_apart`, D/walk_away.rs:46), else it opens and shuts in one frame.
2. No live body (`Talkable` entity) with that key: drop, `debug!`. OpenMW would talk to someone in an unloaded cell; our host ends a talk whose speaker is gone (BG-49). `knows_actor` stays true after unloading, so it is NOT the check. Creatures are not `Talkable`: dropped too (talking creatures are a later slice).
3. A menu, message box or talk is open: wait, open on the first free frame. Once per person (list without duplicates, call order, one per frame). Dead is checked when it opens, not when asked.
4. From a result, its own speaker: greet again in the same window at once (slice 3). Another person: after this window closes (ours: the window belongs to one speaker, and the line just said stays readable).
5. From a script while that person already talks: waits like any other (dropping it would lose one-shot scripts; cost: at most one extra greeting for an unguarded script).
## Slice 1: the script crates carry it (copy commit a31e8ef47's ShowRestMenu, 272a04a12's Fight)
- mw_script/src/functions.txt:138 `later` -> `live`. interp.rs: variant after `ShowRestMenu` :80, `ALL` 34 -> 35 (:99, :133), name :172, `object_call` match arm :813 and :827-832 (make the `_` arm explicit), Host method after :406: `fn force_greeting(&mut self, target: &Target) -> Option<()> { let _ = target; None }`. Forward in instances.rs:593.
- mw_rpg/src/api.rs: `GameOp::ForceGreeting { target: Target }` after :153; after :630 `pub fn force_greeting(&mut self, target: &Target) { if fights(target) { self.ops.push(..) } }` (`fights`, script_ai.rs:167 = not the player, not an item).
- script_host.rs after :440: `if let Some(t) = self.bind(target, "ForceGreeting") { self.run.force_greeting(&t); } Some(())`. runner.rs after :347: `self.run.force_greeting(&api::target(target)); Some(())`.
- Exhaustive matches: mw_rpg/tests/fargoth.rs:278 (push to events), main_quest_trace.rs:525 (ignore), dialogue.rs:1250 (slice 1: `=> {}`).
- Tests: `an_objects_use_reaches_the_host` (interp_tests.rs:678, Recorder :196): add the call and its unhandled line. New in tests_script_ai.rs beside `fight_orders_become_fight_ops` :168: `ForceGreeting`, `"sela"->ForceGreeting`, `player->ForceGreeting` = 2 ops.
## Slice 2: the game opens the talk
- D/script_uses.rs:26 `ScriptUses` gets `pub(super) greetings: Vec<ActorKey>` (restart and load already reset the struct: global_scripts.rs:302, :361). Method `ask_greeting(k)`: push unless contained.
- dialogue.rs:1250 arm: `ResultEffect::ForceGreeting { target } => match target_key(self, &target) { Some(k) => self.script_uses.ask_greeting(k), None => debug!(..) }`.
- D/talk_requests.rs, new system; put it right after `talk_on_request` in the chain at dialogue.rs:1426 (an arrest of the same frame wins and ours waits):
```rust
pub(super) fn greet_for_scripts(mut commands: Commands, mut rpg: ResMut<Rpg>, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>,
    active: Option<Res<ActiveTalk>>, sheets: DialogueSheets, people: Query<(Entity, Option<&CharacterPlacement>, Has<Dead>), With<Talkable>>) {
    if rpg.script_uses.greetings.is_empty() || active.is_some() || menu_open(&stack) { return; }   // reads only: no false change of Rpg
    let who = rpg.script_uses.greetings.remove(0);
    if !people.iter().any(|(e, p, dead)| key(e, p) == who && !dead) { debug!(..); return; }
    open_dialogue(&mut commands, &mut rpg, &mut stack, &registry, who, &sheets, TalkCause::Script);
}
```
  `Dead` = `mw_walkers_bevy::physics::Dead`. `end_closed_talk` already answers `TalkClosed` with the cause; crime ignores other causes (tested for `Activate`, mw_crime_bevy/src/tests_arrest.rs:300). Fix the comment in sf_rpg/src/talk.rs:19.
- D/walk_away.rs:46 `close_when_apart`: `mut start: Local<Option<(Entity, f32)>>`; for `TalkCause::Script` keep the first measured distance per `active.screen`, limit = `range.0 + start`; other causes `range.0`. No new tunable, no `ActiveTalk` field (7 test literals).
- Tests, talk_requests.rs (fixture `synthetic()` :123, `app` :108): add the system to its chain; a helper spawns `(Talkable, CharacterPlacement(PlacementId(k)))` per key; ask with `rpg.run_console("\"clerk\"->ForceGreeting", None, &NoSheets)`: opens once with cause Script; asked 5 times while the guard talks, opens once after `close_dialogue`; a pushed `sf.message_box` delays it (dialogue.rs:2105 shows push/close); `Dead`, no body: never, list empty; an arrest the same frame opens first, ours next. One with a global script (`scripted`, D/script_fights_tests.rs, StartScript records). walk_away.rs `talking()` :90: take a cause; Script at 20 m stays, closes past 26 m.
## Slice 3: a result greets again in its own window
- dialogue.rs `after`, loop :1112: `if let ResultEffect::ForceGreeting { target } = &effect && self.content.target(&ctx, target, &self.script_locals) == Some(talk.speaker) { self.greet_again(talk, view, sheets); continue; }`. In call order, so `Goodbye` before it is undone and after it stays, as OpenMW.
- `greet_again`: return if `talk.regreeting` (new `Talk` field, set false at :1032; stops a greeting that forces itself; OpenMW would recurse). Build ctx with `choice: None`, `DialogueSession::open` as `open` :1021-1032; only `NoResponse` out: keep the old session. Else `talk.session = session; talk.lines_seen = 0; regreeting = true; self.after(talk, view, &out, sheets); regreeting = false`. The view keeps its lines; persuasion and `jail_pending` stay.
- Test: clerk's topic or choice result sets a global then `ForceGreeting`, second greeting filtered on it: both lines in the view, same screen, still open; `Goodbye` after it leaves only goodbye; a greeting that forces itself ends. The filter build is in crime_hooks.rs:242-280.
## Slice 4: E on someone fighting you (BG-377, game side)
- New D/in_combat.rs, `add` called beside `script_uses::add` :1408. Gate in `ActivationSystems::Gates` over `PendingUses` (return on empty `uses()` before `uses_mut()`): `actor == PLAYER && runs_default(DefaultAction::Dialogue, u.verb)`, target an NPC record (as :1650), not `is_dead_body`, `AiHostilities::hostile(ActorKey(target.0), PerceptTarget::Player(HOST_KEY))` -> `u.refuse(TagId::of("in_combat"))`. All resources `Option`. Scripted uses included. Fighting somebody else does not refuse.
- Same file, `.after(ActivationSystems::Default)`: `UseRefused` with that reason -> `Toasts::push(gmst_text(rpg.records(), "sActorInCombat", <fallback>))` (persuasion.rs:66; `add_message::<UseRefused>()` first). Update the doc at dialogue.rs:1625-1627.
- Test: copy `an_approved_use_of_an_npc_talks_and_a_refused_one_does_not` (:2067): hostile refused + one toast; calm, hostile to another actor, dead-and-hostile (still approved) pass.
## Slice 5: quick replies go when the speaker attacks (BG-377, engine side)
- sf_rpg/src/replies.rs: `ReplyHost::hostile(&self, speaker, player) -> bool` (:215), `ReplyRefused::Hostile` (:161), check in `offer` after :296, in `tick` beside `session_open` :406 (`Cancelled`, no cue). Implementors: `Replies` (D/replies.rs:119, gets `Option<Res<AiHostilities>>`) and `World` (tests_replies.rs:109).
- D/replies.rs `run_replies`: move `steps.extend(offers.tick(..))` before the two loops, so a key on the tick of the attack no longer answers. Side effect: a pick on the deadline tick is now too late; run all of `replies` and `tests_replies`.
- Tests: extend `each_cancel_reason..` :370, `refused_with..` :249; replies_tests.rs `app` :55: greet, make guard 1 hostile (`AiHostilities::entry`, as script_fights.rs does), tick: no offer; guard 2 still offers.
## Traps
- Another agent has D/script_fights_tests.rs, D/fight_disposition.rs, fight_sight.rs dirty: copy from them, do not edit. mw_rpg_bevy tests by name only.
- Waiting greetings are not saved, like the other script uses: a save in those frames loses one (inferred: rare).
- A person in combat is not held still by the talk (mw_walkers_bevy/src/greeting.rs:409 `!input.in_combat`) and our world does not pause as OpenMW's does, so inferred: one who greets by script mid-fight keeps hitting while the window is open. Report it, do not solve it here. Pursuing guards stay talkable (the turn-yourself-in greeting relies on it), unlike OpenMW. The prompt still offers Talk on a hostile person. Not run in the game.
- Docs: wiki rpg-and-scripting.md:57-62, :126, :162; roadmap DQ-9 (`docs/roadmaps/dialogue-quests.md:115`); BG-377 (`docs/bugs.md:438`); ledger dialogue-quests.md.
