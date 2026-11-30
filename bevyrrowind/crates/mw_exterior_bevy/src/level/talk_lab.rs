//! The talk lab (`view level:talk-lab`, scene `level-talk-lab`; `docs/specs/test-levels.md` "Talk lab", DQ-39d):
//! three NPCs from real records for the quick-reply check (DJ-15). No lab keys: the reply keys are the game's
//! (`quick_replies/reply_1..4`), and the reply panel itself confirms each press (the picked row stays highlighted).
//! The one overlay line says what to do.

use bevy::prelude::*;

/// The level's name: the lab's overlay runs in it.
pub const LEVEL: &str = "talk-lab";

/// The overlay line.
pub const LINE: &str = "F11 walk  ·  go up to someone: they greet you  ·  1-4 / D-pad reply  ·  wait or walk on to ignore";

/// The overlay line's marker.
#[derive(Component)]
pub struct TalkLabText;

/// Adds the lab's overlay to a level run.
pub fn add(app: &mut App) {
    app.add_systems(Startup, spawn_overlay);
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
}
