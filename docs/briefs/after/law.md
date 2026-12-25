# Handoff: `law` (crime, stealth and locks), 2026-12-25

**To try:** `bevyrrowind scene level-break-in`, F11, Insert for the panel. Sneak behind the house, pick the chest, take the cuirass; then take the
sword from the counter in front of the trader: a witness should walk to the guard, the guard comes, pay / jail (the blue pen) / resist.
Nobody has seen it run: this session had no game files and no graphics card.

## What runs, from the code (row `law-table`)
| Step | State | Where |
|---|---|---|
| Sneak eye (shut, half, open) | built, off (`ui.stealth.enabled`), awaits SNK-1 | `sf_ui_screens/src/stealth_eye.rs`, `mw_player_bevy/src/sneak_use.rs` |
| The eye says "they search for you" | **missing**: Searching looks like Suspicious | `sneak_use.rs` `Watched::and` (`AwarenessBand::exposure`) |
| Locks, keys, traps, pick, probe, bash | built; roll on, by hand off (`lock.by_hand`) | `sf_crime_bevy/src/{host,challenge}.rs` |
| Owned things, theft, stolen goods in trade | built, on; LW-7 passed | `host.rs`, `mw_crime_bevy/src/lib.rs` |
| Witnesses see, speak, report | built, on; the walk to a guard off (`crime.report.walk`) | `mw_crime_bevy/src/witness.rs`, `walk_report.rs` |
| A witness likes you less | **missing** (BG-376) | `witness.rs`, module docs "Not applied yet" |
| Guard comes, warns, arrests; pay, jail, resist | built, on; LW-8 passed | `pursuit.rs`, `arrest.rs`, `jail.rs` |
| Fence | built, off (`crime.fence.enabled`) | `sf_crime/src/stolen.rs`, `base/records/fences.ron` |
| Pickpocket, private rooms, frisk, bribe | **missing** (LW18 to LW21) | - |
| Bounty and its causes on a screen | rows built, no screen shows them (LW17) | `sf_rpg_ui/src/crime_record.rs` |
| The sample game has any of it | **no**: `sf_sample` does not use `sf_crime` | `sf_sample/src/foreign.rs` lists it as unread |

## Built in this slice
A level file says whose a thing is, its lock, key and trap, and whose law holds, where the jail is and where stolen goods go
(`sf_level/src/law.rs`; the game's side `mw_crime_bevy/src/given.rs`, `level/law.rs`). First level that joins all steps: `break-in`, check LW-10.
No sheet: a format and a test scene under the existing specs `crime.md`, `crime-locks.md`.

Tests (Linux, 25th 15:15): `sf_level` 50, `mw_crime_bevy` 76, `mw_exterior_bevy` `level::` 314 (15 need the game's files or measure); clippy on these, the
sample and the game. CI never ran on it. A fresh cloud session first needs `apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev libxkbcommon-x11-dev`.

## Next, in this order
1. `noticed`: a fourth state "searched for" on the eye. Needs `COMMON.md` 12 first (three opened sources, a page with options); scene: `break-in`.
2. `law-witness`: liking drops for who saw it (BG-376); assaults and murders of a second player (BG-382).
3. `law-guards`: whatever the laptop finds in LW-10.
4. `law-fence`: a trader who is a fence in `break-in` (needs a record id, below), `crime.fence.enabled` on its panel.
5. Crime in the sample game, on made-up records: the proof that the engine's part stands without Morrowind.

## For the laptop
- `bevyrrowind scene level-break-in`: does the log say `crime: offence`, `assessed`, `report ... Walking`, `arrest`, `jail`? Does "Go to Jail" move the
  player into the pen (travel inside one worldspace was never tried)?
- Are `com_chest_01`, `iron claymore`, `iron_cuirass` there and is the sword worth 40 or more (else the guard only warns)?
- Which trading person of the thieves guild (record id) can stand in the scene as a fence, and which trap spell id for a second chest?

## Lines for others
- CHANGELOG: "2026-12-25: a level can say whose its things are, lock them and keep the law; `level-break-in` plays a theft from sneaking to jail (LW-10)."
- `docs/ledger/crime.md`: carries its line already.
