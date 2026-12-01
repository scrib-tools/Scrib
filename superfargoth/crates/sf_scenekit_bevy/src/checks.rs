//! The Checks tab (TK-11): each check's look-for text and its 1-4 questions with Yes / No / Skip,
//! and one short note per check. Each answer and each saved note is appended to
//! `scene-verdicts.toml` ([`VerdictFile::path`], set by the game to its user data folder) for agents
//! to copy into the visual-check entries. The kit records; it never judges.

use std::collections::HashMap;
use std::path::PathBuf;

use bevy_color::Alpha;
use bevy_ecs::prelude::*;
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::ButtonState;
use bevy_text::{TextColor, TextFont};
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use sf_scenekit::{Answer, Kit, Verdict, append_toml, note_toml};

use crate::panel::KitButton;
use crate::{ActiveKit, KitToast, Look};

/// Where answers go and what was answered this run.
#[derive(Resource, Default, Debug)]
pub struct VerdictFile {
    /// `<user data>/scene-verdicts.toml`; `None`: answers are logged only.
    pub path: Option<PathBuf>,
    /// This run's answers, by (check, question index).
    pub answers: HashMap<(String, usize), Answer>,
    /// Each check's note being typed.
    pub notes: HashMap<String, String>,
    /// The check whose note box takes the keys.
    pub typing: Option<String>,
}

/// A check's note text node.
#[derive(Component, Clone, Debug)]
pub struct KitNoteText(pub String);

fn now_text() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or_else(|_| "0".to_owned(), |d| d.as_secs().to_string())
}

fn append(world: &mut World, entry: &str) -> Result<(), String> {
    let Some(path) = world.resource::<VerdictFile>().path.clone() else { return Ok(()) };
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, append_toml(&existing, entry)).map_err(|e| format!("{}: {e}", path.display()))
}

fn toast(world: &mut World, text: String) {
    let now = world.get_resource::<Time<Real>>().map_or(0.0, Time::elapsed_secs);
    world.resource_mut::<KitToast>().show(text, now);
}

/// Records an answer to question `question` (0-based) of `check`: kept for the buttons, appended
/// to the file, confirmed by the toast. Returns the confirmation.
pub fn answer(world: &mut World, check: &str, question: usize, answer: Answer) -> String {
    let Some(kit) = world.get_resource::<ActiveKit>() else { return String::new() };
    let Some(q) = kit.kit.checks.iter().find(|c| c.id == check).and_then(|c| c.questions.get(question)).cloned() else { return String::new() };
    let verdict = Verdict { scene: kit.scene.clone(), check: check.to_owned(), question: q, answer, time: now_text() };
    world.resource_mut::<VerdictFile>().answers.insert((check.to_owned(), question), answer);
    let message = match append(world, &verdict.to_toml()) {
        Ok(()) => format!("{check} Q{}: {}", question + 1, answer.label()),
        Err(e) => format!("{check} Q{}: {} (not saved: {e})", question + 1, answer.label()),
    };
    toast(world, message.clone());
    message
}

/// Typing goes to `check`'s note until Enter saves it.
pub(crate) fn focus_note(world: &mut World, check: &str) {
    world.resource_mut::<VerdictFile>().typing = Some(check.to_owned());
}

/// Saves `check`'s note (an empty one is dropped).
pub fn save_note(world: &mut World, check: &str) -> String {
    let note = world.resource::<VerdictFile>().notes.get(check).cloned().unwrap_or_default();
    world.resource_mut::<VerdictFile>().typing = None;
    if note.trim().is_empty() {
        return String::new();
    }
    let scene = world.get_resource::<ActiveKit>().map(|k| k.scene.clone()).unwrap_or_default();
    let message = match append(world, &note_toml(&scene, check, note.trim(), &now_text())) {
        Ok(()) => format!("{check}: note saved"),
        Err(e) => format!("{check}: note not saved ({e})"),
    };
    toast(world, message.clone());
    message
}

/// Keys into the focused note: text appends, Backspace deletes, Enter saves, Esc leaves it.
pub(crate) fn type_note(mut keys: MessageReader<KeyboardInput>, mut file: ResMut<VerdictFile>, mut commands: Commands) {
    let Some(check) = file.typing.clone() else {
        keys.clear();
        return;
    };
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        match k.key_code {
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let check = check.clone();
                commands.queue(move |world: &mut World| {
                    save_note(world, &check);
                });
                return;
            }
            KeyCode::Backspace => {
                file.notes.entry(check.clone()).or_default().pop();
            }
            KeyCode::Escape => file.typing = None,
            _ => {
                if let Some(t) = k.text.as_ref().filter(|t| t.chars().all(|c| !c.is_control())) {
                    file.notes.entry(check.clone()).or_default().push_str(t);
                }
            }
        }
    }
}

/// The note texts and answer buttons follow the file's state.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn sync_checks(file: Res<VerdictFile>, mut notes: Query<(&KitNoteText, &mut Text)>, mut buttons: Query<(&KitButton, &mut BackgroundColor)>, tunables: Option<Res<sf_tunables_bevy::Tunables>>) {
    if notes.is_empty() {
        return;
    }
    let look = Look::from_tunables(tunables.as_deref());
    for (n, mut t) in &mut notes {
        let typing = file.typing.as_deref() == Some(n.0.as_str());
        let note = file.notes.get(&n.0).map_or("", String::as_str);
        let s = if typing { format!("note: {note}|  (Enter saves)") } else if note.is_empty() { "note: (click to type)".to_owned() } else { format!("note: {note}") };
        if t.0 != s {
            t.0 = s;
        }
    }
    for (b, mut bg) in &mut buttons {
        let KitButton::Answer { check, question, answer } = b else { continue };
        let live = file.answers.get(&(check.clone(), *question)) == Some(answer);
        let want = if live { look.accent.with_alpha(0.45) } else { look.button };
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

/// The Checks tab's rows.
pub(crate) fn spawn_checks(world: &mut World, body: Entity, kit: &Kit, look: &Look) {
    let text = |world: &mut World, parent: Entity, s: &str, color| {
        world.spawn((Text::new(s), TextFont::from_font_size(look.font), TextColor(color), ChildOf(parent))).id()
    };
    for check in &kit.checks {
        let block = world.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..Node::default() }, ChildOf(body))).id();
        text(world, block, &check.id, look.accent);
        if !check.look_for.is_empty() {
            text(world, block, &check.look_for, look.dim);
        }
        for (i, q) in check.questions.iter().enumerate() {
            text(world, block, q, look.text);
            let line = world.spawn((Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(4.0), ..Node::default() }, ChildOf(block))).id();
            for a in Answer::ALL {
                let b = world
                    .spawn((
                        bevy_ui_widgets::Button,
                        KitButton::Answer { check: check.id.clone(), question: i, answer: a },
                        Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), ..Node::default() },
                        BackgroundColor(look.button),
                        ChildOf(line),
                    ))
                    .id();
                text(world, b, a.label(), look.text);
            }
        }
        let note = world
            .spawn((bevy_ui_widgets::Button, KitButton::Note(check.id.clone()), Node { padding: UiRect::all(Val::Px(3.0)), ..Node::default() }, BackgroundColor(look.button), ChildOf(block)))
            .id();
        world.spawn((KitNoteText(check.id.clone()), Text::new("note: (click to type)"), TextFont::from_font_size(look.font), TextColor(look.dim), ChildOf(note)));
    }
}
