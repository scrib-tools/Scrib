//! Runs the move operators of a goal, one after the other, for a host that steps its own walk (a directive, a reaction).

use sf_ai::{
    ExecConfig, ExecContext, ExecOutput, LinkCross, LinkInput, MoveOperatorIds, OperatorExec, OperatorKind, OperatorStatus,
};

/// Operator transitions one tick may run (a finished `Face` or an already-reached point hands over
/// to the next operator in the same tick).
// tunables: const (loop bound: bounds the work per tick; a goal is at most two operators)
const MAX_TRANSITIONS: usize = 3;

/// Runs up to two operators in a row (a goal's `[first, second]`, as `sf_ai`'s search and react
/// goals give them) through the move executors.
#[derive(Debug, Default)]
pub struct OpRunner {
    queue: [Option<OperatorKind>; 2],
    active: Option<OperatorExec>,
    /// Whether `active` has not been stepped yet (the corridor's state belongs to the last goal).
    fresh: bool,
    walking: bool,
    /// An operator of this goal failed.
    failed: bool,
    /// A `Traverse` of this goal crossed its link (`AI12d`: kept for the caller, [`Self::take_cross`]).
    crossed: Option<LinkCross>,
}

/// One [`OpRunner::step`].
pub enum RunStep {
    Running(ExecOutput),
    /// Every operator ended; `failed` if one did not succeed.
    Done { failed: bool },
}

impl OpRunner {
    pub fn start(&mut self, ops: [Option<OperatorKind>; 2]) {
        *self = Self { queue: ops, ..Self::default() };
    }

    /// The link of the running `Traverse`, if one runs: what [`Self::feed_link`] feeds.
    pub fn active_link(&self) -> Option<(sf_world::LinkId, sf_nav::LinkSide)> {
        self.active.as_ref().and_then(OperatorExec::link)
    }

    /// Feeds the running `Traverse` (none: ignored) its link's state and view for the next step.
    pub fn feed_link(&mut self, input: LinkInput) {
        if let Some(active) = &mut self.active {
            active.feed_link(input);
        }
    }

    /// The link a `Traverse` of this goal crossed, once.
    pub fn take_cross(&mut self) -> Option<LinkCross> {
        self.crossed.take()
    }

    pub fn step(&mut self, ctx: &ExecContext, cfg: &ExecConfig, ops: MoveOperatorIds) -> RunStep {
        let mut last = None;
        for _ in 0..MAX_TRANSITIONS {
            if self.active.is_none() {
                let Some(kind) = self.queue.iter_mut().find_map(Option::take) else {
                    return RunStep::Done { failed: self.failed };
                };
                let id = ops.of(&kind);
                self.walking = id == ops.move_to;
                self.active = Some(OperatorExec::new(id, kind));
                self.fresh = true;
            }
            let active = self.active.as_mut().expect("set above");
            // A new operator's first step: the corridor's arrival or failure is the last goal's.
            let step_ctx;
            let ctx = if self.fresh && matches!(ctx.nav, sf_ai::NavMoveState::Arrived | sf_ai::NavMoveState::Failed) {
                step_ctx = ExecContext { nav: sf_ai::NavMoveState::Idle, ..ctx.clone() };
                &step_ctx
            } else {
                ctx
            };
            self.fresh = false;
            let out = active.step(ctx, cfg);
            if out.cross.is_some() {
                self.crossed.clone_from(&out.cross);
            }
            let status = out.operator.map_or(OperatorStatus::Succeeded, |o| o.status);
            if status == OperatorStatus::Running {
                return RunStep::Running(out);
            }
            self.failed |= status != OperatorStatus::Succeeded;
            self.active = None;
            last = Some(out);
        }
        last.map_or(RunStep::Done { failed: self.failed }, RunStep::Running)
    }
}
