//! Whether a player concerns every observer (crime roadmap `LW-AI1`; `docs/specs/crime.md`
//! "Jurisdictions, bounty and heat", "Commands and events"; ai.md "Who sight concerns", `MA4g`).
//!
//! The AI lane's sight climbs past Curious only when the observer has a concern about the target; a
//! target concerns everyone while crime says so. Crime's answer, per player ([`CrimeConcerns`],
//! [`CrimeHostSystems::Concern`], after the reports):
//!
//! - **Wanted**: the bounty of the jurisdiction the player stands in (`CrimeView::current`,
//!   `CrimeView::bounties`) is at least `crime.concern.wanted_from`. A bounty elsewhere concerns no
//!   one here (no bounty spreads, crime.md).
//! - **Caught offending**: an offence somebody saw ([`OffenceAssessed`] with `seen`) within the last
//!   `crime.concern.offending_s`. An unseen one concerns no one.
//!
//! Every change goes out as [`ConcernChanged`]; a change of `CrimeView::current` as
//! [`JurisdictionEntered`] (the spec's event, for the HUD and single-value readers). The game puts its
//! perception marker (`sf_ai_bevy::AiConcerning`) on the player's perceivable entity from
//! [`CrimeConcerns::concerning`]. Trespassing (Stage 4 zones) joins the same state later.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_crime::JurisdictionId;
use sf_ids::PlayerId;
use sf_interaction_bevy::InteractionTick;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::host::CrimeView;
use crate::reports::OffenceAssessed;
use crate::rest::LastIn;

const fn gp(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const WANTED_FROM: Def<f32> = gp(def!(float "crime.concern.wanted_from" = 1.0)
    .range(1.0, 100_000.0)
    .help("Bounty in the current jurisdiction at or above which the player concerns every observer (wanted)"));
pub const OFFENDING_S: Def<f32> = gp(def!(float "crime.concern.offending_s" = 20.0)
    .range(0.0, 300.0)
    .help("Sim seconds a seen offence keeps the player a concern to every observer (caught offending)"));

/// The concern tunables, bound by [`crate::CrimeHostPlugin`].
pub const CONCERN_TUNABLES: &[&dyn AnyDef] = &[&WANTED_FROM, &OFFENDING_S];

/// The values of [`CONCERN_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeConcernSettings {
    pub wanted_from: f32,
    pub offending_s: f32,
}

impl Default for CrimeConcernSettings {
    fn default() -> Self {
        Self { wanted_from: WANTED_FROM.default_value(), offending_s: OFFENDING_S.default_value() }
    }
}

/// One player's concern state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Concern {
    pub wanted: bool,
    /// The fixed tick until which a seen offence keeps the player a concern.
    pub offending_until: Option<u64>,
}

impl Concern {
    #[must_use]
    pub fn offending(&self, now: u64) -> bool {
        self.offending_until.is_some_and(|t| now < t)
    }

    #[must_use]
    pub fn concerning(&self, now: u64) -> bool {
        self.wanted || self.offending(now)
    }
}

/// Every player's concern state (module docs); not saved: rebuilt from the bounty each tick, and a
/// seen offence's window is seconds long.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeConcerns {
    players: BTreeMap<PlayerId, (Concern, bool)>,
    now: u64,
    /// Where each player was last.
    last: LastIn,
}

impl CrimeConcerns {
    /// Nobody concerns anybody, and `view`'s players and where they are is known: an update would change nothing.
    pub(crate) fn at_rest(&self, view: &CrimeView) -> bool {
        self.last == view.current
            && self.players.len() == view.players.len()
            && view.players.iter().all(|p| self.players.get(&p.id) == Some(&(Concern::default(), false)))
    }

    /// `player` concerns every observer now.
    #[must_use]
    pub fn concerning(&self, player: PlayerId) -> bool {
        self.players.get(&player).is_some_and(|(_, on)| *on)
    }

    #[must_use]
    pub fn get(&self, player: PlayerId) -> Option<Concern> {
        self.players.get(&player).map(|(c, _)| *c)
    }

    /// The tick of the last update (none while nobody is wanted or offends).
    #[must_use]
    pub fn now(&self) -> u64 {
        self.now
    }
}

/// A player started or stopped concerning every observer.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConcernChanged {
    pub player: PlayerId,
    pub concerning: bool,
}

/// A player's current jurisdiction changed (crime.md "Where the player is").
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct JurisdictionEntered {
    pub player: PlayerId,
    pub jurisdiction: JurisdictionId,
}

/// Updates [`CrimeConcerns`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn update_concerns(
    mut assessed: MessageReader<OffenceAssessed>,
    view: Res<CrimeView>,
    settings: Res<CrimeConcernSettings>,
    tick: Res<InteractionTick>,
    fixed: Option<Res<Time<Fixed>>>,
    mut concerns: ResMut<CrimeConcerns>,
    mut changed: MessageWriter<ConcernChanged>,
    mut entered: MessageWriter<JurisdictionEntered>,
) {
    let now = tick.0.0;
    // tunables: const (fallback: Bevy's default fixed rate, 64 Hz, when no fixed clock exists)
    let hz = fixed.map_or(64.0, |f| 1.0 / f.timestep().as_secs_f64().max(1e-6));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds in 0..300 at a fixed rate
    let window = (f64::from(settings.offending_s.max(0.0)) * hz).round() as u64;
    let concerns = &mut *concerns;
    concerns.now = now;
    let last = &mut concerns.last;
    for OffenceAssessed { attempt, assessment } in assessed.read() {
        if assessment.seen && window > 0 {
            let (c, _) = concerns.players.entry(attempt.offender).or_default();
            c.offending_until = Some(c.offending_until.unwrap_or(0).max(now + window));
        }
    }
    for (player, j) in &view.current {
        if last.get(player) != Some(j) {
            last.insert(*player, j.clone());
            entered.write(JurisdictionEntered { player: *player, jurisdiction: j.clone() });
        }
    }
    last.retain(|p, _| view.current.contains_key(p));
    for p in &view.players {
        concerns.players.entry(p.id).or_default();
    }
    concerns.players.retain(|id, (c, on)| view.player(*id).is_some() || c.offending(now) || *on);
    for (&player, (c, on)) in &mut concerns.players {
        let bounty = view.current.get(&player).and_then(|j| view.bounties.get(&(player, j.clone()))).copied().unwrap_or(0);
        #[allow(clippy::cast_precision_loss)] // bounties stay far below 2^24
        let wanted = bounty as f32 >= settings.wanted_from;
        c.wanted = wanted;
        if c.offending_until.is_some_and(|t| now >= t) {
            c.offending_until = None;
        }
        let now_on = c.concerning(now);
        if now_on != *on {
            *on = now_on;
            changed.write(ConcernChanged { player, concerning: now_on });
        }
    }
}
