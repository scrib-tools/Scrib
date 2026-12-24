//! The game's schedule edges (slice `AI11e`, ai-schedules.md "Tiers and fast-forward"): the
//! framework walks each tier 1-2 stack's window edges ([`AiScheduleTick`], `AI11d`) and tier 0
//! takes them in its own step (`AI11c`); this module gives them Morrowind's stack rules.
//!
//! - **[`apply_edges`]**, `FixedUpdate` in [`AiScheduleSystems::Edges`] (after the tier-0
//!   promote, before the script pushes and the directive drive, so a pair pushed at 08:00 is
//!   served in that tick): [`AiScheduleTick::apply`] at the game clock through [`Renewing`]
//!   (`MorrowindPolicy`: a `Schedule` push cancels nothing and sits above the record packages,
//!   `AI11f`). A record repeat renewed by the stack's catch-up moves its extras and home
//!   ([`crate::logical`]'s `follow_renewed`); the edges' ends feed [`AiRuns`] (`GetAIPackageDone`
//!   sees a window's pair expire, as the drive's own ends).
//! - **[`seed_schedule`]**: a stack seeded mid-window gets that window's pair at once (an NPC first
//!   loaded at 10:00 inside an 08:00-20:00 window); [`crate::directives`]'s seed calls it. The edge
//!   system's cache then starts after `now`, so nothing is pushed twice.
//! - **Load**: `sf_ai_bevy::ai_load` drops the edge cache (the saved stacks hold every edge up to
//!   the save).
//!
//! No rules ([`AiSchedules`] absent, the case until the Morrowind patterns `MA8`): nothing is
//! pushed and nothing is snapshotted.

use bevy_ecs::prelude::*;
use bevy_log::debug;
use sf_ai::{DirectiveDone, DirectiveStack, StackPolicy, reconcile};
use sf_ai_bevy::{AiActor, AiScheduleTick, AiSchedules};
use sf_ids::GameInstant;
use sf_sky_bevy::GameClock;

use crate::directive_drive::DirectiveDrive;
use crate::directives::{AiPackageExtras, Renewing};
use crate::logical::follow_renewed;
use crate::script_ai::{AiRuns, Served, record_runs};

/// Puts the window `now` falls in on a freshly seeded `stack` (module docs); `true` if a pair was
/// pushed. Without `schedules`, nothing.
pub fn seed_schedule(
    stack: &mut DirectiveStack,
    schedules: Option<&AiSchedules>,
    now: GameInstant,
    policy: &dyn StackPolicy,
    events: &mut Vec<DirectiveDone>,
) -> bool {
    let Some(s) = schedules else {
        return false;
    };
    let sched = s.rules().schedule_of(stack.actor());
    if sched.is_none() {
        return false;
    }
    reconcile(stack, sched, s.calendar(), now, policy, events).pushed
}

/// `FixedUpdate`, [`AiScheduleSystems::Edges`]: one tick of window edges under Morrowind's rules
/// (module docs).
///
/// [`AiScheduleSystems::Edges`]: sf_ai_bevy::AiScheduleSystems::Edges
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn apply_edges(
    clock: Res<GameClock>,
    mut tick: AiScheduleTick,
    runs: Option<ResMut<AiRuns>>,
    mut served: Local<Vec<(sf_ids::ActorKey, Served)>>,
    mut actors: Query<(&AiActor, Option<&mut DirectiveDrive>, Option<&mut AiPackageExtras>)>,
) {
    served.clear();
    let notes = tick.has_rules() && runs.is_some();
    let policy = Renewing::default();
    let mut events = Vec::new();
    let stats = tick.apply_noting(clock.now, &policy, &mut events, &mut |s| {
        if notes {
            served.push((s.actor(), Served::of(s)));
        }
    });
    if stats.pushed + stats.cancelled > 0 {
        debug!("schedule edges: {} pair(s) pushed, {} cancelled, {} tier-0 woken", stats.pushed, stats.cancelled, stats.woken);
    }
    if events.is_empty() {
        return;
    }
    if let Some(mut runs) = runs {
        // Only the actors whose stacks ended something: the drive notes the rest this tick.
        served.retain(|(k, _)| events.iter().any(|e| e.actor == *k));
        record_runs(&mut runs, &served, &events);
    }
    follow_renewed(&policy.take(), &events, tick.directives(), &mut actors);
}
