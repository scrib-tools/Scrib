//! The water lab (`view level:water-lab`, scene `level-water`; `docs/specs/test-levels.md` "Water lab", WL-2): one
//! still pool (the level's `water`, WL-1) for the swim checks: Water Walking (WW-3) and wading (WD-2).
//!
//! Key N (bound only in labs; free in play) toggles Water Walking on the player: on lands the game's `WaterWalking`
//! as an [`SourceClass::Innate`] source [`SOURCE`] on the player's sheet (a class that lives with its source, so no
//! duration); off ends that source ([`EffectOp::EndBySource`]). The one overlay line says what the sheet holds
//! (`N: Water Walking ON|OFF`), so each press shows its confirmation.

use bevy::prelude::*;
use mw_environment_bevy::swim::WaterWalkEffect;
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::{EffectEntry, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, Effects};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::StatOwner;

/// The level's name: the lab's key and overlay run in it.
pub const LEVEL: &str = "water-lab";

/// The source record the lab's Water Walking lands under (and ends by).
pub const SOURCE: &str = "water_lab";

/// The overlay line.
#[derive(Component)]
pub struct WaterLabText;

/// Adds the lab's key and overlay to a level run.
pub fn add(app: &mut App) {
    app.init_resource::<WaterWalkEffect>().add_systems(Startup, spawn_overlay).add_systems(Update, (toggle, overlay).chain());
}

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        WaterLabText,
        Text::new(line(false)),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// The overlay's text for a state.
pub fn line(on: bool) -> String {
    format!("N: Water Walking {}", if on { "ON" } else { "OFF" })
}

/// The player's sheet carries the lab's source.
fn lab_running(effects: &Query<&Effects>) -> bool {
    let player = StatOwner::Player(HOST_KEY);
    let source = RecordId::new(SOURCE);
    effects.iter().filter(|e| e.owner == player).any(|e| e.active.sources().iter().any(|s| s.source.record == source))
}

fn toggle(input: Res<ButtonInput<KeyCode>>, walk: Res<WaterWalkEffect>, effects: Query<&Effects>, mut commands: MessageWriter<EffectCommand>) {
    if !input.just_pressed(KeyCode::KeyN) {
        return;
    }
    let owner = StatOwner::Player(HOST_KEY);
    let op = if lab_running(&effects) {
        EffectOp::EndBySource { record: RecordId::new(SOURCE) }
    } else {
        let entry = EffectEntry { effect: walk.0.clone(), arg: None, range: Range::OnSelf, area: 0.0, duration: 0.0, magnitude: (0.0, 0.0) };
        EffectOp::Inflict {
            source: SourceRef { record: RecordId::new(SOURCE), item: None },
            class: SourceClass::Innate,
            caster: Some(owner),
            entries: std::iter::once(entry).collect(),
            flags: InstanceFlags::default(),
            rolls: RollSeed(0),
        }
    };
    commands.write(EffectCommand::new(owner, vec![op]));
}

fn overlay(effects: Query<&Effects>, mut text: Query<&mut Text, With<WaterLabText>>) {
    let s = line(lab_running(&effects));
    for mut t in &mut text {
        if t.0 != s {
            t.0.clone_from(&s);
        }
    }
}

#[cfg(test)]
mod tests;
