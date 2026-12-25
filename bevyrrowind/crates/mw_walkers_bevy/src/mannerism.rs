//! NPCs that stand about make small everyday gestures that fit the moment (L1 part B; superfargoth
//! `interaction-activities.md` "Mannerisms"): the records and the choice are `sf_interaction::mannerism`, this is the host.
//!
//! - **The body.** [`Part::Gesture`] is the lowest part: it borrows its record's channels and both hands (the clip plays on
//!   the whole body, the torch arm too), only while nobody else has or keeps one of them and the NPC stands, and gives them
//!   back the tick one is taken (the clip blends out). While it has the pose the wander pauses, its stand's timer too.
//!   A gesture at a fire or for somebody noticed turns the body there first, or is given up.
//! - **A hand that is kept** (a torch, [`Part::Light`]; something carried): no gesture, and meanwhile the Idle2-9 rolls play,
//!   which lie below the torch arm. So nobody is left with neither.
//! - **The moment.** Somebody noticed: the NPC takes notice of the player ([`notices`], the head tracking's test) and is not
//!   at odds with them, within a row's `glance_m` (not again for `interact.mannerism.glance_again_s`, nor after it
//!   greeted them). Work done: the seat, errand, lamp round or activity that had the body for `work_s` let it go.
//! - **Cost.** A body is looked at every `check_s`, its facts (a ray up for a roof among them) only when a gesture is due,
//!   and only within `seen_m` of a viewer. The fires about are a list rebuilt when a light or the records change.
//! - **Modern and Classic.** `mw.rules.ai.mannerisms` on (Modern, default): a body that can make at least one of the
//!   gestures, with its hands free, no longer plays Morrowind's Idle2-9; the roll only says how long it stands
//!   ([`Mannerisms::replace_idles`]). Off (Classic), or a body with none of the clips (creatures,
//!   no animation library): the rolls play, as before.

use std::cell::LazyCell;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::debug;
use bevy_math::Vec3;
use bevy_time::Time;
use mw_game_core::player::{PlayerBody, PlayerCharacter};
use sf_action_bevy::ActionBody;
use sf_ai_bevy::{AiActor, AiAmbient, AiAwareness, AiLogicalBody, AiPerceptClock, AiPerceptionSettings, AiPin};
use sf_anim_bevy::Animator;
use sf_anim_graph::MontageId;
use sf_controller::LocomotionIntent;
use sf_controller_bevy::{Avoider, ControllerSettings, ControllerSystems, Dormant, Held, MoveIntent, Mover, MoverMode};
use sf_coords::WorldPos;
use sf_sky_bevy::GameClock;
use sf_interaction_bevy::mannerism::MannerismSettings;
use sf_interaction_bevy::sf_interaction::data::ClipSettle;
use sf_interaction_bevy::sf_interaction::mannerism::{Facts, Mannerism, Person};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Strength};
use sf_interaction_bevy::{Lights, ObjectUseData};
use sf_records::RecordId;
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_world_bevy::coords::WorldPosOf;

use crate::ambient::{AmbientShelters, roof_query};
use crate::head_track::{HeadCandidate, HeadTrackSettings, engaged_with_player, fallen, host_hidden_magnitudes, notices, seen_player, sight_window};
use sf_people_bevy::in_view::AiViewer;
use sf_people_bevy::body_lost::BodyLost;
use sf_people_bevy::performer::{HostSystems, Part, WalkerBody};
use sf_people_bevy::standing::{self, How};
use sf_combat_bevy::Combatant;
use crate::walkers::{ActorSpace, Ground, Walker};

pub const MANNERISMS: Def<bool> = def!(bool "mw.rules.ai.mannerisms" = true)
    .help("NPCs that stand about make everyday gestures that fit the moment (shiver in the rain, yawn late, warm their hands at a fire); off = vanilla, the random idles of their AI package")
    .source(Source::Owner("owner 2026-10-20: players choose Classic or Modern; 2026-12-07 row L1: gestures by context are Modern"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The switch (the game's catalog lists it; the numbers are `sf_interaction_bevy::mannerism`'s).
pub const TUNABLES: &[&dyn AnyDef] = &[&MANNERISMS];

/// Whether NPCs make them, bound from [`MANNERISMS`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MannerismRule(pub bool);

impl Default for MannerismRule {
    fn default() -> Self {
        Self(MANNERISMS.default_value())
    }
}

/// What falls outdoors and how strongly (precipitation kinds and tags of the weather); the game writes it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Falling(pub Vec<(RecordId, f32)>);

/// An NPC's habits and what it has noticed (module docs).
#[derive(Component, Clone, Debug)]
#[require(WalkerBody)]
pub struct Mannerisms {
    person: Person,
    /// The next look at it.
    check_s: f64,
    /// Whether its body has one of the clips; `None` before the first look.
    able: Option<bool>,
    busy_since_s: Option<f64>,
    /// When its last work ended.
    worked_s: Option<f64>,
    /// It takes no notice of the player before.
    glance_after_s: f64,
}

impl Mannerisms {
    fn new(key: u128, at: u64) -> Self {
        Self { person: Person::new(key, at), check_s: 0.0, able: None, busy_since_s: None, worked_s: None, glance_after_s: 0.0 }
    }

    /// Whether its gestures stand in for Morrowind's Idle2-9 (module docs), on its `body` as it is now.
    #[must_use]
    pub fn replace_idles(&self, body: &WalkerBody) -> bool {
        self.able != Some(false) && body.lends(Channels::HANDS)
    }
}

/// A gesture under way; removing it ends it ([`release_on_remove`]).
#[derive(Component, Clone, Debug)]
pub struct MannerismRun {
    pub id: RecordId,
    pub clip: String,
    channels: Channels,
    /// The engine yaw it faces.
    yaw: f32,
    animator: Entity,
    /// The clip that plays; none yet while the body turns, until this time.
    montage: Result<MontageId, f64>,
    blend_s: f32,
    settle: ClipSettle,
}

impl MannerismRun {
    /// Whether its clip plays (else the body still turns).
    #[must_use]
    pub const fn plays(&self) -> bool {
        self.montage.is_ok()
    }

    const fn ask(&self) -> Ask {
        Ask { strength: Strength::Borrow, needs: self.channels, keeps: Channels::NONE }
    }
}

const CHANNELS: [Channel; 5] = [Channel::Pose, Channel::HandL, Channel::HandR, Channel::Mouth, Channel::Gaze];

/// The parts that are an occupation, not a moment's interruption.
const WORK: [Part; 5] = [Part::Errand, Part::Hands, Part::Slot, Part::Lamp, Part::Activity];

fn occupied(body: &WalkerBody) -> bool {
    WORK.iter().any(|p| body.asked(*p).is_some_and(|a| a.needs != Channels::NONE))
}

/// What `m` has of the body (module docs).
fn channels_of(m: &Mannerism) -> Channels {
    m.channels.and(Channels::HANDS)
}

/// Whether a gesture may have `channels`: nobody moves or keeps one.
fn lent(body: &WalkerBody, channels: Channels) -> bool {
    body.lends(channels) && CHANNELS.iter().all(|c| !channels.has(*c) || body.driver(*c).is_none())
}

/// Whether the running gesture lost one of its channels.
fn cut(body: &WalkerBody, channels: Channels) -> bool {
    CHANNELS.iter().any(|c| channels.has(*c) && body.taken(Part::Gesture, *c).is_some())
}

/// The engine yaw (0 faces +Z) from `at` to `to`.
fn yaw_to(at: WorldPos, to: WorldPos) -> f32 {
    let d = at.delta_f32(to);
    d.x.atan2(d.z)
}

fn off_by(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    ((a - b + PI).rem_euclid(TAU) - PI).abs()
}

/// The world about the NPCs.
#[derive(SystemParam)]
pub(crate) struct About<'w, 's> {
    clock: Option<Res<'w, GameClock>>,
    ambient: Option<Res<'w, AiAmbient>>,
    shelters: Option<Res<'w, AmbientShelters>>,
    falling: Option<Res<'w, Falling>>,
    lights: Option<Res<'w, Lights>>,
    /// The lit landmarks: what, and where.
    landmarks: Local<'s, Vec<(String, WorldPos)>>,
    /// Whether they are to be gathered again ([`About::note_landmarks`]).
    landmarks_stale: Local<'s, bool>,
    ground: Ground<'w>,
    percept: Option<Res<'w, AiPerceptClock>>,
    perception: Option<Res<'w, AiPerceptionSettings>>,
    controller: Option<Res<'w, ControllerSettings>>,
    players: Query<'w, 's, (&'static ActionBody, Option<&'static Combatant>), With<PlayerBody>>,
    /// With `stats` and `sheets`, whether magic hides the player, as the heads that follow it read it.
    heads: Option<Res<'w, HeadTrackSettings>>,
    stats: Option<Res<'w, StatTableRes>>,
    sheets: Query<'w, 's, (&'static PlayerCharacter, &'static Stats)>,
    viewers: Query<'w, 's, &'static AiViewer>,
    cameras: Query<'w, 's, Entity, With<mw_game_core::exterior::ExteriorCamera>>,
    pos_of: WorldPosOf<'w, 's>,
}

impl About<'_, '_> {
    /// The player as somebody to notice, not `seen` yet.
    fn player(&self) -> Option<HeadCandidate> {
        let (body, fighter) = self.players.iter().next()?;
        let (invisibility, chameleon) = host_hidden_magnitudes(self.stats.as_deref(), self.sheets.iter());
        Some(HeadCandidate { feet: body.loco.position, dead: fallen(fighter), invisibility, chameleon, seen: false })
    }

    /// Where the world is seen from: the players' views, else the free camera.
    fn eyes(&self) -> Vec<WorldPos> {
        let eyes: Vec<WorldPos> = self.viewers.iter().map(|v| v.0.eye).collect();
        if eyes.is_empty() { self.cameras.iter().filter_map(|c| self.pos_of.get(c)).collect() } else { eyes }
    }

    /// Every tick: whether the landmarks changed, also while nobody is due.
    fn note_landmarks(&mut self, data: &Res<ObjectUseData>) {
        if self.lights.as_ref().is_some_and(|l| l.is_changed() || data.is_changed()) {
            *self.landmarks_stale = true;
        }
    }

    /// Before a look: gathers the landmarks if they changed since the last one.
    fn refresh_landmarks(&mut self, data: &ObjectUseData) {
        let Some(lights) = self.lights.as_ref().filter(|_| *self.landmarks_stale) else { return };
        let lit = lights.iter().filter(|(_, l)| l.state.lit);
        *self.landmarks = lit
            .filter_map(|(_, l)| Some((data.mannerisms().landmark(&l.def.id)?.to_owned(), WorldPos::from_f64(l.at.as_dvec3()))))
            .collect();
        *self.landmarks_stale = false;
    }

    /// The landmarks beside a body at `feet`, nearest first, with their places.
    fn near(&self, feet: WorldPos, height: f32) -> Vec<(String, f32, WorldPos)> {
        let mut near: Vec<_> = self
            .landmarks
            .iter()
            .map(|(what, at)| (what, feet.delta_f32(*at), *at))
            .filter(|(_, d, _)| d.y.abs() <= height)
            .map(|(what, d, at)| (what.clone(), d.with_y(0.0).length(), at))
            .collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near
    }

    /// Hour of the day, 0 to 24.
    fn hour(&self) -> f32 {
        let ms = self.ambient.as_ref().map_or(24 * sf_ids::clock::MS_PER_HOUR, |a| a.calendar().day_ms()).max(1);
        let Some(clock) = &self.clock else { return 12.0 };
        #[expect(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "a day's milliseconds as a share")]
        let share = ((clock.now.0 % ms) as f64 / ms as f64) as f32;
        share * 24.0
    }

    fn facts(&self, set: &MannerismSettings, asks_roof: bool, space: &ActorSpace, mover: &Mover) -> Facts {
        let outdoors = self.shelters.as_ref().is_some_and(|s| s.is_outdoors(&space.0));
        let feet = mover.loco.position;
        let falling = self.falling.as_deref().filter(|_| outdoors).map_or_else(Vec::new, |f| {
            f.0.iter().filter(|(_, s)| *s >= set.weather_on).map(|(id, _)| id.clone()).collect()
        });
        let covered = outdoors
            && asks_roof
            && roof_query(feet, mover.params.height, set.roof_m).is_some_and(|q| {
                let mut hit = [None];
                self.ground.probe().probe(&[q], &mut hit);
                hit[0].is_some()
            });
        Facts { outdoors, covered, hour: self.hour(), falling, ..Facts::default() }
    }
}

/// Everybody [`Body`] would give, without reading more than when they are due.
type Due = (Entity, &'static Mannerisms, Has<MannerismRun>);
type OnBody = (With<AiActor>, With<ActorSpace>, With<Mover>, With<Walker>, With<WalkerBody>);

/// Bodies [`drive_mannerisms`] looked at whole since the start: those due for a look or with a gesture under way.
#[derive(Resource, Default)]
pub(crate) struct MannerismLooks(pub(crate) u64);

type Body = (
    (Entity, &'static AiActor, &'static ActorSpace, &'static Mover, &'static Walker),
    (&'static mut WalkerBody, &'static mut Mannerisms, Option<&'static mut MannerismRun>, Option<&'static AiAwareness>),
    (Has<AiLogicalBody>, Has<Dormant>, Has<Held>, Has<AiPin>),
);

/// Every AI actor with a walker has its habits.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn attach(mut commands: Commands, clock: Option<Res<GameClock>>, fresh: Query<(Entity, &AiActor), (With<Mover>, With<Walker>, Without<Mannerisms>)>) {
    let at = clock.map_or(0, |c| c.now.0);
    for (e, actor) in &fresh {
        commands.entity(e).try_insert(Mannerisms::new(actor.0.0, at));
    }
}

/// `FixedUpdate`, the last host before the wander: ends, plays and starts the gestures (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)] // system parameters
pub(crate) fn drive_mannerisms(
    time: Res<Time>,
    mut looks: ResMut<MannerismLooks>,
    // Who is due this tick (kept for its room).
    mut due: Local<Vec<Entity>>,
    (rule, set, data): (Res<MannerismRule>, Res<MannerismSettings>, Res<ObjectUseData>),
    mut about: About,
    // The gestures begun of late: when, where and which clip.
    mut begun: Local<Vec<(f64, WorldPos, String)>>,
    mut commands: Commands,
    mut people: ParamSet<(Query<Due, OnBody>, Query<Body>)>,
    mut animators: Query<&mut Animator>,
) {
    let now = time.elapsed_secs_f64();
    about.note_landmarks(&data);
    due.clear();
    due.extend(people.p0().iter().filter(|(_, habits, runs)| *runs || now >= habits.check_s).map(|(e, ..)| e));
    if due.is_empty() {
        return;
    }
    looks.0 += due.len() as u64;
    let table = data.mannerisms();
    about.refresh_landmarks(&data);
    begun.retain(|(at, ..)| now - at < f64::from(set.apart_s));
    // Worked out when somebody is due for a look: most ticks nobody is.
    let about = &about;
    let (player, eyes) = (LazyCell::new(|| about.player()), LazyCell::new(|| about.eyes()));
    let rules = about.heads.as_ref().map(|h| h.rules).unwrap_or_default();
    let window = sight_window(about.percept.as_deref(), about.perception.as_deref());
    let stands_mps = about.controller.as_ref().map_or_else(|| ControllerSettings::default().idle_speed, |c| c.idle_speed);
    let (reach, asks_roof) = (table.glance_reach_m(), table.asks_roof());
    let mut bodies = people.p1();
    for &due in &*due {
        let Ok(((entity, actor, space, mover, walker), (mut body, mut habits, run, awareness), (logical, dormant, held, pinned))) = bodies.get_mut(due) else {
            continue;
        };
        let feet = mover.loco.position;
        let away = logical || dormant || held || pinned || !matches!(mover.loco.mode, MoverMode::Ground);
        let mut animator = mover.animator.and_then(|a| animators.get_mut(a).ok());
        if let Some(mut run) = run {
            let goes_on = rule.0 && !away && !cut(&body, run.channels) && step(&mut run, mover, animator.as_deref_mut(), &habits.person, &set, now);
            if !goes_on {
                habits.person.rest(now, &set.habits);
                commands.entity(entity).remove::<MannerismRun>();
            }
            continue;
        }
        // The first look is at once, the next ones apart from the others'.
        #[expect(clippy::cast_precision_loss, reason = "a byte")]
        let stagger = if habits.able.is_none() { (actor.0.0 & 0xff) as f64 / 256.0 } else { 1.0 };
        habits.check_s = now + f64::from(set.check_s) * stagger;
        let Some(animator) = animator.as_deref_mut() else { continue };
        habits.able = Some(rule.0 && table.rows().iter().any(|m| standing::has(animator, &m.clip)));
        if habits.able != Some(true) || away {
            continue;
        }
        let habits = &mut *habits;
        if occupied(&body) {
            habits.busy_since_s.get_or_insert(now);
            habits.person.rest(now, &set.habits);
            continue;
        }
        if habits.busy_since_s.take().is_some_and(|since| now - since >= f64::from(set.work_s)) {
            habits.worked_s = Some(now);
            habits.person.moment(now, &set.habits);
        }
        if !body.lends(Channels::HANDS) {
            // A hand is kept: the idles play, and once it is free a pause comes first.
            habits.person.rest(now, &set.habits);
            continue;
        }
        if body.driver(Channel::Mouth) == Some(Part::Greeting) {
            habits.glance_after_s = now + f64::from(set.glance_again_s);
            habits.person.rest(now, &set.habits);
        }
        let glance = (*player)
            .map(|p| HeadCandidate { seen: seen_player(awareness, window), ..p })
            .filter(|p| notices(p, &rules) && !engaged_with_player(awareness))
            .map(|p| (feet.delta_f32(p.feet).length(), p.feet));
        if now >= habits.glance_after_s && glance.is_some_and(|(m, _)| m <= reach) {
            habits.glance_after_s = now + f64::from(set.glance_again_s);
            habits.person.moment(now, &set.habits);
        }
        let stands = !walker.driver.is_walking() && mover.loco.motion.velocity.with_y(0.0).length() <= stands_mps;
        if !stands || mover.turning() || !lent(&body, Channels::POSE.and(Channels::HANDS)) || !eyes.iter().any(|e| e.delta_f32(feet).length() <= set.seen_m) {
            continue;
        }
        if !habits.person.due(now, &set.habits) {
            continue;
        }
        let near = about.near(feet, mover.params.height);
        #[expect(clippy::cast_possible_truncation, reason = "seconds since")]
        let since_work_s = habits.worked_s.map(|t| (now - t) as f32);
        let facts = Facts {
            near: near.iter().map(|(what, m, _)| (what.clone(), *m)).collect(),
            since_work_s,
            glance_m: glance.map(|(m, _)| m),
            ..about.facts(&set, asks_roof, space, mover)
        };
        let copies = |m: &Mannerism| begun.iter().any(|(_, at, clip)| *clip == m.clip && at.delta_f32(feet).length() <= set.apart_m);
        let free = standing::free(animator);
        let can = |m: &Mannerism| free && lent(&body, channels_of(m)) && standing::has(animator, &m.clip) && !copies(m);
        let Some(m) = habits.person.choose(table, &facts, can, &set.habits) else {
            habits.person.rest(now, &set.habits);
            continue;
        };
        let target = match &m.when.near {
            Some(n) => near.iter().find(|(what, ..)| *what == n.landmark).map(|(.., at)| *at),
            None => glance.filter(|_| m.when.glance_m.is_some()).map(|(_, at)| at),
        };
        let run = MannerismRun {
            id: m.id.clone(),
            clip: m.clip.clone(),
            channels: channels_of(m),
            yaw: target.map_or(mover.loco.motion.yaw, |at| yaw_to(feet, at)),
            animator: mover.animator.unwrap_or(entity),
            montage: Err(now + f64::from(set.turn_s)),
            blend_s: set.blend_s,
            settle: m.settle,
        };
        debug!("mannerism: {entity} {} ({facts:?})", run.id.as_str());
        begun.push((now, feet, run.clip.clone()));
        body.set(Part::Gesture, Some(run.ask()));
        commands.entity(entity).insert(run);
    }
}

/// Turns the body, then plays the clip; whether it goes on.
fn step(run: &mut MannerismRun, mover: &Mover, animator: Option<&mut Animator>, person: &Person, set: &MannerismSettings, now: f64) -> bool {
    let Some(animator) = animator else { return false };
    let until = match run.montage {
        Ok(id) => return standing::plays(animator, id),
        Err(until) => until,
    };
    if off_by(mover.loco.motion.yaw, run.yaw) > set.turn_deg.to_radians() {
        return now < until;
    }
    // The mover faces it; the drawn body still turns there by its clip, which ends by itself.
    if mover.turning() {
        return true;
    }
    let how = How { rate: person.pace(&set.habits), blend_s: set.blend_s, settle: run.settle, loops: false };
    match standing::play(animator, &run.clip, how) {
        Ok(id) => run.montage = Ok(id),
        Err(e) => {
            bevy_log::warn_once!("mannerism: {} did not start ({e})", run.clip);
            return false;
        }
    }
    true
}

/// After the corridor and the reactions' stands: the body stands and faces what the gesture is for.
#[allow(clippy::type_complexity)]
pub(crate) fn hold(mut bodies: Query<(&MannerismRun, &mut MoveIntent, Option<&mut Avoider>), (Without<Dormant>, Without<Held>)>) {
    for (run, mut intent, avoider) in &mut bodies {
        intent.0 = LocomotionIntent { desired_facing: Some(run.yaw), ..LocomotionIntent::IDLE };
        if let Some(mut avoider) = avoider {
            avoider.travel = Vec3::ZERO;
        }
    }
}

/// A fight, a death or a knockdown has the body: no gesture goes on.
pub(crate) fn body_lost(lost: On<BodyLost>, mut commands: Commands) {
    commands.entity(lost.entity).try_remove::<MannerismRun>();
}

/// A gesture that is over, cut or lost with its body leaves its clip and its channels; a clip somebody else began in the
/// slot plays on.
fn release_on_remove(removed: On<Remove<MannerismRun>>, mut runs: Query<(&MannerismRun, Option<&mut WalkerBody>)>, mut animators: Query<&mut Animator>) {
    let Ok((run, body)) = runs.get_mut(removed.entity) else { return };
    if let Some(mut body) = body {
        body.set(Part::Gesture, None);
    }
    let (Ok(id), Ok(mut animator)) = (run.montage, animators.get_mut(run.animator)) else { return };
    standing::stop(&mut animator, id, run.blend_s, run.settle);
}

/// Installs the switch, the numbers and the host (called by the walkers' drive setup). It runs once the records are there.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<MannerismRule>().init_resource::<Falling>().init_resource::<MannerismLooks>();
    let _ = app.add_tunable(&MANNERISMS).bind_resource(|r: &mut MannerismRule, v| r.0 = v);
    sf_interaction_bevy::mannerism::add_tunables(app);
    app.add_systems(
        FixedUpdate,
        (
            (
                attach.run_if(any_match_filter::<(With<AiActor>, With<Mover>, With<Walker>, Without<Mannerisms>)>),
                drive_mannerisms,
            )
                .chain().in_set(HostSystems::Gesture).run_if(resource_exists::<ObjectUseData>),
            hold.in_set(sf_ai_bevy::AiThinkSystems).in_set(ControllerSystems::Drive)
                .after(crate::reaction::ReactionSystems::Apply)
                .before(crate::greeting::GreetSystems::Hold)
                .run_if(any_with_component::<MannerismRun>),
        ),
    )
    .add_observer(release_on_remove);
}
