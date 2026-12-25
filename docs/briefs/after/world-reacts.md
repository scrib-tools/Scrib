**For the owner:** nothing to look at yet: the game now tells the world what a bolt brings, but there is no file yet that says what burns or freezes, and no scene. It comes with scene `level-world-reacts`.

# world-reacts (lane items, branch `claude/after-world-reacts`)

**State (2026-12-25):** steps 1 to 3 (engine) and 4A (wiring in the game) done; 4B (records), step 5 (scene) and the reach test not started. CI never ran. Spec: `superfargoth/docs/specs/magic.md` "The world reacts"; wiki: `docs/wiki/engine/rpg-and-scripting.md`.

## Built
- `sf_effects::world` (records `sf.effects.state`, `sf.effects.reaction`; the fields are documented there), `sf_reactions_bevy` (`SfReactionsPlugin<G>`, `ReactionSystems`; `Reacts`, `Stimulus`, `StartOver`, `Rain`, `WorldRulesRes`, `Awake`), `MoverParams::grip`.
- **Slowing:** a state's `pace` (`MoverParams::pace`), not a pulse of a short slow as designed: no stat of the game slows anybody (`speed` is read by nothing that moves).
- `sf_level::Object::tags`; `mw_exterior_bevy/src/reacts.rs`: `of` (called by `mark` in `level.rs`), `rain` (what `accumulates: Wet`).
- `mw_rpg_bevy/src/cast/world.rs`: adds the plugin, `strike` (from `bolts::land`), `bodies` (everyone alive with stats: tag `body.living`); `effects.rs` `read_words` reads the rules. `CATALOG` line.
- A puddle is `state.wet.standing`, a burning body `state.burning.body`: states of their own, so wet bodies do not put out neighbours and burning ones do not light them.

**Tested:** `mw_rpg_bevy` (made-up state: a fire bolt sets it on the body struck, its pulse hurts that body's own sheet, it slows; off: nothing), `reacts.rs` `of`, the engine's own tests.
**Not tested:** `rain` against real weather, a level's object struck by a real bolt, dummies.

## Next: 4B, the files
1. `base/records/world_reacts.ron`. States: burning (gives off `element.fire` after a few seconds, leaves burnt), burning_body (pulse), burnt, wet, puddle (gives off `element.water`), frozen (`grip`, `patch_m`, leaves wet), chilled (`pace`).
   Reactions: magic.md; first set in `git show f6c4280ca:docs/briefs/after/world-reacts.md`. Water and frost effects with tags `element.water`, `element.frost`; `lab_burn` has `element.fire`.
   Spells of words like `ember_dart` in `magic_words.ron` (`["bolt", ...]`; pulse spells `["self", ...]`). Texts in `bevyrrowind.ftl`; ice and steam in `base/records/fx/` (streams only, `Rate`: a state shows a `StandingFx`).
   `words_db` in `effects.rs` reads only `magic_words.ron`: hand the new file in as `more`.
2. Each state needs its own tag; `takes` a tag no state has, or a pulse without its spell: left out, with a warning `magic: ...`.

## Then: step 5, the scene
`base/levels/world-reacts.ron` + `.kit.ron`, `level-world-reacts` in `scenes.ron`, modelled on `spell-words`: six wooden crates in a row (gap under the reach of burning), a stone block, a puddle (`tags: ["place.ground", "state.wet.standing"]`), spawns `dummy-1`, `dummy-2`, open sky.
Flags: `magic.words.enabled`, `magic.bolt.enabled`, `magic.world.enabled`, `fx.enabled`, `fx.spells.enabled`.
Panel: the switch, `Choice(action: "weather", options: ["Clear", "Rain"])` (there already: `level/weather_pick.rs`), `fill_pools`, and a new kit action that writes `StartOver`.
The reach test over the real files (model `level/spell_words_tests.rs`; its `game_with` lacks `reacts::add` and a weather, so set `Rain` there), the visual-check entry, the row in `content-as-data.md`.

## Lines for the shared lists (not written there)
- CHANGELOG: World reacts: lasting states and reactions as records, slippery ground, slowed bodies, wired to target spells, level objects and rain; off, no records yet.
- ROADMAP: world-reacts `[~]`.

## After this slice
States in saves; the game's old fire and frost effects tagged by data; real objects tagged by their material; touch spells, torches and lightning as stimuli; people who react to fire.
