//! What the player's body shows on a ladder (superfargoth `interaction-ladders.md`, "The climb"): the clip family its
//! record names, in the graph's `full` slot.
//!
//! - **Loops** follow the metres climbed ([`climb_share`]), a loop's metres being what its clip's root rises, times the
//!   body's height; the climber still, they hold. `.down` missing: `.up` runs backwards. `.idle` plays at the loops' start.
//! - From getting on until it steps off an end or lets go. A move that plays in the slot (a hit) wins; only our own montage
//!   is stopped. No `.up` clip: the standing pose, logged once.
//! - A player who dies up there lets go: a death without a blow starts no move that would.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use mw_game_core::player::PlayerBody;
use sf_action_bevy::Carried;
use sf_anim::RootMotionMode;
use sf_anim_bevy::Animator;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, MontageId, SlotId, SlotRequest};
use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;
use sf_console_bevy::sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_interaction_bevy::sf_interaction::SlotKind;
use sf_interaction_bevy::sf_interaction::ladder::{ClimbClip, climb_clip, climb_share};
use sf_interaction_bevy::{InteractionDefs, LadderPhase, LadderUses, LetGoOfLadder};

use crate::avatar::PlayerFeed;

macro_rules! knob {
    ($(#[$doc:meta])* $name:ident, $id:literal = $default:literal, $lo:literal..$hi:literal, $unit:ident, $help:literal) => {
        $(#[$doc])*
        pub const $name: Def<f32> = def!(float $id = $default)
            .range($lo, $hi)
            .unit(Unit::$unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}

/// The switch.
pub const ENABLED: Def<bool> = def!(bool "mw.ladder_climb.enabled" = true)
    .help("The body climbs on a ladder; off: it slides up in its standing pose")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);
knob!(/// Onto the ladder.
    BLEND_IN_S, "mw.ladder_climb.blend_in_s" = 0.2, 0.0..1.0, Seconds, "Ladder: blend from standing into the climb");
knob!(/// Off it, or let go.
    BLEND_OUT_S, "mw.ladder_climb.blend_out_s" = 0.25, 0.0..1.0, Seconds, "Ladder: blend out of the climb, at an end or let go");
knob!(/// Between the clips of a climb.
    SWAP_S, "mw.ladder_climb.swap_s" = 0.2, 0.0..1.0, Seconds, "Ladder: blend between climbing up, down and resting");
knob!(/// Where the rest pose fits.
    IDLE_NEAR, "mw.ladder_climb.idle_near" = 0.06, 0.0..0.5, Ratio, "Ladder: standing still this near the climb loop's start (share of it) the body rests, elsewhere it holds");

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &BLEND_IN_S, &BLEND_OUT_S, &SWAP_S, &IDLE_NEAR];

/// The live [`TUNABLES`] values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LadderClimbSettings {
    pub enabled: bool,
    pub blend_in_s: f32,
    pub blend_out_s: f32,
    pub swap_s: f32,
    pub idle_near: f32,
}

impl Default for LadderClimbSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            blend_in_s: BLEND_IN_S.default_value(),
            blend_out_s: BLEND_OUT_S.default_value(),
            swap_s: SWAP_S.default_value(),
            idle_near: IDLE_NEAR.default_value(),
        }
    }
}

/// Clip families without a loop that rises, logged once each.
#[derive(Resource, Default, Debug)]
pub(crate) struct NoClimb(BTreeSet<String>);

/// The climb the player's body shows now.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct LadderClimb(pub(crate) Option<Playing>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Playing {
    pub clip: ClimbClip,
    slot: SlotId,
    id: MontageId,
}

/// The named slot clip, its length (s) and its root's rise (m).
fn clip_of(a: &Animator, name: &str) -> Option<(u16, f32, f32)> {
    let i = a.asset.graph.slot_clip(name)?;
    let c = a.asset.clips.get(usize::from(i))?;
    Some((i, c.duration, c.root_at(c.duration).0.y.abs()))
}

type Bodies<'a> = (Entity, &'a mut PlayerFeed, &'a mut LadderClimb);

/// Starts, drives and ends the climb (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn run(
    (fixed, settings): (Res<Time<Fixed>>, Res<LadderClimbSettings>),
    (uses, defs): (Option<Res<LadderUses>>, Option<Res<InteractionDefs>>),
    mut missing: ResMut<NoClimb>,
    mut bodies: Query<Bodies, With<PlayerBody>>,
    mut animators: Query<(&mut Animator, Option<&Transform>), Without<PlayerBody>>,
) {
    // The drawn body is this far behind its last tick.
    let behind = (1.0 - fixed.overstep_fraction().clamp(0.0, 1.0)) * fixed.timestep().as_secs_f32();
    for (entity, mut feed, mut climb) in &mut bodies {
        let Some((mut a, body)) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let a = &mut *a;
        let asset = a.asset.clone();
        if climb.0.is_some_and(|p| a.instance.montage(p.slot).is_none_or(|m| m.id != p.id)) {
            climb.0 = None;
        }
        let on = uses.as_ref().and_then(|u| u.of(entity)).filter(|u| settings.enabled && matches!(u.phase, LadderPhase::Enter { .. } | LadderPhase::Ride));
        let family = on.and_then(|u| match &defs.as_ref()?.get(u.slot.placement)?.slots.get(usize::from(u.slot.slot))?.kind {
            SlotKind::Ladder(l) => l.clips.clone(),
            _ => None,
        });
        let up = family.as_ref().and_then(|f| clip_of(a, &format!("{f}.up"))).filter(|(_, len, rise)| *len > 0.0 && *rise > 0.0);
        if let Some(f) = family.as_ref().filter(|_| up.is_none())
            && missing.0.insert(f.clone())
        {
            bevy_log::warn!("ladder: the player's body has no clip \"{f}.up\" that rises (animation/sources.ron, then a bake): it stands on the ladder");
        }
        let (Some(u), Some(f), Some(up)) = (on, family, up) else {
            if let Some(p) = climb.0.take() {
                a.instance.stop_slot(&asset.binding(), p.slot, settings.blend_out_s);
            }
            feed.climbing = false;
            continue;
        };
        let height = body.map_or(1.0, |t| t.scale.y);
        let s_m = u.ride.s_m - u.ride.speed_mps * behind;
        let was = climb.0.map_or(ClimbClip::Up, |p| p.clip);
        let mut show = climb_clip(was, s_m, u.ride.speed_mps, up.2 * height, settings.idle_near);
        let own = match show {
            ClimbClip::Up => None,
            ClimbClip::Down => clip_of(a, &format!("{f}.down")).filter(|(_, len, rise)| *len > 0.0 && *rise > 0.0),
            ClimbClip::Idle => clip_of(a, &format!("{f}.idle")),
        };
        if own.is_none() {
            show = ClimbClip::Up;
        }
        let (clip, len, rise) = own.unwrap_or(up);
        if climb.0.is_none_or(|p| p.clip != show) {
            let Some(slot) = asset.graph.slot(mw_graphs::names::slots::FULL) else { continue };
            // A move's clip plays out first.
            if climb.0.is_some() || a.instance.montage(slot).is_none() {
                let idle = show == ClimbClip::Idle;
                let req = SlotRequest {
                    root_motion: if idle { RootMotionMode::Ignore } else { RootMotionMode::Progress },
                    loops: if idle { LOOP_FOREVER } else { 0 },
                    hold_end: !idle,
                    blend_in: if climb.0.is_some() { settings.swap_s } else { settings.blend_in_s },
                    blend_out: settings.blend_out_s,
                    ..SlotRequest::new(MontageClip::Bound(clip))
                };
                match a.instance.play_slot(&asset.binding(), slot, req) {
                    Ok(id) => climb.0 = Some(Playing { clip: show, slot, id }),
                    Err(e) => bevy_log::warn_once!("ladder: {f} did not start ({e})"),
                }
            }
        }
        if let Some(p) = climb.0.filter(|p| p.clip != ClimbClip::Idle) {
            a.instance.set_slot_progress(p.slot, climb_share(p.clip, s_m, rise * height) * len);
        }
        feed.climbing = climb.0.is_some();
    }
}

type DeadClimber = (With<PlayerBody>, With<Carried>, With<sf_death_bevy::Dead>);

/// A dead climber lets go (module docs).
fn dead_lets_go(dead: Query<Entity, DeadClimber>, mut out: MessageWriter<LetGoOfLadder>) {
    dead.iter().for_each(|entity| {
        out.write(LetGoOfLadder { entity });
    });
}

pub(crate) fn add(app: &mut App) {
    add_parts(app);
    app.add_systems(
        PostUpdate,
        run.after(crate::avatar::feed::<sf_physics_bevy::Physics>).before(crate::grip::feed).in_set(sf_anim_bevy::AnimSystems::Probe),
    );
}

/// Everything but the clip's system.
fn add_parts(app: &mut App) {
    app.add_message::<LetGoOfLadder>()
        .init_resource::<LadderClimbSettings>()
        .init_resource::<NoClimb>()
        .register_required_components::<PlayerBody, LadderClimb>()
        .add_systems(Update, dead_lets_go)
        .register_tunables(TUNABLES);
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut LadderClimbSettings, v| s.enabled = v);
    let _ = app.add_tunable(&BLEND_IN_S).bind_resource(|s: &mut LadderClimbSettings, v| s.blend_in_s = v);
    let _ = app.add_tunable(&BLEND_OUT_S).bind_resource(|s: &mut LadderClimbSettings, v| s.blend_out_s = v);
    let _ = app.add_tunable(&SWAP_S).bind_resource(|s: &mut LadderClimbSettings, v| s.swap_s = v);
    let _ = app.add_tunable(&IDLE_NEAR).bind_resource(|s: &mut LadderClimbSettings, v| s.idle_near = v);
}

#[cfg(test)]
#[path = "tests_ladder_climb.rs"]
mod tests;
