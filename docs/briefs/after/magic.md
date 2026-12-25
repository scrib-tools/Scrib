**For the owner:** scene `level-spell-words`, open the panel (Insert), press "Make a spell from words". Choose words at the left (a dim one says why it does not fit), read what the spell will do and
cost at the right, press "Make the spell"; it is ready at once, X casts it. Switch: `magic.words.enabled` (on in the scene, off in the game). Look for: do you understand which word comes next?
Three questions still wait on the page `docs/reviews/sheet-spell-words-2026-12-25.html` (which window, where, does it cost); this window is way A, the one we recommend, and nothing in the game opens it yet.

# Lane `magic` (branch `claude/after-magic-words`)

Spec: `superfargoth/docs/specs/magic.md`, "Making a spell". **Nobody has seen the window; CI never ran.**
In `claude/after`. On the merge 2d2d0e4f0: all tests of `mw_rpg_bevy` (840), `sf_ui_screens` (477) and `mw_base` green, clippy of `mw_rpg_bevy`, `sf_ui_screens`, `mw_exterior_bevy` clean; the scene's own tests
green just before it. Later merges were only compiled. `MERGED: claude/after-magic-words`.

## Built
- Engine: `SpellDraft`, `SentenceError`, `Word::Casts` (`sf_effects`); headings and refused options in `sf_ui_screens::compose_screen` (any composing window can use them).
- Game: `mw_rpg_bevy/src/cast/make.rs` (the window), `effects.rs` `ContentSources::made_of_words` and `created.rs` `show` (made spells survive a load; one whose words are gone stays, without effects).
- Texts: `spellwords-*` in `base/l10n/en/bevyrrowind.ftl`; screen `spell_words` in `base/records/screens.ron`.

## Next, in order
1. The owner's answers: where the window opens in the game (magic window, spellmaker, altar), not in a fight, and a price.
2. **Known words:** nobody stores them; every word not `Hidden` is offered. The spec puts them in `SpellBook`, whose save format names no fields, so that needs a new version of `EFFECTS_BLOB`. A blob of its own for the
   player needs no migration.
3. `magic-flight`: exists: `OnSelf`, `Touch`, `Bolt` with its splash (`wide`), wards through `Then`. Missing: `Around`, `Cone`, `Beam`, `AtPoint` (spec "Travel shapes", over `sf_combat::area`).
4. `magic-cast`: the body does not follow the clock yet (spec M3): the cast move plays at its own speed under a gathered or held spell.
5. `item-spells`: `sf_effects::item` has meters and moments; missing is that a moment releases a sentence for a price.
6. The 86 magic effects of Morrowind without a kind (`docs/research/realdata/2-scripts-dialogue-effects.md`): not looked at.

## For the laptop
- `scene level-spell-words`: does the window open over the panel, and does the panel come back or stay closed after "Make the spell"? No test covers panel and window together.

## Setup of a cloud machine
`apt-get install -y libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`, or `mw_rpg_bevy` does not build. The first build takes long: start it before reading.

## Lines for the shared lists (not written there)
- CHANGELOG: Magic: a window puts spells together from words, in the scene `level-spell-words`; made spells are saved.
- ROADMAP: magic-words `[~]`: window built, waits for the owner's look and three answers.
