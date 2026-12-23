//! An item's magic in its description (inventory.md "Carry", effects-adapter.md "As built (A6, what an item says of its magic)"): how
//! it is cast, the charge left of full, and a line per effect, in the magic window's words
//! ([`crate::magic_window::Page::item`]). One helper for every window that lists items: [`ItemMagic::over`] adds it to
//! what the window's own catalog says. Which items the cast press can use is not asked here ([`crate::cast::items`]):
//! a sword that casts when it strikes says so too.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_effects::MwEnchantment;
use sf_records::{RecordDb, RecordId};
use sf_rpg::ItemStack;
use sf_ui_inventory::{ItemCatalog, ItemInfo, StatDef};

use crate::cast::items::magic_of;
use crate::inventory::ItemRecords;
use crate::magic_window::{Page, SpellTexts};
use crate::worn::Enchantments;

/// What an item's magic is described from. Records made in play are in all of it (`crate::created`).
#[derive(SystemParam)]
pub struct ItemMagic<'w> {
    texts: SpellTexts<'w>,
    table: Option<Res<'w, Enchantments>>,
    records: Option<Res<'w, ItemRecords>>,
    live: Option<Res<'w, LiveRecords>>,
}

impl ItemMagic<'_> {
    /// `items`, with their magic in the text; `items` as they are in a run without magic.
    pub fn over<'a>(&'a self, items: &'a dyn ItemCatalog) -> impl ItemCatalog + 'a {
        let db = self.live.as_deref().map(|l| &*l.0).or_else(|| self.records.as_deref().map(|r| &*r.0));
        let magic = self.texts.page().zip(self.table.as_deref()).zip(db).map(|((page, table), db)| Magic { page, table: &table.0, db });
        WithMagic { items, magic }
    }
}

struct Magic<'a> {
    page: Page<'a>,
    table: &'a BTreeMap<RecordId, MwEnchantment>,
    db: &'a RecordDb,
}

struct WithMagic<'a> {
    items: &'a dyn ItemCatalog,
    magic: Option<Magic<'a>>,
}

impl ItemCatalog for WithMagic<'_> {
    fn describe(&self, stack: &ItemStack) -> ItemInfo {
        let mut info = self.items.describe(stack);
        let magic = self.magic.as_ref().and_then(|m| Some(m.page.item(magic_of(m.db, m.table, &stack.item)?, &stack.attrs)));
        if let Some(magic) = magic {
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
