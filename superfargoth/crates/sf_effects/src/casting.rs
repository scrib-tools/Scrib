//! How a spell is cast (magic.md "Casting"): a field of the spell's data, never one rule for all, and the clock that runs
//! it. The spell keeps the time; the body follows.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use smallvec::SmallVec;

use crate::active::ActorRef;
use crate::book::SourceTable;
use crate::op::EffectOp;
use crate::rules::{CastFailReason, seed};
use crate::step::ticks_for;

/// Salt of a clocked cast's seed, so it rolls apart from what else its caster does on the tick.
const CAST_SEED_SALT: u64 = 1 << 61; // tunables: const (seed layout)

/// The way a spell leaves the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Casting {
    /// On the tick of the press.
    #[default]
    Instant,
    /// That many seconds after the press, held or not.
    WindUp {
        seconds: f32,
        #[serde(default = "stagger")]
        breaks: Breaks,
    },
    /// After `wind_up_s`, and again every `every_s` while the button is held, for `longest_s` from the first at most.
    Held {
        #[serde(default)]
        wind_up_s: f32,
        every_s: f32,
        longest_s: f32,
        #[serde(default)]
        breaks: Breaks,
    },
}

/// What breaks a cast under way, beside death, silence and travel, which always do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Breaks {
    /// Any landed, unguarded harm.
    #[default]
    Hit,
    /// Only a hit that forces a reaction.
    Stagger,
    Never,
}

pub(crate) fn stagger() -> Breaks {
    Breaks::Stagger
}

/// A cast under way. One per caster, not saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastClock {
    pub source: RecordId,
    pub phase: CastPhase,
    /// The tick of the press.
    pub started: u32,
    /// The last release's; the first is 0.
    pub pulse: u16,
}

/// Where a cast stands; all in fixed ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastPhase {
    /// It leaves at `until`.
    Winding { until: u32 },
    /// It left, does so again at `next`, and is over at `until`.
    Holding { next: u32, until: u32 },
}

/// What happens to a caster.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastInput {
    /// Starts a cast; while another is under way it does nothing.
    Press(RecordId),
    LetGo,
    /// A blow that landed. A guarded one is no harm; `staggered`: it forces a reaction.
    Harmed { staggered: bool, guarded: bool },
    /// Dead, or somewhere else.
    Gone,
}

/// What broke a cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BrokenBy {
    Harm,
    Silence,
    Gone,
}

/// What a cast did on a tick. After `Started` it ends in exactly one of `Done`, `Broke` and `Refused`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastStep {
    Started,
    /// It leaves the hand, for the first time (0) or once more.
    Release { pulse: u16 },
    /// All of it left, or the button was let go.
    Done,
    /// Nothing more leaves; what had not left cost nothing.
    Broke(BrokenBy),
    /// It may not start, or not leave (once more): no resource, on cooldown, not known.
    Refused(CastFailReason),
}

/// The steps of one tick in order, each with its spell.
pub type CastSteps = SmallVec<[(RecordId, CastStep); 3]>;

/// What the clock reads.
#[derive(Clone, Copy)]
pub struct CastEnv<'a> {
    pub sources: &'a SourceTable,
    /// Why the caster cannot release the source as this pulse ([`crate::refusal`]).
    pub refusal: &'a dyn Fn(&RecordId, u16) -> Option<CastFailReason>,
    /// The caster carries [`crate::SILENCED`].
    pub silenced: bool,
    pub tick: u32,
    pub dt: f32,
}

impl std::fmt::Debug for CastEnv<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CastEnv").field("silenced", &self.silenced).field("tick", &self.tick).finish_non_exhaustive()
    }
}

impl CastEnv<'_> {
    fn casting(&self, source: &RecordId) -> Result<Casting, CastFailReason> {
        let def = self.sources.get(source).ok_or(CastFailReason::UnknownSource)?;
        // Such a source leaves with the game's cast move, not with a clock.
        def.casting.ok_or(CastFailReason::NotCastable)
    }
}

/// One fixed tick of one caster: what happened in order ([`cast_input`]), then the time ([`cast_time`]). So a cast that breaks
/// on the tick it was due does not leave, and a held one that is tapped leaves once.
pub fn run_cast(clock: &mut Option<CastClock>, input: &[CastInput], env: &CastEnv<'_>) -> CastSteps {
    let mut out: CastSteps = input.iter().flat_map(|input| cast_input(clock, input, env)).collect();
    out.extend(cast_time(clock, env));
    out
}

/// One thing that happens to a caster; for a host that must know which one a step answers.
pub fn cast_input(clock: &mut Option<CastClock>, input: &CastInput, env: &CastEnv<'_>) -> CastSteps {
    let mut out = CastSteps::new();
    silence(clock, env, &mut out);
    let casting = clock.as_ref().and_then(|c| env.casting(&c.source).ok());
    match input {
        CastInput::Press(source) if clock.is_none() => press(clock, source, env, &mut out),
        CastInput::Press(_) => {}
        CastInput::LetGo => {
            if matches!(casting, Some(Casting::Held { .. })) {
                end(clock, CastStep::Done, &mut out);
            }
        }
        CastInput::Harmed { staggered, guarded } => {
            let Some(Casting::WindUp { breaks, .. } | Casting::Held { breaks, .. }) = casting else { return out };
            let broken = match breaks {
                Breaks::Hit => *staggered || !guarded,
                Breaks::Stagger => *staggered,
                Breaks::Never => false,
            };
            if broken {
                end(clock, CastStep::Broke(BrokenBy::Harm), &mut out);
            }
        }
        CastInput::Gone => end(clock, CastStep::Broke(BrokenBy::Gone), &mut out),
    }
    out
}

/// The time of one tick, after all its [`cast_input`]s.
pub fn cast_time(clock: &mut Option<CastClock>, env: &CastEnv<'_>) -> CastSteps {
    let mut out = CastSteps::new();
    silence(clock, env, &mut out);
    pass(clock, env, &mut out);
    out
}

fn silence(clock: &mut Option<CastClock>, env: &CastEnv<'_>, out: &mut CastSteps) {
    if env.silenced {
        end(clock, CastStep::Broke(BrokenBy::Silence), out);
    }
}

fn end(clock: &mut Option<CastClock>, step: CastStep, out: &mut CastSteps) {
    out.extend(clock.take().map(|c| (c.source, step)));
}

fn press(clock: &mut Option<CastClock>, source: &RecordId, env: &CastEnv<'_>, out: &mut CastSteps) {
    let casting = env.casting(source).and_then(|casting| (env.refusal)(source, 0).map_or(Ok(casting), Err));
    let wind_up = match casting {
        Err(reason) => return out.push((source.clone(), CastStep::Refused(reason))),
        Ok(Casting::Instant) => 0.0,
        Ok(Casting::WindUp { seconds, .. }) => seconds,
        Ok(Casting::Held { wind_up_s, .. }) => wind_up_s,
    };
    out.push((source.clone(), CastStep::Started));
    let until = env.tick.saturating_add(ticks_for(wind_up, env.dt));
    *clock = Some(CastClock { source: source.clone(), phase: CastPhase::Winding { until }, started: env.tick, pulse: 0 });
    pass(clock, env, out);
}

/// Whatever is due by the time alone.
fn pass(clock: &mut Option<CastClock>, env: &CastEnv<'_>, out: &mut CastSteps) {
    let Some(c) = clock else { return };
    let pulse = match c.phase {
        CastPhase::Holding { until, .. } if env.tick >= until => return end(clock, CastStep::Done, out),
        CastPhase::Winding { until } if env.tick >= until => 0,
        CastPhase::Holding { next, .. } if env.tick >= next => c.pulse.saturating_add(1),
        _ => return,
    };
    let casting = env.casting(&c.source).and_then(|casting| (env.refusal)(&c.source, pulse).map_or(Ok(casting), Err));
    let casting = match casting {
        Err(reason) => return end(clock, CastStep::Refused(reason), out),
        Ok(casting) => casting,
    };
    out.push((c.source.clone(), CastStep::Release { pulse }));
    let Casting::Held { every_s, longest_s, .. } = casting else { return end(clock, CastStep::Done, out) };
    let until = match c.phase {
        CastPhase::Holding { until, .. } => until,
        CastPhase::Winding { .. } => env.tick.saturating_add(ticks_for(longest_s, env.dt)),
    };
    c.phase = CastPhase::Holding { next: env.tick.saturating_add(ticks_for(every_s, env.dt).max(1)), until };
    c.pulse = pulse;
}

/// A release of `source` did not go off (a fizzle): a hold ends there.
pub fn cast_failed(clock: &mut Option<CastClock>, source: &RecordId, reason: CastFailReason) -> Option<(RecordId, CastStep)> {
    clock.take_if(|c| c.source == *source).map(|c| (c.source, CastStep::Refused(reason)))
}

/// What a [`CastStep::Release`] of `caster` runs on the same tick; touch entries strike `target`.
#[must_use]
pub fn release_op(caster: ActorRef, source: RecordId, pulse: u16, target: Option<ActorRef>, tick: u32) -> EffectOp {
    EffectOp::Pulse { source, target, rolls: seed(tick, caster, CAST_SEED_SALT | u64::from(pulse)), pulse }
}
