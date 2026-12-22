# BG-376, first slice: a witness of a theft says nothing
**Goal:** who sees you steal or trespass says their Morrowind line ("Thief!") at once. Milestones 2 and 5. For `builder`; small.

**Cause (read).** The rules already choose the line: `MwReactionRules::react` (`bevyrrowind/crates/mw_crime/src/offences.rs:229`) puts `bark.thief` or
`bark.intruder` in `Response::say`. `mw_crime_bevy/src/witness.rs` sends the whole assessment out as `OffenceAssessed` (end of the assessing
system), but a search of all crates finds nobody reading a crime response's `say`. The voice side is built: a `BarkCue` picks the INFO line, subtitle and sound (`mw_rpg_bevy/src/dialogue/barks.rs`).

**Change**
1. Engine, `superfargoth/crates/sf_crime_bevy`: a system on the fixed tick, after the assessment and before the bark queue, reads
   `OffenceAssessed` and writes one `BarkCue::new(actor, say, BarkUrgency::Reaction, now)` per entry of `assessment.per_witness`
   with `response.say`. No game name in it: the concept is data. `now` is `DialogueTick` when present, else default, as `sf_ai_bevy/src/barks.rs` does.
   `sf_crime_bevy` already depends on `sf_rpg` (`Cargo.toml:31`).
2. The queue already dedupes, limits and orders cues: no extra cap. Several witnesses of one theft: check in the test how many lines come out;
   if more than one or two, keep the nearest witness only.
3. Nothing else of `Response` here: `disposition_delta` and fleeing stay open in BG-376.

**Ruled out:** the fight's own shout: the combat AI has its own cue (`AiCombat::barked`, `sf_ai_bevy/src/combat.rs:250`).

**Tests** (`test -p mw_crime_bevy --lib`, by name, or the crate that got the system): an assessment with `say` on one of two witnesses
gives one cue for that actor with that concept; without `say` none. On the real install: a theft seen by a townsperson gives a `BarkLine`.
**See it:** `.sessions/night/play/theft.sh`: the log line "crime: assessed ..." with a witness in `saw`, then a voice line and its subtitle.
**Not verified:** nothing compiled; the field path to the actor inside `per_witness`; that a townsperson has a Thief line that passes its filters.
**Expected:** no frame cost worth measuring. **Risk:** low.
Wiki `engine/rpg-and-scripting.md` "Crime host", "Dialogue rules and barks"; spec `dialogue-rules.md` "Barks"; ledger `dialogue-quests.md`.
