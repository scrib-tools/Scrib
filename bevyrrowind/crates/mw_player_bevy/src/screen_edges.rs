//! The player's screen edges (superfargoth `docs/specs/first-person-eye.md` "Screen edges"): what the
//! body and the people round it do, read each frame into the cues' state (`sf_camera::edges`) and
//! written on the camera for the pass ([`ScreenEdges`]). Presentation only, in both views but for
//! the sprint's blur.
//!
//! - **Sprint:** the gait of the last tick's command.
//! - **Hurt:** a landed weapon hit that took health ([`HitLanded`]), on the side of the attacker;
//!   health lost to a magic effect ([`StatMessage`]) has no side. Nothing hurts from a fall yet.
//! - **Hidden:** sneaking, less what the most aware onlooker knows ([`Onlookers::noticed`]). Who sides with the player
//!   ([`Onlookers::companion`]) is none.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Vec3, Vec4};
use bevy_time::prelude::*;
use mw_combat::sf_tunables::Def;
use mw_game_core::player::HOST_KEY;
use mw_walkers_bevy::physics::Dead;
use sf_action::Mode;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{ActorKey, DirectiveKind, PerceptTarget, player_detection};
use sf_ai_bevy::sight::seen_recently;
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiHostilities, AiPerceptClock, AiPerceptionSettings, perception};
use sf_camera::edges::TUNABLES;
use sf_camera::{EdgeInput, EdgeLook, EdgeParams, EdgeRig, ViewChoice};
use sf_camera_bevy::{CameraSystems, PlayerCamera};
use sf_combat_bevy::{Combatant, HitLanded};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_controller::Gait;
use sf_controller_bevy::Dormant;
use sf_screen_edges_bevy::{ScreenEdges, ScreenEdgesPlugin};
use sf_stats_bevy::sf_stats::{CauseKind, StatEvent};
use sf_stats_bevy::{StatMessage, StatTableRes};

use crate::vitals::{CombatSheet, roles};

const HOST: PerceptTarget = PerceptTarget::Player(HOST_KEY);

/// The cues' state, beside the [`PlayerCamera`] it belongs to.
#[derive(Component, Debug, Default)]
struct EdgeCues(EdgeRig);

pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<ScreenEdgesPlugin>() {
        app.add_plugins(ScreenEdgesPlugin);
    }
    systems(app);
}

fn systems(app: &mut App) {
    app.register_tunables(TUNABLES)
        .add_message::<HitLanded>()
        .add_message::<StatMessage>()
        .add_systems(Update, attach)
        .add_systems(PostUpdate, cue.after(CameraSystems::Rig));
}

/// The state and the pass's numbers come and go with the player camera: the free camera has none.
#[allow(clippy::type_complexity)]
fn attach(mut commands: Commands, new: Query<Entity, (With<PlayerCamera>, Without<EdgeCues>)>, left: Query<Entity, (With<EdgeCues>, Without<PlayerCamera>)>) {
    for camera in &new {
        commands.entity(camera).insert((EdgeCues::default(), ScreenEdges::default()));
    }
    for camera in &left {
        commands.entity(camera).remove::<(EdgeCues, ScreenEdges)>();
    }
}

/// Whether `actor` sides with the host player: something it has to do, now or after a fight, is to follow or escort
/// them (`OpenMW`'s side with the target, [`mw_ai::policy::options`]).
pub(crate) fn sides_with_host(directives: Option<&AiDirectives>, actor: ActorKey) -> bool {
    let player = ActorKey::player(HOST_KEY);
    let with_player = |kind: &DirectiveKind| match kind {
        DirectiveKind::Follow(who) | DirectiveKind::Escort { who, .. } => *who == player && mw_ai::policy::options(kind).side_with_target,
        _ => false,
    };
    directives.and_then(|d| d.get(actor)).is_some_and(|stack| stack.iter().any(|d| with_player(&d.spec.kind)))
}

/// Whether `actor` is no onlooker because it is with the player: it sides with them and has not turned on them.
pub(crate) fn is_ally(directives: Option<&AiDirectives>, hostilities: Option<&AiHostilities>, actor: ActorKey) -> bool {
    !hostilities.is_some_and(|h| h.hostile(actor, HOST)) && sides_with_host(directives, actor)
}

/// Everyone who could notice the player.
#[derive(SystemParam)]
struct Onlookers<'w, 's> {
    clock: Option<Res<'w, AiPerceptClock>>,
    settings: Option<Res<'w, AiPerceptionSettings>>,
    hostilities: Option<Res<'w, AiHostilities>>,
    directives: Option<Res<'w, AiDirectives>>,
    #[allow(clippy::type_complexity)]
    people: Query<'w, 's, (&'static AiActor, &'static AiAwareness, Has<perception::AiWatchful>, Option<&'static perception::AiSeeks>), (Without<Dormant>, Without<Dead>)>,
}

impl Onlookers<'_, '_> {
    /// [`is_ally`].
    fn companion(&self, actor: ActorKey) -> bool {
        is_ally(self.directives.as_deref(), self.hostilities.as_deref(), actor)
    }

    /// How aware of the player the most aware of them is, 0 to 1. Who has a concern about the player
    /// counts with their awareness. Nobody else's awareness ever rises (`ai.awareness.unconcerned_cap`),
    /// however plainly they see: for them, seeing is noticing.
    fn noticed(&self, concerning: bool) -> f32 {
        let window = self.clock.as_ref().zip(self.settings.as_ref()).map(|(c, s)| (c.tick, s.budget.sight_period_ticks(c.tick_s)));
        self.people.iter().fold(0.0, |most: f32, (actor, meter, watchful, sought)| {
            let hostile = self.hostilities.as_ref().is_some_and(|h| h.hostile(actor.0, HOST));
            if self.companion(actor.0) {
                return most;
            }
            let level = if perception::concerned(watchful, concerning, hostile || perception::seeks(sought, HOST)) {
                player_detection([&meter.0], HOST_KEY).level
            } else if window.is_some_and(|(tick, period)| seen_recently(&meter.0, HOST, tick, period)) {
                1.0
            } else {
                0.0
            };
            most.max(level)
        })
    }
}

type Body<'a> = (&'a ActionCharacter, &'a ActionBody, Option<&'a Combatant>, Option<&'a CombatSheet>, Has<perception::AiConcerning>);

#[allow(clippy::too_many_arguments)] // system parameters
fn cue(
    time: Res<Time>,
    tunables: Option<Res<Tunables>>,
    stats: Option<Res<StatTableRes>>,
    onlookers: Onlookers,
    bodies: Query<Body>,
    places: Query<&ActionBody>,
    mut hits: MessageReader<HitLanded>,
    mut changes: MessageReader<StatMessage>,
    mut cameras: Query<(&PlayerCamera, &mut EdgeCues, &mut ScreenEdges)>,
) {
    let p = EdgeParams::from_values(|d: &Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value()));
    let (hits, changes): (Vec<_>, Vec<_>) = (hits.read().collect(), changes.read().collect());
    for (camera, mut cues, mut edges) in &mut cameras {
        let Ok((character, body, combatant, sheet, concerning)) = bodies.get(camera.follow) else { continue };
        let health = combatant.map(|c| c.fighter.vitals.health).filter(|h| h.max > 0.0);
        if let Some(health) = health {
            for hit in hits.iter().filter(|h| h.defender == camera.follow) {
                let lost: f32 = hit.damage.parts().iter().map(|(_, d)| d).sum();
                if lost > 0.0 {
                    let from = places.get(hit.attacker).map_or(hit.point, |a| a.loco.position);
                    cues.0.blow(body.loco.position.delta_f32(from), lost / health.max, &p);
                }
            }
            let pool = stats.as_ref().and_then(|t| roles(&t.0)).map(|(h, _)| h);
            for change in &changes {
                if let StatEvent::Changed { owner, stat, old, new, cause } = &change.0
                    && cause.kind == CauseKind::Effect
                    && Some(*stat) == pool
                    && sheet.is_some_and(|s| s.owner == *owner)
                {
                    cues.0.harm((old - new) / health.max, &p);
                }
            }
        }
        let sneaking = character.state.mode.mode == Mode::Sneak;
        let input = EdgeInput {
            sprinting: character.output.intent.gait == Gait::Sprint && body.loco.motion.velocity.with_y(0.0) != Vec3::ZERO,
            first_person: camera.view() == ViewChoice::FirstPerson,
            look: camera.look(),
            health: health.map_or(1.0, |h| h.cur / h.max),
            sneaking,
            noticed: if sneaking { onlookers.noticed(concerning) } else { 0.0 },
        };
        let look = cues.0.update(&input, &p, time.delta_secs());
        edges.set_if_neq(drawn(&look, &p));
    }
}

/// The pass's numbers for `look`.
fn drawn(look: &EdgeLook, p: &EdgeParams) -> ScreenEdges {
    ScreenEdges {
        tint_sides: Vec4::from_array(look.red),
        // A little green and blue: blood, not a red light.
        tint: Vec3::new(1.0, 0.04, 0.03) * p.hurt_red, // tunables: const (the hue; its brightness is `camera.edges.hurt_red`)
        tint_reach: p.hurt_reach,
        darken: look.darken,
        desaturate: look.grey,
        rim_reach: p.hidden_reach,
        blur: look.blur,
        blur_reach: p.blur_reach,
        blur_taps: p.blur_taps,
    }
}

#[cfg(test)]
#[path = "tests_edges.rs"]
mod tests;
