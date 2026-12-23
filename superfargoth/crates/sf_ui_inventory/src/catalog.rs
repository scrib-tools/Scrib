//! What the content pack tells the inventory screen about items (adapter hooks).

use serde::{Deserialize, Serialize};
use sf_rpg::{ItemStack, RecordId};

/// Display data of one stack, computed by the adapter from its records and the stack's
/// instance data (condition, charge, enchantment...).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemInfo {
    /// Display name, already localised by the content pack.
    pub name: String,
    /// The game's item category (`weapon`, `armor`, `potion`): tabs filter on it.
    pub category: RecordId,
    /// Its category's place when sorting by `rank` (`inv.category` `rank`).
    pub rank: i32,
    /// What to know about it, already localised ("Long blade, one-handed"); more lines where there is more to say.
    pub line: Option<String>,
    /// What it feels like in the hand: the variant of the `ui.feel` rows it plays ("armor.heavy"); `None`: its category.
    pub feel: Option<RecordId>,
    /// Weight of one piece, in the game's units.
    pub weight: f32,
    /// Value of one piece, in the game's currency.
    pub value: i64,
    /// Icon path in the VFS.
    pub icon: Option<String>,
    /// Its model's path in the VFS, which its picture is drawn from.
    pub model: Option<String>,
    /// The game's words for what kind of thing it is beside its category ("shield", "ring"): `inv.icon_rule` rows match them.
    pub keywords: Vec<RecordId>,
    /// The equipment slots it can go in, by name (the game's equip rules); none: it can't be worn.
    pub fits: Vec<RecordId>,
    /// Comparable stats of one piece (damage, armour rating, condition), keyed by
    /// [`StatDef::id`]; columns read them as `stat.<id>`.
    pub stats: Vec<(RecordId, f64)>,
    /// Who it belongs to, in words (the facts line's last part); `None`: nobody, or the carrier.
    pub owner: Option<String>,
}

impl ItemInfo {
    pub fn stat(&self, id: &str) -> Option<f64> {
        self.stats
            .iter()
            .find(|(k, _)| k.as_str().eq_ignore_ascii_case(id))
            .map(|(_, v)| *v)
    }
}

/// Which direction of a stat is an improvement (the colour of a compare delta).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Better {
    #[default]
    Higher,
    Lower,
    /// Neither (a speed, a reach): show the change without judging it.
    Neither,
}

/// When a stat shows on the focused item's facts line (under its text, beside weight and value).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Facts {
    /// Never there (the headline number already carries it).
    #[default]
    Never,
    Always,
    /// Only while the item's value is below this (a condition: only once worn down).
    Below(f64),
}

impl Facts {
    /// The stat shows on the line at `value`.
    #[must_use]
    pub fn shows(self, value: f64) -> bool {
        match self {
            Facts::Never => false,
            Facts::Always => true,
            Facts::Below(limit) => value < limit,
        }
    }
}

/// A stat the compare panel shows, in display order.
#[derive(Clone, Debug, PartialEq)]
pub struct StatDef {
    pub id: RecordId,
    /// Fluent key of the label.
    pub label: String,
    pub better: Better,
    /// Whether it shows on the facts line.
    pub facts: Facts,
}

/// Adapter hook: item display data and the game's carry rule.
pub trait ItemCatalog {
    /// Display data of a stack. Called only for new or changed stacks.
    fn describe(&self, stack: &ItemStack) -> ItemInfo;

    /// Stats the compare panel shows, in display order.
    fn stats(&self) -> &[StatDef];

    /// Weight a stack adds to the carried total. Default: every piece counts, equipped or
    /// not (Bethesda's rule); a game where worn armour weighs less overrides this.
    fn carried_weight(&self, stack: &ItemStack, info: &ItemInfo, equipped: bool) -> f64 {
        let _ = equipped;
        f64::from(info.weight) * f64::from(stack.count)
    }
}

/// A category tab (the category bar of `SkyUI`; LB/RB tabs in the controller preset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryTab {
    pub id: RecordId,
    /// Fluent key of the label.
    pub label: String,
    /// Icon (a VFS image), white on clear.
    pub icon: Option<String>,
    /// Categories the tab shows; empty shows every category.
    pub categories: Vec<RecordId>,
    /// Only equipped stacks.
    pub equipped_only: bool,
}

impl InventoryTab {
    /// The "all items" tab.
    pub fn all() -> Self {
        Self {
            id: RecordId::new("all"),
            label: "inventory-tab-all".into(),
            icon: None,
            categories: Vec::new(),
            equipped_only: false,
        }
    }

    /// A tab over some categories.
    pub fn categories(
        id: &str,
        label: &str,
        categories: impl IntoIterator<Item = impl Into<RecordId>>,
    ) -> Self {
        Self {
            id: RecordId::new(id),
            label: label.into(),
            icon: None,
            categories: categories.into_iter().map(Into::into).collect(),
            equipped_only: false,
        }
    }

    /// The "equipped" tab.
    pub fn equipped() -> Self {
        Self {
            id: RecordId::new("equipped"),
            label: "inventory-tab-equipped".into(),
            icon: None,
            categories: Vec::new(),
            equipped_only: true,
        }
    }
}
