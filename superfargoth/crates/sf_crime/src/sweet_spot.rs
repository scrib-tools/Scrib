//! The sweet spot challenge (crime-locks.md "The first two kinds"; Skyrim, Kingdom Come: Deliverance 2): find the
//! hidden angle with the pick, turn the cylinder.
//!
//! - **Input**: axis 0 moves the pick (full scale = `aim_deg_s`), only while the cylinder rests; button [`TURN`] turns
//!   it (held, or a press starts and stops it when `hold_to_turn` is 0).
//! - **Spot**: each notch has its angle from the start's seed, inside the pick's half circle ([`AIM_LIMIT_DEG`] each
//!   way). Its window lerps `window_min_deg..window_max_deg` by the start's `term01`, times `window_scale`.
//! - **Turn**: inside the window the cylinder turns fully in `turn_s` and the notch is set; up to `partial_deg` beyond
//!   it turns part way (the nearer, the further: the cue), else not at all. Pushing against that stop for `jam_s` is a
//!   `Jam`, or a `Snap` by the start's `break_chance` times `break_scale`; pushing on jams again. Letting go turns it
//!   back in `return_s`.
//! - **End**: `notches.<rank>` set notches are `Success`. A snap keeps `floor(done × keep_on_break)` of them.
//!
//! Whole numbers only (milli-degrees, millionths of a turn, ticks): the same start and inputs give the same events on
//! every machine.

use crate::challenge::{
    ChallengeEnd, ChallengeEvent, ChallengeInput, ChallengeSolver, ChallengeStart, ParamDef, Params, SolverState,
};
use crate::lock::{roll_percent, splitmix64};

/// The solver's id (a kind's `solver`) and its view's.
pub const SWEET_SPOT: &str = "sweet_spot";
/// `ChallengeInput::buttons` bit: turn the cylinder.
pub const TURN: u8 = 1;
/// The pick moves this far each way from upright.
pub const AIM_LIMIT_DEG: i64 = 90; // tunables: const (the half circle the pick can point to)

const MDEG: i64 = 1000; // tunables: const (unit: milli-degrees)
const FULL: i64 = 1_000_000; // tunables: const (unit: millionths of a full turn)
const TICKS_PER_S: f32 = 60.0; // tunables: const (the fixed step, 60 Hz)

const fn param(name: &'static str, unit: &'static str, min: f32, max: f32, default: f32) -> ParamDef {
    ParamDef { name, unit, min, max, default }
}

/// Every number a sweet spot kind can set (`challenges.ron`).
// tunables: const (declarations with unit, range and default; the values are the kind records')
const PARAMS: &[ParamDef] = &[
    param("window_min_deg", "deg", 1.0, 180.0, 6.0),
    param("window_max_deg", "deg", 1.0, 180.0, 40.0),
    param("window_scale", "x", 0.1, 10.0, 1.0),
    param("partial_deg", "deg", 0.0, 90.0, 15.0),
    param("aim_deg_s", "deg/s", 10.0, 7200.0, 720.0),
    param("turn_s", "s", 0.05, 10.0, 1.0),
    param("return_s", "s", 0.05, 10.0, 0.25),
    param("jam_s", "s", 0.05, 10.0, 0.6),
    param("break_scale", "x", 0.0, 10.0, 1.0),
    param("hold_to_turn", "0/1", 0.0, 1.0, 1.0),
    param("notches.novice", "steps", 1.0, 10.0, 1.0),
    param("notches.apprentice", "steps", 1.0, 10.0, 1.0),
    param("notches.adept", "steps", 1.0, 10.0, 2.0),
    param("notches.expert", "steps", 1.0, 10.0, 2.0),
    param("notches.master", "steps", 1.0, 10.0, 3.0),
];

/// The solver's state, in [`SolverState`]'s order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct State {
    /// The pick, milli-degrees from upright.
    aim: i64,
    /// The cylinder, millionths of a turn to the next notch.
    turn: i64,
    /// Ticks pushed against a stop.
    push: i64,
    done: i64,
    of: i64,
    /// Jams so far (each break roll has its own seed).
    jams: i64,
    /// Whether the cylinder is being turned, and the button's last state.
    turning: i64,
    held: i64,
    /// A notch was just set: the button must come up before the next turn.
    wait: i64,
}

impl State {
    fn read(s: &SolverState) -> Self {
        let at = |i: usize| s.0.get(i).copied().unwrap_or(0);
        Self { aim: at(0), turn: at(1), push: at(2), done: at(3), of: at(4), jams: at(5), turning: at(6), held: at(7), wait: at(8) }
    }

    fn write(self) -> SolverState {
        SolverState(vec![self.aim, self.turn, self.push, self.done, self.of, self.jams, self.turning, self.held, self.wait])
    }
}

/// What a view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SweetSpotView {
    /// The pick, degrees from upright (right positive).
    pub aim_deg: f32,
    /// The cylinder, 0..=1 to the next notch.
    pub turn01: f32,
    /// The pick strains against a stop, 0..=1 to the jam.
    pub strain01: f32,
    pub done: u8,
    pub of: u8,
}

#[allow(clippy::cast_possible_truncation)] // params are range-checked, far inside i64
fn whole(v: f32) -> i64 {
    v.round() as i64
}

/// Ticks of a duration, at least one.
fn ticks(seconds: f32) -> i64 {
    whole(seconds * TICKS_PER_S).max(1)
}

/// Width of the spot's window, milli-degrees.
#[allow(clippy::cast_precision_loss)] // small whole numbers
fn window(s: &ChallengeStart, p: &Params) -> i64 {
    let (min, max) = (p.get("window_min_deg"), p.get("window_max_deg"));
    let deg = (max - min).mul_add(s.term01.clamp(0.0, 1.0), min) * p.get("window_scale");
    whole(deg * MDEG as f32).clamp(MDEG, 2 * AIM_LIMIT_DEG * MDEG)
}

/// The spot's angle of notch `done`, milli-degrees: the whole window lies in the pick's reach.
fn spot(s: &ChallengeStart, done: i64, window: i64) -> i64 {
    let room = 2 * AIM_LIMIT_DEG * MDEG - window;
    let r = splitmix64(s.seed ^ splitmix64(done.unsigned_abs().wrapping_add(1)));
    let at = i64::try_from(r % (room.unsigned_abs() + 1)).unwrap_or(0);
    at - room / 2
}

/// How far the cylinder turns with the pick at `aim`: full inside the window, less over `partial`, else none.
fn reach(aim: i64, spot: i64, window: i64, partial: i64) -> i64 {
    let beyond = (aim - spot).abs() - window / 2;
    if beyond <= 0 {
        FULL
    } else if beyond < partial {
        FULL * (partial - beyond) / partial
    } else {
        0
    }
}

fn notches(rank: u8, p: &Params) -> i64 {
    let name = match rank {
        0 => "notches.novice",
        1 => "notches.apprentice",
        2 => "notches.adept",
        3 => "notches.expert",
        _ => "notches.master",
    };
    whole(p.get(name)).max(1)
}

/// The sweet spot mechanic (module docs).
#[derive(Clone, Copy, Debug, Default)]
pub struct SweetSpotSolver;

impl SweetSpotSolver {
    /// The state a view draws.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // small whole numbers
    pub fn view(st: &SolverState, p: &Params) -> SweetSpotView {
        let s = State::read(st);
        SweetSpotView {
            aim_deg: s.aim as f32 / MDEG as f32,
            turn01: s.turn as f32 / FULL as f32,
            strain01: (s.push as f32 / ticks(p.get("jam_s")) as f32).clamp(0.0, 1.0),
            done: u8::try_from(s.done).unwrap_or(u8::MAX),
            of: u8::try_from(s.of).unwrap_or(u8::MAX),
        }
    }

    /// The middle of the current notch's spot, degrees from upright (tests and debug tools; never shown to a player).
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // small whole numbers
    pub fn spot_deg(st: &SolverState, s: &ChallengeStart, p: &Params) -> f32 {
        spot(s, State::read(st).done, window(s, p)) as f32 / MDEG as f32
    }
}

impl ChallengeSolver for SweetSpotSolver {
    fn params(&self) -> &'static [ParamDef] {
        PARAMS
    }

    fn start(&self, s: &ChallengeStart, p: &Params) -> SolverState {
        State { of: notches(s.rank, p), ..State::default() }.write()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // whole notches, 0..=10
    fn step(
        &self,
        st: &mut SolverState,
        s: &ChallengeStart,
        p: &Params,
        input: Option<&ChallengeInput>,
        events: &mut Vec<ChallengeEvent>,
    ) -> Option<ChallengeEnd> {
        let mut now = State::read(st);
        let input = input.copied().unwrap_or_default();
        let down = input.buttons & TURN != 0;
        let pressed = down && now.held == 0;
        now.held = i64::from(down);
        if now.wait != 0 && !down {
            now.wait = 0;
        }
        now.turning = if now.wait != 0 {
            0
        } else if p.get("hold_to_turn") >= 0.5 {
            i64::from(down)
        } else {
            now.turning ^ i64::from(pressed)
        };

        if now.turning == 0 {
            now.push = 0;
            now.turn = (now.turn - FULL / ticks(p.get("return_s"))).max(0);
            if now.turn == 0 {
                let per_tick = whole(p.get("aim_deg_s") * MDEG as f32 / TICKS_PER_S);
                let limit = AIM_LIMIT_DEG * MDEG;
                now.aim = (now.aim + i64::from(input.axes[0]) * per_tick / i64::from(i16::MAX)).clamp(-limit, limit);
            }
            *st = now.write();
            return None;
        }

        let window = window(s, p);
        let stop = reach(now.aim, spot(s, now.done, window), window, whole(p.get("partial_deg") * MDEG as f32));
        now.turn = (now.turn + (FULL / ticks(p.get("turn_s"))).max(1)).min(stop);
        let mut end = None;
        if now.turn >= FULL {
            now.done += 1;
            now.turn = 0;
            now.push = 0;
            now.turning = 0;
            now.wait = 1;
            events.push(ChallengeEvent::Step { done: u8::try_from(now.done).unwrap_or(u8::MAX), of: u8::try_from(now.of).unwrap_or(u8::MAX) });
            if now.done >= now.of {
                end = Some(ChallengeEnd::Success);
            }
        } else if now.turn >= stop {
            now.push += 1;
            if now.push >= ticks(p.get("jam_s")) {
                now.push = 0;
                now.jams += 1;
                let seed = splitmix64(s.seed ^ splitmix64((u64::from(s.attempt) << 32) ^ now.jams.unsigned_abs()));
                if roll_percent(seed) < s.break_chance * p.get("break_scale") * 100.0 {
                    now.turn = 0;
                    now.turning = 0;
                    now.wait = 1;
                    now.done = (now.done as f32 * s.keep_on_break.clamp(0.0, 1.0)).floor() as i64;
                    events.push(ChallengeEvent::Snap);
                } else {
                    events.push(ChallengeEvent::Jam);
                }
            }
        }
        *st = now.write();
        end
    }

    #[allow(clippy::cast_precision_loss)] // whole notches, 0..=10
    fn progress(&self, st: &SolverState) -> f32 {
        let s = State::read(st);
        if s.of <= 0 { 0.0 } else { (s.done as f32 / s.of as f32).clamp(0.0, 1.0) }
    }
}
