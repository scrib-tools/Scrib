//! Morrowind attack text keys -> sheet windows (AN33; `docs/specs/combat-clips.md` "Morrowind attack clips" and
//! "Creature attack clips").
//!
//! A humanoid melee section (`WeaponOneHand` `slash`) carries `Start`, `Min Attack`, `Max Attack`, `Min Hit`, `Hit`,
//! then three follow-throughs `Large`, `Medium`, `Small` (`Follow Start` / `Follow Stop`) laid out one after another
//! (`AN32a`). `OpenMW` jumps from `Hit` to the follow chosen by strength (`apps/openmw/mwmechanics/character.cpp`
//! 1794-1808 @ `4e718b5`); here a move is two slots, the strike `<G>@<s>.strike` (`Start`..`Hit`) then one follow
//! `<G>@<s>.small|.medium|.large` (`mw_graphs::source` reference forms). Light plays `.small`, Heavy `.medium`,
//! Charged `.large` (C3b picks at release).
//!
//! The cook writes times only, in **move clip time** (seconds from the section's `Start`, the follow slot
//! concatenated after the strike: rate 1; AN34 maps them through the per-phase rate). `mv`, `tier`, `poise` and the
//! rest stay sheet rows. Bevy-free, and free of the animation crates: the caller passes the section's raw key lines
//! (`(group seconds, "<what>")`, the part after `<Group>:`).

use sf_action::ActionClass;
use sf_combat::{At, HitDef, MoveDef, SheetDef, WindowDef};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `Hit(0)` stays open this long after the `Hit` key (played s).
pub const HIT_TAIL: Def<f32> = def!(float "mw.combat.clips.hit_tail_s" = 0.033)
    .range(0.0, 0.2)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: the hit window stays open this long past the clip's Hit key")
    .source(Source::Reference("Elden Ring active frames 2-4 at 30 fps (AtomechLLC game-animation-library, combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `Hit(0)` is at least this long (a section without `Min Hit`: `Hit` - this .. `Hit` + [`HIT_TAIL`]).
pub const HIT_MIN: Def<f32> = def!(float "mw.combat.clips.hit_min_s" = 0.067)
    .range(0.0, 0.2)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: shortest hit window; a clip without a Min Hit key opens it this long before Hit")
    .source(Source::Reference("Elden Ring active frames 2-4 at 30 fps (AtomechLLC game-animation-library, combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `Cancel(Light, Heavy)` opens this long after `Hit` (played s).
pub const CANCEL_CHAIN: Def<f32> = def!(float "mw.combat.clips.cancel.chain_s" = 0.133)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: the next attack chains in this long after the hit")
    .source(Source::Reference("Elden Ring straight sword R1: hit frame 14, chain 18 at 30 fps (combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `Cancel(Dodge, Guard)` opens this long after `Hit` (played s).
pub const CANCEL_DODGE: Def<f32> = def!(float "mw.combat.clips.cancel.dodge_s" = 0.367)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: a dodge or guard cuts the recovery this long after the hit")
    .source(Source::Reference("Elden Ring straight sword R1: hit frame 14, dodge 25 at 30 fps (combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `Cancel(Move)` opens this long after `Hit` (played s).
pub const CANCEL_MOVE: Def<f32> = def!(float "mw.combat.clips.cancel.move_s" = 0.533)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: walking cuts the recovery this long after the hit")
    .source(Source::Reference("Elden Ring straight sword R1: hit frame 14, move 30 at 30 fps (combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// A creature attack group without a `Hit` key strikes at this share of its `Start`..`Stop` span.
pub const CREATURE_HIT_FRAC: Def<f32> = def!(float "mw.combat.creature.hit_frac" = 0.5)
    .range(0.2, 0.8)
    .unit(Unit::Ratio)
    .help("Creature attacks without a Hit key (draugr, ice troll) strike at this share of the clip")
    .source(Source::Measured("docs/ledger/animation.md 2026-11-26 AN32b: keyed creature hits sit at 0.50 of the span (median)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// AN34 phase rate (clip s per move s, x the sheet `rate`): anticipation, `Start`..`Min Attack`.
pub const RATE_ANTIC: Def<f32> = def!(float "mw.combat.clips.rate.antic" = 1.2)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: play rate of the wind-up (Start to Min Attack)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// AN34 phase rate: charge, `Min Attack`..`Max Attack`, in a light swing (a charged heavy holds it: C3b).
pub const RATE_CHARGE: Def<f32> = def!(float "mw.combat.clips.rate.charge" = 1.5)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: play rate of the charge span (Min Attack to Max Attack) in a light swing")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// AN34 phase rate: strike, `Max Attack`..`Hit`.
pub const RATE_STRIKE: Def<f32> = def!(float "mw.combat.clips.rate.strike" = 1.5)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: play rate of the strike (Max Attack to Hit)")
    .source(Source::Owner("anim decision 9, 2026-11-25: Morrowind strikes played 1.3-1.6x (combat-clips.md)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// AN34 phase rate: recovery, the follow-through.
pub const RATE_RECOVER: Def<f32> = def!(float "mw.combat.clips.rate.recover" = 1.0)
    .range(0.5, 3.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: play rate of the follow-through")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// C4w step-in: the most an attack closes on its target over `Min Attack`..`Hit` (combat.md "Attack step-in (C4w)").
/// Also its speed cap (this over the window): Morrowind swings keep the feet planted, so every metre of step is a
/// slide (BG-123: 0.75 m skated at up to 2.4 m/s); 0.4 m keeps it under ~1.3 m/s on the shortest window that steps
/// far (light1's slash, 0.31 s), about a walk, until foot IK (B5, BG-137) plants the feet.
pub const STEP_MAX: Def<f32> = def!(float "mw.combat.clips.step.max_m" = 0.4)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("Morrowind attack clips: the most a swing steps toward its target (also its speed: this over the step window)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// C4w step-in: a slash stops this far short of its target (along the facing): where its blade already lands, so
/// the step closes only the gap it can't (BG-123). Each swing kind has its own, from how far it lands with no step
/// (`mw_exterior_bevy` `bg123_landing_reach_without_step`, feet to feet on the baked clips): slashes up to 1.50 m,
/// thrusts 1.80 m, chops 1.20 m (the chop's body turns with the blow); each stop is that less 0.1 m.
pub const STEP_STOP_SLASH: Def<f32> = def!(float "mw.combat.clips.step.stop_slash_m" = 1.4)
    .range(0.6, 2.5)
    .unit(Unit::Meters)
    .help("Morrowind attack clips: a slash's step stops this far from its target (where its blade already lands)")
    .source(Source::Measured("BG-123: slashes land from up to 1.50 m without a step (mw_exterior_bevy bg123_landing_reach_without_step), less 0.1 m"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// C4w step-in: a thrust's stop ([`STEP_STOP_SLASH`]).
pub const STEP_STOP_THRUST: Def<f32> = def!(float "mw.combat.clips.step.stop_thrust_m" = 1.7)
    .range(0.6, 2.5)
    .unit(Unit::Meters)
    .help("Morrowind attack clips: a thrust's step stops this far from its target (where its blade already lands)")
    .source(Source::Measured("BG-123: thrusts land from up to 1.80 m without a step (mw_exterior_bevy bg123_landing_reach_without_step), less 0.1 m"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// C4w step-in: a chop's stop ([`STEP_STOP_SLASH`]).
pub const STEP_STOP_CHOP: Def<f32> = def!(float "mw.combat.clips.step.stop_chop_m" = 1.1)
    .range(0.6, 2.5)
    .unit(Unit::Meters)
    .help("Morrowind attack clips: a chop's step stops this far from its target (where its blade already lands)")
    .source(Source::Measured("BG-123: chops land from up to 1.20 m without a step (mw_exterior_bevy bg123_landing_reach_without_step), less 0.1 m"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// C4w step-in: no step toward a target further than this off the facing (half-angle).
pub const STEP_CONE: Def<f32> = def!(float "mw.combat.clips.step.cone_deg" = 45.0)
    .range(0.0, 90.0)
    .unit(Unit::Degrees)
    .help("Morrowind attack clips: a swing steps only toward a target within this angle of its facing")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The tunables of this module, for registration.
pub const TUNABLES: [&Def<f32>; 15] = [
    &HIT_TAIL,
    &HIT_MIN,
    &CANCEL_CHAIN,
    &CANCEL_DODGE,
    &CANCEL_MOVE,
    &CREATURE_HIT_FRAC,
    &RATE_ANTIC,
    &RATE_CHARGE,
    &RATE_STRIKE,
    &RATE_RECOVER,
    &STEP_MAX,
    &STEP_STOP_SLASH,
    &STEP_STOP_THRUST,
    &STEP_STOP_CHOP,
    &STEP_CONE,
];

/// The cook's tunable values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowParams {
    pub hit_tail_s: f32,
    pub hit_min_s: f32,
    pub chain_s: f32,
    pub dodge_s: f32,
    pub move_s: f32,
    pub creature_hit_frac: f32,
    /// Phase rates: anticipation, charge, strike, recovery (AN34).
    pub rates: [f32; 4],
    /// Step-in (C4w): max m, stop m, cone half-angle deg; [`cook_attack`] cooks this stop, [`cook_sheet`] sets it per
    /// swing kind from `stops`.
    pub step: (f32, f32, f32),
    /// Step-in stops by swing kind: slash, thrust, chop (m; the slash's is `step.1`'s default).
    pub stops: [f32; 3],
    /// Reaction rates and free points (AN35, [`crate::react`]).
    pub react: crate::react::ReactParams,
}

impl Default for WindowParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl WindowParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            hit_tail_s: read(&HIT_TAIL),
            hit_min_s: read(&HIT_MIN),
            chain_s: read(&CANCEL_CHAIN),
            dodge_s: read(&CANCEL_DODGE),
            move_s: read(&CANCEL_MOVE),
            creature_hit_frac: read(&CREATURE_HIT_FRAC),
            rates: [read(&RATE_ANTIC), read(&RATE_CHARGE), read(&RATE_STRIKE), read(&RATE_RECOVER)],
            step: (read(&STEP_MAX), read(&STEP_STOP_SLASH), read(&STEP_CONE)),
            stops: [read(&STEP_STOP_SLASH), read(&STEP_STOP_THRUST), read(&STEP_STOP_CHOP)],
            react: crate::react::ReactParams::from_values(&read),
        }
    }
}

/// A follow-through size: which recovery a swing plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FollowSize {
    /// Light attacks.
    Small,
    /// Heavy attacks released early.
    Medium,
    /// Charged attacks.
    Large,
}

impl FollowSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// The key word and reference suffix (`small`).
    pub const fn word(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }
}

/// One humanoid attack section's keys, group seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackKeys {
    pub start: f32,
    pub min_attack: f32,
    pub max_attack: f32,
    /// Absent in some data: `Hit(0)` then opens [`WindowParams::hit_min_s`] before `Hit`.
    pub min_hit: Option<f32>,
    pub hit: f32,
    /// `(Follow Start, Follow Stop)` by [`FollowSize`] order (small, medium, large); a section without sized
    /// follows uses its unsized `Follow Start` / `Stop` for all three.
    pub follows: [(f32, f32); 3],
}

/// Folds a key's event part: lowercase, trailing `.` dropped (`Stop.`), outer spaces trimmed.
fn fold(what: &str) -> String {
    what.trim().trim_end_matches('.').trim().to_ascii_lowercase()
}

impl AttackKeys {
    /// The keys of `section` (`slash`) among a group's raw key lines `(group s, what)`; `what` is the part after
    /// `<Group>:` (`"Slash Min Attack"`), any case. `Start` is the section's first `<s> Start`; the other keys are
    /// the first of their kind at or after it.
    ///
    /// # Errors
    /// The section has no `Start`, `Min Attack`, `Max Attack` or `Hit`, a follow-through is missing (sized and
    /// unsized), or the keys are out of order.
    pub fn parse<'a>(section: &str, keys: impl IntoIterator<Item = (f32, &'a str)>) -> Result<Self, String> {
        let s = section.to_ascii_lowercase();
        let mut lines: Vec<(f32, String)> = keys.into_iter().map(|(t, w)| (t, fold(w))).collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let start = lines.iter().find(|(_, w)| *w == format!("{s} start")).map(|(t, _)| *t).ok_or_else(|| format!("{s}: no Start key"))?;
        let at = |verb: &str| {
            let want = format!("{s} {verb}");
            lines.iter().find(|(t, w)| *t >= start && *w == want).map(|(t, _)| *t)
        };
        let need = |verb: &str| at(verb).ok_or_else(|| format!("{s}: no {verb:?} key"));
        let min_attack = need("min attack")?;
        let max_attack = need("max attack")?;
        let hit = need("hit")?;
        let min_hit = at("min hit");
        let plain = at("follow start").zip(at("follow stop"));
        let mut follows = [(0.0, 0.0); 3];
        for (i, size) in FollowSize::ALL.iter().enumerate() {
            let w = size.word();
            follows[i] = at(&format!("{w} follow start"))
                .zip(at(&format!("{w} follow stop")))
                .or(plain)
                .ok_or_else(|| format!("{s}: no {w} follow-through"))?;
        }
        let keys = Self { start, min_attack, max_attack, min_hit, hit, follows };
        keys.check(&s)?;
        Ok(keys)
    }

    fn check(&self, s: &str) -> Result<(), String> {
        let ordered = self.start <= self.min_attack
            && self.min_attack <= self.max_attack
            && self.max_attack <= self.hit
            && self.min_hit.is_none_or(|m| m <= self.hit)
            && self.follows.iter().all(|(a, b)| a < b && *a >= self.hit);
        if ordered { Ok(()) } else { Err(format!("{s}: keys out of order: {self:?}")) }
    }

    /// The follow-through of `size`, group seconds.
    pub const fn follow(&self, size: FollowSize) -> (f32, f32) {
        self.follows[size as usize]
    }

    /// The keys as the baked clips carry them (C4): the strike clip (`<G>@<s>.strike`, `Start`..`Hit`) gives
    /// `Min Attack`, `Max Attack`, `Min Hit` and `Hit` in its own seconds (its `Start` is 0), and each follow
    /// clip only its length (`None`: that size's clip is missing; the first present length stands in). The
    /// follows start at `Hit`, as the move plays them (strike, then follow).
    ///
    /// # Errors
    /// No follow length at all, or the keys out of order.
    pub fn from_strike(min_attack: f32, max_attack: f32, min_hit: Option<f32>, hit: f32, follow_lens: [Option<f32>; 3]) -> Result<Self, String> {
        let any = follow_lens.iter().flatten().copied().next().ok_or("no follow-through clip")?;
        let follows = follow_lens.map(|l| (hit, hit + l.unwrap_or(any)));
        let keys = Self { start: 0.0, min_attack, max_attack, min_hit, hit, follows };
        keys.check("strike")?;
        Ok(keys)
    }
}

impl FollowSize {
    /// The size a follow slot names by its last part (`attack.sword_1h.slash.small`), if any.
    pub fn of_slot(slot: &str) -> Option<Self> {
        let last = slot.rsplit('.').next()?;
        Self::ALL.into_iter().find(|s| s.word() == last)
    }
}

/// The follow slot of `size` after strike slot `strike` (`attack.sword_1h.slash` -> `attack.sword_1h.slash.small`).
pub fn follow_slot(strike: &str, size: FollowSize) -> String {
    format!("{strike}.{}", size.word())
}

/// One cooked attack move: its two slots' ranges and its windows in move clip time.
#[derive(Clone, Debug, PartialEq)]
pub struct CookedAttack {
    /// The strike slot `<G>@<s>.strike`, group seconds (`Start`..`Hit`).
    pub strike: (f32, f32),
    /// The follow slot `<G>@<s>.<size>`, group seconds.
    pub follow: (f32, f32),
    /// Strike + follow, move clip s.
    pub length: f32,
    /// `Hit(0)`, move clip s.
    pub hit: (f32, f32),
    pub windows: Vec<WindowDef>,
    /// Per-phase rates `(clip start s, rate)` (AN34): anticipation from 0, charge from `Min Attack`, strike from
    /// `Max Attack`, recovery from `Hit`; an empty phase (two keys at one time) is skipped. The sheet's `phases`.
    pub phases: Vec<(f32, f32)>,
}

/// Cooks one attack: strike `Start`..`Hit`, then the `size` follow-through. `turn` is the sheet's turn rate
/// (deg/s, its `defaults.turn`).
///
/// | Window | From | To |
/// |---|---|---|
/// | `Hit(0)` | `Min Hit` | `Hit` + tail, at least `hit_min_s` long |
/// | `Accept(Light, Heavy, Dodge, Guard)` | `Min Attack` | End |
/// | `Cancel(Light, Heavy)` / `(Dodge, Guard)` / `(Move)` | `Hit` + chain / dodge / move (capped at End) | End |
/// | `Turn`, then `NoTurn` | 0, then `Max Attack` | `Max Attack`, then the follow start |
/// | `Step` (C4w; stop by swing kind in [`cook_sheet`]) | `Min Attack` | `Hit` |
pub fn cook_attack(keys: &AttackKeys, size: FollowSize, turn: f32, p: &WindowParams) -> CookedAttack {
    let strike = (keys.start, keys.hit);
    let follow = keys.follow(size);
    let hit_t = keys.hit - keys.start;
    let length = hit_t + (follow.1 - follow.0);
    let rel = |t: f32| t - keys.start;
    let hit_end = (hit_t + p.hit_tail_s).min(length);
    let hit_start = keys.min_hit.map_or(hit_t - p.hit_min_s, rel).min(hit_end - p.hit_min_s).max(0.0);
    let after_hit = |s: f32| (hit_t + s).min(length);
    let max_t = rel(keys.max_attack);
    let windows = vec![
        WindowDef::Accept(vec![ActionClass::Light, ActionClass::Heavy, ActionClass::Dodge, ActionClass::Guard], rel(keys.min_attack), At::End),
        WindowDef::Cancel(vec![ActionClass::Dodge, ActionClass::Guard], after_hit(p.dodge_s), At::End),
        WindowDef::Cancel(vec![ActionClass::Light, ActionClass::Heavy], after_hit(p.chain_s), At::End),
        WindowDef::Cancel(vec![ActionClass::Move], after_hit(p.move_s), At::End),
        WindowDef::Turn(turn, 0.0, At::Secs(max_t)),
        WindowDef::NoTurn(max_t, At::Secs(hit_t)),
        WindowDef::Step(p.step.0, p.step.1, p.step.2, rel(keys.min_attack), At::Secs(hit_t)),
    ];
    let mut phases: Vec<(f32, f32)> = Vec::with_capacity(4);
    for (at, rate) in [0.0, rel(keys.min_attack), max_t, hit_t].into_iter().zip(p.rates) {
        match phases.last_mut() {
            // Two keys at one time: the later phase replaces the empty one.
            Some(last) if at <= last.0 => last.1 = rate,
            _ => phases.push((at, rate)),
        }
    }
    CookedAttack { strike, follow, length, hit: (hit_start, hit_end), windows, phases }
}

/// One creature attack group's keys (`Attack1`), group seconds: only `Start`, `Hit`, `Stop` exist (`AN32b`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreatureKeys {
    pub start: f32,
    pub stop: f32,
    /// `None`: no `Hit` key (draugr, ice troll); the cook puts it at [`WindowParams::creature_hit_frac`].
    pub hit: Option<f32>,
}

impl CreatureKeys {
    /// The keys among a creature attack group's raw key lines `(group s, what)`.
    ///
    /// # Errors
    /// No `Start` or `Stop`, or `Hit` outside them.
    pub fn parse<'a>(keys: impl IntoIterator<Item = (f32, &'a str)>) -> Result<Self, String> {
        let lines: Vec<(f32, String)> = keys.into_iter().map(|(t, w)| (t, fold(w))).collect();
        let at = |w: &str| lines.iter().filter(|(_, x)| x == w).map(|(t, _)| *t).reduce(f32::min);
        let start = at("start").ok_or("no Start key")?;
        let stop = lines.iter().filter(|(t, w)| w == "stop" && *t > start).map(|(t, _)| *t).reduce(f32::min).ok_or("no Stop key")?;
        let hit = at("hit");
        if hit.is_some_and(|h| !(start..=stop).contains(&h)) {
            return Err(format!("Hit {hit:?} outside {start}..{stop}"));
        }
        Ok(Self { start, stop, hit })
    }
}

/// One cooked creature attack: one slot `Start`..`Stop`.
#[derive(Clone, Debug, PartialEq)]
pub struct CookedCreatureAttack {
    pub length: f32,
    /// The hit, move clip s (the key, or synthesised).
    pub hit_at: f32,
    /// True when the group had no `Hit` key (the host logs it once per rig).
    pub synthetic_hit: bool,
    /// `Hit(0)`, move clip s.
    pub hit: (f32, f32),
    pub windows: Vec<WindowDef>,
}

/// Cooks a creature attack: `Hit(0)` = `Hit` - `hit_min_s` .. `Hit` + `hit_tail_s`; `Turn` to the window, `NoTurn`
/// over it; `Cancel(Move)` from `Hit` + `move_s` (capped at `Stop`). No sections, no `Charge`, no follow.
pub fn cook_creature_attack(keys: &CreatureKeys, turn: f32, p: &WindowParams) -> CookedCreatureAttack {
    let length = keys.stop - keys.start;
    let synthetic_hit = keys.hit.is_none();
    let hit_at = keys.hit.map_or(length * p.creature_hit_frac, |h| h - keys.start);
    let hit = ((hit_at - p.hit_min_s).max(0.0), (hit_at + p.hit_tail_s).min(length));
    let windows = vec![
        WindowDef::Cancel(vec![ActionClass::Move], (hit_at + p.move_s).min(length), At::End),
        WindowDef::Turn(turn, 0.0, At::Secs(hit.0)),
        WindowDef::NoTurn(hit.0, At::Secs(hit.1)),
    ];
    CookedCreatureAttack { length, hit_at, synthetic_hit, hit, windows }
}

/// Writes a cooked attack's times into a sheet move: its windows and phases (its times are then clip time,
/// AN34), and the window of its first hit row (the original honours one hit per attack). Slots, `rate`, `mv`,
/// `tier` and the other rows stay the sheet's.
pub fn apply(cooked: &CookedAttack, mv: &mut MoveDef) {
    mv.windows.clone_from(&cooked.windows);
    mv.phases.clone_from(&cooked.phases);
    if let Some(h) = mv.hits.first_mut() {
        h.window = (cooked.hit.0, At::Secs(cooked.hit.1));
    }
    mv.hits.truncate(1);
}

/// Cooks every Morrowind attack move of `def` (C4): an `Attack` move whose first slot has keys (`keys_of`, the host
/// reads them off its baked clip) and whose second slot names a follow size ([`FollowSize::of_slot`]) gets the
/// [`cook_attack`] of those keys ([`apply`]); the sheet's `defaults.turn` is the turn rate. Other moves keep their
/// authored times. The reaction entries get their tier's rate and free point ([`crate::react::cook_reactions`]).
/// Returns the cooked move names, sorted.
pub fn cook_sheet(def: &mut SheetDef, keys_of: &dyn Fn(&str) -> Option<AttackKeys>, p: &WindowParams) -> Vec<String> {
    crate::react::cook_reactions(def, &p.react);
    let turn = def.defaults.turn;
    let mut cooked = Vec::new();
    for (name, mv) in &mut def.moves {
        if mv.category != sf_action::Category::Attack {
            continue;
        }
        let [strike, follow, ..] = mv.slots.as_slice() else { continue };
        let Some(size) = FollowSize::of_slot(follow) else { continue };
        let Some(keys) = keys_of(strike) else { continue };
        // The step stops where this swing kind's blade lands (BG-123): `<G>.slash` / `.thrust` / `.chop`.
        let mut pk = *p;
        pk.step.1 = match strike.rsplit('.').next() {
            Some("thrust") => p.stops[1],
            Some("chop") => p.stops[2],
            _ => p.stops[0],
        };
        apply(&cook_attack(&keys, size, turn, &pk), mv);
        cooked.push(name.clone());
    }
    cooked.sort();
    cooked
}

/// A launcher's keys as its baked clips carry them, clip seconds: the draw clip (`<G>@shoot.draw`) has `Min Attack` and
/// `Max Attack`, the loose clip (`<G>@shoot.loose`) `Release`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotKeys {
    pub min_attack: f32,
    pub max_attack: f32,
    /// From the loose clip's start.
    pub release: f32,
    pub loose_len: f32,
}

/// Cooks every draw of `def` (C8b) from its clips' keys (`keys_of(draw slot, loose slot)`): its least and full draw are
/// `Min Attack` and `Max Attack` (`OpenMW` `character.cpp` 1236-1251 @ `ca5e2576`), its loose move's shot leaves at
/// `Release`, and what the loose cancels into opens `p.chain_s` / `dodge_s` / `move_s` after it, as after a blow's `Hit`.
/// Strengths, slots, rates and costs stay the sheet's; a draw without keys keeps its authored times. Returns the cooked
/// draws, sorted.
pub fn cook_shot(def: &mut SheetDef, keys_of: &dyn Fn(&str, &str) -> Option<ShotKeys>, p: &WindowParams) -> Vec<String> {
    let mut cooked = Vec::new();
    let draws: Vec<(String, String)> = def.moves.iter().filter_map(|(n, m)| Some((n.clone(), m.draw.as_ref()?.loose.clone()))).collect();
    for (name, loose) in draws {
        let first = |m: &str| def.moves.get(m).and_then(|m| m.slots.first());
        let Some(keys) = first(&name).zip(first(&loose)).and_then(|(d, l)| keys_of(d, l)) else { continue };
        if let Some(m) = def.moves.get_mut(&name) {
            let rate = m.rate;
            if let Some(d) = &mut m.draw {
                (d.min, d.full) = (keys.min_attack / rate, keys.max_attack / rate);
            }
        }
        if let Some(m) = def.moves.get_mut(&loose) {
            let rate = m.rate;
            let after = |s: f32| (keys.release + s).min(keys.loose_len) / rate;
            m.windows = vec![
                WindowDef::Accept(vec![ActionClass::Light, ActionClass::Heavy, ActionClass::Dodge], 0.0, At::End),
                WindowDef::Cancel(vec![ActionClass::Dodge], after(p.dodge_s), At::End),
                WindowDef::Cancel(vec![ActionClass::Light, ActionClass::Heavy], after(p.chain_s), At::End),
                WindowDef::Cancel(vec![ActionClass::Move], after(p.move_s), At::End),
            ];
            for h in &mut m.hits {
                h.window = (keys.release / rate, At::End);
            }
        }
        cooked.push(name);
    }
    cooked.sort();
    cooked
}

/// A hit row's window as cooked (for tests and tools comparing a sheet with its clip).
pub fn hit_window(h: &HitDef) -> (f32, Option<f32>) {
    (h.window.0, match h.window.1 {
        At::Secs(s) => Some(s),
        At::End => None,
    })
}

#[cfg(test)]
#[allow(clippy::many_single_char_names, reason = "short test bindings: keys, cooked, params")]
mod tests {
    use super::*;

    /// The male bow's keys (combat-clips.md: 0.933 / 1.333 / 1.467 s; the loose starts at 1.333): the shipped sheet's
    /// authored times are what they cook, and another set's keys move them.
    #[test]
    fn the_bow_sheet_cooks_its_draw_and_loose_from_the_keys() {
        let text = crate::shipped_sheet("bow").unwrap();
        let authored = crate::read_sheet(&text, &crate::shipped_sheet).expect("bow.ron and what it includes");
        let cook = |keys: ShotKeys| {
            let mut def = authored.clone();
            let named = cook_shot(&mut def, &|d, l| ((d, l) == ("shoot.bow.draw", "shoot.bow.loose")).then_some(keys), &WindowParams::default());
            assert_eq!(named, ["draw"]);
            def
        };
        let def = cook(ShotKeys { min_attack: 0.933, max_attack: 1.333, release: 0.134, loose_len: 1.0 });
        assert_eq!(def.moves["draw"], authored.moves["draw"]);
        assert!(approx_windows(&def.moves["loose"].windows, &authored.moves["loose"].windows), "{:?}", def.moves["loose"].windows);
        assert_eq!(def.moves["loose"].hits, authored.moves["loose"].hits);
        let quick = cook(ShotKeys { min_attack: 0.2, max_attack: 0.2, release: 0.1, loose_len: 0.3 });
        let draw = quick.moves["draw"].draw.as_ref().unwrap();
        assert_eq!((draw.min, draw.full, draw.floor), (0.2, 0.2, 0.35));
        assert_eq!(hit_window(&quick.moves["loose"].hits[0]), (0.1, None));
        for def in [def, quick] {
            let len = |s: &str| Some(match s {
                "shoot.bow.draw" => 1.4,
                "shoot.bow.hold" => 0.0,
                _ => 1.2,
            });
            let sheet = sf_combat::compile(&def, &len).expect("compiles");
            assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
            for m in ["roll", "roll_mid", "roll_heavy", "roll_fat", "backstep", "backstep_fat", "use", "cast_self", "cast_touch", "cast_target"] {
                assert!(sheet.moves.moves.contains_key(&sheet.rule_key(m)), "{m} comes from the sword's sheet");
            }
            assert!(!sheet.moves.moves.contains_key(&sheet.rule_key("light1")));
        }
    }

    /// `WeaponOneHand` slash keys of the male set (`AN32a` digest), section start at 10 s of the group.
    /// A crossbow's `Min Attack` and `Max Attack` are one key (combat-clips.md: 0.200 = 0.200 / 0.333 s): one draw length, always
    /// full strength, and the click and the reload stay the sheet's.
    #[test]
    fn the_crossbow_sheet_cooks_one_draw_length_from_one_key() {
        let mut def = crate::read_sheet(&crate::shipped_sheet("crossbow").unwrap(), &crate::shipped_sheet).expect("crossbow.ron and what it includes");
        let authored = def.clone();
        let keys = ShotKeys { min_attack: 0.2, max_attack: 0.2, release: 0.133, loose_len: 1.0 };
        assert_eq!(cook_shot(&mut def, &|d, l| ((d, l) == ("shoot.crossbow.draw", "shoot.crossbow.loose")).then_some(keys), &WindowParams::default()), ["draw"]);
        assert_eq!(def.moves["draw"], authored.moves["draw"]);
        assert!(approx_windows(&def.moves["loose"].windows, &authored.moves["loose"].windows), "{:?}", def.moves["loose"].windows);
        assert_eq!(def.moves["loose"].hits, authored.moves["loose"].hits);
        let len = |s: &str| Some(match s {
            "shoot.crossbow.draw" => 0.2,
            "shoot.crossbow.hold" => 0.0,
            _ => 1.2,
        });
        let sheet = sf_combat::compile(&def, &len).expect("compiles");
        assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
        let draw = sheet.moves.moves[&sheet.rule_key("draw")].draw.unwrap();
        assert!(draw.strength(draw.min) >= 1.0 && draw.reload > sf_action::ClockTime::ZERO);
        assert!(sheet.rules.iter().any(|r| r.commit && r.hold));
    }

    /// Throwing weapons (combat-clips.md: 0.133 / 0.200 / 0.333 s): a click throws at the least draw, a hold a moment longer is full.
    #[test]
    fn the_thrown_sheet_cooks_its_draw_and_loose_from_the_keys() {
        let mut def = crate::read_sheet(&crate::shipped_sheet("thrown").unwrap(), &crate::shipped_sheet).expect("thrown.ron and what it includes");
        let authored = def.clone();
        let keys = ShotKeys { min_attack: 0.133, max_attack: 0.2, release: 0.133, loose_len: 1.0 };
        assert_eq!(cook_shot(&mut def, &|d, l| ((d, l) == ("shoot.thrown.draw", "shoot.thrown.loose")).then_some(keys), &WindowParams::default()), ["draw"]);
        assert_eq!(def.moves["draw"], authored.moves["draw"]);
        assert!(approx_windows(&def.moves["loose"].windows, &authored.moves["loose"].windows), "{:?}", def.moves["loose"].windows);
        assert_eq!(def.moves["loose"].hits, authored.moves["loose"].hits);
        let sheet = sf_combat::compile(&def, &|_| Some(1.4)).expect("compiles");
        assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
        let draw = sheet.moves.moves[&sheet.rule_key("draw")].draw.unwrap();
        assert!((draw.strength(draw.min) - 0.5).abs() < 1e-6 && draw.strength(draw.full) >= 1.0 && draw.reload == sf_action::ClockTime::ZERO);
        assert!(sheet.rules.iter().any(|r| r.commit && r.hold));
    }

    fn one_hand_slash() -> Vec<(f32, &'static str)> {
        let s = 10.0;
        vec![
            (s, "Slash Start"),
            (s + 0.333, "Slash Min Attack"),
            (s + 0.467, "Slash Max Attack"),
            (s + 0.600, "Slash Min Hit"),
            (s + 0.800, "Slash Hit"),
            (s + 0.867, "Slash Large Follow Start"),
            (s + 1.133, "Slash Large Follow Stop"),
            (s + 1.200, "Slash Medium Follow Start"),
            (s + 1.533, "Slash Medium Follow Stop."),
            (s + 1.600, "slash small follow start"),
            (s + 1.933, "Slash Small Follow Stop"),
            // Another section's keys are ignored.
            (s + 2.0, "Chop Start"),
            (s + 2.5, "Chop Hit"),
        ]
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_light_slash_cooks_the_small_follow_and_its_windows_from_the_keys() {
        let keys = AttackKeys::parse("slash", one_hand_slash()).unwrap();
        let p = WindowParams::default();
        let c = cook_attack(&keys, FollowSize::Small, 360.0, &p);
        assert_eq!(c.strike, (10.0, 10.8));
        assert!(close(c.follow.0, 11.6) && close(c.follow.1, 11.933), "{:?}", c.follow);
        assert!(close(c.length, 0.8 + 0.333), "{}", c.length);
        assert!(close(c.hit.0, 0.600) && close(c.hit.1, 0.833), "{:?}", c.hit);
        let w = &c.windows;
        assert!(matches!(&w[0], WindowDef::Accept(cls, t, At::End) if cls.len() == 4 && close(*t, 0.333)));
        assert!(matches!(&w[1], WindowDef::Cancel(cls, t, At::End) if cls == &[ActionClass::Dodge, ActionClass::Guard] && close(*t, 0.8 + 0.333)), "dodge capped at End: {:?}", w[1]);
        assert!(matches!(&w[2], WindowDef::Cancel(cls, t, At::End) if cls == &[ActionClass::Light, ActionClass::Heavy] && close(*t, 0.933)));
        assert!(matches!(&w[3], WindowDef::Cancel(cls, t, At::End) if cls == &[ActionClass::Move] && close(*t, c.length)), "move capped at End");
        assert!(matches!(&w[4], WindowDef::Turn(r, a, At::Secs(b)) if close(*r, 360.0) && close(*a, 0.0) && close(*b, 0.467)));
        assert!(matches!(&w[5], WindowDef::NoTurn(a, At::Secs(b)) if close(*a, 0.467) && close(*b, 0.8)));
    }

    #[test]
    fn a_charged_slash_plays_the_large_follow() {
        let keys = AttackKeys::parse("slash", one_hand_slash()).unwrap();
        let p = WindowParams::default();
        let c = cook_attack(&keys, FollowSize::Large, 360.0, &p);
        assert!(close(c.follow.0, 10.867) && close(c.follow.1, 11.133));
        assert!(close(c.length, 0.8 + 0.266), "{}", c.length);
        // The chain cancel fits inside the large follow; dodge and move are capped at its end.
        assert!(matches!(&c.windows[2], WindowDef::Cancel(_, t, At::End) if close(*t, 0.933)));
        assert!(matches!(&c.windows[1], WindowDef::Cancel(_, t, At::End) if close(*t, c.length)));
        let m = cook_attack(&keys, FollowSize::Medium, 360.0, &p);
        assert!(close(m.follow.0, 11.2) && close(m.length, 0.8 + 0.333), "{}", m.length);
    }

    #[test]
    fn a_section_without_min_hit_or_sizes_gets_synthetic_keys() {
        let keys = vec![
            (0.0, "Thrust Start"),
            (0.1, "Thrust Min Attack"),
            (0.2, "Thrust Max Attack"),
            (0.5, "Thrust Hit"),
            (0.6, "Thrust Follow Start"),
            (0.9, "Thrust Follow Stop"),
        ];
        let k = AttackKeys::parse("thrust", keys).unwrap();
        assert_eq!(k.min_hit, None);
        assert_eq!(k.follow(FollowSize::Small), (0.6, 0.9));
        assert_eq!(k.follow(FollowSize::Large), (0.6, 0.9));
        let p = WindowParams::default();
        let c = cook_attack(&k, FollowSize::Small, 360.0, &p);
        assert!(close(c.hit.0, 0.5 - p.hit_min_s) && close(c.hit.1, 0.5 + p.hit_tail_s), "{:?}", c.hit);
    }

    #[test]
    fn a_min_hit_right_at_the_hit_still_opens_hit_min_s() {
        let keys = vec![
            (0.0, "Chop Start"),
            (0.1, "Chop Min Attack"),
            (0.2, "Chop Max Attack"),
            (0.5, "Chop Min Hit"),
            (0.5, "Chop Hit"),
            (0.6, "Chop Small Follow Start"),
            (0.9, "Chop Small Follow Stop"),
            (0.6, "Chop Medium Follow Start"),
            (0.9, "Chop Medium Follow Stop"),
            (0.6, "Chop Large Follow Start"),
            (0.9, "Chop Large Follow Stop"),
        ];
        let p = WindowParams::default();
        let c = cook_attack(&AttackKeys::parse("chop", keys).unwrap(), FollowSize::Small, 360.0, &p);
        assert!(close(c.hit.1 - c.hit.0, p.hit_min_s), "{:?}", c.hit);
    }

    #[test]
    fn missing_or_disordered_keys_are_refused() {
        assert!(AttackKeys::parse("slash", vec![(0.0, "Slash Start"), (0.5, "Slash Hit")]).is_err());
        let backwards = vec![
            (0.0, "Slash Start"),
            (0.4, "Slash Min Attack"),
            (0.2, "Slash Max Attack"),
            (0.5, "Slash Hit"),
            (0.6, "Slash Follow Start"),
            (0.9, "Slash Follow Stop"),
        ];
        assert!(AttackKeys::parse("slash", backwards).is_err());
    }

    #[test]
    fn creature_attacks_cook_one_slot_around_the_hit_key() {
        let p = WindowParams::default();
        let k = CreatureKeys::parse(vec![(2.0, "Start"), (2.4, "Hit"), (3.0, "Stop")]).unwrap();
        let c = cook_creature_attack(&k, 360.0, &p);
        assert!(!c.synthetic_hit);
        assert!(close(c.length, 1.0) && close(c.hit_at, 0.4));
        assert!(close(c.hit.0, 0.4 - p.hit_min_s) && close(c.hit.1, 0.4 + p.hit_tail_s));
        assert!(matches!(&c.windows[0], WindowDef::Cancel(cls, t, At::End) if cls == &[ActionClass::Move] && close(*t, 0.933)));
        assert!(matches!(&c.windows[1], WindowDef::Turn(_, a, At::Secs(b)) if close(*a, 0.0) && close(*b, c.hit.0)));
        assert!(matches!(&c.windows[2], WindowDef::NoTurn(a, At::Secs(b)) if close(*a, c.hit.0) && close(*b, c.hit.1)));
    }

    #[test]
    fn a_creature_attack_without_a_hit_key_strikes_at_hit_frac() {
        let p = WindowParams::default();
        let k = CreatureKeys::parse(vec![(0.0, "Start"), (1.2, "Stop.")]).unwrap();
        let c = cook_creature_attack(&k, 360.0, &p);
        assert!(c.synthetic_hit);
        assert!(close(c.hit_at, 0.6), "{}", c.hit_at);
        // Cancel(Move) capped at Stop.
        assert!(matches!(&c.windows[0], WindowDef::Cancel(_, t, At::End) if close(*t, 1.133)));
    }

    #[test]
    fn apply_writes_the_windows_and_the_one_hit_row() {
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let def: SheetDef = ron.from_str(&crate::SWORD_1H).unwrap();
        let mut mv = def.moves["light1"].clone();
        let c = cook_attack(&AttackKeys::parse("slash", one_hand_slash()).unwrap(), FollowSize::Small, def.defaults.turn, &WindowParams::default());
        apply(&c, &mut mv);
        assert_eq!(mv.windows, c.windows);
        assert_eq!(mv.hits.len(), 1);
        let (a, b) = hit_window(&mv.hits[0]);
        assert!(close(a, 0.6) && b.is_some_and(|b| close(b, 0.833)));
        assert!(close(mv.hits[0].mv, 1.0), "the sheet's motion value stays");
        assert_eq!(mv.phases, c.phases);
    }

    /// Keys of a section at `Start` 0: min attack, max attack, hit; one unsized follow of 0.3 s.
    fn keys(min_attack: f32, max_attack: f32, hit: f32) -> AttackKeys {
        AttackKeys { start: 0.0, min_attack, max_attack, min_hit: None, hit, follows: [(hit + 0.1, hit + 0.4); 3] }
    }

    #[test]
    fn default_phase_rates_land_the_spec_hit_times() {
        let p = WindowParams::default();
        // combat-clips.md "Per-phase rate": 1H slash, 1H thrust, 2H chop, spear thrust (AN32a keys).
        for (k, want) in [
            (keys(0.333, 0.467, 0.800), 0.589),
            (keys(0.133, 0.267, 0.533), 0.378),
            (keys(0.200, 0.533, 0.800), 0.567),
            (keys(0.133, 0.267, 0.467), 0.333),
        ] {
            let c = cook_attack(&k, FollowSize::Small, 360.0, &p);
            assert_eq!(c.phases.len(), 4);
            let w = sf_action::TimeWarp::from_phases(&c.phases, 1.0).unwrap();
            let hit = w.move_at(k.hit);
            assert!((hit - want).abs() < 5e-4, "{k:?}: hit at {hit} s, want {want}");
        }
        // Two keys at one time (a crossbow's min = max attack): the empty phase is dropped.
        let c = cook_attack(&keys(0.2, 0.2, 0.5), FollowSize::Small, 360.0, &p);
        assert_eq!(c.phases, vec![(0.0, p.rates[0]), (0.2, p.rates[2]), (0.5, p.rates[3])]);
    }

    #[test]
    fn a_cooked_move_compiles_its_clip_times_to_move_time_through_its_phases() {
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let mut def: SheetDef = ron.from_str(&crate::SWORD_1H).unwrap();
        let p = WindowParams::default();
        let c = cook_attack(&AttackKeys::parse("slash", one_hand_slash()).unwrap(), FollowSize::Small, def.defaults.turn, &p);
        apply(&c, def.moves.get_mut("light1").unwrap());
        // The strike slot plays 0.8 clip s, the small follow 0.333 (AN33's cut).
        let lens = |slot: &str| match slot {
            "attack.sword_1h.slash" => Some(0.8),
            "attack.sword_1h.slash.small" => Some(0.333),
            s if s.starts_with("react.") => Some(0.6),
            _ => Some(1.0),
        };
        let sheet = sf_combat::compile(&def, &lens).expect("compiles");
        let spec = &sheet.moves.moves[&sheet.rule_key("light1")];
        let w = sf_action::TimeWarp::from_phases(&c.phases, 1.0).unwrap();
        let ct = sf_action::ClockTime::from_secs;
        assert_eq!(spec.warp, w);
        assert_eq!(spec.slots[0].len, ct(w.move_at(0.8)), "strike slot ends at the Hit key's move time");
        assert_eq!(spec.length, ct(w.move_at(0.8 + 0.333)));
        assert_eq!((spec.hits[0].start, spec.hits[0].end), (ct(w.move_at(0.6)), ct(w.move_at(0.833))));
        assert!((spec.hits[0].end.secs() - (0.589 + 0.033)).abs() < 1e-3, "{:?}", spec.hits[0].end.secs());
        // Slot progress reads the clip back through the warp.
        let (slot, clip) = spec.slot_at(spec.hits[0].start).unwrap();
        assert_eq!(slot, spec.slots[0].key);
        assert!((clip - 0.6).abs() < 2e-4, "{clip}");
        let (slot, clip) = spec.slot_at(spec.slots[1].start).unwrap();
        assert_eq!(slot, spec.slots[1].key);
        assert!(clip.abs() < 1e-4, "the follow starts at its own clip 0: {clip}");
        // An uncooked move keeps one rate and move-time windows (today's path).
        let roll = &sheet.moves.moves[&sheet.rule_key("roll")];
        assert!(roll.warp.is_uniform() && (roll.warp.first_rate() - 1.6).abs() < 1e-6);
    }
    /// The male `WeaponOneHand` keys of `section` as the baked strike and follow clips carry them (`AN32a` digest:
    /// Min Attack, Max Attack, Min Hit, Hit; follow lengths small, medium, large).
    fn male_one_hand(section: &str) -> AttackKeys {
        let (mi, ma, mh, h, f) = match section {
            "slash" => (0.333, 0.467, 0.600, 0.800, [0.333, 0.333, 0.266]),
            "chop" => (0.133, 0.400, 0.667, 0.800, [0.333, 0.333, 0.333]),
            "thrust" => (0.133, 0.267, 0.400, 0.533, [0.333, 0.466, 0.333]),
            _ => panic!("{section}"),
        };
        AttackKeys::from_strike(mi, ma, Some(mh), h, f.map(Some)).unwrap()
    }

    fn strike_section(slot: &str) -> Option<AttackKeys> {
        slot.strip_prefix("attack.sword_1h.").filter(|s| ["slash", "chop", "thrust"].contains(s)).map(male_one_hand)
    }

    fn approx_windows(a: &[WindowDef], b: &[WindowDef]) -> bool {
        let at = |x: &At| match x {
            At::Secs(s) => *s,
            At::End => -1.0,
        };
        let close = |x: f32, y: f32| (x - y).abs() < 2e-3;
        a.len() == b.len()
            && a.iter().zip(b).all(|(x, y)| match (x, y) {
                (WindowDef::Accept(c, t, e), WindowDef::Accept(d, u, f)) | (WindowDef::Cancel(c, t, e), WindowDef::Cancel(d, u, f)) => {
                    c == d && close(*t, *u) && close(at(e), at(f))
                }
                (WindowDef::Turn(r, t, e), WindowDef::Turn(q, u, f)) => close(*r, *q) && close(*t, *u) && close(at(e), at(f)),
                (WindowDef::NoTurn(t, e), WindowDef::NoTurn(u, f)) => close(*t, *u) && close(at(e), at(f)),
                (WindowDef::Step(m, s, c, t, e), WindowDef::Step(n, r, d, u, f)) => {
                    close(*m, *n) && close(*s, *r) && close(*c, *d) && close(*t, *u) && close(at(e), at(f))
                }
                _ => false,
            })
    }

    /// BG-121: the light and heavy swings share their strike slot (light1 / heavy2 the slash, light3 /
    /// heavy1 the chop) and only the follow-through differs, so the whole cooked sheet (the game's load
    /// path) gives each strike slot one timing and compiles; the slot is listed once.
    #[test]
    fn the_cooked_sheet_shares_each_strike_slot_with_one_timing() {
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let mut def: SheetDef = ron.from_str(&crate::SWORD_1H).unwrap();
        cook_sheet(&mut def, &strike_section, &WindowParams::default());
        let lens = |slot: &str| {
            if let Some(k) = strike_section(slot) {
                return Some(k.hit - k.start);
            }
            if let Some(size) = FollowSize::of_slot(slot)
                && let Some(k) = slot.rsplit_once('.').and_then(|(strike, _)| strike_section(strike))
            {
                let (a, b) = k.follow(size);
                return Some(b - a);
            }
            Some(if slot.starts_with("react.") { 0.6 } else { 1.0 })
        };
        let sheet = sf_combat::compile(&def, &lens).expect("the cooked sheet compiles");
        for (strike, moves) in [("attack.sword_1h.slash", ["light1", "heavy2"]), ("attack.sword_1h.chop", ["light3", "heavy1"])] {
            assert_eq!(sheet.slots.iter().filter(|(s, _)| s == strike).count(), 1, "{strike}");
            for m in moves {
                assert_eq!(sheet.moves.moves[&sheet.rule_key(m)].slots[0].key, sf_action::SlotKey::of(strike), "{m}");
            }
        }
    }

    /// C4: every attack of the sword sheet names a Morrowind swing (its strike slot and a sized follow), its hit
    /// row's `kind` is that swing, and its authored windows, phases and hit window are what [`cook_sheet`] cooks
    /// from the male keys (a set without keys plays these).
    #[test]
    fn authored_windows_are_the_male_keys_cook() {
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let authored: SheetDef = ron.from_str(&crate::SWORD_1H).unwrap();
        let mut def = authored.clone();
        let cooked = cook_sheet(&mut def, &strike_section, &WindowParams::default());
        assert_eq!(cooked, ["heavy1", "heavy2", "light1", "light2", "light3"]);
        for name in &cooked {
            let (a, c) = (&authored.moves[name], &def.moves[name]);
            let swing = a.slots[0].strip_prefix("attack.sword_1h.").unwrap();
            assert_eq!(a.hits[0].kind, swing, "{name}: the hit names its swing");
            let size = FollowSize::of_slot(&a.slots[1]).unwrap();
            assert_eq!(size, if a.classes.contains(&ActionClass::Light) { FollowSize::Small } else { FollowSize::Medium }, "{name}");
            assert_eq!(a.slots[1], follow_slot(&a.slots[0], size));
            assert!(approx_windows(&a.windows, &c.windows), "{name}: authored {:?}
cooked {:?}", a.windows, c.windows);
            assert!(a.phases.len() == c.phases.len() && a.phases.iter().zip(&c.phases).all(|(x, y)| (x.0 - y.0).abs() < 2e-3 && (x.1 - y.1).abs() < 1e-6), "{name}: {:?} vs {:?}", a.phases, c.phases);
            let (ah, ch) = (hit_window(&a.hits[0]), hit_window(&c.hits[0]));
            assert!((ah.0 - ch.0).abs() < 2e-3 && (ah.1.unwrap() - ch.1.unwrap()).abs() < 2e-3, "{name}: hit {ah:?} vs {ch:?}");
            assert!(a.root_scale.abs() < 1e-6, "{name}: the clips go out and back");
        }
        // Moves that are not Morrowind swings keep their authored times.
        assert_eq!(def.moves["roll"].windows, authored.moves["roll"].windows);
        assert_eq!(def.moves["guard"].windows, authored.moves["guard"].windows);
    }

    /// Keys rebuilt from baked clips (strike + follow lengths) cook as the raw section keys do.
    #[test]
    fn keys_from_the_strike_clip_cook_as_the_section_keys() {
        let p = WindowParams::default();
        let raw = AttackKeys::parse("slash", one_hand_slash()).unwrap();
        let rel = |t: f32| t - raw.start;
        let lens = FollowSize::ALL.map(|s| Some(raw.follow(s).1 - raw.follow(s).0));
        let baked = AttackKeys::from_strike(rel(raw.min_attack), rel(raw.max_attack), raw.min_hit.map(rel), rel(raw.hit), lens).unwrap();
        for size in FollowSize::ALL {
            let (a, b) = (cook_attack(&raw, size, 360.0, &p), cook_attack(&baked, size, 360.0, &p));
            assert!((a.length - b.length).abs() < 1e-5 && (a.hit.0 - b.hit.0).abs() < 1e-5 && (a.hit.1 - b.hit.1).abs() < 1e-5, "{size:?}");
            assert!(approx_windows(&a.windows, &b.windows), "{size:?}");
        }
        // A missing size takes the first present length; none at all is an error.
        let k = AttackKeys::from_strike(0.1, 0.2, None, 0.5, [None, Some(0.3), None]).unwrap();
        assert_eq!(k.follows, [(0.5, 0.8); 3]);
        assert!(AttackKeys::from_strike(0.1, 0.2, None, 0.5, [None; 3]).is_err());
        assert!(AttackKeys::from_strike(0.3, 0.2, None, 0.5, [Some(0.3); 3]).is_err(), "out of order");
        assert_eq!(FollowSize::of_slot("attack.sword_1h.slash.medium"), Some(FollowSize::Medium));
        assert_eq!(FollowSize::of_slot("attack.sword_1h.slash"), None);
    }
}
