# human-races (lane world), 25 December

**For the owner:** a program that reads Morrowind's old bodies and finds, for every race, man and woman, the realistic human of the same size, build and skin. It makes a page with old and new side by side.
Nobody has seen a real result: the human model and the game are on the laptop only. Nothing changes in the game yet.

**The one command for the laptop** (Git Bash, in Scrib, branch `claude/after`; first the download and `human_convert` of `human-core.md`, which make `target/human/gnm_body.sfhuman`):

    bash bevyrrowind/tools/cargo_turn.sh run --release -p mw_bake --example old_bodies -- target/human/gnm_body.sfhuman

With `nord` or any part of a race's id as a last word: only those. How long it takes is not known (it was never run). It writes `target/human/races/`: `page.html` and `human_races.ron`. **Show the owner the page**, send back
what it prints: for each race the old and the new measure in cm, and what it could not read.

**What to look for on the page:** is an Orc as broad, a High Elf as tall and thin as before? Is it the skin of the race, neck, hands and feet in one tone with the face? Known before: the women's 55 cm waist cannot be reached,
the page says by how much. Khajiit and Argonians get a human's legs and no tail (`human-peoples`).

**When the page is good:** copy `human_races.ron` to `bevyrrowind/base/records/`. The kind is registered, any mod may patch it.

**Built** (`sf_human/src/races/`, rule `superfargoth/base/framework/records/human_races.ron`, spec `superfargoth/docs/specs/human-races.md`; Morrowind's part `bevyrrowind/base/bake/old_bodies.ron` and the tool):
- An old body on any skeleton is measured with the sliders' own tape; all sliders are solved together, inside the limits of people; what is left is printed.
- Tones by region out of the pictures (cloth left out), the spread between persons from the heads; `person(seed)`, `tone` of a person.
- Seven new sliders (page `proportions`: girth of neck, chest, waist, arms, thighs, calves, length of the arms). **The sliders must be fitted again; the tool does it by itself.** The creator may show or skip that page.
- Proven on a made-up old body with another mesh and skeleton: its numbers found again to 0.2 of a step, measures to 4 mm. 9 tests; `sf_human` 58 green, clippy clean on it, `mw_bake`'s tools and `mw_mods`. CI never ran.

**Not known, or a guess:** `loose`, `off`, the spread of builds, the share of texels that counts as skin. Whether the seven new sliders can be made by the real model (else "LEFT OUT" is printed, and fewer are used).

**Next**
1. After the page: correct the rule. 2. Draw the tones: `skin_factors` gives a colour for each vertex; `sf_human::figure` (lane `life`) must put it into `MeshData::colors`, times the person's tone in the material. Not done.
3. Which person is which race: the adapter picks `<race>.<male|female>` and `person(seed)` from the id of the character; then their `.face.ron` (`human-faces`).

Lines to add. CHANGELOG: "Old bodies to the build and skin of a people for the ready-made human (`sf_human::races`, tool `old_bodies`); not in the game."
Ledger: none (nothing measured on real data).

MERGED into `claude/after`: `claude/after-human-races`, `claude/after-world` (33cef4382).
