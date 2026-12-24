//! The service list screen (services.md "Screens"), over `sf_rpg_ui`'s [`ServiceListView`], full screen and quiet
//! (ui-style.md): the service's name and the player's gold at the top, the priced rows at the left, at the right everything
//! about the focused one ([`detail_of`]), under both one line for what came of the last purchase or the progress of one that
//! passes time. A row that cannot be had stays in the list as dead text and says why at the right. Rows with lasting effects
//! ask "are you sure?" first (the view's confirm rule).
//!
//! The screen sends intents only, as [`ServiceScreenEvent`]s: `BuyEntry` requests, and
//! [`ServiceIntent::Close`] when it closes itself (back to dialogue). The host answers with
//! service events (`screen.view.apply_event`), keeps `view.set_player_gold` current and
//! drives `progress` while time passes.
//!
//! Input: up/down move, LB/RB page, A (or a click) buys the focused row or answers the
//! question, left/right pick the answer, B dismisses the question, then closes. Hover
//! focuses a row. There is no Close button; an empty list has no focus, and Back leaves it.
//!
//! Every row is spawned (keyed, so a re-listing touches only what changed); the lists are
//! short (a trainer's skills, a guide's destinations). The view's `VirtualList` drives the
//! focus and paging; scrolling follows the focus (`scroll_to_focus`).

use std::collections::HashMap;

use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_input_focus::{FocusCause, InputFocus};
use bevy_math::{CompassOctant, Vec2};
use bevy_picking::events::PointerOver;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::prelude::*;
use bevy_ui_widgets::Activate;
use sf_rpg::service::{EntryDetail, EntryId, EntryRefusal, LabelRef};
use sf_rpg_ui::{ListNav, ListOutcome, ListToast, RowReason, ServiceListView, ServiceRow};
use sf_ui_bevy::{RichImages, ScreenStackRes, UiAction, UiActionEvent, UiHandlesBack, UiNavEvent, UiOwnsFocus, UiScreenRoot};

use crate::kit::{self, GAP, Row};
use crate::labels::ScreenLabels;
use crate::legend::{LegendLabels, Words, words};
use crate::list_screen::{DetailBlock, DetailLine, ListDetail, ListPicture, Painter, picture_row, write_detail};
use crate::trade::{ServiceIntent, ServiceLabels, ServiceScreenEvent};
use crate::widgets::{Question, ScreenColors, StatBar, breaks_words, classes, label, label_in, part, role, set_label, show, spawn_bar, text_px};
use crate::{is_target, screen_of};

/// The shares of the width: the rows, the focused one.
const SHARES: [f32; 2] = [2.0, 3.0]; // tunables: const (layout grid)

/// Label keys ([`ServiceLabels::texts`]) of the lines one list words its own way; the general
/// line where there is none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListTexts {
    /// Shown when nothing is listed ([`ServiceLabels::no_entries`]).
    pub empty: Option<LabelRef>,
    /// The purchase went through (`{entry}`, `{price}` replaced; [`ServiceLabels::bought`]).
    pub bought: Option<LabelRef>,
    /// What confirm does to a row, for the line of keys ([`LegendLabels::select`]).
    pub act: Option<LabelRef>,
    /// Said of every row at the right; nothing in general.
    pub note: Option<LabelRef>,
}

impl ListTexts {
    fn or(key: Option<&LabelRef>, general: &str, labels: &ServiceLabels) -> String {
        key.and_then(|k| labels.texts.get(&k.0)).map_or(general, String::as_str).to_owned()
    }
}

/// On a screen root: the service list over a [`ServiceListView`]. The host owns the view's
/// data; the screen reads it and turns input into requests.
#[derive(Component)]
#[require(Node, UiOwnsFocus, UiHandlesBack)]
pub struct ServiceListScreen {
    pub view: ServiceListView,
    /// The host's progress (0 to 1) of a purchase that passes time; `None` hides the bar.
    pub progress: Option<f32>,
    /// This list's own lines.
    pub texts: ListTexts,
    /// The picture of each entry that has one; the host keeps them with the entries.
    pub pictures: HashMap<EntryId, ListPicture>,
    /// The focused answer of the question: 0 yes, 1 no.
    answer: usize,
    close_sent: bool,
    /// Where the mouse stood when a key or the pad last moved the focus: rows that scroll under it there don't take it.
    still: Option<Vec2>,
}

impl ServiceListScreen {
    pub fn new(view: ServiceListView) -> Self {
        Self {
            view,
            progress: None,
            texts: ListTexts::default(),
            pictures: HashMap::new(),
            answer: 0,
            close_sent: false,
            still: None,
        }
    }

    #[must_use]
    pub fn with_texts(mut self, texts: ListTexts) -> Self {
        self.texts = texts;
        self
    }

    #[must_use]
    pub fn with_pictures(mut self, pictures: HashMap<EntryId, ListPicture>) -> Self {
        self.pictures = pictures;
        self
    }
}

/// A focusable part of the service list.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub enum ServicePart {
    Row(EntryId),
    Yes,
    No,
}

/// A row's name, its picture and what is said of it.
type Shown = (String, Option<ListPicture>, ListDetail);

/// A row's entities and what they show.
#[derive(Debug)]
struct Drawn {
    row: Row,
    picture: Option<Entity>,
    /// Name, price, whether it can be had, picture.
    seen: Option<(String, i64, bool, Option<ListPicture>)>,
}

/// The screen's parts and what they show.
#[derive(Component, Debug)]
pub struct ServiceListParts {
    title: Entity,
    gold: Entity,
    /// (title, gold) shown now.
    head_seen: Option<(String, u64)>,
    list: Entity,
    rows: crate::keyed::KeyedChildren<EntryId>,
    drawn: HashMap<EntryId, Drawn>,
    detail: Entity,
    /// What stands at the right now.
    detail_seen: Option<Shown>,
    empty: Entity,
    progress: Entity,
    note: Entity,
    note_text: String,
    question: Question,
    asked: bool,
}

impl ServiceListParts {
    /// The row showing `entry`.
    pub fn row(&self, entry: &EntryId) -> Option<Entity> {
        self.rows.get(entry)
    }

    /// Rows in display order.
    pub fn rows(&self) -> impl Iterator<Item = (&EntryId, Entity)> {
        self.rows.iter()
    }

    pub fn gold(&self) -> Entity {
        self.gold
    }

    pub fn empty_label(&self) -> Entity {
        self.empty
    }

    pub fn progress_bar(&self) -> Entity {
        self.progress
    }

    /// The bought / refused line.
    pub fn note(&self) -> Entity {
        self.note
    }

    /// The column about the focused row.
    pub fn detail(&self) -> Entity {
        self.detail
    }

    pub fn overlay(&self) -> Entity {
        self.question.overlay
    }

    /// Yes, then no.
    pub fn confirm_buttons(&self) -> [Entity; 2] {
        self.question.buttons
    }
}

pub(crate) fn spawn_service_list(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    labels: Res<ScreenLabels>,
    roots: Query<Entity, Added<ServiceListScreen>>,
) {
    let colors = &*colors;
    for root in &roots {
        let screen = kit::full_screen(&mut commands, root, "sf-service", "", colors);
        let right = Node { margin: UiRect::left(Val::Auto), ..Node::default() };
        let gold = commands.spawn((label("sf-service-gold", "", colors), ChildOf(screen.head))).insert(right).id();
        let list = kit::list(&mut commands, screen.body, "sf-service-list", SHARES[0]);
        let detail = kit::list(&mut commands, screen.body, "sf-service-about", SHARES[1]);
        let hidden = Node { display: Display::None, ..kit::reading_width() };
        let empty = commands.spawn((label_in("sf-service-empty", "", colors.muted, colors), breaks_words(), ChildOf(screen.body))).insert(hidden).id();
        // Its room is there without words, so nothing moves when it speaks.
        let foot = Node { flex_shrink: 0.0, align_items: AlignItems::Center, column_gap: text_px(GAP[1]), min_height: text_px(GAP[2] + GAP[0]), ..Node::default() };
        let foot = commands.spawn((part("sf-service-foot"), foot, ChildOf(root))).id();
        let progress = spawn_bar(&mut commands, foot, "sf-service-progress", StatBar { current: 0.0, max: 1.0, kind: String::new() }, colors);
        let note = commands.spawn((label("sf-service-note", "", colors), breaks_words(), ChildOf(foot))).id();
        let question = Question::spawn(
            &mut commands,
            root,
            [
                "sf-service-confirm",
                "sf-service-confirm-text",
                "sf-service-confirm-choices",
            ],
            [
                ("sf-service-yes", labels.yes.clone(), ServicePart::Yes),
                ("sf-service-no", labels.cancel.clone(), ServicePart::No),
            ],
            colors,
        );
        commands.entity(root).insert(ServiceListParts {
            title: screen.title,
            gold,
            head_seen: None,
            list,
            rows: crate::keyed::KeyedChildren::new(list),
            drawn: HashMap::new(),
            detail,
            detail_seen: None,
            empty,
            progress,
            note,
            note_text: String::new(),
            question,
            asked: false,
        });
    }
}

/// Everything said of `row`: why it cannot be had, the list's note, what one gets, what it costs.
fn detail_of(row: &ServiceRow, name: &str, gold: u64, texts: &ListTexts, labels: &ServiceLabels) -> ListDetail {
    let line = |name: &str, value: String| DetailLine { name: name.to_owned(), value, ..DetailLine::default() };
    let words = |key: &sf_rpg::RecordId| labels.text(key).lines().filter(|l| !l.trim().is_empty()).map(|l| line(l, String::new())).collect();
    let gets = match &row.entry.detail {
        EntryDetail::Stat { current, next, .. } => {
            vec![line(&labels.level, labels.level_change.replace("{from}", &current.to_string()).replace("{to}", &next.to_string()))]
        }
        EntryDetail::Destination { place, hours } => {
            // A journey that takes no time has none to tell.
            let mut out: Vec<_> = (*hours > 0).then(|| line(&labels.travel_time, labels.hours.replace("{n}", &hours.to_string()))).into_iter().collect();
            let place = labels.text(&place.0);
            if place != name {
                out.insert(0, line(&place, String::new()));
            }
            out
        }
        EntryDetail::Item { condition, max, .. } => {
            #[allow(clippy::cast_precision_loss)] // a share of a bar
            let fraction = (*condition as f32 / (*max).max(1) as f32).clamp(0.0, 1.0);
            vec![DetailLine { fraction: Some(fraction), ..line(&labels.condition, format!("{:.0} %", fraction * 100.0)) }]
        }
        EntryDetail::Grant { what } => words(what),
        EntryDetail::Text(key) => words(&key.0),
    };
    let why = row.reason.as_ref().map(|reason| match reason {
        RowReason::TooExpensive => labels.too_expensive.clone(),
        RowReason::Refused(why) => labels.text(&why.0),
    });
    let mut cost = vec![line(&labels.price, row.entry.price.to_string())];
    if let Some(left) = u64::try_from(row.entry.price).ok().and_then(|p| gold.checked_sub(p)) {
        cost.push(line(&labels.gold_left, left.to_string()));
    }
    let note = Some(ListTexts::or(texts.note.as_ref(), "", labels)).filter(|n| !n.is_empty());
    ListDetail {
        notes: why.into_iter().chain(note).collect(),
        blocks: [gets, cost].into_iter().filter(|l| !l.is_empty()).map(|lines| DetailBlock { lines, ..DetailBlock::default() }).collect(),
        ..ListDetail::default()
    }
}

fn entry_label(view: &ServiceListView, entry: &EntryId, labels: &ServiceLabels) -> String {
    view.row(entry)
        .map_or_else(|| labels.text(&entry.0), |r| labels.text(&r.entry.label.0))
}

fn toast_text(view: &ServiceListView, toast: &ListToast, texts: &ListTexts, labels: &ServiceLabels) -> String {
    match toast {
        ListToast::Bought { entry, price } => ListTexts::or(texts.bought.as_ref(), &labels.bought, labels)
            .replace("{entry}", &entry_label(view, entry, labels))
            .replace("{price}", &price.to_string()),
        ListToast::Refused { reason, .. } => match reason {
            EntryRefusal::TooExpensive => labels.too_expensive.clone(),
            EntryRefusal::Refused(why) => labels.text(&why.0),
            _ => labels.refused.clone(),
        },
    }
}

/// The view → head, rows (keyed, changed rows rewritten), the focused row, progress, note, question and focus.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn sync_service_list(
    mut commands: Commands,
    colors: Res<ScreenColors>,
    service: Res<ServiceLabels>,
    stack: Res<ScreenStackRes>,
    (mut images, server): (Option<ResMut<RichImages>>, Option<Res<AssetServer>>),
    mut screens: Query<(&UiScreenRoot, &mut ServiceListScreen, &mut ServiceListParts)>,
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

        let head = (service.text(&view.title().0), view.player_gold());
        if parts.head_seen.as_ref() != Some(&head) {
            set_label(&mut commands, parts.title, head.0.clone(), colors.text);
            set_label(&mut commands, parts.gold, format!("{} {}", service.your_gold, head.1), colors.text);
            parts.head_seen = Some(head);
        }

        let order: Vec<EntryId> = view.order().to_vec();
        // Nothing focused yet: the first row (a pad needs a starting point).
        if let Some(first) = order.first()
            && view.focus().is_none_or(|f| !order.contains(f))
        {
            view.focus_row(first);
        }
        let mut painter = Painter { images: images.as_deref_mut(), server: server.as_deref() };
        let (list, drawn) = (parts.list, &mut parts.drawn);
        parts.rows.sync(&mut commands, order.iter().cloned(), |commands, key| {
            let (row, picture) = picture_row(commands, list, "sf-service-row", screen.pictures.get(key), &mut painter, colors);
            commands.entity(row.button).insert(ServicePart::Row(key.clone()));
            // The name takes what the price leaves: sized by its own words it ends up letter under letter.
            commands.entity(row.label).entry::<Node>().and_modify(|mut node| {
                node.flex_grow = 1.0;
                node.flex_basis = Val::Px(0.0);
            });
            drawn.insert(key.clone(), Drawn { row, picture, seen: None });
            row.button
        });
        parts.drawn.retain(|k, _| order.contains(k));
        for key in &order {
            let (Some(drawn), Some(row)) = (parts.drawn.get_mut(key), view.row(key)) else { continue };
            let picture = screen.pictures.get(key).cloned();
            let now = (service.text(&row.entry.label.0), row.entry.price, row.enabled(), picture);
            if drawn.seen.as_ref() == Some(&now) {
                continue;
            }
            let (color, quiet) = if now.2 { (colors.text, colors.muted) } else { (colors.unavailable, colors.unavailable) };
            commands.entity(drawn.row.button).insert(classes("sf-service-row", &[(role::ROW, true), ("disabled", !now.2)]));
            set_label(&mut commands, drawn.row.label, now.0.clone(), color);
            set_label(&mut commands, drawn.row.value, now.1.to_string(), quiet);
            if let (Some(node), Some(picture)) = (drawn.picture, &now.3)
                && drawn.seen.as_ref().is_some_and(|s| s.3 != now.3)
            {
                painter.write(&mut commands, node, picture);
            }
            drawn.seen = Some(now);
        }
        let focused = view.focus().filter(|f| order.contains(f)).cloned();
        let about = focused.as_ref().and_then(|key| {
            let row = view.row(key)?;
            let name = service.text(&row.entry.label.0);
            let detail = detail_of(row, &name, view.player_gold(), &screen.texts, service);
            Some((name, screen.pictures.get(key).cloned(), detail))
        });
        if parts.detail_seen != about {
            if let Some((name, picture, detail)) = &about {
                write_detail(&mut commands, parts.detail, (name, picture.as_ref()), detail, &mut painter, colors);
            }
            parts.detail_seen = about;
        }
        for (entity, on) in [(parts.list, !order.is_empty()), (parts.detail, !order.is_empty()), (parts.empty, order.is_empty())] {
            if let Ok(mut node) = nodes.get_mut(entity) {
                show(&mut node, on);
            }
        }
        if order.is_empty() {
            set_label(&mut commands, parts.empty, ListTexts::or(screen.texts.empty.as_ref(), &service.no_entries, service), colors.muted);
        }

        if let Ok(mut node) = nodes.get_mut(parts.progress) {
            show(&mut node, screen.progress.is_some());
        }
        if let Some(p) = screen.progress
            && let Ok(mut bar) = bars.get_mut(parts.progress)
        {
            bar.set_if_neq(StatBar {
                current: p.clamp(0.0, 1.0),
                max: 1.0,
                kind: String::new(),
            });
        }

        if let Some(toast) = view.take_toast() {
            let text = toast_text(view, &toast, &screen.texts, service);
            if parts.note_text != text {
                commands.entity(parts.note).insert(Text::new(text.clone()));
                parts.note_text = text;
            }
        }

        let question = view.asking().map_or_else(String::new, |entry| {
            let price = view.row(entry).map_or(0, |r| r.entry.price);
            service
                .confirm_buy
                .replace("{entry}", &entry_label(view, entry, service))
                .replace("{price}", &price.to_string())
        });
        let asking = !question.is_empty();
        if asking && !parts.asked {
            // A new question starts on yes.
            screen.answer = 0;
        }
        parts.asked = asking;
        parts
            .question
            .set(&mut commands, &mut nodes, question, colors);

        if is_target(&stack, root) {
            let wanted = if asking {
                Some(parts.question.buttons[screen.answer.min(1)])
            } else {
                focused.as_ref().and_then(|f| parts.rows.get(f))
            };
            if focus.get() != wanted {
                match wanted {
                    Some(wanted) => focus.set(wanted, FocusCause::Navigated),
                    None => focus.clear(),
                }
            }
        }
    }
}

fn intent_of(outcome: ListOutcome) -> ServiceIntent {
    match outcome {
        ListOutcome::Request(request) => ServiceIntent::Request(request),
        ListOutcome::Close => ServiceIntent::Close,
    }
}

impl ServiceListScreen {
    /// What the buttons do now (`legend.rs`; checked against `ServiceListView::nav` and [`on_service_part`]).
    pub(crate) fn legend(&self, labels: &ScreenLabels, own: &LegendLabels, service: &ServiceLabels) -> Words {
        let view = &self.view;
        if view.asking().is_some() {
            return words([(true, UiAction::Confirm, &own.select), (true, UiAction::Back, &labels.no)]);
        }
        let selects = view.focus().is_some_and(|entry| !view.is_buying() && view.row(entry).is_some_and(ServiceRow::enabled));
        let act = ListTexts::or(self.texts.act.as_ref(), &own.select, service);
        let pages = view.rows().len() > 1;
        words([
            (selects, UiAction::Confirm, &act),
            (pages, UiAction::TabPrev, &own.previous),
            (pages, UiAction::TabNext, &own.next),
            (true, UiAction::Back, &service.close),
        ])
    }
}

/// Run condition: a list closed (by a click, too) and its screen did not yet.
pub(crate) fn closes(screens: Query<&ServiceListScreen>) -> bool {
    screens.iter().any(|s| s.view.is_closed() && !s.close_sent)
}

/// Up/down move, left/right pick the answer, LB/RB page, B dismisses or closes; closes the
/// screen once the view is closed.
pub(crate) fn service_list_input(
    mut navs: MessageReader<UiNavEvent>,
    mut actions: MessageReader<UiActionEvent>,
    mut stack: ResMut<ScreenStackRes>,
    mut screens: Query<(Entity, &UiScreenRoot, &mut ServiceListScreen)>,
    mut out: MessageWriter<ServiceScreenEvent>,
    pointers: Query<(&PointerId, &PointerLocation)>,
) {
    let navs: Vec<UiNavEvent> = navs.read().cloned().collect();
    let actions: Vec<UiActionEvent> = actions.read().cloned().collect();
    for (entity, root, mut screen) in &mut screens {
        let screen = &mut *screen;
        let mut outcomes = Vec::new();
        for nav in navs.iter().filter(|n| n.screen == root.0) {
            let asking = screen.view.asking().is_some();
            screen.still = pointers.iter().find(|(id, _)| id.is_mouse()).and_then(|(_, at)| at.location()).map(|l| l.position);
            match nav.direction {
                CompassOctant::East if asking => screen.answer = 1,
                CompassOctant::West if asking => screen.answer = 0,
                CompassOctant::North => outcomes.extend(screen.view.nav(ListNav::Move(-1))),
                CompassOctant::South => outcomes.extend(screen.view.nav(ListNav::Move(1))),
                _ => {}
            }
        }
        for action in actions.iter().filter(|a| a.screen == root.0) {
            let nav = match action.action {
                UiAction::TabPrev => ListNav::Page(-1),
                UiAction::TabNext => ListNav::Page(1),
                UiAction::Back => ListNav::Back,
                _ => continue,
            };
            outcomes.extend(screen.view.nav(nav));
        }
        for outcome in outcomes {
            out.write(ServiceScreenEvent {
                screen: entity,
                intent: intent_of(outcome),
            });
        }
        if screen.view.is_closed() && !screen.close_sent {
            screen.close_sent = true;
            stack.0.close(root.0.as_str());
        }
    }
}

/// A part activated (A, Enter, click): buy a row, answer the question.
pub(crate) fn on_service_part(
    activate: On<Activate>,
    kinds: Query<&ServicePart>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut ServiceListScreen>,
    mut out: MessageWriter<ServiceScreenEvent>,
) {
    let Ok(kind) = kinds.get(activate.entity) else {
        return;
    };
    let Some(root) = screen_of(activate.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    let Ok(mut screen) = screens.get_mut(root) else {
        return;
    };
    let view = &mut screen.view;
    let outcome = match kind {
        ServicePart::Yes => view.confirm(),
        ServicePart::No => {
            view.dismiss();
            None
        }
        // The question is modal.
        _ if view.asking().is_some() => None,
        ServicePart::Row(entry) => view.activate(entry),
    };
    if let Some(outcome) = outcome {
        out.write(ServiceScreenEvent {
            screen: root,
            intent: intent_of(outcome),
        });
    }
}

/// Hover focuses a row (not one that scrolls under a mouse at rest).
pub(crate) fn on_service_row_over(
    over: On<PointerOver>,
    kinds: Query<&ServicePart>,
    parents: Query<&ChildOf>,
    mut screens: Query<&mut ServiceListScreen>,
) {
    let Ok(ServicePart::Row(entry)) = kinds.get(over.entity) else {
        return;
    };
    let Some(root) = screen_of(over.entity, &parents, |e| screens.contains(e)) else {
        return;
    };
    if let Ok(mut screen) = screens.get_mut(root)
        && screen.view.asking().is_none()
        && screen.view.focus() != Some(entry)
        && screen.still != Some(over.pointer.position)
    {
        screen.still = None;
        screen.view.focus_row(entry);
    }
}
