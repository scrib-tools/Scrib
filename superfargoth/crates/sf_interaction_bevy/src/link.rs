//! Links between objects, shell (`docs/specs/interaction-outcomes.md`, `IN34`): a use of a link's source runs a verb on
//! its targets.
//!
//! - **Names** ([`LinkNames`]): the host says which placement each name of a record is. A link whose source it does not
//!   know is not here and says nothing; an unknown target of a known source is one [`LinkReport`].
//! - **Run** ([`LinkSystems`], `Update`, after [`OutcomeSystems::Apply`]): each use that counted sends a
//!   [`ScriptActivate`] by the same actor to every target that offers the verb now (its states, its user's tags): the
//!   gates and the default of the next frame, never the target's scripts. A verb not offered is a target that is so
//!   already, and silent; a def without the verb at all is a report.
//! - **Chains**: a target's use is passed on like any other. It ends at a link it went through already, or after
//!   `interact.link.max_steps` links, with a report. Each fault is reported once per data rebuild.
//! - **Loaded, but no def** (`ScriptPlacements` has it, the index still does not [`SETTLE_TICKS`] later): it offers nothing
//!   and never will, so one report, and what waited for it is settled.
//! - **Absent target** (no def): the last verb of each link waits in memory, and one [`LinkPended`] asks the host to
//!   save it. When the target enters the index, the host sends its saved uses as one [`LinkPendingRest`] on that tick
//!   (none saved: an empty one, which clears what an earlier world left here; no host: what waits in memory counts).
//!   [`SETTLE_TICKS`] later, so its own saved state is back, they run one by one; [`LinkSettled`] says none is left.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use sf_interaction::{Link, PendingLink, PendingLinks, TagId, Tick};
use sf_records::RecordId;
use sf_script_bevy::ScriptPlacements;
use sf_script_bevy::sf_script::Handle;
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::outcome::{UsesTaken, offered};
use crate::{
    IndexChange, InteractionData, InteractionDefs, InteractionSettings, InteractionStateTags, InteractionSystems,
    InteractionTick, InteractionUser, OutcomeSystems, ScriptActivate,
};

/// Ticks between a target's insert and its waiting uses: a restored state is applied on the insert's tick or the next.
// tunables: const (message order, not feel)
const SETTLE_TICKS: u64 = 2;

/// The placement behind each name an `sf.interact.link` may use; filled by the host.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkNames(pub BTreeMap<String, PlacementId>);

/// `target` is not loaded: `entry` waits for it (the host adds it to the target's saved [`PendingLinks`]).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkPended {
    pub target: PlacementId,
    pub entry: PendingLink,
}

/// The uses saved for a target that just entered the index: they replace those in memory (module docs).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LinkPendingRest {
    pub target: PlacementId,
    pub pending: PendingLinks,
}

/// No use waits for `target` any more (the host clears its saved ones).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkSettled {
    pub target: PlacementId,
}

/// A link that did not do what its record says; the host logs it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LinkReport {
    pub link: RecordId,
    pub problem: LinkProblem,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkProblem {
    /// The host knows no object of this name.
    UnknownTarget(String),
    /// The host knows that the object of this name does not exist: the link never starts (sent by the host).
    UnknownSource(String),
    /// The target of this name is loaded and has no uses.
    NoUses(String),
    /// The target of this name has no such verb.
    NoVerb(String),
    /// The chain came back to a link it went through.
    Loop,
    /// The chain is longer than `interact.link.max_steps`.
    TooLong,
}

/// Where links run, in `Update` (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LinkSystems;

/// The links by the placement they start at, with their resolved targets: rebuilt with the data or the names.
#[derive(Resource, Debug, Default)]
struct LinkTable {
    generation: Option<u64>,
    /// Source to (index in the data's links, targets by index in the link's names).
    by_source: BTreeMap<PlacementId, Vec<(usize, Targets)>>,
    reported: BTreeSet<(TagId, LinkProblem)>,
}

type Targets = SmallVec<[(usize, PlacementId); 2]>;

/// The links each use sent last frame went through, by (actor, target, verb).
#[derive(Resource, Debug, Default)]
pub(crate) struct LinkRuns(BTreeMap<(Handle, PlacementId, TagId), SmallVec<[TagId; 4]>>);

/// What waits for each absent target, and since when a present one settles.
#[derive(Resource, Debug, Default)]
pub(crate) struct Waiting {
    uses: BTreeMap<PlacementId, PendingLinks>,
    settling: BTreeMap<PlacementId, Tick>,
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<LinkNames>()
        .init_resource::<LinkTable>()
        .init_resource::<LinkRuns>()
        .init_resource::<Waiting>()
        .add_message::<LinkPended>()
        .add_message::<LinkPendingRest>()
        .add_message::<LinkSettled>()
        .add_message::<LinkReport>()
        .configure_sets(Update, LinkSystems.after(OutcomeSystems::Apply))
        .add_systems(FixedUpdate, arrivals.after(InteractionSystems::Apply))
        .add_systems(Update, (resolve, run).chain().in_set(LinkSystems));
}

/// Targets that entered the index, and their saved uses.
#[allow(clippy::needless_pass_by_value)]
fn arrivals(
    tick: Res<InteractionTick>,
    mut index: MessageReader<IndexChange>,
    mut rests: MessageReader<LinkPendingRest>,
    mut waiting: ResMut<Waiting>,
) {
    for r in rests.read() {
        if r.pending.is_empty() {
            waiting.uses.remove(&r.target);
        } else {
            waiting.uses.insert(r.target, r.pending.clone());
        }
    }
    for change in index.read() {
        if let IndexChange::Insert { placement, .. } = change {
            waiting.settling.insert(*placement, tick.0);
        }
    }
}

/// Rebuilds the table when the data or the names changed.
#[allow(clippy::needless_pass_by_value)]
fn resolve(data: Res<InteractionData>, names: Res<LinkNames>, mut table: ResMut<LinkTable>, mut reports: MessageWriter<LinkReport>) {
    if table.generation == Some(data.generation()) && !names.is_changed() {
        return;
    }
    *table = LinkTable { generation: Some(data.generation()), ..LinkTable::default() };
    for (i, link) in data.links().iter().enumerate() {
        let Some(from) = names.0.get(&link.from) else { continue };
        let mut targets = Targets::new();
        for (n, name) in link.to.iter().enumerate() {
            match names.0.get(name) {
                Some(p) => targets.push((n, *p)),
                None => report(&mut table.reported, &mut reports, link, LinkProblem::UnknownTarget(name.clone())),
            }
        }
        table.by_source.entry(*from).or_default().push((i, targets));
    }
}

fn report(done: &mut BTreeSet<(TagId, LinkProblem)>, out: &mut MessageWriter<LinkReport>, link: &Link, problem: LinkProblem) {
    if done.insert((link.tag, problem.clone())) {
        out.write(LinkReport { link: link.id.clone(), problem });
    }
}

/// What a target needs to say whether it takes a verb.
#[derive(bevy_ecs::system::SystemParam)]
struct Targeted<'w, 's> {
    defs: Res<'w, InteractionDefs>,
    state: Res<'w, InteractionStateTags>,
    users: Query<'w, 's, &'static InteractionUser>,
    loaded: Option<Res<'w, ScriptPlacements>>,
}

enum Takes {
    Absent,
    NoVerb,
    NotNow,
    Yes,
}

impl Targeted<'_, '_> {
    fn loaded(&self, target: PlacementId) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.loaded.contains_key(&Handle(target.0)))
    }

    fn takes(&self, target: PlacementId, verb: TagId, actor: Handle) -> Takes {
        let Some(def) = self.defs.get(target) else { return Takes::Absent };
        if !def.slots.iter().map(|s| &s.verb).chain(&def.verbs).any(|v| v.verb == verb) {
            return Takes::NoVerb;
        }
        let user = self.users.iter().find(|u| u.actor == actor).map_or(&[][..], |u| u.tags.as_slice());
        let tags: SmallVec<[TagId; 8]> = self.state.tags(target).iter().chain(user).copied().collect();
        if offered(def, verb, None, &tags) { Takes::Yes } else { Takes::NotNow }
    }
}

/// Passes this frame's uses on, then one waiting use of each settled target (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn run(
    (data, settings, tick): (Res<InteractionData>, Res<InteractionSettings>, Res<InteractionTick>),
    taken: Res<UsesTaken>,
    targeted: Targeted,
    mut table: ResMut<LinkTable>,
    mut runs: ResMut<LinkRuns>,
    mut waiting: ResMut<Waiting>,
    mut out: MessageWriter<ScriptActivate>,
    (mut pended, mut settled, mut reports): (MessageWriter<LinkPended>, MessageWriter<LinkSettled>, MessageWriter<LinkReport>),
) {
    // A use sent last frame was collected in this one: the entries are over either way.
    let came = std::mem::take(&mut runs.0);
    let mut send = |actor: Handle, target: PlacementId, verb: TagId, through: &[TagId]| {
        let run = runs.0.entry((actor, target, verb)).or_insert_with(|| {
            out.write(ScriptActivate { target: Handle(target.0), actor, verb: Some(verb) });
            SmallVec::new()
        });
        for t in through {
            if !run.contains(t) {
                run.push(*t);
            }
        }
    };
    let LinkTable { by_source, reported, .. } = &mut *table;
    for u in &taken.0 {
        let (source, actor) = (PlacementId(u.activation.target.0), u.activation.actor);
        let (Some(verb), Some(links)) = (u.verb, by_source.get(&source)) else { continue };
        let through = came.get(&(actor, source, verb)).map_or(&[][..], SmallVec::as_slice);
        for (i, targets) in links {
            let Some(link) = data.links().get(*i) else { continue };
            let Some(verb) = link.follows(verb) else { continue };
            if through.contains(&link.tag) {
                report(reported, &mut reports, link, LinkProblem::Loop);
                continue;
            }
            if through.len() >= usize::from(settings.0.link_max_steps) {
                report(reported, &mut reports, link, LinkProblem::TooLong);
                continue;
            }
            let passed: SmallVec<[TagId; 4]> = through.iter().copied().chain([link.tag]).collect();
            for &(name, target) in targets {
                match targeted.takes(target, verb, actor) {
                    Takes::Yes => send(actor, target, verb, &passed),
                    Takes::NotNow => {}
                    Takes::NoVerb => report(reported, &mut reports, link, LinkProblem::NoVerb(link.to[name].clone())),
                    Takes::Absent => {
                        let entry = PendingLink { link: link.tag, verb, actor: actor.0 };
                        waiting.uses.entry(target).or_default().push(entry);
                        pended.write(LinkPended { target, entry });
                        // Its def may be on its way; if none comes, it has none.
                        if targeted.loaded(target) {
                            waiting.settling.entry(target).or_insert(tick.0);
                        }
                    }
                }
            }
        }
    }

    let Waiting { uses, settling } = &mut *waiting;
    settling.retain(|&target, since| {
        if tick.0.0 < since.0 + SETTLE_TICKS {
            return true;
        }
        // The name a waiting use's link has for the target.
        let named = |tag: TagId| {
            let link = data.links().iter().find(|l| l.tag == tag)?;
            let targets = by_source.values().flatten().filter(|(i, _)| data.links().get(*i).is_some_and(|l| l.tag == tag));
            let n = targets.flat_map(|(_, t)| t).find(|(_, p)| *p == target)?.0;
            Some((link, link.to[n].clone()))
        };
        if targeted.defs.get(target).is_none() {
            // Gone again meanwhile: they wait for the next time.
            if !targeted.loaded(target) {
                return false;
            }
            while let Some(p) = uses.get_mut(&target).and_then(PendingLinks::pop) {
                if let Some((link, name)) = named(p.link) {
                    report(reported, &mut reports, link, LinkProblem::NoUses(name));
                }
            }
            uses.remove(&target);
            settled.write(LinkSettled { target });
            return false;
        }
        let Some(owed) = uses.get_mut(&target) else { return false };
        if let Some(p) = owed.pop() {
            let actor = Handle(p.actor);
            match targeted.takes(target, p.verb, actor) {
                Takes::Yes => send(actor, target, p.verb, &[p.link]),
                Takes::NoVerb => {
                    if let Some((link, name)) = named(p.link) {
                        report(reported, &mut reports, link, LinkProblem::NoVerb(name));
                    }
                }
                Takes::NotNow | Takes::Absent => {}
            }
            if owed.is_empty() {
                settled.write(LinkSettled { target });
            }
            // The next one sees what this one changed.
            *since = tick.0;
        }
        if owed.is_empty() {
            uses.remove(&target);
        }
        uses.contains_key(&target)
    });
}
