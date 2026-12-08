//! Noticing a concern and choosing what to do about it (`AI20b`; world-reactions.md "Pipeline" 5, ai.md
//! "Interrupt contract" row 4): the `Notice` drive's inputs, its overlays and the `Reaction` directive it pushes.
//!
//! - **Pick** ([`notice`]): of the concerns an actor discovered this decision (`AI21` says which), the one with
//!   the heaviest rung ([`ConcernRules::rung_for`]: kind × the host's relation × whether this actor saw the
//!   culprit), then the highest severity, then the lowest id; `Ignore` rows and concerns still inside their
//!   **rate limit** are skipped. The limit is per actor per concern ([`NoticeMemory`], tunable
//!   `ai.notice.repeat_s`) and runs on a chain of due ticks (`next = due + repeat`, or `now + repeat` after a
//!   gap), so an actor deciding every tick and one deciding every few ticks notice the same concern as often:
//!   each at its first decision on or after the same due tick (tier invariance, the co-op rule).
//! - **Act** ([`NoticeAct`]): `Glance` and `Bark` are overlays (a look-at, a bark cue) that pre-empt nothing;
//!   `Investigate` is heavy: it feeds the `Notice` drive ([`NoticeInputs`], the default records in
//!   [`DEFAULT_DRIVES`]) and, when the drive wins the decision, [`push_investigation`] puts a
//!   [`DirectiveSource::Reaction`] [`DirectiveKind::Investigate`] on the stack, limited to
//!   `ai.notice.investigate_min` game minutes; the stack then serves it (saved, tier 0 walks there and waits).
//!   Concern claims keep it to one investigator: a heavy rung on a concern another actor claimed glances.
//! - **Rungs not built yet** stand in for the nearest built act until their slices land: `Confront`, `Report`
//!   and `Tidy` investigate the place (the walk there is their first step; `AI22`, `AI24`), `Flee` glances
//!   (the Flee drive is row 1, `AI37`). The mapping is [`NoticeAct::of`], one line per rung to replace.
//! - **The band** (Curious/Suspicious) stays with the perception reaction layer (`AI8h2`) until the drive layer
//!   replaces it; relation and culprit knowledge reach the drive through the rung.
//!
//! Bevy-free, never names a game.

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;
use sf_records::{FileError, FileOutcome, RecordDb, RecordFormat, SourceId, apply_record_file};
use sf_rpg::GameTime;
use sf_world::Location;

use crate::concern::{Concern, ConcernBoard, ConcernId};
use crate::concern_rules::{ConcernRules, RelationOf, Rung};
use crate::directive::{DirectiveDone, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, Limit, StackPolicy};
use crate::drive::Inputs;
use crate::ids::{ConcernKindId, DirectiveId, InputId};
use crate::perception::PerceptClock;

/// The framework's default drives (`directive`, `notice`): a record file of the framework's base folder
/// ([`sf_base::FRAMEWORK`]), by its path there and in the VFS.
pub const DEFAULT_DRIVES: &str = "framework/records/sf_ai_drives.ron";
/// Input: the directive stack has something to serve (0 or 1).
pub const DIRECTIVE_HAS_INPUT: &str = "directive.has";
/// Input: the noticed concern's severity, 0..1 (0 when nothing was noticed).
pub const NOTICE_SEVERITY_INPUT: &str = "notice.severity";
/// Input: the noticed concern's rung as its ladder index (`Ignore` 0 ... `Flee` 7; 0 when nothing).
pub const NOTICE_RUNG_INPUT: &str = "notice.rung";
/// The `Notice` drive's record id in [`DEFAULT_DRIVES`].
pub const NOTICE_DRIVE: &str = "notice";

/// Applies [`DEFAULT_DRIVES`] into `source` (drive kinds registered first, [`crate::register_drive_kinds`]).
///
/// # Errors
/// The file is missing or does not parse.
pub fn apply_default_drives(db: &mut RecordDb, source: SourceId) -> Result<FileOutcome, FileError> {
    let text = sf_base::FRAMEWORK.read(DEFAULT_DRIVES).map_err(|e| FileError { message: e.to_string(), line: 0, column: 0 })?;
    apply_record_file(db, source, &text, RecordFormat::Ron)
}

/// Notice tunables (`ai.notice.*`, bound in `sf_ai_bevy`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoticeConfig {
    /// Seconds before an actor notices the same concern again.
    pub repeat_s: f32,
    /// Game minutes an investigation lasts once served.
    pub investigate_min: u32,
}

impl Default for NoticeConfig {
    fn default() -> Self {
        Self {
            // tunables: const (bound from ai.notice.repeat_s in sf_ai_bevy, AI20b)
            repeat_s: 30.0,
            // tunables: const (bound from ai.notice.investigate_min in sf_ai_bevy, AI20b)
            investigate_min: 10,
        }
    }
}

/// What a noticed concern makes the actor do (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoticeAct {
    /// Look at it (an overlay).
    Glance,
    /// Say something about it (an overlay: a bark cue, `AI30`).
    Bark,
    /// Go and look (the `Notice` drive; a `Reaction` directive when it wins).
    Investigate,
}

impl NoticeAct {
    /// The built act of a rung (`None` for `Ignore`); unbuilt rungs stand in (module docs).
    #[must_use]
    #[allow(clippy::match_same_arms)] // one arm per rung: each stand-in is replaced by its own slice
    pub fn of(rung: Rung) -> Option<Self> {
        match rung {
            Rung::Ignore => None,
            Rung::Glance => Some(Self::Glance),
            Rung::Bark => Some(Self::Bark),
            Rung::Investigate => Some(Self::Investigate),
            // Stand-ins until AI22 (Confront, Report) and AI24 (Tidy): go to the place first.
            Rung::Confront | Rung::Report | Rung::Tidy => Some(Self::Investigate),
            // Stand-in until AI37's Flee drive.
            Rung::Flee => Some(Self::Glance),
        }
    }

    /// An overlay: pre-empts nothing, needs no drive.
    #[must_use]
    pub fn is_overlay(self) -> bool {
        self != Self::Investigate
    }
}

/// A concern an actor noticed this decision.
#[derive(Clone, Debug, PartialEq)]
pub struct Noticed {
    pub concern: ConcernId,
    pub kind: ConcernKindId,
    /// The rung the rules gave (the drive reads it).
    pub rung: Rung,
    /// What the actor does ([`NoticeAct::of`], a glance when a heavy rung's concern is claimed by another).
    pub act: NoticeAct,
    pub severity: f32,
    /// Where it is.
    pub at: Location,
}

/// Per actor: when each concern may be noticed again (module docs). Bounded by the concerns alive: the host
/// calls [`Self::retain`] with the board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeMemory {
    /// Concern and the first tick it may be noticed again, by concern id.
    due: Vec<(ConcernId, u64)>,
}

impl NoticeMemory {
    /// Whether `id` may be noticed at `tick`.
    #[must_use]
    pub fn due(&self, id: ConcernId, tick: u64) -> bool {
        self.find(id).is_none_or(|i| tick >= self.due[i].1)
    }

    /// Records a notice of `id` at `tick` (module docs: the due chain).
    pub fn mark(&mut self, id: ConcernId, tick: u64, repeat_ticks: u64) {
        if let Some(i) = self.find(id) {
            let due = self.due[i].1;
            let next = if tick.saturating_sub(due) < repeat_ticks { due + repeat_ticks } else { tick + repeat_ticks };
            self.due[i].1 = next;
        } else {
            let at = self.due.partition_point(|&(c, _)| c < id);
            self.due.insert(at, (id, tick + repeat_ticks));
        }
    }

    /// Forgets concerns that are gone.
    pub fn retain(&mut self, mut alive: impl FnMut(ConcernId) -> bool) {
        self.due.retain(|&(c, _)| alive(c));
    }

    /// Concerns remembered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.due.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.due.is_empty()
    }

    fn find(&self, id: ConcernId) -> Option<usize> {
        self.due.binary_search_by(|&(c, _)| c.cmp(&id)).ok()
    }
}

/// `repeat_s` in whole ticks (at least 1).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a positive, bounded tunable over the tick
fn repeat_ticks(cfg: NoticeConfig, now: PerceptClock) -> u64 {
    if now.tick_s > 0.0 && cfg.repeat_s.is_finite() { ((cfg.repeat_s / now.tick_s).ceil() as u64).max(1) } else { 1 }
}

/// What `observer` notices of `seen` at `now` (module docs), marking it in `memory`; `None` when every concern
/// is ignored or rate-limited.
pub fn notice<'c>(
    observer: ActorKey,
    seen: impl IntoIterator<Item = &'c Concern>,
    rules: &ConcernRules,
    host: &impl RelationOf,
    memory: &mut NoticeMemory,
    now: PerceptClock,
    cfg: &NoticeConfig,
) -> Option<Noticed> {
    let mut best: Option<(&Concern, Rung)> = None;
    for c in seen {
        if !memory.due(c.id, now.tick) {
            continue;
        }
        let rung = rules.rung_for(observer, c, host);
        if rung == Rung::Ignore {
            continue;
        }
        // Heaviest rung, then highest severity, then the lowest id.
        let better = best.is_none_or(|(b, br)| {
            rung.cmp(&br).then(c.severity.total_cmp(&b.severity)).then(b.id.cmp(&c.id)).is_gt()
        });
        if better {
            best = Some((c, rung));
        }
    }
    let (c, rung) = best?;
    let mut act = NoticeAct::of(rung)?;
    if act == NoticeAct::Investigate && c.claimed_by.is_some_and(|a| a != observer) {
        act = NoticeAct::Glance;
    }
    memory.mark(c.id, now.tick, repeat_ticks(*cfg, now));
    Some(Noticed {
        concern: c.id,
        kind: c.kind,
        rung,
        act,
        severity: c.severity,
        at: Location::new(c.space.clone(), c.at),
    })
}

/// The `Notice` drive's input ids in a host's [`Inputs`] vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoticeInputs {
    pub has_directive: InputId,
    pub severity: InputId,
    pub rung: InputId,
}

impl NoticeInputs {
    /// Registers (or finds) the three inputs.
    pub fn register(inputs: &mut Inputs) -> Self {
        Self {
            has_directive: inputs.add(DIRECTIVE_HAS_INPUT),
            severity: inputs.add(NOTICE_SEVERITY_INPUT),
            rung: inputs.add(NOTICE_RUNG_INPUT),
        }
    }

    /// Writes this decision's values into `values` (indexed by [`InputId`]; grown if short): whether the stack
    /// has a directive, and the noticed concern's severity and rung (0 for nothing noticed or an overlay: an
    /// overlay never feeds the drive).
    pub fn fill(&self, values: &mut Vec<f32>, has_directive: bool, noticed: Option<&Noticed>) {
        let heavy = noticed.filter(|n| !n.act.is_overlay());
        let rung = heavy.map_or(0.0, |n| f32::from(n.rung.index()));
        for (id, v) in [
            (self.has_directive, if has_directive { 1.0 } else { 0.0 }),
            (self.severity, heavy.map_or(0.0, |n| n.severity)),
            (self.rung, rung),
        ] {
            let i = usize::from(id.0);
            if values.len() <= i {
                values.resize(i + 1, 0.0);
            }
            values[i] = v;
        }
    }
}

/// The `Notice` drive won for `observer`: claims the concern on `board` (false: another investigator has it, nothing
/// pushed), ends the actor's earlier investigation and pushes a [`DirectiveSource::Reaction`]
/// [`DirectiveKind::Investigate`] of the place with origin = the concern kind's name, limited to
/// `investigate_min` game minutes. Returns its id.
#[allow(clippy::too_many_arguments)] // the stack's push context plus the board claim
pub fn push_investigation<P: StackPolicy + ?Sized>(
    noticed: &Noticed,
    kind_name: &str,
    board: &mut ConcernBoard,
    stack: &mut DirectiveStack,
    now: GameTime,
    cfg: &NoticeConfig,
    policy: &P,
    events: &mut Vec<DirectiveDone>,
) -> Option<DirectiveId> {
    if noticed.act != NoticeAct::Investigate || !board.claim(noticed.concern, stack.actor()) {
        return None;
    }
    stack.cancel_where(now, policy, events, |d| {
        d.spec.source == DirectiveSource::Reaction && matches!(d.spec.kind, DirectiveKind::Investigate(_))
    });
    let spec = DirectiveSpec::new(DirectiveKind::Investigate(noticed.at.clone()), DirectiveSource::Reaction)
        .limit(Limit::For { minutes: cfg.investigate_min })
        .origin(kind_name);
    Some(stack.push(spec, now, policy, events))
}
