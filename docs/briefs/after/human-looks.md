# Skin, eyes and hair (rows human-looks, human-lod)

**MERGED: claude/after-human-looks** (25th; its half without a scene). `cargo hakari` was not run: it is not installed here; the new crate has the hack.

**To test:** nothing to open yet, there is no scene. Page for the owner: `docs/reviews/sheet-human-looks-2026-12-25.html` (two questions).
Researched: yes. Spec: `superfargoth/docs/specs/skin-eyes-hair.md`.

**State (25th):** crate `sf_skin_bevy`, switch `character.looks.enabled` (off), `character.looks.full` (off until its cost is measured: the cheaper arm). Put
`BodyPart("skin" | "eye-brown" | "eye-blue" | "hair")` on any mesh with a `StandardMaterial`; looks are `base/framework/human/looks.ron`. One more
look needs: a file. Its 4 tests are green: the switch, the file, the table, and all 18 shader forms link and validate without a card.
**Nobody has seen it, no picture was drawn, CI never ran, no milliseconds.** No game or sample links the crate.

## Next
1. A scene `level-human-looks`: skin balls of three sizes, an eye, a strand cylinder, a lamp that moves, both switches on the panel. `sf_level::Object`
   needs a field for a look, and a ball (`Shape` has none). Then `CATALOG` in `mw_devtools_bevy`, the look file through the VFS.
2. A drawn check without a window (as `sf_cloth_bevy` `render_tests.rs`): the pipelines build. llvmpipe comes with `mesa-vulkan-drivers`
   after `apt-get update`; also needed to build here: libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev.
3. `sf_human_bevy` (lane `life`): `BodyPart` on its meshes by surface name. For lane `life`: may the surface's look in `human.ron` name one?
4. The iris' middle in GNM's texture coordinates. 5. `human-lod`: not begun.

## For the laptop
Which texture coordinates has the front-most vertex of each eye in the real `gnm_body.npz`, and how many millimetres is one step of u and v there?

For `docs/ledger`: skin by a table of angle and roundness chosen over a blur on the screen: no second target, no pass; pores stay hard.
