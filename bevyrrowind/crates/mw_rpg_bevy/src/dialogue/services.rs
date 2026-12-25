//! NPC services in the game host (slice TR1, services-adapter.md "As built (TR1)"): the
//! dialogue's service buttons, `sf_rpg::service`'s host steps over [`Rpg`]'s state, and the
//! trade session's requests, settled into the world. The trade screen over them is
//! `trade_screen.rs` (TR2; [`Rpg::trade_quotes`] gives its money and price columns).
//!
//! List services (training A3, travel A4, spells A5, repair A6): opening one lists its rows (`EntriesListed`, kept
//! as an [`OpenList`] and re-sent whenever they change, [`relist_services`]: a sheet stepped
//! after a purchase); `BuyEntry` on an open list re-checks the row ([`purchase`]) and applies
//! its effects in order ([`Rpg::apply_service_effects`]: the payment into the provider's pool,
//! the skill raise, the time passed, a stack's condition, a spell learned), then `EntryBought`. The list screen is
//! `service_list_screen.rs`.
//!
//! Net-ready (services.md "Co-op"): [`ServiceRequest`]s in ([`Rpg::service_request`]),
//! [`ServiceEvent`]s out ([`Rpg::take_service_events`], sent as [`ServiceEventMessage`]s),
//! sessions and purses owned by the host. Rolls are [`haggle_roll`] over (provider, session,
//! attempt, tick).
//!
//! `OpenMW` behaviour (commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`, paths under
//! `apps/openmw/`):
//! - `mwgui/dialogue.cpp` `updateTopicsPane`: Persuasion first (NPCs), then the services in
//!   [`MwService::BUTTON_ORDER`], labelled from their GMSTs; `onSelectListItem`: a button does
//!   nothing during a choice or after goodbye, the general refusal check comes first.
//! - `mwdialogue/dialoguemanagerimp.cpp` `checkServiceRefused`: the refusal's INFO is shown as a
//!   dialogue line and its result script runs ([`mw_rpg::MwRuleDialogue::service_refusal`]).
//! - `mwdialogue/dialoguemanagerimp.cpp` `applyBarterDispositionChange`: a deal's disposition
//!   change goes on the speaker's base at once, through the conversation's persuasion
//!   bookkeeping, and is temporary (`barter disposition change is permanent` defaults off), so
//!   goodbye drops it ([`Rpg::end_talk`]).
//! - `mwgui/tradewindow.cpp` `onOfferButtonClicked`: an accepted deal closes the barter window
//!   (here: the session), a failed haggle keeps it open; `haggle` 99-111: a won haggle's
//!   Mercantile use goes on the player's sheet ([`mw_rpg::mercantile_use`], slice A2b).
//! - `mwworld/containerstore.cpp` `fill` (the NPC's inventory list, levelled lists resolved;
//!   negative counts restock): a merchant's stock is seeded from its record on first access
//!   ([`super::shop_stock`]), the very store a search of its body opens. What it wears and the best weapon in
//!   its hand are not for sale, the rest of their stacks is (`mwworld/inventorystore.cpp` 226-381
//!   `autoEquipWeapon`, `mwgui/tradeitemmodel.cpp` 182-188, openmw-0.48.0).
//! - `mwgui/trainingwindow.cpp` `onTrainingSelected` / `onTrainingFinished` (rules in
//!   [`mw_rpg::training_purchase`]): the skill rises as a trainer level-up
//!   (`skillLevelUp(player, skill, "trainer")`: `IncreaseSource::Training`, which counts toward
//!   the level), the gold goes into the trainer's pool, then `rest(2, false)` (the player's
//!   awake rest: fatigue; `OpenMW` rests every actor in range, here only the player, logged)
//!   and `advanceTime(2)` (`mwworld/datetimemanager.cpp` `advanceTime`: the `MWScript` calendar
//!   globals, [`mw_rpg::advance_calendar`], and the game clock, [`advance_sky`]; C3 derives the
//!   globals from the clock, clock.md). Modern differences: the list stays open after a purchase (`OpenMW`
//!   closes the training window and the dialogue), no fade or progress bar (2 game hours pass
//!   at once; `OpenMW` steps them 1/60 s apart under a 0.2 s fade).

use std::borrow::Cow;
use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_rpg::{
    BarterTerms, Calendar, MwRuleDialogue, MwService, MwServiceRules,
    MwSheets, MwTradeHost, MwView, NoSheets, PartyTerms, PersuaderStats, SpellSale, TrainingSheets,
    advance_calendar, persuader_stats,
};
use sf_records::RecordId;
use sf_rpg::service::{
    Currency, DealVeto, EntryId, Holdings, LabelRef, MerchantMoney, OpenError, Purchase, ServiceCtx, ServiceEffect,
    ServiceEntry, ServiceEvent, ServiceEventKind, ServiceKind, ServiceOffer, ServiceRequest,
    ServiceRules, ServiceShape, SessionId, Settlement, Side, TradeConfig, TradeEnv, TradeLine, TradeRefusal,
    TradeSession, haggle_roll, open, pane_prices, payment_command, purchase,
};
use sf_rpg::{
    ActorKey, CharacterRpg, ConversationCtx, Conversations, GameTime, Holder, Loadout, PlayerId,
    RpgCommand, RpgEvent, SessionState, StackId,
};
use sf_rpg_ui::{DialogueAction, DialogueRequest, DialogueView};
use sf_calendar::CalendarView;
use sf_ai_bevy::AiTimeSkips;
use sf_sky_bevy::GameClock;
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_stats_bevy::sf_stats::{CauseKind, IncreaseSource, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTick};

use super::persuasion::gmst_text;
use super::shop_stock::seed_store;
use super::{DialogueSheets, Rpg, Talk, View, id, player_key};
use crate::inventory::{GOLD, player_level};

/// Morrowind's trade settings: gold (`gold_001`) is the money, and the player may haggle.
pub fn trade_config() -> TradeConfig {
    TradeConfig {
        currency: Currency { item: id(GOLD) },
        haggle: true,
    }
}

/// A service button's text without its GMST (Morrowind.esm's English value).
pub(super) fn label_fallback(service: MwService) -> &'static str {
    match service {
        MwService::Barter => "Barter",
        MwService::Spells => "Spells",
        MwService::Travel => "Travel",
        MwService::Spellmaking => "Spellmaking",
        MwService::Enchanting => "Enchanting",
        MwService::Training => "Training",
        MwService::Repair => "Repair",
    }
}

/// A [`ServiceEvent`] for the screens (the trade screen opens on `ServiceOpened`,
/// `trade_screen.rs`).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ServiceEventMessage(pub ServiceEvent);

/// A deal the rules vetoed at Accept, with the lines it had (crime LW-WIRE2: on the stolen-goods
/// confiscation veto the crime host, `mw_crime_bevy`, moves the victim's goods back to it). The
/// player's inventory is unchanged by the veto itself.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct SaleVetoed {
    pub player: PlayerId,
    pub merchant: ActorKey,
    /// The merchant's primary faction ([`MwTradeHost::provider_faction`]).
    pub merchant_faction: Option<RecordId>,
    pub lines: Vec<TradeLine>,
    /// The veto's reason label (`DealVeto.reason`).
    pub reason: RecordId,
}

impl SaleVetoed {
    fn of<H: MwTradeHost + ?Sized>(session: &TradeSession, host: &H, veto: &DealVeto) -> Self {
        Self {
            player: session.player,
            merchant: session.provider,
            merchant_faction: host.provider_faction(session.provider),
            lines: session.lines.clone(),
            reason: veto.reason.0.clone(),
        }
    }
}

/// Pieces of one item the player sold in a deal that settled, for the crime host: which of them were stolen follows from
/// what it held before (the goods bought in the same deal do not count).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct GoodsSold {
    pub player: PlayerId,
    pub item: RecordId,
    /// Over all of the deal's lines.
    pub count: u32,
    /// What the player held of the item before the deal.
    pub held: u32,
}

/// An open list service: who, with whom, which service, and the rows last listed
/// (`EntriesListed` goes out again only when they change).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenList {
    pub player: PlayerId,
    pub provider: ActorKey,
    pub kind: ServiceKind,
    pub entries: Vec<ServiceEntry>,
    /// Spells: what the seller's record gives its book (`MwSheets::record_book`), read once at the opening.
    pub taught: Vec<RecordId>,
}

/// A spell bought by `player`, known to the lists until the book has it: the book learns on a fixed tick, a second press
/// can come before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PaidSpell {
    pub(super) player: PlayerId,
    pub(super) spell: RecordId,
    /// The stat tick its `EffectOp::Learn` went out at.
    pub(super) sent: Option<u64>,
}

/// The tick after the sending learns the spell; one more and it is lost.
const LOST_AFTER_TICKS: u64 = 2; // tunables: const (the command protocol's own delay)

impl PaidSpell {
    /// In the book, or never coming (a load came between), which must not stay hidden.
    fn settled(&self, sheets: &dyn MwSheets, tick: u64) -> bool {
        sheets.player_book(self.player).is_some_and(|b| b.contains(&self.spell)) || self.sent.is_some_and(|t| t.abs_diff(tick) >= LOST_AFTER_TICKS)
    }
}

/// The `MWScript` globals of the calendar `advanceTime` writes, in [`Calendar`]'s field order.
const CALENDAR_GLOBALS: [&str; 5] = ["gamehour", "dayspassed", "day", "month", "year"];

/// [`Rpg::trade_quotes`]: an open session's provider money and price columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeQuotes {
    pub money: MerchantMoney,
    /// The provider's stock, buy-side quotes (`None`: not sold).
    pub provider: Vec<(StackId, Option<i64>)>,
    /// The player's items, sell-side quotes (`None`: currency, or not bought).
    pub player: Vec<(StackId, Option<i64>)>,
}

/// The barter rules' view of the host: inventories by holder (one player character until co-op
/// N slices), the barter terms from the sheets and the derived disposition, refusals through the
/// dialogue filters.
impl Holdings for View<'_> {
    fn loadout(&self, holder: Holder) -> Option<&Loadout> {
        match holder {
            Holder::Player(PlayerId::HOST) => Some(&self.s.pc.loadout),
            Holder::Player(_) => None,
            Holder::Actor(key) => self.s.inventories.get(&key).map(|c| &c.loadout),
        }
    }
}

/// `owned_stock` keeps its default (none): owned containers and world items in loaded cells
/// (`tradewindow.cpp` 199-216) wait for item ownership in the world (logged in TR1's handoff).
impl MwTradeHost for View<'_> {
    /// Modified Mercantile, Luck, Personality and the fatigue term of both sheets, and the
    /// speaker's derived disposition (the conversation's temporary changes are on its base).
    fn barter_terms(&self, player: PlayerId, provider: ActorKey) -> Option<BarterTerms> {
        let actor = self.c.actors.get(&provider)?;
        let t = self.sheets.table()?;
        let pc = persuader_stats(t, &self.sheets.player(player)?.view(&t.table));
        let npc = persuader_stats(t, &self.sheets.actor(provider)?.view(&t.table));
        let g = &self.c.gmst;
        let terms = |s: &PersuaderStats| {
            PartyTerms::new(
                s.mercantile,
                s.luck,
                s.personality,
                s.fatigue_current,
                s.fatigue_max,
                g,
            )
        };
        let ctx = ConversationCtx {
            player,
            speaker: provider,
            speaker_base: actor.facts.id.clone(),
            choice: None,
        };
        Some(BarterTerms {
            merchant_is_creature: !actor.facts.npc,
            disposition: MwView::disposition(self, &ctx),
            pc: terms(&pc),
            npc: terms(&npc),
        })
    }

    fn service_refusal(&self, ctx: &ConversationCtx) -> Option<RecordId> {
        MwRuleDialogue::new(&self.c.dialogue, self).service_refusal(ctx)
    }

    fn training_sheets(&self, player: PlayerId, provider: ActorKey) -> Option<TrainingSheets<'_>> {
        Some(TrainingSheets {
            table: self.sheets.table()?,
            player: self.sheets.player(player)?,
            trainer: self.sheets.actor(provider)?,
        })
    }

    /// The speaker's NPC record faction (`OpenMW` `isItemStolenFrom`'s primary faction).
    fn provider_faction(&self, provider: ActorKey) -> Option<RecordId> {
        self.c.actors.get(&provider)?.facts.faction.clone()
    }
}

impl Rpg {
    /// Game time as the services, journal and effects read it: the game clock's instant at the
    /// last [`sync_clock`] (`GameTime::from`, rounded down to the minute; clock.md). Without a
    /// clock (headless), the `DaysPassed` and `GameHour` globals (`OpenMW`'s `getTimeStamp`).
    pub fn game_time(&self) -> GameTime {
        self.clock.map_or_else(|| self.calendar_time(), GameTime::from)
    }

    /// The `MWScript` calendar's `DaysPassed` and `GameHour` (C3 derives them from the clock).
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "game clock globals, clamped to the u32/u16 ranges first"
    )]
    fn calendar_time(&self) -> GameTime {
        let v = View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets: &NoSheets,
        };
        let read = |name: &str| {
            v.global_value(&id(name))
                .map_or(0.0, mw_rpg::GlobalNumber::as_f32)
        };
        // The clock counts days from 0; the global starts at the content's own number.
        let day = (read("dayspassed") - self.start_days_passed() as f32).clamp(0.0, u32::MAX as f32) as u32;
        let minute = (read("gamehour") * 60.0).clamp(0.0, 1439.0) as u16;
        GameTime { day, minute }
    }

    /// The provider's store, seeded from its record on first access, its levelled lists at the player's `level` then
    /// ([`seed_store`]); one that exists is left as it is, a loaded one too. `None`: no NPC known here and without a store so
    /// far. None is made for it: a search of that body would find it empty.
    pub(super) fn npc_store(&mut self, key: ActorKey, level: u16) -> Option<&mut CharacterRpg> {
        let Some(actor) = self.content.actors.get(&key) else { return self.state.inventories.get_mut(&key) };
        let (records, base) = (&self.content.records, &actor.facts.id);
        Some(self.state.inventories.entry(key).or_insert_with(|| seed_store(records, base, key, level)))
    }

    /// The service context of `talk`'s player with its speaker, now.
    pub(super) fn service_ctx(&self, talk: &Talk, tick: u64) -> Option<ServiceCtx> {
        let ctx = talk.session.ctx();
        let actor = self.content.actors.get(&talk.speaker)?;
        Some(ServiceCtx {
            player: ctx.player,
            provider: talk.speaker,
            provider_base: actor.facts.id.clone(),
            now: self.game_time(),
            tick,
        })
    }

    /// `talk`'s speaker's offers, in button order (`MwServiceRules::offers`: the record's
    /// service flags; the class's for autocalc NPCs), without those nothing opens for: enchanting, and spellmaking while
    /// it is off ([`super::spellmaking`]).
    pub fn service_offers(&self, talk: &Talk) -> Vec<ServiceOffer> {
        let Some(ctx) = self.service_ctx(talk, 0) else {
            return Vec::new();
        };
        let v = View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets: &NoSheets,
        };
        let rules = MwServiceRules::new(
            &self.content.records,
            &self.content.gmst,
            &self.content.bound,
            &v,
        );
        let mut offers = rules.offers(&ctx).into_vec();
        offers.retain(|o| match MwService::from_kind(&o.kind) {
            Some(MwService::Enchanting) => false,
            Some(MwService::Spellmaking) => self.offers_spellmaking,
            _ => true,
        });
        offers
    }

    /// One button per offer ([`DialogueAction::from_offer`]), labelled from its GMST.
    pub(super) fn service_actions(&self, talk: &Talk) -> Vec<DialogueAction> {
        let db = &self.content.records;
        let offers = self.service_offers(talk);
        offers
            .iter()
            .map(|offer| {
                let fallback = match MwService::from_kind(&offer.kind) {
                    Some(service) => label_fallback(service),
                    None => offer.kind.0.as_str(),
                };
                DialogueAction::from_offer(offer, gmst_text(db, offer.label.0.as_str(), fallback))
            })
            .collect()
    }

    /// A pressed service button ([`DialogueRequest::service_open`]): `true` if it was one.
    pub(super) fn route_service_action(
        &mut self,
        talk: &mut Talk,
        view: &mut DialogueView,
        request: &DialogueRequest,
        sheets: &dyn MwSheets,
        tick: u64,
    ) -> bool {
        let Some(open) = request.service_open(&self.service_offers(talk)) else {
            return false;
        };
        self.service_request(talk, view, &open, sheets, tick);
        true
    }

    /// Closes every open trade session and list (a load: sessions are never saved, services.md
    /// "Saves"; staged items never moved, so nothing is lost).
    pub fn close_service_sessions(&mut self) {
        self.sessions.close_all();
        self.lists.clear();
        self.making = None;
        self.paid_spells.clear();
        self.spell_orders.clear();
        self.placed.clear();
        self.player_placed = None;
    }

    /// Closes `player`'s list with `provider` (the list screen's Back).
    pub fn close_service_list(&mut self, player: PlayerId, provider: ActorKey) {
        self.lists
            .retain(|l| l.player != player || l.provider != provider);
    }

    /// Closes `player`'s lists and the spell they are making (goodbye, another list).
    pub(super) fn close_service_lists(&mut self, player: PlayerId) {
        self.lists.retain(|l| l.player != player);
        self.making.take_if(|m| m.player == player);
    }

    /// `player`'s open list with `provider`, if any.
    pub fn service_list(&self, player: PlayerId, provider: ActorKey) -> Option<&OpenList> {
        self.lists
            .iter()
            .find(|l| l.player == player && l.provider == provider)
    }

    /// What `provider` (record `base`) can teach and `player` knows, for list service `kind`; empty for another service and
    /// for a player without a book. The seller's spells are its book's and its record's: a book saved before autocalc
    /// NPCs had computed spells lacks those.
    fn spell_sale(&self, player: PlayerId, provider: ActorKey, base: &RecordId, kind: &ServiceKind, sheets: &dyn MwSheets) -> SpellSale {
        let Some(book) = sheets.player_book(player).filter(|_| MwService::from_kind(kind) == Some(MwService::Spells)) else {
            return SpellSale::default();
        };
        let open = self.service_list(player, provider).filter(|l| l.kind == *kind);
        let taught = open.map_or_else(|| Cow::Owned(sheets.record_book(base)), |l| Cow::Borrowed(&*l.taught));
        let stock = sheets.actor_book(provider).unwrap_or_default().iter().chain(&*taught);
        let paid = self.paid_spells.iter().filter(|p| p.player == player).map(|p| &p.spell);
        let stock: Vec<(RecordId, i32)> = stock.filter_map(|s| Some((s.clone(), sheets.spell_cost(s)?))).collect();
        SpellSale {
            idle: stock.iter().filter_map(|(s, _)| Some((s.clone(), LabelRef(id(sheets.spell_idle(s)?))))).collect(),
            stock,
            known: book.iter().chain(paid).cloned().collect(),
        }
    }

    /// The rows of list service `kind` with `provider` for `player` now (`ServiceRules::entries`
    /// with `sheets`).
    pub fn service_entries(
        &self,
        player: PlayerId,
        provider: ActorKey,
        kind: &ServiceKind,
        sheets: &dyn MwSheets,
        tick: u64,
    ) -> Vec<ServiceEntry> {
        let Some(actor) = self.content.actors.get(&provider) else {
            return Vec::new();
        };
        if MwService::from_kind(kind) == Some(MwService::Travel) {
            return self.travel_entries(player, provider, sheets, tick);
        }
        let ctx = ServiceCtx {
            player,
            provider,
            provider_base: actor.facts.id.clone(),
            now: self.game_time(),
            tick,
        };
        let v = View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets,
        };
        let mut rules = MwServiceRules::new(
            &self.content.records,
            &self.content.gmst,
            &self.content.bound,
            &v,
        );
        rules.spells = self.spell_sale(player, provider, &ctx.provider_base, kind, sheets);
        rules.entries(&ctx, kind)
    }

    /// The open lists whose rows changed since last listed, with their new rows.
    fn stale_lists(&self, sheets: &dyn MwSheets, tick: u64) -> Vec<(usize, Vec<ServiceEntry>)> {
        self.lists
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let entries = self.service_entries(l.player, l.provider, &l.kind, sheets, tick);
                (entries != l.entries).then_some((i, entries))
            })
            .collect()
    }

    /// Re-lists open lists whose rows changed: `EntriesListed` for each.
    pub fn relist(&mut self, sheets: &dyn MwSheets, tick: u64) {
        for (i, entries) in self.stale_lists(sheets, tick) {
            let l = &mut self.lists[i];
            l.entries.clone_from(&entries);
            let e = ServiceEvent {
                tick,
                player: l.player,
                provider: l.provider,
                kind: ServiceEventKind::EntriesListed {
                    kind: l.kind.clone(),
                    entries,
                },
            };
            self.service_events.push(e);
        }
    }

    /// Service events since the last call (`ServiceOpened`, `TradeQuoted`, ...).
    pub fn take_service_events(&mut self) -> Vec<ServiceEvent> {
        std::mem::take(&mut self.service_events)
    }

    /// Vetoed deals since the last call ([`SaleVetoed`]).
    pub fn take_vetoed_sales(&mut self) -> Vec<SaleVetoed> {
        std::mem::take(&mut self.vetoed_sales)
    }

    /// Goods sold since the last call ([`GoodsSold`]).
    pub fn take_goods_sold(&mut self) -> Vec<GoodsSold> {
        std::mem::take(&mut self.goods_sold)
    }

    /// An open trade session.
    pub fn trade_session(&self, id: SessionId) -> Option<&TradeSession> {
        self.sessions.get(id)
    }

    /// What the prices between the host player and `provider` hang on, now ([`MwTradeHost::barter_terms`]).
    pub(super) fn barter_terms_with(&self, provider: ActorKey, sheets: &dyn MwSheets) -> Option<BarterTerms> {
        View { c: &self.content, s: &self.state, g: &self.script_locals, sheets }.barter_terms(PlayerId::HOST, provider)
    }

    /// What the trade screen shows of open session `id` besides its panes (TR2): the
    /// provider's money and both price columns ([`pane_prices`]: the provider's stock on the
    /// buy side, the player's items on the sell side), quoted with `sheets` at tick `tick`.
    /// `None` without that session or its provider.
    pub fn trade_quotes(
        &self,
        id: SessionId,
        sheets: &dyn MwSheets,
        tick: u64,
    ) -> Option<TradeQuotes> {
        let session = self.sessions.get(id)?;
        let actor = self.content.actors.get(&session.provider)?;
        let ctx = ServiceCtx {
            player: session.player,
            provider: session.provider,
            provider_base: actor.facts.id.clone(),
            now: self.game_time(),
            tick,
        };
        let config = trade_config();
        let v = View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets,
        };
        let mut rules = MwServiceRules::new(
            &self.content.records,
            &self.content.gmst,
            &self.content.bound,
            &v,
        );
        rules.stolen = self.stolen_vet.as_deref();
        let env = TradeEnv {
            ctx: &ctx,
            rules: &rules,
            holdings: &v,
            config: &config,
        };
        Some(TradeQuotes {
            money: MerchantMoney::of(rules.purse_base(&ctx), &self.services, ctx.provider),
            provider: pane_prices(&env, session, Side::Buy, Holder::Actor(ctx.provider)),
            player: pane_prices(&env, session, Side::Sell, Holder::Player(ctx.player)),
        })
    }

    /// Quotes the staged lines of open session `id` again with `sheets` at tick `tick`; a changed price queues the
    /// session's `TradeQuoted`. Returns whether one did.
    pub(super) fn requote_trade(&mut self, id: SessionId, sheets: &dyn MwSheets, tick: u64) -> bool {
        let Some(&TradeSession { player, provider, .. }) = self.sessions.get(id) else { return false };
        let Some(actor) = self.content.actors.get(&provider) else { return false };
        let provider_base = actor.facts.id.clone();
        let ctx = ServiceCtx { player, provider, provider_base, now: self.game_time(), tick };
        let config = trade_config();
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        let mut rules = MwServiceRules::new(&self.content.records, &self.content.gmst, &self.content.bound, &v);
        rules.stolen = self.stolen_vet.as_deref();
        let env = TradeEnv { ctx: &ctx, rules: &rules, holdings: &v, config: &config };
        let Some(session) = self.sessions.get_mut(id, player).filter(|s| !s.lines.is_empty()) else { return false };
        if !session.requote_all(&env) {
            return false;
        }
        self.service_events.push(event(&ctx, quoted(session)));
        true
    }

    /// Applies one [`ServiceRequest`] of `talk`'s player at simulation tick `tick` (the haggle
    /// roll's seed) and queues its events. Requests for another provider than `talk`'s speaker,
    /// or for another player's session, are ignored (logged).
    pub fn service_request(
        &mut self,
        talk: &mut Talk,
        view: &mut DialogueView,
        request: &ServiceRequest,
        sheets: &dyn MwSheets,
        tick: u64,
    ) {
        let Some(ctx) = self.service_ctx(talk, tick) else {
            warn!("services: {request:?} for an unregistered speaker");
            return;
        };
        match request {
            ServiceRequest::Open { provider, kind } if *provider == ctx.provider => {
                self.open_service(talk, view, &ctx, kind, sheets);
            }
            ServiceRequest::BuyEntry {
                provider,
                kind,
                entry,
            } if *provider == ctx.provider => {
                let open = self
                    .service_list(ctx.player, ctx.provider)
                    .is_some_and(|l| l.kind == *kind);
                if !open {
                    warn!("services: {request:?} without its list open");
                    return;
                }
                if MwService::from_kind(kind) == Some(MwService::Travel) {
                    self.ask_trip(&ctx, kind, entry, sheets);
                    return;
                }
                let gold = self.state.pc.loadout.count(&id(GOLD));
                let v = View {
                    c: &self.content,
                    s: &self.state,
                    g: &self.script_locals,
                    sheets,
                };
                let mut rules = MwServiceRules::new(
                    &self.content.records,
                    &self.content.gmst,
                    &self.content.bound,
                    &v,
                );
                rules.spells = self.spell_sale(ctx.player, ctx.provider, &ctx.provider_base, kind, sheets);
                match purchase(&rules, &ctx, kind, entry, gold) {
                    Err(reason) => {
                        let kind = ServiceEventKind::EntryRefused {
                            kind: kind.clone(),
                            entry: entry.clone(),
                            reason,
                        };
                        self.service_events.push(event(&ctx, kind));
                    }
                    Ok(p) => self.buy_listed(talk, &ctx, kind, entry, p, sheets),
                }
            }
            ServiceRequest::Open { .. } | ServiceRequest::BuyEntry { .. } => {
                warn!(
                    "services: {request:?} names another provider than {:?}",
                    ctx.provider
                );
            }
            ServiceRequest::Stage { session, .. }
            | ServiceRequest::Unstage { session, .. }
            | ServiceRequest::SetBalance { session, .. }
            | ServiceRequest::Accept { session }
            | ServiceRequest::Cancel { session } => {
                self.trade_request(talk, &ctx, *session, request, sheets);
            }
        }
    }

    /// `ServiceRequest::Open` (`onSelectListItem`): only while talking; refusal first (a dialogue
    /// line), then the purse restock and, for barter, the session.
    fn open_service(
        &mut self,
        talk: &mut Talk,
        view: &mut DialogueView,
        ctx: &ServiceCtx,
        kind: &ServiceKind,
        sheets: &dyn MwSheets,
    ) {
        if *talk.session.state() != SessionState::Talking {
            debug!(
                "services: {kind:?} ignored outside talking ({:?})",
                talk.session.state()
            );
            return;
        }
        // The merchant's stock exists before the session reads it.
        self.npc_store(ctx.provider, player_level(sheets));
        // TODO(co-op): the host's claim table (rpg.md "Co-op"); one conversation for now.
        let mut claims = Conversations::default();
        let _ = claims.claim(ctx.provider, ctx.player);
        let opened = {
            let v = View {
                c: &self.content,
                s: &self.state,
                g: &self.script_locals,
                sheets,
            };
            let rules = MwServiceRules::new(
                &self.content.records,
                &self.content.gmst,
                &self.content.bound,
                &v,
            );
            open(
                &rules,
                ctx,
                kind,
                &claims,
                &mut self.services,
                &mut self.sessions,
            )
        };
        match opened {
            Ok(o) => {
                if let Some(gold) = o.restocked {
                    self.service_events
                        .push(event(ctx, ServiceEventKind::PurseRestocked { gold }));
                }
                debug!(
                    "services: {kind:?} opened with {:?} ({:?})",
                    ctx.provider, o.session
                );
                let list = o.shape == ServiceShape::List;
                let opened = ServiceEventKind::ServiceOpened {
                    kind: kind.clone(),
                    shape: o.shape,
                    session: o.session,
                };
                self.service_events.push(event(ctx, opened));
                if list {
                    self.close_service_lists(ctx.player);
                    let spells = MwService::from_kind(kind) == Some(MwService::Spells);
                    let taught = if spells { sheets.record_book(&ctx.provider_base) } else { Vec::new() };
                    let (player, provider) = (ctx.player, ctx.provider);
                    self.lists.push(OpenList { player, provider, kind: kind.clone(), entries: Vec::new(), taught });
                    let entries = self.service_entries(player, provider, kind, sheets, ctx.tick);
                    if let Some(list) = self.lists.last_mut() {
                        list.entries.clone_from(&entries);
                    }
                    let listed = ServiceEventKind::EntriesListed {
                        kind: kind.clone(),
                        entries,
                    };
                    self.service_events.push(event(ctx, listed));
                }
            }
            Err(OpenError::Refused { topic, response }) => {
                let out = {
                    let v = View {
                        c: &self.content,
                        s: &self.state,
                        g: &self.script_locals,
                        sheets,
                    };
                    let rules = MwRuleDialogue::new(&self.content.dialogue, &v);
                    talk.session
                        .say(&self.content.dialogue.db, &rules, &topic, &response)
                };
                match out {
                    Ok(out) => self.after(talk, view, &out, sheets),
                    Err(e) => warn!("services: refusal {response} not shown: {e}"),
                }
                self.service_events.push(event(
                    ctx,
                    ServiceEventKind::ServiceRefusedLine { topic, response },
                ));
            }
            Err(e) => warn!("services: {kind:?} with {:?}: {e}", ctx.provider),
        }
    }

    /// `Stage`, `Unstage`, `SetBalance`, `Accept` and `Cancel` on the player's session with `talk`'s
    /// speaker: every change is re-quoted (`TradeQuoted`), refusals reported (`TradeRefused`),
    /// an accepted deal settled into the world and closed (`TradeDone`).
    fn trade_request(
        &mut self,
        talk: &mut Talk,
        ctx: &ServiceCtx,
        id: SessionId,
        request: &ServiceRequest,
        sheets: &dyn MwSheets,
    ) {
        if !self
            .sessions
            .get(id)
            .is_some_and(|s| s.player == ctx.player && s.provider == ctx.provider)
        {
            warn!(
                "services: {request:?}: no session {id:?} of {:?} with {:?}",
                ctx.player, ctx.provider
            );
            return;
        }
        if matches!(request, ServiceRequest::Cancel { .. }) {
            self.sessions.close(id);
            return;
        }
        let config = trade_config();
        let (result, kind) = {
            let v = View {
                c: &self.content,
                s: &self.state,
                g: &self.script_locals,
                sheets,
            };
            let mut rules = MwServiceRules::new(
                &self.content.records,
                &self.content.gmst,
                &self.content.bound,
                &v,
            );
            // Crime LW-WIRE: the stolen-goods veto at Accept, a fence's price at every quote.
            rules.stolen = self.stolen_vet.as_deref();
            let env = TradeEnv {
                ctx,
                rules: &rules,
                holdings: &v,
                config: &config,
            };
            let money = MerchantMoney::of(rules.purse_base(ctx), &self.services, ctx.provider);
            let session = self
                .sessions
                .get_mut(id, ctx.player)
                .expect("checked above");
            let result: Result<Option<Settlement>, TradeRefusal> = match request {
                ServiceRequest::Stage {
                    side,
                    source,
                    stack,
                    count,
                    ..
                } => session
                    .stage(&env, *side, *source, *stack, *count)
                    .map(|_| None),
                ServiceRequest::Unstage { line, count, .. } => {
                    let line = usize::try_from(*line).unwrap_or(usize::MAX);
                    session.unstage(&env, line, *count).map(|_| None)
                }
                ServiceRequest::SetBalance { balance, .. } => {
                    session.set_balance(&config, *balance).map(|_| None)
                }
                ServiceRequest::Accept { .. } => {
                    let roll = haggle_roll(ctx.provider, id, session.attempts, ctx.tick);
                    session.accept(&env, money, roll).map(Some)
                }
                _ => unreachable!("routed by service_request"),
            };
            let kind = match &result {
                Ok(None) => quoted(session),
                Ok(Some(_)) => ServiceEventKind::TradeDone {
                    session: id,
                    balance: session.balance,
                },
                Err(reason) => ServiceEventKind::TradeRefused {
                    session: id,
                    reason: reason.clone(),
                },
            };
            (result, kind)
        };
        self.service_events.push(event(ctx, kind));
        match result {
            Ok(Some(settlement)) => {
                self.note_sold(id);
                self.sessions.close(id);
                self.settle(talk, ctx, settlement, sheets);
            }
            Ok(None) => {}
            Err(TradeRefusal::HaggleFailed { effects }) => {
                self.apply_service_effects(talk, ctx, effects, sheets);
            }
            Err(TradeRefusal::Vetoed(veto)) => {
                self.note_vetoed(id, &veto, sheets);
                self.apply_service_effects(talk, ctx, veto.effects, sheets);
            }
            Err(e) => debug!("services: {request:?} refused: {e}"),
        }
    }

    /// Crime LW-WIRE2: a vetoed deal's lines for the crime host ([`SaleVetoed`]), then the end of
    /// its session if the veto ends the trade.
    fn note_vetoed(&mut self, id: SessionId, veto: &DealVeto, sheets: &dyn MwSheets) {
        let v = View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets,
        };
        if let Some(session) = self.sessions.get(id) {
            self.vetoed_sales.push(SaleVetoed::of(session, &v, veto));
        }
        if veto.closes {
            self.sessions.close(id);
        }
    }

    /// The goods the player sells in accepted deal `id`, before anything moves ([`GoodsSold`]).
    fn note_sold(&mut self, id: SessionId) {
        let Some(session) = self.sessions.get(id) else { return };
        let mut sold: BTreeMap<&RecordId, u32> = BTreeMap::new();
        for line in session.lines.iter().filter(|l| l.side == Side::Sell) {
            *sold.entry(&line.item).or_default() += line.count;
        }
        let player = session.player;
        self.goods_sold.extend(sold.into_iter().map(|(item, count)| {
            let held = u32::try_from(self.state.pc.loadout.count(item)).unwrap_or(u32::MAX);
            GoodsSold { player, item: item.clone(), count, held }
        }));
    }

    /// An accepted deal, in the settlement's order: item and gold commands, the purse, effects.
    fn settle(
        &mut self,
        talk: &mut Talk,
        ctx: &ServiceCtx,
        settlement: Settlement,
        sheets: &dyn MwSheets,
    ) {
        for command in settlement.commands {
            if let Err(e) = self.apply_item_command(command.clone(), sheets) {
                warn!("services: settling {command:?}: {e}");
            }
        }
        self.services
            .apply_delta(ctx.provider, settlement.purse_delta);
        self.apply_service_effects(talk, ctx, settlement.effects, sheets);
    }

    /// A list purchase that passed its checks: its effects in order, then `EntryBought` and the
    /// re-listed rows (a sheet change lands on the next stat tick: [`relist_services`]).
    fn buy_listed(
        &mut self,
        talk: &mut Talk,
        ctx: &ServiceCtx,
        kind: &ServiceKind,
        entry: &EntryId,
        bought: Purchase,
        sheets: &dyn MwSheets,
    ) {
        info!(
            "services: {kind:?} {entry:?} bought from {:?} for {}",
            ctx.provider, bought.price
        );
        self.apply_service_effects(talk, ctx, bought.effects, sheets);
        let kind = ServiceEventKind::EntryBought {
            kind: kind.clone(),
            entry: entry.clone(),
            price: bought.price,
        };
        self.service_events.push(event(ctx, kind));
        self.relist(sheets, ctx.tick);
    }

    /// `advanceTime(hours)`: the hours queued for the game clock ([`advance_sky`]). With a clock
    /// and a calendar, the `MWScript` calendar globals follow the clock ([`sync_clock`], one
    /// source); without (headless, interiors before the exterior plugin), they advance here, the
    /// ones the game declares (`GameHour`, `DaysPassed`, `Day`, `Month`, `Year`;
    /// [`Rpg::game_time`] reads the first two). Single player: time passes. Also crime's jail
    /// (`mw_crime_bevy`, `LW15b`: the days pass as a rest does).
    /// TODO(co-op, services.md "Co-op"): a party rest request, the time skipped when the vote
    /// fails or is pending.
    pub fn pass_time(&mut self, hours: f32) {
        self.pass_time_ms(sf_sky_bevy::sf_ids::clock::hours_ms(f64::from(hours)));
    }

    /// [`Self::pass_time`] in whole game milliseconds, the clock's own unit: what the sky, the calendar, the script
    /// globals and the actors' schedules advance by is one number.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "calendar globals are small whole numbers stored as f32"
    )]
    pub fn pass_time_ms(&mut self, ms: u64) {
        let hours = sf_sky_bevy::GameInstant(ms).hours() as f32;
        self.sky_ms += ms;
        if self.clock_calendar {
            info!("services: {hours} h passed (the clock skips; the calendar globals follow)");
            return;
        }
        let names = CALENDAR_GLOBALS.map(id);
        let [hour, days, day, month, year] = names.each_ref().map(|n| self.global_f32(n));
        let before = Calendar {
            hour: hour.unwrap_or(0.0),
            days_passed: days.unwrap_or(0.0) as i32,
            day: day.unwrap_or(1.0) as i32,
            month: month.unwrap_or(0.0) as i32,
            year: year.unwrap_or(0.0) as i32,
        };
        let after = advance_calendar(before, hours);
        let values = [
            after.hour,
            after.days_passed as f32,
            after.day as f32,
            after.month as f32,
            after.year as f32,
        ];
        for ((name, value), declared) in names
            .into_iter()
            .zip(values)
            .zip([hour, days, day, month, year])
        {
            if declared.is_some() {
                self.state.globals.insert(name, value);
            } else {
                debug!("services: no {name} global to advance");
            }
        }
        info!("services: {hours} h passed ({before:?} -> {after:?})");
    }

    /// A declared global's value (the state's, else the record's), `None` when undeclared.
    fn global_f32(&self, name: &RecordId) -> Option<f32> {
        View {
            c: &self.content,
            s: &self.state,
            g: &self.script_locals,
            sheets: &NoSheets,
        }
        .global_value(name)
        .map(mw_rpg::GlobalNumber::as_f32)
    }

    /// The content's `DaysPassed` start global (its record value; 0 when undeclared): the value
    /// on the calendar's epoch day ([`mw_rpg::calendar::globals`]).
    #[allow(clippy::cast_possible_truncation, reason = "a whole-number global stored as f32")]
    fn start_days_passed(&self) -> i32 {
        self.content
            .global_types
            .get(&id("dayspassed"))
            .map_or(0, |g| g.as_f32() as i32)
    }

    /// An item command on the host's inventories (`MoveStack` between two of them); an actor's store it is the first to
    /// need is seeded at the player's level ([`Rpg::npc_store`]).
    fn apply_item_command(&mut self, command: RpgCommand, sheets: &dyn MwSheets) -> Result<Vec<RpgEvent>, String> {
        let holder = command.holder().ok_or("no holder")?;
        if let Some(to) = command.target() {
            if let Holder::Actor(key) = to {
                self.npc_store(key, player_level(sheets));
            }
            // Take the source out so both sides can be borrowed; put it back whatever happens.
            let mut source = self.take_character(holder).ok_or("no source")?;
            let result = self
                .character_mut(to)
                .ok_or_else(|| "no target".to_owned())
                .and_then(|target| {
                    CharacterRpg::apply_move(&mut source, target, command)
                        .map_err(|e| e.to_string())
                });
            self.put_character(holder, source);
            return result;
        }
        if let Holder::Actor(key) = holder {
            self.npc_store(key, player_level(sheets));
        }
        self.character_mut(holder)
            .ok_or("no holder")?
            .apply(command)
            .map_err(|e| e.to_string())
    }

    fn character_mut(&mut self, holder: Holder) -> Option<&mut CharacterRpg> {
        match holder {
            Holder::Player(PlayerId::HOST) => Some(&mut self.state.pc),
            Holder::Player(_) => None,
            Holder::Actor(key) => self.state.inventories.get_mut(&key),
        }
    }

    fn take_character(&mut self, holder: Holder) -> Option<CharacterRpg> {
        match holder {
            Holder::Player(PlayerId::HOST) => Some(std::mem::take(&mut self.state.pc)),
            Holder::Player(_) => None,
            Holder::Actor(key) => self.state.inventories.remove(&key),
        }
    }

    fn put_character(&mut self, holder: Holder, character: CharacterRpg) {
        match holder {
            Holder::Player(_) => self.state.pc = character,
            Holder::Actor(key) => {
                self.state.inventories.insert(key, character);
            }
        }
    }

    /// `amount` of the currency leaves the player ([`payment_command`]) into the provider's pool; nothing moves when the
    /// player does not have it. Whether it was paid. The command is on the player's own purse: it seeds no store.
    pub(super) fn pay(&mut self, ctx: &ServiceCtx, amount: i64) -> bool {
        let pay = payment_command(ctx.player, &trade_config().currency, amount);
        if let Some(Err(e)) = pay.map(|c| self.apply_item_command(c, &NoSheets)) {
            warn!("services: paying {amount}: {e}");
            return false;
        }
        self.services.apply_delta(ctx.provider, amount);
        true
    }

    /// A deal's or a list purchase's effects, in order. `Pay`: the currency leaves the player
    /// ([`payment_command`]) into the provider's pool. `Disposition`:
    /// `applyBarterDispositionChange` (module docs). `UseSkill` (a won haggle's Mercantile use,
    /// [`mw_rpg::mercantile_use`]) and `RaiseStat` (training: `RaiseSkill` from
    /// `IncreaseSource::Training`): stat ops on the player's sheet, the stat looked up by key,
    /// sent with the dialogue's other stat commands. `PassTime`: the player's rest
    /// (`StatOp::Rest`) and the clocks ([`Rpg::pass_time`]). `SetAttr` (a repaired item's condition):
    /// an item command. `Grant` (a spell bought): queued for [`teach_spells`]. Teleport is travel's own path.
    fn apply_service_effects(
        &mut self,
        talk: &mut Talk,
        ctx: &ServiceCtx,
        effects: Vec<ServiceEffect>,
        sheets: &dyn MwSheets,
    ) {
        for effect in effects {
            match effect {
                ServiceEffect::Disposition { delta } => {
                    let Some(actor) = self
                        .content
                        .actors
                        .get(&ctx.provider)
                        .filter(|a| a.facts.npc)
                    else {
                        continue;
                    };
                    let record_base = actor.base_disposition;
                    let base = record_base + self.state.npcs.modifier(ctx.provider);
                    talk.persuasion.refresh(base);
                    talk.persuasion.current += delta;
                    self.state
                        .npcs
                        .set(ctx.provider, record_base, talk.persuasion.current);
                    debug!(
                        "services: {:?}'s disposition {delta:+} (temporary)",
                        ctx.provider
                    );
                }
                ServiceEffect::UseSkill {
                    stat,
                    use_kind,
                    scale,
                } => {
                    let skill = sheets.table().and_then(|t| t.table.find(stat.as_str()));
                    let (Some(skill), Some(pk)) = (skill, player_key(ctx.player)) else {
                        warn!("services: no sheet stat {stat:?} for {:?}", ctx.player);
                        continue;
                    };
                    let ops = vec![StatOp::UseSkill {
                        skill,
                        use_kind,
                        scale,
                    }];
                    self.stat_commands.push(StatCommand::new(
                        StatOwner::Player(pk),
                        CauseKind::Dialogue,
                        ops,
                    ));
                }
                ServiceEffect::Pay { amount } => _ = self.pay(ctx, amount),
                ServiceEffect::RaiseStat { stat } => {
                    let skill = sheets.table().and_then(|t| t.table.find(stat.as_str()));
                    let (Some(skill), Some(pk)) = (skill, player_key(ctx.player)) else {
                        warn!("services: no sheet stat {stat:?} for {:?}", ctx.player);
                        continue;
                    };
                    let ops = vec![StatOp::RaiseSkill {
                        skill,
                        source: IncreaseSource::Training,
                    }];
                    self.stat_commands.push(StatCommand::new(
                        StatOwner::Player(pk),
                        CauseKind::Dialogue,
                        ops,
                    ));
                }
                ServiceEffect::PassTime { hours, sleep } => {
                    let hours = f32::from(hours);
                    if let Some(pk) = player_key(ctx.player) {
                        let ops = vec![StatOp::Rest { hours, sleep }];
                        self.stat_commands.push(StatCommand::new(
                            StatOwner::Player(pk),
                            CauseKind::Rest,
                            ops,
                        ));
                    }
                    debug!("services: only the player rests (OpenMW rests every actor in range)");
                    self.pass_time(hours);
                }
                ServiceEffect::SetAttr { holder, stack, key, value } => {
                    if let Err(e) = self.apply_item_command(RpgCommand::SetStackAttr { holder, stack, key, value }, sheets) {
                        warn!("services: {stack:?} of {holder:?}: {e}");
                    }
                }
                ServiceEffect::Grant { what } => {
                    self.paid_spells.push(PaidSpell { player: ctx.player, spell: what, sent: None });
                }
                other => debug!("services: effect {other:?} not applied (A7)"),
            }
        }
    }
}

pub(super) fn event(ctx: &ServiceCtx, kind: ServiceEventKind) -> ServiceEvent {
    ServiceEvent {
        tick: ctx.tick,
        player: ctx.player,
        provider: ctx.provider,
        kind,
    }
}

/// What a session's player sees of its staged lines and offer.
fn quoted(session: &TradeSession) -> ServiceEventKind {
    ServiceEventKind::TradeQuoted {
        session: session.id,
        lines: session.lines.clone(),
        merchant_offer: session.merchant_offer,
        balance: session.balance,
    }
}

/// Spells bought go to the player's book ([`EffectOp::Learn`], on the next fixed tick) and leave the queue once it has them.
/// `Rpg` is marked changed only when the queue changes.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn teach_spells(mut rpg: ResMut<Rpg>, sheets: DialogueSheets, tick: Option<Res<StatTick>>, mut commands: Commands) {
    let tick = tick.map_or(0, |t| u64::from(t.0));
    if !rpg.spell_orders.is_empty() {
        for order in std::mem::take(&mut rpg.spell_orders) {
            commands.write_message(order.command());
        }
    }
    if !rpg.paid_spells.iter().any(|p| p.sent.is_none() || p.settled(&sheets, tick)) {
        return;
    }
    rpg.paid_spells.retain(|p| !p.settled(&sheets, tick));
    for p in rpg.paid_spells.iter_mut().filter(|p| p.sent.is_none()) {
        p.sent = Some(tick);
        if let Some(key) = player_key(p.player) {
            let learn = EffectOp::Learn { source: p.spell.clone() };
            commands.write_message(EffectCommand::new(StatOwner::Player(key), vec![learn]));
        }
    }
}

/// Open lists re-listed when their rows changed ([`Rpg::relist`]; checked through `&Rpg`
/// first, so `Rpg` isn't marked changed every frame).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn relist_services(
    mut rpg: ResMut<Rpg>,
    sheets: DialogueSheets,
    tick: Option<Res<StatTick>>,
) {
    if rpg.lists.is_empty() {
        return;
    }
    let tick = tick.map_or(0, |t| u64::from(t.0));
    if !rpg.stale_lists(&sheets, tick).is_empty() {
        rpg.relist(&sheets, tick);
    }
}

/// [`sync_clock`]'s state: the content's `DaysPassed` start global (read once, then shifted by
/// written globals; [`mw_rpg::calendar::apply_written`]) and the five calendar globals as the
/// last sync left them (`None`: no sync yet, or no clock or calendar last frame).
#[derive(Debug, Default)]
pub(super) struct ClockSync {
    start: Option<i32>,
    synced: Option<[Option<f32>; 5]>,
}

/// [`Rpg::game_time`] follows the game clock (clock.md "Views"): the instant copied in before the
/// dialogue host runs, without marking `Rpg` changed. With the content's calendar too, the
/// `MWScript` calendar globals the game declares follow the clock ([`mw_rpg::calendar::globals`];
/// start: the content's `DaysPassed` start global), each written only when it differs.
/// `GameHour` moves every frame the clock runs, so it doesn't mark `Rpg` changed (like the
/// instant); a new day, month or year does (the screens re-lay out on changes).
///
/// One clock (clock.md "Calendar (C3)", C3c): a global that differs from what the last sync
/// wrote was written by a script or the console since, and moves the clock as `OpenMW`'s
/// `DateTimeManager` does (`GameHour` sets the hour of the day, `Day` / `Month` / `Year` the
/// date, `DaysPassed` only the count; [`mw_rpg::calendar::apply_written`]); the globals are then
/// written from the new instant as usual, so the written values hold.
#[allow(
    clippy::needless_pass_by_value, // system parameters
    clippy::cast_precision_loss,
    clippy::float_cmp,
    reason = "calendar globals are small whole numbers stored as f32"
)]
pub(super) fn sync_clock(
    mut clock: Option<ResMut<GameClock>>,
    calendar: Option<Res<CalendarView>>,
    mut sync: Local<ClockSync>,
    mut rpg: ResMut<Rpg>,
) {
    if let (Some(clock), Some(calendar), Some(synced)) = (clock.as_mut(), calendar.as_deref(), sync.synced) {
        let start = *sync.start.get_or_insert_with(|| rpg.start_days_passed());
        let current = CALENDAR_GLOBALS.map(|g| rpg.global_f32(&id(g)));
        if current != synced {
            let now = clock.now;
            let at_now = mw_rpg::calendar::globals(calendar, now, start);
            let (synced, written) = (globals_or(synced, at_now), globals_or(current, at_now));
            let (new, start) = mw_rpg::calendar::apply_written(calendar, now, start, &synced, &written);
            info!("services: calendar globals written {synced:?} -> {written:?}: the clock moves {now:?} -> {new:?}");
            if new != now {
                clock.now = new;
            }
            sync.start = Some(start);
        }
    }
    let now = clock.map(|c| c.now);
    if rpg.clock != now {
        rpg.bypass_change_detection().clock = now;
    }
    let follow = now.is_some() && calendar.is_some();
    if let Some(c) = calendar.as_ref().filter(|c| c.is_changed() || rpg.calendar.is_none()) {
        rpg.calendar = Some(CalendarView::clone(c));
        rpg.labels_version += 1;
    }
    if rpg.clock_calendar != follow {
        rpg.bypass_change_detection().clock_calendar = follow;
    }
    let (Some(now), Some(calendar)) = (now, calendar) else {
        sync.synced = None;
        return;
    };
    let start = *sync.start.get_or_insert_with(|| rpg.start_days_passed());
    let g = mw_rpg::calendar::globals(&calendar, now, start);
    let values = [g.hour, g.days_passed as f32, g.day as f32, g.month as f32, g.year as f32];
    for (i, (name, value)) in CALENDAR_GLOBALS.into_iter().zip(values).enumerate() {
        let name = id(name);
        // Undeclared globals stay undeclared; exact: the value differs or not.
        if rpg.global_f32(&name).is_some_and(|old| old != value) {
            let globals = if i == 0 {
                &mut rpg.bypass_change_detection().state.globals
            } else {
                &mut rpg.state.globals
            };
            globals.insert(name, value);
        }
    }
    sync.synced = Some(CALENDAR_GLOBALS.map(|g| rpg.global_f32(&id(g))));
}

/// A new game starts on the calendar's first day and hour, whatever the menu's backdrop or an earlier game showed.
/// The calendar globals go with the clock: left behind, [`sync_clock`] would read them as a script's writes and move
/// the clock back to them.
#[allow(clippy::cast_precision_loss, reason = "calendar globals are small whole numbers stored as f32")]
pub fn start_calendar(world: &mut World) {
    let Some(calendar) = world.get_resource::<CalendarView>().cloned() else { return };
    let start = calendar.start_instant();
    if let Some(mut clock) = world.get_resource_mut::<GameClock>() {
        clock.now = start;
    }
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        let g = mw_rpg::calendar::globals(&calendar, start, rpg.start_days_passed());
        let values = [g.hour, g.days_passed as f32, g.day as f32, g.month as f32, g.year as f32];
        for (name, value) in CALENDAR_GLOBALS.into_iter().zip(values) {
            if rpg.global_f32(&id(name)).is_some() {
                rpg.state.globals.insert(id(name), value);
            }
        }
    }
}

/// The calendar globals in `values` ([`CALENDAR_GLOBALS`] order), undeclared ones (`None`) as
/// `fallback`'s (so they never read as written).
#[allow(clippy::cast_possible_truncation, reason = "whole-number globals stored as f32")]
fn globals_or(values: [Option<f32>; 5], fallback: Calendar) -> Calendar {
    let [hour, days, day, month, year] = values;
    let whole = |v: Option<f32>, or: i32| v.map_or(or, |v| v as i32);
    Calendar {
        hour: hour.unwrap_or(fallback.hour),
        days_passed: whole(days, fallback.days_passed),
        day: whole(day, fallback.day),
        month: whole(month, fallback.month),
        year: whole(year, fallback.year),
    }
}

/// The time services passed skips the game clock ([`GameClock::skip`], clock.md: what the sky, held
/// lights, AI timers, Lua's `core.game_time()` and saves read), and the
/// span goes to [`AiTimeSkips`]: the actors fast-forward on the next tick (`MA7b`). Without a
/// clock (headless, interiors before the exterior plugin) only the `MWScript` calendar moved.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn advance_sky(mut rpg: ResMut<Rpg>, clock: Option<ResMut<GameClock>>, skips: Option<ResMut<AiTimeSkips>>) {
    if rpg.sky_ms == 0 {
        return;
    }
    let ms = std::mem::take(&mut rpg.sky_ms);
    let Some(mut clock) = clock else {
        debug!("services: no game clock; {ms} game ms passed on the MWScript calendar only");
        return;
    };
    let from = clock.now;
    clock.skip(ms);
    if let Some(mut skips) = skips {
        skips.record(from, clock.now);
    }
}

/// Queued service events go out as [`ServiceEventMessage`]s (checked before taking, so `Rpg`
/// isn't marked changed every frame).
pub(super) fn send_service_events(
    mut rpg: ResMut<Rpg>,
    mut messages: MessageWriter<ServiceEventMessage>,
    mut vetoed: MessageWriter<SaleVetoed>,
    mut sold: MessageWriter<GoodsSold>,
) {
    if rpg.service_events.is_empty() && rpg.vetoed_sales.is_empty() && rpg.goods_sold.is_empty() {
        return;
    }
    for e in rpg.take_service_events() {
        debug!("services: {e:?}");
        messages.write(ServiceEventMessage(e));
    }
    vetoed.write_batch(rpg.take_vetoed_sales());
    sold.write_batch(rpg.take_goods_sold());
}

#[cfg(test)]
pub(super) mod tests {
    //! The service host, headless: synthetic records, exact assertions. Prices without sheets
    //! are the items' base values (`MwServiceRules::quote` without barter terms).
    use std::sync::Arc;

    use mw_game_core::player::HOST_KEY;
    use mw_rpg::ATTR_RESTOCK;
    use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
    use sf_records::RecordDb;
    use sf_rpg::service::{ServiceShape, Side};
    use sf_rpg::{AttrValue, Attrs, StackId};
    use sf_rpg_ui::ActionId;
    use sf_stats_bevy::sf_stats::{Inputs, Sheet, StatOp, StatOwner};
    use tes3::esp::{
        Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterFunction,
        FilterType, FilterValue, GameSetting, GameSettingValue, LeveledItem, MiscItem, Npc, ServiceFlags,
        Weapon,
    };

    use super::super::PERSUASION_ACTION;
    use super::*;

    /// The ESM skill index of Mercantile.
    const MERCANTILE: usize = 24;
    pub(crate) const MERCHANT: ActorKey = ActorKey(1);
    const FARGOTH: ActorKey = ActorKey(2);
    pub(crate) const PLAYER: Holder = Holder::Player(PlayerId::HOST);
    pub(crate) const SELLER: Holder = Holder::Actor(MERCHANT);

    fn misc(value: u32) -> MiscItem {
        let mut m = MiscItem::default();
        m.data.value = value;
        m
    }

    /// Records: `arrille` (barters misc items, 500 gold, a bottle and a restocking pile of 5
    /// candles), `fargoth` (no services), three misc items, `sBarter` = " Trade " (trimmed on
    /// use), and optionally a "Service Refusal" INFO.
    pub(crate) fn records(refusal: Option<DialogueInfo>) -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let mut arrille = Npc {
            id: "arrille".into(),
            name: "Arrille".into(),
            ..Default::default()
        };
        arrille.ai_data.services = ServiceFlags::BARTERS_MISC_ITEMS;
        arrille.data.gold = 500;
        arrille.data.disposition = 50;
        arrille.inventory = vec![
            (1, String::from("misc_bottle").into()),
            (-5, String::from("misc_candle").into()),
        ];
        db.define(src, id("arrille"), arrille).unwrap();
        db.define(
            src,
            id("fargoth"),
            Npc {
                id: "fargoth".into(),
                name: "Fargoth".into(),
                ..Default::default()
            },
        )
        .unwrap();
        db.define(src, id("misc_bottle"), misc(10)).unwrap();
        db.define(src, id("misc_candle"), misc(3)).unwrap();
        db.define(src, id("misc_spoon"), misc(4)).unwrap();
        db.define(src, id(GOLD), misc(1)).unwrap();
        let label = GameSetting {
            id: "sBarter".into(),
            value: GameSettingValue::String(" Trade ".into()),
            ..Default::default()
        };
        db.define(src, id("sBarter"), label).unwrap();
        if let Some(info) = refusal {
            let dial = Dialogue {
                id: "Service Refusal".into(),
                dialogue_type: DialogueType2::Persuasion,
                ..Default::default()
            };
            db.define(src, mw_records::keys::info(&dial, &info), info)
                .unwrap();
            db.define(src, id("Service Refusal"), dial).unwrap();
        }
        db
    }

    /// A host over [`records`] with both NPCs registered and the player holding 100 gold and a
    /// spoon, talking to `speaker`.
    pub(crate) fn host(
        refusal: Option<DialogueInfo>,
        speaker: ActorKey,
        sheets: &dyn MwSheets,
    ) -> (Rpg, Talk, DialogueView) {
        let mut rpg = Rpg::new(Arc::new(records(refusal))).unwrap();
        assert!(rpg.add_actor(MERCHANT, &id("arrille"), "Balmora"));
        assert!(rpg.add_actor(FARGOTH, &id("fargoth"), "Seyda Neen"));
        rpg.state
            .pc
            .loadout
            .add(id(GOLD), 100, Attrs::new())
            .unwrap();
        rpg.state
            .pc
            .loadout
            .add(id("misc_spoon"), 1, Attrs::new())
            .unwrap();
        let (talk, view) = rpg.open(speaker, sheets).unwrap();
        (rpg, talk, view)
    }

    pub(crate) fn barter() -> DialogueRequest {
        DialogueRequest::Action {
            action: ActionId::new(MwService::Barter.id()),
            option: None,
        }
    }

    pub(crate) fn stack_of(rpg: &Rpg, holder: Holder, item: &str) -> StackId {
        let v = View {
            c: &rpg.content,
            s: &rpg.state,
            g: &rpg.script_locals,
            sheets: &NoSheets,
        };
        v.loadout(holder)
            .unwrap()
            .inventory()
            .stacks()
            .iter()
            .find(|s| s.item == id(item))
            .unwrap()
            .id
    }

    pub(crate) fn count(rpg: &Rpg, holder: Holder, item: &str) -> u64 {
        let v = View {
            c: &rpg.content,
            s: &rpg.state,
            g: &rpg.script_locals,
            sheets: &NoSheets,
        };
        v.loadout(holder).map_or(0, |l| l.count(&id(item)))
    }

    /// Presses Barter and returns the session it opened.
    pub(crate) fn open_barter(
        rpg: &mut Rpg,
        talk: &mut Talk,
        view: &mut DialogueView,
        sheets: &dyn MwSheets,
    ) -> SessionId {
        rpg.request_at(talk, view, &barter(), sheets, 3);
        let events = rpg.take_service_events();
        let opened = events.iter().find_map(|e| match &e.kind {
            ServiceEventKind::ServiceOpened { session, .. } => *session,
            _ => None,
        });
        opened.unwrap_or_else(|| panic!("no session: {events:?}"))
    }

    pub(crate) fn request(
        rpg: &mut Rpg,
        talk: &mut Talk,
        view: &mut DialogueView,
        r: &ServiceRequest,
        sheets: &dyn MwSheets,
    ) {
        rpg.service_request(talk, view, r, sheets, 4);
    }

    #[test]
    fn a_merchant_shows_barter_after_persuasion() {
        let (rpg, talk, view) = host(None, MERCHANT, &NoSheets);
        let ids: Vec<_> = view
            .actions()
            .iter()
            .map(|a| (a.id.clone(), a.label.clone()))
            .collect();
        assert_eq!(
            ids,
            [
                (ActionId::new(PERSUASION_ACTION), "Persuasion".into()),
                (ActionId::new("mw.barter"), "Trade".into())
            ]
        );
        assert!(view.actions()[1].is_live() && view.actions()[1].submenu.is_empty());
        assert_eq!(rpg.service_offers(&talk).len(), 1);
    }

    #[test]
    fn a_non_merchant_shows_no_service_button() {
        let (mut rpg, mut talk, mut view) = host(None, FARGOTH, &NoSheets);
        let ids: Vec<_> = view.actions().iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, [ActionId::new(PERSUASION_ACTION)]);
        // A forged Barter press for him opens nothing.
        rpg.request_at(&mut talk, &mut view, &barter(), &NoSheets, 3);
        assert_eq!(
            (rpg.take_service_events(), rpg.sessions.len()),
            (Vec::new(), 0)
        );
    }

    #[test]
    fn pressing_barter_opens_a_session_and_the_purse() {
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &NoSheets);
        rpg.request_at(&mut talk, &mut view, &barter(), &NoSheets, 3);
        let ev = |kind| ServiceEvent {
            tick: 3,
            player: PlayerId::HOST,
            provider: MERCHANT,
            kind,
        };
        let session = SessionId(0);
        assert_eq!(
            rpg.take_service_events(),
            [
                ev(ServiceEventKind::PurseRestocked { gold: 500 }),
                ev(ServiceEventKind::ServiceOpened {
                    kind: MwService::Barter.kind(),
                    shape: ServiceShape::Trade,
                    session: Some(session)
                }),
            ]
        );
        let s = rpg.trade_session(session).unwrap();
        assert_eq!(
            (s.player, s.provider, s.lines.len()),
            (PlayerId::HOST, MERCHANT, 0)
        );
        assert_eq!(rpg.services.gold(MERCHANT), Some(500));
        // The stock was seeded from the record: the candles restock.
        assert_eq!(
            (
                count(&rpg, SELLER, "misc_bottle"),
                count(&rpg, SELLER, "misc_candle")
            ),
            (1, 5)
        );
        let candles = rpg.state.inventories[&MERCHANT]
            .loadout
            .inventory()
            .get(stack_of(&rpg, SELLER, "misc_candle"))
            .unwrap()
            .attrs
            .clone();
        assert_eq!(candles, Attrs::new().with(ATTR_RESTOCK, AttrValue::Int(1)));
        // Goodbye closes it.
        rpg.request(&mut talk, &mut view, &DialogueRequest::Goodbye, &NoSheets);
        assert!(rpg.trade_session(session).is_none());
    }

    #[test]
    fn a_created_potion_can_be_sold() {
        let mut db = records(None);
        let src = db.add_source("potions", &[]);
        db.patch::<Npc>(src, &id("arrille"), |n| n.ai_data.services = ServiceFlags::BARTERS_ALCHEMY).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(MERCHANT, &id("arrille"), "Balmora"));
        let base = rpg.content.records.clone();
        let mut world = World::new();
        world.insert_resource(crate::created::CreatedRecords::new(base));
        world.insert_resource(rpg);
        let made = crate::created::get_or_create(&mut world, "ALCH", "potion", &crate::created_tests::brew("Tonic", 9)).unwrap();
        let mut rpg = world.remove_resource::<Rpg>().unwrap();
        rpg.state.pc.loadout.add(made.clone(), 1, Attrs::new()).unwrap();
        let (mut talk, mut view) = rpg.open(MERCHANT, &NoSheets).unwrap();
        let session = open_barter(&mut rpg, &mut talk, &mut view, &NoSheets);
        let stack = stack_of(&rpg, PLAYER, made.as_str());
        let stage = ServiceRequest::Stage { session, side: Side::Sell, source: PLAYER, stack, count: 1 };
        request(&mut rpg, &mut talk, &mut view, &stage, &NoSheets);
        request(&mut rpg, &mut talk, &mut view, &ServiceRequest::Accept { session }, &NoSheets);
        assert_eq!((count(&rpg, PLAYER, made.as_str()), count(&rpg, SELLER, made.as_str())), (0, 1));
        assert_eq!(count(&rpg, PLAYER, GOLD), 9, "its own value");
    }

    #[test]
    fn staging_and_accepting_moves_items_and_gold() {
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &NoSheets);
        let session = open_barter(&mut rpg, &mut talk, &mut view, &NoSheets);
        let bottle = stack_of(&rpg, SELLER, "misc_bottle");
        let candles = stack_of(&rpg, SELLER, "misc_candle");
        let spoon = stack_of(&rpg, PLAYER, "misc_spoon");
        let stage = |side, source, stack, count| ServiceRequest::Stage {
            session,
            side,
            source,
            stack,
            count,
        };
        for r in [
            stage(Side::Buy, SELLER, bottle, 1),
            stage(Side::Buy, SELLER, candles, 2),
            stage(Side::Sell, PLAYER, spoon, 1),
        ] {
            request(&mut rpg, &mut talk, &mut view, &r, &NoSheets);
        }
        // Base prices: bottle 10, two candles 6, the spoon 4: the player pays 12.
        let events = rpg.take_service_events();
        let Some(ServiceEventKind::TradeQuoted {
            lines,
            merchant_offer,
            balance,
            ..
        }) = events.last().map(|e| &e.kind)
        else {
            panic!("{events:?}")
        };
        assert_eq!(
            (
                lines.iter().map(|l| l.price).collect::<Vec<_>>(),
                *merchant_offer,
                *balance
            ),
            (vec![10, 6, 4], -12, -12)
        );
        // Staging moved nothing yet.
        assert_eq!(
            (
                count(&rpg, PLAYER, GOLD),
                count(&rpg, PLAYER, "misc_bottle")
            ),
            (100, 0)
        );

        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Accept { session },
            &NoSheets,
        );
        let done = ServiceEvent {
            tick: 4,
            player: PlayerId::HOST,
            provider: MERCHANT,
            kind: ServiceEventKind::TradeDone {
                session,
                balance: -12,
            },
        };
        assert_eq!(rpg.take_service_events(), [done]);
        assert!(
            rpg.trade_session(session).is_none(),
            "an accepted deal closes the session"
        );
        let have = |rpg: &Rpg, h, items: [&str; 4]| items.map(|i| count(rpg, h, i));
        let items = [GOLD, "misc_bottle", "misc_candle", "misc_spoon"];
        assert_eq!(have(&rpg, PLAYER, items), [88, 1, 2, 0]);
        // The candles restock (still 5); the merchant's money is its pool, not its inventory.
        assert_eq!(have(&rpg, SELLER, items), [0, 0, 5, 1]);
        assert_eq!(rpg.services.gold(MERCHANT), Some(512));
        // The bought candles are ordinary candles (one plain stack).
        let plain = rpg
            .state
            .pc
            .loadout
            .inventory()
            .get(stack_of(&rpg, PLAYER, "misc_candle"))
            .unwrap();
        assert_eq!(plain.attrs, Attrs::new());
        // Without barter terms there is no disposition effect.
        assert_eq!(rpg.state.npcs.modifier(MERCHANT), 0);
        let spoon = GoodsSold { player: PlayerId::HOST, item: id("misc_spoon"), count: 1, held: 1 };
        assert_eq!(rpg.take_goods_sold(), [spoon], "what was sold, not what was bought");
    }

    /// Bartering with somebody and searching them start from one store: levelled goods rolled, the best weapon in
    /// hand, restocking piles marked; and a mark ends with the pile it was on.
    #[test]
    fn a_store_is_the_same_whoever_opens_it_first() {
        const PEDDLER: ActorKey = ActorKey(3);
        const NOBODY: ActorKey = ActorKey(99);
        let mut db = records(None);
        let src = db.add_source("more", &[]);
        let stick = |id: &str, chop: u8| {
            let mut w = Weapon { id: id.into(), ..Default::default() };
            w.data.chop_max = chop;
            w
        };
        db.define(src, id("flat_stick"), stick("flat_stick", 2)).unwrap();
        db.define(src, id("good_stick"), stick("good_stick", 9)).unwrap();
        let grab_bag = LeveledItem { id: "grab_bag".into(), items: vec![("misc_spoon".into(), 1)], ..Default::default() };
        db.define(src, id("grab_bag"), grab_bag).unwrap();
        let carries = [(2, "flat_stick"), (-3, "good_stick"), (-2, "grab_bag"), (-5, "misc_candle"), (40, "gold_100")];
        let inventory = carries.iter().map(|&(n, i)| (n, String::from(i).into())).collect();
        db.define(src, id("peddler"), Npc { id: "peddler".into(), inventory, ..Default::default() }).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(PEDDLER, &id("peddler"), "Balmora"));

        rpg.apply_item_command(RpgCommand::AddItem { holder: Holder::Actor(PEDDLER), item: id("misc_bottle"), count: 1, attrs: Attrs::new() }, &NoSheets).unwrap();
        let bartered = rpg.state.inventories.remove(&PEDDLER).expect("its store");
        let records = rpg.content.records.clone();
        let searched = crate::body_loot::body_store(&mut rpg.state, &records, PEDDLER, mw_actors::NPC_KIND, &id("peddler"));
        searched.loadout.add(id("misc_bottle"), 1, Attrs::new()).unwrap();
        assert_eq!(bartered, *searched);

        let stacks: Vec<_> = searched.loadout.inventory().stacks().iter().map(|s| (s.item.as_str(), s.count, mw_rpg::is_restocking(&s.attrs), searched.loadout.is_equipped(s.id))).collect();
        let first = [("flat_stick", 2, false, false), ("good_stick", 2, true, false), ("good_stick", 1, true, true)];
        assert_eq!(stacks, [&first[..], &[("misc_spoon", 2, true, false), ("misc_candle", 5, true, false), (GOLD, 40, false, false), ("misc_bottle", 1, false, false)]].concat());

        // Taken, a restocking candle is a candle.
        let candle = stack_of(&rpg, Holder::Actor(PEDDLER), "misc_candle");
        crate::inventory::move_stack(&mut rpg.state, Holder::Actor(PEDDLER), PLAYER, candle, 2).unwrap();
        let mine = stack_of(&rpg, PLAYER, "misc_candle");
        assert_eq!(rpg.state.pc.loadout.inventory().get(mine).map(|s| (s.count, s.attrs.is_empty())), Some((2, true)));

        // A script that takes from somebody the talk does not know leaves no empty store for a search to find.
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: PEDDLER, speaker_base: id("peddler"), choice: None };
        let take = mw_rpg::ResultEffect::RemoveItem { target: mw_rpg::Target::Ref(NOBODY.0), item: id("misc_candle"), count: 1 };
        rpg.apply(None, &ctx, take, &NoSheets);
        assert!(!rpg.state.inventories.contains_key(&NOBODY));
    }

    /// A crime host stand-in that vetoes every deal with the confiscation label.
    struct VetoAll;

    impl mw_rpg::StolenVet for VetoAll {
        fn vet(&self, _: &mw_rpg::StolenSale<'_>, _: &[TradeLine]) -> Result<(), DealVeto> {
            Err(DealVeto {
                reason: LabelRef(id("crime.stolen.confiscate")),
                closes: true,
                effects: Vec::new(),
            })
        }
    }

    /// Crime LW-WIRE2: a vetoed Accept moves nothing and reports the deal's lines for the crime host.
    #[test]
    fn a_vetoed_sale_reports_its_lines_and_moves_nothing() {
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &NoSheets);
        rpg.stolen_vet = Some(Arc::new(VetoAll));
        let session = open_barter(&mut rpg, &mut talk, &mut view, &NoSheets);
        let spoon = stack_of(&rpg, PLAYER, "misc_spoon");
        let stage = ServiceRequest::Stage {
            session,
            side: Side::Sell,
            source: PLAYER,
            stack: spoon,
            count: 1,
        };
        request(&mut rpg, &mut talk, &mut view, &stage, &NoSheets);
        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Accept { session },
            &NoSheets,
        );
        let vetoed = rpg.take_vetoed_sales();
        assert_eq!(vetoed.len(), 1, "{vetoed:?}");
        assert_eq!(
            (vetoed[0].player, vetoed[0].merchant, vetoed[0].reason.as_str()),
            (PlayerId::HOST, MERCHANT, "crime.stolen.confiscate")
        );
        assert_eq!(
            vetoed[0]
                .lines
                .iter()
                .map(|l| (l.side, l.item.as_str(), l.count))
                .collect::<Vec<_>>(),
            [(Side::Sell, "misc_spoon", 1)]
        );
        assert_eq!(count(&rpg, PLAYER, "misc_spoon"), 1, "the veto itself moves nothing");
        assert!(rpg.trade_session(session).is_none(), "a vetoed deal closes the session");
    }

    #[test]
    fn a_refused_accept_keeps_the_session() {
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &NoSheets);
        let session = open_barter(&mut rpg, &mut talk, &mut view, &NoSheets);
        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Accept { session },
            &NoSheets,
        );
        let refused = ServiceEventKind::TradeRefused {
            session,
            reason: TradeRefusal::NothingStaged,
        };
        assert_eq!(
            rpg.take_service_events().pop().map(|e| e.kind),
            Some(refused)
        );
        let bottle = stack_of(&rpg, SELLER, "misc_bottle");
        let stage = ServiceRequest::Stage {
            session,
            side: Side::Buy,
            source: SELLER,
            stack: bottle,
            count: 1,
        };
        request(&mut rpg, &mut talk, &mut view, &stage, &NoSheets);
        // The player can't pay 10 with 5 gold.
        rpg.state.pc.loadout.remove(&id(GOLD), 95).unwrap();
        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Accept { session },
            &NoSheets,
        );
        let refused = ServiceEventKind::TradeRefused {
            session,
            reason: TradeRefusal::PlayerCantAfford { have: 5, want: 10 },
        };
        assert_eq!(
            rpg.take_service_events().pop().map(|e| e.kind),
            Some(refused)
        );
        assert_eq!(
            (
                count(&rpg, PLAYER, GOLD),
                count(&rpg, SELLER, "misc_bottle")
            ),
            (5, 1)
        );
        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Cancel { session },
            &NoSheets,
        );
        assert!(rpg.trade_session(session).is_none());
    }

    #[test]
    fn a_service_refusal_is_a_dialogue_line() {
        // Barter (choice 1) refused below disposition 100: always here.
        let mut info = DialogueInfo {
            id: "sr1".into(),
            text: "I don't trade with outlanders.".into(),
            ..Default::default()
        };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        info.data.disposition = 100;
        info.filters = vec![Filter {
            filter_type: FilterType::Function,
            function: FilterFunction::Choice,
            comparison: FilterComparison::Equal,
            value: FilterValue::Integer(1),
            ..Default::default()
        }];
        let (mut rpg, mut talk, mut view) = host(Some(info), MERCHANT, &NoSheets);
        let lines = talk.session.history().len();
        rpg.request_at(&mut talk, &mut view, &barter(), &NoSheets, 3);
        assert_eq!(talk.session.history().len(), lines + 1);
        assert_eq!(
            talk.session.history().last().unwrap().text,
            "I don't trade with outlanders."
        );
        let events = rpg.take_service_events();
        assert!(
            matches!(
                &events[..],
                [ServiceEvent {
                    kind: ServiceEventKind::ServiceRefusedLine { .. },
                    ..
                }]
            ),
            "{events:?}"
        );
        assert_eq!(rpg.sessions.len(), 0);
        assert_eq!(
            rpg.services.gold(MERCHANT),
            None,
            "a refusal restocks nothing"
        );
    }

    /// The host player's and the merchant's sheets: Personality 50 for both.
    pub(crate) struct TestSheets {
        pub(crate) table: MwTable,
        pub(crate) player: Sheet,
        pub(crate) npc: Sheet,
    }

    impl MwSheets for TestSheets {
        fn table(&self) -> Option<&MwTable> {
            Some(&self.table)
        }

        fn player(&self, player: PlayerId) -> Option<&Sheet> {
            (player == PlayerId::HOST).then_some(&self.player)
        }

        fn actor(&self, actor: ActorKey) -> Option<&Sheet> {
            (actor == MERCHANT).then_some(&self.npc)
        }
    }

    pub(crate) fn test_sheets() -> TestSheets {
        test_sheets_with(0.0)
    }

    /// [`test_sheets`] with the player's base Mercantile at `mercantile`.
    pub(crate) fn test_sheets_with(mercantile: f32) -> TestSheets {
        let table = MwTable::with_skills(std::array::from_fn(|_| SkillInfo {
            governing: 0,
            specialization: 0,
            use_values: [1.0, 0.0, 0.0, 0.0],
        }))
        .unwrap();
        let rules = openmw_rules(&table, &MwGmst::vanilla());
        let sheet = |owner| {
            let inputs = Inputs {
                is_player: matches!(owner, StatOwner::Player(_)),
                ..Inputs::default()
            };
            let mut ops = vec![StatOp::SetBase {
                stat: table.idx.attributes[6],
                value: 50.0,
            }];
            if matches!(owner, StatOwner::Player(_)) {
                ops.push(StatOp::SetBase {
                    stat: table.idx.skills[MERCANTILE],
                    value: mercantile,
                });
            }
            mw_stats::new_sheet(&table, &rules, owner, &inputs, &ops).0
        };
        let (player, npc) = (
            sheet(StatOwner::Player(HOST_KEY)),
            sheet(StatOwner::Actor(MERCHANT)),
        );
        TestSheets { table, player, npc }
    }

    #[test]
    fn a_plain_offer_deal_raises_disposition_by_one() {
        let sheets = test_sheets();
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &sheets);
        let disposition = |rpg: &Rpg, talk: &Talk| {
            MwView::disposition(
                &View {
                    c: &rpg.content,
                    s: &rpg.state,
                    g: &rpg.script_locals,
                    sheets: &sheets,
                },
                talk.session.ctx(),
            )
        };
        let before = disposition(&rpg, &talk);
        assert!((0..100).contains(&before), "room for +1: {before}");
        let session = open_barter(&mut rpg, &mut talk, &mut view, &sheets);
        let bottle = stack_of(&rpg, SELLER, "misc_bottle");
        let stage = ServiceRequest::Stage {
            session,
            side: Side::Buy,
            source: SELLER,
            stack: bottle,
            count: 1,
        };
        request(&mut rpg, &mut talk, &mut view, &stage, &sheets);
        let price = rpg.trade_session(session).unwrap().balance;
        assert!(price < 0, "the player pays: {price}");
        request(
            &mut rpg,
            &mut talk,
            &mut view,
            &ServiceRequest::Accept { session },
            &sheets,
        );
        assert!(
            rpg.trade_session(session).is_none(),
            "{:?}",
            rpg.take_service_events()
        );
        assert_eq!(count(&rpg, PLAYER, "misc_bottle"), 1);
        assert_eq!(count(&rpg, PLAYER, GOLD), 100 - price.unsigned_abs());
        // iBarterSuccessDisposition (1) on the base at once...
        assert_eq!(
            (rpg.state.npcs.modifier(MERCHANT), disposition(&rpg, &talk)),
            (1, before + 1)
        );
        // ...and temporary: goodbye drops it.
        rpg.request(&mut talk, &mut view, &DialogueRequest::Goodbye, &sheets);
        assert_eq!(rpg.state.npcs.modifier(MERCHANT), 0);
    }

    #[test]
    fn a_won_haggle_raises_the_players_mercantile_progress() {
        // Mercantile 75 (under 100, where skills stop progressing) makes the roll likely.
        let sheets = test_sheets_with(75.0);
        let (mut rpg, mut talk, mut view) = host(None, MERCHANT, &sheets);
        let session = open_barter(&mut rpg, &mut talk, &mut view, &sheets);
        let bottle = stack_of(&rpg, SELLER, "misc_bottle");
        let stage = ServiceRequest::Stage {
            session,
            side: Side::Buy,
            source: SELLER,
            stack: bottle,
            count: 1,
        };
        request(&mut rpg, &mut talk, &mut view, &stage, &sheets);
        let price = rpg.trade_session(session).unwrap().balance;
        assert!(price < -1, "the player pays: {price}");
        // One gold off: a haggle (skillGain = floor(100 / |price|) > 0 for any price up to 100).
        let ask = ServiceRequest::SetBalance {
            session,
            balance: price + 1,
        };
        request(&mut rpg, &mut talk, &mut view, &ask, &sheets);
        let before = rpg.stat_commands.len();
        let accept = ServiceRequest::Accept { session };
        for _ in 0..16 {
            request(&mut rpg, &mut talk, &mut view, &accept, &sheets);
            if rpg.trade_session(session).is_none() {
                break;
            }
            assert_eq!(
                rpg.stat_commands.len(),
                before,
                "a lost haggle uses no skill"
            );
        }
        assert!(
            rpg.trade_session(session).is_none(),
            "no roll won in 16 tries"
        );
        let used: Vec<_> = rpg.stat_commands.drain(before..).collect();
        assert_eq!(used.len(), 1, "one Mercantile use: {used:?}");
        let t = &sheets.table;
        let gain = f32::from(u8::try_from(100 / price.unsigned_abs()).unwrap());
        assert_eq!(
            (used[0].owner, used[0].cause, used[0].ops.as_slice()),
            (
                StatOwner::Player(HOST_KEY),
                CauseKind::Dialogue,
                [StatOp::UseSkill {
                    skill: t.idx.skills[MERCANTILE],
                    use_kind: 0,
                    scale: gain,
                }]
                .as_slice()
            )
        );
        // Applied to the player's sheet, the progress rises.
        let rules = openmw_rules(t, &MwGmst::vanilla());
        let mut sheet = sheets.player.clone();
        let progress = t.idx.skill_progress[MERCANTILE];
        let inputs = Inputs {
            is_player: true,
            ..Inputs::default()
        };
        let ctx = sf_stats_bevy::sf_stats::ApplyCtx {
            owner: StatOwner::Player(HOST_KEY),
            cause: sf_stats_bevy::sf_stats::Cause {
                kind: CauseKind::Dialogue,
                source: None,
                tick: 0,
            },
            inputs: &inputs,
        };
        let start = sheet.view(&t.table).base(progress);
        sf_stats_bevy::sf_stats::apply(
            &t.table,
            &rules,
            &mut sheet,
            &used[0].ops,
            &ctx,
            &mut Vec::new(),
        );
        let end = sheet.view(&t.table).base(progress);
        assert!(end > start, "Mercantile progress {start} -> {end}");
    }
}

#[cfg(test)]
mod calendar_tests {
    //! C3b-2 (clock.md "Calendar (C3)", "Morrowind"), headless and exact: the `MWScript` date
    //! globals follow the game clock through the builtin mod's Tamrielic calendar.
    use std::sync::Arc;

    use bevy_app::{App, Update};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
    use tes3::esp::{GlobalValue, GlobalVariable};

    use super::*;

    /// The builtin mod's record file (`bevyrrowind/base/records/`; no dev-dependency on `mw_mods`).
    static CALENDAR_RON: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/calendar.ron"));

    fn tamrielic() -> CalendarView {
        let mut db = RecordDb::new();
        sf_calendar::register_kinds(&mut db).unwrap();
        let src = db.add_source("mw", &[]);
        let outcome = apply_record_file(&mut db, src, &CALENDAR_RON, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        CalendarView::new(&sf_calendar::main_calendar(&db)).unwrap()
    }

    /// [`tests::records`] + Morrowind.esm's start globals (9:00, 16 Last Seed 427, day 1).
    fn rpg() -> Rpg {
        let mut db = tests::records(None);
        let src = db.add_source("globals", &[]);
        for (name, value) in [
            ("GameHour", GlobalValue::Float(9.0)),
            ("DaysPassed", GlobalValue::Short(1)),
            ("Day", GlobalValue::Short(16)),
            ("Month", GlobalValue::Short(7)),
            ("Year", GlobalValue::Short(427)),
        ] {
            let g = GlobalVariable {
                id: name.into(),
                value,
                ..Default::default()
            };
            db.define(src, id(&name.to_lowercase()), g).unwrap();
        }
        Rpg::new(Arc::new(db)).unwrap()
    }

    /// `Rpg` was marked changed in the last frame's [`sync_clock`].
    #[derive(Resource, Default)]
    struct Marked(bool);

    #[allow(clippy::needless_pass_by_value)] // system parameters
    fn note_changed(rpg: Res<Rpg>, mut marked: ResMut<Marked>) {
        marked.0 = rpg.is_changed();
    }

    /// The services' clock systems (as `dialogue::add` chains them), with the game clock at the
    /// calendar's start instant when `clock`.
    fn app(clock: bool) -> App {
        let mut app = App::new();
        let view = tamrielic();
        if clock {
            app.insert_resource(GameClock::new(view.start_instant(), 30.0));
        }
        app.insert_resource(view)
            .insert_resource(rpg())
            .init_resource::<Marked>()
            .add_systems(Update, (sync_clock, note_changed, advance_sky).chain());
        app
    }

    /// The journal dates its entries on the calendar, the first day as day 1.
    #[test]
    fn the_journal_dates_its_entries() {
        let mut app = app(true);
        app.update();
        let rpg = app.world().resource::<Rpg>();
        let day = rpg.game_time().day;
        assert_eq!(day, 0);
        assert_eq!(rpg.words.day_heading(rpg.calendar.as_ref(), day), "16 Last Seed (Day 1)");
        assert_eq!(rpg.words.day_heading(rpg.calendar.as_ref(), 16), "1 Heartfire (Day 17)");
        assert_eq!(rpg.words.day_heading(None, 0), "Day 1");
    }

    /// The five globals as scripts read them (`GameHour`, `DaysPassed`, `Day`, `Month`, `Year`).
    fn globals(app: &App) -> [Option<f32>; 5] {
        let rpg = app.world().resource::<Rpg>();
        CALENDAR_GLOBALS.map(|g| rpg.global_f32(&id(g)))
    }

    fn skip(app: &mut App, hours: u64) {
        app.world_mut().resource_mut::<GameClock>().skip(hours * MS_PER_HOUR);
    }

    /// BG-392: a new game after an earlier day (the menu's backdrop, another game) stays on the first day and hour,
    /// also when the restored baseline holds that earlier day's globals.
    #[test]
    fn a_new_game_starts_on_the_calendars_first_day() {
        let mut app = app(true);
        app.update();
        let (start, first) = (tamrielic().start_instant(), globals(&app));
        skip(&mut app, 172 * 24 + 1);
        app.update();
        let baseline = app.world().resource::<Rpg>().state.globals.clone();
        skip(&mut app, 30 * 24);
        app.update();
        app.world_mut().resource_mut::<Rpg>().state.globals = baseline;
        start_calendar(app.world_mut());
        for _ in 0..3 {
            app.update();
            assert_eq!(app.world().resource::<GameClock>().now, start);
            assert_eq!(globals(&app), first);
        }
    }

    /// `MA7b`: hours a service passed reach the AI as one skipped span, from the instant before.
    #[test]
    fn passed_hours_record_the_skip_for_the_ai() {
        let mut app = app(true);
        app.init_resource::<AiTimeSkips>();
        app.update();
        let from = app.world().resource::<GameClock>().now;
        app.world_mut().resource_mut::<Rpg>().sky_ms = 8 * MS_PER_HOUR;
        app.update();
        let to = app.world().resource::<GameClock>().now;
        assert_eq!(to, from.plus(8 * MS_PER_HOUR));
        assert_eq!(app.world().resource::<AiTimeSkips>().pending(), Some((from, to)));
    }

    #[test]
    fn the_date_globals_follow_the_game_clock() {
        let mut app = app(true);
        app.update();
        let start = [Some(9.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)];
        assert_eq!(globals(&app), start, "the start instant is the content's start date");
        assert!(
            app.world().resource::<Rpg>().state.globals.is_empty(),
            "nothing written while the values equal the records'"
        );
        // 30 h later: 15:00 on 17 Last Seed 427, the second day.
        skip(&mut app, 30);
        app.update();
        assert_eq!(globals(&app), [Some(15.0), Some(2.0), Some(17.0), Some(7.0), Some(427.0)]);
        assert!(app.world().resource::<Marked>().0, "a new day marks Rpg changed");
        // An hour on the same day moves GameHour without marking Rpg changed.
        app.update();
        assert!(!app.world().resource::<Marked>().0, "no change, no mark");
        skip(&mut app, 1);
        app.update();
        assert_eq!(globals(&app)[0], Some(16.0));
        assert!(!app.world().resource::<Marked>().0, "GameHour alone doesn't mark Rpg");
        // Across the year: 16 Last Seed 427 + 365 days.
        skip(&mut app, 365 * 24 - 31);
        app.update();
        assert_eq!(globals(&app), [Some(9.0), Some(366.0), Some(16.0), Some(7.0), Some(428.0)]);
    }

    /// A script's `set <global> to <value>` (the runner's `ResultEffect::SetGlobal`).
    fn set_global(app: &mut App, name: &str, value: f32) {
        app.world_mut().resource_mut::<Rpg>().state.globals.insert(id(name), value);
    }

    #[test]
    fn a_script_writing_the_date_globals_moves_the_game_clock() {
        let mut app = app(true);
        app.update();
        // `set GameHour to 20` at 9:00: the clock jumps to 20:00 the same day, and stays.
        set_global(&mut app, "gamehour", 20.0);
        app.update();
        assert_eq!(app.world().resource::<GameClock>().now.0, 20 * MS_PER_HOUR);
        for _ in 0..3 {
            app.update();
            assert_eq!(globals(&app), [Some(20.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)]);
        }
        // Back within the day, then the clock runs on from there.
        set_global(&mut app, "gamehour", 7.0);
        app.update();
        skip(&mut app, 1);
        app.update();
        assert_eq!(globals(&app)[0], Some(8.0), "the clock runs on from the written hour");
        // `set Day to 20`: 20 Last Seed at the current hour; DaysPassed doesn't count it.
        set_global(&mut app, "day", 20.0);
        app.update();
        assert_eq!(globals(&app), [Some(8.0), Some(1.0), Some(20.0), Some(7.0), Some(427.0)]);
        assert_eq!(app.world().resource::<GameClock>().now.0, (4 * 24 + 8) * MS_PER_HOUR);
        // A day later DaysPassed counts on from there.
        skip(&mut app, 24);
        app.update();
        assert_eq!(globals(&app), [Some(8.0), Some(2.0), Some(21.0), Some(7.0), Some(427.0)]);
    }

    #[test]
    fn a_service_passing_time_moves_the_globals_through_the_clock() {
        let mut app = app(true);
        app.update();
        let before = app.world().resource::<GameClock>().now;
        app.world_mut().resource_mut::<Rpg>().pass_time(8.0);
        assert_eq!(
            globals(&app),
            [Some(9.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)],
            "the globals don't move on their own"
        );
        // This frame's `advance_sky` skips the clock; the next sync writes the globals.
        app.update();
        let now = app.world().resource::<GameClock>().now;
        assert_eq!(now.0 - before.0, 8 * MS_PER_HOUR, "the game clock skipped exactly 8 h");
        app.update();
        assert_eq!(globals(&app), [Some(17.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)]);
        // 8 h more crosses midnight: one source, so the day rolls with the clock.
        app.world_mut().resource_mut::<Rpg>().pass_time(8.0);
        app.update();
        app.update();
        assert_eq!(globals(&app), [Some(1.0), Some(2.0), Some(17.0), Some(7.0), Some(427.0)]);
    }

    #[test]
    fn without_a_clock_services_advance_the_globals_themselves() {
        let mut app = app(false);
        app.update();
        app.world_mut().resource_mut::<Rpg>().pass_time(8.0);
        assert_eq!(globals(&app), [Some(17.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)]);
        app.update();
        assert_eq!(
            globals(&app),
            [Some(17.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)],
            "no clock, no sync"
        );
    }
}
