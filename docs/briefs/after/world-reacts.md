**For the owner:** nothing to look at yet: the engine half is built and tested, but no spell, scene or switch in the game uses it. It comes with scene `level-world-reacts`.

# world-reacts (lane items, branch `claude/after-world-reacts`)

**State (2026-12-25):** steps 1 to 3 done, steps 4 and 5 not started. CI never ran. Spec: `superfargoth/docs/specs/magic.md` "The world reacts".

## Built
- `sf_effects::world`: records `sf.effects.state`, `sf.effects.reaction`; `WorldRules::{build, carrier, meet, tick, grip}`; `pulse_op`.
- `MoverParams::grip` (`sf_controller`), `footing()`.
- `superfargoth/crates/sf_reactions_bevy`: `SfReactionsPlugin<G>`, set `ReactionSystems`; `Reacts`, `Stimulus`, `StartOver`, `Rain`, `WorldRulesRes`, `Awake`. Tests: 6 headless ones.

**Changed from the design:** a puddle is a state of its own (`state.wet.standing`, a kind of `state.wet`), or every wet body would put out its neighbours.
A burning body is likewise its own state (`state.burning.body`), with the pulse and without giving off fire. Grip leaves the turning of the body alone.
A strike makes a patch only if it reaches no thing and no other patch. New fields: `fx_m`, `fx_up` (width and place of the effect), message `StartOver`.
A resting puddle gives off water, so it is ticked; nothing else at rest is.

## Next: step 4, the game
1. `mw_rpg_bevy/src/effects.rs` `read_words`: before `if same`, `WorldRules::build(&db, |id| all has it)`, warn its issues, set `WorldRulesRes` if it differs (the rules can change when the words do not).
2. Add `SfReactionsPlugin::<Physics>` where `SfProjectilePlugin::<Physics>` is added; `ReactionSystems` after `bolts::land`.
   `CATALOG` line `("sf_reactions_bevy", sf_reactions_bevy::TUNABLES)` in `mw_devtools_bevy/src/perf/tunables.rs`, with the dependency; then `cargo hakari`.
3. `cast/bolts.rs` `land`: a `Stimulus` for `End::Character` and a hit on the world, not one that ran out: tags of the entries' effects (`EffectTableRes`), `at: end.ended.at`, radius `burst_radius`.
4. Bodies: `Reacts` with tag `body.living`, `owner: owner_of(..)`, radius and height of the mover, on every `ActionBody` and `Mover` with an owner. Not the dead.
5. `sf_level::Object::tags` (default none; `Level::problems` if wanted); `mark` in `mw_exterior_bevy/src/level.rs` inserts `Reacts`: radius from `Shape::footprint`, height at least 0.25 for ground.
   A dynamic prop's entity is at its middle: `foot` = down half its height (a turned prop is not handled: `foot` is added unturned).
6. Rain: `Rain` from `sf_weather_bevy::CurrentWeather`, only what falls as water.
7. `base/records/world_reacts.ron`. States: burning (gives off `element.fire` after a few seconds, leaves burnt), burning_body (pulse), burnt, wet, puddle, frozen (`grip`, `patch_m`, leaves wet), chilled (pulse: a short slow).
   Reactions as in the spec's records; spells of words fire, water, frost bolt; pulse spells `["self", ...]`; texts in `bevyrrowind.ftl`; an effect for ice and steam in `base/records/fx/`.
   To check: does a pulse with the same source refresh or stack the slow (`stack: Refresh`)?

## Then: step 5, the scene
`base/levels/world-reacts.ron` + `.kit.ron`, `level-world-reacts` in `scenes.ron` (switches `magic.words.enabled`, `magic.bolt.enabled`, `magic.world.enabled`, the fx ones), modelled on `spell-words`: six wooden crates in a row,
a stone block, a puddle, two dummies, open sky; panel: switch, rain, everything as at the start (`StartOver`), fill pools. The reach test over the real files (model: `level/spell_words_tests.rs`), the visual-check entry, the row in `content-as-data.md`.

## Lines for the shared lists (not written there)
- CHANGELOG: World reacts, engine half: lasting states and reactions as records, slippery ground; no game uses it yet.
- ROADMAP: world-reacts `[~]`.

## After this slice
States in saves; the game's old fire and frost effects tagged by data; real objects tagged by their material; touch spells, torches and lightning as stimuli; people who react to fire.
