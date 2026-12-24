//! Free time in the shell (slice `AI27c`, `docs/specs/ai-freetime.md` sections 1-2): the ambient
//! keys the host writes, the edge system that runs `sf_ai`'s free-time pick for actors with a body
//! (tiers 1-2), the weather edges of tier-0 actors, and the `ai.ambient.*` / `ai.shelter.*`
//! tunables.
//!
//! **Three checks.** Bevy: a resource and a fixed-tick set, nothing native for ambient routines.
//! Crates: none (big-brain and the utility crates decide per agent, not on world events;
//! ai-freetime.md "Industry comparison"). Industry: Skyrim's package stack re-evaluated on events,
//! KCD's and The Witcher 3's rain shelter (ai-freetime.md).
//!
//! - **Keys** ([`AiAmbient`], inserted by the game with its [`AmbientRules`] and calendar): the host
//!   writes one reading per tick ([`AiAmbient::read`]: storm and rain with hysteresis, night from
//!   the hour) and the instant the shelter key last turned off. Absent, nobody's free time changes.
//! - **Edges** ([`AiAmbientSystems::Edges`], after the schedule edges; the game's system calls
//!   [`AiAmbientTick::apply`] with its policy and its [`AmbientSeams`]): a tier 1-2 actor gets
//!   [`FreeTime::on_change`] on its first tick at tier 1-2 (spawn, promotion: the first serve)
//!   and on every key change; once the weather cleared, each one's shelter ends at its own
//!   [`leave_at`]. A tier-0 actor gets the weather changes only (with [`TierZeroShelter`]: no rays),
//!   its state woken; its night and leave edges are tier-0 events of
//!   [`crate::AiTierZero::step_ambient`].
//! - The first tick after [`AiAmbient`] appears applies no night change (a load at 22:00 is not a
//!   dusk); ambient directives already on the loaded stacks are kept (the pick never doubles
//!   them).
//!
//! Nothing here is saved: keys are recomputed, the cache is derived, directives are saved with
//! their stacks.

use std::collections::BTreeSet;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_ai::{
    ActorKey, AmbientChange, AmbientConfig, AmbientEnv, AmbientInput, AmbientKeys, AmbientRules, DirectiveDone, DirectiveStack,
    FreeTime, FreeTimeConfig, GameTime, LampEnv, LogicalEnv, ShelterEnv, StackPolicy, end_shelter, is_shelter, leave_at,
};
use sf_calendar::CalendarView;
use sf_controller_bevy::ControllerSystems;
use sf_ids::GameInstant;
use sf_ids::clock::MS_PER_MINUTE;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Type, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::Location;

use crate::AiDirectives;
use crate::AiPerceptionSystems;
use crate::logical::AiLogical;
use crate::schedule::{AiScheduleSystems, Members};

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata shared by every ambient tunable (host-authoritative, dev scope, live).
const fn gp<T: Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const STORM_ON: Def<f32> = gp(def!(float "ai.ambient.storm_on" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Storm strength at which people go for cover (ai-freetime.md 1; half-way into a storm)"));
pub const STORM_OFF: Def<f32> = gp(def!(float "ai.ambient.storm_off" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Storm strength below which the storm key turns off again (hysteresis)"));
pub const RAIN_ON: Def<f32> = gp(def!(float "ai.ambient.rain_on" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Rain strength at which people go for cover (KCD, The Witcher 3: rain, not snow)"));
pub const RAIN_OFF: Def<f32> = gp(def!(float "ai.ambient.rain_off" = 0.4)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Rain strength below which the rain key turns off again (hysteresis)"));
pub const STAY_RADIUS_M: Def<f32> = gp(def!(float "ai.shelter.stay_radius_m" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Radius of the stay at a shelter (a doorway's width)"));
pub const LEAVE_JITTER_S: Def<f32> = gp(def!(float "ai.shelter.leave_jitter_s" = 600.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Game seconds over which people leave cover once the weather clears (10 game min = 20 s at 30x)"));

/// The ambient tunables, bound by [`add_ambient_tunables`]. The covered-spot search
/// (`ai.shelter.cover_*`, `home_max_s`, `public_max_s`) belongs to the game's [`ShelterEnv`].
pub const AMBIENT_TUNABLES: &[&dyn AnyDef] = &[&STORM_ON, &STORM_OFF, &RAIN_ON, &RAIN_OFF, &STAY_RADIUS_M, &LEAVE_JITTER_S];

/// The ambient settings, bound from [`AMBIENT_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiAmbientSettings {
    pub keys: AmbientConfig,
    pub free: FreeTimeConfig,
}

/// Game seconds as the clock's milliseconds (negative and NaN read as 0; the registry keeps the
/// value in its range).
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "finite, >= 0, a few minutes")]
fn jitter_ms(s: f32) -> u64 {
    // tunables: const (maths: seconds to milliseconds)
    const MS_PER_S: f64 = 1000.0;
    if s.is_finite() && s > 0.0 { (f64::from(s) * MS_PER_S).round() as u64 } else { 0 }
}

impl Default for AiAmbientSettings {
    fn default() -> Self {
        Self {
            keys: AmbientConfig {
                storm_on: STORM_ON.default_value(),
                storm_off: STORM_OFF.default_value(),
                rain_on: RAIN_ON.default_value(),
                rain_off: RAIN_OFF.default_value(),
            },
            free: FreeTimeConfig {
                stay_radius_m: STAY_RADIUS_M.default_value(),
                leave_jitter_ms: jitter_ms(LEAVE_JITTER_S.default_value()),
            },
        }
    }
}

/// Registers [`AMBIENT_TUNABLES`] and binds them to [`AiAmbientSettings`].
pub fn add_ambient_tunables(app: &mut App) {
    let _ = app.add_tunable(&STORM_ON).bind_resource(|s: &mut AiAmbientSettings, v| s.keys.storm_on = v);
    let _ = app.add_tunable(&STORM_OFF).bind_resource(|s: &mut AiAmbientSettings, v| s.keys.storm_off = v);
    let _ = app.add_tunable(&RAIN_ON).bind_resource(|s: &mut AiAmbientSettings, v| s.keys.rain_on = v);
    let _ = app.add_tunable(&RAIN_OFF).bind_resource(|s: &mut AiAmbientSettings, v| s.keys.rain_off = v);
    let _ = app.add_tunable(&STAY_RADIUS_M).bind_resource(|s: &mut AiAmbientSettings, v| s.free.stay_radius_m = v);
    let _ = app.add_tunable(&LEAVE_JITTER_S).bind_resource(|s: &mut AiAmbientSettings, v| s.free.leave_jitter_ms = jitter_ms(v));
}

// --- Keys -------------------------------------------------------------------------------------

/// The game's seams for a pick: where cover is, where the lamps are and whether they are out.
#[derive(Clone, Copy)]
pub struct AmbientSeams<'a> {
    pub shelter: &'a dyn ShelterEnv,
    pub lamps: &'a dyn LampEnv,
}

/// A tier-0 actor's [`ShelterEnv`]: home and public interiors from the game's, no rays (not
/// covered, no covered spot; ai-freetime.md 3).
pub struct TierZeroShelter<'a>(pub &'a dyn ShelterEnv);

impl ShelterEnv for TierZeroShelter<'_> {
    fn outdoors(&self, actor: ActorKey, at: &Location) -> bool {
        self.0.outdoors(actor, at)
    }

    fn home(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        self.0.home(actor, at)
    }

    fn public_interior(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        self.0.public_interior(actor, at)
    }
}

/// The ambient keys of the exterior the player is in, and the rules that read them (module docs).
/// The game inserts it; replacing it is a rules change (the next tick applies no night change).
#[derive(Resource)]
pub struct AiAmbient {
    rules: Box<dyn AmbientRules>,
    cal: CalendarView,
    keys: Option<AmbientKeys>,
    shelter_off_at: Option<GameInstant>,
}

impl AiAmbient {
    pub fn new(rules: impl AmbientRules + 'static, cal: CalendarView) -> Self {
        Self { rules: Box::new(rules), cal, keys: None, shelter_off_at: None }
    }

    pub fn rules(&self) -> &dyn AmbientRules {
        self.rules.as_ref()
    }

    pub fn calendar(&self) -> &CalendarView {
        &self.cal
    }

    /// The keys of the last reading (`None` before the first).
    pub fn keys(&self) -> Option<AmbientKeys> {
        self.keys
    }

    /// When the shelter key last turned off (`None` while it is on, or before any bad weather).
    pub fn shelter_off_at(&self) -> Option<GameInstant> {
        self.shelter_off_at
    }

    /// The host's reading at `now`: the keys after `input` (hysteresis from the last reading);
    /// the shelter key turning off notes `now`, turning on clears it. Returns the new keys.
    pub fn read(&mut self, input: AmbientInput, cfg: &AmbientConfig, now: GameInstant) -> AmbientKeys {
        let night = self.rules.night();
        let before = self.keys;
        let after = before.map_or_else(|| AmbientKeys::first(input, cfg, &night), |k| k.update(input, cfg, &night));
        match after.change_from(&before.unwrap_or_default()).shelter {
            Some(false) => self.shelter_off_at = Some(now),
            Some(true) => self.shelter_off_at = None,
            None => {}
        }
        self.keys = Some(after);
        after
    }

    /// The pick over these rules and the game's seams.
    pub fn free<'a>(&'a self, shelter: &'a dyn ShelterEnv, lamps: &'a dyn LampEnv, cfg: FreeTimeConfig) -> FreeTime<'a> {
        FreeTime { rules: self.rules.as_ref(), shelter, lamps, cfg }
    }

    /// `inner` with the free-time edges as tier-0 events ([`AmbientEnv`]); pass a
    /// [`TierZeroShelter`].
    pub fn env<'a>(&'a self, inner: &'a dyn LogicalEnv, free: FreeTime<'a>) -> AmbientEnv<'a> {
        AmbientEnv { inner, free, cal: &self.cal, keys: self.keys.unwrap_or_default(), shelter_off_at: self.shelter_off_at }
    }
}

// --- Edges ------------------------------------------------------------------------------------

/// The fixed-tick set of the game's ambient edge system, after the schedule edges (a window
/// pushed this tick lands under a shelter pair), before [`AiPerceptionSystems::Sight`] (the game's
/// cover rays, [`crate::AiRays::host_cast`], are charged before sight's) and before
/// `ControllerSystems::Drive`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiAmbientSystems {
    /// The game's system calling [`AiAmbientTick::apply`].
    Edges,
}

/// What the edge system remembers: the keys it applied last and the tier 1-2 actors that had
/// their first pick. Derived, not saved.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiAmbientEdges {
    applied: Option<AmbientKeys>,
    seen: BTreeSet<ActorKey>,
    /// Who was stored where at the last walk of every stack (`None`: walk).
    members: Option<Members>,
    /// The actors that walk could not serve (no body yet, a stack ahead of the clock, a search cut short): asked each
    /// tick until they are.
    waiting: BTreeSet<ActorKey>,
    /// The end of bad weather, and the settings, after which a walk found every leave minute past.
    all_left: Option<(GameInstant, FreeTimeConfig)>,
    walks: u64,
}

impl AiAmbientEdges {
    /// How many ticks walked every stack so far (at rest none does).
    #[must_use]
    pub fn walks(&self) -> u64 {
        self.walks
    }

    /// The actors asked each tick until they can be served.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// What one [`apply_ambient_edges`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmbientEdgeStats {
    /// Picks that pushed something (a shelter pair, a round, or both).
    pub picked: usize,
    /// Actors whose shelter ended (their leave minute passed).
    pub left: usize,
    /// Tier-0 states woken (a weather push, or a leave edge to step).
    pub woken: usize,
}

/// Totals for `ai.stats`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiAmbientStats {
    pub picked: usize,
    pub left: usize,
    pub woken: usize,
}

/// One tick of free-time edges over `directives` (module docs). `pos_of`: where a tier 1-2 actor's
/// body stands (`None`: skipped this tick).
#[expect(clippy::too_many_arguments, reason = "the stores, the rules, the seams and the policy of one tick")]
pub fn apply_ambient_edges(
    edges: &mut AiAmbientEdges,
    directives: &mut AiDirectives,
    store: &mut AiLogical,
    ambient: Option<&AiAmbient>,
    cfg: FreeTimeConfig,
    seams: AmbientSeams<'_>,
    pos_of: &dyn Fn(ActorKey) -> Option<Location>,
    now: GameInstant,
    policy: &dyn StackPolicy,
    events: &mut Vec<DirectiveDone>,
) -> AmbientEdgeStats {
    apply_ambient_edges_noting(edges, directives, store, ambient, cfg, seams, pos_of, now, policy, events, &mut |_| {})
}

/// [`apply_ambient_edges`]; `note` gets each stack just before an edit (what it served, for the game's script reads): one
/// may come twice in a tick, the first time as it was, and one may then stay as it was.
///
/// **At rest** no stack is looked at: all are walked only when a key turned, a stack came, went or was replaced, somebody
/// entered or left tier 0, or people still leave their cover; else only those the last walk could not serve.
#[expect(clippy::too_many_arguments, reason = "the stores, the rules, the seams and the policy of one tick")]
pub fn apply_ambient_edges_noting(
    edges: &mut AiAmbientEdges,
    directives: &mut AiDirectives,
    store: &mut AiLogical,
    ambient: Option<&AiAmbient>,
    cfg: FreeTimeConfig,
    seams: AmbientSeams<'_>,
    pos_of: &dyn Fn(ActorKey) -> Option<Location>,
    now: GameInstant,
    policy: &dyn StackPolicy,
    events: &mut Vec<DirectiveDone>,
    note: &mut dyn FnMut(&DirectiveStack),
) -> AmbientEdgeStats {
    let mut out = AmbientEdgeStats::default();
    let Some((amb, keys)) = ambient.and_then(|a| a.keys().map(|k| (a, k))) else {
        *edges = AiAmbientEdges { walks: edges.walks, ..AiAmbientEdges::default() };
        return out;
    };
    let mut change = keys.change_from(&edges.applied.unwrap_or_default());
    if edges.applied.is_none() {
        change.night = None;
    }
    edges.applied = Some(keys);
    let minute = GameTime::from_instant(now);
    let free = amb.free(seams.shelter, seams.lamps, cfg);
    let tier0_shelter = TierZeroShelter(seams.shelter);
    let free0 = amb.free(&tier0_shelter, seams.lamps, cfg);
    let leave_from = amb.shelter_off_at().filter(|_| !keys.sheltering());

    let members = Some(Members::of(directives, store));
    let moved = edges.members != members;
    if moved {
        edges.all_left = None;
    }
    let leaves = leave_from.filter(|off| edges.all_left != Some((*off, cfg)));
    let every = moved || !change.is_none() || leaves.is_some();
    edges.members = members;
    let asked = std::mem::take(&mut edges.waiting);
    let mut serve = |stack: &mut DirectiveStack| {
        let key = stack.actor();
        if stack.clock() > minute {
            edges.waiting.insert(key);
            return;
        }
        if let Some(state) = store.get(key) {
            edges.seen.remove(&key);
            let Some(shelter) = change.shelter else { return };
            let pos = state.pos.clone();
            note(stack);
            let weather = AmbientChange { shelter: Some(shelter), night: None };
            let pick = free0.on_change(key, &pos, keys, weather, stack, minute, policy, events);
            out.picked += usize::from(!pick.is_none());
            let leave_edge = !shelter && stack.iter().any(is_shelter);
            if (!pick.is_none() || leave_edge) && store.wake(key) {
                out.woken += 1;
            }
            return;
        }
        let Some(pos) = pos_of(key) else {
            edges.waiting.insert(key);
            return;
        };
        let first = edges.seen.insert(key);
        if first || !change.is_none() {
            note(stack);
            let pick = free.on_change(key, &pos, keys, change, stack, minute, policy, events);
            out.picked += usize::from(!pick.is_none());
        }
        if leave_from.is_some_and(|off| leave_at(key, off, &cfg) <= now) && stack.iter().any(is_shelter) {
            note(stack);
            out.left += usize::from(end_shelter(stack, minute, policy, events) > 0);
        }
    };
    if every {
        directives.iter_mut().for_each(&mut serve);
        edges.walks += 1;
        // The last of them leaves on the minute after the whole jitter.
        if let Some(off) = leaves.filter(|off| off.plus(cfg.leave_jitter_ms).plus(MS_PER_MINUTE) <= now) {
            edges.all_left = Some((off, cfg));
        }
    } else {
        for key in asked {
            if let Some(stack) = directives.get_mut(key) {
                serve(stack);
            }
        }
    }
    if edges.seen.len() > directives.len() {
        edges.seen.retain(|k| directives.get(*k).is_some());
    }
    out
}

/// What the game's ambient edge system takes (module docs).
#[derive(SystemParam)]
pub struct AiAmbientTick<'w> {
    edges: ResMut<'w, AiAmbientEdges>,
    directives: ResMut<'w, AiDirectives>,
    store: ResMut<'w, AiLogical>,
    ambient: Option<Res<'w, AiAmbient>>,
    settings: Res<'w, AiAmbientSettings>,
    stats: ResMut<'w, AiAmbientStats>,
}

impl AiAmbientTick<'_> {
    /// The stacks (for what each serves before the tick).
    pub fn directives(&self) -> &AiDirectives {
        &self.directives
    }

    /// Whether the game inserted [`AiAmbient`].
    pub fn has_ambient(&self) -> bool {
        self.ambient.is_some()
    }

    /// `actor`'s next tick at tier 1-2 picks again as its first one: the game's shelter search
    /// waited for ray budget this tick (`AI27d2b`, ai-freetime.md "Tunables": picks past the tick's
    /// ray budget wait for the next tick).
    pub fn retry(&mut self, actor: ActorKey) {
        self.edges.seen.remove(&actor);
        self.edges.waiting.insert(actor);
    }

    /// [`apply_ambient_edges`] at `now` with the game's `policy` and seams, counted into
    /// [`AiAmbientStats`]; directive ends go to `events`.
    pub fn apply(
        &mut self,
        now: GameInstant,
        seams: AmbientSeams<'_>,
        pos_of: &dyn Fn(ActorKey) -> Option<Location>,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
    ) -> AmbientEdgeStats {
        self.apply_noting(now, seams, pos_of, policy, events, &mut |_| {})
    }

    /// [`Self::apply`] over [`apply_ambient_edges_noting`].
    pub fn apply_noting(
        &mut self,
        now: GameInstant,
        seams: AmbientSeams<'_>,
        pos_of: &dyn Fn(ActorKey) -> Option<Location>,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
        note: &mut dyn FnMut(&DirectiveStack),
    ) -> AmbientEdgeStats {
        if self.ambient.as_ref().is_some_and(DetectChanges::is_added) {
            self.edges.applied = None;
        }
        let s = apply_ambient_edges_noting(
            &mut self.edges,
            &mut self.directives,
            &mut self.store,
            self.ambient.as_deref(),
            self.settings.free,
            seams,
            pos_of,
            now,
            policy,
            events,
            note,
        );
        self.stats.picked += s.picked;
        self.stats.left += s.left;
        self.stats.woken += s.woken;
        s
    }
}

/// The `ai.stats` line of free time (printed only when the game inserted [`AiAmbient`]).
pub(crate) fn ambient_text(ambient: &AiAmbient, stats: AiAmbientStats) -> String {
    let on = |b: bool| if b { "on" } else { "off" };
    let keys = ambient.keys().map_or_else(
        || "no reading".to_owned(),
        |k| format!("storm {}, rain {}, night {}", on(k.storm), on(k.rain), on(k.night)),
    );
    format!("ambient: {keys}; {} picks, {} left cover, {} tier-0 woken", stats.picked, stats.left, stats.woken)
}

/// [`AiAmbientEdges`], [`AiAmbientSettings`], [`AiAmbientStats`], the tunables and the set
/// ([`crate::AiLogicalPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiAmbientEdges>()
        .init_resource::<AiAmbientSettings>()
        .init_resource::<AiAmbientStats>()
        .configure_sets(
            FixedUpdate,
            AiAmbientSystems::Edges
                .in_set(crate::AiThinkSystems)
                .after(AiScheduleSystems::Edges)
                .before(AiPerceptionSystems::Sight)
                .before(ControllerSystems::Drive),
        );
    add_ambient_tunables(app);
}
