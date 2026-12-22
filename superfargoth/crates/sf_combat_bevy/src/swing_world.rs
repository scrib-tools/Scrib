//! Where a swing meets the world (presentation only: it reads the fight and nothing of the fight reads it).
//!
//! `sf_combat`'s sweep tests bodies alone and stops early where none is near, so this looks for itself: while a hit row of a swing
//! is open, one ray a tick ([`CombatSystems::Apply`]) from the body's axis at the height of the hilt to the blade's tip. From the
//! axis and not from the hilt, because the hand of somebody who stands close may already be in the wall. The first thing that never
//! moves (a static, the terrain) is one [`SwingMetWorld`], and the swing is done; a swing that has landed on a body stays silent.
//! A loose thing in the way hides what is behind it and is not told: a probe does not know its surface.
//!
//! Between two ticks a fast tip passes a pole thinner than its step. The host gates [`SwingWorldSystems`] while nobody listens.

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_action::Tick;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::{HitSource, SocketSource};
use sf_controller::{GroundProbe, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;

use crate::{CombatData, CombatSystems, Combatant};

/// A swing met something that never moves: at most once per swing.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct SwingMetWorld {
    pub attacker: Entity,
    pub point: WorldPos,
    /// Unit, out of the surface.
    pub normal: Vec3,
    pub surface: SurfaceId,
}

/// The system that looks, for the host's run condition.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SwingWorldSystems;

/// Swings against the ground probe `G` (the one `SfActionPlugin` uses). Needs `SfCombatPlugin`.
pub struct SwingWorldPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SwingWorldPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SwingWorldPlugin<G> {
    fn build(&self, app: &mut App) {
        app.add_message::<SwingMetWorld>().add_systems(FixedUpdate, look::<G>.in_set(SwingWorldSystems).in_set(CombatSystems::Apply));
    }
}

/// The blade of `who` this tick from the body's axis to its tip, while a hit row of a swing that landed on nobody is open.
fn blade(data: &CombatData, who: &Combatant, character: &ActionCharacter, body: &ActionBody) -> Option<(WorldPos, Vec3)> {
    let swing = who.fight.swing.as_ref().filter(|s| s.plan.connects && s.mov == character.state.mov && s.landed.is_empty())?;
    let (t0, t1) = character.output.clock;
    if t1 <= t0 || who.fighter.dead() {
        return None;
    }
    let spec = data.movesets.spec(who.fighter.moveset, swing.mov)?;
    // The tick a row closes in: where the blade was then, not after. A shot row has no blade.
    let t = spec.hits.iter().filter(|h| h.source == HitSource::Blade && t1 >= h.start && t0 < h.end).map(|h| t1.min(h.end)).max()?;
    let (slot, clip_t) = spec.slot_at(t)?;
    let track = data.sockets.socket(slot)?;
    let w = who.fighter.weapon;
    let rot = Quat::from_rotation_y(body.loco.motion.yaw);
    let hilt = rot * track.point(clip_t, w.a);
    let tip = rot * track.point(clip_t, w.b + (w.b - w.a).normalize_or_zero() * w.radius);
    // From under the feet a ray would meet the floor from below.
    let axis = Vec3::Y * hilt.y;
    (hilt.y > 0.0).then(|| (body.loco.position.offset(axis), tip - axis))
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn look<G: GroundProbe + Resource>(
    ground: Option<Res<G>>,
    data: Res<CombatData>,
    fighters: Query<(Entity, &Combatant, &ActionCharacter, &ActionBody)>,
    // Who has met the world, and in the swing of which start: here and not in `SwingState`, which is saved and sent.
    mut met: Local<Vec<(Entity, Tick)>>,
    mut out: MessageWriter<SwingMetWorld>,
) {
    let swing = |who: Entity| fighters.get(who).ok()?.1.fight.swing.as_ref().map(|s| s.start);
    met.retain(|&(who, start)| swing(who) == Some(start));
    let Some(ground) = ground else { return };
    for (attacker, who, character, body) in &fighters {
        let Some(start) = swing(attacker).filter(|s| !met.contains(&(attacker, *s))) else { continue };
        let Some((from, reach)) = blade(&data, who, character, body) else { continue };
        let Some(dir) = reach.try_normalize() else { continue };
        let Some(hit) = ground.probe_one(ProbeQuery::ray(from, dir, reach.length())).filter(|h| h.body.is_none()) else { continue };
        met.push((attacker, start));
        out.write(SwingMetWorld { attacker, point: hit.point, normal: hit.normal, surface: hit.surface });
    }
}
