//! Dialogue options and checks, Morrowind host (dialogue-checks.md "Morrowind", DQ-42b).
//!
//! - **Options.** After each step the open conversation's options are evaluated on the host
//!   (`DialogueSession::options` over the pack rules, [`MwFacts`] and the shared
//!   [`DialogueMemory`]) and fed to the window as rows (`sf_rpg_ui::option_rows`): locked gates
//!   with have/need, checks with their odds, failed checks greyed until their retry rule reopens.
//! - **A pick** ([`Rpg::pick_option`], the window's `DialogueRequest::PickOption`): an open option
//!   answers through its `then`; a check option is tried ([`checks::resolve`] with
//!   [`MwSkillCheckRules`], seeded, recorded in memory) and answered by `check.<id>.pass/.fail`.
//!   Rules that fired are reported to memory; the answer's effects apply after its line, as result
//!   scripts' ops ([`effect_op`]: disposition, stats, gold, globals and locals, `Learn` as `AddTopic`).
//! - **Passives.** After every NPC line the player's skill interjections for its concept
//!   (`options::passives`) are shown before the options, once per their rule's memory.
//! - **Lab controls** ([`LabCommand`]): the talk lab's keys raise the tested skills and forget
//!   every check (the whole dialogue memory), so the owner can retry (DJ-11).
//!
//! The words of the rows are the host's localised `OptionLabels` ([`super::words`]).

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{debug, info, warn};
use mw_game_core::player::HOST_KEY;
use mw_rpg::checks::stat_id;
use mw_rpg::{MwRuleDialogue, MwSheets, MwSkillCheckRules, ResultEffect, Target};
use sf_records::RecordId;
use sf_rpg::checks::{self, CheckError, CheckMode, CheckTry};
use sf_rpg::options::{self, OptionEnv, OptionRow};
use sf_rpg::rules::{Concept, DialogueEffect, DialogueMemory, DialogueTick, MemoryView, Query, QueryCtx, Req, RuleIdx};
use sf_rpg::{ConversationCtx, DialogueOutput, RpgEvent};
use sf_rpg_ui::{CheckShown, DialogueView, option_rows};
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_ui_screens::talk_host;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Net, Scope, Source, Unit, def};

use super::{Rpg, Talk, View};
use crate::stats::MwStats;

/// `mw.check.percent_per_point`: [`MwSkillCheckRules::percent_per_point`].
pub const PERCENT_PER_POINT: Def<f32> = def!(float "mw.check.percent_per_point" = 1.0)
    .range(0.25, 5.0)
    .unit(Unit::Ratio)
    .help("Percent of odds a skill point is worth in a Morrowind dialogue check (50 % at the check's difficulty)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay);

/// Points the raise key adds (spec: "raise the tested skill by 5").
// tunables: const (fixture of the owner check DJ-11)
pub const LAB_RAISE: f32 = 5.0;

/// [`PERCENT_PER_POINT`], bound live.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct PercentPerPoint(f32);

impl Default for PercentPerPoint {
    fn default() -> Self {
        Self(PERCENT_PER_POINT.default_value())
    }
}

/// What the rows and checks of one step are made with: the engine's settings (read as this one's own) and Morrowind's odds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OptionSettings {
    pub percent_per_point: f32,
    pub rows: talk_host::OptionSettings,
}

impl Default for OptionSettings {
    fn default() -> Self {
        Self { percent_per_point: PERCENT_PER_POINT.default_value(), rows: talk_host::OptionSettings::default() }
    }
}

impl std::ops::Deref for OptionSettings {
    type Target = talk_host::OptionSettings;

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl OptionSettings {
    pub fn check_rules(&self) -> MwSkillCheckRules {
        MwSkillCheckRules { percent_per_point: f64::from(self.percent_per_point) }
    }
}

/// The talk lab's controls (DJ-11), sent by the level's keys.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabCommand {
    /// The stats the showcase checks test (`Rpg::lab_skills`) + [`LAB_RAISE`] on the host
    /// player's sheet.
    RaiseSkills,
    /// Forget every check try (and every other dialogue memory): failed options reopen.
    ResetChecks,
    /// The lab's chatting pair starts its next exchange (DJ-16, `exchanges::lab_chat`).
    Chat,
    /// The NPC nearest the player saw a theft: its `bark.thief` voice cue (DJ-7, `lab_voices`).
    Thief,
    /// The NPC nearest the player starts a fight: its `bark.attack` voice cue (DJ-7, `lab_voices`).
    Attack,
}

/// What the host system needs beside the conversation.
#[derive(SystemParam)]
pub(crate) struct OptionHost<'w> {
    pub mem: Option<ResMut<'w, DialogueMemory>>,
    pub tick: Option<Res<'w, DialogueTick>>,
    /// Defaults when absent (test apps that only host the window).
    percent: Option<Res<'w, PercentPerPoint>>,
    rows: Option<Res<'w, talk_host::OptionSettings>>,
}

impl OptionHost<'_> {
    pub fn settings(&self) -> OptionSettings {
        OptionSettings { percent_per_point: self.percent.as_deref().copied().unwrap_or_default().0, rows: self.rows.as_deref().copied().unwrap_or_default() }
    }
}

/// Registers the settings and the lab controls (called by `dialogue::add`).
pub(crate) fn add(app: &mut bevy_app::App) {
    talk_host::bind_options(app);
    app.init_resource::<PercentPerPoint>().add_message::<LabCommand>().add_systems(bevy_app::Update, run_lab_commands);
    let _ = app.add_tunable(&PERCENT_PER_POINT).bind_resource(|s: &mut PercentPerPoint, v| s.0 = v);
}

/// An answer's effect as the result-script op that applies it (the speaker and the context
/// player as targets); `None` when Morrowind has nothing to route it to (logged).
pub fn effect_op(effect: &DialogueEffect, sheets: &dyn MwSheets) -> Option<ResultEffect> {
    match effect {
        DialogueEffect::Disposition(delta) => Some(ResultEffect::ModDisposition { target: Target::Speaker, delta: *delta }),
        DialogueEffect::Stat { stat, delta } => {
            #[expect(clippy::cast_precision_loss, reason = "stat deltas are small integers")]
            let delta = *delta as f32;
            let stat = sheets.table()?.table.find(&stat.to_ascii_lowercase())?;
            Some(ResultEffect::Stats { target: Target::Player, ops: vec![StatOp::ModBase { stat, delta }] })
        }
        DialogueEffect::Gold(g) => {
            let count = u32::try_from(g.unsigned_abs()).unwrap_or(u32::MAX);
            let (target, item) = (Target::Player, RecordId::new(crate::inventory::GOLD));
            Some(if *g >= 0 { ResultEffect::AddItem { target, item, count } } else { ResultEffect::RemoveItem { target, item, count } })
        }
        DialogueEffect::Item { item, count: n } => {
            let count = u32::try_from(n.unsigned_abs()).unwrap_or(u32::MAX);
            let (target, item) = (Target::Player, item.clone());
            Some(if *n >= 0 { ResultEffect::AddItem { target, item, count } } else { ResultEffect::RemoveItem { target, item, count } })
        }
        DialogueEffect::Fact { key, value } => {
            #[expect(clippy::cast_precision_loss, reason = "script variables are f32 in Morrowind")]
            let value = *value as f32;
            if let Some(name) = key.strip_prefix("world.var.") {
                Some(ResultEffect::SetGlobal { name: RecordId::new(name), value })
            } else if let Some(name) = key.strip_prefix("speaker.var.") {
                Some(ResultEffect::SetLocal { target: Target::Speaker, name: RecordId::new(name), value })
            } else {
                debug!("dialogue: effect fact `{key}` has no Morrowind route");
                None
            }
        }
        DialogueEffect::Learn(topic) => Some(ResultEffect::AddTopic(topic.clone())),
        // The journal table has the entry and says which stage finishes; it only raises.
        DialogueEffect::Stage { quest, stage, finish: _ } => Some(ResultEffect::Journal { quest: quest.clone(), index: *stage }),
        // Not the script runner's: [`WorldEffect`].
        DialogueEffect::Weather { .. } | DialogueEffect::WeatherEnds(_) => None,
    }
}

/// An answer's effect on the world outside the talk (its weather), for whoever hosts that part.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct WorldEffect(pub DialogueEffect);

/// Sends what the answers asked of the world.
pub(super) fn send_world_effects(mut rpg: ResMut<Rpg>, mut out: MessageWriter<WorldEffect>) {
    if !rpg.world_effects.is_empty() {
        out.write_batch(std::mem::take(&mut rpg.world_effects).into_iter().map(WorldEffect));
    }
}

impl Rpg {
    /// Applies an answer's effects for `ctx` (its speaker and player). Returns what happened, for a talk to tell.
    pub(crate) fn apply_dialogue_effects(&mut self, ctx: &ConversationCtx, effects: &[DialogueEffect], sheets: &dyn MwSheets) -> Vec<RpgEvent> {
        let mut events = Vec::new();
        for e in effects {
            if let Some(op) = effect_op(e, sheets) {
                events.extend(self.apply(None, ctx, op, sheets));
            } else if matches!(e, DialogueEffect::Weather { .. } | DialogueEffect::WeatherEnds(_)) {
                self.world_effects.push(e.clone());
            }
        }
        events
    }

    /// A stat's display name from a fact key (`player.stat.<id>`), else the key.
    fn stat_label(&self, key: &str) -> String {
        stat_id(key)
            .and_then(|id| self.content.stat_names.get(&RecordId::new(id)))
            .cloned()
            .unwrap_or_else(|| key.to_owned())
    }

    /// Reports fired rules to memory (`RuleFired`).
    fn report(&self, mem: &mut DialogueMemory, fired: &[RuleIdx], ctx: &ConversationCtx, now: DialogueTick) {
        mem.fire_all(&self.content.dialogue.rules.db, fired, &QueryCtx::from(ctx), now);
    }

    /// The player picked option `value` of the open conversation (module docs).
    #[allow(clippy::too_many_arguments)]
    pub fn pick_option(
        &mut self,
        talk: &mut Talk,
        view: &mut DialogueView,
        value: i32,
        mem: &mut DialogueMemory,
        now: DialogueTick,
        settings: &OptionSettings,
        sheets: &dyn MwSheets,
    ) -> Result<Option<CheckTry>, String> {
        let ctx = talk.session.ctx().clone();
        let rolls = settings.check_rules();
        let (picked, tried) = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let dlg = &self.content.dialogue;
            let rules = MwRuleDialogue::new(dlg, &v);
            let picked = talk.session.pick_option(&dlg.db, &rules, &option_env(dlg, &rules, &*mem, now, settings), value).map_err(|e| e.to_string())?;
            match picked.check.clone() {
                None => (picked, None),
                Some(id) => {
                    let check = dlg.rules.checks.get(&id).ok_or_else(|| CheckError::Unknown(id.clone()).to_string())?;
                    let tried = checks::resolve(check, &rolls, &dlg.rules.db, rules.facts(), mem, &QueryCtx::from(&ctx), now)
                        .map_err(|e| e.to_string())?;
                    let answered = talk
                        .session
                        .answer_check(&dlg.db, &rules, &option_env(dlg, &rules, &*mem, now, settings), &tried)
                        .map_err(|e| e.to_string())?;
                    (answered, Some(tried))
                }
            }
        };
        if let Some(t) = &tried {
            info!("dialogue: check {} rolled {} at {}\u{2030}: {} by {}", t.check, t.roll, t.odds, if t.passed { "passed" } else { "failed" }, t.margin);
        }
        self.report(mem, &picked.fired, &ctx, now);
        self.after(talk, view, &picked.out, sheets);
        let effects: Vec<DialogueEffect> =
            picked.out.iter().filter_map(|o| if let DialogueOutput::Effect(e) = o { Some(e.clone()) } else { None }).collect();
        let events = self.apply_dialogue_effects(&ctx, &effects, sheets);
        self.tell(view, ctx.player, &events);
        if let Some(concept) = &picked.answered {
            self.passives(view, &ctx, concept, mem, now, settings, sheets);
        }
        talk.lines_seen = talk.session.history().len();
        self.refresh_options(talk, view, mem, now, settings, sheets);
        Ok(tried)
    }

    /// The per-frame step of an open conversation: the passives of lines shown since the last
    /// call, then the option rows (stats or memory may have changed them).
    #[allow(clippy::too_many_arguments)]
    pub fn options_tick(
        &self,
        talk: &mut Talk,
        view: &mut DialogueView,
        mem: &mut DialogueMemory,
        now: DialogueTick,
        settings: &OptionSettings,
        sheets: &dyn MwSheets,
    ) {
        let shown = talk.session.history().len();
        if shown > talk.lines_seen {
            talk.lines_seen = shown;
            let ctx = talk.session.ctx().clone();
            let concept = talk.session.history().last().and_then(|l| {
                let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
                MwRuleDialogue::new(&self.content.dialogue, &v).line_concept(&l.topic)
            });
            if let Some(concept) = concept {
                self.passives(view, &ctx, &concept, mem, now, settings, sheets);
            }
        }
        self.refresh_options(talk, view, mem, now, settings, sheets);
    }

    /// The skill interjections after a line of `concept`, shown and reported.
    #[allow(clippy::too_many_arguments)]
    fn passives(
        &self,
        view: &mut DialogueView,
        ctx: &ConversationCtx,
        concept: &Concept,
        mem: &mut DialogueMemory,
        now: DialogueTick,
        settings: &OptionSettings,
        sheets: &dyn MwSheets,
    ) {
        let found = {
            let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
            let dlg = &self.content.dialogue;
            let rules = MwRuleDialogue::new(dlg, &v);
            options::passives(&option_env(dlg, &rules, &*mem, now, settings), &rules, ctx, concept)
        };
        self.report(mem, &found.fired, ctx, now);
        view.apply_outputs(&self.content.dialogue.db, &found.out);
    }

    /// The window's option rows for the open conversation.
    fn refresh_options(
        &self,
        talk: &Talk,
        view: &mut DialogueView,
        mem: &dyn MemoryView,
        now: DialogueTick,
        settings: &OptionSettings,
        sheets: &dyn MwSheets,
    ) {
        let ctx = talk.session.ctx();
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let dlg = &self.content.dialogue;
        let rules = MwRuleDialogue::new(dlg, &v);
        let env = option_env(dlg, &rules, mem, now, settings);
        let rolls = settings.check_rules();
        let labels = &self.words.options;
        let q = Query::new(Concept::Greeting, QueryCtx::from(ctx), now);
        let req_name = |r: &Req| self.stat_label(dlg.rules.db.table().text(r.key));
        let shown = |row: &OptionRow| {
            let c = dlg.rules.checks.get(row.check.as_ref()?)?;
            let have = dlg.rules.db.read_fact(c.stat, &q, rules.facts(), mem).number().unwrap_or(0.0);
            Some(CheckShown {
                stat: self.stat_label(dlg.rules.db.table().text(c.stat)),
                odds: checks::odds(&rolls, c.spec, have),
                score: c.spec.mode == CheckMode::Score,
                have,
                dc: c.spec.dc,
                critical: c.critical,
            })
        };
        view.set_options(option_rows(&talk.session, &env, &rules, &shown, &req_name, labels, settings.edges));
    }
}

/// The env options and passives evaluate against.
fn option_env<'a>(
    dlg: &'a mw_rpg::MwDialogue,
    rules: &'a MwRuleDialogue<'_>,
    mem: &'a dyn MemoryView,
    now: DialogueTick,
    settings: &OptionSettings,
) -> OptionEnv<'a> {
    settings.limit(OptionEnv::new(&dlg.rules.db, rules.facts(), mem, now).with_checks(&dlg.rules.checks))
}

/// The lab controls ([`LabCommand`]).
#[allow(clippy::needless_pass_by_value)]
fn run_lab_commands(
    mut commands: MessageReader<LabCommand>,
    mut stats_out: MessageWriter<StatCommand>,
    stats: Option<Res<MwStats>>,
    mem: Option<ResMut<DialogueMemory>>,
    rpg: Option<Res<Rpg>>,
) {
    let mut mem = mem;
    for cmd in commands.read() {
        match cmd {
            LabCommand::RaiseSkills => {
                let Some(stats) = stats.as_deref() else {
                    warn!("talk lab: no stats to raise");
                    continue;
                };
                let skills = rpg.as_deref().map_or(&[][..], |r| r.lab_skills.as_slice());
                let ops = skills
                    .iter()
                    .filter_map(|s| stats.table.table.find(s))
                    .map(|stat| StatOp::ModBase { stat, delta: LAB_RAISE })
                    .collect();
                stats_out.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops));
                info!("talk lab: {} +{LAB_RAISE}", skills.join(", "));
            }
            LabCommand::ResetChecks => {
                if let Some(mem) = mem.as_deref_mut() {
                    *mem = DialogueMemory::new(mem.params());
                    info!("talk lab: dialogue memory cleared (checks can be tried again)");
                }
            }
            // The exchanges host and the lab voices start these.
            LabCommand::Chat | LabCommand::Thief | LabCommand::Attack => {}
        }
    }
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
