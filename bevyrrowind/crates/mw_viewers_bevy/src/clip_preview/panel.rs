//! The browse window's button panel (owner 2026-12-14: test scenes are driven from a panel, not keys). It is the test scene kit's
//! panel (`sf_scenekit_bevy`: tabs, choice rows, a slider, switches, the toast that confirms each click), fed an [`ActiveKit`]
//! built at run time from the folder's takes: one tab per activity (the first folder under it), each with the same player block
//! (now, play / pause, restart, -10 s / +10 s, a time slider, the speed, "camera follows actor") and that activity's takes as
//! clickable options. The kit lives inside a level, but its panel only needs the resource: no level, no fork.
//!
//! Every row binds an action (`cp.*`) that calls the browser's own state; the keys stay (arrows, Space, `-` / `=`, L, X). Without
//! `--rate` nothing here shows or writes a verdict ([`super::live::Browse::rate`]); the overlay is one line ([`plain_line`]).
//! A seek restarts the take at that clip time (the actor stands on the mark, as at every start), so a take whose hips wander is
//! seeked in place; a cut cycle loops in the slot and has no clock to seek.

use bevy::prelude::*;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, Row, Section};
use sf_scenekit_bevy::{ActiveKit, KitAppExt, KitLineText, KitPanel, ScenekitPlugin, set_open};
use sf_tunables_bevy::TunablesPlugin;

use super::browse::{BrowseList, SPEED_LADDER};
use super::live::{Browse, OrbitCam, Overlay};
use super::{Phase, Preview};

/// The jump buttons, seconds of clip time.
// tunables: const (dev-tool UI, the step of a video scrubber's skip buttons)
pub(super) const SEEK_STEP_S: f32 = 10.0;

/// The speed buttons, factors of real time; each is a place in [`SPEED_LADDER`].
// tunables: const (dev-tool UI ladder, a subset of the browse speeds)
const SPEEDS: [f32; 3] = [0.25, 0.5, 1.0];

/// A seek never lands closer to the end than this: the loop replays just before it.
// tunables: const (dev-tool UI, keeps a seek inside the take)
const SEEK_END_MARGIN_S: f32 = 0.1;

/// `mm:ss`, from seconds (rounded down).
pub(super) fn clock(seconds: f32) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = seconds.max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// A take's button label: its file name without the folder and `.bvh`.
pub(super) fn take_label(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".bvh").or_else(|| name.strip_suffix(".BVH")).unwrap_or(name).to_owned()
}

/// Where a seek to clip time `t` lands in a take of `duration` seconds.
pub(super) fn clamp_seek(t: f32, duration: f32) -> f32 {
    t.clamp(0.0, (duration - SEEK_END_MARGIN_S).max(0.0))
}

/// A seek of `delta` seconds from `position`.
pub(super) fn seek_by(position: f32, delta: f32, duration: f32) -> f32 {
    clamp_seek(position + delta, duration)
}

/// A seek to `percent` of the take.
pub(super) fn seek_percent(percent: f64, duration: f32) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    clamp_seek(percent.clamp(0.0, 100.0) as f32 / 100.0 * duration, duration)
}

/// The time part of the line: `02:13 / 04:05`, `loop 00:04` for a cut loop, `--:--` before a take is cooked; then the
/// transport's tag (`paused`, `x0.5`).
pub(super) fn time_text(position: Option<f32>, duration: Option<f32>, tag: &str) -> String {
    let time = match (position, duration) {
        (Some(p), Some(d)) => format!("{} / {}", clock(p), clock(d)),
        (None, Some(d)) => format!("loop {}", clock(d)),
        _ => "--:--".to_owned(),
    };
    if tag.is_empty() { time } else { format!("{time}  {tag}") }
}

/// The overlay without `--rate`: the take and its time, one line.
pub(super) fn plain_line(b: &Browse) -> String {
    format!("{}  {}", take_label(&b.list.current().rel), now_text(b))
}

fn now_text(b: &Browse) -> String {
    let (position, duration) = b.playing.as_ref().map_or((None, None), |(late, played)| (*played, Some(late.clip.duration)));
    time_text(position, duration, &b.transport.label())
}

/// The ladder place of speed button `choice`.
fn ladder_of(choice: usize) -> Option<usize> {
    let speed = *SPEEDS.get(choice)?;
    SPEED_LADDER.iter().position(|s| (s - speed).abs() < 1e-6)
}

/// The speed button the ladder place `ladder` is, if it is one (the 0.1 key step is none).
fn choice_of(ladder: usize) -> Option<usize> {
    SPEEDS.iter().position(|s| SPEED_LADDER.get(ladder).is_some_and(|l| (l - s).abs() < 1e-6))
}

fn action_row(kind: fn(String, String, String) -> Row, i: usize, name: &str, label: &str, action: &str) -> Row {
    kind(format!("{name}.{i}"), label.to_owned(), action.to_owned())
}

fn button(id: String, label: String, action: String) -> Row {
    Row::Button { id, label, action, key: None }
}

/// The player block and the takes of activity `i`; row ids carry the tab's number (ids are unique across the kit), actions are shared.
fn rows(i: usize) -> Vec<Row> {
    let id = |name: &str| format!("{name}.{i}");
    vec![
        Row::Readout { id: id("now"), label: "Now".into(), tunable: None, action: Some("cp.now".into()) },
        action_row(button, i, "pause", "Play / pause", "cp.pause"),
        action_row(button, i, "restart", "Restart", "cp.restart"),
        action_row(button, i, "back", &format!("-{SEEK_STEP_S:.0} s"), "cp.back"),
        action_row(button, i, "fwd", &format!("+{SEEK_STEP_S:.0} s"), "cp.fwd"),
        Row::Slider { id: id("seek"), label: "Time".into(), tunable: None, action: Some("cp.seek".into()), min: 0.0, max: 100.0, step: 1.0, unit: "%".into(), key: None },
        Row::Choice {
            id: id("speed"),
            label: "Speed".into(),
            tunable: None,
            action: Some("cp.speed".into()),
            options: SPEEDS.iter().map(|s| format!("{s}x")).collect(),
            options_from: None,
            key: None,
        },
        Row::Toggle { id: id("follow"), label: "Camera follows actor".into(), tunable: None, action: Some("cp.follow".into()), key: None },
        Row::Choice { id: id("takes"), label: "Takes".into(), tunable: None, action: Some(format!("cp.take.{i}")), options: Vec::new(), options_from: Some(format!("cp.takes.{i}")), key: None },
    ]
}

/// The panel's kit: one tab per activity of `list`.
pub(super) fn kit(list: &BrowseList) -> Kit {
    let sections = list.activities.iter().enumerate().map(|(i, a)| Section { name: a.name.clone(), rows: rows(i) }).collect();
    Kit { title: "Clip browser".into(), pause_world: false, sections, checks: Vec::new() }
}

/// Runs `f` on the browser's state.
fn act<R>(world: &mut World, f: impl FnOnce(&mut Browse) -> R) -> Option<R> {
    world.get_resource_mut::<Preview>()?.browse.as_mut().map(f)
}

fn read<R>(world: &World, f: impl FnOnce(&Browse) -> R) -> Option<R> {
    world.get_resource::<Preview>()?.browse.as_ref().map(f)
}

impl Browse {
    fn click_pause(&mut self) -> String {
        self.transport.toggle_pause();
        if self.transport.paused() { "Paused" } else { "Playing" }.to_owned()
    }

    /// The take's length and where it plays, when it has a clock (a cut loop has none).
    fn clock_now(&self) -> Option<(f32, f32)> {
        let (late, played) = self.playing.as_ref()?;
        Some((played.or(self.seek).unwrap_or(0.0), late.clip.duration))
    }

    /// Asks for the seek `to(position, duration)`; the message says where it lands.
    fn click_seek(&mut self, to: impl FnOnce(f32, f32) -> f32) -> String {
        let Some((position, duration)) = self.clock_now().filter(|_| self.playing.as_ref().is_some_and(|(_, p)| p.is_some())) else {
            return "no timeline: this take loops in the slot".to_owned();
        };
        let position = self.seek.unwrap_or(position);
        let at = to(position, duration);
        self.seek = Some(at);
        format!("Time {} / {}", clock(at), clock(duration))
    }

    fn click_take(&mut self, activity: usize, clip: usize) -> String {
        if self.list.group.is_some() {
            return "leave group review first (G)".to_owned();
        }
        let Some(c) = self.list.activities.get(activity).and_then(|a| a.clips.get(clip)) else { return "no such take".to_owned() };
        let label = take_label(&c.rel);
        (self.list.activity, self.list.clip) = (activity, clip);
        self.pending = true;
        self.message.clear();
        label
    }
}

/// Registers the panel: the plugin, the kit, one action per row kind, the first-frame open and the follow-up systems.
pub(super) fn add(app: &mut App, kit: Kit, rate: bool) {
    let activities = kit.sections.len();
    if !app.is_plugin_added::<TunablesPlugin>() {
        app.add_plugins(TunablesPlugin);
    }
    app.add_plugins(ScenekitPlugin).insert_resource(ActiveKit { scene: "clip-browser".into(), kit });
    app.kit_action("cp.pause", |w, _| act(w, Browse::click_pause).unwrap_or_default())
        .kit_action("cp.restart", |w, _| {
            act(w, |b| {
                b.transport.resume();
                b.click_seek(|_, d| clamp_seek(0.0, d))
            })
            .unwrap_or_default()
        })
        .kit_action("cp.back", |w, _| act(w, |b| b.click_seek(|p, d| seek_by(p, -SEEK_STEP_S, d))).unwrap_or_default())
        .kit_action("cp.fwd", |w, _| act(w, |b| b.click_seek(|p, d| seek_by(p, SEEK_STEP_S, d))).unwrap_or_default())
        .kit_action("cp.seek", |w, v| {
            let Some(KitValue::Float(percent)) = v else { return String::new() };
            act(w, |b| b.click_seek(|_, d| seek_percent(percent, d))).unwrap_or_default()
        })
        .kit_value("cp.seek", |w| read(w, |b| b.clock_now().filter(|_| b.playing.as_ref().is_some_and(|(_, p)| p.is_some())).map(|(p, d)| KitValue::Float(f64::from((p / d.max(f32::EPSILON)).clamp(0.0, 1.0)) * 100.0))).flatten())
        .kit_value("cp.now", |w| read(w, |b| KitValue::Text(now_text(b))))
        .kit_action("cp.speed", |w, v| {
            let Some(KitValue::Index(choice)) = v else { return String::new() };
            let Some(ladder) = ladder_of(choice) else { return String::new() };
            act(w, |b| {
                b.transport.set_speed_index(ladder);
                format!("Speed {}x", b.transport.speed())
            })
            .unwrap_or_default()
        })
        .kit_value("cp.speed", |w| read(w, |b| choice_of(b.transport.speed_index()).map(KitValue::Index)).flatten())
        .kit_action("cp.follow", |w, v| {
            let on = match v {
                Some(KitValue::Bool(on)) => on,
                _ => !w.resource::<OrbitCam>().follow,
            };
            w.resource_mut::<OrbitCam>().follow = on;
            format!("Camera follows actor: {}", if on { "ON" } else { "OFF" })
        })
        .kit_value("cp.follow", |w| w.get_resource::<OrbitCam>().map(|c| KitValue::Bool(c.follow)));
    for i in 0..activities {
        app.kit_action(&format!("cp.take.{i}"), move |w, v| {
            let Some(KitValue::Index(clip)) = v else { return String::new() };
            act(w, |b| b.click_take(i, clip)).unwrap_or_default()
        })
        .kit_value(&format!("cp.take.{i}"), move |w| read(w, |b| (b.list.activity == i).then_some(KitValue::Index(b.list.clip))).flatten())
        .kit_options(&format!("cp.takes.{i}"), move |w| read(w, |b| b.list.activities.get(i).map(|a| a.clips.iter().map(|c| take_label(&c.rel)).collect()).unwrap_or_default()).unwrap_or_default());
    }
    app.add_systems(Update, (open_once, tab_follows_activity, move_line));
    if !rate {
        app.add_systems(Update, plain_overlay.after(super::live::browse_step));
    }
}

/// Opens the panel on the first frame (the owner clicks; the chord and Esc still close and reopen it).
fn open_once(world: &mut World, mut done: Local<bool>) {
    if !*done {
        *done = true;
        set_open(world, true);
    }
}

/// The panel shows the activity the cursor moved to (an arrow key); a tab the owner clicked stays until the cursor leaves its activity.
#[allow(clippy::needless_pass_by_value)]
fn tab_follows_activity(preview: Res<Preview>, mut panel: ResMut<KitPanel>, mut last: Local<Option<usize>>) {
    let Some(b) = preview.browse.as_ref() else { return };
    if *last != Some(b.list.activity) {
        *last = Some(b.list.activity);
        if panel.tab != b.list.activity {
            panel.tab = b.list.activity;
            panel.generation += 1;
        }
    }
}

/// The kit's scene line (title, open chord, the last confirmation) sits bottom-left: the browser's overlay owns the top-left.
fn move_line(mut lines: Query<&mut Node, Added<KitLineText>>) {
    for mut node in &mut lines {
        node.top = Val::Auto;
        node.bottom = Val::Px(6.0);
    }
}

/// The one-line overlay follows the clock every frame.
#[allow(clippy::needless_pass_by_value)]
fn plain_overlay(preview: Res<Preview>, mut overlay: Query<&mut Text, With<Overlay>>) {
    let Some(b) = preview.browse.as_ref().filter(|_| preview.phase == Phase::Browse) else { return };
    let line = plain_line(b);
    for mut t in &mut overlay {
        if t.0 != line {
            t.0.clone_from(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn list() -> BrowseList {
        let root = Path::new("takes");
        BrowseList::from_paths(root, ["walk/walk1_subject1.bvh", "walk/walk2_subject1.bvh", "run/run1_subject2.bvh", "top.bvh"].map(|p| root.join(p)).into_iter().collect::<Vec<PathBuf>>()).expect("a list")
    }

    #[test]
    fn panel_has_a_tab_per_activity_with_its_takes_and_every_binding_resolves() {
        let list = list();
        let kit = kit(&list);
        let names: Vec<&str> = kit.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["(top)", "run", "walk"]);
        let actions = |a: &str| a.starts_with("cp.");
        let options = |o: &str| o.strip_prefix("cp.takes.").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n < list.activities.len());
        kit.check_bindings(|_| false, actions).expect("every row binds a cp action");
        kit.check_options(options).expect("every takes row has a provider");
        let walk: Vec<String> = list.activities[2].clips.iter().map(|c| take_label(&c.rel)).collect();
        assert_eq!(walk, ["walk1_subject1", "walk2_subject1"]);
        // The player block is on every tab, the rows' ids are unique.
        assert!(kit.sections.iter().all(|s| s.rows.len() == 9));
    }

    #[test]
    fn labels_and_clock() {
        assert_eq!(take_label("walk/walk1_subject1.bvh"), "walk1_subject1");
        assert_eq!(take_label("top.bvh"), "top");
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(133.9), "02:13");
        assert_eq!(clock(-4.0), "00:00");
        assert_eq!(time_text(Some(133.0), Some(245.0), ""), "02:13 / 04:05");
        assert_eq!(time_text(Some(1.0), Some(5.0), "paused"), "00:01 / 00:05  paused");
        assert_eq!(time_text(None, Some(4.0), ""), "loop 00:04");
        assert_eq!(time_text(None, None, ""), "--:--");
    }

    #[test]
    fn seek_clamps_into_the_take() {
        assert!(near(seek_by(5.0, -10.0, 60.0), 0.0));
        assert!(near(seek_by(55.0, 10.0, 60.0), 60.0 - SEEK_END_MARGIN_S));
        assert!(near(seek_by(20.0, 10.0, 60.0), 30.0));
        assert!(near(seek_percent(50.0, 60.0), 30.0));
        assert!(near(seek_percent(250.0, 60.0), 60.0 - SEEK_END_MARGIN_S));
        assert!(near(seek_percent(-3.0, 60.0), 0.0));
        assert!(near(clamp_seek(1.0, 0.0), 0.0), "an empty take seeks to its start");
    }

    #[test]
    fn speed_buttons_map_onto_the_ladder() {
        assert_eq!(SPEEDS.map(|s| format!("{s}x")), ["0.25x", "0.5x", "1x"]);
        for (choice, speed) in SPEEDS.iter().enumerate() {
            let ladder = ladder_of(choice).expect("on the ladder");
            assert!(near(SPEED_LADDER[ladder], *speed));
            assert_eq!(choice_of(ladder), Some(choice));
        }
        assert_eq!(choice_of(0), None, "the 0.1 key step is no button");
        assert_eq!(ladder_of(9), None);
    }

    #[test]
    fn a_take_click_moves_the_cursor_and_asks_for_the_cook() {
        let mut b = Browse::new(list(), "x".into(), false);
        b.pending = false;
        assert_eq!(b.click_take(2, 1), "walk2_subject1");
        assert_eq!((b.list.activity, b.list.clip, b.pending), (2, 1, true));
        assert_eq!(b.click_take(2, 9), "no such take");
        assert_eq!((b.list.activity, b.list.clip), (2, 1), "a bad click moves nothing");
        // No take is cooked yet: no timeline, so a seek is refused and nothing is queued.
        assert_eq!(b.click_seek(|p, d| seek_by(p, 10.0, d)), "no timeline: this take loops in the slot");
        assert_eq!(b.seek, None);
        assert_eq!(b.click_pause(), "Paused");
        assert_eq!(b.click_pause(), "Playing");
    }
}
