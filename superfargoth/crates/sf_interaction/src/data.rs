//! Interactions as data (interaction-data.md, IN48a): the `sf.interact.def` / `.bind` / `.verb` record
//! kinds, their named file form, validation into [`DataIssue`]s, and the overlay of a data layer onto
//! the def the code builds. Bevy-free; the shell (`sf_interaction_bevy`) rebuilds and caches.
//!
//! Names, never hashes: verbs, tags, families and clip families are strings in the files, turned into
//! [`TagId`] / [`ClipFamily`] by [`compile`] once per rebuild, which also validates them against the
//! adapter's [`Vocabulary`]. [`overlay`] is then infallible and cheap. A bad entry is skipped (as if
//! absent) with one issue; the rest of the layer applies.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::def::{
    CarryDef, ClipFamily, Control, DestructibleDef, DoorDef, Entrance, Frame, Grip, IkTargets, InteractableDef,
    LadderDef, LeverDef, Occupancy, SlotDef, SlotKind, TagFilter, TagId, VerbDef, WorkstationDef,
};
use crate::door::DOOR_OPEN;
use crate::fire::{BURNING, CHARRED};
use crate::light::{LIT, LightDef};
use crate::link::LinkData;
use crate::motion::{Motion, MotionData};
use crate::outcome::OutcomeData;

/// Record kind of a def layer ([`DefData`]).
pub const DEF_KIND: &str = "sf.interact.def";
/// Record kind of a binding ([`BindData`]).
pub const BIND_KIND: &str = "sf.interact.bind";
/// Record kind of a verb of the vocabulary ([`VerbData`]).
pub const VERB_KIND: &str = "sf.interact.verb";
/// Record kind of a kind's fallback clip family ([`ClipFallbackData`]).
pub const CLIP_FALLBACK_KIND: &str = "sf.interact.clip_fallback";
/// Record kind of how a pose family's clips play ([`ClipFamilyData`]).
pub const CLIP_FAMILY_KIND: &str = "sf.interact.clip_family";

/// Registers this module's kinds, the outcomes' ([`crate::outcome`]), the links' ([`crate::link`]), the activities' and the object-use kinds
/// ([`crate::object_use::register_kinds`]); the adapter calls this from its `ContentAdapter::register_kinds`.
///
/// # Errors
/// A kind name already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<DefData>(DEF_KIND)?;
    db.register_serde::<BindData>(BIND_KIND)?;
    db.register_serde::<VerbData>(VERB_KIND)?;
    db.register_serde::<ClipFallbackData>(CLIP_FALLBACK_KIND)?;
    db.register_serde::<ClipFamilyData>(CLIP_FAMILY_KIND)?;
    db.register_serde::<OutcomeData>(crate::outcome::OUTCOME_KIND)?;
    db.register_serde::<LinkData>(crate::link::LINK_KIND)?;
    crate::activity::register_kinds(db)?;
    crate::mannerism::register_kinds(db)?;
    crate::held_page::register_kinds(db)?;
    crate::object_use::register_kinds(db)
}

/// A tag filter by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterData {
    pub all: Vec<String>,
    pub any: Vec<String>,
    pub none: Vec<String>,
}

/// One slotless verb of a layer: absent fields keep the code verb's (or the vocabulary's priority).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VerbEntry {
    pub priority: Option<i16>,
    pub requires: Option<FilterData>,
}

/// A slot kind by name (mirrors [`SlotKind`]; plain-data kinds reuse their def type).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SlotKindData {
    Pose { family: String },
    Door(DoorDef),
    /// Positions only: lever links name placements, which a base def can't.
    Lever { positions: u8 },
    Ladder(LadderDef),
    Workstation {
        #[serde(default)]
        jobs: FilterData,
        #[serde(default)]
        player_verb: Option<String>,
    },
    Light(LightDef),
    Surface { family: String },
}

/// One slot of a layer, whole: an entry on a code key replaces that slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlotData {
    pub kind: SlotKindData,
    pub verb: String,
    #[serde(default)]
    pub local: Frame,
    #[serde(default)]
    pub band: f32,
    #[serde(default)]
    pub priority: i16,
    #[serde(default)]
    pub requires: FilterData,
    #[serde(default)]
    pub entrances: Vec<Entrance>,
    /// Clip family name (`"seat.stool"`); empty = none.
    #[serde(default)]
    pub clips: String,
    #[serde(default)]
    pub ik: IkTargets,
    #[serde(default)]
    pub reach: f32,
    #[serde(default)]
    pub occupancy: Occupancy,
    #[serde(default)]
    pub control: Option<Control>,
    #[serde(default)]
    pub users: FilterData,
    #[serde(default)]
    pub group: Option<u8>,
    #[serde(default)]
    pub queue: Option<u8>,
}

/// How a layer carries its object, by name (mirrors [`CarryDef`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarryData {
    #[serde(default)]
    pub grips: Vec<Grip>,
    pub class: RecordId,
    #[serde(default)]
    pub relocatable: bool,
    #[serde(default)]
    pub pairs_with: FilterData,
}

/// `sf.interact.def`: one def layer, record id = its key (a base record id, or a name bindings use).
///
/// The maps are plain defaults (absent = empty = nothing overlaid), never `Option<Map>`, so a mod's
/// `set: {"verbs.read": ..}` finds a map on any layer. A map value `None` removes that entry from the
/// code default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DefData {
    /// `true`: ignore the code default, this layer is the whole def.
    pub replace: bool,
    pub material: Option<String>,
    pub verbs: BTreeMap<String, Option<VerbEntry>>,
    pub slots: BTreeMap<String, Option<SlotData>>,
    pub adverts: BTreeMap<String, Option<f32>>,
    /// `Some` replaces the code default's; absent keeps it.
    pub carry: Option<CarryData>,
    /// `Some` replaces the code default's; absent keeps it.
    pub destructible: Option<DestructibleDef>,
    /// The object's `sf.interact.prop_class` (object use, OU3): what its uses and grips are. Not part of the
    /// def: a layer with only this keeps the code default.
    pub prop_class: Option<String>,
    /// How the object moves with its states ([`crate::motion`]). Not part of the def, as `prop_class`.
    pub motions: BTreeMap<String, Option<MotionData>>,
}

/// What a binding matches: exactly one key (an `sf.interact.outcome` may have none).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchData {
    pub record: Option<String>,
    /// Exact VFS model path (compared lowercase).
    pub model: Option<String>,
    /// Record-id prefix (the longest matching prefix wins).
    pub prefix: Option<String>,
    /// The adapter's class tag name.
    pub class: Option<String>,
}

/// `sf.interact.bind`: which objects a def layer applies to; record id = the binding's own name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindData {
    #[serde(rename = "match")]
    pub matcher: MatchData,
    /// The `sf.interact.def` record id.
    pub def: RecordId,
    /// `true`: the layer is added over whatever the object already has (its code default and the one layer the most
    /// specific binding picks), on every object matched, instead of competing to be that one layer.
    #[serde(default)]
    pub adds: bool,
}

/// `sf.interact.verb`: a verb of the vocabulary; record id = the verb's name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerbData {
    /// The prompt word (English; the HUD localises it by key).
    pub label: String,
    #[serde(default)]
    pub priority: i16,
    /// An existing verb whose default action this one runs; `None`: scripts only.
    #[serde(default)]
    pub runs: Option<String>,
}

/// `sf.interact.clip_fallback`: the clip family that plays for a family of its kind with no clips of its own (a
/// `seat.throne` without clips sits as `seat.chair`); record id = the kind, the first segment of its families
/// ([`clip_kind`]: `seat`). Never another kind's: a bed is not lain on with a chair's clips. A mod replaces a kind's
/// fallback with a record of the same id; an empty `family` leaves the kind without one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipFallbackData {
    pub family: String,
}

/// Which of a clip's two joins settle (take the time the distance between the poses needs, animation.md "Joins") instead of
/// the host's fixed blend, which is then the shortest. Nobody should wait for the clip there, and a clip that steps from its
/// first frames is entered on time: until a join is over no foot is planted. Never while the character walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipSettle {
    pub enter: bool,
    pub leave: bool,
}

impl Default for ClipSettle {
    fn default() -> Self {
        Self { enter: true, leave: true }
    }
}

/// Which joins of a pose's chain settle ([`ClipSettle`]): into its enter clip, into its loop, into its exit clip, and back to
/// standing. A pose taken or left without a clip is always on time: the body is moved there over the blend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools, reason = "one per join of the chain")]
pub struct PoseSettle {
    pub enter: bool,
    pub hold: bool,
    pub exit: bool,
    pub leave: bool,
}

impl Default for PoseSettle {
    fn default() -> Self {
        // The enter and exit clips step, and the body is moved along their clock.
        // tunables: const (a record field's default: `sf.interact.clip_family` sets it per family)
        Self { enter: false, hold: true, exit: false, leave: true }
    }
}

/// `sf.interact.clip_family`: how the clips of a pose family play; record id = the family (`seat.chair`), or its kind
/// ([`clip_kind`]: `seat`) for every family of that kind without a record of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFamilyData {
    pub settle: PoseSettle,
    /// The family as a base of activity model 2 ([`crate::life`]): where the body is, what it holds, its parts.
    pub base: Option<crate::life::BaseData>,
    /// Shapes an adapter's furniture measuring tells apart (its own words: a single seat with a backrest, a bench, a
    /// bed's lying place) -> the clip family a slot of that shape plays ([`measured_families`]). The adapter names the
    /// shapes; which family each gets, and whether it gets one at all, is this data.
    pub measured: BTreeMap<String, String>,
}

/// Every measured shape's clip family ([`ClipFamilyData::measured`]) over `db`'s records (a later record id wins a
/// shape two records name).
#[must_use]
pub fn measured_families(db: &RecordDb) -> BTreeMap<String, String> {
    db.iter::<ClipFamilyData>().flat_map(|(_, d)| d.measured.iter().map(|(k, v)| (k.clone(), v.clone()))).collect()
}

/// The [`ClipFamilyData`] records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseFamilies(BTreeMap<RecordId, ClipFamilyData>);

impl PoseFamilies {
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        Self(db.iter::<ClipFamilyData>().map(|(id, d)| (id.clone(), d.clone())).collect())
    }

    /// `family`'s own record, else its kind's, else the defaults.
    #[must_use]
    pub fn get(&self, family: &str) -> ClipFamilyData {
        [family, clip_kind(family)].iter().find_map(|id| self.0.get(&RecordId::new(id))).cloned().unwrap_or_default()
    }
}

/// A clip family's kind: its first segment (`seat.chair` -> `seat`). A data slot's clip family must be of a known
/// pose or surface family's kind ([`Vocabulary::families`]); a pose slot naming none plays its pose family's
/// fallback ([`slot_clip_family`]).
#[must_use]
pub fn clip_kind(family: &str) -> &str {
    family.split('.').next().unwrap_or(family)
}

/// The clip family a data slot plays: its own, or for a pose slot naming none its pose family (`seat`), whose
/// own clips no host bakes, so the kind's fallback plays ([`ClipFallbackData`]).
#[must_use]
pub fn slot_clip_family(s: &SlotData) -> &str {
    match &s.kind {
        SlotKindData::Pose { family } if s.clips.is_empty() => family,
        _ => &s.clips,
    }
}

/// Whether `vocab` accepts `family` on a data slot: one the adapter's code defs name, or a new one of a known kind
/// (a mod's `seat.throne`).
fn clip_family_known(vocab: &Vocabulary, family: &str) -> bool {
    vocab.clip_families.contains(family) || vocab.families.contains(clip_kind(family))
}

/// The clip families a host loads and plays (interaction.md "Using a slot" 6): the ones the adapter's code defs
/// name ([`Vocabulary::clip_families`]), every one an `sf.interact.def` record names, and each kind's fallback
/// ([`ClipFallbackData`]). Built once per load from the record db: a mod's furniture with its own family and clips
/// needs no code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipFamilies {
    named: BTreeSet<String>,
    /// Kind -> its fallback family.
    fallbacks: BTreeMap<String, String>,
}

impl ClipFamilies {
    /// From `db`'s def and fallback records over `vocab` (the adapter's code vocabulary). A fallback not of its
    /// record's kind is skipped with one issue.
    #[must_use]
    pub fn from_db(db: &RecordDb, vocab: &Vocabulary) -> (Self, Vec<DataIssue>) {
        let mut vocab = vocab.clone();
        vocab.add_records(db);
        let mut named = vocab.clip_families.clone();
        for (_, data) in db.iter::<DefData>() {
            let families = data.slots.values().flatten().map(slot_clip_family);
            named.extend(families.filter(|f| !f.is_empty() && clip_family_known(&vocab, f)).map(str::to_owned));
        }
        let mut fallbacks = BTreeMap::new();
        let mut issues = Vec::new();
        for (id, data) in db.iter::<ClipFallbackData>() {
            if data.family.is_empty() {
                continue;
            }
            if clip_kind(&data.family) != id.as_str() {
                issues.push(DataIssue {
                    kind: Problem::BadValue,
                    record_kind: CLIP_FALLBACK_KIND,
                    record: id.clone(),
                    source: last_source::<ClipFallbackData>(db, id),
                    field: "family".to_owned(),
                    message: format!("fallback {:?} is not of kind {:?}", data.family, id.as_str()),
                });
                continue;
            }
            named.insert(data.family.clone());
            fallbacks.insert(id.as_str().to_owned(), data.family.clone());
        }
        (Self { named, fallbacks }, issues)
    }

    /// Whether a loaded def names `family` (or it is a kind's fallback).
    #[must_use]
    pub fn names(&self, family: &str) -> bool {
        self.named.contains(family)
    }

    /// Every family, sorted.
    pub fn named(&self) -> impl Iterator<Item = &str> {
        self.named.iter().map(String::as_str)
    }

    /// Each kind's fallback family, by kind.
    pub fn fallbacks(&self) -> impl Iterator<Item = &str> {
        self.fallbacks.values().map(String::as_str)
    }
}

/// What a hook knows about a placement when it asks for its def.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectFacts {
    pub record: RecordId,
    /// VFS model path.
    pub model: Option<String>,
    /// The adapter's opaque class tag (the framework never names a record class).
    pub class: TagId,
}

/// The names the validator accepts, registered by the adapter (code verbs, tags, families) plus the
/// `sf.interact.verb` records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    verbs: BTreeMap<String, VerbData>,
    names: HashMap<TagId, String>,
    /// State and user tags (filters).
    pub tags: BTreeSet<String>,
    /// Tags one of the host's systems keeps itself (a lock's): data may test them, never set them ([`Self::owns`]).
    pub owned: BTreeSet<TagId>,
    /// Material tags.
    pub materials: BTreeSet<String>,
    /// Pose and surface families.
    pub families: BTreeSet<String>,
    /// Clip families (`seat.chair`).
    pub clip_families: BTreeSet<String>,
}

impl Vocabulary {
    /// Adds or replaces a verb.
    pub fn add_verb(&mut self, name: &str, data: VerbData) {
        self.names.insert(TagId::of(name), name.to_owned());
        self.verbs.insert(name.to_owned(), data);
    }

    /// Adds every `sf.interact.verb` record of `db` (a record relabels a verb added before), and the families of its
    /// `sf.interact.clip_family` records: each record's kind is a pose family, a record of a family (`seat.chair`) and
    /// every family its `measured` shapes give are clip families. A new kind of base is one record, no code. The states
    /// its `sf.interact.outcome` records add are state tags: adding one is what declares it.
    pub fn add_records(&mut self, db: &RecordDb) {
        for (id, data) in db.iter::<VerbData>() {
            self.add_verb(id.as_str(), data.clone());
        }
        for (id, data) in db.iter::<ClipFamilyData>() {
            if data.base.as_ref().is_some_and(|b| b.at != crate::life::BaseAt::Slot) {
                // A base on the body's own feet is no slot's family.
                continue;
            }
            self.families.insert(clip_kind(id.as_str()).to_owned());
            if id.as_str().contains('.') {
                self.clip_families.insert(id.as_str().to_owned());
            }
            self.clip_families.extend(data.measured.values().cloned());
        }
        for (_, data) in db.iter::<OutcomeData>() {
            self.tags.extend(data.adds.keys().filter(|t| !t.is_empty()).cloned());
        }
    }

    /// Whether a system keeps `tag` itself: a light its [`LIT`], a door its [`DOOR_OPEN`], a fire its [`BURNING`] and
    /// [`CHARRED`] (a tag set without its event has no flame and no burnt stage), or one of [`Self::owned`]. `wet` is
    /// free: the fire reads it from the table whoever set it.
    #[must_use]
    pub fn owns(&self, tag: TagId) -> bool {
        [LIT, DOOR_OPEN, BURNING, CHARRED].contains(&tag) || self.owned.contains(&tag)
    }

    #[must_use]
    pub fn verb(&self, name: &str) -> Option<&VerbData> {
        self.verbs.get(name)
    }

    /// A verb's name from its tag.
    #[must_use]
    pub fn verb_name(&self, verb: TagId) -> Option<&str> {
        self.names.get(&verb).map(String::as_str)
    }

    /// A verb's prompt label from its tag.
    #[must_use]
    pub fn label(&self, verb: TagId) -> Option<&str> {
        self.verb_name(verb).and_then(|n| self.verbs.get(n)).map(|v| v.label.as_str())
    }
}

/// What is wrong with an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    UnknownVerb,
    UnknownTag,
    UnknownMaterial,
    UnknownFamily,
    UnknownClipFamily,
    /// A verb, slot or need key with a `.` (`sf_records` field paths split on it).
    DottedKey,
    /// A binding names a def layer nobody defined.
    MissingDef,
    /// A binding's `match` has no key, or more than one.
    MatchKeys,
    /// Object use: a grip, pivot, keep rule or hinge names a keypoint its class lacks.
    UnknownKeypoint,
    /// Object use: a grip names a hand pose nobody defined.
    UnknownPose,
    /// Object use: a use's id names a prop class nobody defined.
    UnknownClass,
    /// Object use: `then` names a use nobody defined.
    UnknownUse,
    /// An outcome the player could not notice (no word, sound, gesture, effect, state or screen).
    Unnoticed,
    /// A value out of range or malformed (an axis, a bounds expression, grips that don't match `hands`).
    BadValue,
}

/// One skipped entry: logged once as a warning, collected for the mod report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataIssue {
    pub kind: Problem,
    /// The record kind (`sf.interact.def`).
    pub record_kind: &'static str,
    pub record: RecordId,
    /// The mod that last wrote the record (filled when the record db is known).
    pub source: Option<String>,
    /// The skipped field path (`verbs.raed`).
    pub field: String,
    pub message: String,
}

/// A validated layer: names turned into tags, bad entries dropped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    pub replace: bool,
    pub material: Option<TagId>,
    /// (verb, entry or removal), in key order.
    pub verbs: Vec<(TagId, Option<CompiledVerb>)>,
    /// (slot key, slot or removal), in key order.
    pub slots: Vec<(String, Option<SlotDef>)>,
    pub adverts: Vec<(TagId, Option<f32>)>,
    pub carry: Option<CarryDef>,
    pub destructible: Option<DestructibleDef>,
    /// The object's prop class record (object use; resolved by the shell, not overlaid on the def).
    pub prop_class: Option<RecordId>,
    /// (name, motion or removal), in name order; resolved by the shell as `prop_class`.
    pub motions: Vec<(String, Option<Motion>)>,
}

/// A validated slotless verb entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledVerb {
    pub priority: Option<i16>,
    pub requires: Option<TagFilter>,
    /// The vocabulary's priority, for a verb the code default lacks.
    pub fallback_priority: i16,
}

/// A def from data and its slot keys, in slot order.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedDef {
    pub def: InteractableDef,
    pub slot_keys: Vec<String>,
}

/// Checks one record's names against the vocabulary, one issue per bad entry.
pub(crate) struct Checker<'a> {
    pub vocab: &'a Vocabulary,
    pub record_kind: &'static str,
    pub record: &'a RecordId,
    pub issues: Vec<DataIssue>,
}

impl Checker<'_> {
    pub fn issue(&mut self, kind: Problem, field: &str, message: String) {
        self.issues.push(DataIssue {
            kind,
            record_kind: self.record_kind,
            record: self.record.clone(),
            source: None,
            field: field.to_owned(),
            message,
        });
    }

    pub fn key(&mut self, field: &str, key: &str) -> bool {
        if key.contains('.') {
            self.issue(Problem::DottedKey, field, format!("key {key:?} has a '.': field paths could never reach it"));
            return false;
        }
        true
    }

    pub fn verb(&mut self, field: &str, name: &str) -> bool {
        if self.vocab.verbs.contains_key(name) {
            return true;
        }
        self.issue(Problem::UnknownVerb, field, format!("unknown verb {name:?} (define it as an {VERB_KIND} record)"));
        false
    }

    pub fn filter(&mut self, field: &str, f: &FilterData) -> Option<TagFilter> {
        let bad = f.all.iter().chain(&f.any).chain(&f.none).find(|t| !self.vocab.tags.contains(*t)).cloned();
        if let Some(bad) = bad {
            self.issue(Problem::UnknownTag, field, format!("unknown tag {bad:?}"));
            return None;
        }
        let tags = |v: &[String]| v.iter().map(|t| TagId::of(t)).collect();
        Some(TagFilter { all: tags(&f.all), any: tags(&f.any), none: tags(&f.none) })
    }

    fn family(&mut self, field: &str, name: &str) -> Option<TagId> {
        if self.vocab.families.contains(name) {
            return Some(TagId::of(name));
        }
        self.issue(Problem::UnknownFamily, field, format!("unknown family {name:?}"));
        None
    }

    fn slot_kind(&mut self, field: &str, kind: &SlotKindData) -> Option<SlotKind> {
        Some(match kind {
            SlotKindData::Pose { family } => SlotKind::Pose { family: self.family(field, family)? },
            SlotKindData::Surface { family } => SlotKind::Surface { family: self.family(field, family)? },
            SlotKindData::Door(d) => SlotKind::Door(d.clone()),
            SlotKindData::Lever { positions } => {
                SlotKind::Lever(LeverDef { positions: *positions, links: smallvec::SmallVec::new() })
            }
            SlotKindData::Ladder(l) => SlotKind::Ladder(l.clone()),
            SlotKindData::Light(l) => SlotKind::Light(*l),
            SlotKindData::Workstation { jobs, player_verb } => {
                let jobs = self.filter(field, jobs)?;
                if let Some(v) = player_verb
                    && !self.verb(field, v)
                {
                    return None;
                }
                SlotKind::Workstation(WorkstationDef { jobs, player_verb: player_verb.as_deref().map(TagId::of) })
            }
        })
    }

    fn slot(&mut self, field: &str, s: &SlotData) -> Option<SlotDef> {
        let kind = self.slot_kind(field, &s.kind)?;
        if !self.verb(field, &s.verb) {
            return None;
        }
        let requires = self.filter(field, &s.requires)?;
        let users = self.filter(field, &s.users)?;
        let clips = slot_clip_family(s);
        if !clips.is_empty() && !clip_family_known(self.vocab, clips) {
            self.issue(Problem::UnknownClipFamily, field, format!("unknown clip family {clips:?} (its kind is no family)"));
            return None;
        }
        Some(SlotDef {
            kind,
            local: s.local,
            band: s.band,
            verb: VerbDef { verb: TagId::of(&s.verb), priority: s.priority, requires },
            entrances: s.entrances.iter().copied().collect(),
            clips: ClipFamily(clips.to_owned()),
            ik: s.ik.clone(),
            reach: s.reach,
            occupancy: s.occupancy,
            control: s.control,
            users,
            group: s.group,
            queue: s.queue,
        })
    }
}

/// Validates `data` (the layer `record`) against `vocab`: every bad entry is dropped with one issue.
#[must_use]
pub fn compile(record: &RecordId, data: &DefData, vocab: &Vocabulary) -> (Layer, Vec<DataIssue>) {
    let mut c = Checker { vocab, record_kind: DEF_KIND, record, issues: Vec::new() };
    let material = data.material.as_deref().and_then(|m| {
        if vocab.materials.contains(m) {
            return Some(TagId::of(m));
        }
        c.issue(Problem::UnknownMaterial, "material", format!("unknown material {m:?}"));
        None
    });
    let mut verbs = Vec::new();
    for (name, entry) in &data.verbs {
        let field = format!("verbs.{name}");
        if !c.key(&field, name) || !c.verb(&field, name) {
            continue;
        }
        let compiled = match entry {
            None => None,
            Some(e) => {
                let requires = match &e.requires {
                    Some(f) => match c.filter(&field, f) {
                        Some(f) => Some(f),
                        None => continue,
                    },
                    None => None,
                };
                let fallback_priority = vocab.verbs.get(name).map_or(0, |v| v.priority);
                Some(CompiledVerb { priority: e.priority, requires, fallback_priority })
            }
        };
        verbs.push((TagId::of(name), compiled));
    }
    let mut slots = Vec::new();
    for (key, slot) in &data.slots {
        let field = format!("slots.{key}");
        if !c.key(&field, key) {
            continue;
        }
        match slot {
            None => slots.push((key.clone(), None)),
            Some(s) => {
                if let Some(def) = c.slot(&field, s) {
                    slots.push((key.clone(), Some(def)));
                }
            }
        }
    }
    let mut adverts = Vec::new();
    for (need, value) in &data.adverts {
        if c.key(&format!("adverts.{need}"), need) {
            adverts.push((TagId::of(need), *value));
        }
    }
    let carry = data.carry.as_ref().and_then(|cd| {
        let pairs_with = c.filter("carry", &cd.pairs_with)?;
        let grips = cd.grips.iter().copied().collect();
        Some(CarryDef { grips, class: cd.class.clone(), relocatable: cd.relocatable, pairs_with })
    });
    let mut motions = Vec::new();
    for (name, motion) in &data.motions {
        let field = format!("motions.{name}");
        if !c.key(&field, name) {
            continue;
        }
        match motion {
            None => motions.push((name.clone(), None)),
            Some(m) => motions.extend(crate::motion::compile(&mut c, &field, m).map(|m| (name.clone(), Some(m)))),
        }
    }
    let layer = Layer {
        replace: data.replace,
        material,
        verbs,
        slots,
        adverts,
        carry,
        destructible: data.destructible.clone(),
        prop_class: data.prop_class.as_deref().map(RecordId::new),
        motions,
    };
    (layer, c.issues)
}

/// The keys of `def`'s slots: `<verb>_<n>`, `n` = the slot's ordinal among the def's slots with that
/// verb (a verb the vocabulary lacks is written as its hash, `#<hex>`).
#[must_use]
pub fn slot_keys(def: &InteractableDef, vocab: &Vocabulary) -> Vec<String> {
    let mut seen: HashMap<TagId, u32> = HashMap::new();
    def.slots
        .iter()
        .map(|s| {
            let n = seen.entry(s.verb.verb).or_default();
            let name = vocab.verb_name(s.verb.verb).map_or_else(|| format!("#{:08x}", s.verb.verb.0), str::to_owned);
            let key = format!("{name}_{n}");
            *n += 1;
            key
        })
        .collect()
}

/// `layer` over `code` (the def the code builds for `record`, if any): `None` when no use is left
/// (no slot, no verb, nothing to carry or break). `replace` or no code default = the layer alone.
/// Order: code order, then new keys in key order.
#[must_use]
pub fn overlay(code: Option<&InteractableDef>, layer: &Layer, record: &RecordId, vocab: &Vocabulary) -> Option<ResolvedDef> {
    overlay_keyed(code.map(|d| (d, slot_keys(d, vocab))), layer, record)
}

/// [`overlay`] over a def whose slot keys are known (the def an earlier layer gave).
#[must_use]
pub fn overlay_keyed(base: Option<(&InteractableDef, Vec<String>)>, layer: &Layer, record: &RecordId) -> Option<ResolvedDef> {
    let (base, mut keys) = base.filter(|_| !layer.replace).map_or((None, Vec::new()), |(d, k)| (Some(d), k));
    let mut def = base.cloned().unwrap_or_else(|| InteractableDef {
        id: record.clone(),
        slots: Vec::new(),
        verbs: smallvec::SmallVec::new(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    });
    def.id = record.clone();

    // Slots: replace or remove by key in place, then append new keys.
    let mut slots: Vec<Option<SlotDef>> = def.slots.drain(..).map(Some).collect();
    for (key, entry) in &layer.slots {
        match keys.iter().position(|k| k == key) {
            Some(i) => slots[i].clone_from(entry),
            None => {
                if let Some(s) = entry {
                    keys.push(key.clone());
                    slots.push(Some(s.clone()));
                }
            }
        }
    }
    let (slot_keys, slots): (Vec<String>, Vec<SlotDef>) =
        keys.into_iter().zip(slots).filter_map(|(k, s)| s.map(|s| (k, s))).unzip();
    def.slots = slots;

    // Slotless verbs: same by verb.
    let mut verbs: Vec<Option<VerbDef>> = def.verbs.drain(..).map(Some).collect();
    for (verb, entry) in &layer.verbs {
        let at = verbs.iter().position(|v| v.as_ref().is_some_and(|v| v.verb == *verb));
        let merged = entry.as_ref().map(|e| {
            let old = at.and_then(|i| verbs[i].as_ref());
            VerbDef {
                verb: *verb,
                priority: e.priority.or(old.map(|o| o.priority)).unwrap_or(e.fallback_priority),
                requires: e.requires.clone().or_else(|| old.map(|o| o.requires.clone())).unwrap_or_default(),
            }
        });
        match at {
            Some(i) => verbs[i] = merged,
            None => verbs.extend(merged.map(Some)),
        }
    }
    def.verbs = verbs.into_iter().flatten().collect();

    for (need, value) in &layer.adverts {
        let at = def.adverts.iter().position(|(n, _)| n == need);
        match (at, value) {
            (Some(i), Some(v)) => def.adverts[i].1 = *v,
            (Some(i), None) => {
                def.adverts.remove(i);
            }
            (None, Some(v)) => def.adverts.push((*need, *v)),
            (None, None) => {}
        }
    }
    if layer.material.is_some() {
        def.material = layer.material;
    }
    if layer.carry.is_some() {
        def.carry.clone_from(&layer.carry);
    }
    if layer.destructible.is_some() {
        def.destructible.clone_from(&layer.destructible);
    }
    let empty = def.slots.is_empty() && def.verbs.is_empty() && def.carry.is_none() && def.destructible.is_none();
    (!empty).then_some(ResolvedDef { def, slot_keys })
}

/// One matching record, ranked within its key: later load order, then the greater record id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Bound {
    order: u32,
    id: RecordId,
    /// What a match gives: a binding's def layer, an outcome's own id.
    pub to: RecordId,
}

impl Bound {
    /// Record `id` of type `T` in `db`, giving `to`.
    pub fn of<T: Send + Sync + 'static>(db: &RecordDb, id: &RecordId, to: RecordId) -> Self {
        Self { order: db.entry::<T>(id).map_or(0, |e| e.last_touched_by().0), id: id.clone(), to }
    }
}

/// Records by the objects they match, the best one per key: what `sf.interact.bind` and `sf.interact.outcome` share.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MatchIndex {
    by_record: HashMap<RecordId, Bound>,
    by_model: HashMap<String, Bound>,
    /// Longest prefix first.
    prefixes: Vec<(String, Bound)>,
    by_class: HashMap<TagId, Bound>,
}

impl MatchIndex {
    pub fn insert(&mut self, matcher: Matcher, b: Bound) {
        match matcher {
            Matcher::Record(r) => keep_best(&mut self.by_record, r, b),
            Matcher::Model(p) => keep_best(&mut self.by_model, p, b),
            Matcher::Prefix(p) => match self.prefixes.iter_mut().find(|(old, _)| *old == p) {
                Some((_, old)) if *old >= b => {}
                Some((_, old)) => *old = b,
                None => {
                    self.prefixes.push((p, b));
                    self.prefixes.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
                }
            },
            Matcher::Class(c) => keep_best(&mut self.by_class, c, b),
        }
    }

    /// What the record naming exactly `facts`' own record gives.
    pub fn exact(&self, facts: &ObjectFacts) -> Option<&RecordId> {
        self.by_record.get(&facts.record).map(|b| &b.to)
    }

    /// What the most specific record matching a group `facts` is in gives: model > longest prefix > class.
    pub fn group(&self, facts: &ObjectFacts) -> Option<&RecordId> {
        let by_model = facts.model.as_ref().and_then(|m| self.by_model.get(&m.to_ascii_lowercase()));
        let by_prefix = || self.prefixes.iter().find(|(p, _)| facts.record.as_str().starts_with(p.as_str())).map(|(_, b)| b);
        by_model.or_else(by_prefix).or_else(|| self.by_class.get(&facts.class)).map(|b| &b.to)
    }
}

/// Every binding, indexed by its key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings {
    index: MatchIndex,
    /// The bindings that add their layer ([`BindData::adds`]), in the order they apply.
    adds: Vec<(Matcher, Bound)>,
}

/// A match's one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Matcher {
    Record(RecordId),
    Model(String),
    Prefix(String),
    Class(TagId),
}

impl Matcher {
    /// `None` for no key, or more than one.
    pub fn of(m: &MatchData) -> Option<Self> {
        Some(match (&m.record, &m.model, &m.prefix, &m.class) {
            (Some(r), None, None, None) => Self::Record(RecordId::new(r)),
            (None, Some(p), None, None) => Self::Model(p.to_ascii_lowercase()),
            (None, None, Some(p), None) => Self::Prefix(p.to_ascii_lowercase()),
            (None, None, None, Some(c)) => Self::Class(TagId::of(c)),
            _ => return None,
        })
    }

    fn matches(&self, facts: &ObjectFacts) -> bool {
        match self {
            Self::Record(r) => *r == facts.record,
            Self::Model(p) => facts.model.as_ref().is_some_and(|m| m.eq_ignore_ascii_case(p)),
            Self::Prefix(p) => facts.record.as_str().starts_with(p.as_str()),
            Self::Class(c) => *c == facts.class,
        }
    }
}

fn keep_best<K: std::hash::Hash + Eq>(map: &mut HashMap<K, Bound>, key: K, b: Bound) {
    match map.get(&key) {
        Some(old) if *old >= b => {}
        _ => {
            map.insert(key, b);
        }
    }
}

/// The name of the mod that last wrote record `id` of type `T`.
#[must_use]
pub fn last_source<T: Send + Sync + 'static>(db: &RecordDb, id: &RecordId) -> Option<String> {
    db.entry::<T>(id).map(|e| db.source(e.last_touched_by()).name.clone())
}

impl Bindings {
    /// Every `sf.interact.bind` record of `db`; a binding naming a missing def or with a `match` of
    /// no key or several keys is skipped with one issue.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<DataIssue>) {
        let mut out = Self::default();
        let mut issues = Vec::new();
        for (id, bind) in db.iter::<BindData>() {
            let mut issue = |kind, field: &str, message: String| {
                issues.push(DataIssue {
                    kind,
                    record_kind: BIND_KIND,
                    record: id.clone(),
                    source: last_source::<BindData>(db, id),
                    field: field.to_owned(),
                    message,
                });
            };
            if db.get::<DefData>(&bind.def).is_none() {
                issue(Problem::MissingDef, "def", format!("no {DEF_KIND} record {:?}", bind.def.as_str()));
                continue;
            }
            let b = Bound::of::<BindData>(db, id, bind.def.clone());
            let Some(matcher) = Matcher::of(&bind.matcher) else {
                issue(Problem::MatchKeys, "match", "a match needs exactly one of record, model, prefix, class".into());
                continue;
            };
            if bind.adds {
                out.adds.push((matcher, b));
                continue;
            }
            out.index.insert(matcher, b);
        }
        out.adds.sort_by(|a, b| a.1.cmp(&b.1));
        (out, issues)
    }

    /// The def layers added to `facts` ([`BindData::adds`]), in the order they apply: load order, then binding id.
    pub fn added<'a>(&'a self, facts: &'a ObjectFacts) -> impl DoubleEndedIterator<Item = &'a RecordId> {
        self.adds.iter().filter(|(m, _)| m.matches(facts)).map(|(_, b)| &b.to)
    }

    /// The def layer the most specific binding gives `facts`: record > model > longest prefix > class.
    #[must_use]
    pub fn resolve(&self, facts: &ObjectFacts) -> Option<&RecordId> {
        self.index.exact(facts).or_else(|| self.index.group(facts))
    }
}
