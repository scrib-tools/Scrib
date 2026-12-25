//! The engine's verbs, each decided in `sf_playtest`, on the running game.

use std::marker::PhantomData;

use bevy_ecs::prelude::*;
use bevy_transform::components::GlobalTransform;
use bevy_ui::Node;
use glam::{DVec3, Vec2, Vec3};
use serde::Deserialize;
use sf_action::Tick;
use sf_action_bevy::{ActionBody, ActionCharacter, PlayerControls};
use sf_coords::WorldPos;
use sf_controller::{GroundProbe, ProbeQuery, forward};
use sf_playtest::{Ask, Choose, Eyes, Fight, GoTo, Hands, JumpTo, Land, LookAt, Press, PressArgs, Progress, Sight, Skill, Spot, Step, Travel, Use, WaitFor};

use crate::{Guide, Jumps, Now, PlaytestAppExt, Rule, Verb, keys};

/// Nobody trips over what is lower than this, m.
const STEP_M: f32 = 0.4; // tunables: const (what the engine's mover climbs without a jump)
/// A way is felt in pieces so long, each from the floor the last one ended on, m.
const PIECE_M: f32 = 0.2; // tunables: const (shorter than a stair's tread; at 45 degrees it rises half of STEP_M)
/// The body that feels its way is so much thinner than the real one, m.
const SLACK_M: f32 = 0.05; // tunables: const (else one that touches a wall could go nowhere)
/// A solid thing hides itself: what stops the eye so near to its middle is the thing, m.
const ITSELF_M: f32 = 0.6; // tunables: const (a person's thickness)
/// Where a thing is looked at, above its foot, m.
const WAIST_M: f32 = 0.5; // tunables: const (over what lies on the ground)

/// So far below a goal the floor next to it may be, m.
const DOWN_M: f32 = 2.0; // tunables: const (a storey: a thing on a shelf is taken from the floor)
/// The least upward part of a floor's normal.
const FLAT: f32 = 0.7; // tunables: const (45 degrees: nobody is put on a steeper slope)

/// The verb that waits until the game has ended itself and stands there anew: [`crate::Play`] does the building.
pub(crate) const START_AGAIN: &str = "start_again";

/// Its condition may ask the game to count something ([`crate::Tally`]).
pub(crate) const WAIT_FOR: &str = "wait_for";
/// The end of `kill`; no file says it.
const FALLS: &str = "falls";
/// Until a death by rule is asked for again, ticks.
const AGAIN_TICKS: u32 = 60; // tunables: const (whoever is only being dressed, or stands on ground that still loads, is there a second later)

/// `with: (who: "<name>", near: <m>, by: Rule)`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KillArgs {
    who: String,
    near: f32,
    #[serde(default)]
    by: By,
}

/// How somebody dies.
#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
enum By {
    /// At once: for what comes of a death.
    #[default]
    Rule,
    /// By the verb `fight`, with what is in the hand: where the fight is the point.
    Fight,
}

/// Whether the step is a real fight. Its dice come from the clock and the fighters' ids, and neither begins again with a new game in the same app.
pub(crate) fn fights(step: &Step) -> bool {
    step.verb == "fight" || (step.verb == "kill" && step.args::<KillArgs>().is_ok_and(|a| a.by == By::Fight))
}

/// The second half of `kill` with `by: Rule`: until the game counts one more dead.
struct Falls {
    who: String,
    before: Option<i64>,
    asked: Option<Tick>,
}

impl Verb for Falls {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        let Some(rule) = now.world.get_resource::<Rule>() else { return Progress::Failed("this game has no death by rule".to_owned()) };
        let dead = (rule.dead)(now.world, &self.who);
        if dead > *self.before.get_or_insert(dead) {
            return Progress::Done;
        }
        if self.asked.is_none_or(|at| now.sight.tick.since(at) >= AGAIN_TICKS) {
            self.asked = Some(now.sight.tick);
            hands.kill = Some(self.who.clone());
        }
        Progress::Going
    }

    fn waits_for(&self) -> String {
        format!("a living {:?} here to die", self.who)
    }
}

struct StartAgain;

impl Verb for StartAgain {
    fn tick(&mut self, _: &Now, _: &mut Hands) -> Progress {
        Progress::Going
    }
}

/// A verb that walks: it needs the ground probe `G`.
struct Walks<G, T>(T, Skill, PhantomData<fn() -> G>);

struct Looking<'a, G> {
    world: &'a World,
    sight: &'a Sight,
    skill: &'a Skill,
    ground: Option<&'a G>,
}

impl<G: GroundProbe> Looking<'_, G> {
    fn me<T>(&self, get: impl Fn(&ActionCharacter, &ActionBody, &GlobalTransform) -> T) -> Option<T> {
        let mut me = self.world.try_query_filtered::<(&ActionCharacter, &ActionBody, &GlobalTransform), With<PlayerControls>>()?;
        me.iter(self.world).next().map(|(c, b, at)| get(c, b, at))
    }

    fn sees(&self, to: Vec3) -> bool {
        if to.length() > self.skill.sees_m || to.with_y(0.0).angle_between(forward(self.sight.me.view.yaw)).to_degrees() > self.skill.sees_deg {
            return false;
        }
        let Some((ground, eye)) = self.ground.zip(self.me(|c, b, _| b.loco.position.offset(Vec3::Y * c.params.height * 0.9))) else { return true };
        let way = self.me(|c, _, _| to + Vec3::Y * (WAIST_M - c.params.height * 0.9)).unwrap_or(to);
        let free = way.length() - ITSELF_M;
        free <= 0.0 || way.try_normalize().is_none_or(|dir| ground.probe_one(ProbeQuery::ray(eye, dir, free)).is_none())
    }
}

impl<G: GroundProbe> Eyes for Looking<'_, G> {
    fn find(&self, name: &str) -> Option<Vec3> {
        let near = |a: &Vec3, b: &Vec3| a.length().total_cmp(&b.length());
        if let Some(to) = self.sight.seen.iter().filter(|s| s.name == name).map(|s| s.to).min_by(near) {
            return Some(to);
        }
        // Both as the scene has them, so a moved origin does not matter.
        let me = self.me(|_, _, at| at.translation())?;
        let mut things = self.world.try_query_filtered::<(&Name, &GlobalTransform), (Without<ActionBody>, Without<Node>)>()?;
        let named = things.iter(self.world).filter(|(n, _)| n.as_str() == name).map(|(_, at)| at.translation() - me);
        named.filter(|to| self.sees(*to)).min_by(near).or_else(|| {
            let place = (self.world.get_resource::<Guide>()?.place)(self.world, name)?;
            Some((place - self.sight.me.at).as_vec3())
        })
    }

    fn way(&self, to: Vec3) -> Option<Vec<Vec3>> {
        let (guide, me) = (self.world.get_resource::<Guide>()?, self.sight.me.at);
        let corners = (guide.way)(self.world, me, me + to.as_dvec3())?;
        Some(corners.into_iter().map(|c| (c - me).as_vec3()).collect())
    }

    fn room(&self, way: Vec2, most: f32) -> f32 {
        let me = self.me(|c, body, _| (body.loco.position, (c.params.radius - SLACK_M).max(SLACK_M), c.params.height));
        let Some((ground, (feet, radius, height))) = self.ground.zip(me) else { return most };
        room(ground, feet, (radius, height), Vec3::new(way.x, 0.0, way.y), most)
    }
}

/// How far a body of `(radius, height)` can walk along `way` from `feet`: over what it climbs without a jump, up and down with the floor.
fn room(ground: &impl GroundProbe, mut feet: WorldPos, (radius, height): (f32, f32), way: Vec3, most: f32) -> f32 {
    let half = (0.5 * (height - STEP_M) - radius).max(0.0);
    let mut gone = 0.0;
    while gone < most {
        let piece = PIECE_M.min(most - gone);
        let middle = feet.offset(Vec3::Y * (STEP_M + radius + half));
        if let Some(hit) = ground.probe_one(ProbeQuery::capsule(middle, way, piece, radius, half)) {
            return gone + hit.distance;
        }
        gone += piece;
        feet = feet.offset(way * piece);
        // The floor there. None: a drop, or too steep to stand on; on from the same height, as over a gap.
        let floor = ground.probe_one(ProbeQuery::down(feet.offset(Vec3::Y * STEP_M), 2.0 * STEP_M));
        if let Some(hit) = floor.filter(|hit| hit.walkable(FLAT)) {
            feet = feet.offset(Vec3::Y * (STEP_M - hit.distance));
        }
    }
    most
}

impl<G: GroundProbe> Looking<'_, G> {
    fn jumps(&self) -> Option<&Jumps> {
        self.world.get_resource::<Jumps>()
    }
}

impl<G: GroundProbe> Land for Looking<'_, G> {
    fn find(&self, name: &str) -> Option<Spot> {
        self.jumps().and_then(|j| (j.find)(self.world, name))
    }

    fn here(&self) -> String {
        self.jumps().map_or_else(String::new, |j| (j.here)(self.world))
    }

    fn waits(&self) -> Option<String> {
        self.jumps().and_then(|j| (j.waits)(self.world))
    }

    fn loaded(&self, at: DVec3) -> bool {
        self.jumps().is_some_and(|j| (j.loaded)(self.world, at))
    }

    fn floor(&self, at: DVec3) -> Option<DVec3> {
        let (radius, height) = self.me(|c, _, _| (c.params.radius, c.params.height))?;
        let half = (0.5 * height - radius).max(0.0);
        let middle = WorldPos::from_f64(at).offset(Vec3::Y * (STEP_M + 0.5 * height));
        let hit = self.ground?.probe_one(ProbeQuery::capsule(middle, Vec3::NEG_Y, STEP_M + DOWN_M, radius, half))?;
        // No way down at all: the body would stand in something.
        (hit.distance > 0.0 && hit.walkable(FLAT)).then(|| at + DVec3::Y * f64::from(STEP_M - hit.distance))
    }

    fn clear(&self, from: DVec3, to: DVec3) -> bool {
        let Some((ground, height)) = self.ground.zip(self.me(|c, _, _| c.params.height)) else { return true };
        let eye = from + DVec3::Y * f64::from(height) * 0.9;
        let way = (to + DVec3::Y * f64::from(WAIST_M) - eye).as_vec3();
        let free = way.length() - ITSELF_M;
        free <= 0.0 || way.try_normalize().is_none_or(|dir| ground.probe_one(ProbeQuery::ray(WorldPos::from_f64(eye), dir, free)).is_none())
    }
}

/// `go_to` with `travel: Jump`.
struct Jumping<G>(JumpTo, Skill, PhantomData<fn() -> G>);

impl<G: GroundProbe + Resource> Verb for Jumping<G> {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        let land = Looking { world: now.world, sight: now.sight, skill: &self.1, ground: now.world.get_resource::<G>() };
        self.0.tick(now.sight, &land, hands)
    }

    fn waits_for(&self) -> String {
        self.0.waits_for().to_owned()
    }
}

macro_rules! walks {
    ($($verb:ty: $waits:expr),*) => { $(impl<G: GroundProbe + Resource> Verb for Walks<G, $verb> {
        fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
            let eyes = Looking { world: now.world, sight: now.sight, skill: &self.1, ground: now.world.get_resource::<G>() };
            self.0.tick(now.sight, &eyes, hands)
        }

        fn waits_for(&self) -> String {
            let waits: fn(&$verb) -> String = $waits;
            waits(&self.0)
        }
    })* };
}
walks!(GoTo: GoTo::waits_for, LookAt: |_| String::new(), Use: Use::waits_for);

impl Verb for Fight {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        let (does, progress) = Fight::tick(self, now.sight);
        *hands = does;
        progress
    }
}

impl Verb for Choose {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        Choose::tick(self, now.sight, hands)
    }
}

impl Verb for Press {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        Press::tick(self, now.sight, hands)
    }
}

impl Verb for WaitFor {
    fn tick(&mut self, now: &Now, _: &mut Hands) -> Progress {
        WaitFor::tick(self, now.sight, now.log, now.before)
    }
}

impl Verb for Ask {
    fn tick(&mut self, now: &Now, hands: &mut Hands) -> Progress {
        Ask::tick(self, now.sight, hands)
    }
}

pub(crate) fn add<G: GroundProbe + Resource>(app: &mut bevy_app::App) {
    app.add_verb("fight", |m| Ok(Box::new(Fight::new(m.step.args()?, m.skill.clone(), m.dice.clone()))))
        .add_verb("go_to", |m| Ok(if m.travel == Travel::Jump {
            m.world.get_resource::<Jumps>().ok_or("this game has no way to jump: say `travel: Walk`")?;
            Box::new(Jumping::<G>(JumpTo::new(m.step.args()?), m.skill.clone(), PhantomData)) as Box<dyn Verb>
        } else {
            Box::new(Walks::<G, _>(GoTo::new(m.step.args()?, m.skill.clone()), m.skill.clone(), PhantomData))
        }))
        .add_verb("kill", |m| {
            let a: KillArgs = m.step.args()?;
            let to = ("go_to", format!("(to: Thing({:?}), near: {:?})", a.who, a.near));
            if a.by == By::Fight {
                return m.chain(&[to, ("fight", format!("(foe: {:?})", a.who))]);
            }
            m.world.get_resource::<Rule>().ok_or("this game has no death by rule: say `by: Fight`")?;
            m.chain(&[to, (FALLS, format!("{:?}", a.who))])
        })
        .add_verb(FALLS, |m| Ok(Box::new(Falls { who: m.step.args()?, before: None, asked: None })))
        .add_verb("look_at", |m| Ok(Box::new(Walks::<G, _>(LookAt::new(m.step.args()?, m.skill.clone()), m.skill.clone(), PhantomData))))
        .add_verb("use", |m| Ok(Box::new(Walks::<G, _>(Use::new(m.step.args()?, m.skill.clone(), m.words)?, m.skill.clone(), PhantomData))))
        .add_verb(START_AGAIN, |m| m.step.args::<()>().map(|()| Box::new(StartAgain) as Box<dyn Verb>))
        .add_verb("choose", |m| Ok(Box::new(Choose::new(&m.step.args()?, m.words))))
        .add_verb(WAIT_FOR, |m| Ok(Box::new(WaitFor::new(m.step.args()?, m.words))))
        .add_verb("press", |m| {
            let what: PressArgs = m.step.args()?;
            if let PressArgs::Key(action) = &what {
                keys::known(m.world, action)?;
            }
            Ok(Box::new(Press::new(what)))
        });
    for name in ["save", "load"] {
        app.add_verb(name, |m| {
            let args: sf_playtest::AskArgs = m.step.args()?;
            keys::known(m.world, &args.press)?;
            Ok(Box::new(Ask::new(args, m.words)))
        });
    }
}
