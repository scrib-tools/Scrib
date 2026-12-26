# Minds: the behaviour roadmap (lane `minds`)
Branch `claude/after-minds`. **To see:** `cargo run -p sf_sample gossip`. Kill the goat while Cora looks on, then talk to her, and about a minute later to
Dora and Emil behind the wall: "I saw you kill my goat", "Cora says you killed a goat". Killed out of her sight, nobody ever knows. **New:** stand near them and see
them tell each other: they turn to one another, the speaker gestures, and you read "Cora: That stranger killed my goat. I saw it." Switch:
`ai.memory.enabled` (console, F1 panel of tunables), on in the sample, off in Morrowind, where nothing calls it yet.

**How it is built:** spec `superfargoth/docs/specs/ai-memory.md`, "As built". Engine: `sf_ai_bevy/src/memory.rs`; sample: `src/word.rs`, `talk.rs` `bring_up`;
one more deed is a file (`records/deeds.ron`, and `deed` of a creature). Researched: the spec says what was read and what the network refused.
**What ran:** all tests of `sf_ai_bevy` (255), `sf_save_bevy` (99) and `sf_sample` (187) on the merged branch, and clippy of these and `mw_devtools_bevy`.
CI, hakari and deny never ran. Another lane's: `character.human.enabled` is missing in the game's `CATALOG` (`tools/tunables-catalog.mjs --check`).
Said aloud: `sf_sample/src/chat.rs` over the engine's `ExchangeRunner`; `exchanges.*` settings are now the engine's (`talk_host::bind_exchanges`);
the research is in `dialogue-exchanges.md` and `ai-memory.md`, none was done again. Ran for it on 25 December: all tests of `sf_ai_bevy`, `sf_sample` and `mw_rpg_bevy` (the one red
one, the new gossip test, was repaired and is green), the exchange tests of `sf_rpg`, the three of `talk_host`, clippy of the five crates. CI, hakari and deny did not run.
Known: news told while one of the two still talks is not said aloud (it is known all the same); at 20 s between swaps that is rare.
**25 December, evening run: no new slice (order of 17:50), only a check of the common branch.** Tests of `sf_ai_bevy`, `sf_sample` and `mw_rpg_bevy` at a5b038df3: 1 red,
`dev::the_list_has_every_tunable_of_a_run` (`sf_sample/tests/it/dev.rs`:165), repaired by other lanes since. All green again at 7b996c0a9 (12:10 UTC): 860, 264 and 193 passed.
**Second evening run, 12:22 to 13:20 UTC, again only a check:** at b2005aaa8 all of `mw_rpg_bevy` 863, `sf_ai_bevy` 268 and `sf_sample` 194 green; clippy: no error in these and `sf_ai`; `sf_sky_bevy` had three (the sun glare's), repaired by its lane in 029972215. **That repair is not in the last cut b2e869317 (`ci/after23`): its clippy will name them; take 029972215.**
`all_walk_on_the_ground...` (`level::human`) is green with the real clips: `git lfs pull -I 'bevyrrowind/assets/animation/quaternius/**'`. The other red tests of `ci/after17` and `21` have their repairs, but
the page "creation shape" (`ui_theme::sizes_tests::*_small*`) was still in another lane's hands (93b6f35fe).
Finding 2 of `direction.md` 17:50 names `mw_exterior_bevy/src/level/cover.rs` for minds or combat: that file lays snow and ash (lane `ground`), not people's cover, and names no `mw_*`.
**Nobody has looked at the scene.** To judge by eye: whether the turning looks natural, and whether the gesture starts and ends well.

## The nine stages
Built and missing: the roadmap's rows, checked by searching the code for the names; switches: read in the code. Nobody ran the game for this.

| Stage | Built | Off in the game | Missing |
|---|---|---|---|
| 1 see and hear | sight, hearing, light, bands, search, reactions | | the sign on the screen (row `noticed`, no branch on 25th 14:00) |
| 2 schedules | windows, doors, free time, places with activities | | the owner's look at a day |
| 3 notice and react | concerns, temperament, guards warn, chase (gives up after 20 s) and arrest | witnesses walk to a guard (`crime.report.walk`), flight (`ai.flight.enabled`) | suspicion of who was near; guards searching where they lost the player: not found in `pursuit.rs` |
| 4 carry and tidy | pick, place, give | | errands from schedules, tidying up |
| 5 climb, fly, swim | crossing links | `ai.nav.link.walkers`, `.fighters` | paths in 3D (no `FlyTo`, `SwimTo`) |
| 6 tactics | target choice, fighters, turns to attack | | the ring round the player, yielding (lane `combat`) |
| 7 companions | follow, lead, through doors | | commands, stealth with you, knocked down |
| 8 memory | who saw it knows, word goes round, people speak of it, saved | `ai.memory.enabled`; no deed in Morrowind yet | see Next |
| 9 operators, travellers | | | all |

## Next, in this order
1. Done 25th: they say it aloud (above).
2. Morrowind (MA13): deeds from `OffenceAssessed` (`sf_crime_bevy/src/reports.rs`; its witnesses are known, so `MemoryStore::witness`, not `AiDeedDone`),
   `AiMingles` on its people, `told.cue(..)` pushed as a `ChatCue` (its host reads them already) with lines `chat.gossip.<kind>`, the save section in `mw_saves_bevy/src/lib.rs`, recall in its talk host.
3. A bribe silences one (`MemoryStore::forget_one`), as the owner said on 26 November.
4. Reputation of a place (AI44). Then stage 3: suspicion of who was near, guards searching where they lost the player.
Known: "in company" is by distance, through walls too; nobody gossips while one rests or waits.

For `docs/ledger/ai.md`: in it already.
