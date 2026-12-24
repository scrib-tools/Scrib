//! What the test player can count in this game ([`Tally`]), and how somebody dies here without a fight ([`Rule`]).
//!
//! Names: `bag:<item>` (what the player carries), `dead:<record>` (how many of them died, as the quests count), `journal:<quest>` (its stage),
//! `metres:<name>` (how far off a person, a thing or a `door:<place>` is on the flat; without end where it is not in the part of the world the player is in),
//! `saves:written` (how many saves this world has had, by hand or not), `clock:hours` (whole hours of the game's time: a rest has really passed them).

use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_transform::components::GlobalTransform;
use glam::Vec3;
use mw_rpg_bevy::dialogue::Rpg;
use mw_walkers_bevy::physics::{Dead, Kill};
use sf_action_bevy::{ActionBody, PlayerControls};
use sf_combat_bevy::CombatantDied;
use sf_coords::WorldPos;
use sf_ids::GameClock;
use sf_playtest_bevy::{Rule, Tally};
use sf_records::RecordId;
use sf_save_bevy::SaveSession;

use crate::jump;

pub(crate) const TALLY: Tally = Tally { count };
pub(crate) const RULE: Rule = Rule { kill, dead };

const MS_PER_HOUR: u64 = 3_600_000; // tunables: const (a unit)

fn count(world: &World, what: &str) -> Result<i64, String> {
    let (kind, id) = what.split_once(':').ok_or_else(|| format!("{what:?}: say `bag:`, `dead:`, `journal:`, `metres:`, `saves:` or `clock:` before it"))?;
    if kind == "metres" {
        return Ok(metres(world, id).unwrap_or(i64::MAX));
    }
    if what == "saves:written" {
        return Ok(world.get_resource::<SaveSession>().map_or(0, |s| i64::try_from(s.sequence).unwrap_or(i64::MAX)));
    }
    if what == "clock:hours" {
        return Ok(world.get_resource::<GameClock>().map_or(0, |c| i64::try_from(c.now.0 / MS_PER_HOUR).unwrap_or(i64::MAX)));
    }
    let id = RecordId::new(id);
    let of: fn(&Rpg, &RecordId) -> i64 = match kind {
        "bag" => |rpg, id| i64::try_from(rpg.state.pc.loadout.count(id)).unwrap_or(i64::MAX),
        "dead" => |rpg, id| rpg.state.deaths.counts.get(id).map_or(0, |n| i64::from(*n)),
        "journal" => |rpg, id| i64::from(rpg.state.world.quests.stage(id)),
        _ => return Err(format!("{what:?}: this game counts `bag:`, `dead:`, `journal:`, `metres:`, `saves:written` and `clock:hours`")),
    };
    Ok(world.get_resource::<Rpg>().map_or(0, |rpg| of(rpg, &id)))
}

#[allow(clippy::cast_possible_truncation)] // whole metres within a world
fn metres(world: &World, name: &str) -> Option<i64> {
    let at = crate::place(world, name)?;
    let mut players = world.try_query_filtered::<&ActionBody, With<PlayerControls>>()?;
    let me = players.iter(world).next()?.loco.position.to_f64();
    Some((at - me).with_y(0.0).length().round() as i64)
}

fn dead(world: &World, name: &str) -> i64 {
    count(world, &format!("dead:{name}")).unwrap_or(0)
}

/// The nearest living one dies as the console's `kill` lets a walker die ([`Kill`]). A fighter (it has an [`ActionBody`]) dies as one whose health ran
/// out ([`CombatantDied`]), so that it leaves the fight first. The death is kept, and with that the quests hear of it.
fn kill(world: &mut World, name: &str) {
    let Some(root) = jump::nearest(world, name, true).map(|(e, _)| e) else { return };
    if world.get::<ActionBody>(root).is_some() {
        let mut players = world.query_filtered::<Entity, With<PlayerControls>>();
        let killer = players.iter(world).next();
        world.write_message(CombatantDied { who: root, killer });
        return;
    }
    let me = world.query_filtered::<(&ActionBody, &GlobalTransform), With<PlayerControls>>().iter(world).next().map(|(b, at)| (b.loco.position, at.translation()));
    let Some(((feet, mine), at)) = me.zip(world.get::<GlobalTransform>(root).map(GlobalTransform::translation)) else { return };
    let point: WorldPos = feet.offset(at - mine + Vec3::Y);
    if world.contains_resource::<Messages<Kill>>() {
        world.write_message(Kill { root, point, impulse: Vec3::ZERO });
    }
}

/// A body is dead for good.
pub(crate) fn fell(world: &World, body: Entity) -> bool {
    world.get::<Dead>(body).is_some()
}
