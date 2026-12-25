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

## Next (hosts read, nothing built)
1. `Lock` / `Unlock`: `CrimeCommand::Lock` / `Unlock` in `sf_crime_bevy/src/host.rs` do the work; `mw_crime_bevy` depends on
   `mw_rpg_bevy`, so send a message from `dialogue/crime_hooks.rs` and forward it there. `GetLocked` needs `ObjectLaws` copied back.
2. `PositionCell`, `Position`, `PlaceAtPC`: `PlacementOverlay::move_to` / `spawn` (`sf_world/src/overlay.rs`) for people and
   things, `StartTravel` (`sf_world_bevy/src/fade.rs`) for the player. A person already standing in a loaded cell: not looked into.
3. `GetTarget`, `CreatureTarget`, `GetAttacked`: `AiHostilities` (`sf_ai_bevy/src/combat.rs`). `GetEffect`: the `Effects` of a body.
4. `ModFactionReaction`: overrides in `RpgState` with a save section, read in `mw_rpg/src/disposition.rs` `faction_reaction`.
5. `quest-effects`: `Cast`, catching a disease, `AddToLev*`; the 86 effects without a kind are listed in
   `docs/research/realdata/2-scripts-dialogue-effects.md`. 6. `quest-host`.

## Tests, 2026-12-25 17:16, on `claude/after` merged at 085ff7377
`mw_rpg_bevy` whole: 843 green. `mw_saves_bevy` whole: 107 green. Clippy of both with `--all-targets`: clean. CI never ran.
MERGED: claude/after-quest-commands (first and second slice).

## For the laptop
Nothing open: the count of missing commands and conditions is answered (`docs/research/realdata/2-scripts-dialogue-effects.md`).
To see it: talk to anyone in Seyda Neen, close, talk again; the second greeting should no longer be a stranger's.
