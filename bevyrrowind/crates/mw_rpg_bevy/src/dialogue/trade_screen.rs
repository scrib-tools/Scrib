//! The trade screen over the dialogue (slice TR2, services.md "Screens"): the stock
//! `sf_ui_screens` [`TradeScreen`] on the barter session [`Rpg`] opened, as the container
//! window is opened over a container (`inventory_ui.rs`).
//!
//! - **Open**: a `ServiceOpened` event with a session ([`ServiceEventMessage`], the Barter
//!   button) for the conversation's speaker pushes [`TRADE_SCREEN`] over the dialogue (both are
//!   Menu screens: the trade window is the input target, the dialogue waits under it). Its
//!   panes are the speaker's store and the player's loadout, its price columns and the
//!   merchant's money [`Rpg::trade_quotes`].
//! - **Requests in** ([`host_trade`]): the screen's [`ServiceScreenEvent`] requests go to
//!   [`Rpg::service_request`] with the conversation, as `host_dialogue` routes the dialogue's.
//! - **Events out** ([`trade_events`]): `TradeQuoted`, `TradeRefused`, `TradeDone` and
//!   `PurseRestocked` feed the view (`TradeView::apply_event`); both panes re-sync and are
//!   re-priced when the RPG state changes (staging, a settled deal, a script).
//! - **Terms** ([`host_trade`], after the frame's requests): the columns and the staged lines also follow what the prices
//!   hang on without the RPG state: both sheets' skill, luck, personality and breath ([`BarterTerms`], compared every
//!   frame). The lines' new prices come as `TradeQuoted`, a haggled margin stays ([`Rpg::requote_trade`]).
//! - **What an item says**: the crate's catalog ([`CarryCatalog`]) describes both panes, with its numbers and their names;
//!   the item in the middle is compared with what the player wears as `inventory_ui::compare_loot` does it ([`compare`]).
//! - **Vetoes** ([`tell_vetoes`]): the reason's Fluent text (its label with `-` for `.`) shows on the deal bar, and the
//!   offer stays; a veto that ends the trade (stolen goods back at their owner) shows it as a toast, the bar being gone.
//! - **Close**: an accepted deal closes the session (`OpenMW` `TradeWindow::onOfferButtonClicked`
//!   closes the barter window, `apps/openmw/mwgui/tradewindow.cpp`, commit
//!   `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`), so `TradeDone` closes the screen back to the
//!   dialogue; Cancel and Back close it through the screen (the host drops the session on its
//!   `Cancel`); a closed dialogue (goodbye, which drops the sessions) closes it too
//!   ([`close_trade`]).
//!
//! Net-ready (services.md "Co-op"): the screen only sends requests, the host owns the session,
//! and the view changes only from the host's events.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_rpg::BarterTerms;
use sf_rpg::service::{ServiceEventKind, ServiceShape, SessionId, TradeRefusal};
use sf_rpg::{ActorKey, PlayerId, StackId};
use sf_rpg_ui::{TradePane, TradeView};
use sf_stats_bevy::StatTick;
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::ItemCatalog;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_records::RecordDb;
use sf_ui_screens::{
    DialogueScreen, ScreenSystems, ServiceIntent, ServiceLabels, ServiceScreenEvent, TradeScreen,
};

use super::services::{ServiceEventMessage, TradeQuotes, send_service_events, trade_config};
use super::{ActiveTalk, DialogueSheets, Rpg, host_dialogue};
use crate::inventory_ui::{CarryCatalog, CarryRecords, PcSlots, container_view, inventory_data, player_view};
use crate::item_magic::ItemMagic;
use crate::window_work::{WindowWork, came};

/// The trade screen's id (`records/screens.ron`).
pub const TRADE_SCREEN: &str = "trade";

/// On a trade screen's root: the session it shows and its provider.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenTrade {
    pub session: SessionId,
    pub provider: ActorKey,
}

/// On a trade screen's root: the terms its columns and staged lines were last quoted with.
#[derive(Component, Clone, Copy, Debug)]
struct QuotedWith(Option<BarterTerms>);

/// On a trade screen's root: the item [`compare`] last answered for.
#[derive(Component, Clone, Copy, Debug, Default)]
struct ComparedAt(Option<(TradePane, StackId)>);

/// The trade screen's hosting, from `inventory_ui::add` (it needs the item records and the
/// player's slots).
pub fn add(app: &mut App) {
    app.add_systems(
        Update,
        (
            host_trade
                .after(ScreenSystems::Input)
                .after(host_dialogue)
                .before(send_service_events),
            (tell_vetoes, trade_events, compare, close_trade)
                .chain()
                .after(send_service_events)
                .before(ScreenSystems::Sync)
                .in_set(WindowWork::Trade)
                .run_if(at_work),
        ),
    );
}

/// Whether a trade is open, or the host said something of a service ([`crate::window_work`]).
fn at_work(mut events: MessageReader<ServiceEventMessage>, trades: Query<(), With<OpenTrade>>) -> bool {
    came(&mut events) || !trades.is_empty()
}

/// The simulation tick the requests apply at (seeds haggle rolls), 0 without the stats plugin.
fn tick_of(tick: Option<&StatTick>) -> u64 {
    tick.map_or(0, |t| u64::from(t.0))
}

/// The screen's requests → [`Rpg::service_request`] with the open conversation; then everything quoted again if the
/// terms moved, so an accepted deal is the one that was shown.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_trade(
    mut events: MessageReader<ServiceScreenEvent>,
    mut rpg: ResMut<Rpg>,
    active: Option<ResMut<ActiveTalk>>,
    mut trades: Query<(&mut TradeScreen, &OpenTrade, &mut QuotedWith)>,
    mut dialogues: Query<&mut DialogueScreen>,
    sheets: DialogueSheets,
    tick: Option<Res<StatTick>>,
) {
    let Some(mut active) = active else {
        events.clear();
        return;
    };
    let tick = tick_of(tick.as_deref());
    let Ok(mut window) = dialogues.get_mut(active.screen) else {
        events.clear();
        return;
    };
    for event in events.read() {
        match &event.intent {
            ServiceIntent::Request(request) if trades.contains(event.screen) => {
                rpg.service_request(&mut active.talk, &mut window.view, request, &sheets, tick);
                // A deal changes how much the merchant likes the player, and the player's gold.
                rpg.refresh_actions(&active.talk, &mut window.view, &sheets);
            }
            // The list screen's requests and Close: `service_list_screen.rs`.
            ServiceIntent::Request(_) | ServiceIntent::Close => {}
        }
    }
    for (mut screen, open, mut quoted) in &mut trades {
        let now = rpg.barter_terms_with(open.provider, &sheets);
        if quoted.0 == now {
            continue;
        }
        quoted.0 = now;
        // Changed only with a price: most steps of a returning breath round to the same gold.
        if rpg.bypass_change_detection().requote_trade(open.session, &sheets, tick) {
            rpg.set_changed();
        }
        let Some(quotes) = rpg.trade_quotes(open.session, &sheets, tick) else { continue };
        for (pane, prices) in [(TradePane::Provider, quotes.provider), (TradePane::Player, quotes.player)] {
            if prices.iter().any(|&(stack, price)| screen.view.price(pane, stack) != price) {
                screen.view.set_prices(pane, prices);
            }
        }
    }
}

/// A new trade view over session `session` with `provider`, its stacks described by `items`, synced and priced; `None`
/// without the provider's store or the session.
pub fn trade_view(
    rpg: &Rpg,
    db: &RecordDb,
    items: &dyn ItemCatalog,
    slots: &PcSlots,
    session: SessionId,
    provider: ActorKey,
    quotes: TradeQuotes,
) -> Option<TradeView> {
    let store = rpg.state.inventories.get(&provider)?;
    let stock = container_view(db, items, &slots.0, provider, store);
    let mine = player_view(db, items, &slots.0, &rpg.state.pc);
    let mut view = TradeView::new(session, stock, mine, &trade_config(), quotes.money);
    view.set_prices(TradePane::Provider, quotes.provider);
    view.set_prices(TradePane::Player, quotes.player);
    Some(view)
}

/// Re-syncs both panes of `screen` from the RPG state and re-sends their prices.
#[allow(clippy::too_many_arguments)] // what a pane is built from
fn refresh(
    screen: &mut TradeScreen,
    open: OpenTrade,
    rpg: &Rpg,
    db: &RecordDb,
    magic: &ItemMagic,
    slots: &PcSlots,
    sheets: &DialogueSheets,
    tick: u64,
    switched: bool,
) {
    let catalog = CarryCatalog { db, data: &screen.data, equip: None };
    let items = &magic.over(&catalog);
    let sync = if switched { TradeView::refresh } else { TradeView::sync };
    if let Some(store) = rpg.state.inventories.get(&open.provider) {
        sync(&mut screen.view, TradePane::Provider, &store.loadout, &slots.0, items);
    }
    sync(&mut screen.view, TradePane::Player, &rpg.state.pc.loadout, &slots.0, items);
    if let Some(quotes) = rpg.trade_quotes(open.session, sheets, tick) {
        screen.view.set_prices(TradePane::Provider, quotes.provider);
        screen.view.set_prices(TradePane::Player, quotes.player);
    }
}

/// Host events → the trade screens: `ServiceOpened` with a session opens one over the
/// dialogue, the session's events feed its view, `TradeDone` closes it; panes and prices
/// follow the RPG state.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn trade_events(
    mut commands: Commands,
    mut events: MessageReader<ServiceEventMessage>,
    rpg: Res<Rpg>,
    active: Option<Res<ActiveTalk>>,
    records: CarryRecords,
    live: Option<Res<LiveRecords>>,
    slots: Res<PcSlots>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    mut screens: Query<(&mut TradeScreen, &OpenTrade)>,
    sheets: DialogueSheets,
    tick: Option<Res<StatTick>>,
    magic: ItemMagic,
) {
    let tick = tick_of(tick.as_deref());
    let db = records.db();
    // A saved record file gives new names and numbers.
    let reloaded = live.is_some_and(|live| live.is_changed());
    let switched = magic.switched() || reloaded;
    let mut changed = rpg.is_changed() || switched;
    for ServiceEventMessage(event) in events.read().filter(|e| e.0.player == PlayerId::HOST) {
        match &event.kind {
            ServiceEventKind::ServiceOpened {
                shape: ServiceShape::Trade,
                session: Some(session),
                ..
            } => {
                let speaker = active.as_deref().map(|a| a.talk.speaker);
                if speaker != Some(event.provider) {
                    warn!(
                        "trade: {session:?} with {:?} outside its conversation",
                        event.provider
                    );
                    continue;
                }
                if stack
                    .0
                    .top(Layer::Menu)
                    .is_none_or(|top| top.id.as_str() != "dialogue")
                {
                    info!("trade: {session:?} not shown, another menu is over the dialogue");
                    continue;
                }
                let data = inventory_data(db);
                let view = rpg.trade_quotes(*session, &sheets, tick).and_then(|quotes| {
                    let catalog = CarryCatalog { db, data: &data, equip: None };
                    trade_view(&rpg, db, &magic.over(&catalog), &slots, *session, event.provider, quotes)
                });
                let Some(view) = view else {
                    warn!(
                        "trade: {session:?} with {:?} has no session or store",
                        event.provider
                    );
                    continue;
                };
                let title = rpg
                    .actor_name(event.provider)
                    .unwrap_or_default()
                    .to_owned();
                let open = OpenTrade {
                    session: *session,
                    provider: event.provider,
                };
                commands.spawn((
                    UiScreenRoot(TRADE_SCREEN.into()),
                    TradeScreen::new(view).with_title(title).with_data(data),
                    open,
                    QuotedWith(rpg.barter_terms_with(event.provider, &sheets)),
                    ComparedAt::default(),
                ));
                if let Err(e) = stack.0.push(&registry.0, TRADE_SCREEN) {
                    warn!("trade: {e:?}");
                }
            }
            kind => {
                for (mut screen, open) in &mut screens {
                    if open.provider != event.provider || !screen.view.apply_event(kind) {
                        continue;
                    }
                    if matches!(kind, ServiceEventKind::TradeDone { session, .. } if *session == open.session)
                    {
                        info!("trade: deal done with {:?}", open.provider);
                        stack.0.close(TRADE_SCREEN);
                    }
                    changed = true;
                }
            }
        }
    }
    if changed {
        for (mut screen, open) in &mut screens {
            if reloaded {
                screen.data = inventory_data(db);
            }
            refresh(&mut screen, *open, &rpg, db, &magic, &slots, &sheets, tick, switched);
        }
    }
}

/// Compares the item in the middle, of either side, with what the player wears: when it is another one, and when the RPG
/// state or the records change (another piece worn, one worn down). The crate's path: `InventoryView::compare_with`.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn compare(
    rpg: Res<Rpg>,
    records: CarryRecords,
    live: Option<Res<LiveRecords>>,
    mut screens: Query<(&mut TradeScreen, &OpenTrade, &mut ComparedAt)>,
) {
    let Some(equip) = records.equip() else { return };
    let changed = rpg.is_changed() || live.is_some_and(|live| live.is_changed());
    let worn = &rpg.state.pc.loadout;
    for (mut screen, open, mut at) in &mut screens {
        let about = screen.about();
        if !changed && about == at.0 {
            continue;
        }
        at.0 = about;
        let compare = about.and_then(|(pane, stack)| {
            let from = match pane {
                TradePane::Provider => &rpg.state.inventories.get(&open.provider)?.loadout,
                TradePane::Player => worn,
            };
            let catalog = CarryCatalog { db: records.db(), data: &screen.data, equip: None };
            let [of, mine] = [pane, TradePane::Player].map(|pane| screen.view.pane(pane));
            Some((pane, of.compare_with(stack, from, mine, worn, equip, &catalog)?))
        });
        if screen.compare != compare {
            screen.compare = compare;
        }
    }
}

/// Why the provider vetoed the host player's deal, in the player's language (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_vetoes(
    mut events: MessageReader<ServiceEventMessage>,
    localizer: Option<Res<UiLocalizer>>,
    mut labels: Option<ResMut<ServiceLabels>>,
    mut toasts: Option<ResMut<Toasts>>,
) {
    for ServiceEventMessage(event) in events.read().filter(|e| e.0.player == PlayerId::HOST) {
        let ServiceEventKind::TradeRefused { reason: TradeRefusal::Vetoed(veto), .. } = &event.kind else { continue };
        let key = veto.reason.0.as_str().replace('.', "-");
        let text = localizer.as_ref().map_or_else(|| key.clone(), |l| l.0.format(&key, None).into_owned());
        info!("trade: {:?} refuses the deal ({})", event.provider, veto.reason.0.as_str());
        if let Some(toasts) = toasts.as_mut().filter(|_| veto.closes) {
            toasts.push(text.clone());
        }
        if let Some(labels) = labels.as_mut() {
            labels.texts.insert(veto.reason.0.clone(), text);
        }
    }
}

/// Trade screens follow their dialogue: a closed dialogue (goodbye) closes the trade screen,
/// a closed view (Cancel, a veto) closes it (the router despawns a closed root).
fn close_trade(mut stack: ResMut<ScreenStackRes>, roots: Query<&TradeScreen, With<OpenTrade>>) {
    for screen in &roots {
        if !stack.0.is_open("dialogue") || screen.view.is_closed() {
            stack.0.close(TRADE_SCREEN);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The trade screen over the dialogue, headless: the host's dialogue and trade systems
    //! over synthetic records (`services.rs` tests), exact assertions. No sheets: prices are
    //! the items' base values.
    use std::sync::Arc;

    use mw_rpg::NoSheets;
    use sf_records::RecordId;
    use sf_rpg::service::{ServiceRequest, Side};
    use sf_rpg::{Holder, StackId};
    use sf_rpg_ui::DialogueRequest;
    use sf_stats_bevy::Stats;
    use sf_ui_screens::{DialogueRequestEvent, DialogueScreen};

    use super::super::services::tests::{
        MERCHANT, PLAYER, SELLER, barter, count, records, stack_of, test_sheets_with,
    };
    use super::super::{add_ui_router, end_closed_talk};
    use super::*;
    use crate::inventory::{GOLD, ItemRecords};

    /// An app with the dialogue's and the trade screen's host systems, the player (100 gold, a
    /// spoon) talking to the merchant.
    fn app() -> (App, Entity) {
        app_with(|_| {})
    }

    /// [`app`] with what `more` adds before it is finished.
    fn app_with(more: impl FnOnce(&mut App)) -> (App, Entity) {
        app_over(records(None), more)
    }

    /// [`app_with`] over the records `db`.
    fn app_over(db: RecordDb, more: impl FnOnce(&mut App)) -> (App, Entity) {
        let db = Arc::new(db);
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(rpg.add_actor(MERCHANT, &RecordId::new("arrille"), "Balmora"));
        for (item, n) in [(GOLD, 100), ("misc_spoon", 1)] {
            rpg.state
                .pc
                .loadout
                .add(RecordId::new(item), n, sf_rpg::Attrs::new())
                .unwrap();
        }
        let (talk, view) = rpg.open(MERCHANT, &NoSheets).unwrap();
        let mut app = App::new();
        add_ui_router(&mut app);
        app.add_message::<ServiceEventMessage>()
            .add_message::<crate::dialogue::SaleVetoed>()
            .add_message::<crate::dialogue::GoodsSold>()
            .add_message::<ServiceScreenEvent>()
            .add_message::<DialogueRequestEvent>()
            .insert_resource(rpg)
            .insert_resource(ItemRecords(db))
            .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
            .init_resource::<ScreenStackRes>()
            .init_resource::<PcSlots>()
            .add_systems(
                Update,
                (host_dialogue, end_closed_talk, send_service_events).chain(),
            );
        add(&mut app);
        more(&mut app);
        let screen = app
            .world_mut()
            .spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view)))
            .id();
        app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
        app.world_mut()
            .resource_mut::<ScreenStackRes>()
            .0
            .push(&mw_boot_bevy::ui_screens::screens(), "dialogue")
            .unwrap();
        app.finish();
        (app, screen)
    }

    fn say(app: &mut App, screen: Entity, request: DialogueRequest) {
        app.world_mut()
            .write_message(DialogueRequestEvent { screen, request });
        app.update();
    }

    fn trade(app: &mut App) -> Option<(Entity, OpenTrade)> {
        let mut q = app.world_mut().query::<(Entity, &OpenTrade)>();
        q.iter(app.world()).map(|(e, o)| (e, *o)).next()
    }

    fn view(app: &mut App, screen: Entity) -> &mut TradeView {
        &mut app
            .world_mut()
            .get_mut::<TradeScreen>(screen)
            .unwrap()
            .into_inner()
            .view
    }

    fn request(app: &mut App, screen: Entity, request: ServiceRequest) {
        app.world_mut().write_message(ServiceScreenEvent {
            screen,
            intent: ServiceIntent::Request(request),
        });
        app.update();
    }

    fn is_open(app: &App, id: &str) -> bool {
        app.world().resource::<ScreenStackRes>().0.is_open(id)
    }

    fn stack(app: &App, holder: Holder, item: &str) -> StackId {
        stack_of(app.world().resource::<Rpg>(), holder, item)
    }

    /// (item, count, price) of a pane's shown rows.
    fn rows(view: &mut TradeView, pane: TradePane) -> Vec<(String, u32, Option<i64>)> {
        let rows = view.rows(pane);
        let item = |stack| {
            view.pane(pane)
                .row(stack)
                .map(|r| r.stack.item.as_str().to_owned())
                .unwrap_or_default()
        };
        rows.into_iter()
            .map(|r| (item(r.stack), r.available, r.price))
            .collect()
    }

    /// Barter, then the trade screen on top of the dialogue.
    fn open_trade(app: &mut App, dialogue: Entity) -> (Entity, OpenTrade) {
        say(app, dialogue, barter());
        app.update();
        let opened = trade(app).expect("Barter opened the trade screen");
        let layer = app
            .world()
            .resource::<ScreenStackRes>()
            .0
            .layer(Layer::Menu)
            .iter()
            .map(|s| s.id.as_str().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(layer, ["dialogue", TRADE_SCREEN], "over the dialogue");
        opened
    }

    #[test]
    fn barter_opens_the_trade_screen_with_both_panes_priced() {
        let (mut app, dialogue) = app();
        let (screen, open) = open_trade(&mut app, dialogue);
        assert_eq!(
            open,
            OpenTrade {
                session: SessionId(0),
                provider: MERCHANT
            }
        );
        let root = app.world().get::<UiScreenRoot>(screen).unwrap().0.clone();
        assert_eq!(root.as_str(), TRADE_SCREEN);
        assert_eq!(
            app.world().get::<TradeScreen>(screen).unwrap().title,
            "Arrille"
        );
        let view = view(&mut app, screen);
        assert_eq!(view.session(), SessionId(0));
        // The merchant's seeded stock at base prices; the player's items without the gold.
        let mut stock = rows(view, TradePane::Provider);
        stock.sort();
        assert_eq!(
            stock,
            [
                ("misc_bottle".into(), 1, Some(10)),
                ("misc_candle".into(), 5, Some(15))
            ]
        );
        assert_eq!(
            rows(view, TradePane::Player),
            [("misc_spoon".into(), 1, Some(4))]
        );
        assert_eq!((view.player_gold(), view.merchant_gold()), (100, Some(500)));
        assert!(
            view.rows(TradePane::Player)
                .iter()
                .all(|r| r.blocked.is_none())
        );
    }

    /// A stack partly in the deal says what is left of it and what that costs; back out of the deal, all of it again.
    #[test]
    fn a_stack_partly_in_the_deal_is_priced_by_what_is_left() {
        let (mut app, dialogue) = app();
        let (screen, OpenTrade { session, .. }) = open_trade(&mut app, dialogue);
        let candle = stack(&app, SELLER, "misc_candle");
        let row = |app: &mut App| rows(view(app, screen), TradePane::Provider).into_iter().find(|r| r.0 == "misc_candle").unwrap();
        assert_eq!(row(&mut app), ("misc_candle".into(), 5, Some(15)));
        request(&mut app, screen, ServiceRequest::Stage { session, side: Side::Buy, source: SELLER, stack: candle, count: 2 });
        app.update();
        assert_eq!(row(&mut app), ("misc_candle".into(), 3, Some(9)));
        assert_eq!(view(&mut app, screen).deal().buy_total, 6, "the rest and the deal make the whole");
        request(&mut app, screen, ServiceRequest::Unstage { session, line: 0, count: 2 });
        app.update();
        assert_eq!(row(&mut app), ("misc_candle".into(), 5, Some(15)));
    }

    /// How often a trade screen was written.
    #[derive(Resource, Default)]
    struct Written(u32);

    /// [`app`] with live sheets, a poor trader's for the player, and [`Written`]; also the player's entity and a skilled
    /// trader's sheet.
    fn app_with_sheets() -> (App, Entity, Entity, sf_stats_bevy::sf_stats::Sheet) {
        use mw_game_core::player::HOST_KEY;
        use sf_stats_bevy::sf_stats::{Inputs, StatOwner};
        use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes};
        let (mut app, dialogue) = app_with(|app| {
            app.add_plugins(SfStatsPlugin);
        });
        let [poor, skilled] = [0.0, 80.0].map(test_sheets_with);
        let gmst = mw_stats::MwGmst::vanilla();
        let table = Arc::new(poor.table);
        let rules = StatRules(Arc::new(mw_stats::openmw_rules(&table, &gmst)));
        let db = app.world().resource::<ItemRecords>().0.clone();
        app.insert_resource(StatTableRes(Arc::new(table.table.clone())))
            .insert_resource(rules)
            .insert_resource(crate::stats::MwStats { table, gmst, db })
            .init_resource::<Written>()
            .add_systems(Last, |q: Query<(), Changed<TradeScreen>>, mut n: ResMut<Written>| n.0 += u32::from(!q.is_empty()));
        let pc = Inputs { is_player: true, ..Inputs::default() };
        let player = app.world_mut().spawn(Stats::new(StatOwner::Player(HOST_KEY), poor.player, pc)).id();
        app.world_mut().spawn(Stats::new(StatOwner::Actor(MERCHANT), poor.npc, Inputs::default()));
        app.update();
        (app, dialogue, player, skilled.player)
    }

    /// Runs a hundred frames; in how many a trade screen was written.
    fn written_in_a_hundred(app: &mut App) -> u32 {
        app.world_mut().resource_mut::<Written>().0 = 0;
        for _ in 0..100 {
            app.update();
        }
        app.world().resource::<Written>().0
    }

    /// Both price columns follow the sheets while the window is open, though a sheet does not mark `Rpg` as changed; with
    /// the sheets at rest the view is not written.
    #[test]
    fn open_prices_follow_the_sheets_and_rest_with_them() {
        let (mut app, dialogue, player, skilled) = app_with_sheets();
        let (screen, _) = open_trade(&mut app, dialogue);
        let prices = |app: &mut App| {
            [TradePane::Provider, TradePane::Player].map(|p| rows(view(app, screen), p).iter().map(|r| r.2.unwrap()).sum::<i64>())
        };
        let before = prices(&mut app);
        app.update();
        assert_eq!(written_in_a_hundred(&mut app), 0, "a hundred frames with nothing changed");
        app.world_mut().get_mut::<Stats>(player).unwrap().sheet = skilled;
        app.update();
        let after = prices(&mut app);
        assert!(after[0] < before[0] && after[1] >= before[1], "a better trader pays less and gets no less: {before:?} {after:?}");
    }

    /// Lines on the deal bar follow the sheets in the same frame as the columns, a haggled margin stays, and the deal
    /// settles at the price shown.
    #[test]
    fn a_staged_deal_follows_the_sheets_and_settles_at_the_price_shown() {
        let (mut app, dialogue, player, skilled) = app_with_sheets();
        let poor = app.world().get::<Stats>(player).unwrap().sheet.clone();
        let (screen, OpenTrade { session, .. }) = open_trade(&mut app, dialogue);
        let bottle = stack(&app, SELLER, "misc_bottle");
        let price = |app: &mut App| view(app, screen).price(TradePane::Provider, bottle).unwrap();
        // The bar (its one line, the offer, the balance) and the host's session, which must agree.
        let bar = |app: &mut App| {
            let deal = view(app, screen).deal();
            let s = app.world().resource::<Rpg>().trade_session(session).unwrap();
            assert_eq!((s.lines[0].price, s.merchant_offer, s.balance), (deal.buy_total, deal.merchant_offer, deal.balance));
            (deal.buy_total, deal.balance)
        };
        let old = price(&mut app);
        request(&mut app, screen, ServiceRequest::Stage { session, side: Side::Buy, source: SELLER, stack: bottle, count: 1 });
        assert_eq!(bar(&mut app), (old, -old));
        app.update();
        assert_eq!(written_in_a_hundred(&mut app), 0, "a staged line rests too");
        app.world_mut().get_mut::<Stats>(player).unwrap().sheet = skilled;
        app.update();
        let new = price(&mut app);
        assert!(new < old, "a better trader pays less: {old} {new}");
        assert_eq!(bar(&mut app), (new, -new));
        app.update();
        assert_eq!(written_in_a_hundred(&mut app), 0, "and rests again");
        // Two less than asked, then the old sheet: still two less.
        request(&mut app, screen, ServiceRequest::SetBalance { session, balance: 2 - new });
        assert_eq!(bar(&mut app), (new, 2 - new));
        app.world_mut().get_mut::<Stats>(player).unwrap().sheet = poor;
        app.update();
        assert_eq!(bar(&mut app), (old, 2 - old), "the margin stays");
        request(&mut app, screen, ServiceRequest::SetBalance { session, balance: -old });
        request(&mut app, screen, ServiceRequest::Accept { session });
        let rpg = app.world().resource::<Rpg>();
        assert_eq!([GOLD, "misc_bottle"].map(|i| count(rpg, PLAYER, i)), [100 - u64::try_from(old).unwrap(), 1]);
    }

    /// A crime host stand-in: the spoon is stolen, from this merchant when `.0`.
    struct SpoonIsStolen(bool);

    impl mw_rpg::StolenVet for SpoonIsStolen {
        fn vet(&self, _: &mw_rpg::StolenSale<'_>, lines: &[sf_rpg::service::TradeLine]) -> Result<(), sf_rpg::service::DealVeto> {
            if !lines.iter().any(|l| l.item.as_str() == "misc_spoon") {
                return Ok(());
            }
            let reason = if self.0 { "crime.stolen.confiscate" } else { "crime.stolen.refuse" };
            let reason = sf_rpg::service::LabelRef(RecordId::new(reason));
            Err(sf_rpg::service::DealVeto { reason, closes: self.0, effects: Vec::new() })
        }
    }

    /// BG-144: a refused stolen piece keeps the window, the offer and says why in the shipped words; with the piece
    /// taken out the rest of the deal goes through. Its owner's veto ends the trade and says why over the dialogue.
    #[test]
    fn a_stolen_piece_is_refused_with_its_reason_and_the_deal_goes_on_without_it() {
        for confiscate in [false, true] {
            let (mut app, dialogue) = app();
            let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
            let path = "l10n/en/bevyrrowind.ftl";
            let source = sf_ui::L10nSource { mod_id: "game".into(), locale: en.clone(), path: path.into(), text: mw_base::GAME.text(path) };
            let (l, _) = sf_ui::Localizer::build(&[en], &[source], false);
            app.insert_resource(UiLocalizer(l)).init_resource::<ServiceLabels>().init_resource::<Toasts>();
            app.world_mut().resource_mut::<Rpg>().stolen_vet = Some(Arc::new(SpoonIsStolen(confiscate)));
            let (screen, OpenTrade { session, .. }) = open_trade(&mut app, dialogue);
            let (bottle, spoon) = (stack(&app, SELLER, "misc_bottle"), stack(&app, PLAYER, "misc_spoon"));
            for (side, source, stack) in [(Side::Buy, SELLER, bottle), (Side::Sell, PLAYER, spoon)] {
                request(&mut app, screen, ServiceRequest::Stage { session, side, source, stack, count: 1 });
            }
            request(&mut app, screen, ServiceRequest::Accept { session });
            let key = RecordId::new(if confiscate { "crime.stolen.confiscate" } else { "crime.stolen.refuse" });
            let text = app.world().resource::<ServiceLabels>().text(&key);
            assert!(text.contains("stolen") && text.contains(' '), "the shipped words, not a key: {text}");
            let toasts = app.world().resource::<Toasts>().queue().visible().iter().filter(|t| t.text == text).count();
            assert_eq!(toasts, usize::from(confiscate));
            let have = |app: &App| [GOLD, "misc_bottle", "misc_spoon"].map(|i| count(app.world().resource::<Rpg>(), PLAYER, i));
            assert_eq!(have(&app), [100, 0, 1], "nothing moved");
            if confiscate {
                app.update();
                assert!(!is_open(&app, TRADE_SCREEN) && is_open(&app, "dialogue"));
                continue;
            }
            assert!(is_open(&app, TRADE_SCREEN));
            assert_eq!(view(&mut app, screen).lines().len(), 2, "the offer stands");
            request(&mut app, screen, ServiceRequest::Unstage { session, line: 1, count: 1 });
            request(&mut app, screen, ServiceRequest::Accept { session });
            assert_eq!(have(&app), [90, 1, 1], "the bottle bought, the spoon kept");
        }
    }

    #[test]
    fn a_stage_request_from_the_screen_moves_the_deal_balance() {
        let (mut app, dialogue) = app();
        let (screen, open) = open_trade(&mut app, dialogue);
        let bottle = stack(&app, SELLER, "misc_bottle");
        let stage = ServiceRequest::Stage {
            session: open.session,
            side: Side::Buy,
            source: SELLER,
            stack: bottle,
            count: 1,
        };
        request(&mut app, screen, stage);
        let session = app
            .world()
            .resource::<Rpg>()
            .trade_session(open.session)
            .unwrap();
        assert_eq!((session.lines.len(), session.balance), (1, -10));
        let deal = view(&mut app, screen).deal();
        assert_eq!(
            (
                deal.buy.len(),
                deal.buy_total,
                deal.balance,
                deal.player_after
            ),
            (1, 10, -10, 90)
        );
        // Staging moved nothing: the bottle is on the bar, not in the player's pane.
        assert_eq!(
            view(&mut app, screen).available(TradePane::Provider, bottle),
            0
        );
        assert_eq!(
            count(app.world().resource::<Rpg>(), PLAYER, "misc_bottle"),
            0
        );
    }

    #[test]
    fn accept_closes_the_screen_back_to_the_dialogue_with_the_goods_moved() {
        let (mut app, dialogue) = app();
        let (screen, open) = open_trade(&mut app, dialogue);
        let (bottle, spoon) = (
            stack(&app, SELLER, "misc_bottle"),
            stack(&app, PLAYER, "misc_spoon"),
        );
        let session = open.session;
        request(
            &mut app,
            screen,
            ServiceRequest::Stage {
                session,
                side: Side::Buy,
                source: SELLER,
                stack: bottle,
                count: 1,
            },
        );
        request(
            &mut app,
            screen,
            ServiceRequest::Stage {
                session,
                side: Side::Sell,
                source: PLAYER,
                stack: spoon,
                count: 1,
            },
        );
        assert_eq!(view(&mut app, screen).deal().balance, -6);
        request(&mut app, screen, ServiceRequest::Accept { session });
        app.update();
        assert!(
            !is_open(&app, TRADE_SCREEN),
            "the deal closed the trade screen"
        );
        assert!(trade(&mut app).is_none(), "its root despawned");
        assert!(is_open(&app, "dialogue"), "back to the dialogue");
        assert!(
            app.world().get_resource::<ActiveTalk>().is_some(),
            "the conversation goes on"
        );
        let rpg = app.world().resource::<Rpg>();
        assert!(rpg.trade_session(session).is_none());
        let items = [GOLD, "misc_bottle", "misc_spoon"];
        assert_eq!(items.map(|i| count(rpg, PLAYER, i)), [94, 1, 0]);
        assert_eq!(items.map(|i| count(rpg, SELLER, i)), [0, 0, 1]);
        assert_eq!(rpg.services.gold(MERCHANT), Some(506));
        // Barter again: a new session over the new stock.
        let (screen, open) = open_trade(&mut app, dialogue);
        assert_eq!(open.session, SessionId(1));
        assert_eq!(
            rows(view(&mut app, screen), TradePane::Player),
            [("misc_bottle".into(), 1, Some(10))]
        );
    }

    /// However the dialogue closes under an open trade screen (Back, goodbye, a stack close late
    /// in the frame), the talk settles once (it drops the trade session), on the closing frame
    /// for a close before the host's systems and on the next one for a later close; the trade
    /// screen follows, and the router despawns both roots.
    #[test]
    fn every_dialogue_close_settles_the_talk_once_and_drops_both_roots() {
        use super::super::{DialogueClose, close_dialogue};
        for how in [DialogueClose::Back, DialogueClose::Goodbye, DialogueClose::PostUpdate, DialogueClose::Last] {
            let (mut app, dialogue) = app();
            let (_, open) = open_trade(&mut app, dialogue);
            let late = matches!(how, DialogueClose::PostUpdate | DialogueClose::Last);
            assert_eq!(close_dialogue(&mut app, dialogue, how), late, "{how:?}: settled on the frame expected");
            assert!(!is_open(&app, TRADE_SCREEN) && !is_open(&app, "dialogue"), "{how:?}");
            assert!(app.world().get_resource::<ActiveTalk>().is_none(), "{how:?}: the talk ended");
            assert!(app.world().resource::<Rpg>().trade_session(open.session).is_none(), "{how:?}: settled");
            assert!(trade(&mut app).is_none(), "{how:?}: the trade root despawned");
            assert!(app.world().get_entity(dialogue).is_err(), "{how:?}: the dialogue root despawned");
        }
    }

    #[test]
    fn goodbye_closes_the_trade_screen_and_the_dialogue() {
        let (mut app, dialogue) = app();
        let (_, open) = open_trade(&mut app, dialogue);
        say(&mut app, dialogue, DialogueRequest::Goodbye);
        app.update();
        assert!(!is_open(&app, TRADE_SCREEN) && !is_open(&app, "dialogue"));
        assert!(trade(&mut app).is_none(), "the trade root despawned");
        assert!(
            app.world().get_entity(dialogue).is_err(),
            "the dialogue root despawned"
        );
        assert!(app.world().get_resource::<ActiveTalk>().is_none());
        assert!(
            app.world()
                .resource::<Rpg>()
                .trade_session(open.session)
                .is_none(),
            "goodbye dropped the session"
        );
        assert_eq!(
            count(app.world().resource::<Rpg>(), PLAYER, GOLD),
            100,
            "nothing traded"
        );
    }

    /// What the middle of the window says of `stack`, once the player is on it: a line per number, its difference with what
    /// its colour says.
    fn told(app: &mut App, screen: Entity, pane: TradePane, stack: StackId) -> Vec<String> {
        use bevy::text::TextColor;
        use bevy_ui::prelude::Text;
        use sf_ui_bevy::UiPart;
        fn below(world: &World, e: Entity) -> Vec<Entity> {
            let children = world.get::<Children>(e).into_iter().flatten();
            children.flat_map(|c| std::iter::once(*c).chain(below(world, *c))).collect()
        }
        let view = view(app, screen);
        if view.focused_stack() != Some((pane, stack)) {
            view.focus_row(pane, stack);
        }
        (0..3).for_each(|_| app.update());
        let world = app.world();
        let about = world.get::<sf_ui_screens::TradeParts>(screen).expect("the drawn window").about();
        let is = |e: Entity, name: &str| world.get::<UiPart>(e).is_some_and(|p| p.0 == name);
        let words = |e: &Entity| {
            let text = crate::magic_window::unmarked(world.get::<Text>(*e)?.0.clone());
            let colors = world.resource::<sf_ui_screens::ScreenColors>();
            Some(match world.get::<TextColor>(*e)?.0 {
                color if color == colors.better => format!("{text} (better)"),
                color if color == colors.worse => format!("{text} (worse)"),
                _ => text,
            })
        };
        let lines = below(world, about).into_iter().filter(|e| is(*e, "sf-list-line"));
        lines.map(|line| below(world, line).iter().filter_map(words).collect::<Vec<_>>().join(" ")).collect()
    }

    /// The numbers of a thing for sale stand in the drawn window as in a crate's: with their names, and the difference to
    /// what the player wears. They follow another weapon in the hand and a piece worn down.
    #[test]
    fn a_weapon_says_its_damage_and_the_difference_to_the_worn_one() {
        use bevy::prelude::{AssetPlugin, ImagePlugin, PickingPlugin, TransformPlugin};
        use sf_rpg::AttrValue;
        use tes3::esp::{Npc, ServiceFlags, Weapon, WeaponData};
        let mut db = records(None);
        crate::inventory_ui::tests::shipped_rows(&mut db);
        let src = db.add_source("weapons", &[]);
        for (id, slash_max) in [("zorp_blade", 9), ("zorp_knife", 5), ("zorp_club", 3)] {
            let data = WeaponData { slash_max, weight: 6.0, value: 30, health: 100, ..WeaponData::default() };
            db.define(src, RecordId::new(id), Weapon { id: id.into(), name: id.into(), data, ..Weapon::default() }).unwrap();
        }
        let mut trader = db.get::<Npc>(&RecordId::new("arrille")).unwrap().clone();
        trader.ai_data.services = ServiceFlags::BARTERS_WEAPONS | ServiceFlags::BARTERS_MISC_ITEMS;
        trader.inventory.push((1, String::from("zorp_blade").into()));
        db.define(src, RecordId::new("arrille"), trader).unwrap();
        let rules = mw_rpg::MwEquipRules::from_records(&db);

        let (mut app, dialogue) = app_over(db, |app| {
            app.add_plugins((TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
                .add_plugins((PickingPlugin, bevy::picking::InteractionPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin));
            let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
            let path = "l10n/en/bevyrrowind.ftl";
            let source = sf_ui::L10nSource { mod_id: "game".into(), locale: en.clone(), path: path.into(), text: mw_base::GAME.text(path) };
            app.insert_resource(UiLocalizer(sf_ui::Localizer::build(&[en], &[source], false).0));
        });
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        let mine = &mut rpg.state.pc.loadout;
        let [knife, club] = ["zorp_knife", "zorp_club"].map(|item| mine.add(RecordId::new(item), 1, sf_rpg::Attrs::new()).unwrap());
        rules.equip(mine, knife).unwrap();
        app.insert_resource(crate::item_use::PcEquip(rules.clone()));

        let (screen, _) = open_trade(&mut app, dialogue);
        let (blade, bottle) = (stack(&app, SELLER, "zorp_blade"), stack(&app, SELLER, "misc_bottle"));
        let (theirs, own) = (TradePane::Provider, TradePane::Player);
        assert_eq!(told(&mut app, screen, theirs, blade), ["Damage 9 +4 (better)", "Weight 6", "Value 30"]);
        assert_eq!(told(&mut app, screen, theirs, bottle), ["Weight 0", "Value 10"], "nothing to count, nothing to wear");
        assert_eq!(told(&mut app, screen, own, club), ["Damage 3 -2 (worse)", "Weight 6", "Value 30"]);
        assert_eq!(told(&mut app, screen, own, knife), ["Damage 5", "Weight 6", "Value 30"], "the worn one, against nothing");

        // Another one in the hand, and the trader's worn down, while the player looks at it.
        told(&mut app, screen, theirs, blade);
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        rules.equip(&mut rpg.state.pc.loadout, club).unwrap();
        assert_eq!(told(&mut app, screen, theirs, blade), ["Damage 9 +6 (better)", "Weight 6", "Value 30"]);
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        let store = &mut rpg.state.inventories.get_mut(&MERCHANT).unwrap().loadout;
        store.set_attr(blade, RecordId::new(mw_rpg::ATTR_HEALTH), Some(AttrValue::Int(50))).unwrap();
        assert_eq!(told(&mut app, screen, theirs, blade)[..2], ["Damage 9 +6 (better)", "Condition 50"]);
    }
}
