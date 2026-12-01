//! Walking talks (dialogue-exchanges.md "Walking talks", DQ-46a): a conversation that plays while
//! the player and the speaker move, with the player's own camera and controls.
//!
//! A walking session ([`SessionMode::Walking`]) carries its own line chain ([`WalkCursor`]): the
//! speaker queries the chain's concept (`walk.<id>`), says the winning line for its host-paced
//! length ([`LinePacing`]), and the rule's `then` is the next step (the RDR2 / Witcher 3 ride-and-talk
//! pattern on the Valve response-rule `then`; research `docs/research/gameplay-2026-11-30/dialogue-beyond.md`).
//! The host calls [`DialogueSession::walk_tick`] every tick with the player's horizontal distance
//! to the speaker:
//!
//! - farther than `pause_m`: the talk **pauses** (the playing line is cut and stays unplayed, a
//!   pending choice's [`Deadline`](crate::Deadline) freezes); back within `resume_m` (hysteresis) it
//!   resumes at that line after `dialogue.walk.resume_delay_s`. A pause keeps the claim, history,
//!   cursor and choice, and never cues `talk.interrupted`.
//! - past `dialogue.walk.end_m`, or paused longer than `dialogue.walk.pause_timeout_s`: the tick
//!   reports [`WalkChange::End`]`(Left)`, and the host calls [`crate::interrupt::interrupt`], whose
//!   [`ResumeRecord`](crate::interrupt::ResumeRecord) keeps the unplayed step (`next`).
//!
//! The host pauses it too ([`DialogueSession::pause`], another conversation opened) until
//! [`DialogueSession::resume`]. A line becomes history, runs its result and effects, and reports
//! its memory fire only once it finished, so a cut line replays exactly. Walking talks never
//! block saving ([`crate::Conversations::blocks_save`]); open ones save as `sf/walktalk`
//! ([`WalkTalksSave`]) and load paused. Bevy-free, host-only, on the fixed tick.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::dialogue::{ConversationCtx, DialogueDb, DialogueOutput, DialogueRules, DialogueSession, SessionState, ShownLine};
use crate::exchange::{LinePacing, LineTiming};
use crate::ids::{ActorKey, PlayerKey};
use crate::interrupt::InterruptReason;
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactValue, Facts, FollowUp, FollowWho, LineRef, Query, QueryCtx, RuleDb, RuleFired,
    RuleIdx, Selection, event, secs_to_ticks,
};

/// The save section ([`WalkTalksSave`]); `sf_save_bevy` registers it.
pub const WALKTALK_SECTION: &str = "sf/walktalk";
/// Schema version of [`WALKTALK_SECTION`].
pub const WALKTALK_VERSION: u32 = 1;

pub const PAUSE_M: Def<f32> = def!(float "dialogue.walk.pause_m" = 12.0)
    .range(3.0, 40.0)
    .unit(Unit::Meters)
    .help("A walking talk pauses when the player falls this far behind the speaker")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const RESUME_M: Def<f32> = def!(float "dialogue.walk.resume_m" = 6.0)
    .range(1.0, 30.0)
    .unit(Unit::Meters)
    .help("A paused walking talk resumes when the player is back within this distance (below pause_m: hysteresis)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const END_M: Def<f32> = def!(float "dialogue.walk.end_m" = 60.0)
    .range(20.0, 300.0)
    .unit(Unit::Meters)
    .help("A walking talk ends (as walked away) past this distance")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const PAUSE_TIMEOUT_S: Def<f32> = def!(float "dialogue.walk.pause_timeout_s" = 300.0)
    .range(10.0, 3600.0)
    .unit(Unit::Seconds)
    .help("A walking talk paused this long by distance ends (as walked away)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const LINE_GAP_S: Def<f32> = def!(float "dialogue.walk.line_gap_s" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Pause between two lines of a walking talk when the rule's then has no delay")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const RESUME_DELAY_S: Def<f32> = def!(float "dialogue.walk.resume_delay_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Time between catching up and the paused walking talk's line starting again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Standing (the dialogue window) or walking (subtitles, the player keeps camera and controls).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SessionMode {
    #[default]
    Standard,
    /// Pauses past `pause_m` (player to speaker, horizontal), resumes within `resume_m`.
    Walking { pause_m: f32, resume_m: f32 },
}

impl SessionMode {
    /// Walking at the tunables' defaults.
    pub fn walking() -> Self {
        Self::Walking { pause_m: PAUSE_M.default_value(), resume_m: RESUME_M.default_value() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WalkState {
    Playing,
    /// Since `since`; `host`: paused by the host ([`DialogueSession::pause`]), which distance
    /// never resumes and the timeout never ends.
    Paused { since: DialogueTick, host: bool },
}

/// The line on screen (host-only, never saved: a line playing at save time replays).
#[derive(Clone, Debug, PartialEq)]
pub struct PlayingLine {
    pub rule: RuleIdx,
    /// When it finishes.
    pub end: DialogueTick,
    pub line: ShownLine,
    then: Option<FollowUp>,
    fire: bool,
}

/// A walking talk's own line chain (no player input needed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WalkCursor {
    /// The next unplayed step; while a line plays, the step that picked it (a cut line replays).
    pub next: Option<FollowUp>,
    #[serde(skip)]
    pub playing: Option<PlayingLine>,
    /// When `next` may start.
    pub due: DialogueTick,
    pub state: WalkState,
    /// Lines finished (`event.line` of the next query).
    pub played: u16,
    /// A choice was pending: the chain waits a gap after it is answered.
    waited: bool,
}

impl WalkCursor {
    fn new(next: Option<FollowUp>, due: DialogueTick, state: WalkState, played: u16) -> Self {
        Self { next, playing: None, due, state, played, waited: false }
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.state, WalkState::Paused { .. })
    }
}

/// The walking limits, in ticks and metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkParams {
    pub end_m: f32,
    /// 0 = never times out.
    pub pause_timeout_ticks: u64,
    pub line_gap_ticks: u64,
    pub resume_delay_ticks: u64,
    pub pacing: LinePacing,
    pub tick_hz: f32,
}

fn ticks(secs: f32, tick_hz: f32) -> u64 {
    if secs > 0.0 { u64::from(secs_to_ticks(secs, tick_hz)) } else { 0 }
}

impl WalkParams {
    /// The tunables' defaults at the host's fixed rate.
    pub fn defaults(tick_hz: f32) -> Self {
        Self {
            end_m: END_M.default_value(),
            pause_timeout_ticks: ticks(PAUSE_TIMEOUT_S.default_value(), tick_hz),
            line_gap_ticks: ticks(LINE_GAP_S.default_value(), tick_hz),
            resume_delay_ticks: ticks(RESUME_DELAY_S.default_value(), tick_hz),
            pacing: LinePacing::defaults(),
            tick_hz,
        }
    }
}

/// What a walking tick reads.
pub struct WalkEnv<'a> {
    pub db: &'a DialogueDb,
    pub rules: &'a dyn DialogueRules,
    pub rule_db: &'a RuleDb,
    pub facts: &'a dyn Facts,
    /// The line's voice or text length (the adapter has the text).
    pub timing: &'a dyn Fn(&LineRef) -> LineTiming,
    pub params: WalkParams,
}

/// What changed for the talk this tick (at most one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkChange {
    /// Paused by distance; `cut`: a playing line was cut (the presenter clears the subtitle).
    Paused { cut: bool },
    Resumed,
    /// The host ends the talk through [`crate::interrupt::interrupt`] with this reason.
    End(InterruptReason),
    /// The chain ran out: the session said goodbye; the host releases the claim.
    Done,
}

/// What one walking tick produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WalkTick {
    /// A line starting (`Line`), or a finished line's `Learned`, `RunResult` and `Effect`s.
    pub out: Vec<DialogueOutput>,
    /// Fires already applied to the memory (a finished line's rule).
    pub fired: Vec<RuleFired>,
    pub change: Option<WalkChange>,
    pub queries: u32,
}

/// One open walking talk in a save: ages, no ticks; loads paused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WalkSave {
    pub speaker: ActorKey,
    pub player: PlayerKey,
    pub pause_m: f32,
    pub resume_m: f32,
    /// The last lines, oldest first (at most `dialogue.resume.history_lines`).
    pub history: Vec<ShownLine>,
    /// The unplayed step (the playing line's step: it replays after load).
    pub next: Option<FollowUp>,
    pub played: u16,
    /// Ticks it had been paused by distance (0 when playing).
    pub paused_age: u64,
}

/// `sf/walktalk` v1: every open walking talk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WalkTalksSave {
    pub talks: Vec<WalkSave>,
}

impl WalkTalksSave {
    pub fn is_empty(&self) -> bool {
        self.talks.is_empty()
    }
}

impl DialogueSession {
    /// Opens a walking talk whose chain starts at `first` (a `walk.<id>` concept); its first line
    /// plays on the first [`DialogueSession::walk_tick`] at or after `now`. The host claims the
    /// speaker with [`crate::Conversations::claim_walking`].
    pub fn open_walking(ctx: ConversationCtx, pause_m: f32, resume_m: f32, first: RecordId, now: DialogueTick) -> Self {
        let mut s = Self::bare(ctx);
        s.mode = SessionMode::Walking { pause_m, resume_m };
        let first = FollowUp { concept: first, delay_ticks: 0, who: FollowWho::Speaker };
        s.walk = Some(WalkCursor::new(Some(first), now, WalkState::Playing, 0));
        s
    }

    pub fn mode(&self) -> SessionMode {
        self.mode
    }

    /// The walking cursor; `None` for a standing conversation.
    pub fn walk(&self) -> Option<&WalkCursor> {
        self.walk.as_ref()
    }

    /// A walking talk on pause (distance or host).
    pub fn is_paused(&self) -> bool {
        self.walk.as_ref().is_some_and(WalkCursor::is_paused)
    }

    /// Moves a pending choice's deadline by a pause's length (it never expires unseen).
    fn thaw(&mut self, paused_ticks: u64) {
        if let Some(d) = self.deadline.as_mut() {
            d.at_tick.0 += paused_ticks;
        }
    }

    /// Host pause (the player opened a standing conversation with someone else): the playing line
    /// is cut, distance no longer resumes it, the timeout never ends it. No-op when standing.
    pub fn pause(&mut self, now: DialogueTick) {
        let Some(w) = self.walk.as_mut() else { return };
        let since = match w.state {
            WalkState::Playing => {
                if w.playing.take().is_some() {
                    self.option_set = None;
                }
                now
            }
            WalkState::Paused { since, .. } => since,
        };
        w.state = WalkState::Paused { since, host: true };
    }

    /// Ends a host pause: the deadline moves by the time held, and the talk resumes on the next
    /// [`DialogueSession::walk_tick`] within `resume_m` (or stays paused by distance).
    pub fn resume(&mut self, now: DialogueTick) {
        let Some(WalkState::Paused { since, host: true }) = self.walk.as_ref().map(|w| w.state) else { return };
        self.thaw(now.0.saturating_sub(since.0));
        if let Some(w) = self.walk.as_mut() {
            w.state = WalkState::Paused { since: now, host: false };
        }
    }

    /// The host's per-tick step of a walking talk; `dist_m` is the claiming player's horizontal
    /// distance to the speaker. Nothing for a standing or ended session.
    pub fn walk_tick(&mut self, now: DialogueTick, dist_m: f32, env: &WalkEnv<'_>, mem: &mut DialogueMemory) -> WalkTick {
        let mut out = WalkTick::default();
        let SessionMode::Walking { pause_m, resume_m } = self.mode else { return out };
        if self.state == SessionState::Ended {
            return out;
        }
        let Some(mut w) = self.walk.take() else { return out };
        self.walk_step(&mut w, now, dist_m, (pause_m, resume_m), env, mem, &mut out);
        self.walk = Some(w);
        out
    }

    #[expect(clippy::too_many_arguments, reason = "one walking tick's inputs, passed through from walk_tick")]
    fn walk_step(
        &mut self,
        w: &mut WalkCursor,
        now: DialogueTick,
        dist_m: f32,
        (pause_m, resume_m): (f32, f32),
        env: &WalkEnv<'_>,
        mem: &mut DialogueMemory,
        out: &mut WalkTick,
    ) {
        let p = env.params;
        if dist_m > p.end_m {
            out.change = Some(WalkChange::End(InterruptReason::Left));
            return;
        }
        if let WalkState::Paused { since, host } = w.state {
            let held = now.0.saturating_sub(since.0);
            if host {
                return;
            }
            if p.pause_timeout_ticks > 0 && held >= p.pause_timeout_ticks {
                out.change = Some(WalkChange::End(InterruptReason::Left));
                return;
            }
            if dist_m <= resume_m {
                self.thaw(held);
                w.state = WalkState::Playing;
                w.due = DialogueTick(now.0 + p.resume_delay_ticks);
                out.change = Some(WalkChange::Resumed);
            }
            return;
        }
        if dist_m > pause_m {
            let cut = w.playing.take().is_some();
            if cut {
                self.option_set = None;
            }
            w.state = WalkState::Paused { since: now, host: false };
            out.change = Some(WalkChange::Paused { cut });
            return;
        }
        match self.state {
            SessionState::Talking => {}
            SessionState::Choosing(_) => {
                w.waited = true;
                return;
            }
            SessionState::Goodbye | SessionState::Ended => return,
        }
        if std::mem::take(&mut w.waited) {
            w.due = w.due.max(DialogueTick(now.0 + p.line_gap_ticks));
        }
        if let Some(line) = w.playing.as_ref() {
            if now >= line.end {
                let line = w.playing.take().expect("checked");
                self.finish_line(w, line, now, env, mem, out);
            }
            return;
        }
        if now < w.due {
            return;
        }
        self.start_line(w, now, env, mem, out);
    }

    /// The line played to its end: history, linked topics, result, effects, memory fire; the
    /// rule's `then` becomes the next step.
    fn finish_line(&mut self, w: &mut WalkCursor, line: PlayingLine, now: DialogueTick, env: &WalkEnv<'_>, mem: &mut DialogueMemory, out: &mut WalkTick) {
        let ShownLine { topic, response, text } = &line.line;
        if let Some(linker) = env.db.linker() {
            let mut learned: Vec<RecordId> = Vec::new();
            for span in linker.link(text) {
                if !learned.contains(&span.topic) {
                    learned.push(span.topic);
                }
            }
            out.out.extend(learned.into_iter().map(DialogueOutput::Learned));
        }
        out.out.push(DialogueOutput::RunResult { topic: topic.clone(), response: response.clone() });
        out.out.extend(env.rule_db.rule(line.rule).effects.iter().cloned().map(DialogueOutput::Effect));
        if line.fire {
            let fired = RuleFired { rule: line.rule, ctx: QueryCtx::from(&self.ctx), tick: now, fact: None };
            mem.fire(env.rule_db, &fired);
            out.fired.push(fired);
        }
        self.history.push(line.line);
        w.played = w.played.saturating_add(1);
        let gap = match &line.then {
            Some(t) if t.delay_ticks > 0 => u64::from(t.delay_ticks),
            _ => env.params.line_gap_ticks,
        };
        w.next = line.then;
        w.due = DialogueTick(line.end.0 + gap);
    }

    /// The due step's query: its winner plays for its host-paced length. No step, no winner or no
    /// line ends the talk (goodbye, [`WalkChange::Done`]) unless an option set is still on offer.
    fn start_line(&mut self, w: &mut WalkCursor, now: DialogueTick, env: &WalkEnv<'_>, mem: &DialogueMemory, out: &mut WalkTick) {
        let picked = w.next.as_ref().and_then(|step| {
            let q = Query::new(Concept::Named(step.concept.clone()), QueryCtx::from(&self.ctx), now)
                .with(event::LINE, FactValue::Int(i64::from(w.played)));
            out.queries += 1;
            match env.rule_db.select(&q, env.facts, mem) {
                Selection::Picked(picks) => picks.into_iter().next(),
                Selection::None { .. } => None,
            }
        });
        let Some((pick, line)) = picked.and_then(|p| p.response.line.clone().map(|l| (p, l))) else {
            w.next = None;
            if self.option_set.is_none() {
                self.goodbye();
                out.change = Some(WalkChange::Done);
            }
            return;
        };
        let duration_s = env.params.pacing.line_s((env.timing)(&line));
        let end = DialogueTick(now.0 + ticks(duration_s, env.params.tick_hz).max(1));
        let text = env.rules.render(&self.ctx, &line.topic, &line.response);
        self.current = Some(line.topic.clone());
        self.option_set = env.rules.option_set(&self.ctx, &line.topic, &line.response);
        out.out.push(DialogueOutput::Line { topic: line.topic.clone(), response: line.response.clone(), text: text.clone() });
        w.playing = Some(PlayingLine {
            rule: pick.rule,
            end,
            line: ShownLine { topic: line.topic, response: line.response, text },
            then: pick.response.then,
            fire: pick.fire,
        });
    }

    /// The talk for `sf/walktalk` (`None` unless an open walking talk): the last `history_lines`
    /// lines, the unplayed step, the pause as an age.
    pub fn to_walk_save(&self, player: PlayerKey, now: DialogueTick, history_lines: usize) -> Option<WalkSave> {
        let SessionMode::Walking { pause_m, resume_m } = self.mode else { return None };
        let w = self.walk.as_ref().filter(|_| self.state != SessionState::Ended)?;
        let paused_age = match w.state {
            WalkState::Paused { since, host: false } => now.0.saturating_sub(since.0),
            _ => 0,
        };
        let keep = self.history.len().saturating_sub(history_lines);
        Some(WalkSave {
            speaker: self.ctx.speaker,
            player,
            pause_m,
            resume_m,
            history: self.history[keep..].to_vec(),
            next: w.next.clone(),
            played: w.played,
            paused_age,
        })
    }

    /// A saved walking talk, loaded **paused** at `now` (it resumes when the player is within
    /// `resume_m`); `ctx` is the host's for the saved speaker and player.
    pub fn restore_walking(save: &WalkSave, ctx: ConversationCtx, now: DialogueTick) -> Self {
        let mut s = Self::bare(ctx);
        s.mode = SessionMode::Walking { pause_m: save.pause_m, resume_m: save.resume_m };
        s.history.clone_from(&save.history);
        let since = DialogueTick(now.0.saturating_sub(save.paused_age));
        s.walk = Some(WalkCursor::new(save.next.clone(), now, WalkState::Paused { since, host: false }, save.played));
        s
    }
}
