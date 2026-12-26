# Visual checks: audio

Open visual checks: NPC voices, footsteps, doors (AU-*). Index and how-to: [`../visual-checks.md`](../visual-checks.md).

## Sound: NPC voices, boots, swinging doors (superfargoth `audio.md`; ROADMAP 2.6, session voices)

Dev builds only (`cargo dev ...`): the glue is behind the `dev` feature until these pass. Agents cannot hear; the
synthetic and app tests cover selection, timing and routing (`mw_audio` voice tests, `audio::tests`). Run
`RUST_LOG=bevyrrowind::audio=debug` to see each line's subtitle (`audio: <npc> says Hello: ...`).

### AU-3: NPC greetings, idle chatter, lip-sync level (`cargo dev view "Seyda Neen, Census and Excise Office"`)
- Fly the camera up to a standing NPC: within ~2-3 m (AI Hello x 6 units) they say a Hello line matching their
  race and sex, from their position, once; stay close: no repeat; back off past ~7 m and return: greets again.
- Stand among NPCs a few minutes: now and then an idle line (about one per NPC every ~3 minutes on average).
- Music dips (~8 dB) under speech and comes back over ~1 s. Never two lines at once from one NPC.
- Known gaps: no line-of-sight test (voices reach through walls), quest/local filters see stage 0 and no locals.
- Owner 2026-10-30 (Census office): most NPCs neither greet nor turn toward the player; only some say a Hello line.
  Wanted: NPCs face the player when greeting. Status: rejected (greetings mostly missing).
- Owner 2026-10-30, later (`scene door-balmora-guild`): NPCs do say their Hello lines, but only when you are very close
  (the trigger range feels too short; the first run missed it for that reason). They don't stop or turn toward the
  player (wanted). Status: partial (range too short, no stop/turn).


### AU-12: Mouths move with the voice (PA-1; `scene level-talk-lab`, with `--sound`)
- Awaiting owner (built 2026-12-26). Kind: test scene. Off at the start; panel (Insert) rows "Mouths move with the voice" and "How wide they open".
- Do: switch it on, walk (F11) up to the guard, the trader and the scout until each greets you; then off and once more.
- Yes/no: moves while the voice is heard and closes after? fits, or flaps and gapes? on in the game?
- Reachable: `mouths_tests` (switch and slider reach the face), `voices` tests (a greeting puts its loudness on the speaker). Spec: `voice-mouths.md`.

### AU-5: Swinging-door sounds (`cargo dev view "Seyda Neen, Census and Excise Office"`, any inner door)
- Activate a non-load door: its open sound at the door; again: its close sound. The door itself does not move
  yet (the swing is a doors.rs follow-up), so the open/close order is the only state.
- Owner 2026-10-30: inner doors show the use prompt but don't open (no swing) and play no sound. Status: rejected; superseded by IN-33 (2026-11-26, `interaction.md`): inner doors swing and play their sounds from the door shell's `DoorChanged`, the scaffold is deleted, the owner judges the sound there. Owner 2026-11-26, IN-33 q2: yes ("the sound of door worked"): confirmed through IN-33.

### AU-6: Third-person listener sits in the character's head, not the camera (owner report)
- Kind: game location. Any scene in third person with sounds around (`scene door-balmora-guild`).
- Seen 2026-10-30: sounds pan and fade as if heard from the character's head; owner wants them heard from the camera.
- Note: shipped third-person games often put the listener at the camera and take distance attenuation from the
  character (a hybrid); research and pick in `audio` spec before changing.
- Status: known bug (owner pass 2026-10-30).

### AU-11: Locks and chests are heard (`scene level-break-in`, with `--sound`)
- Kind: test level. F11 drops you under the camera. The chest in the back room is locked: use it, then pick it, then open it. Panel (Insert), section
  "Locks": "Locks and chests are heard" on / off.
- Asks: does the locked chest rattle; do a failed and a successful try sound different; does the chest open with a sound, from where it stands?
- Log: `audio: locked on com_chest_01`, `audio: lock.opened on ...`, `audio: opened on ...`; `sf.audio.event names sounds that are not there` if one is missing.
- Reach: `break_in_tests` (lock, pick, switch, panel), `mw_audio_bevy` `events_tests` (what plays when, where). Not checked: the sounds.
- Status: awaiting owner.

### AU-10: Feet sound by the ground (`scene level-step-sounds`, with `--sound`)
- Kind: test level. Soft ground with strips to walk on: wood on the left, stone and metal on the right; at their end blocks of 0.5, 1.5 and 3 m to
  jump from. Panel (Insert): on / off, how loud, how far. In the game: console `audio.step.enabled true`, then walk into water and swim.
- Asks: do ground, wood, stone and metal each sound right; is sneaking silent; is a run louder than a walk, a high jump harder than a low one; does anything sound twice?
- Log: `audio: cue step_soft_walk_bare_left -> ...`, `audio: cue step_wood_extra -> ...`, `audio: cue land_soft -> ...`; `sf.audio.step names sounds that are not there` if one is missing.
- Reach: `step_sounds_tests` (scene, switch, panel, grounds), `mw_audio_bevy` `step_tests` (what plays when). Not checked: the sounds.
- Status: awaiting owner.

### AU-9: Things sound when they hit something (`scene level-impact-sounds`, with `--sound`)
- Kind: test level. In front of you a table with a tankard, a book, a hammer and a bottle; right of it a wooden and a metal box; a wall
  behind. Look at a thing, choose Carry, throw it at the wall with the attack button or put it down with guard. Walk into the boxes. Open
  the bag, drop the claymore, the cuirass and the robe, close it. Panel (Insert): on / off, how soft is silent, how loud, how often.
- Asks: does a thing sound when it hits the wall and the floor, and does the sound fit it; is a soft landing quieter than a hard throw,
  and does nothing rattle once it lies still; an item dropped from the bag clicks at once and sounds again when it lands after the bag
  closes: does that bother you?
- Log: `audio: cue item book down -> ...` and one of its own for each kind; `names sounds that are not there` if a sound is missing.
- Reach: the boxes' surfaces, a knocked box's sound off and on, the switch and the panel are tested headless (`impact_sounds_tests`), an
  item's surface in `mw_walkers_bevy` `item_surfaces`. Not checked: the items in the scene itself (they need the install and a bake), the
  throw from the player's hands, and how any of it sounds. `V` throws only in the free camera (F11), a ball or what it carries.
- Status: awaiting owner.

### AU-8: A script's voice lines and music are heard (`scene level-fight-music`, with `--sound`)
- Kind: test level. Panel (Insert), section Script: buttons let the guard speak, you speak, a track play; the switch.
- Asks: does the guard's voice come from the guard, and yours from no direction; does a second press start the line again; does
  the track play on through a fight, and does other music come back after it?
- Log: `audio: a script says sound/vo/...`, `audio: music music/special/mw_triumph.mp3`; `no file ...` if a file is not there.
- Reach: the rules, the switch and the buttons' lines are tested headless (`mw_audio_bevy` `script_sound_tests`,
  `fight_music_tests`). Not checked: that the install has the three files the buttons name, and the scene itself was not run.
- Status: awaiting owner.

### AU-7: Battle music starts and ends with a fight (`scene level-fight-music`, with `--sound`)
- Kind: test level. Start 6 m from a guard; F draws the sword, strike the guard until it fights back, kill it; again, and
  let it kill you. Panel (Insert): on / off, how long it plays on, crossfade. Needs Morrowind's `Music` folder.
- Asks: does battle music start soon after the guard fights; does calm music come back a few seconds after its death without
  a hard cut; does the death music play once?
- Log: `audio: music music/battle/...`, then `music/explore/...`, `music/special/mw_death.mp3` at the player's death.
- Reach: the music rules, scene, switch and panel are tested headless (`mw_audio_bevy` `music_tests`, `fight_music_tests`);
  that this guard fights back when struck was not run.
- Status: awaiting owner.
