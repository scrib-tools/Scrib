//! The trade (barter) screen (services.md "Screens"), over `sf_rpg_ui`'s [`TradeView`], full screen and quiet (ui-style.md):
//! the provider's stock at the left, the player's items at the right, each with its purse in the heading. Between them, at the top,
//! the focused item in a fixed share of the height, so that nothing under it moves; below, the deal: what is bought and
//! what is sold with their totals (this list scrolls), and never scrolled away the balance with the haggle stepper, the
//! gold left, what stops the deal, Accept. It reuses the inventory screen's quantity dialog and drag ghost
//! (`crate::inventory` shared parts).
//!
//! Every pane row shows the pieces not staged yet and the host's whole-stack quote. A stack the provider does not trade,
//! or that is wholly in the deal, stays as dead text that can be focused and says so in the place of its price. Currency
//! never shows (money moves only through the balance).
//!
//! The screen sends intents only: every input yields at most one `ServiceRequest`, written
//! as a [`ServiceScreenEvent`]; the host applies it on its tick, answers with service events
//! (`screen.view.apply_event`), re-syncs the panes after item events and re-sends the price
//! columns (`screen.view.set_prices`).
//!
//! Input: the d-pad moves up and down a list and sideways between a pane and the deal,
//! LB/RB pick the provider or the player pane, A (or a click) stages the focused stack whole
//! or unstages the focused line whole, X asks how many first, Y accepts, LS resets the offer,
//! RS jumps to the deal, B closes the count dialog, then drops a drag, then leaves the deal,
//! then cancels the trade (the screen closes itself once the view is closed); there is no Cancel button. On the offer
//! stepper, right makes the shown sum larger by 1 and left smaller, RB and LB by 10% of the deal. With a mouse:
//! hover focuses a row or a line, click stages, drag a row onto the deal or the other pane to stage it,
//! drag a line back onto its pane to unstage it.

use std::collections::HashMap;

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::Pickable;
use bevy_picking::events::{
    PointerDrag, PointerDragDrop, PointerDragEnd, PointerDragStart, PointerOver,
};
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::prelude::*;
use bevy_ui::ScrollPosition;
use bevy_ui_widgets::Activate;
use sf_rpg::service::{ServiceRequest, Side, TradeRefusal};
use sf_rpg::{Holder, RecordId, StackId};
use sf_rpg_ui::{
    BarLine, DealBar, DealProblem, DropTarget, Held, RowBlock, TradeFocus, TradeNav, TradePane,
    TradeToast, TradeView,
};
use sf_ui_bevy::{
    RichImages, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus,
    UiLocalizer, UiScreenRoot,
};
use sf_ui_inventory::{Comparison, InventoryData, ItemInfo, PictureSubject};

use crate::carry;
use crate::inventory::{ItemPicture, PictureRank, SplitDialog, move_ghost, spawn_ghost};
use crate::keyed::KeyedChildren;
use crate::kit::{self, GAP, Row};
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::list_screen::{DetailBlock, DetailLine, ListDetail, ListPicture, Painter, picture_row, write_detail};
use crate::widgets::{
    ScreenColors, StatBar, breaks_words, classes, label, part, part_as, relabel, role, set_disabled, set_label, show,
    spawn_button, spawn_framed_button, text_px,
};
use crate::{is_target, screen_of};

// ---------------------------------------------------------------- shared with the list screen

/// What a service screen asks the host for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceIntent {
    /// Apply this request (from the trade screen or the service list).
    Request(ServiceRequest),
    /// The service list closed itself (back to dialogue; list services hold no session).
    /// The trade screen sends `ServiceRequest::Cancel` instead.
    Close,
}

/// A service screen's intent for the host (net-ready: the host forwards the request as the
/// player's command).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ServiceScreenEvent {
    pub screen: Entity,
    pub intent: ServiceIntent,
}

/// Fixed strings of the service screens (English here; their Fluent ids are the table in `stock_words.rs`, where a new
/// field needs its row), and the app's table for the `LabelRef` keys services carry (row labels, titles,
/// refusal reasons). A key missing from `texts` shows as itself.
#[derive(Resource, Clone, Debug)]
pub struct ServiceLabels {
    /// Localized text by label key.
    pub texts: HashMap<RecordId, String>,
    /// The trade screen's title.
    pub trade_title: String,
    pub price: String,
    /// The headings over the two sides of a deal.
    pub buying: String,
    pub selling: String,
    /// Under them while nothing is staged.
    pub nothing_chosen: String,
    /// A stack of several (`{name}`, `{n}` replaced).
    pub several: String,
    /// In the place of the price: a stack the provider does not trade.
    pub not_traded: String,
    /// In the place of the price: a stack wholly in the deal.
    pub all_staged: String,
    pub your_gold: String,
    /// The money of one side (`{n}` replaced).
    pub purse: String,
    /// The provider's money when it has no limit.
    pub unlimited: String,
    /// Balance lines (`{n}` replaced).
    pub you_pay: String,
    pub you_receive: String,
    pub even: String,
    pub reset_offer: String,
    pub accept: String,
    pub cancel: String,
    pub how_many: String,
    /// Deal problems and refusals.
    pub not_enough_gold: String,
    pub merchant_cant_afford: String,
    pub haggle_refused: String,
    pub refused: String,
    /// The deal settled.
    pub deal_done: String,
    /// List screen: "are you sure?" (`{entry}`, `{price}` replaced).
    pub confirm_buy: String,
    /// List screen: bought (`{entry}`, `{price}` replaced).
    pub bought: String,
    pub too_expensive: String,
    /// List screen: a travel row's hours (`{n}` replaced).
    pub hours: String,
    pub travel_time: String,
    /// List screen: what training raises, and from what to what (`{from}`, `{to}` replaced).
    pub level: String,
    pub level_change: String,
    /// List screen: how whole a piece is.
    pub condition: String,
    /// The player's gold after the purchase or the deal.
    pub gold_left: String,
    pub no_entries: String,
    pub close: String,
}

impl Default for ServiceLabels {
    fn default() -> Self {
        let s = |t: &str| t.to_owned();
        Self {
            texts: HashMap::new(),
            trade_title: s("Barter"),
            price: s("Price"),
            buying: s("Buying"),
            selling: s("Selling"),
            nothing_chosen: s("Nothing chosen yet."),
            several: s("{name} ({n})"),
            not_traded: s("not traded"),
            all_staged: s("in the deal"),
            your_gold: s("Your gold"),
            purse: s("{n} gold"),
            unlimited: s("Plenty of gold"),
            you_pay: s("You pay {n}"),
            you_receive: s("You receive {n}"),
            even: s("Even trade"),
            reset_offer: s("Reset"),
            accept: s("Accept"),
            cancel: s("Cancel"),
            how_many: s("How many?"),
            not_enough_gold: s("Not enough gold."),
            merchant_cant_afford: s("The merchant can't afford that."),
            haggle_refused: s("The merchant refuses your offer."),
            refused: s("The merchant won't do that."),
            deal_done: s("Deal done."),
            confirm_buy: s("Buy {entry} for {price}?"),
            bought: s("{entry} bought for {price}."),
            too_expensive: s("Too expensive"),
            hours: s("{n} h"),
            travel_time: s("Travel time"),
            level: s("Level"),
            level_change: s("{from} to {to}"),
            condition: s("Condition"),
            gold_left: s("Gold left"),
            no_entries: s("Nothing on offer."),
            close: s("Close"),
        }
    }
}

impl ServiceLabels {
    /// The localized text of a label key (the key itself when the table has none).
    pub fn text(&self, key: &RecordId) -> String {
        self.texts
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.as_str().to_owned())
    }
}

/// `template` with `{n}` replaced.
fn with_n(template: &str, n: impl std::fmt::Display) -> String {
    template.replace("{n}", &n.to_string())
}

// ---------------------------------------------------------------- the screen

const PANES: [TradePane; 2] = [TradePane::Provider, TradePane::Player];
/// The share of the height the focused item has in the middle column; the deal has the rest.
const ABOUT: f32 = 0.36; // tunables: const (layout grid)
/// The least height of the focused item and of the deal. Only a small window with large text comes under their sum: there the whole
/// middle column scrolls.
const LEAST: [f32; 2] = [80.0, 264.0]; // tunables: const (layout grid)
/// The largest side of the focused item's picture (as in `list_screen.rs`).
const PICTURE: f32 = 192.0; // tunables: const (layout grid)

fn pane_index(pane: TradePane) -> usize {
    match pane {
        TradePane::Provider => 0,
        TradePane::Player => 1,
    }
}

/// On a screen root: the trade screen over a [`TradeView`]. The host owns the view's data
/// (`view.sync`, `view.set_prices`, `view.apply_event`); the screen only reads it and turns
/// input into requests.
#[derive(Component)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct TradeScreen {
    pub view: TradeView,
    /// The provider's display name (its pane's heading).
    pub title: String,
    /// The inventory records: which number counts for which kind of item, and the numbers' names.
    pub data: InventoryData,
    /// The host's comparison of [`TradeScreen::about`] with what the player wears.
    pub compare: Option<(TradePane, Comparison)>,
    /// The item last focused in a pane: it stays in sight while the focus is in the deal.
    about: Option<(TradePane, StackId)>,
    close_sent: bool,
    /// Where the mouse stood when a key or the pad last moved the focus: rows that scroll under it there don't take it.
    still: Option<Vec2>,
}

impl TradeScreen {
    pub fn new(view: TradeView) -> Self {
        Self {
            view,
            title: String::new(),
            data: InventoryData::default(),
            compare: None,
            about: None,
            close_sent: false,
            still: None,
        }
    }

    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn with_data(mut self, data: InventoryData) -> Self {
        self.data = data;
        self
    }

    /// The item in the middle: the focused one, or while the focus is in the deal the last one.
    pub fn about(&self) -> Option<(TradePane, StackId)> {
        self.view.focused_stack().or(self.about)
    }
}

/// On a pane's root: which pane it shows (a drop target).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradePaneRoot(pub TradePane);

/// On the deal bar's root (a drop target).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeBarRoot;

/// A pane row: the stack it shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeRowPart {
    pub pane: TradePane,
    pub stack: StackId,
}

/// A deal-bar line: its index in the session.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeLinePart(pub u32);

/// A button of the trade screen and what it does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeButton {
    OfferLess,
    /// The balance itself (focusable for the stepper; activating it does nothing).
    Offer,
    OfferMore,
    OfferReset,
    Accept,
    CountLess,
    CountMore,
    CountOk,
    CountCancel,
}

/// What a line stages, its price left out.
type Staged = (Side, Holder, StackId, u32);

/// What a row of a pane or a line of the deal says.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    name: String,
    value: String,
    /// It cannot be staged: dead text.
    off: bool,
    held: bool,
    picture: Option<ListPicture>,
}

/// The entities of a row of a pane or a line of the deal, and what they say.
#[derive(Debug)]
struct Drawn {
    row: Row,
    picture: Option<Entity>,
    seen: Option<Shown>,
}

impl Drawn {
    fn spawn(
        commands: &mut Commands,
        list: Entity,
        name: &'static str,
        picture: Option<&ListPicture>,
        painter: &mut Painter,
        colors: &ScreenColors,
    ) -> Self {
        let (row, picture) = picture_row(commands, list, name, picture, painter, colors);
        // The name takes what the price leaves: sized by its own words it ends up letter under letter.
        commands.entity(row.label).entry::<Node>().and_modify(|mut node| {
            node.flex_grow = 1.0;
            node.flex_basis = Val::Px(0.0);
        });
        // Words may stand here, not only a price: a third of the width has less room to spare,
        // and in a very narrow column they wrap: at half of it. In percent of the row the row got the height of a word a line.
        commands.entity(row.value).entry::<Node>().and_modify(|mut node| {
            node.margin = UiRect::left(text_px(GAP[1]));
            node.max_width = Val::Vw(13.0);
        });
        Self { row, picture, seen: None }
    }

    /// Writes what changed, in place.
    fn write(&mut self, commands: &mut Commands, name: &'static str, now: Shown, painter: &mut Painter, colors: &ScreenColors) {
        if self.seen.as_ref() == Some(&now) {
            return;
        }
        let (color, quiet) = if now.off { (colors.unavailable, colors.unavailable) } else { (colors.text, colors.muted) };
        commands.entity(self.row.button).insert(classes(name, &[(role::ROW, true), ("disabled", now.off), ("held", now.held)]));
        set_label(commands, self.row.label, now.name.clone(), color);
        set_label(commands, self.row.value, now.value.clone(), quiet);
        if let (Some(node), Some(picture)) = (self.picture, &now.picture)
            && self.seen.as_ref().is_some_and(|s| s.picture != now.picture)
        {
            painter.write(commands, node, picture);
        }
        self.seen = Some(now);
    }
}

#[derive(Debug)]
struct PaneParts {
    root: Entity,
    title: Entity,
    gold: Entity,
    /// Said while the pane has no row.
    empty: Entity,
    list: Entity,
    rows: KeyedChildren<StackId>,
    drawn: HashMap<StackId, Drawn>,
}

/// One side of the deal: its heading with the total, its lines. Hidden while it has none.
#[derive(Debug)]
struct BarSide {
    root: Entity,
    total: Entity,
    list: Entity,
    lines: KeyedChildren<u32>,
    drawn: HashMap<u32, Drawn>,
}

/// The place of the focused item.
#[derive(Debug)]
struct AboutParts {
    picture: Entity,
    words: Entity,
    seen: Option<(String, PictureSubject, ListDetail)>,
}

/// The screen's parts and what they show.
#[derive(Component, Debug)]
pub struct TradeParts {
    panes: [PaneParts; 2],
    bar: Entity,
    about: AboutParts,
    /// Buy lines, then sell lines.
    sides: [BarSide; 2],
    nothing: Entity,
    /// `-`, `+`, Reset: only with a provider who haggles.
    stepper: [Entity; 3],
    offer: Entity,
    gold_left: Row,
    note: Entity,
    accept: Entity,
    /// The deal and whether an accept is pending, as shown.
    seen: Option<(DealBar, bool)>,
    /// The toast shown and what was staged when it was raised (cleared when that changes).
    toast: Option<(String, Vec<Staged>)>,
    count: SplitDialog,
    ghost: Entity,
}

impl TradeParts {
    /// The pane widget (a drop target).
    pub fn pane(&self, pane: TradePane) -> Entity {
        self.panes[pane_index(pane)].root
    }

    /// The row showing `stack` in `pane`.
    pub fn row_of(&self, pane: TradePane, stack: StackId) -> Option<Entity> {
        self.panes[pane_index(pane)].rows.get(&stack)
    }

    /// Rows of `pane` in display order.
    pub fn rows(&self, pane: TradePane) -> impl Iterator<Item = (StackId, Entity)> + '_ {
        self.panes[pane_index(pane)].rows.iter().map(|(k, e)| (*k, e))
    }

    /// The middle column (a drop target).
    pub fn bar(&self) -> Entity {
        self.bar
    }

    /// The deal's entry of session line `line`.
    pub fn line_of(&self, line: u32) -> Option<Entity> {
        self.sides.iter().find_map(|s| s.lines.get(&line))
    }

    /// The total over the lines of `side`.
    pub fn total(&self, side: Side) -> Entity {
        self.sides[pane_index(TradePane::of_side(side))].total
    }

    /// The lines of `side` with their heading; hidden while there are none.
    pub fn side(&self, side: Side) -> Entity {
        self.sides[pane_index(TradePane::of_side(side))].root
    }

    /// Said while nothing is staged.
    pub fn nothing(&self) -> Entity {
        self.nothing
    }

    /// The money in the heading of `pane`.
    pub fn purse(&self, pane: TradePane) -> Entity {
        self.panes[pane_index(pane)].gold
    }

    /// The player's gold after the deal.
    pub fn gold_left(&self) -> Entity {
        self.gold_left.value
    }

    /// What is said of the focused item.
    pub fn about(&self) -> Entity {
        self.about.words
    }

    /// `-`, `+`, Reset.
    pub fn stepper(&self) -> [Entity; 3] {
        self.stepper
    }

    pub fn offer(&self) -> Entity {
        self.offer
    }

    /// The problem or toast line under the deal.
    pub fn note(&self) -> Entity {
        self.note
    }

    pub fn accept(&self) -> Entity {
        self.accept
    }

    pub fn count_dialog(&self) -> Entity {
        self.count.root
    }
}

/// A line with one text at the left and one at the right, set in like the rows under it.
fn heading(commands: &mut Commands, parent: Entity, name: &'static str) -> Entity {
    let node = Node {
        flex_shrink: 0.0,
        // A long name has the line to itself.
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        column_gap: text_px(GAP[2]),
        margin: UiRect::bottom(text_px(GAP[0])),
        padding: UiRect::horizontal(text_px(GAP[1] * 2.0)),
        ..Node::default()
    };
    commands.spawn((part(name), node, ChildOf(parent))).id()
}

/// A column of `share` of its parent, whose own children keep their places.
fn column(commands: &mut Commands, parent: Entity, name: &'static str, share: f32) -> Entity {
    let node = Node {
        flex_direction: FlexDirection::Column,
        flex_grow: share,
        flex_basis: Val::Px(0.0),
        min_width: Val::Px(0.0),
        min_height: Val::Px(0.0),
        ..Node::default()
    };
    commands.spawn((part(name), node, ChildOf(parent))).id()
}

fn spawn_pane(commands: &mut Commands, parent: Entity, pane: TradePane, labels: &ScreenLabels, colors: &ScreenColors) -> PaneParts {
    let root = column(commands, parent, "sf-trade-pane", 1.0);
    commands.entity(root).insert(TradePaneRoot(pane));
    let head = heading(commands, root, "sf-trade-pane-head");
    let title = commands.spawn((label("sf-trade-pane-title", "", colors), breaks_words(), ChildOf(head))).id();
    let gold = commands.spawn((label("sf-trade-pane-gold", "", colors), ChildOf(head))).insert(Node { flex_shrink: 0.0, ..Node::default() }).id();
    let empty = kit::group(commands, root, "sf-trade-empty", labels.inventory_empty.clone(), colors);
    let list = kit::list(commands, root, "sf-trade-list", 1.0);
    PaneParts { root, title, gold, empty, list, rows: KeyedChildren::new(list), drawn: HashMap::new() }
}

fn spawn_side(commands: &mut Commands, parent: Entity, [name, list]: [&'static str; 2], title: &str, colors: &ScreenColors) -> BarSide {
    let node = Node { display: Display::None, flex_direction: FlexDirection::Column, flex_shrink: 0.0, margin: UiRect::top(text_px(GAP[2])), ..Node::default() };
    let root = commands.spawn((part(name), node, ChildOf(parent))).id();
    let head = heading(commands, root, "sf-trade-side-head");
    commands.spawn((kit::small_text("sf-trade-side-title", title, colors), ChildOf(head)));
    let total = commands.spawn((kit::small_text("sf-trade-side-total", "", colors), ChildOf(head))).id();
    let node = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..Node::default() };
    let list = commands.spawn((part(list), node, ChildOf(root))).id();
    BarSide { root, total, list, lines: KeyedChildren::new(list), drawn: HashMap::new() }
}

/// The focused item's place: its picture, and its words in a list of their own.
fn spawn_about(commands: &mut Commands, bar: Entity, colors: &ScreenColors) -> AboutParts {
    let node = Node { flex_grow: ABOUT, flex_shrink: 0.0, flex_basis: Val::Px(0.0), min_height: text_px(LEAST[0]), column_gap: text_px(GAP[2]), ..Node::default() };
    let root = commands.spawn((part("sf-trade-about"), node, ChildOf(bar))).id();
    let words = kit::list(commands, root, "sf-trade-about-words", 1.0);
    // Not the whole height: a square that high leaves the words no width in a small window.
    let node = Node { display: Display::None, height: Val::Percent(78.0), max_height: text_px(PICTURE), aspect_ratio: Some(1.0), flex_shrink: 0.0, ..Node::default() };
    let picture = commands
        .spawn((part_as("sf-trade-picture", role::CELL), node, BackgroundColor(colors.cell), ImageNode::default(), Pickable::IGNORE, ChildOf(root)))
        .id();
    AboutParts { picture, words, seen: None }
}

pub(crate) fn spawn_trade(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    service: Res<ServiceLabels>,
    roots: Query<Entity, Added<TradeScreen>>,
) {
    let colors = &*colors;
    for root in &roots {
        let body = kit::full_screen(&mut commands, root, "sf-trade", service.trade_title.clone(), colors).body;
        // Children in spawn order: provider pane, the middle, player pane.
        let provider = spawn_pane(&mut commands, body, TradePane::Provider, &labels, colors);
        let bar = kit::list(&mut commands, body, "sf-trade-bar", 1.0);
        commands.entity(bar).insert(TradeBarRoot);
        let about = spawn_about(&mut commands, bar, colors);
        let deal = column(&mut commands, bar, "sf-trade-deal", 1.0 - ABOUT);
        commands.entity(deal).entry::<Node>().and_modify(|mut node| {
            node.flex_shrink = 0.0;
            node.min_height = text_px(LEAST[1]);
            // The column clips: a button's lowest line may fall on its edge.
            node.padding.bottom = text_px(GAP[0]);
        });
        let listed = kit::list(&mut commands, deal, "sf-trade-lines", 1.0);
        let nothing = kit::group(&mut commands, listed, "sf-trade-nothing", service.nothing_chosen.clone(), colors);
        let sides = [
            (["sf-trade-buy", "sf-trade-buy-lines"], &service.buying),
            (["sf-trade-sell", "sf-trade-sell-lines"], &service.selling),
        ]
        .map(|(names, title)| spawn_side(&mut commands, listed, names, title, colors));

        let node = Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, row_gap: text_px(GAP[1]), margin: UiRect::top(text_px(GAP[2])), ..Node::default() };
        let foot = commands.spawn((part("sf-trade-foot"), node, ChildOf(deal))).id();
        let node = Node { column_gap: text_px(GAP[1]), align_items: AlignItems::Center, ..Node::default() };
        let balance = commands.spawn((part("sf-trade-offer-row"), node, ChildOf(foot))).id();
        let fewer = spawn_button(&mut commands, Some(balance), "sf-trade-offer-less", "-", colors).0;
        let (offer, words) = spawn_button(&mut commands, Some(balance), "sf-trade-offer", "", colors);
        let more = spawn_button(&mut commands, Some(balance), "sf-trade-offer-more", "+", colors).0;
        // The balance takes what the buttons leave, so they stay in place whatever it says.
        commands.entity(offer).entry::<Node>().and_modify(|mut node| {
            node.flex_grow = 1.0;
            node.flex_shrink = 1.0;
            node.flex_basis = Val::Px(0.0);
            node.min_width = Val::Px(0.0);
            node.justify_content = JustifyContent::Center;
        });
        commands.entity(words).insert(Pickable::IGNORE);
        let gold_left = fact(&mut commands, foot, "sf-trade-gold-left", service.gold_left.clone(), colors);
        // Its room is there without words, so nothing moves when it speaks.
        let node = Node { flex_shrink: 0.0, min_height: text_px(GAP[2] + GAP[0]), padding: UiRect::horizontal(text_px(GAP[1] * 2.0)), ..Node::default() };
        let room = commands.spawn((part("sf-trade-note-room"), node, ChildOf(foot))).id();
        let said = commands.spawn((label("sf-trade-note", "", colors), breaks_words(), ChildOf(room))).id();
        let node = Node { justify_content: JustifyContent::SpaceBetween, column_gap: text_px(GAP[1]), ..Node::default() };
        let acts = commands.spawn((part("sf-trade-buttons"), node, ChildOf(foot))).id();
        let reset = spawn_framed_button(&mut commands, Some(acts), "sf-trade-offer-reset", service.reset_offer.clone(), colors).0;
        let accept = spawn_framed_button(&mut commands, Some(acts), "sf-trade-accept", service.accept.clone(), colors).0;
        // At the right also while Reset is hidden.
        commands.entity(accept).entry::<Node>().and_modify(|mut node| node.margin = UiRect::left(Val::Auto));
        for (button, kind) in [
            (fewer, TradeButton::OfferLess),
            (offer, TradeButton::Offer),
            (more, TradeButton::OfferMore),
            (reset, TradeButton::OfferReset),
            (accept, TradeButton::Accept),
        ] {
            commands.entity(button).insert(kind);
        }
        let player = spawn_pane(&mut commands, body, TradePane::Player, &labels, colors);

        let count = SplitDialog::spawn(
            &mut commands,
            root,
            service.how_many.clone(),
            [
                TradeButton::CountLess,
                TradeButton::CountMore,
                TradeButton::CountOk,
                TradeButton::CountCancel,
            ],
            &labels,
            colors,
        );
        let ghost = spawn_ghost(&mut commands, colors);
        commands.entity(root).insert(TradeParts {
            panes: [provider, player],
            bar,
            about,
            sides,
            nothing,
            stepper: [fewer, more, reset],
            offer,
            gold_left,
            note: said,
            accept,
            seen: None,
            toast: None,
            count,
            ghost,
        });
    }
}

/// A line of the foot, which is no list: `text` at the left, a value at the right.
fn fact(commands: &mut Commands, parent: Entity, name: &'static str, text: String, colors: &ScreenColors) -> Row {
    let line = heading(commands, parent, name);
    let words = commands.spawn((label("sf-trade-fact", text, colors), breaks_words(), ChildOf(line))).id();
    let value = commands.spawn((label("sf-trade-fact-value", "", colors), ChildOf(line))).insert(Node { flex_shrink: 0.0, ..Node::default() }).id();
    Row { button: line, label: words, value }
}

/// The display name of a pane stack (the item id when the pane no longer has it).
fn stack_name(view: &TradeView, pane: TradePane, stack: StackId, item: &RecordId) -> String {
    view.pane(pane)
        .row(stack)
        .map_or_else(|| item.as_str().to_owned(), |r| r.info.name.clone())
}

/// A pane focus with nothing to point at: the pane's first shown stack, else the other
/// pane's, else the deal bar.
fn settle_focus(view: &mut TradeView) {
    let TradeFocus::Pane(pane) = view.focus() else {
        return;
    };
    if view.focused_stack().is_some() {
        return;
    }
    for p in [pane, pane.other()] {
        if let Some(first) = view.shown(p).first().copied() {
            view.focus_row(p, first);
            return;
        }
    }
    view.nav(TradeNav::Bar);
}

fn staged(line: &BarLine) -> Staged {
    (line.side, line.source, line.stack, line.count)
}

fn balance_text(balance: i64, labels: &ServiceLabels) -> String {
    match balance.signum() {
        1 => with_n(&labels.you_receive, balance),
        -1 => with_n(&labels.you_pay, balance.unsigned_abs()),
        _ => labels.even.clone(),
    }
}

fn toast_text(toast: &TradeToast, labels: &ServiceLabels) -> String {
    match toast {
        TradeToast::Done { .. } => labels.deal_done.clone(),
        TradeToast::Refused(reason) => match reason {
            TradeRefusal::PlayerCantAfford { .. } => labels.not_enough_gold.clone(),
            TradeRefusal::MerchantCantAfford { .. } => labels.merchant_cant_afford.clone(),
            TradeRefusal::HaggleFailed { .. } => labels.haggle_refused.clone(),
            TradeRefusal::Vetoed(veto) => labels.text(&veto.reason.0),
            TradeRefusal::NotTraded => labels.not_traded.clone(),
            _ => labels.refused.clone(),
        },
    }
}

fn problem_text(problem: Option<DealProblem>, labels: &ServiceLabels) -> String {
    match problem {
        Some(DealProblem::PlayerCantAfford { .. }) => labels.not_enough_gold.clone(),
        Some(DealProblem::MerchantCantAfford { .. }) => labels.merchant_cant_afford.clone(),
        Some(DealProblem::NothingStaged) | None => String::new(),
    }
}

/// `name`, and how many there are when more than one.
fn counted(name: &str, n: u32, labels: &ServiceLabels) -> String {
    if n > 1 { with_n(&labels.several, n).replace("{name}", name) } else { name.to_owned() }
}

/// What is said of the focused item, as the crate's panel says it: its line, its one number with the difference to what is
/// worn, its facts.
fn detail_of(shown: &carry::Shown, stack: StackId, info: &ItemInfo, labels: &ScreenLabels, words_for: &dyn Fn(&str) -> String) -> ListDetail {
    let stat = carry::headline_stat(shown, stack);
    let number = carry::headline(shown, stack).zip(stat).map(|((value, change), stat)| {
        let name = shown.data.stats.iter().find(|def| def.id == *stat).map_or(stat.as_str(), |def| &def.label);
        DetailLine { name: words_for(name), value: carry::number(value), change, ..DetailLine::default() }
    });
    let facts = carry::facts(shown, stack, labels, words_for).into_iter().filter(|(of, ..)| of.is_none() || *of != stat);
    let lines = number.into_iter().chain(facts.map(|(_, name, value)| DetailLine { name, value, ..DetailLine::default() })).collect();
    ListDetail {
        notes: info.line.iter().flat_map(|l| l.lines()).map(str::to_owned).collect(),
        blocks: vec![DetailBlock { lines, ..DetailBlock::default() }],
        ..ListDetail::default()
    }
}

/// The view → both panes, the focused item, the deal, the count dialog and `InputFocus`.
/// Writes only what changed.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_trade(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    service: Res<ServiceLabels>,
    (stack, localizer): (Res<ScreenStackRes>, Option<Res<UiLocalizer>>),
    (mut images, server): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>),
    mut screens: Query<(&UiScreenRoot, &mut TradeScreen, &mut TradeParts)>,
    mut nodes: Query<&mut Node>,
    mut bars: Query<&mut StatBar>,
    mut focus: ResMut<InputFocus>,
) {
    let colors = &*colors;
    let service = &*service;
    for (root, mut screen, mut parts) in &mut screens {
        // The focus and the toast are taken and drawn right here: no change that anyone waits for.
        let screen = screen.bypass_change_detection();
        let parts = &mut *parts;
        let view = &mut screen.view;
        settle_focus(view);
        let focus_now = view.focus();
        let held = view.held();
        let deal = view.deal();
        let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
        let mut shown = |entity: Entity, on: bool| {
            if let Ok(mut node) = nodes.get_mut(entity) {
                show(&mut node, on);
            }
        };

        for pane in PANES {
            let p = &mut parts.panes[pane_index(pane)];
            let (title, gold) = match pane {
                TradePane::Provider => (&screen.title, deal.merchant_gold.map_or_else(|| service.unlimited.clone(), |g| with_n(&service.purse, g))),
                TradePane::Player => (&labels.inventory, with_n(&service.purse, deal.player_gold)),
            };
            set_label(&mut commands, p.title, title.clone(), colors.text);
            set_label(&mut commands, p.gold, gold, colors.text);

            let rows = view.rows(pane);
            let info = |stack: StackId| view.pane(pane).row(stack).map(|r| &r.info);
            let (list, drawn) = (p.list, &mut p.drawn);
            p.rows.sync(&mut commands, rows.iter().map(|r| r.stack), |commands, stack| {
                let picture = info(*stack).map(ListPicture::of);
                let made = Drawn::spawn(commands, list, "sf-trade-row", picture.as_ref(), &mut painter, colors);
                let button = made.row.button;
                commands.entity(button).insert(TradeRowPart { pane, stack: *stack });
                drawn.insert(*stack, made);
                button
            });
            p.drawn.retain(|k, _| rows.iter().any(|r| r.stack == *k));
            for row in &rows {
                let (Some(drawn), Some(info)) = (p.drawn.get_mut(&row.stack), info(row.stack)) else { continue };
                let now = Shown {
                    name: counted(&info.name, row.available, service),
                    value: match (row.blocked, row.price) {
                        (Some(RowBlock::NotTraded), _) | (_, None) => service.not_traded.clone(),
                        (Some(RowBlock::AllStaged), _) => service.all_staged.clone(),
                        (None, Some(price)) => price.to_string(),
                    },
                    off: row.blocked.is_some(),
                    held: held == Some(Held::Stack { pane, stack: row.stack }),
                    picture: Some(ListPicture::of(info)),
                };
                drawn.write(&mut commands, "sf-trade-row", now, &mut painter, colors);
            }
            shown(p.empty, rows.is_empty());
        }

        // The focused item; the last one while the focus is in the deal.
        if let Some(at) = view.focused_stack() {
            screen.about = Some(at);
        }
        let about = screen.about.and_then(|(pane, stack)| {
            let info = &view.pane(pane).row(stack)?.info;
            let compare = screen.compare.as_ref().filter(|(of, _)| *of == pane).map(|(_, compare)| compare);
            let shown = carry::Shown { view: view.pane(pane), data: &screen.data, focus: Some(stack), compare, refused: None, nothing: "" };
            let words_for = |key: &str| carry::words(localizer.as_deref(), key);
            Some((info.name.clone(), PictureSubject::of(info), detail_of(&shown, stack, info, &labels, &words_for)))
        });
        if parts.about.seen != about {
            commands.entity(parts.about.words).despawn_children().insert(ScrollPosition::default());
            if let Some((name, picture, detail)) = &about {
                write_detail(&mut commands, parts.about.words, (name, None), detail, &mut painter, colors);
                commands.entity(parts.about.picture).insert(ItemPicture { item: Some(picture.clone()), icon: None, rank: PictureRank::Focused });
            }
            // Only a model gives a large picture; an icon is never enlarged.
            shown(parts.about.picture, about.as_ref().is_some_and(|(_, picture, _)| picture.model.is_some()));
            parts.about.seen = about;
        }

        // The deal.
        for (side, lines, total) in [(0, &deal.buy, deal.buy_total), (1, &deal.sell, deal.sell_total)] {
            let side = &mut parts.sides[side];
            let info = |line: &BarLine| view.pane(TradePane::of_side(line.side)).row(line.stack).map(|r| &r.info);
            let (list, drawn) = (side.list, &mut side.drawn);
            side.lines.sync(&mut commands, lines.iter().map(|l| l.line), |commands, key| {
                let picture = lines.iter().find(|l| l.line == *key).and_then(info).map(ListPicture::of);
                let made = Drawn::spawn(commands, list, "sf-trade-line", picture.as_ref(), &mut painter, colors);
                let button = made.row.button;
                commands.entity(button).insert(TradeLinePart(*key));
                drawn.insert(*key, made);
                button
            });
            side.drawn.retain(|k, _| lines.iter().any(|l| l.line == *k));
            for line in lines {
                let Some(drawn) = side.drawn.get_mut(&line.line) else { continue };
                let name = stack_name(view, TradePane::of_side(line.side), line.stack, &line.item);
                let now = Shown {
                    name: counted(&name, line.count, service),
                    value: line.price.to_string(),
                    off: false,
                    held: held == Some(Held::Line(line.line)),
                    picture: info(line).map(ListPicture::of),
                };
                drawn.write(&mut commands, "sf-trade-line", now, &mut painter, colors);
            }
            set_label(&mut commands, side.total, total.to_string(), colors.muted);
            shown(side.root, !lines.is_empty());
        }
        shown(parts.nothing, deal.buy.is_empty() && deal.sell.is_empty());

        let deal_key = (deal.clone(), view.is_accepting());
        if parts.seen.as_ref() != Some(&deal_key) {
            for button in parts.stepper {
                shown(button, deal.haggle);
            }
            // Without a stepper the balance is a text, nothing to press.
            commands.entity(parts.offer).insert(if deal.haggle { Pickable::default() } else { Pickable::IGNORE });
            relabel(&mut commands, parts.offer, balance_text(deal.balance, service), colors.text);
            // What one cannot pay leaves nothing to count: the line under it says so.
            let left = if deal.player_after < 0 { String::new() } else { deal.player_after.to_string() };
            set_label(&mut commands, parts.gold_left.value, left, colors.text);
            let accept_off = deal.problem.is_some() || deal_key.1;
            for (button, name, off) in [(parts.stepper[2], "sf-trade-offer-reset", !deal.haggled), (parts.accept, "sf-trade-accept", accept_off)] {
                set_disabled(&mut commands, button, off);
                commands.entity(button).insert(classes(name, &[(role::FRAMED, true), ("disabled", off)]));
                let color = if off { colors.unavailable } else { colors.text };
                let words = if button == parts.accept { &service.accept } else { &service.reset_offer };
                relabel(&mut commands, button, words.clone(), color);
            }
            parts.seen = Some(deal_key);
        }

        // A toast stays until something is staged or taken back, not when only prices move; else the deal's problem shows.
        let staged_now = || deal.buy.iter().chain(&deal.sell).map(staged);
        if let Some(toast) = view.take_toast() {
            parts.toast = Some((toast_text(&toast, service), staged_now().collect()));
        } else if parts.toast.as_ref().is_some_and(|(_, at)| !staged_now().eq(at.iter().copied())) {
            parts.toast = None;
        }
        let note = parts.toast.as_ref().map_or_else(|| problem_text(deal.problem, service), |(t, _)| t.clone());
        set_label(&mut commands, parts.note, note, colors.text);

        parts.count.sync(
            &mut commands,
            &mut nodes,
            &mut bars,
            view.count_dialog().map(|d| (&d.picker, d.picker.max())),
        );

        if held.is_none()
            && let Ok(mut node) = nodes.get_mut(parts.ghost)
        {
            show(&mut node, false);
        }

        if is_target(&stack, root) {
            let wanted = if view.count_dialog().is_some() {
                Some(parts.count.ok)
            } else {
                match focus_now {
                    TradeFocus::Pane(pane) => view
                        .focused_stack()
                        .and_then(|(_, s)| parts.panes[pane_index(pane)].rows.get(&s)),
                    TradeFocus::Line(line) => parts.line_of(line),
                    TradeFocus::Offer => Some(parts.offer),
                    TradeFocus::Accept => None,
                }
            }
            .unwrap_or(parts.accept);
            if focus.get() != Some(wanted) {
                focus.set(wanted, FocusCause::Navigated);
            }
        }
    }
}

/// `n` steps of the offer stepper as the view counts them (more for the player): a step up makes the sum shown larger,
/// so it is worse for the player when they pay.
fn offer_steps<T: std::ops::Neg<Output = T>>(view: &TradeView, n: T) -> T {
    if view.deal().merchant_offer < 0 { -n } else { n }
}

/// A d-pad direction as the view's navigation (`None`: nothing to do).
fn direction_nav(view: &TradeView, direction: CompassOctant) -> Option<TradeNav> {
    // (sideways step, upward step)
    let (step, rise): (i64, i32) = match direction {
        CompassOctant::North => (0, 1),
        CompassOctant::South => (0, -1),
        CompassOctant::East => (1, 0),
        CompassOctant::West => (-1, 0),
        _ => return None,
    };
    if view.count_dialog().is_some() {
        // Left/right by 1, up/down by 10.
        return Some(if rise == 0 {
            TradeNav::Step(step)
        } else {
            TradeNav::StepBig(rise)
        });
    }
    if rise != 0 {
        return Some(TradeNav::Move(if rise > 0 { -1 } else { 1 }));
    }
    let right = step > 0;
    Some(match view.focus() {
        TradeFocus::Offer => TradeNav::Step(offer_steps(view, step)),
        // From a pane towards the middle: the deal bar.
        TradeFocus::Pane(TradePane::Provider) if right => TradeNav::Bar,
        TradeFocus::Pane(TradePane::Player) if !right => TradeNav::Bar,
        TradeFocus::Pane(_) => return None,
        // From the bar: the pane on that side.
        _ if right => TradeNav::Pane(TradePane::Player),
        _ => TradeNav::Pane(TradePane::Provider),
    })
}

impl TradeScreen {
    /// What the buttons do now (`legend.rs`; checked against `TradeView::nav` and [`on_trade_activate`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels, service: &ServiceLabels) -> Words {
        let view = &self.view;
        if view.count_dialog().is_some() {
            return words([
                (true, UiAction::Confirm, &labels.ok),
                (true, UiAction::TabPrev, &own.less),
                (true, UiAction::TabNext, &own.more),
                (true, UiAction::Back, &labels.cancel),
            ]);
        }
        let (deal, focus) = (view.deal(), view.focus());
        let in_pane = matches!(focus, TradeFocus::Pane(_));
        // Pieces Confirm would take over; with a single one the count is not asked.
        let pieces = match focus {
            TradeFocus::Pane(_) => view.focused_stack().filter(|(p, s)| view.price(*p, *s).is_some()).map_or(0, |(p, s)| view.available(p, s)),
            TradeFocus::Line(line) => deal.buy.iter().chain(&deal.sell).find(|l| l.line == line).map_or(0, |l| l.count),
            _ => 0,
        };
        let accepts = deal.problem.is_none() && !view.is_accepting();
        let selects = match focus {
            TradeFocus::Pane(_) | TradeFocus::Line(_) => pieces > 0,
            TradeFocus::Offer => false,
            TradeFocus::Accept => accepts,
        };
        let offer = focus == TradeFocus::Offer;
        let to = |pane: TradePane| !offer && focus != TradeFocus::Pane(pane) && view.has_rows(pane);
        // From the deal Back goes to a pane first, where there is one to go to.
        let cancels = in_pane || !PANES.iter().any(|p| view.has_rows(*p));
        let theirs = if self.title.is_empty() { &own.previous } else { &self.title };
        words([
            (selects, UiAction::Confirm, &own.select),
            (offer, UiAction::TabPrev, &own.less),
            (offer, UiAction::TabNext, &own.more),
            (to(TradePane::Provider), UiAction::TabPrev, theirs),
            (to(TradePane::Player), UiAction::TabNext, &labels.inventory),
            (pieces > 1, UiAction::Context1, &service.how_many),
            (accepts, UiAction::Context2, &service.accept),
            (deal.haggle && deal.haggled, UiAction::Context3, &service.reset_offer),
            (in_pane, UiAction::Context4, &own.deal),
            (true, UiAction::Back, if cancels { &service.cancel } else { &labels.back }),
        ])
    }
}

/// A UI action as the view's navigation. Confirm arrives as `Activate` on the focused part.
fn action_nav(view: &TradeView, action: UiAction) -> Option<TradeNav> {
    let counting = view.count_dialog().is_some();
    let stepping = counting || view.focus() == TradeFocus::Offer;
    let steps = |n: i32| TradeNav::StepBig(if counting { n } else { offer_steps(view, n) });
    Some(match action {
        UiAction::TabPrev if stepping => steps(-1),
        UiAction::TabNext if stepping => steps(1),
        UiAction::TabPrev => TradeNav::Pane(TradePane::Provider),
        UiAction::TabNext => TradeNav::Pane(TradePane::Player),
        UiAction::Context1 => TradeNav::Quantity,
        UiAction::Context2 => TradeNav::Accept,
        UiAction::Context3 => TradeNav::ResetOffer,
        UiAction::Context4 => TradeNav::Bar,
        UiAction::Back => TradeNav::Back,
        _ => return None,
    })
}

fn send(out: &mut MessageWriter<ServiceScreenEvent>, screen: Entity, request: ServiceRequest) {
    out.write(ServiceScreenEvent {
        screen,
        intent: ServiceIntent::Request(request),
    });
}

/// Run condition: a trade closed (by a click, too) and its screen did not yet.
pub(crate) fn closes(screens: Query<&TradeScreen>) -> bool {
    screens.iter().any(|s| s.view.is_closed() && !s.close_sent)
}

/// Directions, pane switch, count, accept, reset, back; closes the screen once the view is
/// closed (cancelled, or a host veto).
pub(crate) fn trade_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut TradeScreen)>,
    mut out: MessageWriter<ServiceScreenEvent>,
    pointers: Query<(&PointerId, &PointerLocation)>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        if navs.iter().any(|n| n.screen == root.0) || actions.iter().any(|a| a.screen == root.0) {
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
        }
        let view = &mut screen.view;
        let mut requests = Vec::new();
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            if let Some(nav) = direction_nav(view, nav.direction) {
                requests.extend(view.nav(nav));
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            if let Some(nav) = action_nav(view, action.action) {
                requests.extend(view.nav(nav));
            }
        }
        for request in requests {
            send(&mut out, entity, request);
        }
        if screen.view.is_closed() && !screen.close_sent {
            screen.close_sent = true;
            stack.0.close(root.0.as_str());
        }
    }
}

/// A button of the deal or the count dialog.
fn press(view: &mut TradeView, button: TradeButton) -> Option<ServiceRequest> {
    let counting = view.count_dialog().is_some();
    match (button, counting) {
        (TradeButton::CountLess, true) => view.nav(TradeNav::Step(-1)),
        (TradeButton::CountMore, true) => view.nav(TradeNav::Step(1)),
        (TradeButton::CountOk, true) => view.confirm_count(),
        (TradeButton::CountCancel, true) => {
            view.close_count();
            None
        }
        (TradeButton::OfferLess, false) => view.step_offer(offer_steps(view, -1)),
        (TradeButton::OfferMore, false) => view.step_offer(offer_steps(view, 1)),
        (TradeButton::OfferReset, false) => view.reset_offer(),
        (TradeButton::Accept, false) => view.accept(),
        // The count dialog is modal; the balance itself and stray count buttons do nothing.
        _ => None,
    }
}

/// A row, a line of the deal or a button activated (A, Enter, click).
pub(crate) fn on_trade_activate(
    activate: On<Activate>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    buttons: Query<&TradeButton>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut TradeScreen>,
    mut out: MessageWriter<ServiceScreenEvent>,
) {
    let entity = activate.entity;
    let row = rows.get(entity).ok().copied();
    let line = lines.get(entity).ok().copied();
    let button = buttons.get(entity).ok().copied();
    if row.is_none() && line.is_none() && button.is_none() {
        return;
    }
    let Some(root) = screen_of(entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let view = &mut screen.view;
    let counting = view.count_dialog().is_some();
    let request = match (row, line, button) {
        (Some(r), _, _) if !counting => view.activate_row(r.pane, r.stack),
        (_, Some(TradeLinePart(l)), _) if !counting => view.activate_line(l),
        (_, _, Some(b)) => press(view, b),
        _ => None,
    };
    if let Some(request) = request {
        send(&mut out, root, request);
    }
}

/// Hover focuses a row or a line of the deal (not one that scrolls under a mouse at rest).
pub(crate) fn on_trade_over(
    over: On<PointerOver>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut TradeScreen>,
) {
    let (row, line) = (rows.get(over.entity).ok().copied(), lines.get(over.entity).ok().copied());
    if row.is_none() && line.is_none() {
        return;
    }
    let Some(root) = screen_of(over.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let view = &screen.view;
    let there = match (row, line) {
        (Some(row), _) => view.focused_stack() == Some((row.pane, row.stack)),
        (_, Some(TradeLinePart(line))) => view.focus() == TradeFocus::Line(line),
        _ => true,
    };
    if there || view.count_dialog().is_some() || screen.still == Some(over.pointer.position) {
        return;
    }
    screen.still = None;
    match (row, line) {
        (Some(row), _) => screen.view.focus_row(row.pane, row.stack),
        (_, Some(TradeLinePart(line))) => screen.view.focus_line(line),
        _ => {}
    }
}

/// Drag start on a row or a line of the deal: held, and its ghost shows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_trade_drag_start(
    start: On<PointerDragStart>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    parents: Query<&ChildOf>,
    mut screens: Query<(&mut TradeScreen, &TradeParts)>,
    mut nodes: Query<&mut Node>,
    children: Query<&Children>,
    mut commands: Commands,
) {
    let row = rows.get(start.entity).ok().copied();
    let line = lines.get(start.entity).ok().copied();
    if row.is_none() && line.is_none() {
        return;
    }
    let Some(root) = screen_of(start.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok((mut screen, parts)) = screens.get_mut(root) else {
        return;
    };
    let view = &mut screen.view;
    let name = if let Some(r) = row {
        view.grab_stack(r.pane, r.stack).then(|| {
            view.pane(r.pane)
                .row(r.stack)
                .map(|x| x.info.name.clone())
                .unwrap_or_default()
        })
    } else if let Some(TradeLinePart(l)) = line {
        let staged = usize::try_from(l)
            .ok()
            .and_then(|i| view.lines().get(i))
            .map(|t| (t.side, t.stack, t.item.clone()));
        match staged {
            Some((side, stack, item)) if view.grab_line(l) => {
                Some(stack_name(view, TradePane::of_side(side), stack, &item))
            }
            _ => None,
        }
    } else {
        None
    };
    if let Some(name) = name {
        move_ghost(
            &mut commands,
            &mut nodes,
            &children,
            parts.ghost,
            start.pointer.position,
            Some(name),
        );
    }
}

/// The ghost follows the pointer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_trade_drag(
    drag: On<PointerDrag>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    parents: Query<&ChildOf>,
    screens: Query<&TradeParts>,
    mut nodes: Query<&mut Node>,
    children: Query<&Children>,
    mut commands: Commands,
) {
    if !rows.contains(drag.entity) && !lines.contains(drag.entity) {
        return;
    }
    let Some(root) = screen_of(drag.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(parts) = screens.get(root) {
        move_ghost(
            &mut commands,
            &mut nodes,
            &children,
            parts.ghost,
            drag.pointer.position,
            None,
        );
    }
}

/// The drop target `entity` is in: a pane or the deal bar.
fn target_of(
    entity: Entity,
    parents: &Query<&ChildOf>,
    panes: &Query<&TradePaneRoot>,
    bars: &Query<(), With<TradeBarRoot>>,
) -> Option<DropTarget> {
    let mut current = entity;
    loop {
        if let Ok(pane) = panes.get(current) {
            return Some(DropTarget::Pane(pane.0));
        }
        if bars.contains(current) {
            return Some(DropTarget::Bar);
        }
        current = parents.get(current).ok()?.parent();
    }
}

/// Dropped on the bar or a pane: the view decides (stage, unstage, or nothing).
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_trade_drop(
    drop: On<PointerDragDrop>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    panes: Query<&TradePaneRoot>,
    bars: Query<(), With<TradeBarRoot>>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut TradeScreen>,
    mut out: MessageWriter<ServiceScreenEvent>,
) {
    if !rows.contains(drop.dropped) && !lines.contains(drop.dropped) {
        return;
    }
    let Some(root) = screen_of(drop.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Some(target) = target_of(drop.entity, &parents, &panes, &bars) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    if screen.view.held().is_none() {
        return;
    }
    if let Some(request) = screen.view.drop_on(target) {
        send(&mut out, root, request);
    }
}

/// Drag over: nothing held any more.
pub(crate) fn on_trade_drag_end(
    end: On<PointerDragEnd>,
    rows: Query<&TradeRowPart>,
    lines: Query<&TradeLinePart>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut TradeScreen>,
) {
    if !rows.contains(end.entity) && !lines.contains(end.entity) {
        return;
    }
    if let Some(root) = screen_of(end.entity, &parents, |e| screens.contains(e))
        && let Ok(mut screen) = screens.get_mut(root)
        && screen.view.held().is_some()
    {
        screen.view.release();
    }
}

/// The drag ghost is a window-level node: it goes with its screen.
pub(crate) fn on_trade_removed(
    removed: On<Remove<TradeParts>>,
    parts: Query<&TradeParts>,
    mut commands: Commands,
) {
    if let Ok(parts) = parts.get(removed.entity)
        && let Ok(mut ghost) = commands.get_entity(parts.ghost)
    {
        ghost.despawn();
    }
}
