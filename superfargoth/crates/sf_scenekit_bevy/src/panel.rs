//! The panel's tree: built from the selected tab's rows when opened (or on a tab click), despawned
//! when closed; synced to the live values every frame while open. Sliders generalise the cloud
//! lab's (`bevy_ui_widgets::Slider`, a controlled widget: we keep its value and place the thumb);
//! switches, options, A/B arms, buttons and tabs are `bevy_ui_widgets::Button`s (one widget kind
//! for the mouse and the pad's focus).

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_text::{TextColor, TextFont};
use bevy_ui::prelude::*;
use bevy_ui_widgets::{Activate, Slider, SliderOrientation, SliderRange, SliderStep, SliderThumb, SliderValue, TrackClick, ValueChange};
use sf_scenekit::{Answer, KitValue, Row, snap};

use crate::{ActiveKit, KitPanel, KitTabBody, Look, Tab, current, press, reset_section, set_open, tabs};

/// The panel's root.
#[derive(Component)]
pub struct KitPanelRoot;

/// One per row of the shown tab (what a test counts).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct KitRowNode(pub String);


/// The panel's draw and pick order: above every game UI layer (a host's screen stack: HUD, menus, modals, toasts,
/// tooltips) and below the console (`i32::MAX - 1`) and a fade (`i32::MAX`). At 100 it sat under the HUD's full-screen
/// root, which took every click (BG-128).
pub const PANEL_Z: i32 = i32::MAX - 8;

/// What a panel button does.
#[derive(Component, Clone, Debug, PartialEq)]
pub enum KitButton {
    /// Change a row (`None`: a switch flips, a button fires).
    Row { row: String, value: Option<KitValue> },
    Tab(usize),
    Reset(usize),
    Answer { check: String, question: usize, answer: Answer },
    /// Focus a check's note box (typing goes there until Enter).
    Note(String),
    Close,
}

/// A row's slider: the row, its thumb and value text, and the value (ours) it last showed or wrote.
#[derive(Component, Debug)]
pub struct KitSlider {
    pub row: String,
    pub thumb: Entity,
    pub text: Entity,
    pub seen: Option<f64>,
}

/// A text showing a row's value (slider value, switch state, readout).
#[derive(Component, Clone, Debug)]
pub struct KitValueText(pub String);

/// The options line of a choice row with provided options, and the list it shows (a list of another length rebuilds the
/// panel; a relabelled one renames the buttons in place).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct KitOptionsLine {
    pub row: String,
    pub built: Vec<String>,
}

const THUMB_W: f32 = 10.0;

fn text(world: &mut World, parent: Entity, s: impl Into<String>, font: f32, color: bevy_color::Color) -> Entity {
    world.spawn((Text::new(s), TextFont::from_font_size(font), TextColor(color), ChildOf(parent))).id()
}

fn button(world: &mut World, parent: Entity, label: &str, action: KitButton, look: &Look) -> Entity {
    let b = world
        .spawn((
            bevy_ui_widgets::Button,
            action,
            Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)), margin: UiRect::right(Val::Px(4.0)), ..Node::default() },
            BackgroundColor(look.button),
            ChildOf(parent),
        ))
        .id();
    text(world, b, label, look.font, look.text);
    b
}

fn line(world: &mut World, parent: Entity) -> Entity {
    world
        .spawn((
            Node { flex_direction: FlexDirection::Row, flex_wrap: FlexWrap::Wrap, align_items: AlignItems::Center, column_gap: Val::Px(6.0), row_gap: Val::Px(2.0), ..Node::default() },
            ChildOf(parent),
        ))
        .id()
}

fn thumb_left(range: SliderRange, v: f32) -> Val {
    Val::Percent(range.thumb_position(v).clamp(0.0, 1.0) * 100.0)
}

fn spawn_row(world: &mut World, body: Entity, row: &Row, look: &Look) {
    let provided = matches!(row, Row::Choice { options_from: Some(_), .. });
    let row = &crate::resolved(world, row);
    let node = world
        .spawn((KitRowNode(row.id().to_owned()), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..Node::default() }, ChildOf(body)))
        .id();
    let head = line(world, node);
    // A button row has no separate label: its button carries it.
    if !matches!(row, Row::Button { .. }) {
        world.spawn((Text::new(row.label()), TextFont::from_font_size(look.font), TextColor(look.text), Node { width: Val::Px(look.width * 0.38), ..Node::default() }, ChildOf(head)));
    }
    let id = row.id().to_owned();
    match row {
        Row::Slider { min, max, step, .. } => {
            #[allow(clippy::cast_possible_truncation)]
            let (lo, hi, st) = (*min as f32, *max as f32, *step as f32);
            let range = SliderRange::new(lo, hi);
            let slider = world
                .spawn((
                    Slider { track_click: TrackClick::Snap, orientation: SliderOrientation::Horizontal },
                    range,
                    SliderStep(st),
                    SliderValue(lo),
                    Node { width: Val::Px(look.width * 0.36), height: Val::Px(10.0), ..Node::default() },
                    BackgroundColor(look.dim.with_alpha(0.4)),
                    ChildOf(head),
                ))
                .id();
            let travel = world
                .spawn((
                    Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(THUMB_W), top: Val::Px(0.0), bottom: Val::Px(0.0), ..Node::default() },
                    ChildOf(slider),
                ))
                .id();
            let thumb = world
                .spawn((
                    SliderThumb,
                    Node { position_type: PositionType::Absolute, left: thumb_left(range, lo), top: Val::Px(-4.0), width: Val::Px(THUMB_W), height: Val::Px(18.0), ..Node::default() },
                    BackgroundColor(look.text),
                    ChildOf(travel),
                ))
                .id();
            let value = world.spawn((KitValueText(id.clone()), Text::new(""), TextFont::from_font_size(look.font), TextColor(look.text), ChildOf(head))).id();
            world.entity_mut(slider).insert(KitSlider { row: id, thumb, text: value, seen: None });
        }
        Row::Toggle { .. } => {
            let b = button(world, head, "", KitButton::Row { row: id.clone(), value: None }, look);
            let t = world.entity(b).get::<Children>().and_then(|c| c.first().copied());
            if let Some(t) = t {
                world.entity_mut(t).insert(KitValueText(id));
            }
        }
        Row::Choice { options, .. } => {
            let opts = line(world, node);
            if provided {
                world.entity_mut(opts).insert(KitOptionsLine { row: id.clone(), built: options.clone() });
            }
            for (i, o) in options.iter().enumerate() {
                button(world, opts, o, KitButton::Row { row: id.clone(), value: Some(KitValue::Index(i)) }, look);
            }
        }
        Row::Ab { a, b, .. } => {
            for (i, arm) in [a, b].into_iter().enumerate() {
                let key = if i == 0 { "A" } else { "B" };
                button(world, head, &format!("{key}: {}", arm.label), KitButton::Row { row: id.clone(), value: Some(KitValue::Index(i)) }, look);
            }
        }
        Row::Button { label, .. } => {
            button(world, head, label, KitButton::Row { row: id, value: None }, look);
        }
        Row::Readout { .. } => {
            world.spawn((KitValueText(id), Text::new(""), TextFont::from_font_size(look.font), TextColor(look.accent), ChildOf(head)));
        }
    }
}

/// Builds the panel on open and on a tab change; despawns it on close.
pub(crate) fn rebuild(world: &mut World, mut built: Local<Option<(usize, u64)>>) {
    let (open, tab, generation) = {
        let p = world.resource::<KitPanel>();
        (p.open, p.tab, p.generation)
    };
    let mut roots = world.query_filtered::<Entity, With<KitPanelRoot>>();
    let existing: Vec<Entity> = roots.iter(world).collect();
    if !open {
        for e in existing {
            world.entity_mut(e).despawn();
        }
        *built = None;
        return;
    }
    if *built == Some((tab, generation)) && !existing.is_empty() {
        return;
    }
    for e in existing {
        world.entity_mut(e).despawn();
    }
    *built = Some((tab, generation));
    let look = Look::read(world);
    let tabs = tabs(world);
    let kit = world.get_resource::<ActiveKit>().cloned();
    let (chord, _) = crate::input::chord(world);
    let root = world
        .spawn((
            KitPanelRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                right: Val::Px(8.0),
                max_height: Val::Percent(96.0),
                width: Val::Px(look.width),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(8.0)),
                overflow: Overflow::clip_y(),
                ..Node::default()
            },
            BackgroundColor(look.bg),
            GlobalZIndex(PANEL_Z),
        ))
        .id();
    let head = line(world, root);
    let title = kit.as_ref().map_or("Panel", |k| k.kit.title.as_str()).to_owned();
    text(world, head, title, look.font, look.text);
    button(world, head, &format!("Close ({} / Esc)", chord.label()), KitButton::Close, &look);
    let strip = line(world, root);
    for (i, t) in tabs.iter().enumerate() {
        let b = button(world, strip, &t.name(kit.as_ref().map(|k| &k.kit)), KitButton::Tab(i), &look);
        if i == tab {
            world.entity_mut(b).insert(BackgroundColor(look.accent.with_alpha(0.45)));
        }
    }
    let body = world.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..Node::default() }, ChildOf(root))).id();
    match tabs.get(tab) {
        Some(Tab::Section(i)) => {
            if let Some(section) = kit.as_ref().and_then(|k| k.kit.sections.get(*i)) {
                for row in &section.rows {
                    spawn_row(world, body, row, &look);
                }
                // Only a tab with tunable rows has something to peel; a tab of scene actions has its own buttons.
                if section.rows.iter().any(|r| matches!(r.bind(), Ok(sf_scenekit::Bind::Tunable(_)))) {
                    button(world, body, "Reset this tab", KitButton::Reset(*i), &look);
                }
            }
        }
        Some(Tab::Checks) => {
            if let Some(kit) = &kit {
                crate::checks::spawn_checks(world, body, &kit.kit, &look);
            }
        }
        Some(Tab::External(name)) => {
            world.entity_mut(body).insert(KitTabBody(name.clone()));
        }
        None => {
            text(world, body, "No controls in this scene", look.font, look.dim);
        }
    }
}

/// Renames an options line's buttons (in index order) to `options`, and records them as its list.
fn relabel(world: &mut World, line: Entity, options: &[String]) {
    let buttons: Vec<Entity> = world.entity(line).get::<Children>().map(|c| c.iter().collect()).unwrap_or_default();
    for (b, label) in buttons.into_iter().zip(options) {
        let Some(t) = world.entity(b).get::<Children>().and_then(|c| c.first().copied()) else { continue };
        if let Some(mut text) = world.get_mut::<Text>(t)
            && text.0 != *label
        {
            text.0.clone_from(label);
        }
    }
    if let Some(mut l) = world.get_mut::<KitOptionsLine>(line) {
        l.built = options.to_vec();
    }
}

/// Moves sliders, value texts and the live options to the values now (a change from the console,
/// BRP or a key moves the widget; a drag is never pulled back: [`KitSlider::seen`]).
pub(crate) fn sync(world: &mut World) {
    if !world.resource::<KitPanel>().open {
        return;
    }
    let Some(kit) = world.get_resource::<ActiveKit>().cloned() else { return };
    let look = Look::read(world);
    // A provided option list that changed. Same length (a label that says "(edited)"): the buttons are renamed in place,
    // so nothing under the cursor is despawned or moves to another index. Another length (a weather added by a reload):
    // rebuild the panel.
    let mut lines = world.query::<(Entity, &KitOptionsLine)>();
    let changed: Vec<(Entity, Vec<String>, bool)> = lines
        .iter(world)
        .filter_map(|(e, l)| match crate::resolved(world, kit.kit.row(&l.row)?) {
            Row::Choice { options, .. } if options != l.built => Some((e, options.clone(), options.len() == l.built.len())),
            _ => None,
        })
        .collect();
    if changed.iter().any(|(_, _, same_len)| !same_len) {
        world.resource_mut::<KitPanel>().generation += 1;
        return;
    }
    for (line, options, _) in changed {
        relabel(world, line, &options);
    }
    let mut rows = world.query::<&KitRowNode>();
    let shown: Vec<String> = rows.iter(world).map(|r| r.0.clone()).collect();
    let values: Vec<(String, Option<KitValue>)> = shown.iter().filter_map(|id| kit.kit.row(id)).map(|r| (r.id().to_owned(), current(world, r))).collect();
    let value_of = |id: &str| values.iter().find(|(r, _)| r == id).and_then(|(_, v)| v.clone());
    // Sliders.
    let mut sliders = world.query::<(Entity, &mut KitSlider, &SliderValue)>();
    let mut moves: Vec<(Entity, f32, Entity)> = Vec::new();
    for (entity, mut s, value) in sliders.iter_mut(world) {
        let Some(Row::Slider { min, max, step, .. }) = kit.kit.row(&s.row) else { continue };
        let mut shown = value.0;
        if let Some(KitValue::Float(src)) = value_of(&s.row)
            && s.seen.is_none_or(|seen| (seen - src).abs() > 1e-6 * src.abs().max(1.0))
        {
            s.seen = Some(src);
            #[allow(clippy::cast_possible_truncation)]
            {
                shown = snap(src, *min, *max, *step) as f32;
            }
        }
        moves.push((entity, shown, s.thumb));
    }
    for (entity, v, thumb) in moves {
        let range = *world.entity(entity).get::<SliderRange>().expect("slider range");
        if world.entity(entity).get::<SliderValue>().is_some_and(|sv| (sv.0 - v).abs() > 1e-6) {
            world.entity_mut(entity).insert(SliderValue(v));
        }
        let left = thumb_left(range, v);
        if let Some(mut node) = world.get_mut::<Node>(thumb)
            && node.left != left
        {
            node.left = left;
        }
    }
    // Value texts.
    let mut texts = world.query::<(&KitValueText, &mut Text)>();
    for (k, mut t) in texts.iter_mut(world) {
        let Some(row) = kit.kit.row(&k.0) else { continue };
        let s = value_of(&k.0).map_or_else(|| "-".to_owned(), |v| row.show(&v));
        if t.0 != s {
            t.0 = s;
        }
    }
    // Live options, arms and switches.
    let mut buttons = world.query::<(&KitButton, &mut BackgroundColor)>();
    for (b, mut bg) in buttons.iter_mut(world) {
        let KitButton::Row { row, value } = b else { continue };
        let now = value_of(row);
        let live = match (value, &now) {
            (Some(v), Some(n)) => v == n,
            (None, Some(KitValue::Bool(on))) => *on,
            _ => false,
        };
        let want = if live { look.accent.with_alpha(0.45) } else { look.button };
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

/// A panel button: change a row, switch tab, reset, answer a check, close.
#[allow(clippy::needless_pass_by_value)] // observer parameters
pub(crate) fn on_activate(ev: On<Activate>, buttons: Query<&KitButton>, mut commands: Commands) {
    let Ok(b) = buttons.get(ev.entity) else { return };
    let b = b.clone();
    commands.queue(move |world: &mut World| match b {
        KitButton::Row { row, value } => {
            if let Err(e) = press(world, &row, value) {
                bevy_log::warn!("[kit] {row}: {e}");
            }
        }
        KitButton::Tab(i) => {
            let mut p = world.resource_mut::<KitPanel>();
            p.tab = i;
            p.generation += 1;
        }
        KitButton::Reset(i) => {
            reset_section(world, i);
            world.resource_mut::<KitPanel>().generation += 1;
        }
        KitButton::Answer { check, question, answer } => {
            crate::checks::answer(world, &check, question, answer);
        }
        KitButton::Note(check) => crate::checks::focus_note(world, &check),
        KitButton::Close => set_open(world, false),
    });
}

/// A drag or a track click: snap, show it, write it.
#[allow(clippy::needless_pass_by_value)] // observer parameters
pub(crate) fn on_slider(change: On<ValueChange<f32>>, mut sliders: Query<&mut KitSlider>, kit: Option<Res<ActiveKit>>, mut commands: Commands) {
    let Ok(mut s) = sliders.get_mut(change.source) else { return };
    let Some(Row::Slider { min, max, step, .. }) = kit.as_ref().and_then(|k| k.kit.row(&s.row)) else { return };
    let v = snap(f64::from(change.value), *min, *max, *step);
    s.seen = Some(v);
    #[allow(clippy::cast_possible_truncation)]
    commands.entity(change.source).insert(SliderValue(v as f32));
    let row = s.row.clone();
    commands.queue(move |world: &mut World| {
        if let Err(e) = press(world, &row, Some(KitValue::Float(v))) {
            bevy_log::warn!("[kit] {row}: {e}");
        }
    });
}
