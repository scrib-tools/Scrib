//! One fighter's cover in one fight: its states and when it leaves a place (docs/specs/ranged-cover.md "In the fight", "Leaving").

use sf_coords::WorldPos;
use sf_ids::ActorKey;

use super::{CoverConfig, CoverDef, CoverDesk, CoverPlace, die, flat_m};
use crate::perception::PerceptClock;
use crate::sight::{actor_hash, seconds_to_ticks};

/// How near its hide a fighter counts as there, m.
// tunables: const (a steer that slows toward its point ends about this near it)
const THERE_M: f32 = 0.35;

/// Looks in a row that see it in its hide, before it is found out.
// tunables: const (one look may catch somebody who just runs past)
const SEEN_LOOKS: u8 = 2;

/// What a fighter in a fight does about cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverPhase {
    /// Fights as without cover; it looks for a place again at this tick (`None`: not in this fight).
    Open(Option<u64>),
    /// Waits for a search, fighting as without cover.
    Seek,
    /// On its way to the hide.
    Go,
    Hidden,
    /// Beside the hide, to shoot.
    Out,
}

/// What it knows this tick.
#[allow(clippy::struct_excessive_bools)] // facts of one tick, each on its own
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverSeen {
    pub feet: WorldPos,
    pub foe: WorldPos,
    /// This tick's look at the hide ([`CoverRun::looks`]): whether the foe sees it there.
    pub hide_seen: Option<bool>,
    pub struck: bool,
    /// A shot is in the making.
    pub shooting: bool,
    /// The tick its last shot left.
    pub shot: Option<u64>,
    /// There is no way to the hide.
    pub no_way: bool,
    /// It has lost its foe: `foe` is where it last saw it. It looks for no place, and comes out of the one it has to look.
    pub lost: bool,
}

/// The place it has.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    place: CoverPlace,
    cost: f32,
    /// The tick it came to stand there; until then it is on its way.
    arrived: Option<u64>,
    /// It looks for a better one from this tick.
    stays: u64,
}

/// One fighter's cover in one fight (not saved: a load searches again).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverRun {
    who: ActorKey,
    seed: u64,
    style: CoverDef,
    phase: CoverPhase,
    /// The tick the phase began, and how long it lasts.
    since: u64,
    lasts: u64,
    held: Option<Held>,
    next_look: u64,
    seen: u8,
    /// Places it was driven out of in this fight.
    driven: u32,
    /// Dice thrown.
    thrown: u64,
}

impl CoverRun {
    /// A fight that begins at `now`: the style's chance says whether this fighter uses cover in it.
    #[must_use]
    pub fn new(who: ActorKey, style: CoverDef, now: u64) -> Self {
        let seed = actor_hash(who) ^ now;
        let gladly = die(seed, 0) < style.chance && style.moves > 0;
        let phase = CoverPhase::Open(gladly.then_some(now));
        Self { who, seed, style, phase, since: now, lasts: 0, held: None, next_look: 0, seen: 0, driven: 0, thrown: 0 }
    }

    #[must_use]
    pub fn phase(&self) -> CoverPhase {
        self.phase
    }

    #[must_use]
    pub fn place(&self) -> Option<CoverPlace> {
        self.held.map(|h| h.place)
    }

    /// The place and what it cost, for a search for a better one.
    #[must_use]
    pub fn held(&self) -> Option<(CoverPlace, f32)> {
        self.held.map(|h| (h.place, h.cost))
    }

    /// Where it wants to stand; `None`: where the fight wants it.
    #[must_use]
    pub fn goal(&self) -> Option<WorldPos> {
        let place = self.held?.place;
        match self.phase {
            CoverPhase::Go | CoverPhase::Hidden => Some(place.hide),
            CoverPhase::Out => Some(place.out),
            CoverPhase::Open(_) | CoverPhase::Seek => None,
        }
    }

    /// Whether it lets go of no shot now: on its way, and hidden while nobody sees it there.
    #[must_use]
    pub fn holds_fire(&self) -> bool {
        self.phase == CoverPhase::Go || (self.phase == CoverPhase::Hidden && self.seen == 0)
    }

    /// Whether this tick looks if the foe sees the hide.
    #[must_use]
    pub fn looks(&self, now: u64) -> bool {
        self.held.is_some() && now >= self.next_look
    }

    fn roll(&mut self, (from, to): (f32, f32), clock: PerceptClock) -> u64 {
        self.thrown += 1;
        u64::from(seconds_to_ticks(from + (to - from) * die(self.seed, self.thrown), clock.tick_s))
    }

    fn enter(&mut self, phase: CoverPhase, lasts: u64, clock: PerceptClock) {
        (self.phase, self.since, self.lasts) = (phase, clock.tick, lasts);
    }

    /// The desk's answer to a search ([`CoverDesk::tick`]).
    pub fn found(&mut self, answer: Option<(CoverPlace, f32)>, cfg: &CoverConfig, clock: PerceptClock) {
        let stays = clock.tick + self.roll(cfg.stay_s, clock);
        match (answer, &mut self.held) {
            (Some((place, cost)), held) => {
                *held = Some(Held { place, cost, arrived: None, stays });
                (self.seen, self.next_look) = (0, clock.tick + u64::from(seconds_to_ticks(cfg.recheck_s, clock.tick_s)));
                self.enter(CoverPhase::Go, u64::from(seconds_to_ticks(cfg.go_max_s, clock.tick_s)), clock);
            }
            // Nothing better: it keeps what it has.
            (None, Some(held)) => held.stays = stays,
            (None, None) => self.open(cfg, clock),
        }
    }

    fn open(&mut self, cfg: &CoverConfig, clock: PerceptClock) {
        self.enter(CoverPhase::Open(Some(clock.tick + u64::from(seconds_to_ticks(cfg.retry_s, clock.tick_s)))), 0, clock);
    }

    /// Out of its place; `close`: nobody takes it for a while.
    fn leave(&mut self, close: bool, cfg: &CoverConfig, clock: PerceptClock, desk: &mut CoverDesk) {
        if let Some(held) = self.held.take().filter(|_| close) {
            desk.book.close(held.place.hide, clock.tick + u64::from(seconds_to_ticks(cfg.closed_s, clock.tick_s)));
        }
        desk.drop_out(self.who);
        self.seen = 0;
    }

    /// One tick of its fight.
    pub fn step(&mut self, seen: &CoverSeen, cfg: &CoverConfig, clock: PerceptClock, desk: &mut CoverDesk) {
        let now = clock.tick;
        if let Some(by_foe) = seen.hide_seen {
            self.next_look = now + u64::from(seconds_to_ticks(cfg.recheck_s, clock.tick_s));
            self.seen = if by_foe { self.seen.saturating_add(1) } else { 0 };
        }
        let near = flat_m(seen.feet, seen.foe) < self.style.leave_m;
        if let Some(held) = self.held {
            let settled = held.arrived.is_some_and(|at| now >= at + u64::from(seconds_to_ticks(cfg.settle_s, clock.tick_s)));
            let found_out = self.seen >= SEEN_LOOKS || (seen.struck && self.phase == CoverPhase::Hidden);
            if held.arrived.is_some() && (near || (settled && found_out)) {
                self.leave(true, cfg, clock, desk);
                self.driven += 1;
                if self.driven >= self.style.moves {
                    self.enter(CoverPhase::Open(None), 0, clock);
                } else if near {
                    self.open(cfg, clock);
                } else {
                    self.enter(CoverPhase::Seek, 0, clock);
                }
            } else if held.arrived.is_none() {
                if seen.no_way || now >= self.since + self.lasts {
                    self.leave(true, cfg, clock, desk);
                    self.open(cfg, clock);
                } else if near || self.seen >= SEEN_LOOKS {
                    // Its foe moved: the place would hide it from nobody.
                    self.leave(false, cfg, clock, desk);
                    self.open(cfg, clock);
                }
            }
        }
        match self.phase {
            CoverPhase::Seek if seen.lost => {
                desk.drop_out(self.who);
                self.open(cfg, clock);
            }
            CoverPhase::Open(Some(at)) if now >= at && !near && !seen.lost => self.enter(CoverPhase::Seek, 0, clock),
            CoverPhase::Go => {
                if let Some(held) = self.held.as_mut().filter(|h| flat_m(h.place.hide, seen.feet) <= THERE_M) {
                    held.arrived = Some(now);
                    let lasts = self.roll(self.style.hidden_s, clock);
                    self.enter(CoverPhase::Hidden, lasts, clock);
                }
            }
            CoverPhase::Hidden if seen.lost || now >= self.since + self.lasts => {
                self.enter(CoverPhase::Out, u64::from(seconds_to_ticks(self.style.out_s, clock.tick_s)), clock);
                desk.unask(self.who);
            }
            CoverPhase::Out if !seen.shooting => {
                let stood = now >= self.since + u64::from(seconds_to_ticks(cfg.out_min_s, clock.tick_s));
                if stood && seen.lost {
                    // Nobody to hide from: it goes looking, and the place is as good as before.
                    self.leave(false, cfg, clock, desk);
                    self.open(cfg, clock);
                } else if now >= self.since + self.lasts || (stood && seen.shot.is_some_and(|t| t >= self.since)) {
                    let lasts = self.roll(self.style.hidden_s, clock);
                    self.enter(CoverPhase::Hidden, lasts, clock);
                }
            }
            _ => {}
        }
        let tired = self.phase == CoverPhase::Hidden && self.held.is_some_and(|h| now >= h.stays);
        if self.phase == CoverPhase::Seek || tired {
            desk.wants(self.who, now);
        }
    }
}
