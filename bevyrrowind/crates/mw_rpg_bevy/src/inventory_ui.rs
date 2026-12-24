//! The player's inventory screen (ROADMAP 2.2 U5; superfargoth `ui.md` U5): the stock
//! `sf_ui_screens` inventory (icon grid, tabs, tooltips) over the player's `sf_rpg` loadout,
//! the one `inventory.rs` fills from taken items and containers.
//!
//! - **Open / close**: the rebindable `inventory` action (`controls.rs`: I, gamepad North / Y)
//!   opens it when no other menu is open and closes it when it is; Esc / B close it through the
//!   screen stack (the screen handles Back). It is a Menu-layer screen, so `dialogue.rs` pauses
//!   the player's controls while it is open (as for the journal), and E activates nothing.
//! - **Content** ([`ItemCatalog`] for [`ItemRecords`]): display names, weight, value and icon
//!   from the item records (`OpenMW` reads the same fields: `MWClass::*::getName`, `getInventoryIcon`,
//!   apps/openmw/mwclass, 0.49.0); icons are the BSA's `icons/<path>.dds` (the record names a
//!   `.tga`, the shipped file is a DDS, as `Misc::ResourceHelpers::correctIconPath` maps it).
//!   Tabs, categories, verbs, sorts and stats are records (`records/inventory.ron`; tab labels are GMSTs).
//! - **The player's screen** is the framework's Carry view (inventory.md "Two views", slice C1): [`CarryCatalog`] adds the
//!   focused item's number and line, [`compare_focus`] its difference to the worn one, [`note_new`] the marker of what was
//!   just picked up, and [`CarryMemory`] reopens it on the last tab and sort.
//! - **Container window** ([`CONTAINER_SCREEN`]): the stock container screen over a container's
//!   store and the player's loadout, opened by `inventory.rs`' [`ContainerOpened`] (activating a
//!   container). [`host_containers`] applies its Move / Take all intents to the RPG state
//!   (`inventory::move_stack`); both panes re-sync from the state; Take all closes it
//!   (vanilla). Module docs of `inventory.rs` hold the `OpenMW` behaviour.
//! - **Trade window**: hosted by `dialogue/trade_screen.rs` (over the dialogue, the Barter
//!   button), registered here with the item records and slots it shows; centred as these are.
//! - **Use**: the screen's Use intent on a stack goes to `item_use` (a request the host applies:
//!   drinking a potion, equipping or taking off a weapon, armour, clothing or tool; the equipped
//!   cell gets the `equipped` class, themed with Morrowind's equipped frame); the split / merge
//!   intents are still ignored. Not yet: drop, weight limit (no capacity: the encumbrance bar shows the carried total only),
//!   item tooltips' stats.

use std::collections::HashSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use bevy_ui::prelude::*;
use bevy_enhanced_input::prelude::{Action, ActionEvents};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, CharacterRpg, Holder, ItemStack, PlayerId, RpgCommand, SlotTable};
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::{InventoryData, InventoryTab, InventoryView, ItemCatalog, ItemInfo, StatDef};
use sf_ui_screens::{
    ContainerEvent, ContainerIntent, ContainerScreen, ContainerSide, InventoryEvent, InventoryGridStyle, InventoryIntent, InventoryLayout,
    InventoryScreen, ScreenSystems, TradeScreen,
};
use sf_stage_bevy::StageShot;
use mw_actors::equip::{self, WeightClass};
use mw_actors::held;
use mw_boot_bevy::hot_reload::LiveRecords;
use tes3::esp::{
    Alchemy, Apparatus, Armor, Book, Clothing, Container, Ingredient, Light, Lockpick, MiscItem, Probe, RepairItem, Weapon,
};

use mw_controls_bevy::{InventoryAction, inventory_pressed};
use crate::dialogue::{DialogueSheets, Rpg, gmst_text};
use crate::item_magic::ItemMagic;
use crate::stage_idle::StageIdleSettings;
use crate::inventory::{ContainerOpened, ItemRecords, ItemsTaken, TakenSource, can_store, is_organic, move_stack, player_level, store_limit, take_all};

/// The inventory's tunables (`ui.inventory.*`), for the game catalog (`mw_devtools_bevy` `CATALOG`).
pub use sf_ui_inventory::TUNABLES as INVENTORY_TUNABLES;

/// The Wear view's stage settings, bound live to `ui.inventory.camera_blend_s`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct InventoryCameraSettings {
    pub blend_s: f32,
    /// How far a bone moves before the shot measured from it follows, metres.
    pub shot_slack_m: f32,
    /// The glow behind the body while a drop on it would wear the dragged piece, times its own strength
    /// (`ui.inventory.body_takes_glow`).
    pub takes_glow: f32,
}

impl Default for InventoryCameraSettings {
    fn default() -> Self {
        Self { blend_s: sf_ui_inventory::CAMERA_BLEND_S.default_value(), shot_slack_m: sf_ui_inventory::STAGE_SHOT_SLACK_M.default_value(), takes_glow: sf_ui_inventory::BODY_TAKES_GLOW.default_value() }
    }
}

/// The screen's id.
pub const SCREEN: &str = "inventory";

/// The container window's id.
pub const CONTAINER_SCREEN: &str = "container";

/// On a container window's root: whose store its left pane shows.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OpenContainer {
    /// The container's store (`RpgState::inventories`), its placement id.
    pub key: ActorKey,
    /// Its CONT record.
    pub record: RecordId,
    /// Where a take from it comes from, for the crime rule: what the window says and what a take files are one source.
    pub source: TakenSource,
}

/// The player's equipment slots: Morrowind's (`mw_rpg::slot_table`), so the inventory marks what
/// is worn or held (U-P2).
#[derive(Resource)]
pub struct PcSlots(pub SlotTable);

impl Default for PcSlots {
    fn default() -> Self {
        Self(mw_rpg::slot_table())
    }
}

/// Dev scaffold `--open-ui inventory`: opens the screen once at start with a few sample items
/// (`DevSampleItems`), so a `--screenshot` run shows it filled. Remove with `--open-ui`.
#[derive(Resource)]
struct OpenAtStart;

/// Sample items of the dev open (Fargoth's ring, a bottle, a dagger, a potion, a shirt).
pub(crate) const DEV_SAMPLE_ITEMS: [(&str, u32); 5] = [
    ("ring_keley", 1),
    ("misc_com_bottle_01", 3),
    ("iron dagger", 1),
    ("p_restore_health_s", 2),
    ("common_shirt_01", 1),
];

/// After `inventory::add` (the item records) and `controls::add` (the inventory action).
/// `open_at_start`: the dev `--open-ui inventory` flag.
pub fn add(app: &mut App, open_at_start: bool) {
    if !app.world().contains_resource::<ItemRecords>() || !app.world().contains_resource::<Rpg>() {
        return;
    }
    if !app.world().contains_resource::<UiRegistryRes>() {
        return;
    }
    mw_boot_bevy::ui_screens::add(app);
    if open_at_start {
        app.insert_resource(OpenAtStart);
    }
    bind_camera_settings(app);
    app.init_resource::<PcSlots>().init_resource::<CarryMemory>().add_systems(
        Update,
        (
            (open_at_start_once, toggle_inventory, open_containers).chain().before(ScreenSystems::Spawn),
            (host_containers, sync_open, feed_capacity, reload_data, compare_focus, compare_loot, remember).chain().before(ScreenSystems::Sync),
            note_new.before(toggle_inventory),
            centre_inventory.after(ScreenSystems::Spawn),
        ),
    );
    crate::wear_camera::add(app);
    crate::dialogue::trade_screen::add(app);
    crate::item_use::add(app);
    crate::alchemy::add(app);
    crate::alchemy_screen::add(app);
    crate::feel::add(app);
    app.add_plugins(crate::player_options::PlayerOptionsPlugin);
    crate::container_door::add(app);
    crate::rest::add(app);
    crate::self_repair::add(app);
    crate::self_repair_screen::add(app);
    crate::reading::add(app);
    crate::level_up::add(app);
    crate::character_sheet::add(app);
    crate::magic_window::add(app);
    crate::recharge::add(app);
    crate::chargen_screen::add(app);
    crate::place::add(app);
}

/// Registers the inventory tunables and binds them: the camera's to [`InventoryCameraSettings`], the Carry view's cell
/// size to the grids' style.
pub(crate) fn bind_camera_settings(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<InventoryCameraSettings>()
        .init_resource::<StageIdleSettings>()
        .init_resource::<InventoryGridStyle>()
        .register_tunables(INVENTORY_TUNABLES);
    let _ = app.add_tunable(&sf_ui_inventory::CELL_PX).bind_resource(|s: &mut InventoryGridStyle, v| s.quiet_cell = v);
    let _ = app.add_tunable(&sf_ui_inventory::SCROLL_EASE_S).bind_resource(|s: &mut InventoryGridStyle, v| s.scroll_ease = v);
    let _ = app.add_tunable(&sf_ui_inventory::REPEAT_DELAY_S).bind_resource(|s: &mut InventoryGridStyle, v| s.repeat[0] = v);
    let _ = app.add_tunable(&sf_ui_inventory::REPEAT_INTERVAL_S).bind_resource(|s: &mut InventoryGridStyle, v| s.repeat[1] = v);
    let _ = app.add_tunable(&sf_ui_inventory::DRAG_START_PX).bind_resource(|s: &mut InventoryGridStyle, v| s.drag_start = v);
    let _ = app.add_tunable(&sf_ui_inventory::BODY_SLACK_PX).bind_resource(|s: &mut InventoryGridStyle, v| s.body_slack = v);
    let _ = app.add_tunable(&sf_ui_inventory::BODY_TAKES_GLOW).bind_resource(|s: &mut InventoryCameraSettings, v| s.takes_glow = v);
    let _ = app.add_tunable(&sf_ui_inventory::SLOT_HOVER_S).bind_resource(|s: &mut InventoryGridStyle, v| s.slot_hover = v);
    let _ = app.add_tunable(&sf_ui_inventory::SCROLL_GLIDE_S).bind_resource(|s: &mut InventoryGridStyle, v| s.scroll_glide = v);
    let _ = app
        .add_tunable(&sf_ui_inventory::CAMERA_BLEND_S)
        .bind_resource(|s: &mut InventoryCameraSettings, v| s.blend_s = v);
    let _ = app.add_tunable(&sf_ui_inventory::STAGE_SHOT_SLACK_M).bind_resource(|s: &mut InventoryCameraSettings, v| s.shot_slack_m = v);
    let _ = app.add_tunable(&sf_ui_inventory::STAGE_IDLE).bind_resource(|s: &mut StageIdleSettings, v| s.on = v);
    let _ = app.add_tunable(&sf_ui_inventory::STAGE_IDLE_PACE).bind_resource(|s: &mut StageIdleSettings, v| s.pace = v);
}

/// The stage's shot for the Wear view's focused `slot`: the first `inv.framing` row (its own, then the whole body's) whose
/// bone the body has. `bone` gives a bone's place in body space (x to the body's right, y up, z ahead, metres from the root,
/// `wear_camera::BodyBones`). `None` when no row is left (the caller keeps its last shot).
#[must_use]
pub fn framing_shot(db: &RecordDb, slot: Option<&RecordId>, bone: impl Fn(&str) -> Option<Vec3>) -> Option<StageShot> {
    sf_ui_inventory::framings(db, slot).iter().find_map(|f| shot_of(f, &bone))
}

/// The shot of one row; `None` without its bone.
pub(crate) fn shot_of(f: &sf_ui_inventory::FramingDef, bone: impl Fn(&str) -> Option<Vec3>) -> Option<StageShot> {
    let (offset, aim) = (Vec3::from(f.offset), Vec3::from(f.aim));
    // The body itself, not the point beside it that puts it on the left.
    let (from, shown) = match &f.bone {
        Some(name) => bone(name).map(|at| (at, at))?,
        None => (Vec3::ZERO, Vec3::Y * aim.y),
    };
    Some(StageShot { eye: from + offset, shown, aim: from + aim, fov_deg: f.fov_deg })
}

/// The player's gold, the footer's money.
fn gold(pc: &CharacterRpg) -> i64 {
    i64::try_from(pc.loadout.count(&RecordId::new(crate::inventory::GOLD))).unwrap_or(i64::MAX)
}

// ============================================================ the catalog

/// `name` of an item whose pieces hold `attrs`: a filled soul gem says whose soul it holds (`OpenMW` `mwclass/misc.cpp`
/// `getToolTipInfo`).
pub(crate) fn with_soul(db: &RecordDb, attrs: &Attrs, name: String) -> String {
    let Some(soul) = mw_rpg::soul_of(attrs) else { return name };
    let whose = db.get::<tes3::esp::Creature>(soul).map(|c| c.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(soul.as_str());
    format!("{name} ({whose})")
}

fn name_soul(db: &RecordDb, stack: &ItemStack, info: ItemInfo) -> ItemInfo {
    ItemInfo { name: with_soul(db, &stack.attrs, info.name), ..info }
}

/// Item display data from the records: Morrowind's item classes share name, icon, weight, value.
impl ItemCatalog for ItemRecords {
    fn describe(&self, stack: &ItemStack) -> ItemInfo {
        // The bag's model and keywords: a chest's cells show the same rendered picture from the same side. Without the
        // numbers and the line, which the trade window has no words for.
        let info = ItemInfo { stats: Vec::new(), line: None, ..carry_info(&self.0, &InventoryData::default(), &stack.item) };
        name_soul(&self.0, stack, info)
    }

    fn stats(&self) -> &[StatDef] {
        &[]
    }
}

/// [`ItemInfo`] of `item`: its record's name (the id when it has none), category (a tab of
/// [`tabs`]), weight, value and icon.
pub fn item_info(db: &RecordDb, item: &RecordId) -> ItemInfo {
    macro_rules! find {
        ($($ty:ty => $category:expr),* $(,)?) => {
            $(if let Some(r) = db.get::<$ty>(item) {
                return info(item, &r.name, &r.icon, $category, r.data.weight, i64::from(r.data.value));
            })*
        };
    }
    let misc = if mw_rpg::gem_capacity(db, item).is_some() { "soul_gem" } else { "misc" };
    find!(
        Weapon => "weapon", Armor => "armor", Clothing => "clothing", Alchemy => "potion", Ingredient => "ingredient",
        Book => "book", MiscItem => misc, Apparatus => "apparatus", Lockpick => "lockpick", Probe => "probe",
        RepairItem => "repair", Light => "light",
    );
    info(item, "", "", "misc", 0.0, 0)
}

fn info(item: &RecordId, name: &str, icon: &str, category: &str, weight: f32, value: i64) -> ItemInfo {
    let name = name.trim();
    ItemInfo {
        name: if name.is_empty() { item.as_str().to_owned() } else { name.to_owned() },
        category: RecordId::new(category),
        rank: 0,
        line: None,
        feel: None,
        fits: Vec::new(),
        weight,
        value,
        icon: icon_path(icon),
        model: None,
        keywords: Vec::new(),
        stats: Vec::new(),
        owner: None,
    }
}

/// The VFS image of a record's icon field (`m\misc_com_bottle_01.tga` -> the BSA's
/// `icons/m/misc_com_bottle_01.dds`), through the UI content asset source.
pub fn icon_path(icon: &str) -> Option<String> {
    let icon = icon.trim().trim_matches('\0');
    if icon.is_empty() {
        return None;
    }
    let path = icon.replace('\\', "/").to_ascii_lowercase();
    let stem = path.rsplit_once('.').map_or(path.as_str(), |(stem, _)| stem);
    Some(format!("sf_ui_content://icons/{stem}.dds"))
}

/// The inventory records of `db` (`inv.*`: tabs, categories, sorts, stats), the tabs' GMST ids replaced by the install's
/// words (a Fluent key stays one: the screen looks it up).
pub fn inventory_data(db: &RecordDb) -> InventoryData {
    let mut data = InventoryData::from_db(db);
    for tab in &mut data.tabs {
        tab.label = gmst_text(db, &tab.label, &tab.label);
    }
    data
}

/// The tabs of the container and trade windows: the inventory's, without those of worn items.
pub fn tabs(db: &RecordDb) -> Vec<InventoryTab> {
    let mut tabs = inventory_data(db).tabs;
    tabs.retain(|t| !t.equipped_only);
    tabs
}

/// The Carry view's catalog: [`item_info`] with the category's rank, the one line of text and the numbers the
/// `inv.stat` rows name (the bag and a container's two panes). The trade window keeps the plain one; what an item's magic does is added to both
/// ([`ItemMagic::over`]).
pub struct CarryCatalog<'a> {
    pub db: &'a RecordDb,
    pub data: &'a InventoryData,
    /// What fits which slot; without it nothing is offered to wear.
    pub equip: Option<&'a mw_rpg::MwEquipRules>,
}

impl ItemCatalog for CarryCatalog<'_> {
    fn describe(&self, stack: &ItemStack) -> ItemInfo {
        let mut info = name_soul(self.db, stack, carry_info(self.db, self.data, &stack.item));
        info.fits = self.equip.map(|e| e.slots_of(&stack.item)).unwrap_or_default();
        if let Some(max) = condition_max(self.db, &stack.item) {
            // The condition as a share of its best, so a dagger and a cuirass read alike.
            let share = f64::from(mw_rpg::item_health(&stack.attrs, max)) * 100.0 / f64::from(max);
            info.stats.push((RecordId::new("condition"), share.round()));
        }
        info
    }

    fn stats(&self) -> &[StatDef] {
        &self.data.stats
    }
}

/// The best condition of a weapon or an armour (its record's health); `None` for what does not wear down.
fn condition_max(db: &RecordDb, item: &RecordId) -> Option<i32> {
    let health = db.get::<Weapon>(item).map(|w| i32::from(w.data.health))
        .or_else(|| db.get::<Armor>(item).map(|a| i32::try_from(a.data.health).unwrap_or(i32::MAX)))?;
    (health > 0).then_some(health)
}

/// [`ItemInfo`] of `item` for the Carry view. Its keywords, for the `inv.icon_rule` rows, are the record's own types: a weapon's
/// skill and type ("longblade", "longbladetwoclose"), an armour's part and weight class ("cuirass", "heavy"), a garment's part
/// ("ring"). Its line is in the install's own words (GMSTs): a weapon's skill and hands, an
/// armour's weight class, a potion's effects; nothing else has one yet.
pub fn carry_info(db: &RecordDb, data: &InventoryData, item: &RecordId) -> ItemInfo {
    let mut info = item_info(db, item);
    info.rank = data.category(&info.category).map_or(0, |c| c.rank);
    info.model = crate::item_pictures::model(db, item);
    if let Some(w) = db.get::<Weapon>(item) {
        let d = &w.data;
        let best = d.chop_max.max(d.slash_max).max(d.thrust_max);
        info.stats.push((RecordId::new("damage"), f64::from(best)));
        let skill = format!("{:?}", held::weapon_skill(d.weapon_type));
        info.keywords = vec![RecordId::new(&skill), RecordId::new(&format!("{:?}", d.weapon_type))];
        info.feel = Some(RecordId::new(&format!("{}.{skill}", info.category)));
        let skill = mw_rpg::checks::stat_name(db, &skill).unwrap_or(skill);
        let hands = if held::is_ammo(d.weapon_type) {
            None
        } else if held::two_handed(d.weapon_type) {
            Some(gmst_text(db, "sTwoHanded", "Two-handed"))
        } else {
            Some(gmst_text(db, "sOneHanded", "One-handed"))
        };
        info.line = Some(hands.map_or(skill.clone(), |h| format!("{skill}, {h}")));
    } else if let Some(a) = db.get::<Armor>(item) {
        info.stats.push((RecordId::new("armor"), f64::from(a.data.armor_rating)));
        let class = equip::EquipRules::from_db(db).weight_class(a);
        info.feel = Some(RecordId::new(&format!("{}.{class:?}", info.category)));
        let (gmst, fallback) = match class {
            WeightClass::Light => ("sLight", "Light"),
            WeightClass::Medium => ("sMedium", "Medium"),
            WeightClass::Heavy => ("sHeavy", "Heavy"),
        };
        info.line = Some(gmst_text(db, gmst, fallback));
        info.keywords = vec![RecordId::new(&format!("{:?}", a.data.armor_type)), RecordId::new(&format!("{class:?}"))];
    } else if let Some(c) = db.get::<Clothing>(item) {
        info.keywords = vec![RecordId::new(&format!("{:?}", c.data.clothing_type))];
    } else if let Some(p) = db.get::<Alchemy>(item) {
        let mut names: Vec<String> = Vec::new();
        for effect in &p.effects {
            let label = usize::try_from(effect.magic_effect as i16).ok().and_then(mw_effects::effect_label);
            let Some(label) = label else { continue };
            let name = gmst_text(db, label, label);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        info.line = (!names.is_empty()).then(|| names.join(", "));
    }
    info
}

/// The Carry view's model over the player's loadout, with what was picked up since marked new.
fn carry_screen(
    db: &RecordDb,
    slots: &SlotTable,
    pc: &CharacterRpg,
    memory: &CarryMemory,
    equip: Option<&mw_rpg::MwEquipRules>,
    magic: &ItemMagic,
) -> InventoryScreen {
    let data = inventory_data(db);
    let mut view = InventoryView::new(Holder::Player(PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
    view.sync(&pc.loadout, slots, &magic.over(&CarryCatalog { db, data: &data, equip }));
    view.set_new(memory.new.clone());
    if let Some(tab) = view.tabs().iter().position(|t| Some(&t.id) == memory.tab.as_ref()) {
        view.set_tab(tab);
    }
    let mut screen = InventoryScreen::new(view).with_layout(InventoryLayout::Carry).with_data(data, memory.sort);
    screen.money = gold(pc);
    if let Some(slot) = &memory.slot {
        screen.focus_wear_slot(slot);
    }
    if memory.wear {
        screen.switch_view();
    }
    screen
}

/// The player's inventory view, synced with `pc`'s loadout, whose stacks `items` describes.
pub fn player_view(db: &RecordDb, items: &dyn ItemCatalog, slots: &SlotTable, pc: &CharacterRpg) -> InventoryView {
    let mut view = InventoryView::new(Holder::Player(PlayerId::HOST), tabs(db), 1.0, 1.0);
    view.sync(&pc.loadout, slots, items);
    view
}

/// A container's view (the same tabs, no carry limit), synced with its `store`, whose stacks `items` describes.
pub fn container_view(db: &RecordDb, items: &dyn ItemCatalog, slots: &SlotTable, key: ActorKey, store: &CharacterRpg) -> InventoryView {
    let mut view = InventoryView::new(Holder::Actor(key), tabs(db), 1.0, 1.0);
    view.sync(&store.loadout, slots, items);
    view
}

/// The container window's title: the CONT record's name (`OpenMW` `ContainerWindow::setPtr`:
/// `getClass().getName`), the id when it has none.
pub fn container_title(db: &RecordDb, record: &RecordId) -> String {
    // A container's name, or a searched body's (`body_loot.rs`); one placed by a list has the name of what the list shows.
    let picked = db.get::<tes3::esp::LeveledCreature>(record).and_then(|_| mw_actors::leveled_pick(db, record));
    let record = picked.as_ref().map_or(record, |(_, id)| id);
    let name = db
        .get::<Container>(record)
        .map(|c| c.name.clone())
        .or_else(|| db.get::<tes3::esp::Npc>(record).map(|n| n.name.clone()))
        .or_else(|| db.get::<tes3::esp::Creature>(record).map(|c| c.name.clone()))
        .map(|n| n.trim().trim_matches('\0').to_owned())
        .unwrap_or_default();
    if name.is_empty() { record.as_str().to_owned() } else { name }
}

// ============================================================ the app glue

/// What the Carry view remembers between openings (this session only; not saved).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CarryMemory {
    tab: Option<RecordId>,
    sort: usize,
    /// The Wear view showed last, on this slot.
    wear: bool,
    slot: Option<RecordId>,
    /// Items picked up and not looked at since.
    new: HashSet<RecordId>,
}

/// The records the screen reads: the live ones after a saved file in a dev build.
#[derive(SystemParam)]
pub struct CarryRecords<'w> {
    records: Res<'w, ItemRecords>,
    live: Option<Res<'w, LiveRecords>>,
    equip: Option<Res<'w, crate::item_use::PcEquip>>,
    tunables: Option<Res<'w, sf_tunables_bevy::Tunables>>,
}

impl CarryRecords<'_> {
    /// `screen` without the verbs whose switch is off.
    fn offered(&self, mut screen: InventoryScreen) -> InventoryScreen {
        let mut data = inventory_data(self.db());
        offer_switched(&mut data, self.tunables.as_deref());
        screen.set_data(data);
        screen
    }

    fn equip(&self) -> Option<&mw_rpg::MwEquipRules> {
        self.equip.as_ref().map(|e| &e.0)
    }

    pub(crate) fn db(&self) -> &RecordDb {
        self.live.as_ref().map_or(&*self.records.0, |l| &*l.0)
    }
}

/// Takes out the verbs whose switch is off ([`sf_ui_inventory::VerbRow::needs`]); an unknown switch is off.
fn offer_switched(data: &mut InventoryData, tunables: Option<&sf_tunables_bevy::Tunables>) {
    data.offer(|name| tunables.is_some_and(|t| t.id(name).is_some_and(|id| matches!(t.get(id), sf_tunables_bevy::Value::Bool(true)))));
}

fn open(commands: &mut Commands, stack: &mut ScreenStackRes, registry: &UiRegistryRes, screen: InventoryScreen) {
    commands.spawn((UiScreenRoot(SCREEN.into()), screen));
    if let Err(e) = stack.0.push(&registry.0, SCREEN) {
        warn!("inventory: {e:?}");
    }
}

/// What the player picks up is marked new until they look at it.
pub fn note_new(mut taken: MessageReader<ItemsTaken>, mut memory: ResMut<CarryMemory>) {
    for t in taken.read().filter(|t| t.player == PlayerId::HOST) {
        memory.new.insert(t.item.clone());
    }
}

/// The open Carry view's tab, sort and looked-at items, for the next opening.
pub fn remember(screens: Query<&InventoryScreen, Changed<InventoryScreen>>, mut memory: ResMut<CarryMemory>) {
    for screen in screens.iter().filter(|s| s.layout != InventoryLayout::Window) {
        let now = CarryMemory {
            tab: Some(screen.view.tabs()[screen.view.tab()].id.clone()),
            sort: screen.sort(),
            wear: screen.layout == InventoryLayout::Wear,
            slot: screen.wear_slot().cloned(),
            new: screen.view.new_items().clone(),
        };
        if *memory != now {
            *memory = now;
        }
    }
}

/// Compares the focused item with what it would displace: on a new focus, and when the player's items or gear change.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn compare_focus(
    mut events: MessageReader<InventoryEvent>,
    rpg: Res<Rpg>,
    records: CarryRecords,
    equip: Option<Res<crate::item_use::PcEquip>>,
    mut screens: Query<&mut InventoryScreen>,
) {
    let focused = events.read().filter(|e| matches!(e.intent, InventoryIntent::Focused(_))).count() > 0;
    let Some(equip) = equip.filter(|_| focused || rpg.is_changed()) else { return };
    for mut screen in screens.iter_mut().filter(|s| s.layout != InventoryLayout::Window) {
        let catalog = CarryCatalog { db: records.db(), data: &screen.data, equip: None };
        let loadout = &rpg.state.pc.loadout;
        // The Wear view compares with what its slot wears: the other hand's ring is another matter.
        // (In the "All" entry, the slot the focused item goes to.)
        let slot = (screen.layout == InventoryLayout::Wear).then(|| screen.wear_target()).flatten();
        let slot = slot.and_then(|s| mw_rpg::slot_table().id(s.as_str()));
        let compare = screen.focused().and_then(|s| {
            let here = slot.and_then(|slot| equip.0.in_slot(&loadout.inventory().get(s)?.item, slot));
            match &here {
                Some(rules) => screen.view.compare(s, loadout, rules, &catalog),
                None => screen.view.compare(s, loadout, &equip.0, &catalog),
            }
        });
        if screen.compare != compare {
            screen.compare = compare;
        }
    }
}

/// Compares the focused item of an open container, on either side, with what the player wears: as [`compare_focus`].
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn compare_loot(
    mut events: MessageReader<ContainerEvent>,
    rpg: Res<Rpg>,
    records: CarryRecords,
    mut screens: Query<(&mut ContainerScreen, &OpenContainer)>,
) {
    let focused = events.read().filter(|e| matches!(e.intent, ContainerIntent::Focused { .. })).count() > 0;
    let Some(equip) = records.equip().filter(|_| focused || rpg.is_changed()) else { return };
    let worn = &rpg.state.pc.loadout;
    for (mut screen, open) in &mut screens {
        let catalog = CarryCatalog { db: records.db(), data: &screen.data, equip: None };
        let (side, stack) = screen.focused();
        let from = match side {
            ContainerSide::Container => rpg.state.inventories.get(&open.key).map(|store| &store.loadout),
            ContainerSide::Player => Some(worn),
        };
        let compare = stack.zip(from).and_then(|(s, from)| screen.view(side).compare_with(s, from, &screen.player, worn, equip, &catalog));
        if screen.compare != compare {
            screen.compare = compare;
        }
    }
}

/// A saved record file: the open Carry view and an open container take the new tabs, categories, sorts and item texts.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn reload_data(
    live: Option<Res<LiveRecords>>,
    rpg: Res<Rpg>,
    slots: Res<PcSlots>,
    equip: Option<Res<crate::item_use::PcEquip>>,
    tunables: Option<Res<sf_tunables_bevy::Tunables>>,
    magic: ItemMagic,
    mut screens: Query<&mut InventoryScreen>,
    mut containers: Query<(&mut ContainerScreen, &OpenContainer)>,
) {
    let Some(live) = live.filter(DetectChanges::is_changed) else { return };
    for (mut screen, open) in &mut containers {
        let data = inventory_data(&live.0);
        let catalog = CarryCatalog { db: &live.0, data: &data, equip: None };
        screen.player.refresh(&rpg.state.pc.loadout, &slots.0, &magic.over(&catalog));
        if let Some(store) = rpg.state.inventories.get(&open.key) {
            screen.container.refresh(&store.loadout, &slots.0, &magic.over(&catalog));
        }
        screen.data = data;
    }
    for mut screen in screens.iter_mut().filter(|s| s.layout != InventoryLayout::Window) {
        let mut data = inventory_data(&live.0);
        offer_switched(&mut data, tunables.as_deref());
        let catalog = CarryCatalog { db: &live.0, data: &data, equip: equip.as_ref().map(|e| &e.0) };
        screen.view.refresh(&rpg.state.pc.loadout, &slots.0, &magic.over(&catalog));
        screen.set_data(data);
    }
}

/// The inventory action opens the screen when no other menu is open and closes it when it is.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn toggle_inventory(
    mut commands: Commands,
    actions: Query<&ActionEvents, With<Action<InventoryAction>>>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    records: CarryRecords,
    slots: Res<PcSlots>,
    rpg: Res<Rpg>,
    memory: Res<CarryMemory>,
    magic: ItemMagic,
) {
    if !inventory_pressed(&actions) {
        return;
    }
    if stack.0.is_open(SCREEN) {
        stack.0.close(SCREEN);
    } else if stack.0.top(Layer::Menu).is_none() {
        open(&mut commands, &mut stack, &registry, records.offered(carry_screen(records.db(), &slots.0, &rpg.state.pc, &memory, records.equip(), &magic)));
    }
}

/// Dev `--open-ui inventory` (scaffold [`OpenAtStart`]).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn open_at_start_once(
    mut commands: Commands,
    flag: Option<Res<OpenAtStart>>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    records: CarryRecords,
    slots: Res<PcSlots>,
    memory: Res<CarryMemory>,
    magic: ItemMagic,
    mut rpg: ResMut<Rpg>,
) {
    if flag.is_none() {
        return;
    }
    commands.remove_resource::<OpenAtStart>();
    for (item, count) in DEV_SAMPLE_ITEMS {
        let holder = Holder::Player(PlayerId::HOST);
        let _ = rpg.state.pc.apply(RpgCommand::AddItem { holder, item: RecordId::new(item), count, attrs: Attrs::new() });
    }
    open(&mut commands, &mut stack, &registry, records.offered(carry_screen(records.db(), &slots.0, &rpg.state.pc, &memory, records.equip(), &magic)));
}

/// Open screens follow the RPG state (a dialogue result, a take, a container move): the
/// inventory and both container panes; unchanged stacks keep their rows until a switch changes what their magic does.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn sync_open(
    rpg: Res<Rpg>,
    records: Res<ItemRecords>,
    live: Option<Res<LiveRecords>>,
    slots: Res<PcSlots>,
    equip: Option<Res<crate::item_use::PcEquip>>,
    magic: ItemMagic,
    mut screens: Query<&mut InventoryScreen>,
    mut containers: Query<(&mut ContainerScreen, &OpenContainer)>,
) {
    let switched = magic.switched();
    if !rpg.is_changed() && !switched {
        return;
    }
    let sync = if switched { InventoryView::refresh } else { InventoryView::sync };
    let db = live.as_ref().map_or(&*records.0, |l| &*l.0);
    for mut screen in &mut screens {
        let screen = &mut *screen;
        let catalog = CarryCatalog { db, data: &screen.data, equip: equip.as_ref().map(|e| &e.0) };
        sync(&mut screen.view, &rpg.state.pc.loadout, &slots.0, &magic.over(&catalog));
        screen.money = gold(&rpg.state.pc);
    }
    for (mut screen, open) in &mut containers {
        let screen = &mut *screen;
        let catalog = CarryCatalog { db, data: &screen.data, equip: None };
        let items = magic.over(&catalog);
        sync(&mut screen.player, &rpg.state.pc.loadout, &slots.0, &items);
        if let Some(store) = rpg.state.inventories.get(&open.key) {
            sync(&mut screen.container, &store.loadout, &slots.0, &items);
        }
    }
}

/// The load bar's limit (INV7): the host player's carry capacity (`Role::CarryCapacity`) on the open Carry / Wear
/// screen and on a container's player pane; no sheet or no role leaves the bar hidden (the number alone).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn feed_capacity(
    table: Option<Res<sf_stats_bevy::StatTableRes>>,
    players: Query<(&mw_game_core::player::PlayerCharacter, &sf_stats_bevy::Stats)>,
    mut screens: Query<&mut InventoryScreen>,
    mut containers: Query<&mut ContainerScreen>,
) {
    let capacity = table.and_then(|t| {
        let (_, stats) = players.iter().find(|(p, _)| p.key == mw_game_core::player::HOST_KEY)?;
        let view = stats.view(&t.0);
        Some(f64::from(view.modified(view.role(sf_stats_bevy::sf_stats::Role::CarryCapacity)?)))
    });
    for mut screen in &mut screens {
        if screen.view.encumbrance().capacity != capacity {
            screen.view.set_capacity(capacity);
        }
    }
    for mut screen in &mut containers {
        if screen.player.encumbrance().capacity != capacity {
            screen.player.set_capacity(capacity);
        }
    }
}

/// The windows [`centre_inventory`] centres (the trade window too: `dialogue/trade_screen.rs`).
type CentredWindow = Or<(With<InventoryScreen>, With<TradeScreen>)>;

/// Centres the window once the stock screen gave its root the panel `Node` (it replaces the
/// spawn's): absolute at the middle, offset by half the panel's fixed size.
fn centre_inventory(mut roots: Query<&mut Node, (CentredWindow, Changed<Node>)>) {
    for mut node in &mut roots {
        if node.position_type == PositionType::Absolute {
            continue;
        }
        let half = |v: Val| match v {
            Val::Px(px) => Val::Px(-px / 2.0),
            _ => Val::Px(0.0),
        };
        node.margin = UiRect { left: half(node.width), top: half(node.height), ..Default::default() };
        node.position_type = PositionType::Absolute;
        node.left = percent(50);
        node.top = percent(50);
    }
}

/// The host opened a container for this player ([`ContainerOpened`]): the container window
/// over its store and the player's loadout, when no other menu is open.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn open_containers(
    mut commands: Commands,
    mut opened: MessageReader<ContainerOpened>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    records: CarryRecords,
    slots: Res<PcSlots>,
    rpg: Res<Rpg>,
    magic: ItemMagic,
) {
    for o in opened.read().filter(|o| o.player == PlayerId::HOST) {
        if stack.0.top(Layer::Menu).is_some() {
            info!("open {}: another menu is open", o.record);
            continue;
        }
        let key = ActorKey(o.target.0);
        let Some(store) = rpg.state.inventories.get(&key) else {
            warn!("open {}: no store {:032x}", o.record, key.0);
            continue;
        };
        let db = records.db();
        let data = inventory_data(db);
        let catalog = CarryCatalog { db, data: &data, equip: None };
        let mut contents = container_view(db, &magic.over(&catalog), &slots.0, key, store);
        // Contents / limit where the player can put something in.
        contents.set_capacity(store_limit(db, &o.record).filter(|_| !is_organic(db, &o.record)).map(f64::from));
        let bag = player_view(db, &magic.over(&catalog), &slots.0, &rpg.state.pc);
        let screen = ContainerScreen::new(contents, bag)
            .with_title(container_title(db, &o.record))
            .with_data(data);
        let source = TakenSource::of_store(db, key, &o.record);
        let open = OpenContainer { key, record: o.record.clone(), source };
        commands.spawn((UiScreenRoot(CONTAINER_SCREEN.into()), screen, open));
        if let Err(e) = stack.0.push(&registry.0, CONTAINER_SCREEN) {
            warn!("container: {e:?}");
        }
    }
}

/// Host side of the container window: applies its Move / Take all intents to the RPG state
/// (holders checked against the window's container and the player); [`sync_open`] re-syncs
/// both panes. Take all closes the window (`OpenMW` `ContainerWindow::onTakeAllButtonClicked`).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn host_containers(
    mut events: MessageReader<ContainerEvent>,
    windows: Query<&OpenContainer>,
    records: Res<ItemRecords>,
    mut rpg: ResMut<Rpg>,
    mut screens: ResMut<ScreenStackRes>,
    sheets: DialogueSheets,
    mut taken: MessageWriter<ItemsTaken>,
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {
    for event in events.read() {
        let Ok(open) = windows.get(event.screen) else { continue };
        let (store, pc) = (Holder::Actor(open.key), Holder::Player(PlayerId::HOST));
        let source = open.source;
        match event.intent {
            ContainerIntent::Move { from, to, stack, count } => {
                if (from, to) != (store, pc) && (from, to) != (pc, store) {
                    warn!("container {}: move between {from:?} and {to:?} refused", open.record);
                } else if to == store
                    && let Err(why) = can_store(&rpg.state, &records.0, open.key, &open.record, stack, count)
                {
                    info!("container {}: refuses {count} of {stack:?} ({why:?})", open.record);
                    if let Some(toasts) = &mut toasts {
                        toasts.push(why.text(&records.0));
                    }
                } else if let Some((item, n)) = move_stack(&mut rpg.state, from, to, stack, count) {
                    info!("container {}: moved {n} {item} to {to:?}", open.record);
                    if to == pc {
                        taken.write(ItemsTaken { player: PlayerId::HOST, from: source, item, count: n });
                    }
                }
            }
            ContainerIntent::TakeAll { from, to } => {
                if (from, to) != (store, pc) {
                    warn!("container {}: take all from {from:?} to {to:?} refused", open.record);
                    continue;
                }
                let all = take_all(&mut rpg.state, &records.0, PlayerId::HOST, open.key, &open.record, player_level(&sheets));
                info!("container {}: took all {all:?}", open.record);
                for (item, count) in all {
                    taken.write(ItemsTaken { player: PlayerId::HOST, from: source, item, count });
                }
                screens.0.close(CONTAINER_SCREEN);
            }
            // `compare_loot` answers.
            ContainerIntent::Focused { .. } => {}
        }
    }
}

#[cfg(test)]
#[path = "item_magic_tests.rs"]
pub(crate) mod item_magic_tests;

#[cfg(test)]
pub(crate) mod tests {
    //! Real data (skips without a Morrowind install): taking the Census office barrel puts
    //! Fargoth's ring in the inventory screen's view-model under its display name and icon.
    use std::sync::Arc;

    use mw_install::MorrowindInstall;
    use sf_rpg::ActorKey;

    use super::*;

    /// Every equipment slot has its row in the Wear view, and no row names a slot the game doesn't have.
    #[test]
    fn every_slot_has_a_layout_row() {
        let mut db = RecordDb::new();
        sf_ui_inventory::register_kinds(&mut db).unwrap();
        let base = db.add_source("t", &[]);
        for file in [
            include_str!("../../../../superfargoth/base/framework/records/inventory.ron"),
            include_str!("../../../base/records/inventory.ron"),
        ] {
            let out = sf_records::apply_record_file(&mut db, base, file, sf_records::RecordFormat::Ron).unwrap();
            assert!(out.errors.is_empty(), "{:?}", out.errors);
        }
        // The "All" entry is not a slot of the table.
        let rows: Vec<_> = InventoryData::from_db(&db).slots.into_iter().filter(|(_, l)| !l.all).collect();
        let table = mw_rpg::slot_table();
        assert!(rows.iter().all(|(id, _)| table.id(id.as_str()).is_some()), "{rows:?}");
        assert_eq!(rows.len(), (0..=u8::MAX).filter(|i| table.name(sf_rpg::SlotId(*i)).is_some()).count());
    }

    use crate::inventory::take_all;

    /// U-P4: the inventory, container and journal pause the world while open (`OpenMW` pauses in
    /// every GUI mode, `scripts/omw/ui.lua:14-17` @ 4e718b5; Skyrim, Witcher 3, Cyberpunk in their
    /// inventories); the dialogue keeps it running (BG-49 closes it on walk-away), as do message boxes.
    /// The character screen's camera tunables reach the request: an override of the blend time or the clearance
    /// changes what the camera is asked for, and the rows come out in `order`.
    #[test]
    fn the_camera_tunables_change_the_framing_request() {
        use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
        let mut db = RecordDb::new();
        sf_ui_inventory::register_kinds(&mut db).unwrap();
        let base = db.add_source("t", &[]);
        let rows = r#"
[[define]]
kind = "inv.framing"
id = "b"
value = { offset = [0.0, 1.0, 1.0], aim = [0.0, 1.0, 0.0], fov_deg = 30.0, order = 2 }
[[define]]
kind = "inv.framing"
id = "c"
value = { slots = ["hat"], bone = "top", offset = [0.0, 0.1, 0.8], aim = [-0.3, 0.0, 0.0], fov_deg = 35.0 }
[[define]]
kind = "inv.framing"
id = "a"
value = { offset = [0.0, 1.5, 3.0], aim = [-0.9, 1.0, 0.0], fov_deg = 40.0, order = 1 }
"#;
        let out = sf_records::apply_record_file(&mut db, base, rows, sf_records::RecordFormat::Toml).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);

        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        bind_camera_settings(&mut app);
        app.update();
        let cell = |app: &App| app.world().resource::<InventoryGridStyle>().quiet_cell;
        assert!((cell(&app) - 84.0).abs() < 1e-6);
        let no_bones = |_: &str| None;
        assert!((app.world().resource::<InventoryCameraSettings>().blend_s - 0.45).abs() < 1e-6);
        let first = framing_shot(&db, None, no_bones).expect("two framings");
        assert!((first.fov_deg - 40.0).abs() < 1e-6, "lowest order first");
        // A slot's shot is aimed at its bone where the body has it now; a body without the bone shows the whole of it.
        let hat = RecordId::new("hat");
        let top = framing_shot(&db, Some(&hat), |b| (b == "top").then_some(Vec3::new(0.1, 1.7, 0.2))).unwrap();
        assert!((top.shown - Vec3::new(0.1, 1.7, 0.2)).length() < 1e-6);
        assert!((top.eye - Vec3::new(0.1, 1.8, 1.0)).length() < 1e-6, "{top:?}");
        assert_eq!(framing_shot(&db, Some(&hat), no_bones), Some(first), "a missing bone falls to the next row");

        let blend = app.world().resource::<Tunables>().id_of(&sf_ui_inventory::CAMERA_BLEND_S).unwrap();
        let mut t = app.world_mut().resource_mut::<Tunables>();
        t.write(blend, 0.8_f32, SetBy::Console).unwrap();
        let size = t.id_of(&sf_ui_inventory::CELL_PX).unwrap();
        t.write(size, 120.0_f32, SetBy::Console).unwrap();
        app.update();
        assert!((cell(&app) - 120.0).abs() < 1e-6, "the Carry view's cells follow their tunable");
        assert!((app.world().resource::<InventoryCameraSettings>().blend_s - 0.8).abs() < 1e-6);
    }

    /// The game's own inventory rows on top of `db`.
    pub(crate) fn shipped_rows(db: &mut RecordDb) {
        sf_ui_inventory::register_kinds(db).unwrap();
        let base = db.add_source("framework", &[]);
        let text = include_str!("../../../../superfargoth/base/framework/records/inventory.ron");
        sf_records::apply_record_file(db, base, text, sf_records::RecordFormat::Ron).unwrap();
        let base = db.add_source("bevyrrowind", &[base]);
        let text = mw_base::GAME.text("records/inventory.ron");
        let out = sf_records::apply_record_file(db, base, &text, sf_records::RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
    }

    /// Every category an item can have is in the rows and in a tab, with its icon; every headline is a declared stat.
    #[test]
    fn every_item_category_has_its_row_and_its_tab() {
        let mut db = RecordDb::new();
        shipped_rows(&mut db);
        let data = inventory_data(&db);
        for category in [
            "weapon", "armor", "clothing", "potion", "ingredient", "book", "misc", "apparatus", "lockpick", "probe", "repair", "light", "soul_gem",
        ] {
            let id = RecordId::new(category);
            assert!(data.category(&id).is_some(), "{category} has a row");
            assert!(data.tabs.iter().any(|t| t.categories.contains(&id)), "{category} is in a tab");
        }
        assert!(data.tabs.iter().all(|t| t.icon.is_some()));
        for stat in data.categories.iter().filter_map(|(_, c)| c.headline.as_ref()) {
            assert!(data.stats.iter().any(|s| s.id == *stat), "{stat:?} is a stat");
        }
    }

    /// The open screen end to end without its widgets: a picked-up item is new, the focused one is compared with the worn
    /// one, and the tab, the sort and what was looked at are there at the next opening.
    #[test]
    fn adding_an_item_to_the_bag_changes_the_players_load() {
        use mw_game_core::player::{HOST_KEY, PlayerCharacter};
        use sf_stats_bevy::sf_stats::{ApplyCtx, Cause, CauseKind, Inputs, Role, Settle, Sheet, StatDef, StatIdx, StatKind, StatOp, StatOwner, StatTable, TestModel};
        use sf_stats_bevy::{StatTableRes, Stats};
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let source = db.add_source("t", &[]);
        let mut w = Weapon { id: "axe".into(), name: "axe".into(), ..Default::default() };
        w.data.weight = 12.0;
        db.define(source, RecordId::new("axe"), w).unwrap();
        let db = Arc::new(db);
        let mut rpg = Rpg::new(db.clone()).unwrap();
        rpg.state.pc.loadout.add(RecordId::new("axe"), 1, Attrs::new()).unwrap();
        // A sheet whose carry capacity is a plain value: 50.
        let def = StatDef { key: "capacity".into(), kind: StatKind::Value { min: 0.0, cap: None }, group: "t".into(), public: false, label: String::new() };
        let table = StatTable::new(vec![def], &[(Role::CarryCapacity, "capacity".into())]).unwrap();
        let (rules, inputs, owner) = (TestModel::default().rules(), Inputs::default(), StatOwner::Player(HOST_KEY));
        let mut sheet = Sheet::new(&table);
        let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs: &inputs };
        assert_eq!(sf_stats_bevy::sf_stats::apply(&table, &rules, &mut sheet, &[StatOp::SetBase { stat: StatIdx(0), value: 50.0 }], &ctx, &mut Vec::new()), 0);
        sheet.settle(&table, &rules, &inputs, Settle::NewCharacter);

        let mut app = App::new();
        app.insert_resource(rpg)
            .insert_resource(ItemRecords(db.clone()))
            .insert_resource(StatTableRes(Arc::new(table)))
            .add_systems(Update, (crate::stats::feed_carried, feed_capacity));
        let player = app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, Stats::new(owner, sheet, inputs))).id();
        let view = InventoryView::new(Holder::Player(PlayerId::HOST), Vec::new(), 1.0, 1.0);
        let screen = app.world_mut().spawn(InventoryScreen::new(view)).id();
        app.update();
        let carried = |app: &App| app.world().get::<Stats>(player).unwrap().inputs.carried;
        assert!((carried(&app) - 12.0).abs() < 1e-3, "one axe");
        assert_eq!(app.world().get::<InventoryScreen>(screen).unwrap().view.encumbrance().capacity, Some(50.0), "the bar's limit");
        app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new("axe"), 1, Attrs::new()).unwrap();
        app.update();
        assert!((carried(&app) - 24.0).abs() < 1e-3, "a second axe weighs on the load");
    }

    #[test]
    fn the_carry_view_marks_compares_and_remembers() {
        use bevy_ecs::system::RunSystemOnce;
        use sf_rpg::StackId;
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        shipped_rows(&mut db);
        let source = db.add_source("t", &[]);
        for (id, slash) in [("club", 5), ("axe", 9)] {
            let mut w = Weapon { id: id.into(), name: id.into(), ..Default::default() };
            w.data.slash_max = slash;
            db.define(source, RecordId::new(id), w).unwrap();
        }
        let db = Arc::new(db);
        let mut rpg = Rpg::new(db.clone()).unwrap();
        let mut add = |item: &str| rpg.state.pc.loadout.add(RecordId::new(item), 1, Attrs::new()).unwrap();
        add("club");
        add("axe");
        let rules = mw_rpg::MwEquipRules::from_records(&db);
        let stack = |rpg: &Rpg, item: &str| -> StackId {
            rpg.state.pc.loadout.inventory().stacks().iter().find(|s| s.item.as_str() == item).unwrap().id
        };
        let (club, axe) = (stack(&rpg, "club"), stack(&rpg, "axe"));
        rules.equip(&mut rpg.state.pc.loadout, club).unwrap();

        let mut app = App::new();
        app.add_message::<ItemsTaken>()
            .add_message::<InventoryEvent>()
            .insert_resource(rpg)
            .insert_resource(ItemRecords(db.clone()))
            .insert_resource(crate::item_use::PcEquip(rules))
            .init_resource::<PcSlots>()
            .init_resource::<CarryMemory>()
            .add_systems(Update, (note_new, sync_open, compare_focus, remember).chain());
        let from = TakenSource::Holder(Holder::Actor(ActorKey(1)));
        app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from, item: RecordId::new("axe"), count: 1 });
        app.update();

        let open = |app: &mut App| {
            let db = db.clone();
            let carry = move |rpg: Res<Rpg>, memory: Res<CarryMemory>, magic: ItemMagic| carry_screen(&db, &PcSlots::default().0, &rpg.state.pc, &memory, None, &magic);
            app.world_mut().run_system_once(carry).unwrap()
        };
        let screen = open(&mut app);
        assert!(screen.view.is_new(axe) && !screen.view.is_new(club));
        let row = screen.view.row(axe).unwrap();
        assert_eq!(row.info.stat("damage"), Some(9.0));
        assert!(row.info.line.as_ref().is_some_and(|l| l.contains("One-handed") || l.contains("Two-handed")), "{:?}", row.info.line);
        let id = app.world_mut().spawn(screen).id();
        {
            let mut screen = app.world_mut().get_mut::<InventoryScreen>(id).unwrap();
            screen.view.set_tab(1);
            screen.view.set_focus(Some(axe));
            assert!(screen.view.seen(axe));
        }
        app.world_mut().write_message(InventoryEvent { screen: id, intent: InventoryIntent::Focused(Some(axe)) });
        app.update();
        let compare = app.world().get::<InventoryScreen>(id).unwrap().compare.clone().expect("a weapon against the worn one");
        let damage = compare.stats.iter().find(|d| d.stat.as_str() == "damage").unwrap();
        assert!((damage.delta - 4.0).abs() < 1e-6, "{damage:?}");

        let again = open(&mut app);
        assert_eq!(again.view.tab(), 1, "the last tab");
        assert!(!again.view.is_new(axe), "already looked at");
        assert_eq!(again.layout, InventoryLayout::Carry);

        // Closed while dressing the shield's slot: it opens there, and on Carry again once that was the last view.
        let shield = RecordId::new("carried_left");
        {
            let mut screen = app.world_mut().get_mut::<InventoryScreen>(id).unwrap();
            screen.switch_view();
            screen.focus_wear_slot(&shield);
        }
        app.update();
        let again = open(&mut app);
        assert_eq!((again.layout, again.wear_slot()), (InventoryLayout::Wear, Some(&shield)));
        app.world_mut().get_mut::<InventoryScreen>(id).unwrap().switch_view();
        app.update();
        let again = open(&mut app);
        assert_eq!((again.layout, again.wear_slot(), again.view.tab()), (InventoryLayout::Carry, Some(&shield), 1));
    }

    /// Owner 2026-12-16 (C sorted and changed the weather): a system behind `menu_has_keyboard` rests while the inventory
    /// is open and runs without it. So do the letters outside this crate, by their set (BG-486). In the game they rest until
    /// `mw.dev.letter_keys` is on (BG-394).
    #[test]
    fn development_letter_keys_rest_in_the_game_and_while_a_menu_is_open() {
        #[derive(Resource, Default)]
        struct Ran(u32);
        let registry = mw_boot_bevy::ui_screens::screens();
        let mut app = App::new();
        app.init_resource::<Ran>()
            .add_systems(Update, (|mut ran: ResMut<Ran>| ran.0 += 1).in_set(mw_game_core::dev_keys::DevLetterKeys));
        crate::dialogue::rest_letter_keys(&mut app);
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, 0, "the game: the keys rest");
        app.insert_resource(mw_game_core::dev_keys::DevKeys { on: true });
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, 1, "no UI at all: the keys work");
        let mut stack = sf_ui::ScreenStack::default();
        stack.push(&registry, SCREEN).unwrap();
        app.insert_resource(ScreenStackRes(stack));
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, 1);
        app.world_mut().resource_mut::<ScreenStackRes>().0.close(SCREEN);
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, 2);
    }

    #[test]
    fn inventory_class_menus_pause_the_world_and_dialogue_does_not() {
        let registry = mw_boot_bevy::ui_screens::screens();
        for (screen, pauses) in [("inventory", true), ("container", true), ("journal", true), ("journal_page", false), ("dialogue", false), ("trade", false), ("sf.message_box", false)] {
            let mut stack = sf_ui::ScreenStack::default();
            stack.push(&registry, screen).unwrap();
            assert_eq!(stack.pauses_game(), pauses, "{screen}");
        }
    }

    #[test]
    fn the_ring_barrel_lists_fargoths_ring_in_the_inventory_screen() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let mut db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
        shipped_rows(&mut db);
        let db = Arc::new(db);
        let records = ItemRecords(db.clone());
        let slots = PcSlots::default();
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(player_view(&records.0, &records, &slots.0, &rpg.state.pc).rows().is_empty(), "nothing taken yet");

        let barrel = RecordId::new("chargen barrel fatigue");
        take_all(&mut rpg.state, &db, PlayerId::HOST, ActorKey(7), &barrel, 1);
        let mut view = player_view(&records.0, &records, &slots.0, &rpg.state.pc);
        let visible = view.visible().to_vec();
        let ring = visible.iter().filter_map(|id| view.rows().get(id)).find(|r| r.stack.item.as_str() == "ring_keley");
        let ring = ring.expect("Fargoth's ring is listed in the All tab");
        assert_eq!(ring.info.name, "Engraved Ring of Healing", "the record name, not the id");
        assert_eq!(ring.stack.count, 1);
        assert_eq!(ring.info.category.as_str(), "clothing");
        let icon = ring.info.icon.as_deref().unwrap_or_default();
        let dds = std::path::Path::new(icon).extension().is_some_and(|e| e == "dds");
        assert!(icon.starts_with("sf_ui_content://icons/") && dds, "{icon}");
        assert_eq!(view.tabs().len(), 5);
        assert_eq!(icon_path(r"m\Misc_Com_Bottle_01.tga").as_deref(), Some("sf_ui_content://icons/m/misc_com_bottle_01.dds"));
    }
}
