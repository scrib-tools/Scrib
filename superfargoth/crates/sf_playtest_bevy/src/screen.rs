//! Reads the screens as a person does, once per frame after the UI has drawn them.

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input_focus::InputFocus;
use bevy_text::TextSpan;
use bevy_ui::prelude::{ImageNode, Text};
use bevy_ui::{Display, FlexDirection, InteractionDisabled, Node};
use sf_playtest::{Line, Row, Screen, What};
use sf_ui_bevy::{ScreenStackRes, UiFocusable, UiScreenRoot};
use sf_ui_screens::hud::HudParts;

use crate::Playtest;

type Part = (&'static Node, Option<&'static Visibility>, Option<&'static Text>, Has<UiFocusable>, Has<InteractionDisabled>, Has<ImageNode>);
type Tree<'w, 's> = (Query<'w, 's, Part>, Query<'w, 's, &'static Children>, Query<'w, 's, &'static TextSpan>);

/// A node of its own.
type Top = (With<Node>, Without<ChildOf>);

fn shows(node: &Node, visibility: Option<&Visibility>) -> bool {
    node.display != Display::None && visibility != Some(&Visibility::Hidden)
}

/// One screen being read.
struct Reading<'a> {
    screen: &'a str,
    /// It hears the keys: its buttons can be chosen.
    hears: bool,
    page: Screen,
    path: Vec<(usize, bool)>,
    /// The button the texts are on.
    row: Option<usize>,
}

impl Reading<'_> {
    fn read(&mut self, at: Entity, tree: &Tree) {
        let Ok((node, visibility, text, button, greyed, _)) = tree.0.get(at) else { return };
        if !shows(node, visibility) {
            return;
        }
        let outer = self.row;
        if button && self.hears {
            self.row = Some(self.page.rows.len());
            self.page.rows.push(Row { id: at.to_bits(), words: Vec::new(), greyed, path: self.path.clone() });
        }
        let children = || tree.1.get(at).into_iter().flatten().copied();
        if let Some(text) = text {
            let words: String = std::iter::once(text.0.as_str()).chain(children().filter_map(|c| tree.2.get(c).ok()).map(|s| s.0.as_str())).collect();
            if !words.trim().is_empty() {
                if let Some(row) = self.row {
                    self.page.rows[row].words.push(words.clone());
                }
                self.page.lines.push(Line { screen: self.screen.to_owned(), words });
            }
        }
        let beside = matches!(node.flex_direction, FlexDirection::Row | FlexDirection::RowReverse);
        // A button that shows a picture in place of its label: the picture says it.
        let part = |c: Entity| tree.0.get(c).ok();
        if button && children().filter_map(part).any(|p| p.5 && shows(p.0, p.1)) {
            for hidden in children().filter_map(part).filter(|p| !shows(p.0, p.1)).filter_map(|p| p.2).filter(|t| !t.0.trim().is_empty()) {
                self.page.lines.push(Line { screen: self.screen.to_owned(), words: hidden.0.clone() });
                if let Some(row) = self.row {
                    self.page.rows[row].words.push(hidden.0.clone());
                }
            }
        }
        for (i, child) in children().enumerate() {
            self.path.push((i, beside));
            self.read(child, tree);
            self.path.pop();
        }
        self.row = outer;
    }
}

pub(crate) fn read(
    stack: Option<Res<ScreenStackRes>>,
    focus: Option<Res<InputFocus>>,
    roots: Query<(Entity, Option<&UiScreenRoot>), Top>,
    tree: Tree,
    huds: Query<(&HudParts, &UiScreenRoot)>,
    mut test: ResMut<Playtest>,
) {
    test.keys.screen_read();
    let Some(stack) = stack else { return };
    let hears = stack.0.input_target().map(|s| s.id.clone());
    let open: Vec<String> = stack.0.visible().map(|s| s.id.to_string()).collect();
    let mut reading = Reading { screen: "", hears: false, page: Screen { open: open.clone(), lit: focus.and_then(|f| f.get()).map(Entity::to_bits), ..Screen::default() }, path: Vec::new(), row: None };
    // What is on no screen (notices) comes last.
    for name in open.iter().map(String::as_str).chain([""]) {
        (reading.screen, reading.hears) = (name, hears.as_ref().is_some_and(|h| h.as_str() == name));
        for (root, _) in roots.iter().filter(|(_, r)| r.map_or("", |r| r.0.as_str()) == name) {
            reading.read(root, &tree);
        }
    }
    let mut now = reading.page;
    let words = |e: Entity| tree.0.get(e).ok().filter(|p| shows(p.0, p.1)).and_then(|p| p.2).map(|t| t.0.clone());
    let prompt = huds.iter().filter(|(_, root)| open.iter().any(|o| o.as_str() == root.0.as_str())).find(|(hud, _)| tree.0.get(hud.prompt()).is_ok_and(|p| shows(p.0, p.1)));
    now.prompt = prompt.and_then(|(hud, _)| words(hud.prompt_text()));

    let test = &mut *test;
    let was = std::mem::replace(&mut test.sight.screen, now);
    let (now, tick) = (&test.sight.screen, test.sight.tick);
    for (names, others, open) in [(&was.open, &now.open, false), (&now.open, &was.open, true)] {
        for name in names.iter().filter(|n| !others.contains(n)) {
            test.log.push(tick, What::Screen { name: name.clone(), open });
        }
    }
    for line in now.lines.iter().filter(|l| !was.lines.contains(l)) {
        test.log.push(tick, What::Says { screen: line.screen.clone(), words: line.words.clone() });
    }
}
