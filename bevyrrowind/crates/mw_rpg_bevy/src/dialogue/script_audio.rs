//! Script sound functions to audio (DQ-14; `OpenMW` `apps/openmw/mwscript/soundextensions.cpp`
//! at 4e718b50). Result, global and local scripts' `PlaySound`, `Say` and `StreamMusic` leave
//! the RPG host as messages, never state:
//!
//! - **`PlaySound "id"`** (`OpPlaySound`: 2D, no environment) -> `sf_audio_bevy::PlaySound` of the
//!   sound record's cue (`mw_audio` makes every SOUN record a cue of the same id) at the listener.
//! - **`[ref->]Say "file" "text"`** (`OpSay`) -> [`ScriptSay`]: the speaker (`None`: the player),
//!   the voice path under `sound/` and the subtitle, which also shows as a toast (`OpSay` shows
//!   it as a message box when subtitles are on). The voice plays only where an audio consumer
//!   reads [`ScriptSay`] (none yet: `docs/bugs.md`).
//! - **`StreamMusic "file"`** (`OpStreamMusic`) -> [`ScriptMusic`]: the track under `music/`
//!   (`sf_audio`'s music player has no "play this track" request yet: `docs/bugs.md`).

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_rpg::{ResultEffect, Target};
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_rpg::ActorKey;
use sf_ui_bevy::Toasts;

/// `Say`: `speaker` speaks the voice file `path` (a normalized VFS path under `sound/`) with
/// `subtitle`. `speaker`: the actor's key (its placement id), `None` for the player.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ScriptSay {
    pub speaker: Option<ActorKey>,
    pub path: String,
    pub subtitle: String,
}

/// `StreamMusic`: play the track `path` (a normalized VFS path under `music/`) now.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ScriptMusic {
    pub path: String,
}

/// The writers [`ScriptAudio::send`] needs.
#[derive(SystemParam)]
pub(crate) struct ScriptAudio<'w> {
    sounds: MessageWriter<'w, PlaySound>,
    says: MessageWriter<'w, ScriptSay>,
    music: MessageWriter<'w, ScriptMusic>,
}

impl ScriptAudio<'_> {
    /// Sends a sound effect as its message (a `Say`'s subtitle also to `toasts`); hands any
    /// other effect back. A `Say`'s target is already resolved by `Rpg::apply` (`Ref` or `Player`).
    pub(crate) fn send(&mut self, effect: ResultEffect, toasts: &mut Toasts) -> Option<ResultEffect> {
        match effect {
            ResultEffect::PlaySound(cue) => {
                self.sounds.write(PlaySound { cue, at: SoundAt::Listener });
            }
            ResultEffect::Say { target, path, subtitle } => {
                let speaker = match target {
                    Target::Ref(key) => Some(ActorKey(key)),
                    _ => None,
                };
                if !subtitle.is_empty() {
                    toasts.push(subtitle.clone());
                }
                self.says.write(ScriptSay { speaker, path, subtitle });
            }
            ResultEffect::StreamMusic { path } => {
                self.music.write(ScriptMusic { path });
            }
            other => return Some(other),
        }
        None
    }
}

/// A `Say` with its speaker resolved through `key` (`Ref(key)`, or `Player`), any other effect
/// unchanged; `None` (logged) when the speaker is no actor the game knows.
pub(super) fn resolve_say(effect: ResultEffect, key: impl FnOnce(&Target) -> Option<ActorKey>) -> Option<ResultEffect> {
    let ResultEffect::Say { target, path, subtitle } = effect else { return Some(effect) };
    let target = if target == Target::Player { Some(Target::Player) } else { key(&target).map(|k| Target::Ref(k.0)) };
    if target.is_none() {
        bevy_log::debug!("result scripts: Say {path}: no such speaker");
    }
    target.map(|target| ResultEffect::Say { target, path, subtitle })
}

/// Registers the messages (`PlaySound` too, so the RPG host runs without the audio plugin).
pub(crate) fn add(app: &mut App) {
    app.add_message::<PlaySound>().add_message::<ScriptSay>().add_message::<ScriptMusic>();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy_app::{App, Update};
    use bevy_ecs::prelude::*;
    use mw_rpg::NoSheets;
    use sf_audio_bevy::{PlaySound, SoundAt};
    use sf_records::{RecordDb, RecordId};
    use sf_rpg::ActorKey;
    use sf_ui_bevy::{MessageBoxes, Toasts};

    use super::{ScriptMusic, ScriptSay};
    use crate::dialogue::{Rpg, id};

    const NPC: ActorKey = ActorKey(5);

    #[derive(Resource, Default)]
    struct Heard {
        sounds: Vec<PlaySound>,
        says: Vec<ScriptSay>,
        music: Vec<ScriptMusic>,
    }

    fn hear(
        mut sounds: MessageReader<PlaySound>,
        mut says: MessageReader<ScriptSay>,
        mut music: MessageReader<ScriptMusic>,
        mut heard: ResMut<Heard>,
    ) {
        heard.sounds.extend(sounds.read().cloned());
        heard.says.extend(says.read().cloned());
        heard.music.extend(music.read().cloned());
    }

    fn rpg() -> Rpg {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let npc = tes3::esp::Npc { id: "dq_npc".into(), name: "Dee".into(), ..Default::default() };
        db.define(src, id("dq_npc"), npc).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(NPC, &id("dq_npc"), "Balmora"));
        rpg
    }

    /// DQ-14: a result run with the NPC as speaker; `show_events` turns its sound effects into
    /// messages with exact fields (the bare `Say` names the NPC, `player->Say` the player, an
    /// unknown `ref->Say` nobody) and shows non-empty subtitles as toasts.
    #[test]
    fn script_sounds_reach_audio_as_messages() {
        let mut rpg = rpg();
        let text = concat!(
            r#"Say "Vo\Misc\Hello.mp3" "Well met.""#,
            "\n",
            r#"PlaySound "Item Gold Up""#,
            "\n",
            r#"player->Say "vo\p.wav" """#,
            "\n",
            r#""nobody"->Say "vo\n.wav" "Lost""#,
            "\n",
            r#"StreamMusic "Special\MW_Triumph.mp3""#,
        );
        rpg.run_console(text, Some(NPC), &NoSheets).unwrap();
        let mut app = App::new();
        super::add(&mut app);
        app.init_resource::<Toasts>()
            .init_resource::<MessageBoxes>()
            .init_resource::<Heard>()
            .insert_resource(rpg)
            .add_systems(Update, (crate::dialogue::show_events, hear).chain());
        app.update();
        let heard = app.world().resource::<Heard>();
        assert_eq!(heard.sounds, [PlaySound { cue: RecordId::new("item gold up"), at: SoundAt::Listener }]);
        assert_eq!(
            heard.says,
            [
                ScriptSay { speaker: Some(NPC), path: "sound/vo/misc/hello.mp3".into(), subtitle: "Well met.".into() },
                ScriptSay { speaker: None, path: "sound/vo/p.wav".into(), subtitle: String::new() },
            ]
        );
        assert_eq!(heard.music, [ScriptMusic { path: "music/special/mw_triumph.mp3".into() }]);
        let toasts: Vec<&str> = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.as_str()).collect();
        assert_eq!(toasts, ["Well met."]);
    }
}
