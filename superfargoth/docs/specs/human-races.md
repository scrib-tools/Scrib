# The build and skin of a people (`human-races`)

A game has peoples: tall and thin, short and broad, each with its skin. An older game says so with a few old bodies, a picture on each and a scale. This part reads such a
body, finds the ready-made human ([`parametric-human.md`](parametric-human.md)) with the same build, and writes it down as one text record. For any game and any
model. Code: `sf_human::races`; data: `sf.human.race` and `sf.human.race_fit` records.

## Owner
- 2026-12-25, 13:40: "the big challenge is to have the body fit the texture, size and build of each race". These words fix the design: size, build and skin of the old
  body are what the new one gets. So no page with options; the look is judged on the real model.
- 2026-12-25: `docs/reviews/sheet-human-faces-2026-12-25.html` asks how much of the old look a *face* keeps. This part does not depend on the answer.

## Industry comparison
Opened 2026-12-25, by commit (Epic's and UESP's pages are blocked in this session, so nothing is said about MetaHuman here):
- [OpenMW `npc.cpp` `Npc::adjustScale`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwclass/npc.cpp): a race is one body, scaled across by its weight and upward by its height; the
  collision shape stays the same for all, and in first person only the height counts. **Taken as input**: the old body is measured as the game shows it, scaled. Not taken as the way to draw: a
  scale makes heads and hands wide too.
- [xEdit `wbDefinitionsTES5.pas`](https://github.com/TES5Edit/TES5Edit/blob/dev-4.1.6/Core/wbDefinitionsTES5.pas) (Skyrim's records): a race still has height and weight for each sex, and beside them skin tones
  as tint colours over a shared picture. **Taken: build and tone are data of the race, apart from each other**, and a tone is a colour, not a picture for each race.
- [MakeHuman `0_modeling_a_measurement.py`](https://github.com/makehumancommunity/makehuman/blob/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/plugins/0_modeling_a_measurement.py): a girth typed in centimetres is
  found by halving one slider's range until the tape reads it, ten tries, and stops at the slider's end without a word. **Taken: measure on the mesh, not on paper.** Not taken: one slider at a time (the next one spoils
  the last), and the silence at the end.
- [Anny `anthropometry.py`](https://github.com/naver/anny/blob/8f35dc2df1c4062fd2fae86734f9705de50c0c2b/src/anny/anthropometry.py): waist, height and volume read off fixed vertices of its own mesh. An old body has other vertices, so ours
  measure by joints ([`human-measures.md`](human-measures.md), after SMPL-Anthropometry).

## Reuse check
- `measures::Ruler` reads the same tape off both bodies: the old one is dressed up as a `HumanModel` whose joints have the human's names. No second way of measuring.
- `measures::Sliders`, `limit`: the unknowns are the sliders, so a race file is one a person can read and change by hand, and the creator shows the same rows.
- `faces`: `Picture`, the linear read. `rig::JointMap`: which joint of the human is which bone. The Cholesky of `measures`. `smooth::SkinSurface` for the adapter.
- Ledger: nothing on this. Crates: none needed; the system has at most two dozen unknowns.

## How
1. **The old body** (`OldBody`): joints named as bones of a humanoid, parts with their skin and picture, in metres as the game shows them. A human joint the old skeleton lacks is put between its
   neighbours, as far along as in the human.
2. **Measure** what the rule names (`off`: how far off, in metres, is no matter). A race's own `skip` leaves out what cannot be compared: the calf of a leg that bends backward.
3. **Solve** all sliders at once: smallest sum of `((wanted - found) / off)^2` plus `(slider / loose)^2`, by Gauss-Newton on the real mesh (girths are not linear). A slider at the end of its range stays there and the
   others go on. If the person lies past what `limit` allows, the prior is made stiffer until it does not: never a body that cannot exist, and never one that `limit` changes afterwards.
4. **Say what is left.** For each measure: wanted, found. Printed, and written as comments into the file.
5. **Tones.** For each region of the rule (joints with a name): the texels under the skin that hangs on them, by area, the middle share from dark to light (painted light and shade are at the ends). One region is the
   tone, the others are factors of it, so a person with their own face keeps one skin from head to foot. Parts the adapter calls cloth are not read.

**One skin without seams.** The human is one mesh. `skin_factors` gives each vertex the mix of its joints' regions by their weights, so a tone fades where the skin bends, at neck, wrists and ankles.

**What is lost** and said: everything painted. Muscles, scars, hair on the chest, stripes, scales: only the tone of a region is kept. The report gives how much the lightness varied in it.

**Between persons.** `person(seed)`: each slider plus its `spread` times a normal number, then `limit`; `tone(seed)`: lighter or darker by `spread`. The old games have one body for a race, so the spread of builds is a guess in the rule;
the spread of tones is read off the heads.

## The record (`sf.human.race`, id `<people>.<build>`)
`shape` (slider: weight), `spread` (slider: one standard deviation), `skin` (`tone` linear, `spread`, `regions`: factors). One more people needs: a file. The id's words are the game's own; nothing in the engine knows "male".

## A person of a people in a scene
`Human.member` (`sf_human_bevy`) names a people and the person's number; nothing else is needed for size, build and skin.
- **Build:** the race's `drawn(seed)` plus the person's own weights, so a slider at 0 leaves the person as they are; then `limit`, as for everyone. All off the frame, in the build that is there already.
- **Skin:** the person's tone is the material's colour, the regions are vertex colours of the same mesh (`tint`). A colour of a vertex cannot be above 1, so the material holds the tone of the lightest region and the
  others are darker shares of it. No second picture and no second mesh. Someone without a people has no vertex colours and the shared material, as before.
- **Which surfaces:** those that `human.ron` calls `toned`. Eyes and clothes are not.
- One material for each tone, dropped with the last person who has it.
- A people that is not there: said once, the person is drawn as the model is.
- The library takes the races from the game's records, again after a reload: a saved file changes who stands there.
- Scene `level-human-races` (check HUM-3): two made-up peoples, three persons of each, on the plain figure; the panel picks people and person of the first.

## Sliders this adds
Eight sliders cannot follow ten girths. `human.ron` gets the page `proportions`: length of the arms, girth of neck, chest, waist, arms, thighs, calves; each holds the other lengths and girths.

## Open
- No real body and no real model has been seen by this. Of Morrowind's women a 55 cm waist at 1.88 m is known (`docs/research/realdata/1-bodies.md`): it will not be reached, and the report will say by how much.
- Snouts, tails, bent legs, ears and tusks: `human-peoples`. Head size: the human's own; an old head is larger than life.
