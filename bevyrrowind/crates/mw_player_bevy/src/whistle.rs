//! The next-spell button and the whistle (superfargoth `mounts.md`). A key of its own whistles for the mount ridden last. A pad has
//! no button left, so while mounts are on (`mounts.enabled`) the next-spell button does both: a tap is the next spell, when it is
//! let go; held for `mounts.whistle_hold_s` it whistles. While they are off it is the next spell at the press.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_time::Time;
use mw_game_core::player::PlayerBody;
use sf_mount_bevy::{MountSettings, Whistle};

use crate::combat::{NextSpell, NextSpellAction};

/// Whistle for the mount (on the player's `PlayerControls` context).
#[derive(InputAction)]
#[action_output(bool)]
pub struct WhistleAction;

/// A line for the player about its mount: a key of the texts.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RideWord(pub &'static str);

pub(crate) fn add(app: &mut App) {
    app.add_message::<Whistle>().add_message::<NextSpell>().add_systems(Update, press);
}

/// What a button that is let go, or still held, asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks {
    Spell,
    Whistle,
}

/// The shared button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shared {
    /// How long it is held, s; `None`: it is up.
    held_s: Option<f32>,
    whistled: bool,
}

impl Shared {
    fn step(&mut self, down: bool, hold_s: f32, dt: f32) -> Option<Asks> {
        if !down {
            let before = std::mem::take(self);
            return (before.held_s.is_some() && !before.whistled).then_some(Asks::Spell);
        }
        let held = self.held_s.map_or(0.0, |s| s + dt);
        self.held_s = Some(held);
        let whistles = held >= hold_s && !self.whistled;
        self.whistled |= whistles;
        whistles.then_some(Asks::Whistle)
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn press(
    (time, mounts): (Res<Time>, Option<Res<MountSettings>>),
    spells: Query<&ActionEvents, With<Action<NextSpellAction>>>,
    whistles: Query<&ActionEvents, With<Action<WhistleAction>>>,
    players: Query<Entity, With<PlayerBody>>,
    mut shared: Local<Shared>,
    (mut next, mut out): (MessageWriter<NextSpell>, MessageWriter<Whistle>),
) {
    let Some(mounts) = mounts.filter(|m| m.enabled) else {
        *shared = Shared::default();
        if spells.iter().any(|e| e.contains(ActionEvents::START)) {
            next.write(NextSpell);
        }
        return;
    };
    let asks = shared.step(spells.iter().any(|e| e.contains(ActionEvents::FIRE)), mounts.whistle_hold_s, time.delta_secs());
    if asks == Some(Asks::Spell) {
        next.write(NextSpell);
    }
    if asks == Some(Asks::Whistle) || whistles.iter().any(|e| e.contains(ActionEvents::START)) {
        for rider in &players {
            out.write(Whistle { rider });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_is_the_next_spell_and_a_hold_whistles_once() {
        let mut b = Shared::default();
        let mut run = |down: bool, frames: usize| (0..frames).filter_map(|_| b.step(down, 0.35, 0.05)).collect::<Vec<_>>();
        assert!(run(false, 3).is_empty());
        assert!(run(true, 4).is_empty(), "not yet either");
        assert_eq!(run(false, 5), [Asks::Spell]);
        assert_eq!(run(true, 40), [Asks::Whistle]);
        assert!(run(false, 5).is_empty(), "a whistle is no spell");
    }
}
