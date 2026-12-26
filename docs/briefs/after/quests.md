# Quests, dialogue and the rules behind them (lane `quests`)

**To try it:** nothing to look at, no scene and no switch. More of the original's scripts and lines now do what they say: random
answers and events, spells and diseases a script gives or takes, lines that ask for your sex, race or illness, and people
who know you once you have talked. Not seen in the game. CI never ran.

## Works (branch `claude/after-quest-commands`, first slice)
- Script commands: `Random`, `GetSquareRoot`, `GetInterior`, `GetRace`, `GetDisposition`, `SameFaction`, `GetFactionReaction`,
  `GetSpell`, `AddSpell`, `RemoveSpell`, `GetCommonDisease`, `GetBlightDisease`, `HasItemEquipped`: `mw_script/src/askfn.rs`
  (typed call) -> `mw_rpg/src/api.rs` `GameRun::ask` -> `mw_rpg_bevy/src/dialogue/script_reads.rs`.
- Dialogue conditions: `PcSex`, `SameSex`, `SameRace`, `PcCommonDisease`, `PcBlightDisease`, `Hello`, `Fight`, `Flee`, `Alarm`.
- Ported from OpenMW 6b464b5f (files in `askfn.rs`). One more read of this kind: a row in `AskFn` and an arm in `script_reads.rs`.
- Limits: `AddSpell` on somebody who was never loaded is lost; a disease read in the same tick as its cure is still there; the
  dice are not saved.

## What the code lacks (read 2026-12-25, `functions.txt` against `interp::Binding::of`; its `live` column is an old plan)
Counts: call sites in the original, `scripting-adapter.md` "The corpus"; "?" = not counted.

| How often met | Missing |
|---|---|
| Very often | `Cast` (132), `PositionCell` (127) and `Position`, `Lock` / `Unlock` (138 / 71), `GetPos` / `SetPos` and `Rotate` of plain objects (128 / 126, bound, the game names no object), `PlayGroup` / `LoopGroup` (112), `OnPCHitMe` (92), `PlaceAtPC` (?) |
| Often | `OnPCAdd`, `OnPCDrop`, `OnMurder`, `OnKnockout`, `Drop`, `Equip`, `PlaySound3D*`, `StopSound`, `GetSoundPlaying`, `FadeIn` / `FadeOut`, `Disable` / `EnablePlayerControls` and the menus, `GetEffect`, `GetSpellEffects`, `RemoveSpellEffects`, `GetTarget`, `GetAttacked`, `GetDetected`, `GetLineOfSight` |
| Seldom, quests stop | `ModFactionReaction` / `SetFactionReaction`, `Resurrect`, `AddSoulGem` / `RemoveSoulGem`, `GetPCSleep` / `WakeUpPC`, `HurtStandingActor`, `GetStandingPC`, `AddToLev*` / `RemoveFromLev*`, `ExplodeSpell`, `Face`, `AIActivate`, `ChangeWeather`, `ModRegion`, `GetCurrentWeather`, `PlaceItem*`, the werewolf family |
| Conditions of lines | `Weather`, `Attacked`, `FriendHit`, `ShouldAttack`, `Detected`, `CreatureTarget`, `ReactionLow` / `High`, `Werewolf`; `Alarmed` only for an arrest (BG-147) |
| Factions | join, rise, expel, reputation and rank needs are there (`statfn.rs`, `mw_stats/src/faction.rs`); missing: changed reactions |
| Levelled lists, effects | not yet compared: first step of the row `quest-effects` |

## Second slice, 25th: people know you
- `TalkedToPc` (642 lines of the original, 587 of them greetings): a stranger until the first talk ends or greets again, then
  known for good. `RpgState::talked`, saved as `mw/talked`; a save from before greets once more as a stranger.
- `PcVampire`, `PcCorprus`: from the abilities and diseases the player has. Nothing gives either yet.

## Third slice, 25th: scripts put people elsewhere
- `Position`, `PositionCell` (1,113 calls in Tamriel Rebuilt, Tamriel Data, Doors of Oblivion; 127 in the original):
  `mw_rpg_bevy/src/dialogue/script_places.rs`, ported from OpenMW 6b464b5f. The player goes by the door fade, alone; a person or
  a thing leaves its place and stands at the new one, loaded or not (`mw_walkers_bevy/src/hidden.rs` `Moved`).
- Limits: somebody the player talks to goes when the talk ends, and a save made before that has them at the old place;
  a wandering person may still walk about their old spot (OpenMW starts the wandering anew: not checked here); `GetPos` in
  the same run reads the old place. No ground check of our own at the new place. In a world square with no content at all
  a person gets no body (such a square is never streamed; seen in a test).

## Next (hosts read, nothing built)
1. `Lock` / `Unlock`: `CrimeCommand::Lock` / `Unlock` in `sf_crime_bevy/src/host.rs` do the work; `mw_crime_bevy` depends on
   `mw_rpg_bevy`, so send a message from `dialogue/crime_hooks.rs` and forward it there. `GetLocked` needs `ObjectLaws` copied back.
2. `PlaceAtPC`, `PlaceAtMe` (1,200 calls in the big mods): build the placement as `visitors.rs` `arrive` does (`overlay.spawn`,
   `breakable::spawn_live`), levelled lists by `mw_rpg::levelled_creature`, room by `stand_place`. Its script will not run:
   `ScriptRefs` only knows placed references. Then `SetPos` / `SetAngle` of people and things (often said every tick, so not by
   the way of `Moved`, which takes the body out and in).
3. `GetTarget`, `CreatureTarget`, `GetAttacked`: `AiHostilities` (`sf_ai_bevy/src/combat.rs`). `GetEffect`: the `Effects` of a body.
4. `ModFactionReaction`: overrides in `RpgState` with a save section, read in `mw_rpg/src/disposition.rs` `faction_reaction`.
5. `quest-effects`: `Cast`, catching a disease, `AddToLev*`; the 86 effects without a kind are listed in
   `docs/research/realdata/2-scripts-dialogue-effects.md`. 6. `quest-host`.

## Tests, 2026-12-25 18:42 (third slice, before its merge)
`mw_rpg` 215 and `mw_rpg_bevy` 858 green, whole. `mw_walkers_bevy`: only `hidden`, `follow_doors`, `link_cross` (25 green).
Clippy of the four with `--all-targets`: clean.
`mw_script` whole was not run then, and one test was red: `binding_matches_the_dispatch_for_every_function` (its test host did
not answer `Position` / `PositionCell`; the game's hosts do). Repaired in the test only, 21:01: whole crate green, clippy clean.
CI `ci/after22`: `mw_rpg`, `mw_rpg_bevy`, `mw_walkers_bevy` green; its one red test was this one. `ci/after24` needs 25d85a90f.
MERGED: claude/after-quest-commands (first to third slice).

## For the laptop
Nothing open: the count of missing commands and conditions is answered (`docs/research/realdata/2-scripts-dialogue-effects.md`).
To see it: talk to anyone in Seyda Neen, close, talk again; the second greeting should no longer be a stranger's.
Third slice: console `player->PositionCell 0 0 0 0 "Seyda Neen, Arrille's Tradehouse"` should fade and put you inside.
