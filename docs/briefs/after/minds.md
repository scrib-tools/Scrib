# Minds: the behaviour roadmap (lane `minds`)
Branch `claude/after-minds`. **Nothing to see yet**: no game and no scene calls what is new.

**New:** `superfargoth/crates/sf_ai/src/memory.rs`: deeds, who knows of them, how sure and from whom; two who meet tell each other their most
telling news; it fades; a pardon reaches all, a bribe silences one; dialogue's `RecallSource` is answered (`Recall`). Kinds of deed are
records (`sf.ai.fact_kind`). Spec `ai-memory.md`, "As built". Research: one public code base read in this run; the papers and wikis were refused by the
network, their lines rest on the research of 2026-11-30 (said so in the spec).
**What ran:** all 333 tests of `sf_ai` and its clippy; after the last small change (no built-in default numbers) its memory tests, clippy and the tunables
census again. Nothing with Bevy was compiled in this session. CI, hakari, deny never ran.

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
| 8 memory | this slice | not wired | see Next |
| 9 operators, travellers | | | all |

## Next, in this order
1. `sf_ai_bevy`: a resource with the store, the tunables of the spec's table (into `CATALOG`), the save section `sf/aimemory`, a switch `ai.memory.enabled` (off).
   Deeds come from `OffenceAssessed` (`sf_crime_bevy/src/reports.rs`), whose witnesses are known there.
2. Meetings: `swap` when two people talk (`sf_rpg/src/exchange.rs`), later at a shared table and in tier 0.
3. The first thing to see: a level of the sample with three people; one sees the player kill the creature, the others hear of it.
   `sf_sample/src/talk.rs`: `Says` answers `knows` through `recall::knows_fact`, `open` tries `recall::pick` (`refuse` must allow these keys).
4. Reputation of a place (AI44), then Morrowind's kinds and lines (MA13). Then stage 3's suspicion and search.

For `docs/ledger/ai.md`: 2026-12-25 | AI13/AI43 core | fact store, decay, swap without dice, recall for dialogue | 9 exact tests | kept, not wired | `sf_ai/src/memory.rs`
