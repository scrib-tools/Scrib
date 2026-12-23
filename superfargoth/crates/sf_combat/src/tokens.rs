//! Attack tokens (combat-npc.md "Tokens (C6a)"): Doom 2016's shape. Each target has a pool per
//! [`TokenKind`] with a small cap; a fighter asks for a token before it presses an attack and only
//! the holders attack, the rest circle. A full pool can be stolen from its worst uncommitted holder
//! by a requester placed better by a margin. View-independent: nothing reads the target's camera,
//! view mode or facing.
//!
//! - [`step`] runs once per fixed tick: timeouts, then releases, then requests sorted by
//!   `(target, kind, placement desc, requester id)`, so the same inputs in any order give the same
//!   book. Grants are visible the same tick.
//! - The caller reports an attack's start with [`TokenBook::commit`] (a committed holder is never
//!   robbed and never expires) and asks [`TokenBook::at_recovery`] at each move's recovery start
//!   whether the hold ends there (no chain continuation committed, or `max_chain` moves done).
//! - After any release the fighter waits `cooldown_s` before asking the same pool again (rotation).
//! - Host state, serde, never saved (rebuilt like AI plans).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, TICK_HZ, Tick};
use sf_tunables::{Def, Net, Source, Unit, def};
use smallvec::SmallVec;

pub const MELEE: Def<u32> = def!(count "combat.npc.tokens.melee" = 2)
    .range(1, 6)
    .unit(Unit::Count)
    .help("Fighters that may attack one target in melee at once (Normal difficulty)")
    .source(Source::Reference("Doom 2016 attack tokens (GDC), combat-npc.md"))
    .net(Net::Gameplay);
pub const RANGED: Def<u32> = def!(count "combat.npc.tokens.ranged" = 2)
    .range(0, 6)
    .unit(Unit::Count)
    .help("Fighters that may shoot or cast at one target at once")
    .net(Net::Gameplay);
pub const CHARGED: Def<u32> = def!(count "combat.npc.tokens.charged" = 1)
    .range(0, 3)
    .unit(Unit::Count)
    .help("Fighters that may lunge, leap or charge a heavy at one target at once")
    .net(Net::Gameplay);
pub const MAX_CHAIN: Def<u32> = def!(count "combat.npc.tokens.max_chain" = 3)
    .range(1, 6)
    .unit(Unit::Count)
    .help("Moves one token hold may chain before it is released at a recovery start")
    .net(Net::Gameplay);

pub const GRANT_TIMEOUT_S: Def<f32> = def!(float "combat.npc.tokens.grant_timeout_s" = 2.0)
    .range(0.5, 5.0)
    .unit(Unit::Seconds)
    .help("A granted token expires if its holder starts no attack within this time")
    .net(Net::Gameplay);
pub const HOLD_MAX_S: Def<f32> = def!(float "combat.npc.tokens.hold_max_s" = 6.0)
    .range(2.0, 15.0)
    .unit(Unit::Seconds)
    .help("A token is released after being held this long, chain or not")
    .net(Net::Gameplay);
pub const COOLDOWN_S: Def<f32> = def!(float "combat.npc.tokens.cooldown_s" = 0.8)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("After a release, the fighter waits this long before asking the same pool again")
    .net(Net::Gameplay);
pub const STEAL_MARGIN: Def<f32> = def!(float "combat.npc.tokens.steal_margin" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Placement a requester needs over the worst uncommitted holder to steal its token")
    .net(Net::Gameplay);
pub const W_DIST: Def<f32> = def!(float "combat.npc.tokens.w_dist" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Placement weight of being close to the target (inside the best move's reach)")
    .net(Net::Gameplay);
pub const W_WAIT: Def<f32> = def!(float "combat.npc.tokens.w_wait" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Placement weight of having waited for a token")
    .net(Net::Gameplay);
pub const W_COUNTER: Def<f32> = def!(float "combat.npc.tokens.w_counter" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Placement bonus of a counter-attack request (after a guarded, parried or dodged swing)")
    .net(Net::Gameplay);
pub const WAIT_CAP_S: Def<f32> = def!(float "combat.npc.tokens.wait_cap_s" = 4.0)
    .range(1.0, 10.0)
    .unit(Unit::Seconds)
    .help("Waiting longer than this adds no more placement")
    .net(Net::Gameplay);

/// The token tunables of `f32` type (`combat.npc.tokens.*`).
pub const TUNABLES: [&Def<f32>; 8] = [&GRANT_TIMEOUT_S, &HOLD_MAX_S, &COOLDOWN_S, &STEAL_MARGIN, &W_DIST, &W_WAIT, &W_COUNTER, &WAIT_CAP_S];
/// The token tunables that are counts.
pub const COUNTS: [&Def<u32>; 4] = [&MELEE, &RANGED, &CHARGED, &MAX_CHAIN];

/// What an attack needs a token for. Rows that need none (guard, dodge, step) name no kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TokenKind {
    Melee,
    Ranged,
    /// Lunges, leaps, charged heavies, big areas.
    Charged,
}

/// Pool sizes per kind (a difficulty row's `tokens`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCaps {
    pub melee: u8,
    pub ranged: u8,
    pub charged: u8,
}

impl TokenCaps {
    /// The cap of `kind`'s pools.
    #[must_use]
    pub fn of(&self, kind: TokenKind) -> u8 {
        match kind {
            TokenKind::Melee => self.melee,
            TokenKind::Ranged => self.ranged,
            TokenKind::Charged => self.charged,
        }
    }
}

/// The token numbers (module docs; tunables above).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TokenTuning {
    pub caps: TokenCaps,
    pub max_chain: u8,
    pub grant_timeout_s: f32,
    pub hold_max_s: f32,
    pub cooldown_s: f32,
    pub steal_margin: f32,
    pub w_dist: f32,
    pub w_wait: f32,
    pub w_counter: f32,
    pub wait_cap_s: f32,
}

impl Default for TokenTuning {
    fn default() -> Self {
        Self::from_values(Def::default_value, Def::default_value)
    }
}

impl TokenTuning {
    /// From tunable values (`read` for the `f32` ones, `count` for the counts).
    #[must_use]
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32, count: impl Fn(&Def<u32>) -> u32) -> Self {
        let small = |d: &Def<u32>| u8::try_from(count(d)).unwrap_or(u8::MAX);
        Self {
            caps: TokenCaps { melee: small(&MELEE), ranged: small(&RANGED), charged: small(&CHARGED) },
            max_chain: small(&MAX_CHAIN).max(1),
            grant_timeout_s: read(&GRANT_TIMEOUT_S),
            hold_max_s: read(&HOLD_MAX_S),
            cooldown_s: read(&COOLDOWN_S),
            steal_margin: read(&STEAL_MARGIN),
            w_dist: read(&W_DIST),
            w_wait: read(&W_WAIT),
            w_counter: read(&W_COUNTER),
            wait_cap_s: read(&WAIT_CAP_S),
        }
    }

    /// A requester's placement: `w_dist × clamp(1 - d / reach_max, 0, 1) + w_wait × min(waited_s /
    /// wait_cap_s, 1)`, plus `w_counter` for a counter. `d` is the centre distance to the target,
    /// `reach_max` the reach of its best legal move, `waited_s` the time since its last release or
    /// engagement.
    #[must_use]
    pub fn placement(&self, d: f32, reach_max: f32, waited_s: f32, counter: bool) -> f32 {
        let near = if reach_max > 0.0 { (1.0 - d / reach_max).clamp(0.0, 1.0) } else { 0.0 };
        let waited = if self.wait_cap_s > 0.0 { (waited_s / self.wait_cap_s).clamp(0.0, 1.0) } else { 1.0 };
        let score = self.w_dist * near + self.w_wait * waited + if counter { self.w_counter } else { 0.0 };
        if score.is_finite() { score } else { 0.0 }
    }
}

/// Whole ticks in `s` seconds (at least 0).
fn ticks(s: f32) -> u32 {
    // Saturating float-to-int cast: a negative or huge tunable clamps; `TICK_HZ` (60) is exact in f32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let t = (s * TICK_HZ as f32).round().max(0.0) as u32;
    t
}

/// One fighter holding a token.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Holder {
    pub who: CharacterId,
    /// The grant tick.
    pub since: Tick,
    /// Its attack started (never robbed, never expires).
    pub committed: bool,
    /// Attack moves started under this hold.
    pub moves: u8,
    /// Its placement when granted (what a thief must beat).
    pub placement: f32,
}

/// One target's pool of one kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenPool {
    pub cap: u8,
    /// In grant order.
    pub holders: SmallVec<[Holder; 4]>,
}

/// Every pool, and who waits before asking again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenBook {
    pub pools: BTreeMap<(CharacterId, TokenKind), TokenPool>,
    /// `(who, target, kind)` → the first tick it may ask again.
    pub cooldowns: BTreeMap<(CharacterId, CharacterId, TokenKind), Tick>,
}

/// A fighter asks for a token before an attack's press.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TokenRequest {
    pub who: CharacterId,
    pub target: CharacterId,
    pub kind: TokenKind,
    /// [`TokenTuning::placement`].
    pub placement: f32,
}

/// Why a hold ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReleaseReason {
    /// The move's recovery started with no chain continuation committed.
    Recovery,
    /// `max_chain` moves under one hold.
    ChainCap,
    /// Held past `hold_max_s`.
    HoldMax,
    /// A `Medium`+ reaction or a poise break.
    Reaction,
    Death,
    /// Another owner took the body: the physics layer, or whoever moves it over a link.
    Takeover,
    /// The target is lost or dead (its pools dropped).
    TargetLost,
}

/// What ends holds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TokenRelease {
    /// One hold.
    Hold { who: CharacterId, target: CharacterId, kind: TokenKind, reason: ReleaseReason },
    /// Every hold of a fighter (reaction, poise break, death, takeover).
    Fighter { who: CharacterId, reason: ReleaseReason },
    /// A target lost or dead: its pools are dropped.
    Target { target: CharacterId },
}

/// What happened to a fighter's token.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TokenEventKind {
    Granted,
    /// The pool is full and nobody could be robbed, or the fighter is cooling down.
    Denied,
    /// Its token went to `by`.
    Stolen { by: CharacterId },
    Released(ReleaseReason),
    /// No attack started within `grant_timeout_s`.
    Expired,
}

/// A token event, for the AI and the debug trace.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TokenEvent {
    pub who: CharacterId,
    pub target: CharacterId,
    pub kind: TokenKind,
    pub what: TokenEventKind,
}

/// The events of one [`step`].
pub type TokenEvents = SmallVec<[TokenEvent; 8]>;

impl TokenBook {
    /// Whether `who` holds a `kind` token on `target`.
    #[must_use]
    pub fn holds(&self, who: CharacterId, target: CharacterId, kind: TokenKind) -> bool {
        self.holder(who, target, kind).is_some()
    }

    /// `who`'s hold of a `kind` token on `target`.
    #[must_use]
    pub fn holder(&self, who: CharacterId, target: CharacterId, kind: TokenKind) -> Option<&Holder> {
        self.pools.get(&(target, kind))?.holders.iter().find(|h| h.who == who)
    }

    /// An attack move started under `who`'s hold: committed, one more move. False without a hold.
    pub fn commit(&mut self, who: CharacterId, target: CharacterId, kind: TokenKind) -> bool {
        let Some(h) = self.pools.get_mut(&(target, kind)).and_then(|p| p.holders.iter_mut().find(|h| h.who == who)) else {
            return false;
        };
        h.committed = true;
        h.moves = h.moves.saturating_add(1);
        true
    }

    /// At a move's recovery start: the release to send, if the hold ends there (no chain
    /// continuation committed: [`ReleaseReason::Recovery`]; `max_chain` moves done:
    /// [`ReleaseReason::ChainCap`]). `None`: kept through the chain, or no hold.
    #[must_use]
    pub fn at_recovery(&self, who: CharacterId, target: CharacterId, kind: TokenKind, chain_committed: bool, tuning: &TokenTuning) -> Option<TokenRelease> {
        let h = self.holder(who, target, kind)?;
        let reason = if !chain_committed {
            ReleaseReason::Recovery
        } else if h.moves >= tuning.max_chain {
            ReleaseReason::ChainCap
        } else {
            return None;
        };
        Some(TokenRelease::Hold { who, target, kind, reason })
    }

    /// Removes `who` from the pool `key`, starting its cooldown. Whether it held.
    fn drop_holder(&mut self, key: (CharacterId, TokenKind), who: CharacterId, until: Tick) -> bool {
        let Some(pool) = self.pools.get_mut(&key) else { return false };
        let Some(i) = pool.holders.iter().position(|h| h.who == who) else { return false };
        pool.holders.remove(i);
        self.cooldowns.insert((who, key.0, key.1), until);
        true
    }
}

/// One fixed tick of the book (module docs): expiries, releases, then requests in sorted order.
pub fn step(book: &mut TokenBook, tuning: &TokenTuning, requests: &[TokenRequest], releases: &[TokenRelease], tick: Tick) -> TokenEvents {
    let mut events = TokenEvents::new();
    let until = Tick(tick.0.saturating_add(ticks(tuning.cooldown_s)));
    let (grant_timeout, hold_max) = (ticks(tuning.grant_timeout_s), ticks(tuning.hold_max_s));

    // Cooldowns that ended; caps from the tuning (a live edit applies at once; holders over a lowered
    // cap keep their tokens).
    book.cooldowns.retain(|_, t| t.0 > tick.0);
    for (&(_, kind), pool) in &mut book.pools {
        pool.cap = tuning.caps.of(kind);
    }

    // Timeouts.
    let mut ended: Vec<((CharacterId, TokenKind), CharacterId, TokenEventKind)> = Vec::new();
    for (&key, pool) in &book.pools {
        for h in &pool.holders {
            let held = tick.0.saturating_sub(h.since.0);
            if !h.committed && held > grant_timeout {
                ended.push((key, h.who, TokenEventKind::Expired));
            } else if held > hold_max {
                ended.push((key, h.who, TokenEventKind::Released(ReleaseReason::HoldMax)));
            }
        }
    }

    // Releases.
    for release in releases {
        match *release {
            TokenRelease::Hold { who, target, kind, reason } => ended.push(((target, kind), who, TokenEventKind::Released(reason))),
            TokenRelease::Fighter { who, reason } => {
                for (&key, pool) in &book.pools {
                    if pool.holders.iter().any(|h| h.who == who) {
                        ended.push((key, who, TokenEventKind::Released(reason)));
                    }
                }
            }
            TokenRelease::Target { target } => {
                for (&key, pool) in book.pools.range((target, TokenKind::Melee)..=(target, TokenKind::Charged)) {
                    for h in &pool.holders {
                        ended.push((key, h.who, TokenEventKind::Released(ReleaseReason::TargetLost)));
                    }
                }
            }
        }
    }
    for (key, who, what) in ended {
        if book.drop_holder(key, who, until) {
            events.push(TokenEvent { who, target: key.0, kind: key.1, what });
        }
    }
    for release in releases {
        if let TokenRelease::Target { target } = *release {
            book.pools.retain(|&(t, _), _| t != target);
            book.cooldowns.retain(|&(_, t, _), _| t != target);
        }
    }

    // Requests, sorted: same inputs in any order → same book.
    let mut sorted: SmallVec<[TokenRequest; 8]> = requests.iter().copied().collect();
    sorted.sort_by(|a, b| {
        (a.target, a.kind).cmp(&(b.target, b.kind)).then(b.placement.total_cmp(&a.placement)).then(a.who.cmp(&b.who))
    });
    for r in &sorted {
        let key = (r.target, r.kind);
        if book.holds(r.who, r.target, r.kind) {
            continue;
        }
        let event = |what| TokenEvent { who: r.who, target: r.target, kind: r.kind, what };
        if book.cooldowns.contains_key(&(r.who, r.target, r.kind)) {
            events.push(event(TokenEventKind::Denied));
            continue;
        }
        let pool = book.pools.entry(key).or_insert_with(|| TokenPool { cap: tuning.caps.of(r.kind), holders: SmallVec::new() });
        let holder = Holder { who: r.who, since: tick, committed: false, moves: 0, placement: r.placement };
        if pool.holders.len() < usize::from(pool.cap) {
            pool.holders.push(holder);
            events.push(event(TokenEventKind::Granted));
            continue;
        }
        // Full: the worst uncommitted holder (lowest placement, then the higher id).
        let victim = pool
            .holders
            .iter()
            .enumerate()
            .filter(|(_, h)| !h.committed)
            .min_by(|(_, a), (_, b)| a.placement.total_cmp(&b.placement).then(b.who.cmp(&a.who)))
            .map(|(i, h)| (i, *h));
        match victim {
            Some((i, v)) if r.placement > v.placement + tuning.steal_margin => {
                pool.holders[i] = holder;
                book.cooldowns.insert((v.who, r.target, r.kind), until);
                events.push(TokenEvent { who: v.who, target: r.target, kind: r.kind, what: TokenEventKind::Stolen { by: r.who } });
                events.push(event(TokenEventKind::Granted));
            }
            _ => events.push(event(TokenEventKind::Denied)),
        }
    }
    book.pools.retain(|_, p| !p.holders.is_empty());
    events
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;
