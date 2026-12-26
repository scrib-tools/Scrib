# Handoff: `law` (crime, stealth and locks), 2026-12-25

**To try:** `bevyrrowind scene level-break-in`, F11, Insert for the panel. Sneak behind the house, pick the chest, take the cuirass; then take the
sword from the counter in front of the trader: a witness should walk to the guard, the guard comes, pay / jail (the blue pen) / resist.
Nobody has seen it run: this session had no game files and no graphics card.

## What runs, from the code (row `law-table`)
| Step | State | Where |
|---|---|---|
| Sneak eye (shut, half, open) | built, off (`ui.stealth.enabled`), awaits SNK-1 | `sf_ui_screens/src/stealth_eye.rs`, `mw_player_bevy/src/sneak_use.rs` |
| The eye says "they search for you" | built, off with the eye; its pupil looks about | `sf_ai` `Exposure::Searched`, `stealth_eye.rs`, spec `stealth-eye.md` |
| Locks, keys, traps, pick, probe, bash | built; roll on, by hand off (`lock.by_hand`) | `sf_crime_bevy/src/{host,challenge}.rs` |
| Owned things, theft, stolen goods in trade | built, on; LW-7 passed | `host.rs`, `mw_crime_bevy/src/lib.rs` |
| Witnesses see, speak, report | built, on; the walk to a guard off (`crime.report.walk`) | `mw_crime_bevy/src/witness.rs`, `walk_report.rs` |
| A witness likes you less | **missing** (BG-376) | `witness.rs`, module docs "Not applied yet" |
| Guard comes, warns, arrests; pay, jail, resist | built, on; LW-8 passed | `pursuit.rs`, `arrest.rs`, `jail.rs` |
| Fence | built, off (`crime.fence.enabled`) | `sf_crime/src/stolen.rs`, `base/records/fences.ron` |
| Pickpocket, private rooms, frisk, bribe | **missing** (LW18 to LW21) | - |
| Bounty and its causes on a screen | rows built, no screen shows them (LW17) | `sf_rpg_ui/src/crime_record.rs` |
| The sample game has any of it | **no**: `sf_sample` does not use `sf_crime` | `sf_sample/src/foreign.rs` lists it as unread |

## Last check (25th 19:45): repairs only, no new slice
On `claude/after` of 18:58: `sf_crime_bevy` 71, `mw_crime_bevy` 76, the two tests of `break-in` pass. None of the red tests that `ci/after15`, `after17` and `b20c` named by
then is the law's. Repaired on the way: the open games' tests (`sf_net_bevy`) took ports the system also hands out, red once in `ci/b20c` (likely cause, not seen on
Windows). `law-witness` was not begun: the orders allow repairs only.

## Repaired: each player's own violence (BG-382, 25th 20:15), on this branch, NOT in `claude/after`
Assaults and murders are filed for the player whose body struck (its `Perceivable` target); the murder goes to whoever struck last. Harmful spells and
thrown things blame the caster's or thrower's own body, no longer the first one found. With one player nothing changes.
Tests (Linux, 25th 20:40): `mw_crime_bevy` 77, `mw_rpg_bevy` 863 (4 ignored), clippy on both. New: `each_player_answers_for_their_own_blows`; the harmful
touch spell's test has a second player. The thrown thing's blame has no two-player test. CI never ran. It came after the last cut (20:11): merge this branch
into `claude/after` first when work goes on.
Seen beside it, not touched: `struck.rs` `hurt` takes a thrown thing's harm from the host's health, whichever player it hits.

## Built: `noticed` (25th 16:30)
Scenes `level-sneak-eye` (SNK-1) and `level-break-in`: a fourth state, further open with a pupil that looks from side to side while somebody comes to
look for you. Slider "Searched for: a look to both sides takes"; reduced motion: it rests at one side. No page: the owner's words of 2026-11-25 fix the design.
Tests (Linux, 25th 17:15): `sf_ui_screens` eye 11, `sf_ai` band table, `mw_player_bevy` 336, `mw_exterior_bevy` `level::` 343 passed and 1 failed: `level::human` walks
with clips this session does not have (Git LFS). Clippy on the three changed crates, check of game and sample. CI never ran; nobody has seen it.

## Built before: a level's own law
A level file says whose a thing is, its lock, key and trap, and whose law holds, where the jail is and where stolen goods go
(`sf_level/src/law.rs`; the game's side `mw_crime_bevy/src/given.rs`, `level/law.rs`). First level that joins all steps: `break-in`, check LW-10.
No sheet: a format and a test scene under the existing specs `crime.md`, `crime-locks.md`.

Tests (Linux, 25th 15:15): `sf_level` 50, `mw_crime_bevy` 76, `mw_exterior_bevy` `level::` 314 (15 need the game's files or measure); clippy on these, the
sample and the game. CI never ran on it. A fresh cloud session first needs `apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev libxkbcommon-x11-dev`.

## Next, in this order
1. `law-witness` (BG-376): who saw it likes you less. Designed, no code yet. The numbers exist: `Response::disposition_delta` and `permanent`
   (`mw_crime/src/offences.rs` ports `reportCrime`), nobody applies them.
   - Engine: `sf_crime` `grudge.rs`, `Grudges`: per witness a list of (player, jurisdiction, `CrimeId`, delta, lasting); `sum(actor, player)`,
     `pardon(&Pardon)` by `Pardon::calms`, lasting ones stay. Filled in `sf_crime_bevy` `reports.rs` `file_assessed` (there the `CrimeId` is known),
     emptied where `CrimeEffect::Pardon` goes out; `lasting` is `permanent`.
   - Save: a field in `PlayerLaw` (`sf_crime/src/save.rs`; look first how the section reads an older version, `CRIME_VERSION`).
   - Game: `DispositionExtras::crime_modifier` exists and is always 0 (TODO in `mw_rpg_bevy/src/dialogue.rs:238`). `fight_disposition.rs` works
     dispositions out again only when `Rpg` or the player's standing changed, so write the sum into `Rpg`.
   - Its procedure comes first (`COMMON.md` 12): the numbers are Morrowind's; whether others should show it (a word, a look) is a question for the owner.
2. The rest of BG-382 (see "Repaired" above): `sync_view` (`mw_crime_bevy/src/lib.rs`) lists the host only and `perceive_player`
   (`mw_walkers_bevy/src/sight.rs`) gives every body the host's key. Both wait for the game's own net join: until then there is no second key to read.
3. `law-guards`: whatever the laptop finds in LW-10. Then the 12 ordinators: the guard class is one word (`mw_crime/src/jurisdiction.rs:35`), so they
   never arrest. Read OpenMW's rule first; a list of classes in a file would let the owner choose.
4. `law-fence`: a trader who is a fence in `break-in` (record ids below), `crime.fence.enabled` on its panel.
5. Crime in the sample game, on made-up records: the proof that the engine's part stands without Morrowind.

## For the laptop
- `bevyrrowind scene level-break-in`: does the log say `crime: offence`, `assessed`, `report ... Walking`, `arrest`, `jail`? Does "Go to Jail" move the
  player into the pen? The only question still open. Read in the code 25th 19:05: it should. `jail.rs` `travel_to` asks for the door fade, and neither its cut
  (`sf_world_bevy/src/fade.rs` `Cut::travel`) nor the body's `arrive` (`mw_player_bevy/src/lib.rs`) asks whether the worldspace is another one.
- Answered 25th (`docs/research/realdata/4-crime.md` section 5): the scene's records exist, the claymore is worth 80 (an arrest); fence for slice 4
  `sottilde` or `hinald`; trap for a second chest `trap_shock00`.

## The test scene's host (row `level-hosts-home`, `direction.md` 17:50, finding 2)
`mw_exterior_bevy/src/level/law.rs` (41 lines) needs from `mw_*` only `mw_crime_bevy::given::{GivenLaw, GivenThing, give}` (and `actors.rs` beside it for
`ActorSetup`, `placed_id`). `given.rs` needs `mw_crime` for the jurisdiction's name, the lock and trap from content, the key list and the prison marker. To move
home: `give` splits into the engine's part (`ObjectLaws` of `sf_crime_bevy`: owner, lock, trap) and an adapter that turns a name into a jurisdiction and a jail.

## Lines for others
- CHANGELOG: "2026-12-25: the sneak eye tells when somebody searches for you (SNK-1)."
- CHANGELOG: "2026-12-25: a level can say whose its things are, lock them and keep the law; `level-break-in` plays a theft from sneaking to jail (LW-10)."
- `docs/ledger/crime.md`: carries its line already.
- `docs/bugs.md` BG-382: "half fixed 2026-12-25 on `claude/after-law-table`, headless: assaults, murders, spells and throws are blamed on the player who did them; left: `sync_view` and `perceive_player` know the host only, and `struck.rs` hurts the host for a thing that hits a guest."
