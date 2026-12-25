# Quests, dialogue and the rules behind them (lane `quests`)

**To try it:** nothing to look at, no scene and no switch. More of the original's scripts and lines now do what they say: random
answers and events, spells and diseases a script gives or takes, lines that ask for your sex, race or illness. Not
seen in the game. CI never ran.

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
| Conditions of lines | `TalkedToPc`, `Weather`, `Attacked`, `FriendHit`, `ShouldAttack`, `Detected`, `CreatureTarget`, `PcCorprus`, `PcVampire`, `Werewolf`; `Alarmed` only for an arrest (BG-147) |
| Factions | join, rise, expel, reputation and rank needs are there (`statfn.rs`, `mw_stats/src/faction.rs`); missing: changed reactions |
| Levelled lists, effects | not yet compared: first step of the row `quest-effects` |

## Next
1. `quest-commands`, second slice: `Lock` / `Unlock` / `GetLocked` onto the locks of `mw_crime_bevy`; then `Position*`, `PlaceAtPC`.
2. `quest-effects`: compare `effects-adapter.md` with `mw_effects`; `GetEffect`, `Cast`, catching a disease, `AddToLev*`.
3. `quest-factions`: `ModFactionReaction` with its save section. 4. `quest-host`.

## Tests, 2026-12-25 14:58, on `claude/after` f49eb1427
`mw_rpg_bevy` whole: 831 green, none red. `mw_script`, `mw_rpg` whole and clippy of the three: green shortly before the last merge.
MERGED: claude/after-quest-commands (first slice).

## For the laptop
`cargo test -p mw_script --test real_install vanilla_corpus_interpreter_coverage -- --ignored --nocapture`: which missing functions the
real data uses, by count (last: 62.8 % of call sites on 2026-11-25). Paste the "top unbound" list here.
