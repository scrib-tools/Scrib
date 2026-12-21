# Character creation: research and recommendation (2026-12-22)

## Decision

One creation screen with a tab per step, any order, a live preview, a final confirm. Steps and entries are records. The same
steps can be opened one at a time by scripts, which gives the Morrowind census office later without a second system.

## How shipped games do it

| Game | Flow | Reversible | A choice shows |
|---|---|---|---|
| Elden Ring | origin, body, age, name, keepsake, face templates and sliders [E1] | name and appearance later; origin and keepsake locked at Finish [E1] | a one-line description [E1]; level and 8 attributes per origin [E2]; optional starting item [E3] |
| Baldur's Gate 3 | origin, race, class, background, abilities, skills, appearance (wiki order) [B] | class respec later; race, body, background fixed; looks and name at a mirror [B] | race, background and class feed skill proficiencies [B] |
| Oblivion Remastered | creator: race + origin, body, face, overview + name. Birthsign and class later, in play [O] | one last edit at the sewer exit, then fixed [O] | starting attributes and skills, strengths and weaknesses marked [O] |
| Morrowind (OpenMW) | name, race, class (10 questions, pick, or custom), birthsign, review [M1] | Back at each step; the review reopens any step and returns [M1] | review: health, magicka, fatigue, attributes, skills [M1] |
| Cyberpunk 2077 | lifepath, body, appearance, attributes, summary [C] | summary returns to any tab [C]; a pre-made V is offered [C] | lifepath story background [C] |

- Oblivion Remastered kept classes, replaced sex-based stats with a per-race origin, and made body type stat-free [O].
- In Morrowind each menu is opened by its own script instruction (`EnableNameMenu`, `EnableRaceMenu`, `EnableClassMenu`,
  `EnableBirthMenu`, `EnableStatsReviewMenu`), so the story decides when each step happens [M2].

## UX guidance

- Wizards suit rare tasks: explicit back and next, descriptive step names, visible progress, sensible first-run defaults [N].
  NN/g also advises a strict order, and says a task done in any order is a poor wizard [N]. Our choices do not depend on each
  other, so use tabs (as Cyberpunk's summary allows), not a locked wizard.
- Xbox guideline 112: a way back from every screen, full use with digital input alone, same button positions, logical focus
  order, linear lists loop [X1].
- Xbox guideline 101: default text at least 26 px (console) or 18 px (PC) at 1080p, scalable to 200% [X2].
- Choice overload hurts newcomers and permanent choices most: explain stats, ease comparison, group large lists, suggest
  picks. This is one UX researcher's summary of mostly non-game studies [G].

## Data

- BG3: `Progression` entries give per-level grants (`Boosts`, `PassivesAdded`, `Selectors` such as `SelectSpells`) for
  classes and races; mods merge by UUID [L].
- Foundry dnd5e: classes, subclasses and backgrounds carry typed "advancements" (grant items, choose items, trait, ability
  score); modules can register new types [F].
- OpenMW records: class (attributes, major/minor skills, specialization, playable, description), race (attributes, skill
  bonuses, spells, playable), birthsign (spells, texture, description) [M3].

### Proposed shape (our design)

- `sf.chargen.flow`: ordered `steps`, each `{ id, title, kind, source, default, required }`. Kinds (Rust verbs): `text`,
  `pick_one`, `review`; later `build`, `questionnaire`. Patchable, so a mod adds a step by saving a file.
- `source`: a record kind, or a group of the generic `sf.chargen.option` `{ group, name, text, icon, requires, grants }`.
  A new step such as "keepsake" or "lifepath" then needs no Rust and no new record kind.
- `grants` (generic words): set or add a stat, raise or tag a skill, add an ability or spell, add an item.
- Existing kinds (race, class, birthsign) are projected into the same option view by the content pack. No copies.
- The preview comes from the code that applies the grants.

## Slices

1. **Usable.** New game opens the screen: name (prefilled), sex, race, class (pick), birthsign. Preview of attributes, skills,
   health and magicka, spells, with changes highlighted. "Quick start" takes the defaults. Confirm applies and starts.
   Mouse, keyboard, pad. Dev runs still skip it (owner, DECISIONS 2026-10-26). Test: a made-up step and option added by file.
2. Item grants and one non-Morrowind option group on a synthetic level (proves generality).
3. Custom class (`build`): name, specialization, favoured attributes, major and minor skills [M1].
4. Open a single step from a script, review reopening a step, a "last chance to edit" point [M1][M2][O].
5. Classic census office: `questionnaire` (questions as records, a tally table picking the class, as OpenMW does [M1]);
   Socucius's dialogue opens the steps. Same records.
6. Appearance (parked): one more step kind.

**Content pack supplies:** races, sex, 21 classes, 13 birthsigns, their texts and art, the name default, the flow file.
**Framework supplies:** flow, step kinds, grants, preview, screen.

## Already in the repo

 `chargen_ops` applies race and class (`superfargoth/docs/specs/stats-as-built.md`, "Chargen"). Its init does not
add race or birthsign spells and abilities (same page, "Not in init"). Slice 1 must apply them, or the preview would lie.

## Open or unconfirmed

- UESP returned 403: Morrowind's in-office order rests on OpenMW source, not the game. 13 birthsigns is from the task.
- KCD2, dialogue-driven creation beyond Morrowind and Oblivion, and published talks: nothing solid opened.
- Skyrim RACE fields and BG3 `Origins` format: not opened.
- OpenMW sources are `master`, commit not recorded.

## Sources

- E1 https://eldenring.wiki.gg/wiki/Character_Creation
- E2 https://eldenring.wiki.gg/wiki/Origin
- E3 https://eldenring.wiki.gg/wiki/Keepsake
- B https://bg3.wiki/wiki/Character_creation
- O https://www.gamepressure.com/oblivion-remastered/character-creation/z2118dd
- C https://www.gamepressure.com/cyberpunk-2077/character-creation/z6c78d
- M1 https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwgui/charactercreation.cpp
- M2 https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwscript/guiextensions.cpp
- M3 https://openmw.readthedocs.io/en/latest/reference/lua-scripting/openmw_types.html
- N https://www.nngroup.com/articles/wizards/
- X1 https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/112
- X2 https://learn.microsoft.com/en-us/xbox/accessibility/xbox-accessibility-guidelines/101
- G https://www.gamedeveloper.com/design/spoiled-for-choice-the-psychology-of-choice-overload-in-games-and-how-to-avoid-it
- L https://bg3.wiki/wiki/Modding:LSX_files
- F https://github.com/foundryvtt/dnd5e/wiki/Advancement
