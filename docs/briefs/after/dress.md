# human-dress (lane dress), 25 December, 15:50 Bangkok

**For the owner:** scene `level-human`, Insert, "Clothes": shirt, trousers, boots, cuirass and hair on and off on the left of three people; then drag Leg length and
Weight. They are cut from the stand-in figures, so they are as square as those. Page with one real question, armour on a heavy body: `docs/reviews/sheet-human-dress-2026-12-25.html`.

Researched: yes. Spec `superfargoth/docs/specs/human-dress.md`. Off in the game (`character.human.enabled`). Nobody has seen it drawn. CI never ran; `cargo hakari` is not installed here.

Green here: `level-human` (6 tests), `sf_human` `fit::` and `parts::` (9), `sf_human_bevy` (9), `sf_level`, clippy of these crates and of `mw_fx_bevy`, `mw_exterior_bevy`.
The merge brings `claude/after-human-core` up to 85a50795b (scene, converter). MERGED: `claude/after-human-dress`, `claude/after-human-core`.

**Red in `claude/after`, not from here (lane `touch` or `fall-leaves`):** `mw_fx_bevy` `tests::every_shipped_file_is_a_playable_effect`: "records/fx/smoke_column.ron: smoke_column starts", 0 emitters
instead of 1. Cause not looked for; the effect files and `sf_fx*` are the same here as in `claude/after`. The other tests of that crate passed.

**Built:** `sf_human/src/fit/` (`bind`, `wear`), garments as rows in `superfargoth/base/framework/human/wardrobe.ron`. New in this run: `parts.ron` beside it says which joints make torso,
seat, arms, hands, legs, feet and scalp (`sf_human/src/parts.rs`, `HumanModel::add_parts`, done by `HumanLibrary` for every model): the real body names none of them. A level's `humans` have
`worn`; a kit row `human.wear.<garment>` is a switch; wardrobe and parts come through the VFS, a mod's wins, live (`mw_fx_bevy/src/human.rs`).

**Next: `lay`, a garment made for another body** (not begun; planned against the code)
1. `sf_human/src/fit/lay.rs`. In: `races::OldBody` (naked, for widths), one `races::OldPart` of cloth on the same joints, the model, its `JointMap`. Out: a `Garment`, then `bind`.
   - Known bones: old joints with a bone whose joint the model has. The others count as their nearest known ancestor's (`OldBody::to_human` does it for the old side; the model's side the same way).
   - Per bone one affine change. Along the bone: from joint to the next known one down the trunk or limb (hips to spine, upper chest to neck). At the end of a chain (head, hand, toes): as far as its skin reaches.
     Across: two axes, made from the bone and world Z (Y when the bone runs along Z), the same on both sides, so that forward stays forward; from middle to middle and spread to spread of the skin that hangs on that
     bone, old and new. Limits of the ratio belong into `wardrobe.ron`.
   - A point: its bones' changes mixed by its weights; points at one place take their mean, or seams open between stiff parts. `plate` = one plate for each part.
   - Proof: an old body made from `sample::made_up` (shorter, wider, arms level, fewer spine joints), a shell cut on it, laid, against the same shell cut on the model; then the counts of `fit/tests.rs`.
2. A garment as a file (`.sfgarment`, as `file.rs` does for a model), read by `HumanLibrary` from the models' folder; `Garment` needs a picture, its look has only a colour.
3. The adapter: an example in `mw_bake` beside `old_bodies.rs`, whose `old_body` and `old_part` already read a race and a part from the install. One shirt, one cuirass.
4. Hair under a helmet, after the owner's answer. Rows `human-peoples`, `hair-colliders`, `head-rig`: not begun.

## For the laptop
After `human-core.md` "The real body": put `gnm_body` in place of `made-up` in `bevyrrowind/base/levels/human.ron` (do not commit) and open `level-human`. Wanted: every log line with `human` in it
(a garment that cannot be worn says why), and the time of the first `human "gnm_body": built in ... ms`. Do shirt, trousers and boots sit on the real body, above all at armpits, crotch and ankles?

Lines to add. CHANGELOG: "The ready-made human wears clothes, armour and hair that follow every body (`sf_human::fit`), scene `level-human`."
