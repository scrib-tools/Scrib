//! Hit feel, presentation half (C29, `docs/specs/combat-hit-feel.md`): each frame's
//! [`HitLanded`] is looked up in the hit feel table (`CombatData::movesets.feel`) by the
//! attacker's weight class, the tier and the struck [`HitMaterial`], and becomes one
//! [`HitFeelCue`] for the content (sound, VFX); the player's camera takes its trauma (and the
//! first-person attacker its view kick) and the player's gamepads rumble. Nothing here feeds
//! gameplay: the hit-stop already ran in the step, and [`HitFeelSettings::enabled`] off changes no
//! fight.

use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input::gamepad::{Gamepad, GamepadRumbleIntensity, GamepadRumbleRequest};
use sf_action::{CharacterId, TagId};
use sf_action::EventKind;
use sf_action_bevy::{ActionCharacter, ActionTick};
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_combat::feel::FLESH;
use sf_combat::{GuardResult, HitFeel, Tier};
use sf_coords::WorldPos;

use crate::{CombatData, Combatant, HitLanded};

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

/// The gamepads' switch and the body's thuds (the host copies the tunables in).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ThudFeel(pub sf_combat::ThudTuning);

/// `CombatSystems::Apply`: the followed body hits the ground (its move's `thuds`, a hard landing): the gamepads rumble.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn thuds(
    feel: Res<ThudFeel>,
    data: Res<CombatData>,
    bodies: Query<(&Combatant, &ActionCharacter)>,
    cameras: Query<&PlayerCamera>,
    gamepads: Query<Entity, With<Gamepad>>,
    mut rumble: MessageWriter<GamepadRumbleRequest>,
) {
    for cam in &cameras {
        let Ok((c, a)) = bodies.get(cam.follow) else { continue };
        let (from, to) = a.output.clock;
        let spec = data.movesets.spec(c.fighter.moveset, a.state.mov);
        let in_move = spec.into_iter().flat_map(|s| &s.thuds).filter(|(t, _)| from < *t && *t <= to).map(|(_, hard)| *hard);
        let landed = a.output.events.iter().any(|e| e.kind == EventKind::Land).then(|| feel.0.landing(-a.state.body.air_vspeed));
        let hard = in_move.chain(landed).fold(0.0, f32::max);
        if let Some(r) = feel.0.thud(hard) {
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

/// What a body sounds like when struck (presentation only, never saved; absent: `"flesh"`).
/// `body`: one material per covered part (a Morrowind actor: one per armour slot, `"flesh"` for
/// an empty one); an unguarded hit meets one of them, picked per hit by a hash, so a half-armoured
/// body sounds half armoured. `guard`: the raised guard item's material, used for a guarded hit
/// when set.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct HitMaterial {
    pub body: Vec<TagId>,
    pub guard: Option<TagId>,
}

impl HitMaterial {
    /// The material a hit meets, `roll` the hit's hash ([`sf_combat::roll`]); `"flesh"` when the
    /// body lists none.
    pub fn of(&self, guard: GuardResult, roll: u32) -> TagId {
        let body = || self.place(roll).map_or(FLESH, |n| self.body[n]);
        match guard {
            GuardResult::Unguarded => body(),
            GuardResult::Held | GuardResult::Broken => self.guard.unwrap_or_else(body),
        }
    }

    /// The covered part a hit meets, an index into `body`; `None` when the body lists none.
    #[must_use]
    pub fn place(&self, roll: u32) -> Option<usize> {
        let n = u32::try_from(self.body.len()).ok().filter(|n| *n > 0)?;
        Some((roll % n) as usize)
    }
}

/// What a landed hit meets, the same for everyone who asks in the hit's tick (after `CombatSystems::Step`), hit feel on or
/// off.
#[derive(SystemParam)]
pub struct StruckMaterial<'w, 's> {
    tick: Res<'w, ActionTick>,
    materials: Query<'w, 's, &'static HitMaterial>,
    fighters: Query<'w, 's, &'static Combatant>,
}

impl StruckMaterial<'_, '_> {
    /// The material `h` meets ([`HitMaterial::of`]); the pick hashes (tick, attacker, defender, hit row) by character id, so
    /// peers agree.
    #[must_use]
    pub fn of(&self, h: &HitLanded) -> TagId {
        self.materials.get(h.defender).map_or(FLESH, |m| m.of(h.guard, self.roll(h)))
    }

    /// The covered part `h` meets, an index into the defender's [`HitMaterial::body`]: the one whose material [`Self::of`]
    /// gives for a hit past the guard. `None`: a body without parts.
    #[must_use]
    pub fn place(&self, h: &HitLanded) -> Option<usize> {
        self.materials.get(h.defender).ok()?.place(self.roll(h))
    }

    fn roll(&self, h: &HitLanded) -> u32 {
        let id = |e: Entity| self.fighters.get(e).map_or(CharacterId(e.to_bits()), |c| c.fighter.id);
        sf_combat::roll(id(h.attacker).0.rotate_left(32) ^ u64::from(h.hit), id(h.defender), self.tick.0)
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
    (settings, thud): (Res<HitFeelSettings>, Res<ThudFeel>),
    data: Res<CombatData>,
    mut hits: MessageReader<HitLanded>,
    struck: StruckMaterial,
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
        let material = struck.of(h);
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
        if thud.0.on && player && r.secs > 0.0 && (r.strong > 0.0 || r.weak > 0.0) {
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
