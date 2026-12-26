**For the owner:** your answer is built (one window, anywhere outside a fight, free). Scene `level-spell-words`, open the magic window, first row "Make a spell" (also on the panel, Insert). Choose words at the left (a dim one says why it does not fit), read what the spell will do and
cost at the right, press "Make the spell"; it is ready at once, X casts it. Switch: `magic.words.enabled` (on in the scene, off in the game). Look for: do you understand which word comes next?
The row is in every game's magic window while `magic.words.enabled` is on; in a fight it is quiet and says why. The world waits meanwhile, and the new spell is ready at once.

Scene `level-spell-shapes`: the next-spell key picks, X casts. Ember Ring burns all round you, Ember Breath (hold X) in front, Ember Ray in line, Ember Fall where you aim. Same switches as below, plus particles, on in the
scene, off in the game. Look for: do you see where each strikes, and are the sizes right? No own flame, beam or sound yet, only balls of particles.

**Not in tonight's `main`** (cut `ci/after24`, d938c2221, compared 25th 21:00): the row "Make a spell" in the magic window came after the cut. There the spell window opens only from the scene's panel (Insert), and
the shapes are in. The row, the repair "ready at once though the world waits" (dc03bde23) and the panel's reason in words (98f904446) are in `claude/after`; they reach `main` with its next merge.

# Lane `magic` (branch `claude/after-magic-words`)

Spec: `superfargoth/docs/specs/magic.md`, "Making a spell". **Nobody has seen the window.** CI on the cut `ci/after24` (run 51791054775):
`mw_rpg_bevy` 864, `sf_combat` 146, `sf_combat_bevy` 113, `sf_effects` 107, `sf_effects_bevy` 15, `sf_ui_screens` 495, all green; its five red tests are other lanes'. CI has not run on what came after the cut (above).
Checked for the shapes: all tests of `sf_combat`, `sf_combat_bevy`, `sf_effects`; all of `mw_rpg_bevy` on the merge 4d24e12ae (one failed, a count of resting listeners that these shapes raise by one, corrected and run
again by name); `level::known::` of `mw_exterior_bevy`. After later merges only the named tests, clippy and the build of the game.
Checked for the magic window's row (ee14aaa17): `cast::`, `magic_window`, `recharge`, `spellmaking` of `mw_rpg_bevy`; legend, list and compose of `sf_ui_screens`; `level::known`, `level::spell_words` and the pause menu's magic entry of
`mw_exterior_bevy`; clippy of these and of the game. The size tests of `sf_ui_screens` pass too. `MERGED: claude/after-magic-words`.

## Built
- Engine: `SpellDraft`, `SentenceError`, `Word::Casts` (`sf_effects`); headings and refused options in `sf_ui_screens::compose_screen` (any composing window can use them).
- Game: `mw_rpg_bevy/src/cast/make.rs` (the window), `effects.rs` `ContentSources::made_of_words` and `created.rs` `show` (made spells survive a load; one whose words are gone stays, without effects).
- Shapes that strike at once: `sf_combat/src/field.rs` (who is in it, walls, cap; no Bevy), `sf_combat_bevy::projectile` (`StrikeField` in, `FieldStruck` out), `Shape` in `sf_effects/src/data.rs`,
  `cast/bolts.rs` `land_fields`, `cast/fx.rs` `fields`. `SourceDef::travel` is a `Shape` now. One more shape word = a record in `base/records/magic_words.ron`.
- Texts: `spellwords-*` in `base/l10n/en/bevyrrowind.ftl`; screen `spell_words` in `base/records/screens.ron`.

## Next, in order
1. **Known words:** nobody stores them; every word not `Hidden` is offered. The spec puts them in `SpellBook`, whose save format names no fields, so that needs a new version of `EFFECTS_BLOB`. A blob of its own for the
   player needs no migration.
2. `magic-flight`: built, spec "Travel shapes" (researched; numbers are the agents' guesses). Missing: `spares` (friends), a sign where Ember Fall will land, a look and a sound of its own per shape, enemies that use them.
3. `magic-cast`: the body does not follow the clock yet (spec M3): the cast move plays at its own speed under a gathered or held spell.
4. `item-spells`: `sf_effects::item` has meters and moments; missing is that a moment releases a sentence for a price.
5. The 86 magic effects of Morrowind without a kind (`docs/research/realdata/2-scripts-dialogue-effects.md`): not looked at.

## For the laptop
- `scene level-spell-shapes`: do six people with one record stand there, and are the particles of the breath and the ray visible from the first person?
- `scene level-spell-words`: does the window open over the panel, and does the panel come back or stay closed after "Make the spell"? No test covers panel and window together.

## Setup of a cloud machine
`apt-get install -y libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`, or `mw_rpg_bevy` does not build. The first build takes long: start it before reading.

## Lines for the shared lists (not written there)
- CHANGELOG: Magic: a window puts spells together from words, opened from the magic window outside a fight, free (off in the game: `magic.words.enabled`); made spells are saved.
- CHANGELOG: Magic: spells can strike all round the caster, in a cone, along a ray or at a point aimed at (scene `level-spell-shapes`).
- ROADMAP: magic-flight `[~]`: built, waits for the owner's look.
- ROADMAP: magic-words `[~]`: window built and opened from the magic window as the owner answered, waits for their look.
