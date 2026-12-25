//! The lamplighter's round in the game (`AI27e`, `superfargoth/docs/specs/ai-freetime.md` section 5):
//! the walker host of a free-time [`DirectiveKind::Use`] (source [`DirectiveSource::Ambient`]: the
//! lamp round is the only free-time `Use`), at every tier.
//!
//! - **[`GameLamps`]**, the `LampEnv` of the free-time edges and tier 0's placement lookup: a lamp
//!   is a registered light of the interaction shell ([`Lights`]: the resident objects of the active
//!   worldspace), at its object's origin (the post's foot, where the walk goes) in the active
//!   worldspace ([`ActiveWorldspace`]; `None` = the exterior); it is out when its state is unlit.
//!   A lamp that is not registered (its cell not loaded) is unknown: the round gives it no
//!   directive.
//! - **Tiers 1-2** ([`drive_lamp_uses`], `FixedUpdate`, after the directive drive, before the
//!   wander, which it pauses while it walks: [`DirectiveDrive::owns`]): the actor walks to the
//!   navmesh point nearest the lamp's foot (`DEFAULT_EXTENT`, the slot host's on-navmesh test; a
//!   lantern hung over bare ground has none in that box, so then the point nearest the middle of a
//!   box under it, [`lamp_goal`], down to `ai.ambient.lamp_hang_max_m` below the light), and
//!   there (the corridor arrived, or the feet within `ai.exec.arrive_dist_m` of that point or of
//!   the foot) sends an `ActivateCommand` with **`verb: Some(VERB_RELIGHT)`**, never `None` (the
//!   light's default verb toggles, `sf_interaction_bevy::light`, so `None` would put out a lamp
//!   someone lit first), slotless, as its `InteractionUser` (given one if it has none: claim
//!   priority `priority_ambient`, the NPC tag). Validation refuses a relight on a lit lamp
//!   (`requires: none [LIT]`). Then the directive finishes (`Completed`), whatever the answer: a
//!   refused use (lit already, a gate) finishes it too. Not registered, in another worldspace, no
//!   corridor, no navmesh point near it, or a failed path: it finishes with no relight. A reaction
//!   owning the actor or a greeting holding it pauses the walk; it restarts from where they hand
//!   back. Not saved: the directive is, and its next serve walks again.
//! - **Tier 0** (`crate::logical`): the step's env resolves a `Use` placement through
//!   [`GameLamps`] and answers the arrival hook (`LogicalEnv::use_arrived`): a free-time `Use`
//!   finishes at its arrival minute, inside the step, so a fast-forward walks the whole round as
//!   playing it out does; its relight ([`TierZeroRelights`]) goes out after the step, the same
//!   command as tiers 1-2 with no `InteractionUser` entity behind it (`LightChanged` carries the
//!   key as culprit only through an entity's user, so tier 0's is `None`). A free-time `Use` tier 0
//!   cannot walk (its lamp left the index, no route: the state holds with no route) finishes before
//!   the step with no relight ([`finish_unwalkable`]), and the actor is woken to take its next
//!   directive. Gap (spec section 5): an unloaded lamp keeps its saved state.
//! - **Dark by day** (`AI27g`): when the free-time rules keep lamps dark by day, the dawn round's
//!   uses send **`VERB_SNUFF`** instead: the act is read from the clock at the lamp ([`act_now`],
//!   `sf_ai::lamp_act`; tier 0 at the step's end), never stored, as each night edge ends the round
//!   before it. A snuff on a lamp already out is refused and finishes the use like a refused relight.

use std::cell::{LazyCell, RefCell};

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_ai::{ActivityRef, DirectiveDone, DirectiveId, DirectiveKind, DirectiveSource, DirectiveStack, GameTime, LampAct, LampEnv, StackPolicy};
use sf_ai_bevy::{AiActor, AiAmbient, AiDirectives, AiExecSettings, AiLogicalBody, AiTierZero};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::performer::{Channel, Channels};
use sf_interaction_bevy::sf_interaction::{UserKey, VERB_RELIGHT, VERB_SNUFF};
use sf_interaction_bevy::{ActivateCommand, InteractionSettings, InteractionUser, Lights};
use sf_nav::DEFAULT_EXTENT;
use sf_nav_bevy::{NavCorridor, NavMeshes, NavQueries};
use sf_script::Handle;
use sf_sky_bevy::GameClock;
use sf_world::{Location, PlacementId, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::directive_drive::{DirectiveDrive, follow_renewals};
use crate::directives::{AiPackageExtras, Renewing};
use sf_people_bevy::performer::{Part, WalkerBody, ask_for, displace};
use crate::script_ai::{AiRuns, Served, record_runs};
use sf_people_bevy::slot_use::{npc_tags, priority_of};
use crate::walkers::{ActorSpace, Walker, clear_corridor_goal};

/// `ai.ambient.lamp_hang_max_m`: [`LampSettings::hang_max_m`].
pub const LAMP_HANG_MAX_M: Def<f32> = def!(float "ai.ambient.lamp_hang_max_m" = 8.0)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("How far below a street lamp the lamplighter looks for ground to stand on (a lantern hung high on a post or wall)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.rules.ai.lamps_dark_by_day` (`AI27g`): street lamps are dark by day, the lamplighter's dawn
/// round puts them out (`sf_ai::AmbientRules::lamps_dark_by_day`). Off = the dusk round only relights
/// what is out, lamps lit all day as in vanilla (the Classic preset turns it off). Registered and read
/// by the game's free-time rules (`mw_exterior_bevy::ai_ambient`), which rebuild on a change.
pub const LAMPS_DARK_BY_DAY: Def<bool> = def!(bool "mw.rules.ai.lamps_dark_by_day" = true)
    .help("Town street lamps are dark by day: the lamplighter puts them out at dawn and lights them at dusk; off = lit all day as in vanilla (Classic)")
    .source(Source::Owner("owner Q1 2026-12-01: yes in Modern, exterior street lamps only, Classic always lit; ai-freetime.md section 5"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The lamp round's tunables (the game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&LAMP_HANG_MAX_M, &LAMPS_DARK_BY_DAY];

/// The lamp walk's settings, bound from [`LAMP_HANG_MAX_M`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LampSettings {
    pub hang_max_m: f32,
}

impl Default for LampSettings {
    fn default() -> Self {
        Self { hang_max_m: LAMP_HANG_MAX_M.default_value() }
    }
}

/// [`LampSettings`] and its tunable (`crate::logical::add`).
pub(crate) fn add(app: &mut bevy_app::App) {
    app.init_resource::<LampSettings>();
    let _ = app.add_tunable(&LAMP_HANG_MAX_M).bind_resource(|s: &mut LampSettings, v| s.hang_max_m = v);
}

/// The navmesh point a lamp walk goes to (module docs): the nearest in the on-navmesh box
/// around the lamp's foot, else, for a lamp hung higher than that box reaches, the one nearest
/// the middle of the box from the foot down `hang_max_m` (as wide as the first).
pub fn lamp_goal(mesh: &dyn sf_nav::NavBackend, foot: &Location, class: sf_nav::AgentClassId, filter: &sf_nav::QueryFilter, hang_max_m: f32) -> Option<Vec3> {
    let near = mesh.nearest(foot, class, DEFAULT_EXTENT, filter).or_else(|| {
        let half = hang_max_m.max(0.0) * 0.5;
        if half <= DEFAULT_EXTENT.y * 0.5 {
            return None;
        }
        let mut under = foot.clone();
        under.pos = under.pos.offset(Vec3::new(0.0, -half, 0.0));
        mesh.nearest(&under, class, DEFAULT_EXTENT.with_y(half), filter)
    })?;
    Some(near.loc.pos.to_f64().as_vec3())
}

/// The game's lamps: the interaction shell's registered lights in the active worldspace (module
/// docs).
pub struct GameLamps<'a> {
    lights: Option<&'a Lights>,
    worldspace: WorldspaceId,
}

impl<'a> GameLamps<'a> {
    /// Over `lights` (none: no lamp is known), in `active`'s worldspace (`None` = the exterior).
    #[must_use]
    pub fn new(lights: Option<&'a Lights>, active: Option<&ActiveWorldspace>) -> Self {
        let worldspace = active.and_then(|a| a.0.clone()).unwrap_or_else(mw_world::ids::exterior);
        Self { lights, worldspace }
    }

    /// The lamp's foot (its object's origin), world metres, when it is registered.
    fn foot(&self, id: PlacementId) -> Option<Vec3> {
        self.lights?.get(id).map(|l| l.object.translation)
    }

    /// Whether `id` is a registered lamp in `worldspace`.
    fn known_in(&self, id: PlacementId, worldspace: &WorldspaceId) -> bool {
        *worldspace == self.worldspace && self.foot(id).is_some()
    }
}

impl LampEnv for GameLamps<'_> {
    fn lamp_at(&self, id: PlacementId) -> Option<Location> {
        self.foot(id).map(|p| Location::new(self.worldspace.clone(), world_pos(p)))
    }

    fn lamp_out(&self, id: PlacementId) -> bool {
        self.lights.and_then(|l| l.get(id)).is_some_and(|l| !l.state.lit)
    }
}

fn world_pos(p: Vec3) -> WorldPos {
    WorldPos::from_f64(p.as_dvec3())
}

/// The act at a round's lamp now (`sf_ai::lamp_act`; no free-time rules: light, as before `AI27g`).
#[must_use]
pub fn act_now(ambient: Option<&AiAmbient>, now: GameInstant) -> LampAct {
    ambient.map_or(LampAct::Light, |a| sf_ai::lamp_act(a.rules(), a.calendar(), now))
}

/// The command of `actor` on `lamp` for `act` (module docs): relight, or snuff (`AI27g`'s dawn
/// round), never the toggling default verb.
fn lamp_command(actor: ActorKey, lamp: PlacementId, priority: u8, act: LampAct) -> ActivateCommand {
    ActivateCommand {
        user: UserKey::Actor(actor),
        actor: Handle(actor.0),
        target: lamp,
        verb: Some(match act {
            LampAct::Light => VERB_RELIGHT,
            LampAct::PutOut => VERB_SNUFF,
        }),
        slot: None,
        priority,
        tags: npc_tags().collect(),
    }
}

/// The free-time `Use` the stack serves: its id and placement.
fn lamp_use(stack: &DirectiveStack) -> Option<(DirectiveId, PlacementId)> {
    let d = stack.serving()?;
    match d.spec.kind {
        DirectiveKind::Use(id) if d.spec.source == DirectiveSource::Ambient => Some((d.id, id)),
        _ => None,
    }
}

/// What the lamp round did, at every tier (read by tests).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LampRoundStats {
    /// Relights sent (tiers 1-2 and tier 0).
    pub relights: u32,
    /// Snuffs sent (the dawn round of lamps dark by day, `AI27g`).
    pub snuffs: u32,
    /// Free-time uses finished with no relight (unknown lamp, no way there).
    pub skipped: u32,
}

impl LampRoundStats {
    fn count(&mut self, act: LampAct) {
        match act {
            LampAct::Light => self.relights += 1,
            LampAct::PutOut => self.snuffs += 1,
        }
    }
}

/// A tier 1-2 walker's walk to a lamp under its serving free-time `Use` (module docs). Not saved.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct WalkerLampUse {
    directive: DirectiveId,
    /// The navmesh point the walk goes to, once picked.
    goal: Option<Vec3>,
}

/// How a lamp walk's tick ends.
enum Step {
    Walking,
    /// At the lamp: relight (or snuff, by day), then finish.
    Relight,
    /// No way to it: finish with no relight.
    Skip,
}

/// `FixedUpdate`: tiers 1-2 walk their free-time `Use` to the lamp, relight and finish it (module
/// docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn drive_lamp_uses(
    clock: Option<Res<GameClock>>,
    mut store: ResMut<AiDirectives>,
    (lights, active, interact, exec): (Res<Lights>, Option<Res<ActiveWorldspace>>, Option<Res<InteractionSettings>>, Option<Res<AiExecSettings>>),
    (meshes, settings, ambient): (Option<Res<NavMeshes>>, Option<Res<LampSettings>>, Option<Res<AiAmbient>>),
    mut queries: Option<ResMut<NavQueries>>,
    runs: Option<ResMut<AiRuns>>,
    mut stats: ResMut<LampRoundStats>,
    mut activate: MessageWriter<ActivateCommand>,
    mut commands: Commands,
    mut actors: Query<(
        (Entity, &AiActor, &ActorSpace, &Mover, &mut DirectiveDrive, Option<&mut AiPackageExtras>),
        (Option<&mut NavCorridor>, Option<&WalkerLampUse>, Option<&InteractionUser>, Option<&mut Walker>),
        (&mut WalkerBody, Has<AiLogicalBody>, Has<Dormant>),
    )>,
) {
    let now = clock.map_or_else(GameTime::default, |c| GameTime::from(c.now));
    // Built for the first who has a lamp to do: on most ticks nobody has.
    let round = LazyCell::new(|| (GameLamps::new(Some(&lights), active.as_deref()), act_now(ambient.as_deref(), now.instant())));
    let arrive_m = exec.map_or(0.15, |e| e.config.arrive_dist_m);
    let hang_max_m = settings.map_or_else(|| LampSettings::default().hang_max_m, |s| s.hang_max_m);
    let priority = interact.as_deref().map(|s| priority_of(DirectiveSource::Ambient, s));
    let policy = Renewing::default();
    let mut events = Vec::new();
    let mut ran = Vec::new();
    for ((entity, actor, space, mover, mut drive, mut extras), (mut nav, use_, user, mut walker), (mut body, logical, dormant)) in
        &mut actors
    {
        let serving = if logical || dormant { None } else { store.get(actor.0).and_then(lamp_use) };
        let Some((id, lamp)) = serving else {
            if use_.is_some() {
                commands.entity(entity).remove::<WalkerLampUse>();
                if use_.is_some_and(|u| u.goal.is_some())
                    && !logical
                    && let Some(n) = nav.as_deref_mut()
                {
                    clear_corridor_goal(n, queries.as_deref_mut());
                }
            }
            ask_for(&mut body, Part::Lamp, None);
            continue;
        };
        let (lamps, act) = &*round;
        let mut walk = use_.copied().filter(|u| u.directive == id).unwrap_or(WalkerLampUse { directive: id, goal: None });
        if body.taken(Part::Lamp, Channel::Pose).is_some() {
            // Something above has the body; the walk restarts from where it hands back.
            ask_for(&mut body, Part::Lamp, None);
            walk.goal = None;
            if use_ != Some(&walk) {
                commands.entity(entity).insert(walk);
            }
            continue;
        }
        let feet = mover.loco.position.to_f64().as_vec3();
        let near = |p: Vec3| (p - feet).with_y(0.0).length() <= arrive_m;
        let step = match lamps.foot(lamp).filter(|_| lamps.known_in(lamp, &space.0)) {
            None => Step::Skip,
            Some(foot) if near(foot) || walk.goal.is_some_and(near) => Step::Relight,
            Some(foot) => match nav.as_deref_mut() {
                None => Step::Skip,
                Some(nav) => {
                    if walk.goal.is_none() {
                        let at = Location::new(space.0.clone(), world_pos(foot));
                        walk.goal = meshes.as_deref().and_then(|m| lamp_goal(m.0.as_ref(), &at, nav.class, &nav.filter, hang_max_m));
                        if let Some(goal) = walk.goal {
                            nav.set_goal(Location::new(space.0.clone(), world_pos(goal)));
                        }
                    }
                    if walk.goal.is_none() || nav.failed.is_some() {
                        Step::Skip
                    } else if nav.is_arrived() {
                        Step::Relight
                    } else {
                        Step::Walking
                    }
                }
            },
        };
        if let Step::Walking = step {
            ask_for(&mut body, Part::Lamp, Some(displace(Channels::POSE, Channels::NONE)));
            if let Some(w) = walker.as_deref_mut() {
                // The paused wander's held stand must not overwrite this walk.
                w.release_held_intent();
            }
            if use_ != Some(&walk) {
                commands.entity(entity).insert(walk);
            }
            continue;
        }
        if let Step::Relight = step
            && let Some(priority) = priority
        {
            if user.is_none() {
                commands.entity(entity).insert(InteractionUser {
                    user: UserKey::Actor(actor.0),
                    actor: Handle(actor.0.0),
                    priority,
                    tags: npc_tags().collect(),
                });
            }
            activate.write(lamp_command(actor.0, lamp, priority, *act));
            stats.count(*act);
        } else {
            stats.skipped += 1;
        }
        if let Some(n) = nav.as_deref_mut() {
            clear_corridor_goal(n, queries.as_deref_mut());
        }
        if use_.is_some() {
            commands.entity(entity).remove::<WalkerLampUse>();
        }
        ask_for(&mut body, Part::Lamp, None);
        let Some(stack) = store.get_mut(actor.0) else { continue };
        ran.push((actor.0, Served::of(stack)));
        stack.finish(id, now, &policy, &mut events);
        follow_renewals(&policy, Some(&mut drive), extras.as_mut(), stack);
    }
    if let Some(mut runs) = runs
        && !events.is_empty()
    {
        record_runs(&mut runs, &ran, &events);
    }
}

/// Tier 0's relights (module docs): the env's arrival hook notes them during the step, the host
/// sends them after it.
#[derive(Default)]
pub struct TierZeroRelights(RefCell<Vec<(ActorKey, PlacementId)>>);

impl TierZeroRelights {
    /// The arrival hook (`LogicalEnv::use_arrived`): a free-time `Use` finishes at its arrival, and
    /// its relight is noted when the lamp is known.
    pub fn arrived(&self, lamps: &GameLamps<'_>, actor: ActorKey, id: PlacementId, source: DirectiveSource) -> bool {
        if source != DirectiveSource::Ambient {
            return false;
        }
        if lamps.foot(id).is_some() {
            self.0.borrow_mut().push((actor, id));
        }
        true
    }

    /// Sends the noted uses as `act` (the act at the step's end, [`act_now`]; none without the
    /// interaction shell's settings: no claim priority).
    pub fn send(&self, interact: Option<&InteractionSettings>, out: &mut Messages<ActivateCommand>, stats: &mut LampRoundStats, act: LampAct) {
        let noted = std::mem::take(&mut *self.0.borrow_mut());
        let Some(priority) = interact.map(|s| priority_of(DirectiveSource::Ambient, s)) else {
            return;
        };
        for (actor, lamp) in noted {
            out.write(lamp_command(actor, lamp, priority, act));
            stats.count(act);
        }
    }
}

/// Before the tier-0 step: every free-time `Use` tier 0 holds with no route (its lamp unknown, no
/// route there) finishes with no relight, and its actor is woken (module docs).
pub(crate) fn finish_unwalkable(
    t0: &mut AiTierZero,
    now: GameInstant,
    policy: &dyn StackPolicy,
    stats: &mut LampRoundStats,
    events: &mut Vec<DirectiveDone>,
) {
    let (store, directives) = t0.parts_mut();
    let held: Vec<(ActorKey, DirectiveId)> = store
        .iter()
        .filter(|(_, s)| s.route.is_none() && matches!(s.activity, None | Some(ActivityRef::Use(_))))
        .filter_map(|(k, s)| {
            let (id, _) = directives.get(k).and_then(lamp_use)?;
            (s.directive == Some(id)).then_some((k, id))
        })
        .collect();
    for (k, id) in held {
        if let Some(stack) = directives.get_mut(k) {
            stack.finish(id, GameTime::from(now), policy, events);
            stats.skipped += 1;
        }
        store.wake(k);
    }
}
