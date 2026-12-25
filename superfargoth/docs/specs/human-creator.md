# Shaping a person in character creation

Status 2026-12-25: the owner answered the page (way C); design below. Built: the data, the rules, the screen's rows, the host and the words ("Built so far"). The figure too; nobody has seen it. The human itself is
`parametric-human.md` (row `human-core`), its named sliders and presets the row `human-measures`. The screen it goes into: [`character-creation.md`](character-creation.md).

## Owner

Page: `docs/reviews/sheet-human-creator-2026-12-25.html`. **Answered 2026-12-25, 13:45:** "the sheet human creator seems alright". So: way C (pick a person, mix in a second one, "Shape further"
opens the sliders of one part at a time), Morrowind's own faces stay beside the new people, and the look can be changed later in the game. Owner, 2026-12-20: a ready-made parametric human,
body and face, is "pretty important", belongs with character creation, and Morrowind gets it as a replacer.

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

## Design (way C)

**What the player does.** One step of the creation, "Whose build is yours?", there only while `character.human.enabled` is on. Left, in place of the list, rows one walks through:

| Row | Kind | Does |
|---|---|---|
| Start from | choice | the game's own look (no shape: the old head and hair are what is seen), then the ready people, by name |
| A little like | choice | nobody, then the ready people |
| How much | slider, 0 to 100 % | moves the face from the first person towards the second |
| Height, Build, Age | sliders | the body; the step's record names which stand in front |
| Shape further | button | the same rows give way to the sliders of one part, with a row to choose the part and one to go back |

- With the game's own look chosen only the first row stands. It is the default, so nothing changes for who does not touch it.
- A new first person starts afresh: no second one, no slider moved (as on the page the owner tried). The mix never takes away a slider the player moved.
- Taking somebody "a little like" for the first time sets "how much" to 40 %, so that something is seen.
- Up and down walk the rows; left and right change the row the focus is on (on a button: the step, as everywhere). The other step keys (tab left, tab right) always change the step. A mouse drags, or presses an arrow.
- The middle shows the person. A slider that is dragged shows each figure that got finished; none blinks (`sf_human_bevy`).

**Data.** A step kind `shape` in `sf.chargen.flow`, with `shape: (front: [...], pages: [(id, title)], mixes: [...])`: the sliders in front, the parts in their order with their Fluent titles, the parts
a second person moves. Sliders and people are the records `sf.human.slider` and `.preset`; their names are Fluent ids made from the record's id by the host. One more person, slider or part: a line in a file.

**Who holds what.** `sf_human::measures::Shaping` (no Bevy, no words): first person, second, how much, moved sliders, and the `HumanShape` they come to, every slider within its range. `sf_ui_screens`: a step body of rows
(choice, slider, button) that knows nothing of humans. The host (`mw_rpg_bevy`) joins the two and draws the figure as a `Human`. What is saved is the shape alone (`PlayerIdentity::shape`): opened again,
"Start from" stands on "As you are".

**Changing the look later.** The same screen with a flow of its own (`change_look`): sex, race, class, sign and name are not asked and stay. How a player comes to it (a mirror, a barber) is a thing in the world that opens a flow by its name.

**Limits.** Without the converted model the figure is the made-up one of square tubes; its sliders are stand-ins. The page's limit "together no farther than people are" needs the fitted sliders of the real model
(`Sliders::limit`); until they are there each slider only keeps to its range. The world's own body is not a `Human` yet: only the creation screen shows the shape. Peoples the model cannot show (elves, orcs, beasts): `human-peoples`.

## Built so far (of point 1)

- `sf_rpg::chargen`: `StepKind::Shape`, `ChargenStep::shape` (`ShapeStep`: `front`, `pages`, `mixes`, `first_mix` in percent, 40 when absent). It never counts as missing.
- `sf_human::measures::Shaping` and `Start` (`Own`, `Now(shape)`, `Preset(id)`): `choose`, `liken`, `mix`, `slide`, `value`, `shape`. Only the game's own look gives an empty shape.
- `sf_human::sample`: stand-in mixes `height`, `weight`, `build`, `age`, `jaw_width`, `cheeks_width`, `mouth_width` on the made-up model.
- `sf_ui_screens`: `ChargenBody::Rows` (`chargen_rows.rs`).
- The host: `mw_rpg_bevy/src/chargen_shape.rs` (`ShapeHost`: rows, asks, words; one function says which rows stand), used by `chargen_screen.rs`. `open` takes the step out while `HumanSettings::enabled` is not on, and
  for the windows; a character then keeps the shape they have. "How much" stands only while there is a second person: without one it would move nothing. Lists go round their ends. One press moves a slider by
  `ui.chargen.slider_step` (0.05 of its length, Guess).
- The shipped step `person` after `sex` in `bevyrrowind/base/records/chargen.ron`, its words in `bevyrrowind.ftl`: `chargen-person-<id>`, `chargen-slider-<id>`. A test holds step, people, sliders and words together.
- The figure (`mw_rpg_bevy/src/chargen_figure.rs`): a `Human` while the picks have a shape and the switch is on, else the character. Each kind is an entity of its own; the old one stays until the stage
  has turned to the new one. `ShapeStep::model` and `worn` say who stands there and in what. The stage needed nothing: `sf_character_bevy` copies whatever stands under `OnStage`; `HumanPlugin` only runs
  before it. Shots by joint name, `chargen_person_face` while that part is open.

## Next

1. `change_look` and a way to it in a test level.
2. The body in the world: `human-core` with `human-rig`.
