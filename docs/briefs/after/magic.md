**For the owner:** a page with three questions on how spells are put together: `docs/reviews/sheet-spell-words-2026-12-25.html` (which window, where, does it cost). In the game nothing new to
see yet. The four finished spells are in `bevyrrowind scene level-spell-words`, as before.

# Lane `magic` (branch `claude/after-magic-words`)

Spec: `superfargoth/docs/specs/magic.md`, "Making a spell" (sources, reuse, the owner's words). **No window opened, CI never ran.**
In `claude/after`; all tests of `sf_effects`, `sf_effects_bevy` and `mw_rpg_bevy` green on the merge (951), clippy of the first two.
`MERGED: claude/after-magic-words`.

## Found: most of row `magic-words` stood already
Words, grammar, cost, triggers, casting clocks, four spells and their scene are from 23 December (spec M1). Missing was the player's part: making a spell.

## Built now
- `Word::Casts`: the way of casting as a word (`gathered`, `held` in `base/records/magic_words.ron`). One more: a line there and its name in `l10n/`.
- `SentenceError`: what is wrong with a sentence, as data; the log's texts are unchanged.
- `SpellDraft` (`sf_effects/src/draft.rs`): `add`, `offer`, `remove`, `prices`, `sources`, `spell`.

## Next, in order
1. **The window**, over `sf_ui_screens::compose_screen` as `mw_rpg_bevy/src/dialogue/spellmaking.rs` does it, but in its own file (`cast/make.rs`), opened by a row of the panel of `spell-words` (which
   every answer of the owner needs). `ContentSources::words` in `effects.rs` holds the `Words`; it is private. `ComposeOption` needs a group heading and "dim, with a reason". Each `SentenceError` gets a Fluent text in player's words.
2. **Keeping it:** `created::get_or_create` with the kind `sf.effects.spell`. `created::show` hands on only `SPEL` records (`show_made_spells` takes `Spell`): give it the word spells too, compiled there, or a load drops them from
   the book (`EffectsSave::restore`). A made spell whose word is gone should stay in the book as a source without effects. Its name is typed text, `title` is a text key: `text()` falls back to the key; check it.
3. **Known words:** nobody stores them. The spec puts them in `SpellBook`, whose save format names no fields, so that needs a new version of `EFFECTS_BLOB`. A blob of its own for the player needs no migration. Until then
   the scene can offer every word that is not `Hidden`.
4. `magic-flight`: exists: `OnSelf`, `Touch`, `Bolt` with its splash (`wide`), wards through `Then`. Missing: `Around`, `Cone`, `Beam`, `AtPoint` (spec "Travel shapes", over `sf_combat::area`).
5. `magic-cast`: the body does not follow the clock yet (spec M3): the cast move plays at its own speed under a gathered or held spell.
6. `item-spells`: `sf_effects::item` has meters and moments; missing is that a moment releases a sentence for a price.

## Setup of a cloud machine
`apt-get install -y libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`, or `mw_rpg_bevy` does not build. The first build of it takes long: start it before reading.

## Lines for the shared lists (not written there)
- CHANGELOG: Magic: the way of casting can be a word of the spell; spells can be put together word by word in the engine (no window yet).
- ROADMAP: magic-words `[~]`: engine half built, window next.
