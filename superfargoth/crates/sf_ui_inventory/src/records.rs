//! Inventory records (inventory.md "Data"): the categories, tabs, sorts and stats of the item lists
//! ([`InventoryData`]), and `inv.framing`, the camera shots of the Wear view. A game's rows (or a mod's) are files; the
//! framework's defaults are in `base/framework/records/inventory.ron`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::catalog::{Better, InventoryTab, StatDef};
use crate::view::InventorySort;

/// How long the camera takes to glide (99 % of the way, no jerk at either end) into the character screen's framing and back (real time: the world is paused).
pub const CAMERA_BLEND_S: Def<f32> = def!(float "ui.inventory.camera_blend_s" = 0.45)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Seconds the camera takes to blend to the character screen's framing of the player, and back")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);


/// The side of a Carry cell.
pub const CELL_PX: Def<f32> = def!(float "ui.inventory.cell_px" = 84.0)
    .range(48.0, 160.0)
    .unit(Unit::Pixels)
    .help("Side of an item cell in the inventory's Carry grid, in pixels of a 1080-pixel-high screen (it scales with the height)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The inertia of the wheel in the Carry grid.
pub const SCROLL_EASE_S: Def<f32> = def!(float "ui.inventory.scroll_ease_s" = 0.07)
    .range(0.0, 0.4)
    .unit(Unit::Seconds)
    .help("Seconds the inventory list takes to cover about two thirds of a wheel scroll; 0 scrolls at once")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

macro_rules! feel_time {
    ($(#[$doc:meta])* $name:ident, $id:literal, $default:literal, $hi:literal, $help:literal) => {
        $(#[$doc])*
        pub const $name: Def<f32> = def!(float $id = $default)
            .range(0.0, $hi)
            .unit(Unit::Seconds)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}

feel_time!(/// The dimming of the world when the bag opens.
    OPEN_S, "ui.inventory.open_s", 0.15, 1.0, "Seconds the inventory takes to dim the world behind it when it opens");
feel_time!(/// The focus frame's slide and the picture's pop.
    FOCUS_S, "ui.inventory.focus_s", 0.09, 0.5, "Seconds the inventory's focus frame takes to slide to the next item");
feel_time!(/// The flight of the picture on equip.
    EQUIP_FLY_S, "ui.inventory.equip_fly_s", 0.22, 1.0, "Seconds an equipped item's picture takes to fly to its place in the inventory");
feel_time!(/// The pop of a used or taken-off item.
    USE_POP_S, "ui.inventory.use_pop_s", 0.15, 1.0, "Seconds an item's cell pops when it is used or taken off");
feel_time!(/// The cut between the Wear and the Carry view.
    VIEW_SWITCH_S, "ui.inventory.view_switch_s", 0.2, 1.0, "Seconds the inventory takes to bring in its other view (dressing, or going through the bag)");
feel_time!(/// How long the pointer rests on a slot of the Wear view before that slot is focused.
    SLOT_HOVER_S, "ui.inventory.slot_hover_s", 0.08, 0.5, "Seconds the mouse rests on an equipment slot before it is chosen: crossing the slots on the way to an item changes nothing");
feel_time!(/// The scrollbar's glide between its thin and its wide form.
    SCROLL_GLIDE_S, "ui.inventory.scroll_glide_s", 0.1, 0.5, "Seconds the bag's scrollbar takes to grow wide when the mouse is on it, and to thin again; 0 jumps");
/// How far the mouse goes from where it was pressed before that is a drag.
pub const DRAG_START_PX: Def<f32> = def!(float "ui.inventory.drag_start_px" = 6.0)
    .range(0.0, 40.0)
    .unit(Unit::Pixels)
    .help("How far the mouse moves with its button down on the Character view before that drags the piece; less is a click")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

feel_time!(/// The fall of a dropped item.
    DROP_S, "ui.inventory.drop_s", 0.22, 1.0, "Seconds a dropped item takes to fall out of the inventory grid");
feel_time!(/// The shake of a refused item.
    REFUSE_S, "ui.inventory.refuse_s", 0.15, 1.0, "Seconds an item shakes when the inventory refuses what the player asked");
feel_time!(/// The pause before a held verb repeats.
    REPEAT_DELAY_S, "ui.inventory.repeat_delay_s", 0.45, 2.0, "Seconds the main action is held on an item before it repeats");
feel_time!(/// The time between repeats of a held verb.
    REPEAT_INTERVAL_S, "ui.inventory.repeat_interval_s", 0.2, 1.0, "Seconds between two repeats of a held main action");

/// Whether the character on the Wear view's stage moves (`inv.stage_idle`); off, it stands as the game froze it.
pub const STAGE_IDLE: Def<bool> = def!(bool "ui.inventory.stage_idle.on" = true)
    .help("The character on the stage stands in a living idle; off: still, as the game was paused")
    .source(Source::Owner("2026-12-16: an idle animation, to avoid the super static aspect"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Factor on the waits between an `inv.stage_idle` row's gestures.
pub const STAGE_IDLE_PACE: Def<f32> = def!(float "ui.inventory.stage_idle.pace" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("Factor on the wait between the gestures of the character on the stage: 0.5 is twice as often")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How far a bone may move before the shot measured from it follows: breathing does not rock the picture, a raised hand does
/// not leave it.
pub const STAGE_SHOT_SLACK_M: Def<f32> = def!(float "ui.inventory.stage_idle.shot_slack_m" = 0.06)
    .range(0.0, 0.3)
    .unit(Unit::Meters)
    .help("How far a bone moves before the camera framing it follows")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How near the body counts as on it, for a piece let go there.
pub const BODY_SLACK_PX: Def<f32> = def!(float "ui.inventory.body_slack_px" = 24.0)
    .range(0.0, 200.0)
    .unit(Unit::Pixels)
    .help("How far beside the body on the Character view a piece may be dropped and still go on it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The glow behind the body answers a piece held over it.
pub const BODY_TAKES_GLOW: Def<f32> = def!(float "ui.inventory.body_takes_glow" = 1.8)
    .range(1.0, 4.0)
    .unit(Unit::Ratio)
    .help("How many times stronger the glow behind the body is while letting go of the dragged piece would put it on (1 = no change)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable this crate declares: the game catalog lists it, the screen's host registers it.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &CAMERA_BLEND_S, &CELL_PX, &SCROLL_EASE_S, &OPEN_S, &FOCUS_S, &EQUIP_FLY_S, &USE_POP_S, &DROP_S,
    &REFUSE_S, &REPEAT_DELAY_S, &REPEAT_INTERVAL_S, &VIEW_SWITCH_S, &SLOT_HOVER_S, &SCROLL_GLIDE_S, &DRAG_START_PX,
    &STAGE_IDLE, &STAGE_IDLE_PACE, &STAGE_SHOT_SLACK_M, &BODY_SLACK_PX, &BODY_TAKES_GLOW,
];

/// Record kind of [`FramingDef`].
pub const FRAMING_KIND: &str = "inv.framing";

/// Record kind of [`BackdropDef`].
pub const BACKDROP_KIND: &str = "inv.backdrop";

/// Record kind of [`StageIdleDef`].
pub const STAGE_IDLE_KIND: &str = "inv.stage_idle";

/// Registers the inventory kinds with `db`, and the feel rows its screens play (`ui.feel`).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    sf_ui::motion::register_feel_kind(db)?;
    db.register_serde::<FramingDef>(FRAMING_KIND)?;
    db.register_serde::<BackdropDef>(BACKDROP_KIND)?;
    db.register_serde::<StageIdleDef>(STAGE_IDLE_KIND)?;
    db.register_serde::<CategoryDef>("inv.category")?;
    db.register_serde::<SlotLayout>("inv.slot_layout")?;
    db.register_serde::<TabDef>("inv.tab")?;
    db.register_serde::<SortDef>("inv.sort")?;
    db.register_serde::<StatRow>("inv.stat")?;
    db.register_serde::<crate::IconRule>("inv.icon_rule")?;
    db.register_serde::<crate::LightSetDef>("inv.light_set")
}

/// What the player can do with an item. The verbs are code; which ones a category offers, in which order and under
/// which word, is its record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verb {
    /// Put it on, or take it off when it is worn.
    Equip,
    /// Consume one piece (the game's rule).
    Use,
}

impl Verb {
    /// Holding its input does it again on the same stack.
    #[must_use]
    pub fn repeats(self) -> bool {
        self == Self::Use
    }
}

/// What the player can do with an item beside its main verb, each with an input of its own. They are no [`Verb`], so a
/// record cannot make one the main action: a plain click never drops anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SideVerb {
    /// Put it down in the world; a stack asks how many.
    Drop,
}

/// A verb as a category offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerbRow<V = Verb> {
    pub verb: V,
    /// Fluent key of its word in the legend ("Equip", "Drink").
    pub label: String,
    /// The on/off tunable that must be on for it to be offered ([`InventoryData::offer`]); none: always.
    #[serde(default)]
    pub needs: Option<String>,
}

/// `inv.category`: a kind of item ([`ItemInfo::category`](crate::ItemInfo::category) names it).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryDef {
    /// Place among the categories when a list sorts by `rank` (lower first).
    #[serde(default)]
    pub rank: i32,
    /// What can be done with it; the first is the primary verb.
    #[serde(default)]
    pub verbs: Vec<VerbRow>,
    /// What else can be done with it, on its own input; never the main action.
    #[serde(default)]
    pub more: Vec<VerbRow<SideVerb>>,
    /// The `inv.stat` shown as the focused item's one big number.
    #[serde(default)]
    pub headline: Option<RecordId>,
}

/// Which items a tab shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabShows {
    #[default]
    All,
    Equipped,
    Categories(Vec<RecordId>),
}

/// `inv.tab`: one entry of the category bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabDef {
    /// Fluent key of its word (or a word the game resolves itself).
    pub label: String,
    /// Icon (a VFS image); white on clear, the screen tints it.
    #[serde(default)]
    pub icon: Option<String>,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub shows: TabShows,
}

/// `inv.sort`: one state of the sort control.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SortDef {
    /// Fluent key of its word.
    pub label: String,
    /// Lower first; the first is the default.
    #[serde(default)]
    pub order: i32,
    /// Row fields ([`ROW_FIELDS`](crate::ROW_FIELDS), `stat.<id>`) compared in turn.
    pub keys: Vec<InventorySort>,
}

/// `inv.stat`: a comparable number of an item ([`ItemInfo::stats`](crate::ItemInfo::stats)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatRow {
    /// Fluent key of its word.
    pub label: String,
    #[serde(default)]
    pub better: Better,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
    /// Whether it shows on the focused item's facts line ([`Facts`](crate::Facts)); default never.
    #[serde(default)]
    pub facts: crate::Facts,
}

/// `inv.slot_layout`: one equipment slot of the Wear view; its record id is the slot's name in the game's slot table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotLayout {
    /// Fluent key of its word, shown while it is focused.
    pub label: String,
    /// What it shows while nothing is worn there (a VFS image, white on clear; the screen tints it).
    #[serde(default)]
    pub icon: Option<String>,
    /// Lower first, from the top of the column.
    #[serde(default)]
    pub order: i32,
    /// Not a slot but the entry that shows the whole body and lists every wearable thing, worn or in the bag, grouped by
    /// the slots in their order (the Character view's first entry).
    #[serde(default)]
    pub all: bool,
}

/// The item lists' data, read from the records: what an inventory screen shows and offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InventoryData {
    pub categories: Vec<(RecordId, CategoryDef)>,
    pub tabs: Vec<InventoryTab>,
    pub sorts: Vec<SortDef>,
    pub stats: Vec<StatDef>,
    /// The Wear view's column of slots, by slot name.
    pub slots: Vec<(RecordId, SlotLayout)>,
}

impl InventoryData {
    /// Takes out the verbs whose switch ([`VerbRow::needs`]) is off.
    pub fn offer(&mut self, on: impl Fn(&str) -> bool) {
        for (_, category) in &mut self.categories {
            category.verbs.retain(|v| v.needs.as_deref().is_none_or(&on));
            category.more.retain(|v| v.needs.as_deref().is_none_or(&on));
        }
    }

    /// The rows of `db`, each kind in its order (ties in record-id order).
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        Self {
            categories: ordered::<CategoryDef>(db, |c| c.rank),
            tabs: ordered::<TabDef>(db, |t| t.order)
                .into_iter()
                .map(|(id, t)| {
                    let (categories, equipped_only) = match t.shows {
                        TabShows::All => (Vec::new(), false),
                        TabShows::Equipped => (Vec::new(), true),
                        TabShows::Categories(c) => (c, false),
                    };
                    InventoryTab { id, label: t.label, icon: t.icon, categories, equipped_only }
                })
                .collect(),
            sorts: ordered::<SortDef>(db, |s| s.order).into_iter().map(|(_, s)| s).collect(),
            stats: ordered::<StatRow>(db, |s| s.order)
                .into_iter()
                .map(|(id, s)| StatDef { id, label: s.label, better: s.better, facts: s.facts })
                .collect(),
            slots: ordered::<SlotLayout>(db, |s| s.order),
        }
    }

    #[must_use]
    pub fn category(&self, id: &RecordId) -> Option<&CategoryDef> {
        self.categories.iter().find(|(k, _)| k == id).map(|(_, c)| c)
    }
}

/// The records of one kind, sorted by `order`, then id.
pub(crate) fn ordered<T: Clone + Send + Sync + 'static>(db: &RecordDb, order: impl Fn(&T) -> i32) -> Vec<(RecordId, T)> {
    let mut all: Vec<(RecordId, T)> = db.iter::<T>().map(|(id, r)| (id.clone(), r.clone())).collect();
    all.sort_by(|a, b| (order(&a.1), a.0.as_str()).cmp(&(order(&b.1), b.0.as_str())));
    all
}

/// `inv.framing`: one shot of the player's body, in the body's space (x to its right, y up, z ahead of it). Shots are
/// tried by `order`, those of the focused slot first; the first whose eye is clear wins, with none the item's picture shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FramingDef {
    /// The bone `offset` and `aim` are measured from, as the body's skeleton names it; without one, the body's root. A body
    /// without that bone skips the row.
    #[serde(default)]
    pub bone: Option<String>,
    /// The equipment slots it shows; none: the whole body, tried after a slot's own rows.
    #[serde(default)]
    pub slots: Vec<RecordId>,
    /// Eye, metres from the body's root or `bone`.
    pub offset: [f32; 3],
    /// The point it looks at (a point beside the body puts the body off the screen's centre), metres from the same place.
    pub aim: [f32; 3],
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
}

/// The framings of `db` to try for `slot`: its own, then the whole body's, each in `order` (ties in record-id order).
#[must_use]
pub fn framings(db: &RecordDb, slot: Option<&RecordId>) -> Vec<FramingDef> {
    let all = ordered::<FramingDef>(db, |f| f.order).into_iter().map(|(_, f)| f);
    let (own, rest): (Vec<_>, Vec<_>) = all.partition(|f| slot.is_some_and(|s| f.slots.contains(s)));
    own.into_iter().chain(rest.into_iter().filter(|f| f.slots.is_empty())).collect()
}

fn one() -> f32 {
    1.0
}

fn white() -> [f32; 3] {
    [1.0; 3]
}

/// `inv.backdrop`: what stands behind the character on the Wear view. Colours are sRGB, 0 to 1. The place itself is a row
/// with no image, a `colour` and `dim` 1: it is dimmed by `stage.backdrop.dim` toward that colour; a row that covers it is
/// the same with a larger `dim` (a factor on the slider; the opacity stops at 1), or an `image`. The first row by `order` is
/// the default; the game or the lab picks another by id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackdropDef {
    /// The row's name for a choice list: a Fluent key or the words themselves; empty: its id.
    #[serde(default)]
    pub label: String,
    /// The colour over the place (and under the image).
    #[serde(default)]
    pub colour: [f32; 3],
    /// A picture over it, as an item's icon is named (`sf_ui_content://...`).
    #[serde(default)]
    pub image: Option<String>,
    /// Factor on `stage.backdrop.dim`: 1 is the slider's own value, 0 shows the place as it is.
    #[serde(default = "one")]
    pub dim: f32,
    /// The soft light behind the body.
    #[serde(default = "white")]
    pub glow_colour: [f32; 3],
    /// Factor on `stage.glow.strength`.
    #[serde(default = "one")]
    pub glow_strength: f32,
    /// Factor on `stage.glow.radius`.
    #[serde(default = "one")]
    pub glow_reach: f32,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
}

/// A game without an `inv.backdrop` row: the place dimmed toward black, a white glow, the sliders' values.
impl Default for BackdropDef {
    fn default() -> Self {
        Self { label: String::new(), colour: [0.0; 3], image: None, dim: 1.0, glow_colour: white(), glow_strength: 1.0, glow_reach: 1.0, order: 0 } // tunables: const (1 = the slider's own value: an identity factor)
    }
}

/// The backdrops of `db` in `order` (ties in record-id order).
#[must_use]
pub fn backdrops(db: &RecordDb) -> Vec<(RecordId, BackdropDef)> {
    ordered::<BackdropDef>(db, |b| b.order)
}

/// A value of an animation graph's parameter: its number, or the name the game's graphs give it (a flag is 0 or 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GraphValue {
    Number(f32),
    Name(String),
}

impl GraphValue {
    /// The number `param` takes; `names` is what the game's graphs call the values of their parameters, in the order of
    /// their numbers.
    ///
    /// # Errors
    /// A name the parameter does not have.
    pub fn number(&self, param: &str, names: &[(String, Vec<String>)]) -> Result<f32, String> {
        let name = match self {
            Self::Number(v) => return Ok(*v),
            Self::Name(name) => name,
        };
        let known = names.iter().find(|(p, _)| p == param).map_or(&[][..], |(_, n)| n);
        let at = known.iter().position(|n| n == name).and_then(|i| u16::try_from(i).ok());
        at.map(f32::from).ok_or_else(|| format!("{param:?} has no value named {name:?} (it has {known:?})"))
    }
}

/// `inv.stage_idle`: how the character on the Wear view's stage stands, while the game is paused. The rows are tried by
/// `order`; the first whose `when` fits the character as it is now plays. With none the character stands still.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageIdleDef {
    /// Parameters of the character's own graph and the value each must have; empty: always.
    #[serde(default)]
    pub when: BTreeMap<String, GraphValue>,
    /// Parameters taken from the character as they are, and kept up with (what it holds).
    #[serde(default)]
    pub follow: Vec<String>,
    /// Parameters set once, when the row starts. All others keep the graph's defaults: a character at rest.
    #[serde(default)]
    pub set: BTreeMap<String, GraphValue>,
    /// What it does now and then, picked at random, never the same twice in a row.
    #[serde(default)]
    pub gestures: Vec<StageGesture>,
    /// Shortest and longest wait from the start of one gesture to the next, seconds (`ui.inventory.stage_idle.pace` scales it).
    #[serde(default)]
    pub every_s: (f32, f32),
    /// Lower first.
    #[serde(default)]
    pub order: i32,
}

/// One gesture of a [`StageIdleDef`]: parameters to set, and the trigger to fire.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageGesture {
    #[serde(default)]
    pub set: BTreeMap<String, GraphValue>,
    pub fire: String,
}

/// The stage idles of `db` in `order` (ties in record-id order).
#[must_use]
pub fn stage_idles(db: &RecordDb) -> Vec<(RecordId, StageIdleDef)> {
    ordered::<StageIdleDef>(db, |r| r.order)
}
