# Shaping a person in character creation

Status 2026-12-25: researched; the page for the owner waits for an answer; what every option needs is built (below). The human itself is
`parametric-human.md` (row `human-core`), its named sliders and presets the row `human-measures`. The screen it goes into: [`character-creation.md`](character-creation.md).

## Owner

Page: `docs/reviews/sheet-human-creator-2026-12-25.html` (three ways: pick and mix, sliders, both; recommended: both, pick and mix first). **Not answered yet.** Owner,
2026-12-20: a ready-made parametric human, body and face, is "pretty important", belongs with character creation, and Morrowind gets it as a replacer.

## Industry comparison

Opened 2026-12-25, by commit:

- **OpenMW** [`race.cpp`](https://github.com/OpenMW/openmw/blob/6b464b5/apps/openmw/mwgui/race.cpp):67-97: previous and next buttons for sex, face and hair, a scroll bar that turns the figure. No shaping.
- **Skyrim, RaceMenu's new menu** [`PresetDocument.cpp`](https://github.com/Wuerfelhusten/open-racemenu/blob/04649d6/source/native/previews/src/PresetDocument.cpp):54-64, 203: a whole look is a
  JSON file (`.jslot`: morphs, hair colour, ...); `PresetCapture.cpp` draws a picture of each. So a preset is a file a player can hand on.
- **Baldur's Gate 3** [mod that opens the creation screen again](https://github.com/Exty-0913/bg3-race-cosmetic/blob/538f0d9/README.md): the look is a layer of its own beside race, class and abilities, which stay.
  So the shape is kept apart from the picks that carry rules.
- **MakeHuman** [`modeling_sliders.json`](https://github.com/makehumancommunity/makehuman/blob/a8bc2d5/makehuman/data/modifiers/modeling_sliders.json): sliders by body part are a file; 146 for face and neck, nine "macro" ones (age, muscle, weight, height, ...) in front.
- **GNM** [`README_HEAD.md`](https://github.com/google/GNM/blob/69a73d4/gnm/shape/README_HEAD.md): unnamed components, typical range -3 to +3; a sampler makes identities by gender and ethnicity, for the head model only.
- **Not opened** (hosts blocked in this session): Larian's, CD Projekt's, Capcom's and Epic's own pages. An earlier run read Epic's: up to three presets blended per region (`docs/briefs/lanes/human-research.md` on `claude/orders`).

## Reuse check

- `sf_character::ShapeWeights`: weights by name, order-independent cache key, baked at assembly. It is the shape; no second type.
- The figure of the creation screen, its `inv.framing` shots, the flow record and `kit` sliders (`sf_ui_screens/src/widgets.rs` `spawn_slider`) exist.
- Missing: a step kind for shapes (waits for the answer), presets as files (`human-measures`).

## What every option needs (built)

- `Person::shape` (`sf_character/src/source.rs`): whoever makes a person says their shape; the game's adapter hands it to the recipe. A name the parts do not have does nothing.
- `ShapeWeights::set`, `mix` (from one person towards another; a name only one has counts as 0 in the other) and `finite` (a broken number never reaches a mesh).
- The game keeps it in `PlayerIdentity::shape`, beside head and hair and not instead of them: turning the new body off brings the old face back. Saved by name (`PlayerExt` v6; v5 and older load without a shape).
- The creation screen over a running game keeps the shape it does not ask about. A new game starts without one.
- Console: `chargen shape <name> <value>`, `chargen shape none`.

## Next

1. The answer. Then a step kind `shape` in the flow record, its rows from the files of `human-measures`.
2. The figure shows it as soon as `human-core`'s mesh has shapes of these names: the recipe already carries them.
