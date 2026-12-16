//! Inventory records (inventory.md "Data"): the categories, tabs, sorts and stats of the item lists
//! ([`InventoryData`]), and `inv.framing`, the camera shots of the Wear view. A game's rows (or a mod's) are files; the
//! framework's defaults are in `base/framework/records/inventory.ron`.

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

/// The radius of the sphere cast that decides whether a framing's eye is clear.
pub const FRAMING_CLEARANCE_M: Def<f32> = def!(float "ui.inventory.framing_clearance_m" = 0.2)
    .range(0.05, 0.5)
    .unit(Unit::Meters)
    .help("Radius of the sphere cast that tests whether a character-screen framing's eye is clear of walls")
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
feel_time!(/// The fall of a dropped item.
    DROP_S, "ui.inventory.drop_s", 0.22, 1.0, "Seconds a dropped item takes to fall out of the inventory grid");
feel_time!(/// The shake of a refused item.
    REFUSE_S, "ui.inventory.refuse_s", 0.15, 1.0, "Seconds an item shakes when the inventory refuses what the player asked");
feel_time!(/// The pause before a held verb repeats.
    REPEAT_DELAY_S, "ui.inventory.repeat_delay_s", 0.45, 2.0, "Seconds the main action is held on an item before it repeats");
feel_time!(/// The time between repeats of a held verb.
    REPEAT_INTERVAL_S, "ui.inventory.repeat_interval_s", 0.2, 1.0, "Seconds between two repeats of a held main action");

/// Every tunable this crate declares: the game catalog lists it, the screen's host registers it.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &CAMERA_BLEND_S, &FRAMING_CLEARANCE_M, &CELL_PX, &SCROLL_EASE_S, &OPEN_S, &FOCUS_S, &EQUIP_FLY_S, &USE_POP_S, &DROP_S,
    &REFUSE_S, &REPEAT_DELAY_S, &REPEAT_INTERVAL_S, &VIEW_SWITCH_S, &SLOT_HOVER_S,
];

/// Record kind of [`FramingDef`].
pub const FRAMING_KIND: &str = "inv.framing";

/// Registers the inventory kinds with `db`, and the feel rows its screens play (`ui.feel`).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    sf_ui::motion::register_feel_kind(db)?;
    db.register_serde::<FramingDef>(FRAMING_KIND)?;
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatRow {
    /// Fluent key of its word.
    pub label: String,
    #[serde(default)]
    pub better: Better,
    /// Lower first.
    #[serde(default)]
    pub order: i32,
}

/// `inv.slot_layout`: one equipment slot of the Wear view; its record id is the slot's name in the game's slot table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
}

/// The item lists' data, read from the records: what an inventory screen shows and offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryData {
    pub categories: Vec<(RecordId, CategoryDef)>,
    pub tabs: Vec<InventoryTab>,
    pub sorts: Vec<SortDef>,
    pub stats: Vec<StatDef>,
    /// The Wear view's column of slots, by slot name.
    pub slots: Vec<(RecordId, SlotLayout)>,
}

impl InventoryData {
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
                .map(|(id, s)| StatDef { id, label: s.label, better: s.better })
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
