//! The talk lab (`view level:talk-lab`, scene `level-talk-lab`; `docs/specs/test-levels.md` "Talk lab"):
//! five NPCs from real records.
//!
//! - Quick replies (DJ-15, DQ-39d): the reply keys are the game's (`quick_replies/reply_1..4`), and the reply
//!   panel itself confirms each press (the picked row stays highlighted).
//! - Checks and gated options (DJ-11, DQ-42b): Arrille, the trader, offers the showcase set under his greeting
//!   and "latest rumors" (`data/dialogue/checks.ron`). Two lab keys: `=` raises the tested skills
//!   (Speechcraft, Mercantile) by 5, `-` forgets every check try so a failed option reopens; each press shows a
//!   confirmation line under the overlay for a few seconds.
//! - Overheard exchange (DJ-16, DQ-45c): Fargoth and Hrisskar stand side by side; `0` makes them start their
//!   next chat (`data/dialogue/chat.ron`, two chains in turn), confirmed under the overlay; their lines show as
//!   toasts only while the player is in earshot.
//! - Voice barks (DJ-7, DQ-25b): NPCs greet with their Hello voice; `7` makes the NPC nearest the
//!   player react to a theft (`bark.thief`), `8` start a fight (`bark.attack`), through the real bark
//!   queue (`mw_rpg_bevy::dialogue::lab_voices`: stand-ins for crime's witnesses and the AI's combat
//!   start, not built yet), confirmed under the overlay.

use bevy::prelude::*;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::dialogue::checks::{LAB_RAISE, LabCommand};

/// The level's name: the lab's overlay runs in it.
pub const LEVEL: &str = "talk-lab";

/// The overlay line.
pub const LINE: &str =
    "F11 walk  ·  go up to someone: they greet you  ·  1-4 / D-pad reply  ·  talk to the trader for options  ·  = skills +5  ·  - forget checks  ·  0 the pair chats  ·  7 theft seen  ·  8 fight starts";

/// How long a key's confirmation stays on screen.
// tunables: const (fixture of a test scene's overlay, not a game value)
const CONFIRM_S: f32 = 3.0;

/// The overlay line's marker.
#[derive(Component)]
pub struct TalkLabText;

/// The confirmation line's marker and its time left.
#[derive(Component, Default)]
pub struct TalkLabConfirm(f32);

/// The lab keys: `=` raises the tested skills, `-` forgets the checks, `0` starts the pair's chat,
/// `7` / `8` the nearest NPC's Thief / Attack voice.
pub const KEYS: [(KeyCode, LabCommand); 5] = [
    (KeyCode::Equal, LabCommand::RaiseSkills),
    (KeyCode::Minus, LabCommand::ResetChecks),
    (KeyCode::Digit0, LabCommand::Chat),
    (KeyCode::Digit7, LabCommand::Thief),
    (KeyCode::Digit8, LabCommand::Attack),
];

/// Adds the lab's overlay and keys to a level run.
pub fn add(app: &mut App) {
    // Registered by the dialogue host too (a no-op then); here so a run without records still starts.
    app.add_message::<LabCommand>().add_systems(Startup, spawn_overlay).add_systems(Update, (press_keys, fade_confirm).chain());
}

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        TalkLabText,
        Text::new(LINE),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, top: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
    commands.spawn((
        TalkLabConfirm::default(),
        Text::new(""),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.6, 1.0, 0.6)),
        Node { position_type: PositionType::Absolute, top: Val::Px(38.0), left: Val::Px(12.0), ..Node::default() },
    ));
}

/// What a key's confirmation says; `skills`: what the raise key lifts (`Rpg::lab_skills`).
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

#[allow(clippy::needless_pass_by_value)]
fn press_keys(
    input: Res<ButtonInput<KeyCode>>,
    rpg: Option<Res<Rpg>>,
    mut out: MessageWriter<LabCommand>,
    mut confirm: Query<(&mut Text, &mut TalkLabConfirm)>,
) {
    for (key, cmd) in KEYS {
        if input.just_pressed(key) {
            out.write(cmd);
            for (mut text, mut left) in &mut confirm {
                text.0 = confirmation(cmd, rpg.as_deref().map_or(&[][..], Rpg::lab_skills));
                left.0 = CONFIRM_S;
            }
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn fade_confirm(time: Res<Time>, mut confirm: Query<(&mut Text, &mut TalkLabConfirm)>) {
    for (mut text, mut left) in &mut confirm {
        if left.0 > 0.0 {
            left.0 -= time.delta_secs();
            if left.0 <= 0.0 {
                text.0.clear();
            }
        }
    }
}
