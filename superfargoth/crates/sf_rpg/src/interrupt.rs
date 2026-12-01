//! Conversations that break off (dialogue-presentation.md "Interrupts and resume", DQ-31a).
//!
//! The game host notices a reason (combat involving a participant or within
//! [`COMBAT_RADIUS_M`], damage to either, an offence the speaker witnesses or suffers, the player
//! walking out past [`crate::LEAVE_RANGE_M`]) and calls [`interrupt`] once, on its tick. The
//! session ends, the speaker's claim is released, an [`Interrupted`] event goes out, and, except
//! for [`InterruptReason::Left`] or a fight the speaker's own last result script started, a
//! [`BarkCue`] on [`TALK_INTERRUPTED`] (urgency `Reaction`, `event.reason`) lets the speaker react.
//! A self-started fight instead hands the last line to the bark presenter to finish as a subtitle.
//!
//! Topics, heard lines and the journal are world state and survive anyway; a [`ResumeRecord`]
//! keeps the last [`RESUME_HISTORY_LINES`] lines for [`RESUME_WINDOW_S`], so reopening the
//! conversation shows them greyed and the greeting query gets `event.resumed = 1`. Not saved.
//!
//! Industry (the spec's "Industry comparison"): Skyrim and Cyberpunk 2077 let the player walk out of
//! a conversation and break it off on combat; the BG3 and Witcher 3 save rule (no save mid-dialogue)
//! is [`Conversations::blocks_save`].

use std::collections::BTreeMap;

use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::barks::{BarkCue, BarkUrgency};
use crate::dialogue::{Conversations, DialogueSession, SessionState, ShownLine};
use crate::ids::{ActorKey, PlayerId};
use crate::rules::{DialogueTick, FactValue, FollowUp, event, secs_to_ticks};

/// The bark concept a speaker reacts to a broken-off conversation with.
pub const TALK_INTERRUPTED: &str = "talk.interrupted";

/// Combat this close to a participant breaks the conversation off (the host measures it).
pub const COMBAT_RADIUS_M: Def<f32> = def!(float "dialogue.interrupt.combat_radius_m" = 15.0)
    .range(0.0, 60.0)
    .unit(Unit::Meters)
    .help("A fight within this distance of the player or the speaker ends a conversation (0 = only a participant's own fight)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// How long a broken-off conversation can be picked up again.
pub const RESUME_WINDOW_S: Def<f32> = def!(float "dialogue.resume.window_s" = 600.0)
    .range(0.0, 7200.0)
    .unit(Unit::Seconds)
    .help("A conversation reopened within this host time after an interrupt shows its last lines and greets as resumed (0 = off)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// How many of the last lines a resume record keeps.
pub const RESUME_HISTORY_LINES: Def<u32> = def!(count "dialogue.resume.history_lines" = 8)
    .range(0, 64)
    .unit(Unit::Count)
    .help("Lines of a broken-off conversation shown greyed when it is reopened")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Why a conversation broke off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum InterruptReason {
    /// Combat involving a participant or within [`COMBAT_RADIUS_M`].
    Combat,
    /// Damage to the player or the speaker.
    Damage,
    /// An offence the speaker witnessed or suffered.
    Crime,
    /// The player walked away, or the speaker died or left.
    Left,
}

impl InterruptReason {
    /// The `event.reason` value rules match on.
    pub fn id(self) -> RecordId {
        RecordId::new(match self {
            Self::Combat => "combat",
            Self::Damage => "damage",
            Self::Crime => "crime",
            Self::Left => "left",
        })
    }
}

/// A conversation broke off (`RpgEvent::Interrupted` in the spec; its own type because sessions
/// live beside the world state, not in it).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct Interrupted {
    pub speaker: ActorKey,
    pub player: PlayerId,
    pub reason: InterruptReason,
}

/// What a broken-off conversation leaves behind for a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeRecord {
    pub speaker: ActorKey,
    pub player: PlayerId,
    /// The topic being discussed.
    pub topic: Option<RecordId>,
    /// The last lines, oldest first, at most `history_lines`.
    pub history: Vec<ShownLine>,
    pub ended_tick: DialogueTick,
    /// A walking talk's unplayed step (DQ-46a): talking to the speaker again offers the rest.
    pub next: Option<FollowUp>,
}

/// Resume window and cap in ticks and lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResumeParams {
    /// 0 = no resume records.
    pub window_ticks: u64,
    pub history_lines: usize,
}

impl ResumeParams {
    /// The tunables' defaults at the host's fixed rate.
    pub fn defaults(tick_hz: f32) -> Self {
        Self::new(RESUME_WINDOW_S.default_value(), RESUME_HISTORY_LINES.default_value(), tick_hz)
    }

    pub fn new(window_s: f32, history_lines: u32, tick_hz: f32) -> Self {
        let window_ticks = if window_s > 0.0 { u64::from(secs_to_ticks(window_s, tick_hz)) } else { 0 };
        Self { window_ticks, history_lines: history_lines as usize }
    }
}

/// The host's live resume records, one per speaker and player. Not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct ResumeRecords {
    records: BTreeMap<(ActorKey, PlayerId), ResumeRecord>,
}

impl ResumeRecords {
    /// Keeps `record`, replacing an older one for the same speaker and player.
    pub fn insert(&mut self, record: ResumeRecord) {
        self.records.insert((record.speaker, record.player), record);
    }

    /// The live record for this pair, if its window has not passed.
    pub fn get(&self, speaker: ActorKey, player: PlayerId, now: DialogueTick, params: &ResumeParams) -> Option<&ResumeRecord> {
        self.records.get(&(speaker, player)).filter(|r| live(r, now, params))
    }

    /// Takes the live record when the conversation reopens (the greeting gets
    /// `event.resumed = 1`, the window shows its lines greyed); an expired one is dropped.
    pub fn take(&mut self, speaker: ActorKey, player: PlayerId, now: DialogueTick, params: &ResumeParams) -> Option<ResumeRecord> {
        self.records.remove(&(speaker, player)).filter(|r| live(r, now, params))
    }

    /// Drops every record past its window.
    pub fn prune(&mut self, now: DialogueTick, params: &ResumeParams) {
        self.records.retain(|_, r| live(r, now, params));
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

fn live(r: &ResumeRecord, now: DialogueTick, params: &ResumeParams) -> bool {
    params.window_ticks > 0 && now.0.saturating_sub(r.ended_tick.0) < params.window_ticks
}

/// What one [`interrupt`] produced.
#[derive(Clone, Debug, PartialEq)]
pub struct InterruptOutcome {
    pub event: Interrupted,
    /// The speaker's reaction (`None` for `Left` and a self-started fight).
    pub cue: Option<BarkCue>,
    /// A self-started fight: the last line, for the bark presenter to finish as a subtitle.
    pub finish_as_bark: Option<ShownLine>,
}

/// Breaks the conversation off, in one host tick: session `Ended`, the speaker's claim released, a
/// [`ResumeRecord`] kept (when the window is on), the event and the reaction cue returned.
/// `self_started` is true when the speaker's own last result script started the fight (no
/// break-off line: the last line finishes as a bark). `None` when the session had already ended.
pub fn interrupt(
    session: &mut DialogueSession,
    claims: &mut Conversations,
    resume: &mut ResumeRecords,
    reason: InterruptReason,
    self_started: bool,
    now: DialogueTick,
    params: &ResumeParams,
) -> Option<InterruptOutcome> {
    if *session.state() == SessionState::Ended {
        return None;
    }
    let (speaker, player) = (session.ctx().speaker, session.ctx().player);
    session.goodbye();
    if claims.holder(speaker) == Some(player) {
        claims.release(speaker);
    }
    if params.window_ticks > 0 {
        let history = session.history();
        let keep = history.len().saturating_sub(params.history_lines);
        resume.insert(ResumeRecord {
            speaker,
            player,
            topic: session.current_topic().cloned(),
            history: history[keep..].to_vec(),
            ended_tick: now,
            next: session.walk().and_then(|w| w.next.clone()),
        });
    }
    let self_fight = self_started && reason == InterruptReason::Combat;
    let cue = (reason != InterruptReason::Left && !self_fight).then(|| {
        BarkCue::new(speaker, TALK_INTERRUPTED, BarkUrgency::Reaction, now).with(event::REASON, FactValue::Id(reason.id()))
    });
    let finish_as_bark = if self_fight { session.history().last().cloned() } else { None };
    Some(InterruptOutcome { event: Interrupted { speaker, player, reason }, cue, finish_as_bark })
}
