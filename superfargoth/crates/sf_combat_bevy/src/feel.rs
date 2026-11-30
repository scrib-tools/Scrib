//! Hit feel, presentation half (C29, `docs/specs/combat-hit-feel.md`): each frame's
//! [`HitLanded`] is looked up in the hit feel table (`CombatData::movesets.feel`) by the
//! attacker's weight class, the tier and the struck [`HitMaterial`], and becomes one
//! [`HitFeelCue`] for the content (sound, VFX); the player's camera takes its trauma (and the
//! first-person attacker its view kick) and the player's gamepads rumble. Nothing here feeds
//! gameplay: the hit-stop already ran in the step, and [`HitFeelSettings::enabled`] off changes no
//! fight.

use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_input::gamepad::{Gamepad, GamepadRumbleIntensity, GamepadRumbleRequest};
use sf_action::TagId;
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_combat::feel::FLESH;
use sf_combat::{GuardResult, HitFeel, Tier};
use sf_coords::WorldPos;

use crate::{CombatData, HitLanded};

/// The presentation half's switch (the feel gate's on/off key; tests).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitFeelSettings {
    pub enabled: bool,
}

impl Default for HitFeelSettings {
    fn default() -> Self {
        Self { enabled: sf_combat::feel::ENABLED.default_value() }
    }
}

/// What a body sounds like when struck (presentation only, never saved; absent: `"flesh"`).
/// `guard`: the raised guard item's material, used for a guarded hit when set.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitMaterial {
    pub body: TagId,
    pub guard: Option<TagId>,
}

impl Default for HitMaterial {
    fn default() -> Self {
        Self { body: FLESH, guard: None }
    }
}

impl HitMaterial {
    /// The material a hit meets.
    pub fn of(&self, guard: GuardResult) -> TagId {
        match guard {
            GuardResult::Unguarded => self.body,
            GuardResult::Held | GuardResult::Broken => self.guard.unwrap_or(self.body),
        }
    }
}

/// One landed hit's feel, for the content's sound and VFX players.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct HitFeelCue {
    pub attacker: Entity,
    pub defender: Entity,
    pub point: WorldPos,
    pub tier: Tier,
    pub guard: GuardResult,
    /// The weight class and material the lookup used.
    pub class: TagId,
    pub material: TagId,
    pub feel: HitFeel,
}

/// `CombatSystems::Apply`: hit landings to cues, camera trauma and kick, rumble.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub(crate) fn hit_feel(
    settings: Res<HitFeelSettings>,
    data: Res<CombatData>,
    mut hits: MessageReader<HitLanded>,
    materials: Query<&HitMaterial>,
    mut cameras: Query<&mut PlayerCamera>,
    gamepads: Query<Entity, With<Gamepad>>,
    mut cues: MessageWriter<HitFeelCue>,
    mut rumble: MessageWriter<GamepadRumbleRequest>,
) {
    if !settings.enabled {
        hits.clear();
        return;
    }
    for h in hits.read() {
        let material = materials.get(h.defender).copied().unwrap_or_default().of(h.guard);
        let feel = data.movesets.feel.feel(h.feel, h.tier, material);
        cues.write(HitFeelCue {
            attacker: h.attacker,
            defender: h.defender,
            point: h.point,
            tier: h.tier,
            guard: h.guard,
            class: h.feel,
            material,
            feel,
        });
        let mut player = false;
        for mut cam in &mut cameras {
            if cam.follow == h.attacker {
                cam.add_trauma(feel.trauma_attacker);
                if cam.settings.view == ViewChoice::FirstPerson {
                    cam.add_kick(feel.kick_deg, feel.kick_s);
                }
                player = true;
            } else if cam.follow == h.defender {
                cam.add_trauma(feel.trauma_defender);
                player = true;
            }
        }
        let r = feel.rumble;
        if player && r.secs > 0.0 && (r.strong > 0.0 || r.weak > 0.0) {
            for gamepad in &gamepads {
                rumble.write(GamepadRumbleRequest::Add {
                    duration: Duration::from_secs_f32(r.secs),
                    intensity: GamepadRumbleIntensity { strong_motor: r.strong, weak_motor: r.weak },
                    gamepad,
                });
            }
        }
    }
}
