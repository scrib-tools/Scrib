//! The talk lab (`view level:talk-lab`, scene `level-talk-lab`; `docs/specs/test-levels.md` "Talk lab"):
//! five NPCs from real records. Its controls are the scene kit's (`levels/talk-lab.kit.ron`, test-scene-kit.md
//! TK-9): Insert opens the panel, Alt+5..9 press its buttons with the panel closed, and the kit's toast
//! confirms each press. This module registers the buttons' actions.
//!
//! - Quick replies (DJ-15, DQ-39d): the reply keys are the game's (`quick_replies/reply_1..4`, keys 1-4), and
//!   the reply panel itself confirms each press (the picked row stays highlighted). The kit's quick keys skip
//!   Alt+1..4 so a lab press never picks a reply.
//! - Checks and gated options (DJ-11, DQ-42b): Arrille, the trader, offers the showcase set under his greeting
//!   and "latest rumors" (`data/dialogue/checks.ron`). Two buttons: "Skills +5" raises the tested skills
//!   (Speechcraft, Mercantile), "Forget checks" forgets every check try so a failed option reopens.
//! - Overheard exchange (DJ-16, DQ-45c): Fargoth and Hrisskar stand side by side; "The pair chats" makes them
//!   start their next chat (`data/dialogue/chat.ron`, two chains in turn); their lines show as toasts only
//!   while the player is in earshot.
//! - Voice barks (DJ-7, DQ-25b): NPCs greet with their Hello voice; "Theft seen" makes the NPC nearest the
//!   player react to a theft (`bark.thief`), "Fight starts" start a fight (`bark.attack`), through the real
//!   bark queue (`mw_rpg_bevy::dialogue::lab_voices`: stand-ins for crime's witnesses and the AI's combat
//!   start, not built yet).
//! - How much a person likes the player (DJ-19): on, as in the game (`ui.dialogue.standing`); the
//!   panel's switch shows and hides it under the name in the open window.
//! - The light on the person talked to (DJ-20): `light.face.enabled`, on in the scene `level-talk-night`, this level at midnight.

use bevy::prelude::*;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::dialogue::checks::{LAB_RAISE, LabCommand};
use sf_scenekit_bevy::KitAppExt;

/// The level's name: the lab's actions run in it.
pub const LEVEL: &str = "talk-lab";

/// The kit's action ids and the lab command each sends.
pub const ACTIONS: [(&str, LabCommand); 5] = [
    ("raise_skills", LabCommand::RaiseSkills),
    ("reset_checks", LabCommand::ResetChecks),
    ("chat", LabCommand::Chat),
    ("thief", LabCommand::Thief),
    ("attack", LabCommand::Attack),
];

/// Adds the lab's actions to a level run.
pub fn add(app: &mut App) {
    // Registered by the dialogue host too (a no-op then); here so a run without records still starts.
    app.add_message::<LabCommand>();
    for (id, cmd) in ACTIONS {
        app.kit_action(id, move |world, _| {
            world.write_message(cmd);
            confirmation(cmd, world.get_resource::<Rpg>().map_or(&[][..], Rpg::lab_skills))
        });
    }
}

/// What a press's confirmation says; `skills`: what the raise lifts (`Rpg::lab_skills`).
pub fn confirmation(cmd: LabCommand, skills: &[String]) -> String {
    match cmd {
        LabCommand::RaiseSkills => {
            format!("{} +{LAB_RAISE}", skills.iter().map(|s| capitalised(s)).collect::<Vec<_>>().join(", "))
        }
        LabCommand::ResetChecks => "Checks forgotten: failed options can be tried again".to_owned(),
        LabCommand::Chat => "Fargoth and Hrisskar start talking".to_owned(),
        LabCommand::Thief => "Theft seen by the nearest NPC".to_owned(),
        LabCommand::Attack => "The nearest NPC starts a fight".to_owned(),
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};

    /// TK-9: the talk lab's kit loads, every button is a registered action, each press sends its lab command
    /// and answers its confirmation; the quick keys are Alt+5..9 (Alt+1..4 would also pick a reply); the panel
    /// opens in a headless run; the old bare keys (=, -, 0, 7, 8) no longer send anything.
    #[test]
    fn the_talk_lab_kit_sends_each_lab_command_and_confirms_it() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
        let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the talk lab has a kit");
        app.insert_resource(ActiveKit { scene: "level-talk-lab".into(), kit });
        app.add_plugins(ScenekitPlugin);
        add(&mut app);
        app.update();
        let kit = app.world().resource::<ActiveKit>().kit.clone();
        let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
        let standing = mw_rpg_bevy::dialogue::RPG_UI_TUNABLES.iter().map(|d| d.name()).find(|n| *n == "ui.dialogue.standing");
        let light: Vec<&str> = sf_sky_bevy::sf_sky::face_light::TUNABLES.iter().map(|d| d.name()).collect();
        let camera = sf_camera_bevy::TALK_TUNABLES.iter().map(|d| d.name()).find(|n| *n == "camera.talk.on");
        let mouth: Vec<&str> = sf_audio_bevy::sf_audio::TUNABLES.iter().map(|d| d.name()).filter(|n| n.starts_with("audio.mouth.")).collect();
        kit.check_bindings(|t| Some(t) == standing || Some(t) == camera || light.contains(&t) || mouth.contains(&t), |a| actions.has(a)).expect("every row is an action, or a tunable");
        assert_eq!(kit.tunables().collect::<Vec<_>>(), ["ui.dialogue.standing", "audio.mouth.enabled", "audio.mouth.gain", "camera.talk.on", "light.face.enabled", "light.face.level"]);
        let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
        assert_eq!(keys, [5, 6, 7, 8, 9]);
        let sent = |app: &mut App| app.world_mut().resource_mut::<Messages<LabCommand>>().drain().collect::<Vec<_>>();
        for key in [KeyCode::Equal, KeyCode::Minus, KeyCode::Digit0, KeyCode::Digit7, KeyCode::Digit8] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        }
        assert!(sent(&mut app).is_empty(), "the bare lab keys are gone");
        for (id, cmd) in ACTIONS {
            assert_eq!(press(app.world_mut(), id, None), Ok(confirmation(cmd, &[])));
            assert_eq!(sent(&mut app), [cmd]);
        }
        sf_scenekit_bevy::set_open(app.world_mut(), true);
        app.update();
        assert_eq!(app.world_mut().query::<&sf_scenekit_bevy::KitRowNode>().iter(app.world()).count(), 11, "the panel opens on the lab's five buttons and the six settings");
    }
}
