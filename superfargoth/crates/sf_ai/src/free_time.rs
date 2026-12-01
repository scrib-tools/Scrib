//! `AI27b`: the free-time pick (`docs/specs/ai-freetime.md` sections 2, 3 and 5). Pure,
//! Bevy-free, host-only.
//!
//! On an ambient key edge ([`AmbientChange`]), an actor's first serve or a promotion, the host
//! asks [`FreeTime::pick`] what the actor does with its free time, gates in order (Skyrim's
//! package stack: the first valid entry, decided on an event; utility scoring replaces the pick
//! when free time has real choices to weigh):
//!
//! 1. **Shelter**: bad weather (`storm || rain`), the adapter's [`AmbientRules::shelters`], the
//!    actor outdoors and not already covered, no shelter pair on its stack yet: the first that
//!    resolves of [`ShelterEnv`]'s home, public interior and covered spot ([`find_shelter`]).
//! 2. **Lamp round**: the dusk edge, the actor's [`AmbientRules::lamp_round`] holds lamps that are
//!    out, no round on its stack yet: one `Use(lamp)` per lamp, nearest-neighbour order from where
//!    it stands ([`round_order`]). `AI27g`: when the rules keep lamps dark by day
//!    ([`AmbientRules::lamps_dark_by_day`]), the dawn edge gives the round of its lamps that are
//!    lit ([`dawn_round_order`]); the host reads [`lamp_act`] at each lamp (put out by day).
//!
//! Both may pass at once (a lamplighter at a stormy dusk): [`FreeTime::apply`] pushes the round
//! first and the shelter pair over it, so the round is walked when the storm ends. Every push is
//! [`DirectiveSource::Ambient`] with no limit; the host ends them: [`end_shelter`] once both
//! weather keys are off, each actor at its own [`leave_at`] (people trickle out, nobody pops out
//! in a wave), [`end_round`] at the next night edge (dawn ends the dusk round, dusk the dawn one). Ambient directives are found by source and kind on the
//! stack ([`is_shelter`], [`is_round`]): no side map, so a load needs nothing extra.
//!
//! **Tier 0** ([`AmbientEnv`]): night edges (for lamplighters) and leave instants (for
//! shelterers) are window edges of a [`LogicalEnv`] wrapper, so a `fast_forward` over a dusk or
//! the end of a storm pushes and ends exactly what stepping it does. Weather edges are host
//! events, applied by the host at the end of a skip.

use sf_calendar::CalendarView;
use sf_ids::clock::MS_PER_MINUTE;
use sf_ids::{ActorKey, GameInstant};
use sf_rpg::GameTime;
use sf_world::{Location, PlacementId};

use crate::ambient::{AmbientChange, AmbientKeys, AmbientRules};
use crate::directive::{
    Directive, DirectiveDone, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, StackPolicy,
};
use crate::ids::DirectiveId;
use crate::logical::{LogicalEnv, RouteRef};
use crate::sight::actor_hash;

/// The pick's tunables (ai-freetime.md "Tunables"; the shell binds them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeTimeConfig {
    /// Radius of the stay at a shelter, metres (range 0-10).
    pub stay_radius_m: f32,
    /// Spread of leaving a shelter after the weather clears, game milliseconds (range 0-600 s).
    pub leave_jitter_ms: u64,
}

impl Default for FreeTimeConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.shelter.stay_radius_m in sf_ai_bevy, AI27c; Guess: a doorway's width)
            stay_radius_m: 1.5,
            // tunables: const (bound from ai.shelter.leave_jitter_s in sf_ai_bevy, AI27c; Guess: 10 game min, 20 s at 30x)
            leave_jitter_ms: 600_000,
        }
    }
}

/// Which kind of cover a shelter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShelterKind {
    /// The actor's home.
    Home,
    /// A public interior (a tavern, a temple, a guild hall).
    Public,
    /// A covered spot outdoors (an awning, an arch, a bridge).
    Covered,
}

/// Where an actor goes for cover.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelter {
    pub kind: ShelterKind,
    /// The target: a door front inside for an interior, the spot for a covered one.
    pub at: Location,
}

/// The host's shelter seam (ai-freetime.md section 3): what cover an actor standing at `at` has,
/// each answer already filtered by the adapter's limits (walk seconds, refused doors, spots
/// taken). Tier 0 casts no rays: `covered` and `covered_spot` answer `false` / `None` there.
pub trait ShelterEnv {
    /// Whether `at` is outdoors (indoors is sheltered).
    fn outdoors(&self, actor: ActorKey, at: &Location) -> bool;
    /// Whether the actor already stands under a roof (one upward ray).
    fn covered(&self, _actor: ActorKey, _at: &Location) -> bool {
        false
    }
    /// The actor's home, when it is worth the walk.
    fn home(&self, _actor: ActorKey, _at: &Location) -> Option<Location> {
        None
    }
    /// The nearest public interior worth the walk.
    fn public_interior(&self, _actor: ActorKey, _at: &Location) -> Option<Location> {
        None
    }
    /// The nearest covered spot outdoors nobody else took.
    fn covered_spot(&self, _actor: ActorKey, _at: &Location) -> Option<Location> {
        None
    }
}

/// The first cover that resolves, in order: home, public interior, covered spot; `None`: the
/// actor keeps its routine in the weather.
pub fn find_shelter(env: &dyn ShelterEnv, actor: ActorKey, at: &Location) -> Option<Shelter> {
    if let Some(home) = env.home(actor, at) {
        return Some(Shelter { kind: ShelterKind::Home, at: home });
    }
    if let Some(public) = env.public_interior(actor, at) {
        return Some(Shelter { kind: ShelterKind::Public, at: public });
    }
    env.covered_spot(actor, at).map(|spot| Shelter { kind: ShelterKind::Covered, at: spot })
}

/// The host's lamp seam (ai-freetime.md section 5).
pub trait LampEnv {
    /// Where the lamp is (`None`: unknown; it gets no directive).
    fn lamp_at(&self, id: PlacementId) -> Option<Location>;
    /// Whether the lamp is out (only those get a directive).
    fn lamp_out(&self, id: PlacementId) -> bool;
}

/// Straight-line metres between two locations; another worldspace is infinitely far.
fn distance(a: &Location, b: &Location) -> f64 {
    if a.worldspace == b.worldspace { a.pos.delta(b.pos).length() } else { f64::INFINITY }
}

/// The lamps of `lamps` that are out and placed, nearest-neighbour from `from`: the nearest
/// first, then the nearest to it, and so on; ties (and other worldspaces) by placement id.
/// Duplicates count once.
pub fn round_order(lamps: &[PlacementId], from: &Location, env: &dyn LampEnv) -> Vec<PlacementId> {
    order_where(lamps, from, env, true)
}

/// [`round_order`] over the lamps that are lit (the dawn round, `AI27g`).
pub fn dawn_round_order(lamps: &[PlacementId], from: &Location, env: &dyn LampEnv) -> Vec<PlacementId> {
    order_where(lamps, from, env, false)
}

/// What a lamplighter does at a lamp of its round (`AI27g`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampAct {
    /// Light it (the dusk round; every round when lamps are not dark by day).
    Light,
    /// Put it out (the dawn round of lamps dark by day).
    PutOut,
}

/// The act at a round's lamp at `at`: put out by day when `rules` keeps lamps dark by day, light
/// otherwise. Read at the lamp, not stored in the directive: every round edge ends the round
/// before it, so the clock tells which round a `Use` belongs to (a dusk round still walked after
/// dawn is ended at dawn).
#[must_use]
pub fn lamp_act(rules: &dyn AmbientRules, cal: &CalendarView, at: GameInstant) -> LampAct {
    if rules.lamps_dark_by_day() && !rules.night().is_night_at(cal, at) { LampAct::PutOut } else { LampAct::Light }
}

fn order_where(lamps: &[PlacementId], from: &Location, env: &dyn LampEnv, out: bool) -> Vec<PlacementId> {
    let mut left: Vec<(PlacementId, Location)> = lamps
        .iter()
        .filter(|id| env.lamp_out(**id) == out)
        .filter_map(|id| env.lamp_at(*id).map(|at| (*id, at)))
        .collect();
    left.sort_by_key(|(id, _)| *id);
    left.dedup_by_key(|(id, _)| *id);
    let mut here = from.clone();
    let mut order = Vec::with_capacity(left.len());
    while !left.is_empty() {
        // `min_by` keeps the first of equals: the lowest id, as `left` is sorted by id.
        let next = (0..left.len())
            .min_by(|&a, &b| distance(&here, &left[a].1).total_cmp(&distance(&here, &left[b].1)))
            .unwrap_or(0);
        let (id, at) = left.remove(next);
        order.push(id);
        here = at;
    }
    order
}

/// What one pick decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FreeTimePick {
    /// Go for cover (gate 1).
    pub shelter: Option<Shelter>,
    /// Walk these lamps, in this order (gate 2): light them at dusk, put them out at dawn ([`lamp_act`]).
    pub round: Vec<PlacementId>,
}

impl FreeTimePick {
    /// Nothing to push: the stack serves what it served.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.shelter.is_none() && self.round.is_empty()
    }
}

/// A shelter directive: `Ambient` `GoTo` or `StayNear`.
#[must_use]
pub fn is_shelter(d: &Directive) -> bool {
    d.spec.source == DirectiveSource::Ambient
        && matches!(d.spec.kind, DirectiveKind::GoTo(_) | DirectiveKind::StayNear { .. })
}

/// A lamp-round directive: `Ambient` `Use`.
#[must_use]
pub fn is_round(d: &Directive) -> bool {
    d.spec.source == DirectiveSource::Ambient && matches!(d.spec.kind, DirectiveKind::Use(_))
}

/// When `actor` leaves its shelter after the weather cleared at `off_at`: the start of the minute
/// after `off_at + hash(actor) mod jitter` (deterministic; on a minute, as tier 0 steps them; always
/// strictly after `off_at`, so a tier-0 step from the clear instant meets it as an edge).
#[must_use]
pub fn leave_at(actor: ActorKey, off_at: GameInstant, cfg: &FreeTimeConfig) -> GameInstant {
    let jitter = if cfg.leave_jitter_ms == 0 { 0 } else { actor_hash(actor) % cfg.leave_jitter_ms };
    let t = off_at.plus(jitter);
    GameInstant(t.0 - t.0 % MS_PER_MINUTE + MS_PER_MINUTE)
}

/// Finishes (`Completed`) every shelter directive on `stack` at `now`; returns how many.
pub fn end_shelter<P: StackPolicy + ?Sized>(
    stack: &mut DirectiveStack,
    now: GameTime,
    policy: &P,
    events: &mut Vec<DirectiveDone>,
) -> usize {
    finish_where(stack, now, policy, events, is_shelter)
}

/// Finishes (`Completed`) every lamp-round directive on `stack` at `now` (dawn); returns how many.
pub fn end_round<P: StackPolicy + ?Sized>(
    stack: &mut DirectiveStack,
    now: GameTime,
    policy: &P,
    events: &mut Vec<DirectiveDone>,
) -> usize {
    finish_where(stack, now, policy, events, is_round)
}

fn finish_where<P: StackPolicy + ?Sized>(
    stack: &mut DirectiveStack,
    now: GameTime,
    policy: &P,
    events: &mut Vec<DirectiveDone>,
    pred: fn(&Directive) -> bool,
) -> usize {
    let ids: Vec<DirectiveId> = stack.iter().filter(|d| pred(d)).map(|d| d.id).collect();
    ids.into_iter().filter(|id| stack.finish(*id, now, policy, events)).count()
}

/// The pick and its seams, for one exterior worldspace.
#[derive(Clone, Copy)]
pub struct FreeTime<'a> {
    pub rules: &'a dyn AmbientRules,
    pub shelter: &'a dyn ShelterEnv,
    pub lamps: &'a dyn LampEnv,
    pub cfg: FreeTimeConfig,
}

impl FreeTime<'_> {
    /// What `actor`, standing at `pos` with `stack`, does under `keys`; `dusk`: the night key
    /// just turned on. Decides only: [`FreeTime::apply`] pushes.
    #[must_use]
    pub fn pick(&self, actor: ActorKey, pos: &Location, keys: AmbientKeys, dusk: bool, stack: &DirectiveStack) -> FreeTimePick {
        let shelter = (keys.sheltering()
            && !stack.iter().any(is_shelter)
            && self.rules.shelters(actor)
            && self.shelter.outdoors(actor, pos)
            && !self.shelter.covered(actor, pos))
        .then(|| find_shelter(self.shelter, actor, pos))
        .flatten();
        let round = if dusk && !stack.iter().any(is_round) {
            round_order(self.rules.lamp_round(actor), pos, self.lamps)
        } else {
            Vec::new()
        };
        FreeTimePick { shelter, round }
    }

    /// Pushes `pick` at `now`: the round's `Use` directives (the farthest first, so the nearest
    /// ends on top under a newest-first policy), then the shelter's `StayNear` and `GoTo` (served
    /// first). All `Ambient`, no limit. Returns the ids in push order.
    pub fn apply<P: StackPolicy + ?Sized>(
        &self,
        pick: &FreeTimePick,
        stack: &mut DirectiveStack,
        now: GameTime,
        policy: &P,
        events: &mut Vec<DirectiveDone>,
    ) -> Vec<DirectiveId> {
        let mut ids = Vec::new();
        for lamp in pick.round.iter().rev() {
            ids.push(stack.push(DirectiveSpec::new(DirectiveKind::Use(*lamp), DirectiveSource::Ambient), now, policy, events));
        }
        if let Some(s) = &pick.shelter {
            let stay = DirectiveKind::StayNear { home: s.at.clone(), radius: self.cfg.stay_radius_m };
            ids.push(stack.push(DirectiveSpec::new(stay, DirectiveSource::Ambient), now, policy, events));
            let go = DirectiveKind::GoTo(s.at.clone());
            ids.push(stack.push(DirectiveSpec::new(go, DirectiveSource::Ambient), now, policy, events));
        }
        ids
    }

    /// A key edge for one actor at `now`: a night edge ends its round (dusk's at dawn, dawn's at
    /// dusk), then the pick under `keys` (dusk when the night key turned on; at dawn, rules that
    /// keep lamps dark by day give the round of its lit lamps, [`dawn_round_order`]) is pushed.
    /// The end of a shelter waits for [`leave_at`] (the host calls [`end_shelter`]). Returns the
    /// pick.
    #[expect(clippy::too_many_arguments, reason = "one edge: who, where, which keys, the stack and its policy")]
    pub fn on_change<P: StackPolicy + ?Sized>(
        &self,
        actor: ActorKey,
        pos: &Location,
        keys: AmbientKeys,
        change: AmbientChange,
        stack: &mut DirectiveStack,
        now: GameTime,
        policy: &P,
        events: &mut Vec<DirectiveDone>,
    ) -> FreeTimePick {
        if change.night.is_some() {
            end_round(stack, now, policy, events);
        }
        let mut pick = self.pick(actor, pos, keys, change.night == Some(true), stack);
        if change.night == Some(false) && self.rules.lamps_dark_by_day() && !stack.iter().any(is_round) {
            pick.round = dawn_round_order(self.rules.lamp_round(actor), pos, self.lamps);
        }
        self.apply(&pick, stack, now, policy, events);
        pick
    }
}

/// The host's tier-0 [`LogicalEnv`] with the free-time edges added: a lamplighter's dusk and
/// dawn ([`NightEdges::next_edge`](crate::NightEdges::next_edge)) and a shelterer's
/// [`leave_at`] after `shelter_off_at` are window edges; at one, [`FreeTime::on_change`] or
/// [`end_shelter`] runs. `inner`'s own edges (schedules) still fire, first. Everything else is
/// `inner`'s.
#[derive(Clone, Copy)]
pub struct AmbientEnv<'a> {
    pub inner: &'a dyn LogicalEnv,
    pub free: FreeTime<'a>,
    pub cal: &'a CalendarView,
    /// The weather keys now (host-written; `night` is recomputed at each edge).
    pub keys: AmbientKeys,
    /// When the shelter key last turned off (`None` while it is on, or before any storm).
    pub shelter_off_at: Option<GameInstant>,
}

impl AmbientEnv<'_> {
    fn night_edge(&self, actor: ActorKey, after: GameInstant) -> Option<GameInstant> {
        if self.free.rules.lamp_round(actor).is_empty() {
            return None;
        }
        self.free.rules.night().next_edge(self.cal, after)
    }

    fn leave_edge(&self, actor: ActorKey, after: GameInstant) -> Option<GameInstant> {
        let off = self.shelter_off_at.filter(|_| !self.keys.sheltering() && self.free.rules.shelters(actor))?;
        Some(leave_at(actor, off, &self.free.cfg)).filter(|l| *l > after)
    }
}

impl LogicalEnv for AmbientEnv<'_> {
    fn route(&self, actor: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        self.inner.route(actor, from, to)
    }

    fn point_on(&self, actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        self.inner.point_on(actor, route, progress_m)
    }

    fn placement(&self, id: PlacementId) -> Option<Location> {
        self.inner.placement(id)
    }

    fn use_arrived(&self, actor: ActorKey, id: PlacementId, source: DirectiveSource) -> bool {
        self.inner.use_arrived(actor, id, source)
    }

    fn actor_position(&self, actor: ActorKey, at: GameInstant) -> Option<Location> {
        self.inner.actor_position(actor, at)
    }

    fn next_window_edge(&self, actor: ActorKey, after: GameInstant) -> Option<GameInstant> {
        [self.inner.next_window_edge(actor, after), self.night_edge(actor, after), self.leave_edge(actor, after)]
            .into_iter()
            .flatten()
            .min()
    }

    fn on_window_edge(
        &self,
        actor: ActorKey,
        at: GameTime,
        pos: &Location,
        stack: &mut DirectiveStack,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
    ) {
        let t = at.instant();
        let before = GameInstant(t.0.saturating_sub(1));
        if self.inner.next_window_edge(actor, before) == Some(t) {
            self.inner.on_window_edge(actor, at, pos, stack, policy, events);
        }
        if self.leave_edge(actor, before) == Some(t) {
            end_shelter(stack, at, policy, events);
        }
        if self.night_edge(actor, before) == Some(t) {
            let night = self.free.rules.night().is_night_at(self.cal, t);
            let keys = AmbientKeys { night, ..self.keys };
            let change = AmbientChange { shelter: None, night: Some(night) };
            self.free.on_change(actor, pos, keys, change, stack, at, policy, events);
        }
    }
}
