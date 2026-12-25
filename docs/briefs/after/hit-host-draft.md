# Draft for the row `hit-host` (lane combat, 2026-12-25). Read from the code, slice 1 is written, not compiled: `hit-host-draft/`, steps in `arrows.md` "Next"
Goal: `mw_player_bevy/src/blow_sounds.rs`, `surface_fx.rs` and the general half of `hit_feel.rs` move into the engine; the sample's duel sounds and bursts from record files.

**Slice 1: a new crate `superfargoth/crates/sf_blows_bevy`**, not `sf_combat_bevy`: `sf_audio_bevy` already depends on that (feature `projectiles`), it would be a circle. Bevy shell, like `sf_shots_bevy`.
- `BlowRecords(Arc<RecordDb>)`: what the rows are read from. The game puts `LiveRecords` into it when they change, before the engine's `load_rows` (`Update`).
- `hit.rs`: `play_swings`, `play_hit_sounds`, `show_hits`, `load_rows`, `WeaponRows`, `HitSystems`, `wake_on_hits` (the game's noise, tint, flinch and skill systems sit in that set; `combat::add` calls it also without records, so it must bear being called twice).
- `wall.rs`: all of `surface_fx.rs`, generic over the ground `G`. Both halves must work alone (tests add one without the other): the switches (`HitsShow`, `BlowSounds`) are set up once by whichever comes first.
- Hook, the one thing asked of a game: the word of the weapon somebody has in hand. It needs queries, so a trait with a read-only system parameter, not a `dyn` on the world:
  `trait WeaponWords { type Param: ReadOnlySystemParam; fn held(param, who) -> Option<TagId> }`. The game's answer is `held_word` with `Dressed`, `HeldProps`, `HitFeelRecords` and `LiveRecords`.
- `combat.sound.*` are bound here (`add_tunable(..).bind_resource`) and leave the game's `read_tunables` (`combat.rs`, the `sounds` parameter). `hosts-8-draft.md` of lane `items` means to move the same three: tell them.
- Stays in the game: materials (`dress_materials`, `ARMOUR_SLOTS`, `with_npc_worn`, `with_worn_now`), `HitFeelRecords`, `held_word`.
- Tests: `tests_blow_sounds.rs`, `tests_surface_fx.rs`, `tests_hit_fx.rs`, `tests_idle.rs` `without_a_hit_no_hit_system_runs`: only paths change, no assertion.
- New crate: `CONTRIBUTING.md` "Adding a crate" (hakari), `docs/SYSTEMS.md` row Combat, wiki `audio.md` "Blows" (it still says that a struck wall is silent: wrong since the pass).

**Slice 2: the sample.** It has neither sound nor particles today.
- Kinds to register in `content.rs`: `sf_fx`, `sf_audio`, `sf.combat.hit_feel`, `.weapon_sound`, `.surface_sound`. Records `blows.ron`, `effects.ron`, sounds.
- Missing in the engine: a sound under a name from a file. `CueDef` names sounds of the `SoundBank`, which only the game's adapter fills. A record kind `sf.audio.sound` (file, volume) in `sf_audio` beside `cue_records.rs`, with a test under a made-up name.
- Sound files: made here by a small script, short WAV, nothing downloaded.
- Weapon word: a field of the creature's and the player's fight record. `HitMaterial` from one too. Walls: the level's `surface` words.
- `FxPlugin` and `SfAudioPlugin` belong into `ViewPlugin`; the headless tests count `PlaySound` and `FxRequest` in the duel: hit, guarded, missed, wall.
