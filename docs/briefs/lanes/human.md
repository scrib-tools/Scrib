# The ready-made human: one plan for all rows `human-*` (25 December, 12:40)
Owner, 25 December: no rounder old bodies, "we'll provide humanoit - like solution", the way of Humanoit and Google's head; "a nice set of lanes to do before tonight". 20 December: a ready-made parametric human, body and face, is "pretty important", belongs with character creation, Morrowind gets it as a replacer. This is any game's human; Morrowind is one user of it.
**Model:** GNM Body v4 (Google, Apache-2.0, code and weights). Facts, sources, licences, risks: `human-research.md` beside this file (into `docs/research/parametric-human-2026-12-25.md` with your first commit). `COMMON.md` 12 holds; the owner's words above fix the direction, `human-creator` makes the page for what the player sees.
**The data** is 79 MB and never goes into git: `gnm_body.npz` from the repository or page named in the research, no login; the tool downloads it by one command and checks its SHA-256 against the model card. The notice into `THIRD_PARTY_NOTICES.md`, the licence text beside the cooked file. Every test runs on a made-up model of a few dozen vertices, built in code.
Inside (read 12:35): 37,105 vertices, 74,000 triangles with UVs per corner, 64 joints (`joint_names`, parents, rest positions), `vertex_identity_basis` 352 x 37105 x 3 with `joint_identity_basis`, `expression_basis` 383 x 37105 x 3, `skinning_weights` (at most 4 per vertex), `vertex_groups` 53 with names, `mirror_indices`, `mesh_component_names`, a joint regressor, an optional rig of 88 joints with twists. Check units and axes before you use them.

## Who owns what (nobody edits another row's crate; a need goes into its brief as one line)
| Row | Owns | Gives the others |
|---|---|---|
| `human-core` | `sf_human` (without Bevy), `sf_human_bevy`, the converter, the spec, the level `human` | the cooked file, `HumanModel`, `HumanShape`, the evaluated mesh |
| `human-measures` | `sf_human/src/measures/` and its data files | named sliders and presets as files |
| `human-rig` | the map of joints to our skeletons | the human walks and fights with our clips |
| `human-lod` | the cook step for detail levels | the same person far away for little |
| `human-looks` | `sf_skin_bevy`: skin, eyes, hair light | materials for any character |
| `human-dress` | `sf_human/src/fit/` | clothes, armour and hair follow the body |
| `human-creator` | the creator's page and rows | the player builds a person, saved |
| `human-peoples` | extra shapes as files | pointed ears, tusks, other heads |

**The seam, so that all start at once** (`human-core` pushes these types with their tests as its first commit, within 45 minutes; until then write against this text):
- `HumanModel`: template positions, triangles, UVs, joints (name, parent, rest), four weights per vertex, vertex groups by name, a list of **shapes**. A shape has a name, a kind (`identity`, `expression`, `extra`), deltas for vertices (sparse or whole) and for joints. An extra shape is a file added beside the model by a game or mod: same type.
- `HumanShape`: `Vec<(String, f32)>`, like `ShapeWeights` in `sf_character/src/assemble.rs`, which is reused where it fits; stored by name, so that a save survives a new model. Unknown names are ignored with one warning.
- `evaluate(&HumanModel, &HumanShape) -> positions, normals, joints`: plain sums, off the frame, once per change, cached by its key as `assemble` does. Expressions are live: morph targets on the head part alone, few of them (Bevy has a ceiling), chosen by a file.
- Then it is an ordinary skinned part of `sf_character`: no second path for people.

Everything is off in the game (`character.human.enabled`), on in its scene. Merge into `claude/after` often: what stands by 18:30 is tonight's; the rest goes on from the handoffs.
