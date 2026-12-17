//! Instant travel: a ride skipped at boarding (travel.md "Instant travel", steps 3-5 and 7).

use sf_ids::{ActorKey, GameInstant, PlayerId};

use crate::book::{Quote, QuoteCtx, TravelBook};
use crate::model::{Passenger, Pose, RideId};
use crate::ride::RideState;
use crate::rules::Refusal;

/// What the host does, in this order.
#[derive(Clone, Debug, PartialEq)]
pub enum TravelEffect {
    /// Always first.
    Pay { amount: i64 },
    /// Presentation, real time; gameplay never waits on it.
    FadeOut { secs: f32 },
    Teleport { to: Pose, with_followers: bool, followers: Vec<ActorKey>, ring_m: f32 },
    /// Sleeping skip: wake-ups and rest rules apply as for rest.
    SkipClock { ms: u64 },
    FadeIn { secs: f32 },
    Event(TravelEvent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelEventKind {
    Quoted,
    Departed,
    Arrived,
}

/// The "player is travelling" flag reads `Departed..Arrived`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TravelEvent {
    pub tick: u64,
    pub player: PlayerId,
    pub ride: RideId,
    pub kind: TravelEventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TravelPlan {
    /// Already `Arrived`: `s_m = length`, `arrive_at = now + cost.game_ms`.
    pub ride: RideState,
    pub effects: Vec<TravelEffect>,
    /// Emitted when the plan starts (the travelling flag turns on); `Arrived` is the last effect.
    pub departed: TravelEvent,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PlanError {
    #[error("refused: {0:?}")]
    Refused(Refusal),
    /// The row no longer matches a fresh quote (price, time, route or stop changed).
    #[error("the quote is stale")]
    Stale,
    #[error("the route or stop no longer exists")]
    Gone,
}

/// The host's request, at its tick.
pub struct PlanRequest<'a> {
    pub player: PlayerId,
    pub tick: u64,
    pub ride_id: RideId,
    /// The followers the adapter's query returned (hostile and stay-outside already dropped).
    pub followers: &'a [ActorKey],
}

/// Re-quotes `quote` now with the real follower count (a stale row is refused, never bought at an old
/// price), then plans the ride skipped at boarding.
pub fn plan_instant(
    book: &TravelBook,
    ctx: &QuoteCtx<'_>,
    quote: &Quote,
    req: &PlanRequest<'_>,
) -> Result<TravelPlan, PlanError> {
    let followers = u32::try_from(req.followers.len()).unwrap_or(u32::MAX);
    let fresh_ctx = QuoteCtx { followers, ..*ctx };
    let fresh = book.quote_route(&quote.from, quote.route, &fresh_ctx).ok_or(PlanError::Gone)?;
    if let Some(r) = fresh.refusal {
        return Err(PlanError::Refused(r));
    }
    if fresh.to != quote.to || fresh.cost != quote.cost || fresh.route != quote.route {
        return Err(PlanError::Stale);
    }
    let landing = book.landing(fresh.route).ok_or(PlanError::Gone)?.clone();
    let now: GameInstant = ctx.now;
    let mut passengers = vec![Passenger::Player(req.player)];
    passengers.extend(req.followers.iter().copied().map(Passenger::Actor));
    let mut ride = RideState::board(
        req.ride_id,
        fresh.network.clone(),
        (fresh.from.clone(), fresh.to.clone()),
        now,
        &fresh.cost,
        fresh.length_m,
        passengers,
    );
    ride.skip();
    let (effects, departed) = instant_effects(ctx, req, fresh.cost.gold, fresh.cost.game_ms, landing, true);
    Ok(TravelPlan { ride, effects, departed })
}

/// The effects of any instant move, in the spec's order: pay, fade out, teleport, clock skip, fade in,
/// arrived. Shared by rides and recall.
pub(crate) fn instant_effects(
    ctx: &QuoteCtx<'_>,
    req: &PlanRequest<'_>,
    amount: i64,
    game_ms: u64,
    landing: Pose,
    with_followers: bool,
) -> (Vec<TravelEffect>, TravelEvent) {
    let event = |kind| TravelEvent { tick: req.tick, player: req.player, ride: req.ride_id, kind };
    let followers = if with_followers { req.followers.to_vec() } else { Vec::new() };
    let effects = vec![
        TravelEffect::Pay { amount },
        TravelEffect::FadeOut { secs: ctx.params.fade_out_s },
        TravelEffect::Teleport { to: landing, with_followers, followers, ring_m: ctx.params.follow_ring_m },
        TravelEffect::SkipClock { ms: game_ms },
        TravelEffect::FadeIn { secs: ctx.params.fade_in_s },
        TravelEffect::Event(event(TravelEventKind::Arrived)),
    ];
    (effects, event(TravelEventKind::Departed))
}
