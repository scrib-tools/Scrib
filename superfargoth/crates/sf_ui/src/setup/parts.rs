//! What a [`SetupRun`] says about the parts of its work (`setup_parts.rs`), and what it keeps of them when a step ends.

use std::collections::BTreeMap;

use super::{SetupCheck, SetupKind, SetupReason, SetupRun, SetupStage, SetupState, SetupStep};
use crate::progress::{LOOK_STAGE, WorkFailure, WorkTime};
use crate::setup_parts::{PartKept, PartNow, PartState, SetupPartDef, failures_of, owner, ran, stock_of};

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

    /// The parts of `step` for its run: one that is prepared again has the look over its products as work too.
    fn defs_now(&self, step: &SetupStep) -> Vec<SetupPartDef> {
        let mut defs = part_defs(step);
        for def in defs.iter_mut().filter(|def| self.kept(&step.id, &def.id).is_some_and(|kept| kept.again)) {
            def.work.push(LOOK_STAGE.to_owned());
        }
        defs
    }

    /// The kinds of product of the parts of `step` that are prepared again.
    pub(super) fn kinds_again(&self, step: &str) -> Vec<String> {
        let defs = self.step(step).map(part_defs).unwrap_or_default();
        defs.into_iter().filter(|def| self.kept(step, &def.id).is_some_and(|kept| kept.again)).flat_map(|def| def.steps).collect()
    }

    /// Whether [`Self::prepare_again`] is there for the parts of the work.
    #[must_use]
    pub fn part_by_part(&self) -> bool {
        self.plan.steps.iter().any(|step| self.looks_over(&step.id))
    }

    fn looks_over(&self, step: &str) -> bool {
        let Some(SetupKind::Work { run, .. }) = self.step(step).map(|s| &s.def.kind) else { return false };
        self.plan.verbs.0.get(run).is_some_and(|verb| verb.looks_over)
    }

    /// Prepares `part` of `step` again: a run begins that looks over what there is of it, makes what is damaged or gone anew and then looks at
    /// everything. One that is left is taken back first. Not while anything runs or is looked at. Whether it began.
    pub fn prepare_again(&mut self, step: &str, part: &str) -> bool {
        let still = matches!(self.state, SetupState::Ready { .. } | SetupState::Failed { .. } | SetupState::Finished { .. });
        let known = self.step(step).is_some_and(|s| part_defs(s).iter().any(|def| def.id == part));
        if !still || !known || !self.looks_over(step) || !matches!(self.checks.get(step), Some(Ok(_))) {
            return false;
        }
        self.take_back(step, part);
        let work = self.to_do(&[step.to_owned()]);
        if !work.iter().any(|id| id == step) {
            return false;
        }
        // Remembered as the run begins, so a stop or a kill on the way leaves it asked for, and not called made.
        let kept = self.choices.parts.entry(step.to_owned()).or_default().entry(part.to_owned()).or_default();
        (kept.again, kept.made_from) = (true, None);
        self.begin(work);
        true
    }

    fn kept(&self, step: &str, part: &str) -> Option<&PartKept> {
        self.choices.parts.get(step)?.get(part)
    }

    fn is_left(&self, step: &str, part: &str) -> bool {
        self.kept(step, part).is_some_and(|kept| kept.left)
    }

    /// Whether the player left any part of `step` for later.
    pub(super) fn leaves(&self, step: &str) -> bool {
        self.choices.parts.get(step).is_some_and(|parts| parts.values().any(|kept| kept.left))
    }

    /// Whether `step`, which the game can do without, is left with all its parts: then it does not run. A step that is needed runs and is
    /// told what it goes without, so that its verb says how it stands.
    pub(super) fn all_left(&self, step: &str) -> bool {
        let defs = self.step(step).map(part_defs).unwrap_or_default();
        !self.wanted.contains(step) && !defs.is_empty() && defs.iter().all(|def| self.is_left(step, &def.id))
    }

    /// Whether every part of `step` that is not left was made from what is there now; `clean`: and nothing of them failed.
    fn rest_made(&self, step: &str, clean: bool) -> bool {
        let Some(content) = self.made_from(step) else { return false };
        let made = |kept: &PartKept| kept.left || kept.made_from.as_ref() == Some(&content) && (!clean || kept.failures.is_empty());
        self.step(step).map(part_defs).unwrap_or_default().iter().all(|def| self.kept(step, &def.id).is_some_and(made))
    }

    pub(super) fn done_but_left(&self, step: &str) -> bool {
        self.checks.get(step) == Some(&Ok(SetupCheck::DoneButLeft)) && self.rest_made(step, false)
    }

    /// The names of the work of `step` that is left.
    pub(super) fn left_works(&self, step: &str) -> Vec<String> {
        let defs = self.step(step).map(part_defs).unwrap_or_default();
        defs.into_iter().filter(|def| self.is_left(step, &def.id)).flat_map(|def| def.work).collect()
    }

    /// The stages of the run under way with what each costs ([`SetupStage::holds`]).
    pub(crate) fn weights(&self) -> Vec<(String, f32)> {
        let mut weights = Vec::new();
        for step in self.ran.iter().filter_map(|id| self.step(id)) {
            let SetupKind::Work { stages, .. } = &step.def.kind else { continue };
            let left = self.left_works(&step.id);
            let cost = |stage: &SetupStage| match &stage.holds {
                _ if left.contains(&stage.id) => 0.0,
                holds if holds.is_empty() => stage.weight,
                holds => holds.iter().filter(|(work, _)| !left.contains(work)).map(|(_, w)| w).sum::<f32>().min(stage.weight),
            };
            weights.extend(stages.iter().map(|stage| (format!("{}/{}", step.id, stage.id), cost(stage))));
        }
        weights
    }

    /// Everything of `step` is made, whoever made it: nothing is left any more, but for what could not be made. Whether that is news.
    pub(super) fn none_left(&mut self, step: &str) -> bool {
        let mut news = false;
        for kept in self.choices.parts.get_mut(step).into_iter().flat_map(|parts| parts.values_mut()) {
            news |= kept.left && kept.failures.is_empty();
            kept.left &= !kept.failures.is_empty();
        }
        news
    }

    /// What the file of the choices leaves for later and no record lets wait is told and not left.
    pub(super) fn forget_wrong_left(&mut self) {
        let steps: BTreeMap<String, Vec<SetupPartDef>> = self.plan.steps.iter().map(|s| (s.id.clone(), part_defs(s))).collect();
        for (step, parts) in &mut self.choices.parts {
            let may = |id: &str| steps.get(step).is_some_and(|defs| defs.iter().any(|def| def.id == id && def.can_wait));
            for (id, kept) in parts.iter_mut().filter(|(id, kept)| kept.left && !may(id)) {
                kept.left = false;
                self.issues.push((step.clone(), SetupReason::Said(format!("no part `{id}` that can be left for later"))));
            }
        }
    }

    /// Leaves `part` of `step` for later, where it may wait and its work has not begun: whether it is left now. What an earlier run made of it
    /// stays. Remembered for the next starts.
    pub fn leave(&mut self, step: &str, part: &str) -> bool {
        let parts = self.step(step).map(|s| self.parts_of(s)).unwrap_or_default();
        if !parts.iter().any(|p| p.id == part && p.can_leave) {
            return false;
        }
        let works = self.step(step).map(part_defs).unwrap_or_default().into_iter().find(|def| def.id == part).map(|def| def.work).unwrap_or_default();
        // Its work may have begun since the look.
        if self.at_work_on(step) && !self.progress.leave(&works) {
            return false;
        }
        let kept = self.choices.parts.entry(step.to_owned()).or_default().entry(part.to_owned()).or_default();
        (kept.left, kept.again, kept.made_from) = (true, false, None);
        // A failure or a stop that is about nothing but what is left now: the player goes on without it, as in `start_without`. Not where the
        // work broke off before its end: the parts that were made are not listed for the game then, and a short run has to do that.
        let open = !self.plan.again && self.ended.contains(step) && self.checks.get(step) == Some(&Ok(SetupCheck::Changed { usable: true }));
        if open && !self.at_work_on(step) && self.rest_made(step, true) && let Some(content) = self.made_from(step) {
            self.choices.begun.remove(step);
            self.choices.accepted.insert(step.to_owned(), content);
            self.checks.insert(step.to_owned(), Ok(SetupCheck::Done));
        }
        self.after_choice();
        true
    }

    /// `part` of `step` is no longer left; whether it was. A run under way still makes it unless it has passed it by ([`Progress::passed_by`]).
    pub fn take_back(&mut self, step: &str, part: &str) -> bool {
        if !self.is_left(step, part) {
            return false;
        }
        if self.at_work_on(step) {
            let works = self.step(step).map(part_defs).unwrap_or_default().into_iter().find(|def| def.id == part).map(|def| def.work);
            self.progress.take_back(&works.unwrap_or_default());
        }
        if let Some(kept) = self.choices.parts.get_mut(step).and_then(|parts| parts.get_mut(part)) {
            kept.left = false;
        }
        // Done, but for a failure or a part the player went without.
        self.choices.accepted.remove(step);
        if let Some(check) = self.checks.get_mut(step).filter(|check| **check == Ok(SetupCheck::Done)) {
            *check = Ok(SetupCheck::Changed { usable: true });
        }
        self.after_choice();
        true
    }

    fn at_work_on(&self, step: &str) -> bool {
        matches!(self.state, SetupState::Working | SetupState::Stopping) && self.now.step == step
    }

    fn after_choice(&mut self) {
        self.remember();
        self.estimator.weigh(self.weights());
        if matches!(self.state, SetupState::Ready { .. } | SetupState::Failed { .. } | SetupState::Finished { .. }) {
            self.settle();
        }
    }

    pub(super) fn parts_of(&self, step: &SetupStep) -> Vec<PartNow> {
        let defs = self.defs_now(step);
        let busy = matches!(self.state, SetupState::Working | SetupState::Stopping);
        let working = busy && self.now.step == step.id;
        let ((times, now), told) = if working { (self.progress.works(), self.progress.failures()) } else { Default::default() };
        let check = self.checks.get(&step.id);
        let content = (!working).then(|| self.made_from(&step.id)).flatten();
        let passed = if working { self.progress.passed_by() } else { Vec::new() };
        let part = |(n, def): (usize, &SetupPartDef)| {
            let kept = self.choices.parts.get(&step.id).and_then(|parts| parts.get(&def.id)).cloned().unwrap_or_default();
            let stock = self.stocks.get(&step.id).map(|stocks| stock_of(&defs, n, stocks));
            let ran = ran(def, &times, now);
            let failures = if working && ran.begun { failures_of(&defs, n, &told) } else { kept.failures };
            let left = kept.left && !(working && ran.begun);
            // It ended, though the whole did not.
            let made = kept.made_from.is_some() && kept.made_from == content;
            let state = if left {
                PartState::Left
            } else if working && !ran.begun && def.work.iter().any(|w| passed.contains(w)) {
                // Taken back too late for this run.
                if stock.is_some_and(|s| s.count > 0) { PartState::ToCheck } else { PartState::Missing }
            } else if working {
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
            } else if check == Some(&Ok(SetupCheck::Done)) || made && check == Some(&Ok(SetupCheck::DoneButLeft)) {
                PartState::Ready
            } else if !def.steps.is_empty() && stock.is_some_and(|s| s.count == 0) {
                PartState::Missing
            } else if made {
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
                can_leave: def.can_wait
                    && self.state != SetupState::Stopping
                    && !(working && (ran.begun || kept.again))
                    && matches!(state, PartState::Missing | PartState::ToCheck | PartState::Waiting | PartState::Failed),
                state,
                seconds: if ran.begun { Some(ran.seconds) } else { last.filter(|_| !left) },
                stock,
                failures,
            }
        };
        defs.iter().enumerate().map(part).collect()
    }

    /// What the run of `step` that just ended says about its parts goes to the choices; `broke`: why it broke off, told on what ran then.
    pub(super) fn keep_parts(&mut self, step: &str, broke: Option<&str>, (times, now): &(Vec<WorkTime>, f64)) {
        let Some(defs) = self.step(step).map(|step| self.defs_now(step)) else { return };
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
                part.left = false;
                // What could not be looked at is asked for until it could.
                part.again &= !part.failures.is_empty();
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "seconds of work, not negative")]
                let seconds = ran.seconds.round() as u64;
                part.seconds = Some(seconds);
            }
        }
    }
}
