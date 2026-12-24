//! What a [`SetupRun`] says about the parts of its work (`setup_parts.rs`), and what it keeps of them when a step ends.

use super::{SetupCheck, SetupKind, SetupReason, SetupRun, SetupState, SetupStep};
use crate::progress::{WorkFailure, WorkTime};
use crate::setup_parts::{PartNow, PartState, SetupPartDef, failures_of, owner, ran, stock_of};

/// The parts of `step`; one without any is one itself, of all its stages.
fn part_defs(step: &SetupStep) -> Vec<SetupPartDef> {
    let SetupKind::Work { stages, parts, .. } = &step.def.kind else { return Vec::new() };
    if !parts.is_empty() {
        return parts.clone();
    }
    vec![SetupPartDef {
        id: step.id.clone(),
        label: step.def.label.clone(),
        work: stages.iter().map(|s| s.id.clone()).collect(),
        can_wait: !step.def.required,
        ..SetupPartDef::default()
    }]
}

impl SetupRun {
    /// The parts of the work, by step and in the order of their records, as of now. A step without parts is one itself.
    #[must_use]
    pub fn parts(&self) -> Vec<PartNow> {
        self.plan.steps.iter().filter(|step| !self.left_out(step)).flat_map(|step| self.parts_of(step)).collect()
    }

    pub(super) fn parts_of(&self, step: &SetupStep) -> Vec<PartNow> {
        let defs = part_defs(step);
        let busy = matches!(self.state, SetupState::Working | SetupState::Stopping);
        let working = busy && self.now.step == step.id;
        let ((times, now), told) = if working { (self.progress.works(), self.progress.failures()) } else { Default::default() };
        let check = self.checks.get(&step.id);
        let content = (!working).then(|| self.made_from(&step.id)).flatten();
        let part = |(n, def): (usize, &SetupPartDef)| {
            let kept = self.choices.parts.get(&step.id).and_then(|parts| parts.get(&def.id)).cloned().unwrap_or_default();
            let stock = self.stocks.get(&step.id).map(|stocks| stock_of(&defs, n, stocks));
            let ran = ran(def, &times, now);
            let failures = if working && ran.begun { failures_of(&defs, n, &told) } else { kept.failures };
            let state = if working {
                match ran {
                    _ if ran.running => PartState::Running,
                    _ if !ran.whole => PartState::Waiting,
                    _ if failures.is_empty() => PartState::Ready,
                    _ => PartState::Failed,
                }
            } else if busy && self.queue.contains(&step.id) {
                PartState::Waiting
            } else if !failures.is_empty() {
                PartState::Failed
            } else if check == Some(&Ok(SetupCheck::Done)) {
                PartState::Ready
            } else if !def.steps.is_empty() && stock.is_some_and(|s| s.count == 0) {
                PartState::Missing
            } else if kept.made_from.is_some() && kept.made_from == content {
                // It ended, though the whole did not.
                PartState::Ready
            } else if matches!(check, Some(Ok(SetupCheck::Missing)) | None) && stock.is_none_or(|s| s.count == 0) {
                PartState::Missing
            } else {
                PartState::ToCheck
            };
            #[allow(clippy::cast_precision_loss, reason = "seconds of work")]
            let last = kept.seconds.map(|s| s as f64);
            PartNow {
                step: step.id.clone(),
                id: def.id.clone(),
                label: def.label.clone(),
                without: def.without.clone(),
                can_wait: def.can_wait,
                state,
                seconds: if ran.begun { Some(ran.seconds) } else { last },
                stock,
                failures,
            }
        };
        defs.iter().enumerate().map(part).collect()
    }

    /// What the run of `step` that just ended says about its parts goes to the choices; `broke`: why it broke off, told on what ran then.
    pub(super) fn keep_parts(&mut self, step: &str, broke: Option<&str>, (times, now): &(Vec<WorkTime>, f64)) {
        let Some(defs) = self.step(step).map(part_defs) else { return };
        let mut failures = self.progress.failures();
        if let Some(why) = broke {
            let open = times.iter().filter(|t| t.ended.is_none() && owner(&defs, &t.id).is_some());
            failures.extend(open.map(|t| WorkFailure { step: t.id.clone(), line: why.to_owned() }));
        }
        for failure in failures.iter().filter(|f| owner(&defs, &f.step).is_none()) {
            self.issues.push((step.to_owned(), SetupReason::Said(format!("no part has `{}`: {}", failure.step, failure.line))));
        }
        let content = self.made_from(step);
        let kept = self.choices.parts.entry(step.to_owned()).or_default();
        for (n, def) in defs.iter().enumerate() {
            let (ran, failures) = (ran(def, times, *now), failures_of(&defs, n, &failures));
            if !ran.begun && failures.is_empty() {
                continue;
            }
            let part = kept.entry(def.id.clone()).or_default();
            part.failures = failures;
            part.made_from = None;
            if ran.whole {
                part.made_from.clone_from(&content);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "seconds of work, not negative")]
                let seconds = ran.seconds.round() as u64;
                part.seconds = Some(seconds);
            }
        }
    }
}
