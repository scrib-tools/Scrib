//! LF-3: places and what they offer (`docs/roadmaps/life.md` section 3, ai-schedules.md "Doing something at a place").
//! Pure, Bevy-free.
//!
//! **Canonical technique:** the place owns the activity (Rockstar's scenario points: who, when, how many, how long, how
//! likely, in groups a script switches; "smart areas", ai-freetime.md). A schedule window says only the *occasion* and that
//! the actor does something ([`crate::WindowAct::Do`]); what there is to do is data of the place.
//!
//! - [`PlaceKindData`] (`sf.ai.place`, [`PLACE_KIND`]): a kind of place and its named offers, so a mod adds one offer to a
//!   place by its name without repeating the others. [`OfferGroupData`] (`sf.ai.offer_group`, [`OFFER_GROUP_KIND`]):
//!   whether a group of offers is on before anyone switches it. Compiled into [`PlaceKinds`].
//! - [`Area`]: one place, named and given a kind by the game (the framework never says how: an interior, a building, a
//!   stretch of street). [`Areas`] answers which are in range.
//! - [`survey`]: every offer of the areas in range and why it is shut ([`No`]): occasion, kind of thing, resting after a
//!   failure, group, hours, room left ([`Crowd`]), condition, then what the host answers ([`OfferWorld::can`]): playable by
//!   this body, and fillable (`sf_interaction::life::can`). [`choose`]: one of the open ones by weight, seeded by the actor
//!   and the minute, so the same actor at the same time picks the same. An activity several areas in range offer counts once,
//!   with the weight it has in the area where it weighs most: how many areas overlap changes nothing. Which of them it is
//!   done in is a second draw.
//!
//! Activities are named by record id only: this crate and `sf_interaction` do not know each other, the host joins them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sf_calendar::CalendarView;
use sf_ids::clock::MS_PER_MINUTE;
use sf_ids::{ActorKey, GameInstant};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_rpg::rules::{Condition, FactKey, FactResolver, FactTable, FactValue};
use sf_world::Location;

use crate::doing::Doing;
use crate::schedule::DayMinute;
use crate::sight::{actor_hash, mix64};

/// `sf_records` kind of place kinds.
pub const PLACE_KIND: &str = "sf.ai.place";
/// `sf_records` kind of offer groups.
pub const OFFER_GROUP_KIND: &str = "sf.ai.offer_group";

/// Registers [`PLACE_KIND`] and [`OFFER_GROUP_KIND`] (called by [`crate::register_schedule_kinds`]).
pub(crate) fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PlaceKindData>(PLACE_KIND)?;
    db.register_serde::<OfferGroupData>(OFFER_GROUP_KIND)
}

// ---------------------------------------------------------------------------------------------------------
// File form

fn one() -> f32 {
    1.0 // tunables: const (a record field's default: an offer that gives no weight counts once)
}

fn on() -> bool {
    true
}

/// A kind of place (`sf.ai.place`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceKindData {
    /// By name.
    #[serde(default)]
    pub offers: BTreeMap<String, OfferData>,
}

/// One thing to do at a place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferData {
    /// The activity record.
    pub activity: String,
    /// The occasion kinds it is for (a window's `occasion`): any of them.
    #[serde(rename = "for")]
    pub occasions: Vec<String>,
    /// For whom, and in which circumstances: criteria over `self.`, `place.` and `world.` facts, all of them (empty:
    /// always).
    #[serde(default)]
    pub when: Vec<String>,
    /// How likely against the other open offers.
    #[serde(default = "one")]
    pub weight: f32,
    /// How many actors at once in one place (left out: as many as find room).
    #[serde(default)]
    pub at_once: Option<u32>,
    /// `("08:00", "12:00")` ranges of the calendar day, any of them; one whose end is before its start crosses midnight
    /// (empty: always).
    #[serde(default)]
    pub hours: Vec<[DayMinute; 2]>,
    /// How long one actor stays at it, game minutes, a range (left out: until it is done or the occasion ends).
    #[serde(default)]
    pub stay_min: Option<[f32; 2]>,
    /// The group that switches it (left out: never switched).
    #[serde(default)]
    pub group: Option<String>,
}

/// A group of offers (`sf.ai.offer_group`). A group no record declares is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferGroupData {
    /// Whether it is on until a script, a quest or the calendar switches it ([`GroupSwitches`]).
    #[serde(default = "on")]
    pub on: bool,
}

// ---------------------------------------------------------------------------------------------------------
// Compiled form

/// An offer, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub activity: RecordId,
    pub occasions: Vec<String>,
    pub when: Condition,
    pub weight: f32,
    pub at_once: Option<u32>,
    pub hours: Vec<[DayMinute; 2]>,
    pub stay_min: Option<[f32; 2]>,
    pub group: Option<String>,
}

/// What is wrong with an offer; the offer is left out, the rest of its place stays.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("place {place}, offer {offer:?}, {field}: {message}")]
pub struct PlaceIssue {
    pub place: RecordId,
    pub offer: String,
    pub field: &'static str,
    pub message: String,
}

/// Every kind of place, compiled, and the fact keys its conditions read.
#[derive(Clone, Debug, Default)]
pub struct PlaceKinds {
    /// The host answers each key by its text ([`FactTable::text`]).
    pub facts: FactTable,
    kinds: BTreeMap<RecordId, BTreeMap<String, Offer>>,
    /// The groups that are off until switched on.
    off: BTreeSet<String>,
}

/// The namespaces a `when` may read beside the fact table's own (`world.` and the dialogue's).
struct PlaceNamespaces;

impl FactResolver for PlaceNamespaces {
    fn resolve(&self, text: &str) -> Option<u32> {
        // content: code (namespaces of the condition language)
        ["self", "place"].contains(&text.split('.').next()?).then_some(0)
    }
}

impl PlaceKinds {
    /// The places and groups of `db`.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<PlaceIssue>) {
        let (mut out, mut issues) = (Self::default(), Vec::new());
        for (id, data) in db.iter::<PlaceKindData>() {
            let mut offers = BTreeMap::new();
            for (name, offer) in &data.offers {
                match out.compile(offer) {
                    Ok(o) => {
                        offers.insert(name.clone(), o);
                    }
                    Err((field, message)) => issues.push(PlaceIssue { place: id.clone(), offer: name.clone(), field, message }),
                }
            }
            out.kinds.insert(id.clone(), offers);
        }
        out.off = db.iter::<OfferGroupData>().filter(|(_, g)| !g.on).map(|(id, _)| id.as_str().to_owned()).collect();
        (out, issues)
    }

    fn compile(&mut self, d: &OfferData) -> Result<Offer, (&'static str, String)> {
        if d.activity.is_empty() {
            return Err(("activity", "no activity".to_owned()));
        }
        if d.occasions.is_empty() || d.occasions.iter().any(String::is_empty) {
            return Err(("for", "it needs the occasions it is for".to_owned()));
        }
        if !(d.weight.is_finite() && d.weight > 0.0) {
            return Err(("weight", format!("{} is not above 0", d.weight)));
        }
        if d.at_once == Some(0) {
            return Err(("at_once", "0 lets nobody in".to_owned()));
        }
        if let Some([from, _]) = d.hours.iter().find(|[from, to]| from == to) {
            return Err(("hours", format!("{from} to {from} is empty")));
        }
        if let Some([a, b]) = d.stay_min.filter(|[a, b]| !(*a > 0.0 && a <= b && b.is_finite())) {
            return Err(("stay_min", format!("{a} to {b} is no range of minutes")));
        }
        let when = Condition::parse_all(&d.when, &mut self.facts, &PlaceNamespaces).map_err(|(i, e)| ("when", format!("[{i}]: {e}")))?;
        Ok(Offer {
            activity: RecordId::new(&d.activity),
            occasions: d.occasions.clone(),
            when,
            weight: d.weight,
            at_once: d.at_once,
            hours: d.hours.clone(),
            stay_min: d.stay_min,
            group: d.group.as_ref().map(|g| g.to_ascii_lowercase()),
        })
    }

    /// The offers of a kind of place, by name (`None`: no such kind).
    #[must_use]
    pub fn offers(&self, kind: &RecordId) -> Option<&BTreeMap<String, Offer>> {
        self.kinds.get(kind)
    }

    /// Every kind of place, in id order.
    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &BTreeMap<String, Offer>)> {
        self.kinds.iter()
    }

    /// Whether `offer`'s group is on.
    #[must_use]
    pub fn group_on(&self, offer: &Offer, switches: &GroupSwitches) -> bool {
        offer.group.as_ref().is_none_or(|g| switches.0.get(g).copied().unwrap_or_else(|| !self.off.contains(g)))
    }
}

/// The groups someone switched (a script, a quest, the calendar); the others are as their record says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupSwitches(BTreeMap<String, bool>);

impl GroupSwitches {
    pub fn set(&mut self, group: &str, on: bool) {
        self.0.insert(group.to_ascii_lowercase(), on);
    }

    /// Back to what its record says.
    pub fn reset(&mut self, group: &str) {
        self.0.remove(&group.to_ascii_lowercase());
    }
}

// ---------------------------------------------------------------------------------------------------------
// Places of the world

/// One place: an area the game names and gives a kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub id: RecordId,
    /// An `sf.ai.place` record (an unknown one offers nothing).
    pub kind: RecordId,
    pub at: Location,
    /// How far it reaches round `at`, m.
    pub reach_m: f32,
}

/// The areas the game has named, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Areas(BTreeMap<RecordId, Area>);

impl Areas {
    /// Adds `area`, or replaces the one of its name.
    pub fn insert(&mut self, area: Area) {
        self.0.insert(area.id.clone(), area);
    }

    pub fn remove(&mut self, id: &RecordId) -> Option<Area> {
        self.0.remove(id)
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&Area> {
        self.0.get(id)
    }

    /// Those that reach within `radius_m` of `place`, in id order.
    pub fn in_range<'a>(&'a self, place: &'a Location, radius_m: f32) -> impl Iterator<Item = &'a Area> {
        self.0.values().filter(move |a| {
            a.at.worldspace == place.worldspace && a.at.pos.delta(place.pos).length() <= f64::from(radius_m + a.reach_m)
        })
    }
}

/// Who is at which offer of which area, until when: the room left. Derived (each actor's directive carries its own).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Crowd {
    at: BTreeMap<RecordId, BTreeMap<ActorKey, (String, Option<GameInstant>)>>,
    of: BTreeMap<ActorKey, RecordId>,
}

impl Crowd {
    /// `actor` is at `offer` of `area` until `until` (`None`: open), and nowhere else.
    pub fn join(&mut self, actor: ActorKey, area: &RecordId, offer: &str, until: Option<GameInstant>) {
        self.leave(actor);
        self.of.insert(actor, area.clone());
        self.at.entry(area.clone()).or_default().insert(actor, (offer.to_owned(), until));
    }

    /// Whether [`Self::join`] would change nothing.
    pub(crate) fn is_at(&self, actor: ActorKey, area: &RecordId, offer: &str, until: Option<GameInstant>) -> bool {
        self.at.get(area).and_then(|h| h.get(&actor)).is_some_and(|(o, u)| o == offer && *u == until)
    }

    /// `actor` is at no offer.
    pub fn leave(&mut self, actor: ActorKey) {
        if let Some(area) = self.of.remove(&actor)
            && let Some(here) = self.at.get_mut(&area)
        {
            here.remove(&actor);
            if here.is_empty() {
                self.at.remove(&area);
            }
        }
    }

    /// How many others than `actor` are at `offer` of `area` at `now`.
    #[must_use]
    pub fn others(&self, actor: ActorKey, area: &RecordId, offer: &str, now: GameInstant) -> usize {
        let here = self.at.get(area);
        here.map_or(0, |h| h.iter().filter(|(a, (o, until))| **a != actor && o == offer && until.is_none_or(|u| now < u)).count())
    }
}

// ---------------------------------------------------------------------------------------------------------
// Choosing

/// What the world is, as choosing reads it.
#[derive(Clone, Copy, Debug)]
pub struct Here<'a> {
    pub kinds: &'a PlaceKinds,
    pub areas: &'a Areas,
    pub switches: &'a GroupSwitches,
    pub cal: &'a CalendarView,
}

/// Who wants what, where and when.
#[derive(Clone, Copy, Debug)]
pub struct Want<'a> {
    pub actor: ActorKey,
    pub place: &'a Location,
    pub radius_m: f32,
    pub occasion: &'a str,
    /// Only this kind of thing: an activity, or the first words of its dotted name (`None`: anything).
    pub what: Option<&'a str>,
    pub now: GameInstant,
    /// What is not picked for now.
    pub resting: &'a [Rest],
}

/// An activity not to be picked again in an area before `until` (it failed there, or had nothing to do).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rest {
    pub area: RecordId,
    pub activity: RecordId,
    pub until: GameInstant,
}

/// What only the host can answer about an actor at an area.
pub trait OfferWorld {
    /// A fact of a `when`; `PlaceKinds::facts` has the key's text.
    fn fact(&mut self, area: &Area, key: FactKey) -> FactValue;
    /// Whether the actor's body can play `activity` ([`No::NotPlayable`]) and the area has what it needs free
    /// ([`No::NotFillable`]), from tables and counts, never a spatial query.
    ///
    /// # Errors
    /// Why not.
    fn can(&mut self, area: &Area, activity: &RecordId) -> Result<(), No>;

    /// The longest the actor may be on its way until it is at `activity` in `area`, game milliseconds. Above 0, the host
    /// reports when it is in place ([`crate::DoSays::InPlace`]) and its stay is counted from then; 0: from the choice.
    fn way_ms(&mut self, _area: &RecordId, _activity: &RecordId) -> u64 {
        0
    }
}

/// Why an offer is shut to an actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// Not for this occasion.
    Occasion,
    /// Not the kind of thing wanted.
    What,
    /// It failed here a moment ago.
    Resting,
    /// Its group is off.
    Group,
    /// Outside its hours.
    Hours,
    /// As many as may are at it.
    Full,
    /// Its `when` does not hold.
    When,
    /// This body has no clips for it.
    NotPlayable,
    /// The area lacks a free thing or slot it needs.
    NotFillable,
}

/// An offer in range, and whether it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Surveyed<'a> {
    pub area: &'a Area,
    pub name: &'a str,
    pub offer: &'a Offer,
    pub open: Result<(), No>,
    /// When its hours end (`None`: never, or shut).
    pub closes: Option<GameInstant>,
}

/// The offer picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub area: RecordId,
    pub offer: String,
    pub activity: RecordId,
    /// When the actor leaves it at the latest, were it there now: its stay rolled, or its closing time (`None`: neither).
    pub until: Option<GameInstant>,
}

/// Every offer of the areas in range, in area and name order, and why it is shut; the dear questions last.
pub fn survey<'a>(here: Here<'a>, crowd: &Crowd, want: &Want<'a>, world: &mut dyn OfferWorld) -> Vec<Surveyed<'a>> {
    let mut out = Vec::new();
    for area in here.areas.in_range(want.place, want.radius_m) {
        for (name, offer) in here.kinds.offers(&area.kind).into_iter().flatten() {
            let hours = open_hours(&offer.hours, here.cal, want.now);
            let open = if !offer.occasions.iter().any(|o| o == want.occasion) {
                Err(No::Occasion)
            } else if want.what.is_some_and(|w| !is_kind(offer.activity.as_str(), w)) {
                Err(No::What)
            } else if want.resting.iter().any(|r| r.area == area.id && r.activity == offer.activity && want.now < r.until) {
                Err(No::Resting)
            } else if !here.kinds.group_on(offer, here.switches) {
                Err(No::Group)
            } else if hours.is_none() {
                Err(No::Hours)
            } else if offer.at_once.is_some_and(|n| crowd.others(want.actor, &area.id, name, want.now) >= n as usize) {
                Err(No::Full)
            } else if !offer.when.holds(&mut |key| world.fact(area, key)) {
                Err(No::When)
            } else {
                world.can(area, &offer.activity)
            };
            out.push(Surveyed { area, name, offer, open, closes: hours.flatten() });
        }
    }
    out
}

/// One open offer by weight, seeded by the actor and the minute; `None`: nothing fits (the window's fallback).
#[must_use]
pub fn choose(here: Here<'_>, crowd: &Crowd, want: &Want<'_>, world: &mut dyn OfferWorld) -> Option<Choice> {
    let mut open = survey(here, crowd, want, world);
    open.retain(|s| s.open.is_ok());
    // Each thing to do, and what it weighs in the area where it weighs most (an area may offer it under two names).
    let mut things: Vec<(&RecordId, f64)> = Vec::new();
    for s in &open {
        let here = open.iter().filter(|o| o.area.id == s.area.id && o.offer.activity == s.offer.activity);
        let weight: f64 = here.map(|o| f64::from(o.offer.weight)).sum();
        match things.iter_mut().find(|(a, _)| **a == s.offer.activity) {
            Some((_, most)) => *most = weight.max(*most),
            None => things.push((&s.offer.activity, weight)),
        }
    }
    let thing = weighted(&things, |t| t.1, roll(want, Draw::Offer))?.0;
    let same: Vec<&Surveyed<'_>> = open.iter().filter(|s| s.offer.activity == *thing).collect();
    let s = weighted(&same, |s| f64::from(s.offer.weight), roll(want, Draw::Area))?;
    let until = sooner(stay_until(s.offer, want.actor, want.now, want.now), s.closes);
    Some(Choice { area: s.area.id.clone(), offer: s.name.to_owned(), activity: s.offer.activity.clone(), until })
}

/// When `actor`, who chose `offer` at `since`, leaves it if it is in place at `from`: the stay is rolled from the choice, so
/// it is the same however often it is asked (after a load too).
fn stay_until(offer: &Offer, actor: ActorKey, since: GameInstant, from: GameInstant) -> Option<GameInstant> {
    let [a, b] = offer.stay_min?;
    let minutes = f64::from(a) + (f64::from(b) - f64::from(a)) * draw(actor, since, Draw::Stay);
    Some(GameInstant(from.0.saturating_add(to_ms(minutes))))
}

/// When `actor` leaves what it chose (`doing`) if it is in place at `from`, as the offer is at `now`: after its stay, or when the
/// offer closes (`None`: neither, or the offer is not there).
pub(crate) fn leaves(here: Here<'_>, actor: ActorKey, doing: &Doing, now: GameInstant, from: GameInstant) -> Option<GameInstant> {
    let offer = here.kinds.offers(&here.areas.get(&doing.area)?.kind)?.get(&doing.offer)?;
    sooner(stay_until(offer, actor, doing.since, from), open_hours(&offer.hours, here.cal, now).flatten())
}

/// The sooner of two ends, if there is one.
pub(crate) fn sooner(a: Option<GameInstant>, b: Option<GameInstant>) -> Option<GameInstant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The item `roll` (in `0..1`) lands on, each as wide as its weight.
fn weighted<T>(items: &[T], weight: impl Fn(&T) -> f64, roll: f64) -> Option<&T> {
    let mut left = roll * items.iter().map(&weight).sum::<f64>();
    let picked = items.iter().find(|i| {
        left -= weight(i);
        left < 0.0
    });
    picked.or(items.last())
}

/// Whether `id` is `kind` or one of its dotted children.
fn is_kind(id: &str, kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    id.strip_prefix(kind.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// `Some(closing time)` when `now` is within `hours` (`Some(None)`: no hours, always open); the latest closing time of
/// the ranges `now` is in.
#[expect(clippy::option_option, reason = "shut, always open, or open until")]
fn open_hours(hours: &[[DayMinute; 2]], cal: &CalendarView, now: GameInstant) -> Option<Option<GameInstant>> {
    if hours.is_empty() {
        return Some(None);
    }
    let day_ms = cal.day_ms();
    let (today, at) = (now.0 - now.0 % day_ms, now.0 % day_ms);
    let ms = |m: DayMinute| u64::from(m.0) * MS_PER_MINUTE;
    let closes = hours.iter().filter_map(|&[from, to]| match (ms(from), ms(to)) {
        (from, to) if from < to => (from <= at && at < to).then_some(today + to),
        (from, _) if from <= at => Some(today + day_ms + ms(to)),
        (_, to) => (at < to).then_some(today + to),
    });
    closes.max().map(|c| Some(GameInstant(c)))
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "minutes above 0, saturating")]
#[expect(clippy::cast_precision_loss, reason = "a small constant")]
fn to_ms(minutes: f64) -> u64 {
    (minutes * MS_PER_MINUTE as f64) as u64
}

/// The separate draws of one pick.
#[derive(Clone, Copy)]
enum Draw {
    Offer,
    Stay,
    Area,
}

fn roll(want: &Want<'_>, what: Draw) -> f64 {
    draw(want.actor, want.now, what)
}

/// In `0..1`, the same for the same actor, minute and draw.
#[expect(clippy::cast_precision_loss, reason = "53 bits are exact in f64")]
fn draw(actor: ActorKey, at: GameInstant, what: Draw) -> f64 {
    // tunables: const (maths: f64 mantissa width)
    const BITS: u32 = 53;
    let h = mix64(actor_hash(actor) ^ mix64(at.minutes() ^ mix64(what as u64)));
    (h >> (64 - BITS)) as f64 / (1u64 << BITS) as f64
}
