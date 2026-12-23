//! Quick replies: answering an NPC who addresses you, without the dialogue window
//! (quick-replies.md, DQ-39).
//!
//! A [`BarkLine`] for a player may carry a reply set: its winning rule's `Response.replies`, or,
//! when it has none, the set of the rule a `Best` query on `replies.<line concept>` picks (the
//! attach query, so a pack can add replies to lines it does not own). [`ReplyOffers::offer`] runs
//! the set's `Ranked` query on `reply.<set>` (one winner per `slot`, up to
//! [`MAX`]) and opens a timed offer on the shared [`Deadline`] whose default is
//! [`REPLY_IGNORE`]. Selection is pure: the attach rule and the picked reply are fired into memory only
//! when the player picks, so an offer that ended without an answer comes back with the next line.
//!
//! The host then sends the player's [`ReplyCommand`]s to [`ReplyOffers::pick`], calls
//! [`ReplyOffers::tick`] once per host tick (deadline, walking away past [`LEAVE_M`], a speaker
//! that is gone or cannot speak, a dialogue session the player opened) and
//! [`ReplyOffers::cancel_speaker`] / [`ReplyOffers::cancel_player`] for a cut line or an interrupt
//! (DQ-31a reasons). Every end is one [`ReplyResolved`]; effects beyond memory belong to the
//! adapter reading it. Bevy-free and host-only; offers are not saved.
//!
//! Industry (the spec's "Industry comparison"): RDR2 and GTA 6 greet or antagonise without a menu
//! while the player keeps moving; Cyberpunk 2077 timed prompts let the scene go on when they expire.

use std::collections::BTreeMap;

use smallvec::SmallVec;
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::barks::{BarkCue, BarkLine, BarkUrgency};
use crate::dialogue::Deadline;
use crate::ids::{ActorKey, Holder, PlayerId};
use crate::rules::{
    Concept, DialogueMemory, DialogueTick, FactValue, Facts, FollowWho, LineRef, Mode, Query, QueryCtx, RuleDb,
    RuleFired, RuleIdx, Selection, event, frame, secs_to_ticks,
};

/// The value a [`Deadline`] picks when the player lets an offer run out.
// tunables: const (sentinel: no option was picked)
pub const REPLY_IGNORE: i32 = -1;
/// The reserved outcome concept that opens the dialogue window with the speaker instead of a cue.
pub const TALK_OPEN: &str = "talk.open";
/// Options an offer can hold (keys `reply_1` .. `reply_4`).
// tunables: const (capacity: the SmallVec size and the four keymap actions; the count shown is dialogue.replies.max)
pub const MAX_OPTIONS: usize = 4;

pub const MAX: Def<u32> = def!(count "dialogue.replies.max" = 3)
    .range(2, 4)
    .unit(Unit::Count)
    .help("Quick replies offered under an NPC's line at most")
    .source(Source::Owner("2026-11-25: 2-3 replies"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const WINDOW_S: Def<f32> = def!(float "dialogue.replies.window_s" = 5.0)
    .range(1.5, 15.0)
    .unit(Unit::Seconds)
    .help("Host time the player has to pick a quick reply before it counts as ignored")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const GAP_S: Def<f32> = def!(float "dialogue.replies.gap_s" = 20.0)
    .range(0.0, 300.0)
    .unit(Unit::Seconds)
    .help("Time after an offer before the next one of equal or lower urgency to the same player (0 = off)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const LEAVE_M: Def<f32> = def!(float "dialogue.replies.leave_m" = 15.0)
    .range(4.0, 40.0)
    .unit(Unit::Meters)
    .help("No offer beyond this distance, and walking past it ignores an open one")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The tunables in ticks and metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplyParams {
    pub max: u8,
    pub window_ticks: u64,
    /// 0 = no gap.
    pub gap_ticks: u64,
    pub leave_m: f32,
    /// A pick that opens the dialogue window needs the speaker this near: farther apart than this a conversation ends
    /// ([`crate::LEAVE_RANGE_M`]).
    pub talk_m: f32,
}

impl ReplyParams {
    /// The tunables' defaults at the host's fixed rate.
    pub fn defaults(tick_hz: f32) -> Self {
        Self::new(MAX.default_value(), WINDOW_S.default_value(), GAP_S.default_value(), LEAVE_M.default_value(), crate::LEAVE_RANGE_M.default_value(), tick_hz)
    }

    pub fn new(max: u32, window_s: f32, gap_s: f32, leave_m: f32, talk_m: f32, tick_hz: f32) -> Self {
        #[expect(clippy::cast_possible_truncation, reason = "clamped to the option capacity")]
        let max = max.clamp(1, MAX_OPTIONS as u32) as u8;
        let gap_ticks = if gap_s > 0.0 { u64::from(secs_to_ticks(gap_s, tick_hz)) } else { 0 };
        Self { max, window_ticks: u64::from(secs_to_ticks(window_s, tick_hz)), gap_ticks, leave_m, talk_m }
    }
}

/// One reply the player can pick: `value` is its key index (0 = `reply_1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyOption {
    pub value: i32,
    pub slot: RecordId,
    pub rule: RecordId,
    /// The rule's `line`: the label, resolved by the adapter's text hook.
    pub label: Option<LineRef>,
    /// A pick is refused now: it opens the dialogue window and the speaker is past `talk_m`
    /// ([`ReplyOffers::tick`] keeps it).
    pub too_far: bool,
}

/// An open offer: data, replicated to its player only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyOffer {
    pub id: u32,
    pub speaker: ActorKey,
    pub player: PlayerId,
    pub set: RecordId,
    pub urgency: BarkUrgency,
    pub options: SmallVec<[ReplyOption; MAX_OPTIONS]>,
    pub deadline: Deadline,
    /// The tick it opened (the bar's full length is `deadline.at_tick - opened`).
    pub opened: DialogueTick,
}

/// How an offer ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplyEnd {
    /// The picked option's slot.
    Picked(RecordId),
    Ignored,
    /// No outcome: the speaker or the moment is gone.
    Cancelled,
}

/// An offer ended: AI (leave, escalate) and the adapter (disposition, gold) read it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub struct ReplyResolved {
    pub speaker: ActorKey,
    pub player: PlayerId,
    pub set: RecordId,
    /// The picked rule (`Picked` only).
    pub rule: Option<RecordId>,
    pub end: ReplyEnd,
    pub tick: DialogueTick,
}

/// The player's input, as a command the host validates.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::message::Message))]
pub enum ReplyCommand {
    Pick { player: PlayerId, offer: u32, value: i32 },
}

/// Why no offer opened (the line still plays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyRefused {
    /// The speaker or the player is gone.
    Gone,
    SessionOpen,
    /// The speaker fights the player.
    Hostile,
    /// An open offer of equal or higher urgency.
    Busy,
    /// The last offer to that player is too recent.
    Gap,
    /// The player is already past `leave_m`.
    OutOfReach,
    /// Neither the line's rule nor an attach rule names a set.
    NoSet,
    /// The set's query found no option.
    NoOptions,
}

/// Why a pick was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickRejected {
    NoOffer,
    /// Not the player's current offer (it ended, or another replaced it).
    StaleOffer,
    NotOffered,
    /// It opens the dialogue window and the speaker is past `talk_m`: the offer stays open.
    TooFar,
}

/// An offer that opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub id: u32,
    /// A lower-urgency offer this one replaced (ended `Cancelled`).
    pub replaced: Option<ReplyResolved>,
}

/// An offer that ended through [`ReplyOffers::pick`] or [`ReplyOffers::tick`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReplyStep {
    pub resolved: ReplyResolved,
    /// The outcome line: push it with [`crate::barks::BarkQueue::push_later`] (due on its tick).
    pub cue: Option<BarkCue>,
    /// The pick's outcome is [`TALK_OPEN`]: open the dialogue window with the speaker.
    pub open_talk: bool,
    /// The picked rule's fire, already applied to memory.
    pub fired: Option<RuleFired>,
}

/// The host's view of the world an offer needs.
pub trait ReplyHost {
    /// The speaker's base record (`speaker.id`); `None`: gone.
    fn speaker_base(&self, speaker: ActorKey) -> Option<RecordId>;
    /// Metres between speaker and player; `None`: either is gone.
    fn distance(&self, speaker: ActorKey, player: PlayerId) -> Option<f32>;
    /// The player has a dialogue session open.
    fn session_open(&self, player: PlayerId) -> bool;
    /// The speaker fights the player: nothing is offered, and an open offer ends.
    fn hostile(&self, speaker: ActorKey, player: PlayerId) -> bool;
}

#[derive(Clone, Debug)]
struct Open {
    offer: ReplyOffer,
    /// Each option's rule, by `value`.
    rules: SmallVec<[RuleIdx; MAX_OPTIONS]>,
    /// The attach rule that named the set, fired with the pick (its cooldown and once count answers).
    attach: Option<RuleIdx>,
    ctx: QueryCtx,
}

/// The host's open offers, at most one per player (a `Resource` behind the `bevy` feature).
#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct ReplyOffers {
    params: ReplyParams,
    open: BTreeMap<PlayerId, Open>,
    /// The last offer to each player: its tick and urgency (the gap).
    last: BTreeMap<PlayerId, (u64, BarkUrgency)>,
    next_id: u32,
}

/// `reply.<set>`: the concept of a set's options.
pub fn set_concept(set: &RecordId) -> RecordId {
    RecordId::from(format!("reply.{}", set.as_str()))
}

/// `reply.<set>.ignored`: the cue when an offer runs out.
pub fn ignored_concept(set: &RecordId) -> RecordId {
    RecordId::from(format!("reply.{}.ignored", set.as_str()))
}

/// `replies.<concept>`: the attach query for lines whose rule names no set.
pub fn attach_concept(concept: &RecordId) -> RecordId {
    RecordId::from(format!("replies.{}", concept.as_str()))
}

impl ReplyOffers {
    pub fn new(params: ReplyParams) -> Self {
        Self { params, open: BTreeMap::new(), last: BTreeMap::new(), next_id: 1 }
    }

    pub fn params(&self) -> ReplyParams {
        self.params
    }

    pub fn set_params(&mut self, params: ReplyParams) {
        self.params = params;
    }

    /// The player's open offer.
    pub fn current(&self, player: PlayerId) -> Option<&ReplyOffer> {
        self.open.get(&player).map(|o| &o.offer)
    }

    /// Every open offer, by player.
    pub fn offers(&self) -> impl Iterator<Item = &ReplyOffer> {
        self.open.values().map(|o| &o.offer)
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// Opens an offer under `line` for its listener ("Offer" 1-4), replacing a lower-urgency one.
    pub fn offer(
        &mut self,
        line: &BarkLine,
        host: &dyn ReplyHost,
        db: &RuleDb,
        facts: &dyn Facts,
        mem: &DialogueMemory,
        now: DialogueTick,
    ) -> Result<Opened, ReplyRefused> {
        let p = self.params;
        let player = line.listener;
        let (Some(base), Some(d)) = (host.speaker_base(line.speaker), host.distance(line.speaker, player)) else {
            return Err(ReplyRefused::Gone);
        };
        if host.session_open(player) {
            return Err(ReplyRefused::SessionOpen);
        }
        if host.hostile(line.speaker, player) {
            return Err(ReplyRefused::Hostile);
        }
        if self.open.get(&player).is_some_and(|o| o.offer.urgency >= line.urgency) {
            return Err(ReplyRefused::Busy);
        }
        // The gap holds back offers of equal or lower urgency; a guard's warning still gets through.
        if p.gap_ticks > 0
            && self.last.get(&player).is_some_and(|&(at, u)| now.0.saturating_sub(at) < p.gap_ticks && line.urgency <= u)
        {
            return Err(ReplyRefused::Gap);
        }
        if d > p.leave_m {
            return Err(ReplyRefused::OutOfReach);
        }

        let ctx = QueryCtx { player, speaker: Some(line.speaker), speaker_base: Some(base), listener: Some(Holder::Player(player)) };
        let (set, attach) = if let Some(set) = &line.replies {
            (set.clone(), None)
        } else {
            let q = Query::new(Concept::Named(attach_concept(&line.concept)), ctx.clone(), now);
            let Selection::Picked(picks) = db.select(&q, facts, mem) else { return Err(ReplyRefused::NoSet) };
            let Some(pick) = picks.into_iter().next() else { return Err(ReplyRefused::NoSet) };
            let Some(set) = pick.response.replies else { return Err(ReplyRefused::NoSet) };
            (set, pick.fire.then_some(pick.rule))
        };

        let q = Query::new(Concept::Named(set_concept(&set)), ctx.clone(), now).mode(Mode::Ranked { max: p.max });
        let Selection::Picked(picks) = db.select(&q, facts, mem) else { return Err(ReplyRefused::NoOptions) };
        let mut options = SmallVec::new();
        let mut rules = SmallVec::new();
        for (value, pick) in (0i32..).zip(picks.into_iter().take(MAX_OPTIONS)) {
            let rule = db.rule(pick.rule);
            options.push(ReplyOption {
                value,
                slot: rule.slot.clone().unwrap_or_else(|| rule.id.clone()),
                rule: rule.id.clone(),
                label: pick.response.line,
                too_far: opens_talk(db, pick.rule) && d > p.talk_m,
            });
            rules.push(pick.rule);
        }
        if options.is_empty() {
            return Err(ReplyRefused::NoOptions);
        }

        let replaced = self.open.remove(&player).map(|o| resolved(&o, None, ReplyEnd::Cancelled, now));
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let offer = ReplyOffer {
            id,
            speaker: line.speaker,
            player,
            set,
            urgency: line.urgency,
            options,
            deadline: Deadline { at_tick: DialogueTick(now.0 + p.window_ticks), default: REPLY_IGNORE },
            opened: now,
        };
        self.open.insert(player, Open { offer, rules, attach, ctx });
        self.last.insert(player, (now.0, line.urgency));
        Ok(Opened { id, replaced })
    }

    /// The player picked a reply ("Resolve", pick): host-validated, fires memory, cues the outcome.
    pub fn pick(&mut self, cmd: &ReplyCommand, host: &dyn ReplyHost, db: &RuleDb, mem: &mut DialogueMemory, now: DialogueTick) -> Result<ReplyStep, PickRejected> {
        let ReplyCommand::Pick { player, offer, value } = *cmd;
        let open = self.open.get(&player).ok_or(PickRejected::NoOffer)?;
        if open.offer.id != offer {
            return Err(PickRejected::StaleOffer);
        }
        let i = usize::try_from(value).ok().filter(|&i| i < open.rules.len()).ok_or(PickRejected::NotOffered)?;
        if opens_talk(db, open.rules[i]) && host.distance(open.offer.speaker, player).is_none_or(|d| d > self.params.talk_m) {
            return Err(PickRejected::TooFar);
        }
        let Some(open) = self.open.remove(&player) else { return Err(PickRejected::NoOffer) };
        let idx = open.rules[i];
        let option = &open.offer.options[i];
        if let Some(rule) = open.attach {
            mem.fire(db, &RuleFired { rule, ctx: open.ctx.clone(), tick: now, fact: None });
        }
        let fired = RuleFired { rule: idx, ctx: open.ctx.clone(), tick: now, fact: None };
        mem.fire(db, &fired);

        let mut cue = None;
        let mut open_talk = false;
        if let Some(then) = &db.rule(idx).response.then {
            if then.concept.as_str() == TALK_OPEN {
                open_talk = true;
            } else if then.who == FollowWho::Speaker {
                // A reply's listener is the player, who never barks: only the speaker answers.
                let due = DialogueTick(now.0 + u64::from(then.delay_ticks));
                cue = Some(
                    BarkCue::new(open.offer.speaker, then.concept.clone(), BarkUrgency::Reaction, due)
                        .with(event::REPLY, FactValue::Id(option.slot.clone()))
                        .with(event::REASON, FactValue::Id(open.offer.set.clone()))
                        .follow_up(),
                );
            }
        }
        let resolved = resolved(&open, Some(option.rule.clone()), ReplyEnd::Picked(option.slot.clone()), now);
        Ok(ReplyStep { resolved, cue, open_talk, fired: Some(fired) })
    }

    /// One host tick: ends offers that ran out or were walked away from (`Ignored`, with the
    /// `reply.<set>.ignored` cue), and those whose speaker is gone, cannot speak or
    /// fights the player, or whose player opened a dialogue session (`Cancelled`, no cue). Call it before the tick's
    /// [`Self::pick`]s: an offer that ends on a tick takes no answer on it.
    /// The offers left know which options are too far away to pick ([`ReplyOption::too_far`]).
    pub fn tick(&mut self, now: DialogueTick, host: &dyn ReplyHost, db: &RuleDb, facts: &dyn Facts) -> Vec<ReplyStep> {
        let ReplyParams { leave_m, talk_m, .. } = self.params;
        let mut out = Vec::new();
        self.open.retain(|_, o| {
            let speaker = o.offer.speaker;
            let player = o.offer.player;
            let distance = host.distance(speaker, player);
            let end = match (host.speaker_base(speaker), distance) {
                (Some(_), Some(_)) if host.session_open(player) || host.hostile(speaker, player) || muted(&o.ctx, db, facts) => {
                    Some(ReplyEnd::Cancelled)
                }
                (Some(_), Some(d)) if o.offer.deadline.due(now) || d > leave_m => Some(ReplyEnd::Ignored),
                (Some(_), Some(_)) => None,
                _ => Some(ReplyEnd::Cancelled),
            };
            let Some(end) = end else {
                for (option, rule) in o.offer.options.iter_mut().zip(&o.rules) {
                    option.too_far = opens_talk(db, *rule) && distance.is_none_or(|d| d > talk_m);
                }
                return true;
            };
            let cue = (end == ReplyEnd::Ignored).then(|| {
                BarkCue::new(speaker, ignored_concept(&o.offer.set), BarkUrgency::Reaction, now)
                    .with(event::REASON, FactValue::Id(o.offer.set.clone()))
                    .follow_up()
            });
            out.push(ReplyStep { resolved: resolved(o, None, end, now), cue, open_talk: false, fired: None });
            false
        });
        out
    }

    /// Ends the offers `speaker` made, without an outcome: its line was cut, or an interrupt
    /// (combat, a crime) involves it.
    pub fn cancel_speaker(&mut self, speaker: ActorKey, now: DialogueTick) -> Vec<ReplyResolved> {
        let mut out = Vec::new();
        self.open.retain(|_, o| {
            if o.offer.speaker != speaker {
                return true;
            }
            out.push(resolved(o, None, ReplyEnd::Cancelled, now));
            false
        });
        out
    }

    /// Ends the player's offer without an outcome: an interrupt involves the player, or the
    /// player opened a dialogue session.
    pub fn cancel_player(&mut self, player: PlayerId, now: DialogueTick) -> Option<ReplyResolved> {
        self.open.remove(&player).map(|o| resolved(&o, None, ReplyEnd::Cancelled, now))
    }
}

/// Picking the rule opens the dialogue window.
fn opens_talk(db: &RuleDb, rule: RuleIdx) -> bool {
    db.rule(rule).response.then.as_ref().is_some_and(|t| t.concept.as_str() == TALK_OPEN)
}

/// `speaker.can_speak` is 0 for the offer's speaker.
fn muted(ctx: &QueryCtx, db: &RuleDb, facts: &dyn Facts) -> bool {
    db.table().spec(frame::SPEAKER_CAN_SPEAK).is_some_and(|spec| {
        facts.get(ctx, frame::SPEAKER_CAN_SPEAK, spec).number().is_some_and(|v| v == 0.0)
    })
}

fn resolved(o: &Open, rule: Option<RecordId>, end: ReplyEnd, now: DialogueTick) -> ReplyResolved {
    ReplyResolved { speaker: o.offer.speaker, player: o.offer.player, set: o.offer.set.clone(), rule, end, tick: now }
}
