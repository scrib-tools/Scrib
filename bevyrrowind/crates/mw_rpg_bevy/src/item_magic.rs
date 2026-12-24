//! An item's magic in its description (inventory.md "Carry", effects-adapter.md "As built (A6, what an item says of its magic)"): how
//! it is cast, the charge left of full, and a line per effect, in the magic window's words
//! ([`crate::magic_window::Page::item`]). One helper for every window that lists items: [`ItemMagic::over`] adds it to
//! what the window's own catalog says. Which items the cast press can use is not asked here ([`crate::cast::items`]):
//! a sword that casts when it strikes says so too. While the switch of its kind is off, or nothing casts it ([`Switches`]),
//! the first line says that it does nothing yet.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_actors::held::is_ammo;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::{EnchantTrigger, MwEnchantment};
use sf_records::{RecordDb, RecordId};
use sf_rpg::ItemStack;
use sf_ui_inventory::{ItemCatalog, ItemInfo, StatDef};
use sf_ui_screens::DetailBlock;
use tes3::esp::Weapon;

use crate::cast::items::{ItemSettings, magic_of};
use crate::cast::strikes::StrikeSettings;
use crate::inventory::ItemRecords;
use crate::magic_window::{Page, SpellTexts};
use crate::worn::{Enchantments, WornSettings};

/// What an item's magic is described from. Records made in play are in all of it (`crate::created`).
#[derive(SystemParam)]
pub struct ItemMagic<'w> {
    texts: SpellTexts<'w>,
    table: Option<Res<'w, Enchantments>>,
    records: Option<Res<'w, ItemRecords>>,
    live: Option<Res<'w, LiveRecords>>,
    items: Option<Res<'w, ItemSettings>>,
    strikes: Option<Res<'w, StrikeSettings>>,
    worn: Option<Res<'w, WornSettings>>,
}

/// Which kinds of item magic act in this run.
struct Switches {
    items: bool,
    strikes: bool,
    worn: bool,
}

impl Switches {
    /// Whether something casts it. `ammunition`: nothing does yet, no shot calls [`crate::cast::strikes::lands`].
    fn on(&self, trigger: EnchantTrigger, ammunition: bool) -> bool {
        match trigger {
            EnchantTrigger::OnStrike if ammunition => false,
            EnchantTrigger::Once | EnchantTrigger::OnUse => self.items,
            EnchantTrigger::OnStrike => self.strikes,
            EnchantTrigger::Constant => self.worn,
        }
    }
}

impl ItemMagic<'_> {
    /// A switch changed since the reader's last run: an open window describes its items again, also those that stayed as they
    /// are.
    pub fn switched(&self) -> bool {
        self.items.as_ref().is_some_and(DetectChanges::is_changed)
            || self.strikes.as_ref().is_some_and(DetectChanges::is_changed)
            || self.worn.as_ref().is_some_and(DetectChanges::is_changed)
            || self.texts.switched()
    }

    /// `items`, with their magic in the text; `items` as they are in a run without magic.
    pub fn over<'a>(&'a self, items: &'a dyn ItemCatalog) -> impl ItemCatalog + 'a {
        WithMagic { items, magic: self.magic() }
    }

    /// The magic of `stack` in parts: that nothing comes of it (else empty), and its effects; `None`: it has none.
    pub(crate) fn detail(&self, stack: &ItemStack) -> Option<(String, DetailBlock)> {
        let all = self.magic()?;
        let (magic, acts) = all.find(stack)?;
        Some(all.page.item_detail(magic, acts))
    }

    fn magic(&self) -> Option<Magic<'_>> {
        let db = self.live.as_deref().map(|l| &*l.0).or_else(|| self.records.as_deref().map(|r| &*r.0));
        let switches = Switches {
            items: self.items.as_ref().is_some_and(|s| s.enabled),
            strikes: self.strikes.as_ref().is_some_and(|s| s.enabled),
            worn: self.worn.as_ref().is_some_and(|s| s.enabled),
        };
        self.texts.page().zip(self.table.as_deref()).zip(db).map(|((page, table), db)| Magic { page, table: &table.0, db, switches })
    }
}

struct Magic<'a> {
    page: Page<'a>,
    table: &'a BTreeMap<RecordId, MwEnchantment>,
    db: &'a RecordDb,
    switches: Switches,
}

impl Magic<'_> {
    /// The magic of `stack` and whether something casts it.
    fn find(&self, stack: &ItemStack) -> Option<(&MwEnchantment, bool)> {
        let magic = magic_of(self.db, self.table, &stack.item)?;
        let ammunition = self.db.get::<Weapon>(&stack.item).is_some_and(|w| is_ammo(w.data.weapon_type));
        Some((magic, self.switches.on(magic.trigger, ammunition)))
    }

    /// The magic of `stack` in words; `None`: it has none.
    fn of(&self, stack: &ItemStack) -> Option<String> {
        let (magic, acts) = self.find(stack)?;
        Some(self.page.item(magic, &stack.attrs, acts))
    }
}

struct WithMagic<'a> {
    items: &'a dyn ItemCatalog,
    magic: Option<Magic<'a>>,
}

impl ItemCatalog for WithMagic<'_> {
    fn describe(&self, stack: &ItemStack) -> ItemInfo {
        let mut info = self.items.describe(stack);
        if let Some(magic) = self.magic.as_ref().and_then(|m| m.of(stack)) {
            info.line = Some(info.line.map_or_else(|| magic.clone(), |line| format!("{line}\n{magic}")));
        }
        info
    }

    fn stats(&self) -> &[StatDef] {
        self.items.stats()
    }

    fn carried_weight(&self, stack: &ItemStack, info: &ItemInfo, equipped: bool) -> f64 {
        self.items.carried_weight(stack, info, equipped)
    }
}
