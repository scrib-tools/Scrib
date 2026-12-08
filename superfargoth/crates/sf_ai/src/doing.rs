//! LF-3: the directive of a `Do` window ([`DirectiveKind::Do`](crate::DirectiveKind::Do), [`DoNear`]): do something the
//! places around offer for an occasion, one thing after another, until the window ends. Pure, Bevy-free.
//!
//! The directive is pushed once per window ([`crate::reconcile`]) and carries what the actor is at ([`Doing`]), so the
//! choice is saved with the stack. [`step_do`] is the brain's part, called on the host's decide tick:
//!
//! - the body reported its activity over ([`DoReport`]): the choice is dropped. One that failed, or was done sooner than
//!   `repick_s` after it was chosen (there was nothing to do), rests in that area for `repick_s`;
//! - the body is in place ([`DoSays::InPlace`]): its stay is counted from then. Before, the choice lasts as long as the
//!   way may take ([`OfferWorld::way_ms`]) and the stay after it;
//! - its stay ran out, its offer closed or is gone: dropped too. A stay that ends on the same choice again goes on;
//! - nothing chosen while the directive is served: [`choose`] again. Nothing fits: the actor stays near the place (the
//!   window's fallback, [`DirectiveKind::stay_near`](crate::DirectiveKind::stay_near)) and looks again after `repick_s`.
//!
//! While something above it is served (a reaction, a quest) the choice waits, and is taken up again after it. The window's
//! end ends the directive (its limit) and the choice with it. The host performs what the served directive's `doing`
//! names, and leaves politely when that changes.
//!
//! **Out of view** (tier 0) nothing is chosen and nothing progresses yet: the directive behaves as its stay and keeps its
//! choice (the seam: [`LogicalTransitions::transition`](crate::LogicalTransitions::transition), its `Do` arm).

use serde::{Deserialize, Serialize};
use sf_ids::GameInstant;
use sf_records::RecordId;
use sf_world::Location;

use crate::directive::{DirectiveKind, DirectiveStack, Limit};
use crate::ids::DirectiveId;
use crate::place::{Crowd, Here, OfferWorld, Rest, Want, choose, leaves, sooner};

/// Do something the places within `radius` metres of `place` offer for `occasion` (module docs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoNear {
    pub place: Location,
    pub radius: f32,
    /// The window's occasion kind.
    pub occasion: String,
    /// Only this kind of thing ([`Want::what`]).
    pub what: Option<String>,
    /// What it is at (`None`: nothing yet, or nothing fits).
    pub doing: Option<Doing>,
    /// What is not chosen again for now.
    pub resting: Vec<Rest>,
    /// With nothing to do, when it looks again.
    pub look_at: GameInstant,
}

impl DoNear {
    /// Nothing chosen yet.
    #[must_use]
    pub fn new(place: Location, radius: f32, occasion: &str, what: Option<&str>) -> Self {
        let (occasion, what) = (occasion.to_owned(), what.map(str::to_owned));
        Self { place, radius, occasion, what, doing: None, resting: Vec::new(), look_at: GameInstant::ZERO }
    }
}

/// The offer an actor is at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doing {
    /// The place ([`crate::Area::id`]).
    pub area: RecordId,
    /// The offer's name in the place's kind.
    pub offer: String,
    /// What the body performs.
    pub activity: RecordId,
    /// When it was chosen.
    pub since: GameInstant,
    /// When the actor leaves it at the latest (`None`: when it is done).
    pub until: Option<GameInstant>,
}

/// What the body says about the activity of a directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoSays {
    /// It is where it performs it since `at` (again, after something else had the body).
    InPlace { at: GameInstant },
    /// Over by itself (not withdrawn, not pre-empted): its goal is reached.
    Done,
    /// It failed, or did not start.
    Failed,
}

/// The body reports on the activity of a directive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoReport {
    pub directive: DirectiveId,
    pub activity: RecordId,
    pub says: DoSays,
}

/// Why an actor is no longer at an offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoStop {
    /// Its goal is reached.
    Done,
    Failed,
    /// It stayed as long as it meant to, or until the offer's hours ended.
    Stayed,
    /// The offer is gone or its group was switched off.
    Closed,
}

/// What a [`step_do`] changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DoStep {
    pub ended: Option<(Doing, DoStop)>,
    pub began: Option<Doing>,
}

/// One decision of the actor whose `stack` it is (module docs), the stack already advanced to `now`. `repick_s` is
/// `ai.slots.repick_s` (game seconds). `crowd` follows the actor's choice, also when its directive is gone: step every
/// stack, in a fixed order (each sees the room the ones before it left).
pub fn step_do(
    stack: &mut DirectiveStack,
    here: Here<'_>,
    crowd: &mut Crowd,
    world: &mut dyn OfferWorld,
    now: GameInstant,
    repick_s: f32,
    report: Option<&DoReport>,
) -> DoStep {
    let mut out = DoStep::default();
    let actor = stack.actor();
    let later = GameInstant(now.0.saturating_add(ms(repick_s)));
    if let Some((r, DoSays::InPlace { at })) = report.map(|r| (r, r.says))
        && let ends = stack.get(r.directive).and_then(|d| ends(d.spec.limit))
        && let Some(x) = stack.do_mut(r.directive).and_then(|d| d.doing.as_mut()).filter(|x| x.activity == r.activity)
        && let Some(leave) = leaves(here, actor, x, now, at)
    {
        x.until = sooner(Some(leave), ends);
    }
    if let Some(r) = report.filter(|r| matches!(r.says, DoSays::Done | DoSays::Failed))
        && let Some(d) = stack.do_mut(r.directive)
        && let Some(doing) = d.doing.take_if(|x| x.activity == r.activity)
    {
        let nothing_to_do = now.0 < doing.since.0.saturating_add(ms(repick_s));
        let failed = r.says == DoSays::Failed;
        if failed || nothing_to_do {
            d.resting.push(Rest { area: doing.area.clone(), activity: doing.activity.clone(), until: later });
        }
        d.look_at = now;
        out.ended = Some((doing, if failed { DoStop::Failed } else { DoStop::Done }));
    }
    let served = stack.serving().map(|d| (d.id, d.spec.limit));
    if let Some((id, limit)) = served
        && let Some(d) = stack.do_mut(id)
    {
        let ends = ends(limit);
        d.resting.retain(|r| now < r.until);
        let stop = d.doing.as_ref().and_then(|x| stops(x, here, now));
        let old = if stop.is_some() { d.doing.take() } else { None };
        if d.doing.is_none() && (old.is_some() || now >= d.look_at) && ends.is_none_or(|e| now < e) {
            let want =
                Want { actor, place: &d.place, radius_m: d.radius, occasion: &d.occasion, what: d.what.as_deref(), now, resting: &d.resting };
            let mut next = choose(here, crowd, &want, world)
                .map(|c| Doing { area: c.area, offer: c.offer, activity: c.activity, since: now, until: sooner(c.until, ends) });
            match (&next, &old) {
                (Some(n), Some(o)) if n.area == o.area && n.offer == o.offer && n.activity == o.activity => {
                    d.doing = Some(Doing { until: n.until, ..o.clone() });
                    crowd.follow(actor, d.doing.as_ref());
                    return out;
                }
                (None, _) => d.look_at = later,
                _ => {}
            }
            if let Some(n) = next.as_mut()
                && let way @ 1.. = world.way_ms(&n.area, &n.activity)
            {
                let there = GameInstant(now.0.saturating_add(way));
                n.until = sooner(leaves(here, actor, n, now, there), ends);
            }
            d.doing.clone_from(&next);
            out.began = next;
        }
        if let (Some(o), Some(stop)) = (old, stop) {
            out.ended = Some((o, stop));
        }
    }
    crowd.follow(actor, doing_of(stack));
    out
}

/// When a directive with `limit` ends, if that is a time of day.
fn ends(limit: Option<Limit>) -> Option<GameInstant> {
    match limit {
        Some(Limit::Until(t)) => Some(t.instant()),
        _ => None,
    }
}

/// What the actor of `stack` is at, served or waiting under something else.
#[must_use]
pub fn doing_of(stack: &DirectiveStack) -> Option<&Doing> {
    stack.iter().find_map(|d| if let DirectiveKind::Do(d) = &d.spec.kind { d.doing.as_ref() } else { None })
}

impl Crowd {
    /// The crowd the stacks' choices make (after a load).
    pub fn of_stacks<'a>(stacks: impl IntoIterator<Item = &'a DirectiveStack>) -> Self {
        let mut out = Self::default();
        for s in stacks {
            out.follow(s.actor(), doing_of(s));
        }
        out
    }

    fn follow(&mut self, actor: sf_ids::ActorKey, doing: Option<&Doing>) {
        match doing {
            Some(d) if self.is_at(actor, &d.area, &d.offer, d.until) => {}
            Some(d) => self.join(actor, &d.area, &d.offer, d.until),
            None => self.leave(actor),
        }
    }
}

/// Why `doing` is over at `now`, if it is. An area the host has not named (yet) says nothing.
fn stops(doing: &Doing, here: Here<'_>, now: GameInstant) -> Option<DoStop> {
    if doing.until.is_some_and(|u| u <= now) {
        return Some(DoStop::Stayed);
    }
    let area = here.areas.get(&doing.area)?;
    let offer = here.kinds.offers(&area.kind).and_then(|o| o.get(&doing.offer));
    let open = offer.is_some_and(|o| o.activity == doing.activity && here.kinds.group_on(o, here.switches));
    (!open).then_some(DoStop::Closed)
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "seconds; negative and NaN read as 0")]
fn ms(seconds: f32) -> u64 {
    // tunables: const (maths: milliseconds per second)
    const MS_PER_S: f64 = 1000.0;
    (f64::from(seconds) * MS_PER_S) as u64
}
