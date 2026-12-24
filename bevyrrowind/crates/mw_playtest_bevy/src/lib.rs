//! The game's side of the test player (spec: `superfargoth/docs/specs/playtest.md`): its own verbs, each made of the engine's
//! (`Make::chain`), so a file can say what a player means in one step. `talk`, `ask` and `take` are the engine's.
//!
//! - `buy`: a service of the open conversation, a row of its list, and the answers after it (a price agreed to).
//!   `with: (at: "Travel", what: "<row>", then: ["Yes"])`
//! - `rest`: the pause menu's entry, the hours, and Rest or Wait. `with: (menu: "pause-rest", hours: 2, choose: "rest-wait")`
//! - `go_in`: through the nearest door to a place, until the player stands there. `with: (to: "<worldspace>", near: 1.8, says: ["Open"])`.
//!   A jump goes behind the door at once, whatever its lock; with `opens: true` it ends before the door, and that is opened by hand.
//!
//! [`PlaytestGamePlugin`] also tells the walker what a person who knows the land knows ([`Guide`]: where doors lead, the way over
//! the navmesh), and that Use is a key of the keymap here (`mw_controls_bevy` reads the action, not the player's sampler).

mod jump;
mod rule;
#[cfg(test)]
mod tests;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::DVec3;
use serde::Deserialize;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, PlayerControls};
use sf_coords::WorldPos;
use sf_crime_bevy::ObjectLaws;
use sf_nav::{Goal, PathQuery, QueryFilter};
use sf_nav_bevy::NavMeshes;
use sf_physics_bevy::Physics;
use sf_playtest::{Hands, Key, Progress, Tap, Travel, Way};
use sf_playtest_bevy::{Guide, HeardAsKeys, Now, PlaytestAppExt, PlaytestPlugin, Verb};
use sf_save_bevy::{SaveConfig, SaveDone};
use sf_world::{LinkEnd, Location};
use sf_world_bevy::{ActiveWorldspace, DoorLinks};

/// A door's name for the engine's verbs, before the place it leads to.
const DOOR: &str = "door:";
/// Before the place too: this side of that door, for a jump to it.
const FRONT: &str = "front:";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoInArgs {
    to: String,
    near: f32,
    says: Vec<String>,
    /// With a jump: only to the door, which is then opened by hand. For one that is locked, or has a script.
    #[serde(default)]
    opens: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuyArgs {
    at: String,
    what: String,
    #[serde(default)]
    then: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestArgs {
    /// The pause menu's row.
    menu: String,
    hours: u32,
    choose: String,
}

/// The engine's verbs, the game's own, and what they need to know of the world.
pub struct PlaytestGamePlugin;

impl Plugin for PlaytestGamePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PlaytestPlugin::<Physics>::default())
            .insert_resource(Guide { place, way: way_to })
            .insert_resource(jump::JUMPS)
            .insert_resource(rule::TALLY)
            .insert_resource(rule::RULE)
            .init_resource::<jump::Index>()
            .init_resource::<rule::SavesByHand>()
            .add_systems(PreUpdate, rule::count_saves.run_if(resource_exists::<Messages<SaveDone>>))
            .insert_resource(HeardAsKeys(vec![(ActionClass::Interact, "gameplay.use".to_owned())]))
            .add_verb("buy", |m| {
                let a: BuyArgs = m.step.args()?;
                let rows = [a.at, a.what].into_iter().chain(a.then);
                m.chain(&rows.map(|row| ("choose", format!("(row: {row:?})"))).collect::<Vec<_>>())
            })
            .add_verb("rest", |m| {
                let a: RestArgs = m.step.args()?;
                m.chain(&[
                    ("press", "Key(\"ui.open_menu\")".to_owned()),
                    ("choose", format!("(row: {:?})", a.menu)),
                    ("wait_for", "Screen(\"rest\")".to_owned()),
                    ("rest_hours", a.hours.to_string()),
                    ("choose", format!("(row: {:?})", a.choose)),
                    ("wait_for", "Not(Screen(\"rest\"))".to_owned()),
                ])
            })
            .add_verb("rest_hours", |m| Ok(Box::new(Hours { wanted: m.step.args()?, tap: Tap::default() })))
            .add_verb("go_in", |m| {
                let a: GoInArgs = m.step.args()?;
                let door = format!("{DOOR}{}", a.to);
                if m.travel == Travel::Jump && !a.opens {
                    // Behind the door at once: nobody opens it.
                    return m.chain(&[("go_to", format!("(to: Thing({door:?}), near: {:?})", a.near)), ("arrive", format!("{:?}", a.to))]);
                }
                // Before it, where one stands who comes out: the door itself is in the wall, and no way over the ground ends there.
                let front = format!("{FRONT}{}", a.to);
                m.chain(&[
                    ("go_to", format!("(to: Thing({front:?}), near: {:?})", a.near)),
                    ("use", format!("(what: Thing({door:?}), says: {:?})", a.says)),
                    ("arrive", format!("{:?}", a.to)),
                ])
            })
            .add_verb("arrive", |m| Ok(Box::new(Arrive(m.step.args()?))));
    }
}

/// A save written beside the game, as the game does it, is done when the disk is, not at a tick: two runs that are to be compared write it
/// in the foreground. For a finished app.
pub fn saves_at_a_tick(app: &mut App) {
    if let Some(mut saves) = app.world_mut().get_resource_mut::<SaveConfig>() {
        saves.background = false;
    }
}

/// Left and right until the screen names the hours.
struct Hours {
    wanted: u32,
    tap: Tap,
}

impl Verb for Hours {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        if self.tap.tick(now.sight, hands) {
            return Progress::Going;
        }
        let mut words = now.sight.screen.lines.iter().filter(|l| l.screen == "rest").flat_map(|l| l.words.split_whitespace());
        // The first number that stands alone: the clock's is `12:00`.
        let Some(hours) = words.find_map(|w| w.parse::<u32>().ok()) else { return Progress::Going };
        if hours == self.wanted {
            return Progress::Done;
        }
        self.tap = Tap::on(Key::To(if hours < self.wanted { Way::Right } else { Way::Left }));
        self.tap.tick(now.sight, hands);
        Progress::Going
    }
}

/// Until the player stands in the place and hears the keys again.
struct Arrive(String);

impl Verb for Arrive {
    fn tick(&mut self, now: &Now, _: &mut Hands) -> Progress {
        let here = now.world.get_resource::<ActiveWorldspace>().and_then(|a| a.0.as_ref()).is_some_and(|w| w.as_str() == self.0);
        if here && now.sight.me.alive { Progress::Done } else { Progress::Going }
    }
}

/// Where a door, the ground before it, a person or a thing is, if that is in the place the player is in.
fn place(world: &World, name: &str) -> Option<DVec3> {
    if name.starts_with(DOOR) {
        return door_to(world, name);
    }
    let here = world.get_resource::<ActiveWorldspace>()?.0.as_ref()?;
    jump::find(world, name).filter(|s| s.space == here.as_str()).map(|s| s.at)
}

/// The nearest door to `door:<worldspace>` in the place the player is in; a locked one only if there is no other.
fn door_to(world: &World, name: &str) -> Option<DVec3> {
    let to = name.strip_prefix(DOOR)?;
    let here = world.get_resource::<ActiveWorldspace>()?.0.as_ref()?;
    let mut players = world.try_query_filtered::<&ActionBody, With<PlayerControls>>()?;
    let me = players.iter(world).next()?.loco.position.to_f64();
    let doors = world.get_resource::<DoorLinks>()?.0.iter().flat_map(sf_world::DoorLink::exits);
    let there = doors.filter(|(from, end)| from.worldspace == *here && end.worldspace.as_str() == to).map(|(from, _)| (locked(world, from), from.frame.pos.to_f64()));
    there.min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.distance_squared(me).total_cmp(&b.1.distance_squared(me)))).map(|(_, at)| at)
}

/// A door that is locked as the world is now: a person who finds it so goes to another one.
fn locked(world: &World, end: &LinkEnd) -> bool {
    let law = world.get_resource::<ObjectLaws>().zip(end.door).and_then(|(laws, door)| laws.get(door));
    law.and_then(|law| law.lock.as_ref()).is_some_and(|lock| lock.locked)
}

/// The way over the navmesh, as `nav.path` shows it.
fn way_to(world: &World, from: DVec3, to: DVec3) -> Option<Vec<DVec3>> {
    let meshes = world.get_resource::<NavMeshes>()?;
    let here = world.get_resource::<ActiveWorldspace>()?.0.clone()?;
    let class = meshes.0.tile_summaries().first()?.key.class;
    let at = |p: DVec3| Location::new(here.clone(), WorldPos::from_f64(p));
    let path = meshes.0.find_path_now(PathQuery::new(class, at(from), Goal::Point(at(to)), QueryFilter::default())).ok()?;
    Some(path.waypoints.iter().map(|w| w.pos.to_f64()).collect())
}
