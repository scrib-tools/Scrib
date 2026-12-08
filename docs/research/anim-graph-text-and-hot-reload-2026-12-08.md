# Movement graphs as short text, and hot reload of animation (2026-12-08)

Questions from the owner: is there a crate that already does movement graphs as a short text file, and what is the
industry standard for hot reloading animation? "Read" = source or page opened in this run.

## Short answer

- **No crate to switch to. Keep `sf_anim_graph`, and write its files in the short form it already half supports.**
- **The standard way to keep a graph short:** rules from a *group* of states (or any state) expanded into plain
  transitions by the graph compiler, an explicit transition winning over a general one; clip sets swapped without
  touching the graph.
- **The standard for hot reload:** source file, compiled product, the running game swaps the product. Characters that
  use it restart. That is what our dev builds do.

## Crates and engines

| | What was found | Verdict |
|---|---|---|
| `bevy_animation_graph` 0.11.0 (read, commit 02ce2fe, 2026-11-15; MIT/Apache, Bevy 0.20) | RON files, egui editor, root motion, blend spaces. A state can carry a `state_transition`: "from every other state", expanded at load (`state_machine/high_level/mod.rs:255`). No inertialization (no hit in `crates/`). States and transitions are keyed by UUID, ~12 lines per transition: made by its editor, not by hand. README: "useful for small-ish projects", graph files may need changes between versions. | Not a replacement: we would lose inertialization and the `joins` table, for a longer file. Its editor is still worth a look later. Corrects `animation.md`, which has it on Bevy 0.19. |
| `animgraph` 0.1.0 | Last release 2023-05 (`animation.md`, checked 2026-10-11) | No |
| Bevy 0.20 `AnimationGraph` | Clip, blend and add nodes; no state machine (docs.rs, part of the file) | No |
| Esoterica (read, commit c99a946, 2026-10-30) | Global transitions: one rule per target state, compiled into every state; "ignore any global transitions that we have an explicit conduit for" (`Animation_ToolsGraphNode_StateMachine.cpp`, "Compile all transitions"). Variations swap the data of one graph (`VariationHierarchy`). | The pattern to follow |
| Unreal | State Alias = a named set of source states sharing one rule; Global Alias = all states, also later ones ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/state-machines-in-unreal-engine)) | The pattern to follow |
| Unity | Override controller: same state machine, other clips ([docs](https://docs.unity.com/en-us/engine/current/manual/animation-section/animation-mecanim/animator-override-controller)) | The pattern to follow |

## What that means for us

`sf_anim_graph` already takes `"*"` as a source (`asset.rs:461`) and has the `joins` table. Missing: named groups of
states as source or target, and "an explicit transition wins". Both belong in the graph compiler, so the runtime does not
change. Proof: the short file expands to the same transitions as today's generated one.

## Hot reload

- Esoterica: a resource server compiles changed sources; the engine shuts down, unloads and reloads the entities that
  use the resource (`EntityMap.cpp:980`, `HotReload_UnloadEntities` / `HotReload_ReloadEntities`). State is not kept.
- Unity: swapping the controller rebinds the animator, which resets its values
  ([issue](https://issuetracker.unity3d.com/issues/statemachine-when-changing-animator-controller-in-play-mode-state-machine-behavior-doesnt-change)).
- Unreal: recompiling an animation blueprint during play can break bindings; restart the play session
  ([UE-221858](https://issues.unrealengine.com/issue/UE-221858)).
- Ours: watch, re-bake the changed products on a worker, swap, restart the instance. Same shape. Keeping the state by
  name across a swap would be a nicety of our own, not a standard: not planned.

## Not found or not checked

Naughty Dog, Decima, Insomniac, Frostbite and id on reload; O3DE, Havok, Godot and Unity file formats; Unreal linked
layers (page did not open). The Unity and Unreal issues are single bug reports, weaker than the source read above.
