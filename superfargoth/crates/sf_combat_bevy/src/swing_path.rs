//! Where a swing's blade goes, for whoever asks what it meets besides fighters (a breakable object, [`crate::swing_world`] for walls):
//! one [`BladeSwept`] a tick ([`CombatSystems::Apply`]) per open blade row of every swing. It reads the fight and nothing of the fight reads it:
//! who a swing hits, and that it goes on past a thing, stays the sweep's alone. A swing without a foe near is told like any other.
//!
//! The rays start on the body's axis at the height of the hilt, as [`crate::swing_world`]'s: the hand of somebody who stands close
//! may already be past the thing. `(attacker, swing, hit)` names a blow; it is told on every tick of its window, so who reads it counts once.

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_action::{ClockTime, RuleKey, TagId, Tick};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::{HitSource, SocketSource, sweep_steps};
use sf_coords::WorldPos;

use crate::{CombatData, CombatSystems, Combatant};

/// An open blade row's way through one tick (module docs).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct BladeSwept {
    pub attacker: Entity,
    /// The tick the swing began.
    pub swing: Tick,
    pub mov: RuleKey,
    /// The hit row.
    pub hit: u8,
    /// The row's kind (`slash`, a creature's `attack1`) and motion value.
    pub kind: TagId,
    pub mv: f32,
    /// How far the swing was drawn.
    pub strength: f32,
    /// From the body's axis to the blade's end, in the order the blade takes them.
    pub rays: Vec<(WorldPos, Vec3)>,
    /// The blade's thickness, m.
    pub radius: f32,
}

/// Tells the ways, for the host's run condition and order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SwingPathSystems;

/// Needs `SfCombatPlugin`.
pub struct SwingPathPlugin;

impl Plugin for SwingPathPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BladeSwept>().add_systems(FixedUpdate, tell.in_set(SwingPathSystems).in_set(CombatSystems::Apply));
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell(data: Res<CombatData>, fighters: Query<(Entity, &Combatant, &ActionCharacter, &ActionBody)>, mut out: MessageWriter<BladeSwept>) {
    for (attacker, who, character, body) in &fighters {
        let Some(swing) = who.fight.swing.as_ref().filter(|s| s.plan.connects && s.mov == character.state.mov) else { continue };
        let (t0, t1) = character.output.clock;
        let Some(spec) = data.movesets.spec(who.fighter.moveset, swing.mov).filter(|_| t1 > t0 && !who.fighter.dead()) else { continue };
        let w = who.fighter.weapon;
        let rot = Quat::from_rotation_y(body.loco.motion.yaw);
        // The hilt's height and the blade's end, from the feet.
        let blade = |t: ClockTime| {
            let (slot, clip_t) = spec.slot_at(t)?;
            let track = data.sockets.socket(slot)?;
            Some((rot * track.point(clip_t, w.a), rot * track.point(clip_t, w.b)))
        };
        for (n, row) in spec.hits.iter().enumerate().filter(|(_, h)| h.source == HitSource::Blade && t1 >= h.start && t0 < h.end) {
            let (lo, hi) = (t0.0.max(row.start.0), t1.0.min(row.end.0));
            let path = blade(ClockTime(lo)).zip(blade(ClockTime(hi))).map_or(0.0, |(a, b)| a.1.distance(b.1));
            let steps = u32::try_from(sweep_steps(path, w.radius).max(2)).unwrap_or(2);
            let rays = (0..steps)
                .filter_map(|k| blade(ClockTime(lo + (hi.saturating_sub(lo)) * k / (steps - 1))))
                // From under the feet a ray would meet the floor from below.
                .filter(|(hilt, _)| hilt.y > 0.0)
                .map(|(hilt, tip)| (body.loco.position.offset(Vec3::Y * hilt.y), tip - Vec3::Y * hilt.y))
                .collect();
            let hit = u8::try_from(n).unwrap_or(u8::MAX);
            out.write(BladeSwept { attacker, swing: swing.start, mov: swing.mov, hit, kind: row.kind, mv: row.mv, strength: swing.plan.strength, rays, radius: w.radius });
        }
    }
}
