//! Knowing an activity can be done before choosing it (LF-3, `docs/roadmaps/life.md` section 3 rules 7 and 9): pure, from
//! tables and counts, so a brain (also one far away) asks without a spatial query.
//!
//! - **Playable** ([`playable`], the [`OfferTable`]): body graph x activity, once per load. Every move the activity may
//!   ask needs its loop for this body over the base it rides on; with stand-ins on, a missing one counts and is listed.
//! - **Fillable** ([`fillable`]): the roles have something free, by the counts a place keeps per slot tag and prop class
//!   ([`Stock`]). It may say yes to what the host then cannot bind (a slot with one tag and another with the other, a prop
//!   too far from the slot): the host finds out when it starts and the brain picks something else.

use std::collections::{BTreeMap, BTreeSet};

use sf_records::RecordId;

use super::record::{Activity, Alt, Base, BaseAt, Do, Find, LifeTable, Move, RoleKind};
use crate::def::TagId;

/// The question to the host: has this body a clip for this text?
#[derive(Clone, Copy, Debug)]
pub struct ClipAsk<'a> {
    /// What the body is in (`None`: nothing in particular).
    pub base: Option<&'a Base>,
    /// The move it is the loop of; `None`: the base's own loop (its text may hold [`super::SLOT_CLIPS`]), or a clip played
    /// once over a base at a spot ([`Do::Play`]).
    pub mv: Option<&'a Move>,
    pub clip: &'a str,
}

/// A move (or a base's own loop) with no clip for a body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NoClip {
    pub base: Option<RecordId>,
    /// The use (`<class>.<use>`), or the clip of a [`Do::Play`]; `None`: the base's loop.
    pub mv: Option<RecordId>,
}

/// How one body graph can play one activity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playable {
    pub playable: bool,
    /// The bases it can be played over (none, though playable: it rides on none in particular).
    pub bases: Vec<RecordId>,
    /// By role: the classes that will do (empty for a slot or a landmark).
    pub classes: Vec<Vec<RecordId>>,
    /// It takes the slot of its slot roles (a base in a slot); else a slot role only says where.
    pub claims_slot: bool,
    /// What has no clip, whether or not a stand-in covers it.
    pub missing: BTreeSet<NoClip>,
}

/// How a body plays `activity`. `has` answers for the body; `hand_uses` are the names of the uses a held thing is taken
/// and put back with (after its class); `stand_ins`: a missing clip is covered. Of the clips it plays over its base one will
/// do (none, when it has uses too): those missing are left out.
pub fn playable(lib: &LifeTable, activity: &Activity, hand_uses: &[&str], stand_ins: bool, has: &mut dyn FnMut(ClipAsk<'_>) -> bool) -> Playable {
    let mut out = Playable { classes: vec![Vec::new(); activity.roles.len()], ..Playable::default() };
    let bases: Vec<Option<&Base>> = if activity.bases.is_empty() {
        vec![None]
    } else {
        lib.bases.values().filter(|b| activity.rides_on(Some(&b.id))).map(|b| Some(&**b)).collect()
    };
    for base in bases {
        let mut missing = BTreeSet::new();
        let id = base.map(|b| b.id.clone());
        // On its own feet a base may have no loop: the body's own standing and walking.
        let held = base.is_none_or(|b| {
            let own = b.parts.loop_.is_empty() && b.at != BaseAt::Slot;
            own || any(&b.parts.loop_, |clip| has(ClipAsk { base, mv: None, clip }))
        });
        if !held {
            missing.insert(NoClip { base: id.clone(), mv: None });
        }
        let mut classes = Vec::with_capacity(activity.roles.len());
        for (i, role) in activity.roles.iter().enumerate() {
            let usable = role.classes.iter().filter(|class| {
                let mut all = true;
                for mv in moves_on(lib, activity, i, class, hand_uses) {
                    let record = lib.moves.get(&mv);
                    if !record.is_some_and(|m| any(&m.parts.loop_, |clip| has(ClipAsk { base, mv: Some(m), clip }))) {
                        missing.insert(NoClip { base: id.clone(), mv: Some(mv) });
                        all = false;
                    }
                }
                all || stand_ins
            });
            classes.push(usable.cloned().collect::<Vec<_>>());
        }
        let plays: Vec<&Move> = activity.entries.iter().filter_map(|e| if let Do::Play(m) = &e.what { Some(&**m) } else { None }).collect();
        let mut shown = plays.is_empty() || activity.entries.iter().any(|e| matches!(e.what, Do::Use { .. }));
        for m in plays.into_iter().filter(|_| base.is_some_and(|b| b.at == BaseAt::Spot)) {
            let has = any(&m.parts.loop_, |clip| has(ClipAsk { base, mv: None, clip }));
            shown |= has || stand_ins;
            if !has {
                missing.insert(NoClip { base: id.clone(), mv: Some(m.id.clone()) });
            }
        }
        out.missing.append(&mut missing);
        let filled = activity.roles.iter().zip(&classes).all(|(r, c)| !r.kind.takes_class() || !c.is_empty());
        if (held || stand_ins) && filled && shown {
            out.playable = true;
            out.claims_slot |= base.is_some_and(|b| b.at == BaseAt::Slot);
            out.bases.extend(id);
            for (all, more) in out.classes.iter_mut().zip(classes) {
                all.extend(more);
                all.sort();
                all.dedup();
            }
        }
    }
    out
}

fn any(alts: &[Alt], mut has: impl FnMut(&str) -> bool) -> bool {
    alts.iter().any(|a| has(&a.clip))
}

/// The uses of `class` the activity may ask of role `role`: its entries', what undoes them, and the take and the put-back
/// of a thing that must be in the hand.
fn moves_on(lib: &LifeTable, activity: &Activity, role: usize, class: &RecordId, hand_uses: &[&str]) -> BTreeSet<RecordId> {
    let of = |name: &str| RecordId::new(&format!("{}.{name}", class.as_str()));
    let mut out = BTreeSet::new();
    for e in &activity.entries {
        let Do::Use { name, role: r } = &e.what else { continue };
        if *r != role {
            continue;
        }
        let id = of(name);
        if let Some(m) = lib.moves.get(&id) {
            out.extend(m.undo.clone());
            if m.held {
                out.extend(hand_uses.iter().map(|u| of(u)));
            }
        }
        out.insert(id);
    }
    out
}

/// Body graph x activity, computed once per load.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferTable(BTreeMap<String, BTreeMap<RecordId, Playable>>);

impl OfferTable {
    /// Every activity of `lib` for every body graph of `bodies` ([`playable`]).
    #[must_use]
    pub fn build(lib: &LifeTable, bodies: &[&str], hand_uses: &[&str], stand_ins: bool, has: &mut dyn FnMut(&str, ClipAsk<'_>) -> bool) -> Self {
        let row = |body: &&str, has: &mut dyn FnMut(&str, ClipAsk<'_>) -> bool| {
            lib.activities.iter().map(|(id, a)| (id.clone(), playable(lib, a, hand_uses, stand_ins, &mut |ask| has(body, ask)))).collect()
        };
        Self(bodies.iter().map(|b| ((*b).to_owned(), row(b, has))).collect())
    }

    /// How `body` plays `activity` (`None`: one of them is unknown).
    #[must_use]
    pub fn get(&self, body: &str, activity: &RecordId) -> Option<&Playable> {
        self.0.get(body)?.get(activity)
    }

    /// Every (body, activity) row.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &RecordId, &Playable)> {
        self.0.iter().flat_map(|(b, rows)| rows.iter().map(move |(a, p)| (b.as_str(), a, p)))
    }
}

/// How many there are, and how many of them nobody has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub all: u32,
    pub free: u32,
}

/// What a place holds (or an actor carries), counted: slots per tag, things per class, and which landmarks there are. A
/// slot counts under each of its tags. The host keeps it as things come and go and as claims change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stock {
    pub slots: BTreeMap<TagId, Count>,
    pub things: BTreeMap<RecordId, Count>,
    /// What the landmarks are (`fire`).
    pub landmarks: BTreeSet<String>,
}

impl Stock {
    /// One more slot with these tags.
    pub fn add_slot(&mut self, tags: &[TagId], free: bool) {
        for t in tags {
            let c = self.slots.entry(*t).or_default();
            c.all += 1;
            c.free += u32::from(free);
        }
    }

    /// One more thing of `class`.
    pub fn add_thing(&mut self, class: &RecordId, free: bool) {
        let c = self.things.entry(class.clone()).or_default();
        c.all += 1;
        c.free += u32::from(free);
    }
}

/// Whether every role of `activity` finds something free in `here` (an `own` role in `own`, what the actor carries).
///
/// # Errors
/// The index of the first role that does not.
pub fn fillable(activity: &Activity, how: &Playable, here: &Stock, own: &Stock) -> Result<(), usize> {
    // What earlier roles took.
    let mut slots: BTreeMap<TagId, u32> = BTreeMap::new();
    let mut things: BTreeMap<(bool, &RecordId), u32> = BTreeMap::new();
    for (i, role) in activity.roles.iter().enumerate() {
        let found = if let Find::Slot { all } = &role.find {
            let count = |t: &TagId| here.slots.get(t).copied().unwrap_or_default();
            if how.claims_slot {
                let free = all.iter().all(|t| count(t).free > slots.get(t).copied().unwrap_or(0));
                for t in all {
                    *slots.entry(*t).or_default() += 1;
                }
                free
            } else {
                all.iter().all(|t| count(t).all > 0)
            }
        } else if let Find::Landmark { is, .. } = &role.find {
            here.landmarks.contains(is)
        } else {
            let carried = role.kind == RoleKind::Own;
            let stock = if carried { own } else { here };
            let free = |c: &RecordId| stock.things.get(c).map_or(0, |n| n.free);
            let class = how.classes.get(i).into_iter().flatten().find(|c| free(c) > things.get(&(carried, *c)).copied().unwrap_or(0));
            if let Some(c) = class {
                *things.entry((carried, c)).or_default() += 1;
            }
            class.is_some()
        };
        if !found {
            return Err(i);
        }
    }
    Ok(())
}
