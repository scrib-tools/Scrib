//! `MA8a`: vanilla NPCs' day patterns as records (`docs/specs/ai-adapter.md` "Schedules for vanilla NPCs").
//!
//! - The patterns are framework `sf.ai.schedule` records ([`sf_ai::ScheduleDef`]) in the builtin mod
//!   (`bevyrrowind/base/records/schedules.ron`); their places are the anchors [`ANCHOR_POST`] and [`ANCHOR_BED`],
//!   resolved per NPC by the adapter (`MA8b`).
//! - Who gets which pattern is a Morrowind record kind, [`SCHEDULE_RULE_KIND`] ([`ScheduleRule`]): the first
//!   rule by [`ScheduleRule::order`] (ties by id) whose [`Who`] matches the NPC and whose anchors resolve.
//!   [`ordered_rules`] lists them in that order. Any mod may add, patch or delete rules and patterns.
//! - `MA8b`: [`ScheduleIndex::build`] resolves every placed NPC once at load, [`MorrowindSchedules`] answers the
//!   framework's [`ScheduleRules`] from it. Anchors: [`ANCHOR_POST`] = the placement (a `Stay` or a `Do` there takes the
//!   record wander distance, capped by the window's radius, so a day wanders as vanilla); [`ANCHOR_BED`] = the
//!   lowest placement of a bed (`mw_interaction::classify` gives [`Kind::Bed`]) whose owner is the NPC, in the
//!   NPC's own cell or an interior of its town ([`town_of`]). Vetoed first ([`QuestSafety::veto`], `MA8c`):
//!   [`quest_veto`] (essential, scripted, guard, travel), then NPCs scripts address by position and NPCs with
//!   own-cell dialogue; [`ScheduleIndex::report`] counts it all per pattern. An NPC with no rule whose anchors resolve keeps its vanilla packages (no owned bed: nobody
//!   is sent to sleep on a floor).
//! - `MA8f` (Modern, owner 2026-12-01): a rule's [`ScheduleRule::night_lock`] makes the interior an NPC it gives
//!   hours to a shop that locks while none of its keepers is at its post: [`ScheduleIndex::keepers`] (the post
//!   windows and the level), minus [`ScheduleIndex::always_open`] (an interior where someone serves without such
//!   hours: a publican, a vetoed merchant). The doors and the hours: [`crate::night_locks`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mw_interaction::{Kind, classify};
use mw_world::convert::world_pos;
use mw_world::ids::{placement_id, worldspace_of};
use serde::{Deserialize, Serialize};
use sf_ai::{ActorKey, PlaceRef, ResolvedSchedule, ScheduleDef, ScheduleRules, WindowAct};
use sf_calendar::CalendarView;
use sf_records::{RecordDb, RecordError, RecordId, SourceId};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};
use sf_world::{Location, PlacementId, WorldspaceId};
use tes3::esp::{Activator, Cell, Container, DialogueInfo, Npc, Script, Static};

use crate::ambient::{NoShelter, quest_veto};
use crate::wander::Wander;

/// `sf_records` kind of [`ScheduleRule`].
pub const SCHEDULE_RULE_KIND: &str = "mw.ai.schedule_rule";

/// Anchor: the NPC's own placement (cell, position).
pub const ANCHOR_POST: &str = "post";
/// Anchor: a bed the NPC owns, in its own cell or an interior of its town.
pub const ANCHOR_BED: &str = "bed";

/// `mw.rules.ai.schedules` (`MA8d`): vanilla NPCs run the day patterns of their rules. Off = no
/// schedules, businesses always open as in vanilla (the Classic preset turns it off); switching it
/// live cancels or reconciles every schedule directive at once (`sf_ai_bevy` rules change).
pub const SCHEDULES: Def<bool> = def!(bool "mw.rules.ai.schedules" = true)
    .help("Shopkeepers and commoners keep hours (open by day, home to bed at night); off = always at their post as in vanilla (Classic)")
    .source(Source::Owner("modern first, classic behind a seam (CONTRIBUTING \"Design constraints\"); ai-adapter.md \"Schedules for vanilla NPCs\""))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.rules.ai.shops_lock_at_night` (`MA8f`, owner 2026-12-01 Q2): the doors into a shop whose keeper keeps
/// hours lock while no keeper is at its post (their rule's [`ScheduleRule::night_lock`]). Off = shops stay
/// open as authored (Classic); schedules off locks nothing either.
pub const SHOPS_LOCK_AT_NIGHT: Def<bool> = def!(bool "mw.rules.ai.shops_lock_at_night" = true)
    .help("Shops whose keeper keeps hours lock their doors while the keeper is away (night); off = open as authored (Classic)")
    .source(Source::Owner("ai.md section 7, owner 2026-12-01 (ai-schedules.md Q2): scheduled shops lock at night, Modern only"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// Which NPCs a rule picks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Who {
    /// Barter or any service flag but travel.
    Serves,
    /// The NPC's class record id (ASCII case-insensitive, as record ids compare).
    Class(String),
    /// Placed in an exterior cell with a wander package that has a distance.
    Wanderer,
    /// One NPC by record id (AIX-1: one business keeps its own hours; ASCII case-insensitive).
    Npc(String),
    /// Every NPC placed in the cell of this name (AIX-1: a shop's own hours; ASCII case-insensitive; an exterior
    /// name covers all of its grid cells).
    Cell(String),
}

/// A rule giving a schedule to the NPCs it picks (`mw.ai.schedule_rule`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleRule {
    /// The `sf.ai.schedule` record.
    pub schedule: RecordId,
    pub who: Who,
    /// Lower first; ties by the rule's id.
    pub order: i32,
    /// `MA8f`: the lock level the doors into the NPC's shop (its placement's interior) take while none of the
    /// shop's keepers is at its post; `None` (or not above 0): never locked.
    #[serde(default)]
    pub night_lock: Option<i32>,
}

/// `MA8f`: an NPC whose rule locks its shop while it is away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopKeeper {
    /// The shop: the interior the NPC is placed in.
    pub shop: WorldspaceId,
    /// The NPC's record id, lowercase (the doors' opener).
    pub npc: String,
    /// Its schedule's windows at [`ANCHOR_POST`] (indices into [`ResolvedSchedule::windows`]).
    pub open: Vec<usize>,
    /// The lock level, above 0.
    pub level: i32,
}

/// Registers [`SCHEDULE_RULE_KIND`], the place rules ([`crate::places`]) and the framework's kinds they point at. Call once before loading
/// mods (registering again is a no-op).
///
/// # Errors
/// A kind already registered with another type.
pub fn register_schedule_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    sf_ai::register_schedule_kinds(db)?;
    crate::places::register_kind(db)?;
    db.register_serde::<ScheduleRule>(SCHEDULE_RULE_KIND)
}

/// The rules in the order they are tried: [`ScheduleRule::order`], then id.
#[must_use]
pub fn ordered_rules(db: &RecordDb) -> Vec<(&RecordId, &ScheduleRule)> {
    let mut rules: Vec<_> = db.iter::<ScheduleRule>().collect();
    rules.sort_by(|(a_id, a), (b_id, b)| a.order.cmp(&b.order).then_with(|| a_id.cmp(b_id)));
    rules
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The town a cell belongs to: an interior's name up to its first comma (`"Balmora, Council Club"` ->
/// `"Balmora"`), an exterior cell's name; `""`: none (wilderness).
#[must_use]
pub fn town_of(cell: &Cell) -> &str {
    if cell.is_interior() { cell.name.split(',').next().unwrap_or_default().trim() } else { cell.name.trim() }
}

impl Who {
    pub(crate) fn picks(&self, npc: &Npc, cell: &Cell) -> bool {
        match self {
            Self::Serves => !npc.ai_data.services.is_empty(),
            Self::Class(class) => same(&npc.class, class),
            Self::Wanderer => !cell.is_interior() && Wander::of_npc(npc).is_some_and(|w| w.distance > 0.0),
            Self::Npc(id) => same(&npc.id, id),
            Self::Cell(name) => same(cell.name.trim(), name.trim()),
        }
    }
}

/// An owned bed placement.
struct Bed {
    placement: PlacementId,
    cell: RecordId,
    /// The town the bed's interior belongs to (`""`: an exterior bed, or no town).
    town: String,
    at: Location,
}

/// Why a picked NPC keeps its vanilla packages (quest safety, checked in this order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScheduleVeto {
    /// [`quest_veto`]: essential, scripted, guard, travel service.
    Quest(NoShelter),
    /// A script or a dialogue result moves it or measures its distance ([`QuestSafety`]).
    AddressedByScript,
    /// A dialogue response of its own is filtered on the cell it stands in.
    CellDialogue,
}

/// The NPCs scripts and dialogue tie to a place, by lowercase id (`MA8c`).
///
/// - **Addressed by position**: in any `SCPT` text or `INFO` result script (comments after `;` dropped),
///   `<id>->` followed by one of [`POSITION_FUNCTIONS`], or the id as `GetDistance`'s argument
///   (`<x>->GetDistance <id>`, quoted or not).
/// - **Own-cell dialogue**: an `INFO` whose speaker is the NPC and whose cell filter is set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestSafety {
    pub addressed: HashSet<String>,
    pub cell_dialogue: HashSet<String>,
}

/// Script functions that move an actor or set where its AI goes (lowercase).
pub const POSITION_FUNCTIONS: &[&str] =
    &["position", "positioncell", "aitravel", "aiescort", "aiescortcell", "aifollow", "aifollowcell", "moveworld", "setpos"];

impl QuestSafety {
    #[must_use]
    pub fn build(db: &RecordDb) -> Self {
        let mut out = Self::default();
        for (_, script) in db.iter::<Script>() {
            out.addressed.extend(addressed_in(&script.text));
        }
        for (_, info) in db.iter::<DialogueInfo>() {
            out.addressed.extend(addressed_in(&info.script_text));
            let speaker = info.speaker_id.trim();
            if !speaker.is_empty() && !info.speaker_cell.trim().is_empty() {
                out.cell_dialogue.insert(speaker.to_ascii_lowercase());
            }
        }
        out
    }

    /// Why `npc` is barred, after [`quest_veto`].
    #[must_use]
    pub fn veto(&self, npc: &Npc) -> Option<ScheduleVeto> {
        if let Some(why) = quest_veto(npc) {
            return Some(ScheduleVeto::Quest(why));
        }
        let id = npc.id.to_ascii_lowercase();
        if self.addressed.contains(&id) {
            return Some(ScheduleVeto::AddressedByScript);
        }
        self.cell_dialogue.contains(&id).then_some(ScheduleVeto::CellDialogue)
    }
}

/// The ids `text` addresses by position ([`QuestSafety`]), lowercase, in the order found.
pub fn addressed_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = strip_comment(line).to_ascii_lowercase();
        let mut rest = line.as_str();
        while let Some(at) = rest.find("->") {
            let (before, after) = (&rest[..at], &rest[at + 2..]);
            if POSITION_FUNCTIONS.contains(&word(after.trim_start()).0)
                && let Some(id) = last_id(before)
            {
                out.push(id.to_owned());
            }
            rest = after;
        }
        // `GetDistance <id>`, on its own or after `<x>->`.
        let mut from = 0;
        while let Some(at) = line[from..].find(GET_DISTANCE).map(|i| from + i) {
            from = at + GET_DISTANCE.len();
            let whole = !line[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                && !line[from..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
            if whole && let Some(id) = first_id(&line[from..]) {
                out.push(id.to_owned());
            }
        }
    }
    out
}

const GET_DISTANCE: &str = "getdistance";

/// `line` up to a `;` outside quotes.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// The leading identifier word of `s` (ASCII alphanumerics and `_`) and what follows it.
fn word(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(s.len());
    s.split_at(end)
}

/// The id right before `->`: a quoted string, or the last whitespace-delimited token.
fn last_id(before: &str) -> Option<&str> {
    let s = before.trim_end();
    let id = if let Some(s) = s.strip_suffix('"') {
        &s[s.rfind('"')? + 1..]
    } else {
        s.rsplit(|c: char| c.is_whitespace() || c == ',' || c == '(').next()?
    };
    Some(id.trim()).filter(|id| !id.is_empty())
}

/// The first argument in `tail`: a quoted string or a token, after spaces and commas.
fn first_id(tail: &str) -> Option<&str> {
    let s = tail.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    let id = if let Some(s) = s.strip_prefix('"') {
        &s[..s.find('"')?]
    } else {
        s.split(|c: char| c.is_whitespace() || c == ',' || c == ')').next()?
    };
    Some(id.trim()).filter(|id| !id.is_empty())
}

/// One pattern's outcome over the placed NPCs its rules picked (the validator report).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatternReport {
    /// NPCs running it.
    pub resolved: usize,
    /// NPCs its first picking rule would have taken, kept vanilla by quest safety.
    pub vetoed: BTreeMap<ScheduleVeto, usize>,
    /// NPCs its first picking rule took whose anchors resolved under no rule (the builtin patterns: no owned bed).
    pub no_bed: usize,
}

/// Every placed NPC's schedule under the rules, resolved once at load (module docs).
#[derive(Clone, Debug, Default)]
pub struct ScheduleIndex {
    /// By actor key (the NPC's placement id).
    pub schedules: BTreeMap<ActorKey, ResolvedSchedule>,
    /// By schedule id.
    pub report: BTreeMap<RecordId, PatternReport>,
    /// Rules left out: their schedule is missing or fails its calendar checks.
    pub bad_rules: Vec<(RecordId, String)>,
    /// `MA8f`: the NPCs whose shop locks while they are away, by actor key.
    pub keepers: BTreeMap<ActorKey, ShopKeeper>,
    /// `MA8f`: interiors where an NPC serves (barter or a service) without such hours: never locked.
    pub always_open: BTreeSet<WorldspaceId>,
}

impl ScheduleIndex {
    /// Over every cell's references (deleted ones skipped), rules by [`ordered_rules`].
    #[must_use]
    pub fn build(db: &RecordDb, cal: &CalendarView) -> Self {
        Self::build_with(db, cal, &QuestSafety::build(db))
    }

    /// [`Self::build`] with the script and dialogue facts already gathered.
    #[must_use]
    pub fn build_with(db: &RecordDb, cal: &CalendarView, safety: &QuestSafety) -> Self {
        let mut out = Self::default();
        let rules = out.valid_rules(db, cal);
        let beds = owned_beds(db);
        for (cell_id, cell) in db.iter::<Cell>() {
            let town = town_of(cell);
            for (&(source, refr_index), reference) in &cell.references {
                if reference.deleted == Some(true) {
                    continue;
                }
                let Some(npc) = db.get::<Npc>(&RecordId::new(&reference.id)) else { continue };
                let file = &db.source(SourceId(source)).name;
                let actor = ActorKey(placement_id(file, refr_index).0);
                let kept = out.pick(&rules, &beds, safety, cal, (cell_id, cell, town), npc, reference, actor);
                // MA8f: someone serving here without a shop's hours keeps the interior open.
                if !kept && cell.is_interior() && Who::Serves.picks(npc, cell) {
                    out.always_open.insert(worldspace_of(cell));
                }
            }
        }
        out
    }

    /// One placed NPC through the rules ([`Self::build_with`]); `true` when it became a [`ShopKeeper`].
    #[allow(clippy::too_many_arguments)]
    fn pick(
        &mut self,
        rules: &[(&ScheduleRule, &ScheduleDef)],
        beds: &HashMap<String, Vec<Bed>>,
        safety: &QuestSafety,
        cal: &CalendarView,
        (cell_id, cell, town): (&RecordId, &Cell, &str),
        npc: &Npc,
        reference: &tes3::esp::Reference,
        actor: ActorKey,
    ) -> bool {
        let out = self;
        let mut candidates = rules.iter().filter(|(rule, _)| rule.who.picks(npc, cell)).peekable();
        let Some((first, _)) = candidates.peek() else { return false };
        let first = first.schedule.clone();
        if let Some(why) = safety.veto(npc) {
            *out.report.entry(first).or_default().vetoed.entry(why).or_default() += 1;
            return false;
        }
        let post = Location::new(worldspace_of(cell), world_pos(reference.translation));
        let bed = beds
            .get(&npc.id.to_ascii_lowercase())
            .into_iter()
            .flatten()
            .filter(|b| b.cell == *cell_id || (!town.is_empty() && same(&b.town, town)))
            .min_by_key(|b| b.placement);
        let place = |p: &PlaceRef| anchor_place(p, &post, bed.map(|b| &b.at));
        let found = candidates.find_map(|(rule, def)| {
            let sched = sf_ai::schedule::resolve(rule.schedule.clone(), def, cal, place).ok().flatten()?;
            Some((rule, def, with_post_radius(sched, def, Wander::of_npc(npc).map_or(0.0, |w| w.distance))))
        });
        let Some((rule, def, sched)) = found else {
            out.report.entry(first).or_default().no_bed += 1;
            return false;
        };
        out.report.entry(sched.id.clone()).or_default().resolved += 1;
        out.schedules.insert(actor, sched);
        let open: Vec<usize> = def
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(&w.place, PlaceRef::Anchor(a) if same(a, ANCHOR_POST)))
            .map(|(i, _)| i)
            .collect();
        let Some(level) = rule.night_lock.filter(|l| *l > 0 && cell.is_interior() && !open.is_empty()) else {
            return false;
        };
        let shop = worldspace_of(cell);
        out.keepers.insert(actor, ShopKeeper { shop, npc: npc.id.trim().to_ascii_lowercase(), open, level });
        true
    }

    /// One line per pattern (`"mw.shop: 12 resolved, 30 no bed, vetoed 9 (Quest(Scripted) 7, CellDialogue 2)"`),
    /// then one per bad rule: the load log and the validator report.
    #[must_use]
    pub fn report_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .report
            .iter()
            .map(|(id, r)| {
                let vetoed: usize = r.vetoed.values().sum();
                let reasons: Vec<String> = r.vetoed.iter().map(|(why, n)| format!("{why:?} {n}")).collect();
                format!("{id}: {} resolved, {} no bed, vetoed {vetoed} ({})", r.resolved, r.no_bed, reasons.join(", "))
            })
            .collect();
        lines.extend(self.bad_rules.iter().map(|(id, why)| format!("rule {id} left out: {why}")));
        lines
    }

    /// Adds one NPC placed outside the record db's cells (a test level's actor, the AI lab, AIL-2a)
    /// on the named `schedule`, at the `post` and `bed` the caller gives: the same quest vetoes,
    /// post radius and report as [`Self::build`], without the rules' pick (the caller chose).
    ///
    /// # Errors
    /// Why the NPC keeps its record packages ([`PlacedSkip`]); vetoes and unresolved anchors are
    /// counted in the report as in a build.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_placed(
        &mut self,
        db: &RecordDb,
        cal: &CalendarView,
        safety: &QuestSafety,
        actor: ActorKey,
        npc: &Npc,
        schedule: &RecordId,
        post: &Location,
        bed: Option<&Location>,
    ) -> Result<(), PlacedSkip> {
        let def = db.get::<ScheduleDef>(schedule).ok_or(PlacedSkip::NoSchedule)?;
        if let Some(why) = safety.veto(npc) {
            *self.report.entry(schedule.clone()).or_default().vetoed.entry(why).or_default() += 1;
            return Err(PlacedSkip::Vetoed(why));
        }
        let place = |p: &PlaceRef| anchor_place(p, post, bed);
        let sched = match sf_ai::schedule::resolve(schedule.clone(), def, cal, place) {
            Ok(Some(sched)) => sched,
            Ok(None) => {
                self.report.entry(schedule.clone()).or_default().no_bed += 1;
                return Err(PlacedSkip::NoPlace);
            }
            Err(e) => return Err(PlacedSkip::Calendar(e.to_string())),
        };
        let sched = with_post_radius(sched, def, Wander::of_npc(npc).map_or(0.0, |w| w.distance));
        self.report.entry(sched.id.clone()).or_default().resolved += 1;
        self.schedules.insert(actor, sched);
        Ok(())
    }

    /// The rules in order whose schedule exists and passes its calendar checks; the others go to
    /// [`Self::bad_rules`].
    fn valid_rules<'a>(&mut self, db: &'a RecordDb, cal: &CalendarView) -> Vec<(&'a ScheduleRule, &'a ScheduleDef)> {
        let mut rules = Vec::new();
        for (id, rule) in ordered_rules(db) {
            let Some(def) = db.get::<ScheduleDef>(&rule.schedule) else {
                self.bad_rules.push((id.clone(), format!("no schedule {}", rule.schedule)));
                continue;
            };
            // The calendar checks come before the places: any place passes.
            let anywhere = |_: &PlaceRef| Some(Location::new(WorldspaceId::new(""), sf_coords::WorldPos::default()));
            match sf_ai::schedule::resolve(rule.schedule.clone(), def, cal, anywhere) {
                Ok(_) => rules.push((rule, def)),
                Err(e) => self.bad_rules.push((id.clone(), e.to_string())),
            }
        }
        rules
    }
}

/// Why [`ScheduleIndex::insert_placed`] left an NPC on its record packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacedSkip {
    /// No `sf.ai.schedule` record of that id.
    NoSchedule,
    /// The schedule fails its calendar checks.
    Calendar(String),
    /// Quest safety keeps it vanilla.
    Vetoed(ScheduleVeto),
    /// A window's anchor has no place (no bed given for a bed window).
    NoPlace,
}

/// Where a window's place lands: [`ANCHOR_POST`] at `post`, [`ANCHOR_BED`] at `bed`, a fixed
/// place as is; any other anchor nowhere.
fn anchor_place(p: &PlaceRef, post: &Location, bed: Option<&Location>) -> Option<Location> {
    match p {
        PlaceRef::Anchor(a) if same(a, ANCHOR_POST) => Some(post.clone()),
        PlaceRef::Anchor(a) if same(a, ANCHOR_BED) => bed.cloned(),
        PlaceRef::Anchor(_) => None,
        PlaceRef::At(at) => Some(at.clone()),
    }
}

/// A `Stay` at [`ANCHOR_POST`] keeps the record wander distance, capped by the window's radius; so does a `Do` (what it
/// does with nothing to do is that stay; it looks in the areas its post is in or that reach this near).
fn with_post_radius(mut sched: ResolvedSchedule, def: &ScheduleDef, wander_m: f32) -> ResolvedSchedule {
    for (window, w) in sched.windows.iter_mut().zip(&def.windows) {
        if let (PlaceRef::Anchor(a), WindowAct::Stay { radius_m } | WindowAct::Do { radius_m, .. }) = (&w.place, &mut window.act)
            && same(a, ANCHOR_POST)
        {
            *radius_m = radius_m.min(wander_m);
        }
    }
    sched
}

/// The kind of every piece of furniture, by its lowercase record id.
pub(crate) fn furniture_kinds(db: &RecordDb) -> HashMap<String, Kind> {
    let mut kinds = HashMap::new();
    let mut add = |id: &RecordId, mesh: &str| {
        if let Some(kind) = classify(id.as_str(), mw_world::model_path(mesh).as_deref()) {
            kinds.insert(id.as_str().to_ascii_lowercase(), kind);
        }
    };
    for (id, r) in db.iter::<Static>() {
        add(id, &r.mesh);
    }
    for (id, r) in db.iter::<Activator>() {
        add(id, &r.mesh);
    }
    for (id, r) in db.iter::<Container>() {
        add(id, &r.mesh);
    }
    kinds
}

/// Bed placements with an owner, by the owner's lowercase id.
fn owned_beds(db: &RecordDb) -> HashMap<String, Vec<Bed>> {
    let furniture = furniture_kinds(db);
    let mut beds: HashMap<String, Vec<Bed>> = HashMap::new();
    for (cell_id, cell) in db.iter::<Cell>() {
        let town = if cell.is_interior() { town_of(cell) } else { "" };
        for (&(source, refr_index), reference) in &cell.references {
            let Some(owner) = reference.owner.as_deref().map(str::trim).filter(|o| !o.is_empty()) else { continue };
            if reference.deleted == Some(true) || furniture.get(&reference.id.to_ascii_lowercase()) != Some(&Kind::Bed) {
                continue;
            }
            beds.entry(owner.to_ascii_lowercase()).or_default().push(Bed {
                placement: placement_id(&db.source(SourceId(source)).name, refr_index),
                cell: cell_id.clone(),
                town: town.to_owned(),
                at: Location::new(worldspace_of(cell), world_pos(reference.translation)),
            });
        }
    }
    beds
}

/// Morrowind's Modern [`ScheduleRules`]: the [`ScheduleIndex`]'s answers, each NPC's hours moved by its own
/// seeded offset (AIX-1, [`sf_ai::stagger_minutes`]; the patterns' minutes stay in the index).
#[derive(Clone, Debug, Default)]
pub struct MorrowindSchedules {
    index: ScheduleIndex,
    stagger_max_min: u32,
    /// The index's schedules shifted; empty without a stagger.
    staggered: BTreeMap<ActorKey, ResolvedSchedule>,
}

impl MorrowindSchedules {
    /// The index as resolved, every NPC on its pattern's minute.
    #[must_use]
    pub fn new(index: ScheduleIndex) -> Self {
        Self { index, stagger_max_min: 0, staggered: BTreeMap::new() }
    }

    /// The index with each NPC's windows moved by its offset within `max_min` minutes either way.
    #[must_use]
    pub fn staggered(index: ScheduleIndex, max_min: u32, cal: &CalendarView) -> Self {
        let staggered = if max_min == 0 {
            BTreeMap::new()
        } else {
            index.schedules.iter().map(|(k, s)| (*k, s.shifted(sf_ai::stagger_minutes(*k, max_min), cal))).collect()
        };
        Self { index, stagger_max_min: max_min, staggered }
    }

    /// The resolved index (the patterns' own minutes).
    #[must_use]
    pub fn index(&self) -> &ScheduleIndex {
        &self.index
    }

    /// The index back, to extend it and stagger again (the AI lab's actors).
    #[must_use]
    pub fn into_index(self) -> ScheduleIndex {
        self.index
    }

    /// The largest offset, minutes either way (0: none).
    #[must_use]
    pub fn stagger_max_min(&self) -> u32 {
        self.stagger_max_min
    }
}

impl ScheduleRules for MorrowindSchedules {
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule> {
        if self.stagger_max_min == 0 { self.index.schedules.get(&actor) } else { self.staggered.get(&actor) }
    }
}
