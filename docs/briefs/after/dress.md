# human-dress (lane dress), 25 December

**For the owner:** the adjustable human can wear a shirt, trousers, a cuirass and hair, and they follow every body. Nothing to open yet: the scene `human` comes from
the human's own row (lane life). Page with one real question, armour on a heavy body: `docs/reviews/sheet-human-dress-2026-12-25.html`.

**Built** (spec `superfargoth/docs/specs/human-dress.md`): `sf_human/src/fit/` (`bind` once per garment, `wear` once per person), `figure_wearing`, `Human::worn` in
`sf_human_bevy`, garments as rows in `superfargoth/base/framework/human/wardrobe.ron`. Skin under a garment is cut away; plates stay flat and grow; an outer garment stays
outside the inner one. Armour is option B of the page: `plate: false` in the file makes it A. Off with the human (`character.human.enabled`).
Nobody has seen it drawn. CI never ran. Merged with `claude/after`: tests of `sf_human` (49) and `sf_human_bevy` (9) and their clippy are green; `cargo hakari` is not installed here, so its
check was not run (new: `parry3d` in `sf_human`). The merge brings `claude/after-human-core` up to 671f5266a. MERGED: `claude/after-human-dress`.

**To the lane of `human-core` (life):** `figure_model` takes one more argument, `&Worn` (`&Worn::default()` for none), and `Human` has a field `worn`. For the level `human`:
`worn: ["shirt", "trousers"]`, and `"cuirass"`, `"hair"` as switches on the panel.

**Next**
1. `lay`: a garment made for another body onto the template. Plan: each vertex goes with its joints from the old skeleton's bone to the model's (turned, scaled along the bone by
   the lengths, across by the mean width of the two limbs there, in two directions), mixed by its weights; `bind`'s guard does the rest. Bones by `HumanoidBone` on both sides
   (`JointMap`, `RigMap`). Proven on a made-up old body; then a Morrowind adapter in `bevyrrowind/` for one shirt and one cuirass.
2. Hair under a helmet, after the owner's answer. 3. Rows `human-peoples`, `hair-colliders`, `head-rig`: not begun.

## For the laptop
When the real model is cooked: `bash bevyrrowind/tools/cargo_turn.sh test -p sf_human fit::` stays on the made-up one. Please list the names of the vertex groups of `gnm_body.npz`
(`vertex_group_names` or the like): the rows of the wardrobe for the real body need them.

Lines to add. CHANGELOG: "The ready-made human wears clothes, armour and hair that follow every body (`sf_human::fit`); no scene yet."
