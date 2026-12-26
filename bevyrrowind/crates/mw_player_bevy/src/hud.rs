//! The game's HUD (ROADMAP 2.2): the framework HUD (`sf_ui_screens` [`HudScreen`], ui.md "Stock
//! screens") on the "hud" screen record, driven from the player.
//!
//! - **Root**: one `UiScreenRoot("hud")` + [`HudScreen`], spawned at startup. The record and the
//!   stack entry that keeps it open are `mw_exterior_bevy::pause_menu`'s (the HUD screen is the
//!   input target of play). The root is shown only in player mode with a body, and hidden while
//!   a Menu or Modal screen (pause, options, dialogue, journal, inventory, keybinds, save/load) or
//!   the console is open (ui.md layers: Hud < Menu < Modal).
//! - **Bars**: health, magicka, fatigue: `current/max` of the local player's sheet (roles `Health`,
//!   `Mana`, `Stamina` on the [`PlayerCharacter`]'s `Stats`, stats.md S5), in Morrowind's order and place
//!   (bottom left, stacked; `OpenMW` `files/data/mygui/openmw_hud.layout` keeps the vanilla
//!   layout). Colours are the Morrowind.ini `[FontColor]` `color_health/magic/fatigue` tokens,
//!   in the theme sheet. Labels are localized (`hud-bar-<id>`), hidden by the Morrowind theme as
//!   vanilla draws none.
//! - **Breath**: a fourth bar, `breath`, while the player's body holds less than a full breath
//!   ([`Breath`], written by `sf_swim_bevy::breath`; swimming.md SW-9; GTA, Cyberpunk and
//!   Skyrim show it only then). Fill = the share left, in whole percent (the HUD resyncs per step).
//! - **Compass**: the camera's heading (`heading_label`) in the `hud.compass` slot, bottom right
//!   where vanilla draws its minimap. Scaffold until the local map lands.
//! - **Crosshair**: first person only (owner 2026-11-12, as souls-likes: no reticle in free
//!   third-person movement, where the shoulder framing made the centre dot read as the body walking
//!   diagonally). The focus ray still goes through the screen centre in both views (`OpenMW`
//!   `World::getFocusObject`, see [`crate::Focus`]): in third person the use prompt names what Use
//!   acts on. Aiming or drawing a bow it shows in third person too, inside the reticle's ring
//!   ([`HudReticle`], from [`crate::aiming::PlayerAim`]: the ring closes in with the draw,
//!   and with a reload, then without the dot). Hidden while the lock-on marker is on
//!   screen (`sf_combat_bevy::LockMarkerShown`): the marker is the same dot moved onto the target
//!   (`crate::combat`); not while Guard aims past the lock.
//! - **Use prompt**: from [`crate::Focus`] (the game's `OpenMW` focus ray; the action layer's own
//!   focus, `sf_action::Prompt`, isn't fed by the game yet). The glyph is the Use binding's,
//!   following rebinds and the device; a target with no verb (a creature, a fixed light) shows
//!   its name only, no glyph, as Morrowind's tooltip.

use std::borrow::Cow;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_camera::visibility::Visibility;
use bevy_transform::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_swim_bevy::breath::Breath;
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_camera::{AimStage, ViewChoice};
use sf_camera_bevy::PlayerCamera;
use sf_console_bevy::ConsoleOpen;
use sf_records::RecordDb;
use sf_stats_bevy::sf_stats::{Role, StatTable};
use sf_stats_bevy::{StatTableRes, Stats};
use sf_ui::Layer;
use sf_world_bevy::FadeTransition;
use sf_ui_screens::TypeKeys;
use sf_ui_screens::talk_layout::TalkLayouts;
use sf_ui_bevy::{HudLayout, ScreenOverPlay, ScreenStackRes, Toasts, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{HudBar, HudReticle, HudScreen, HudView, ScreenSystems, SecondaryPrompt, UsePrompt};

use sf_combat_bevy::LockMarkerShown;

use crate::aiming::PlayerAim;
use crate::{Focus, FocusTarget, PlayerMode};

/// The HUD's screen id (its `ui.screen` record is `mw_exterior_bevy::pause_menu`'s).
pub const HUD_SCREEN: &str = "hud";
/// The HUD's edit mode (`base/records/screens.ron`): the one menu the HUD stays in view under.
pub const HUD_EDIT_SCREEN: &str = "hud_edit";
/// The player's NPC record (Morrowind.esm).
pub(crate) const PLAYER_RECORD: &str = "player";
/// Bar ids (`.sf-hud-bar.<id>` in the theme sheet, `hud-bar-<id>` in the Fluent file) and the
/// stat role each shows, in Morrowind's order, top to bottom.
pub const BARS: [(&str, Role); 3] = [("health", Role::Health), ("magicka", Role::Mana), ("fatigue", Role::Stamina)];
/// The bar ids of [`BARS`].
pub const BAR_IDS: [&str; 3] = [BARS[0].0, BARS[1].0, BARS[2].0];
/// The breath bar's id (`.sf-hud-bar.breath`, `hud-bar-breath`), shown after [`BARS`].
pub const BREATH_BAR: &str = "breath";

/// The breath bar's (current, max) in whole percent, while the body holds less than a full
/// breath; `None` (no bar) when dry or full.
#[must_use]
pub fn breath_value(breath: Option<&Breath>) -> Option<(f32, f32)> {
    breath.filter(|b| b.is_short()).map(|b| ((b.share() * 100.0).round(), 100.0))
}

/// The bars' (id, current, max) from the local player's sheet (stats.md "Consumers": roles
/// `Health`, `Mana`, `Stamina`); the current in whole numbers, as Morrowind shows it (and the HUD
/// resyncs only when one changes). A role the table lacks has no bar.
pub fn bar_values<'a>(table: &'a StatTable, stats: &'a Stats) -> impl Iterator<Item = (&'static str, f32, f32)> + Clone + 'a {
    let sheet = stats.view(table);
    BARS.iter().filter_map(move |&(id, role)| {
        let idx = table.role(role)?;
        let max = sheet.max(idx).max(0.0);
        Some((id, sheet.current(idx).round().clamp(0.0, max), max))
    })
}

/// The HUD root, its view-model and the systems that drive them. Called from [`crate::add`];
/// the screens themselves come from `SfScreensPlugin` (`dialogue::add`).
pub fn add(app: &mut App) {
    app.add_plugins(sf_ui_screens::StealthEyePlugin);
    app.init_resource::<HudView>()
        .init_resource::<HudReticle>()
        .add_systems(Startup, spawn_root)
        .add_systems(Update, (drive_hud.after(crate::FocusUpdate), show_hud).before(ScreenSystems::Sync));
}

/// The tunables of the HUD's layout, for the game catalog.
pub use sf_ui::HUD_TUNABLES;
/// The tunables of the sneak eye, for the game catalog; [`crate::sneak_use`] says what it shows.
pub use sf_ui_screens::stealth_eye::TUNABLES as STEALTH_EYE_TUNABLES;

/// The HUD's parts and arrangements (`ui.hud_part`, `ui.hud_layout`; ui.md "HUD layout"): from the loaded records, and
/// again after a saved record file.
pub(crate) fn add_layout(app: &mut App, db: Option<&RecordDb>) {
    let mut layout = app.world_mut().get_resource_or_init::<HudLayout>();
    if let Some(db) = db {
        layout.set_records(db);
    }
    let mut talk = app.world_mut().get_resource_or_init::<TalkLayouts>();
    if let Some(db) = db {
        talk.set_records(db);
    }
    let mut keys = app.world_mut().get_resource_or_init::<TypeKeys>();
    if let Some(db) = db {
        keys.set_records(db);
    }
    app.add_systems(Update, (live_layout.run_if(resource_exists_and_changed::<LiveRecords>), tell_unread.after(show_hud)));
}

fn live_layout(live: Res<LiveRecords>, mut layout: ResMut<HudLayout>, mut talk: ResMut<TalkLayouts>, mut keys: ResMut<TypeKeys>) {
    layout.set_records(&live.0);
    talk.set_records(&live.0);
    keys.set_records(&live.0);
}

/// The player's own arrangement did not read: said once, when the HUD they miss it on is in view.
fn tell_unread(mut layout: ResMut<HudLayout>, localizer: Option<Res<UiLocalizer>>, toasts: Option<ResMut<Toasts>>, roots: Query<&Visibility, With<HudScreen>>) {
    if !layout.is_unread() || !roots.iter().any(|v| *v != Visibility::Hidden) {
        return;
    }
    let Some(mut toasts) = toasts else { return };
    layout.take_unread();
    let words = "Your HUD layout could not be read. The standard one shows, and your file is kept.";
    toasts.push(localized(localizer.as_deref(), "hud-layout-not-read", words));
}

fn spawn_root(mut commands: Commands) {
    commands.spawn((UiScreenRoot(HUD_SCREEN.into()), HudScreen, Visibility::Hidden));
}

/// Degrees clockwise from north of a forward direction (engine: north is -Z, east +X).
pub fn heading_degrees(forward: Vec3) -> Option<f32> {
    let flat = Vec3::new(forward.x, 0.0, forward.z);
    (flat.length_squared() > 1e-6).then(|| forward.x.atan2(-forward.z).to_degrees().rem_euclid(360.0))
}

/// A localized string, or `fallback` when the Fluent file lacks `key`.
pub(crate) fn localized(localizer: Option<&UiLocalizer>, key: &str, fallback: &str) -> String {
    match localizer {
        Some(l) if l.0.has(key) => l.0.format(key, None).into_owned(),
        _ => fallback.to_owned(),
    }
}

/// A verb's localized prompt word (`hud-use-<verb>`, spaces as dashes, else the verb as written).
fn verb_word(localizer: Option<&UiLocalizer>, verb: &str) -> String {
    localized(localizer, &format!("hud-use-{}", verb.to_lowercase().replace(' ', "-")), verb)
}

/// [`verb_word`] on something whose taking would be a theft: `hud-use-<verb>-owned` where the words have one (Take is
/// "Steal"), else the plain word.
fn owned_word(localizer: Option<&UiLocalizer>, verb: &str, owned: bool) -> String {
    let plain = verb_word(localizer, verb);
    if owned { localized(localizer, &format!("hud-use-{}-owned", verb.to_lowercase().replace(' ', "-")), &plain) } else { plain }
}

/// The prompt while the player carries something (IN-CARRY-KEYS; interaction-carry.md "Keys"):
/// `<attack> Throw  <interact> Put down` (the guard puts down too, unprompted).
fn carry_prompt(localizer: Option<&UiLocalizer>) -> UsePrompt {
    use mw_controls_bevy::Control;
    UsePrompt {
        verb: verb_word(localizer, "Throw"),
        ready: true,
        action: Some(Control::Attack.id()),
        secondary: Some(SecondaryPrompt { verb: verb_word(localizer, "Put down"), action: Control::Use.id(), commit: false }),
        ..UsePrompt::default()
    }
}

/// Commit-ring steps on screen: the HUD resyncs only when the shown fill changes.
// tunables: const (display format: the ring shows 5 % steps, not a feel or cost knob)
const RING_STEPS: f32 = 20.0;

/// The focused target → the HUD's prompt: `E <verb> <name>` (the name alone without a primary
/// verb), `Q <secondary>` with the ring while it commits, the hold list's rows, state tags.
fn use_prompt(t: &FocusTarget, localizer: Option<&UiLocalizer>) -> UsePrompt {
    use mw_controls_bevy::Control;
    let e = &t.extras;
    let word = |verb: &str| owned_word(localizer, verb, e.state.contains(&"owned"));
    let mut prompt = match t.verb.as_deref() {
        Some(verb) => UsePrompt {
            verb: word(verb),
            target: (!t.name.is_empty()).then(|| t.name.clone()),
            ready: true,
            action: Some(Control::Use.id()),
            ..UsePrompt::default()
        },
        None => UsePrompt { verb: t.name.clone(), ready: true, ..UsePrompt::default() },
    };
    prompt.secondary = e.secondary.as_deref().map(|verb| SecondaryPrompt { verb: word(verb), action: Control::UseSecondary.id(), commit: e.commit });
    prompt.commit_progress = e.commit_progress.map(|p| (p.clamp(0.0, 1.0) * RING_STEPS).round() / RING_STEPS);
    prompt.rows = e.rows.iter().map(|r| word(r)).collect();
    prompt.highlight = e.highlight;
    prompt.state = e.state.iter().map(|s| (*s).to_owned()).collect();
    prompt
}

/// What the HUD's words were last built from: they are built again only when it differs.
#[derive(Default)]
struct Worded {
    /// Whether there were localized words (`None`: nothing built yet).
    words: Option<bool>,
    carrying: bool,
    target: Option<Named>,
}

/// The parts of a [`FocusTarget`] its prompt shows.
struct Named {
    name: String,
    verb: Option<Cow<'static, str>>,
    extras: crate::PromptExtras,
}

impl Named {
    fn is(&self, t: &FocusTarget) -> bool {
        self.name == t.name && self.verb == t.verb && self.extras == t.extras
    }
}

/// Whether the bars shown are these, in this order, with these numbers.
#[allow(clippy::float_cmp)] // values copied, not computed
fn same_bars(shown: &[HudBar], mut values: impl Iterator<Item = (&'static str, f32, f32)>) -> bool {
    shown.iter().all(|b| values.next().is_some_and(|(id, current, max)| b.id == id && b.current == current && b.max == max)) && values.next().is_none()
}

/// How often [`drive_hud`] built the bars or the prompt.
#[cfg(test)]
#[derive(Resource, Default)]
struct HudBuilds(usize);

/// Player state → [`HudView`] (written only on a change, so the HUD resyncs only then). The bars
/// read the local player's sheet ([`bar_values`]); without one there are none. The numbers are compared with what the view
/// holds and the target with the last one, so words are looked up only for something new ([`Worded`]). The prompt names
/// actions, not keys: the HUD screen resolves the glyph (binding, device, pad family) itself.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn drive_hud(
    (mode, breaths): (Res<PlayerMode>, Query<&Breath>),
    focus: Res<Focus>,
    (table, players): (Option<Res<StatTableRes>>, Query<(&PlayerCharacter, &Stats)>),
    localizer: Option<Res<UiLocalizer>>,
    lock_shown: Option<Res<LockMarkerShown>>,
    cams: Query<(&GlobalTransform, &PlayerCamera)>,
    aim: Option<Res<PlayerAim>>,
    (mut view, mut reticle): (ResMut<HudView>, ResMut<HudReticle>),
    mut last: Local<Worded>,
    #[cfg(test)] mut builds: Option<ResMut<HudBuilds>>,
) {
    let new_words = last.words != Some(localizer.is_some()) || localizer.as_ref().is_some_and(DetectChanges::is_changed);
    let localizer = localizer.as_deref();
    last.words = Some(localizer.is_some());

    let sheet = players.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s);
    let breath = breath_value(mode.body.and_then(|b| breaths.get(b).ok())).map(|(current, max)| (BREATH_BAR, current, max));
    let values = table.as_ref().zip(sheet).map(|(t, s)| bar_values(&t.0, s)).into_iter().flatten().chain(breath);
    if new_words || !same_bars(&view.bars, values.clone()) {
        #[cfg(test)]
        if let Some(n) = builds.as_mut() {
            n.0 += 1;
        }
        let bars = values
            .map(|(id, current, max)| HudBar { id: id.to_owned(), label: localized(localizer, &format!("hud-bar-{id}"), id), current, max })
            .collect();
        if view.bars != bars {
            view.bars = bars;
        }
    }

    // While something is carried the target does not show.
    let target = focus.target.as_ref().filter(|_| !focus.carrying);
    let same_target = match (&last.target, target) {
        (Some(l), Some(t)) => l.is(t),
        (None, None) => true,
        _ => false,
    };
    if new_words || focus.carrying != last.carrying || !same_target {
        #[cfg(test)]
        if let Some(n) = builds.as_mut() {
            n.0 += 1;
        }
        let prompt = if focus.carrying { Some(carry_prompt(localizer)) } else { target.map(|t| use_prompt(t, localizer)) };
        if view.prompt != prompt {
            view.prompt = prompt;
        }
        last.carrying = focus.carrying;
        last.target = target.map(|t| Named { name: t.name.clone(), verb: t.verb.clone(), extras: t.extras.clone() });
    }

    // Whole degrees: the label shows no more, and the HUD resyncs only when it changes.
    let heading = cams.iter().next().and_then(|(t, _)| heading_degrees(*t.forward())).map(|d| d.round().rem_euclid(360.0));
    // While the lock marker is on screen it is the cursor: one reticle, not two.
    let locked = lock_shown.is_some_and(|s| s.0);
    // Third person shows no centre dot (souls-likes: no reticle in free movement; the off-centre
    // shoulder framing makes a centre dot read as the body walking diagonally, WALK-1 2026-11-12).
    let first_person = cams.iter().next().is_none_or(|(_, c)| c.view() == ViewChoice::FirstPerson);
    let aim = aim.map(|a| *a).filter(|_| mode.body.is_some()).unwrap_or_default();
    let dot = aim.stage == AimStage::Aim || ((first_person || aim.stage == AimStage::Draw) && !locked);
    reticle.set_if_neq(HudReticle(aim.reticle()));
    let crosshair = mode.body.is_some() && dot;
    if view.heading != heading {
        view.heading = heading;
    }
    if view.crosshair != crosshair {
        view.crosshair = crosshair;
    }
}

/// The HUD shows in player mode with a body, while no menu but its own edit mode, no modal and no console is open. Such a menu
/// also moves the notices and hides the subtitles ([`ScreenOverPlay`]), and so does the black between two places: the loading
/// screen may stand on it, and a HUD drawn by another camera than the player's would.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn show_hud(
    mode: Res<PlayerMode>,
    stack: Option<Res<ScreenStackRes>>,
    console: Option<Res<ConsoleOpen>>,
    fade: Option<Res<FadeTransition>>,
    mut over: Option<ResMut<ScreenOverPlay>>,
    mut roots: Query<(&UiScreenRoot, &mut Visibility), With<HudScreen>>,
) {
    let screen = stack.as_ref().is_some_and(|s| s.0.top(Layer::Menu).is_some_and(|m| m.id.as_str() != HUD_EDIT_SCREEN));
    let black = fade.is_some_and(|f| f.is_black());
    if let Some(over) = &mut over {
        over.set_if_neq(ScreenOverPlay(screen || black));
    }
    let menu = screen || stack.is_some_and(|s| s.0.top(Layer::Modal).is_some());
    let console = console.is_some_and(|c| c.0);
    let shown = mode.on && mode.body.is_some() && !menu && !console && !black;
    let want = if shown { Visibility::Inherited } else { Visibility::Hidden };
    for (root, mut visibility) in &mut roots {
        if root.0.as_str() == HUD_SCREEN {
            visibility.set_if_neq(want);
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // exact values copied, not computed
mod tests {
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
    use bevy::input::InputPlugin;
    use bevy::picking::{InteractionPlugin, PickingPlugin};
    use bevy::prelude::*;
    use bevy::text::TextPlugin;
    use bevy::ui::UiPlugin;
    use bevy_enhanced_input::prelude::EnhancedInputPlugin;
    use sf_ui_bevy::{SfUiPlugin, UiProfile, UiRegistryRes, UiTextPlugin};
    use sf_ui_screens::SfScreensPlugin;
    use sf_ui_screens::hud::HudParts;

    use super::*;
    use crate::FocusTarget;

    /// The HUD record and one menu, as the game's records declare them.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            TextPlugin,
            UiPlugin,
            InputPlugin,
            PickingPlugin,
            InteractionPlugin,
            EnhancedInputPlugin,
            SfUiPlugin,
            UiTextPlugin,
            SfScreensPlugin,
        ))
        .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
        .init_resource::<Focus>();
        mw_controls_bevy::add(&mut app);
        add(&mut app);
        // The local player's character sheet (Morrowind.esm's `player`: 35 / 50 / 200).
        crate::vitals::testing::add_stats(&mut app);
        let stats = crate::vitals::testing::sheet(&app, sf_stats_bevy::sf_stats::StatOwner::Player(HOST_KEY), [35.0, 50.0, 200.0]);
        app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, stats));
        app.add_plugins(sf_combat_bevy::LockMarkerPlugin).add_systems(Update, crate::combat::tag_crosshair);
        let target = UVec2::new(1600, 1000);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo { physical_size: target, scale_factor: 1.0 }),
                    ..default()
                },
                viewport: Some(Viewport { physical_size: target, ..default() }),
                ..default()
            },
        ));
        // The player: a body, and its camera facing east.
        let body = app.world_mut().spawn_empty().id();
        app.world_mut().resource_mut::<PlayerMode>().body = Some(body);
        app.world_mut().spawn((PlayerCamera::new(body), Transform::default().looking_to(Vec3::X, Vec3::Y)));
        let registry = app.world().resource::<UiRegistryRes>().0.clone();
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, HUD_SCREEN).expect("hud opens");
        app.finish();
        frames(&mut app, 3);
        app
    }

    fn frames(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }

    /// The player camera switched to `view` (the rig starts third person).
    fn set_view(app: &mut App, view: ViewChoice) {
        let mut cams = app.world_mut().query::<&mut PlayerCamera>();
        for mut c in cams.iter_mut(app.world_mut()) {
            c.set_view(view);
        }
        frames(app, 1);
    }

    fn hud_root(app: &mut App) -> (Entity, Visibility) {
        let mut q = app.world_mut().query_filtered::<(Entity, &Visibility), (With<HudScreen>, With<HudParts>)>();
        let (e, v) = q.single(app.world()).expect("one built HUD root");
        (e, *v)
    }

    fn text(app: &App, e: Entity) -> String {
        app.world().get::<Text>(e).map(|t| t.0.clone()).unwrap_or_default()
    }

    #[test]
    fn player_mode_shows_bars_heading_crosshair_and_the_use_prompt_and_a_menu_hides_it() {
        let mut app = app();
        let (root, visibility) = hud_root(&mut app);
        assert_eq!(visibility, Visibility::Inherited, "shown in player mode");

        let view = app.world().resource::<HudView>().clone();
        let ids: Vec<&str> = view.bars.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, BAR_IDS);
        let labels: Vec<&str> = view.bars.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Health", "Magicka", "Fatigue"], "localized");
        assert!(view.bars.iter().all(|b| b.max > 0.0 && b.current == b.max), "{:?}", view.bars);
        assert_eq!(view.heading, Some(90.0), "camera faces east");
        assert!(!view.crosshair && view.prompt.is_none(), "third person: no centre dot");
        set_view(&mut app, ViewChoice::FirstPerson);
        assert!(app.world().resource::<HudView>().crosshair, "first person: the centre dot");
        let parts = app.world().get::<HudParts>(root).expect("parts");
        assert!(BAR_IDS.iter().all(|id| parts.bar(id).is_some()), "a bar entity per id");

        // A door in focus: verb, name and the Use binding's glyph (E by default).
        app.world_mut().resource_mut::<Focus>().target = Some(FocusTarget {
            handle: sf_script::Handle(7),
            record: "door".into(),
            name: "Census and Excise Office".into(),
            verb: Some("Open".into()),
            distance: 1.0,
            extras: crate::PromptExtras::default(),
        });
        frames(&mut app, 2);
        let parts = app.world().get::<HudParts>(root).expect("parts");
        let (prompt, glyph) = (parts.prompt(), parts.prompt_glyph());
        let shown = |app: &App, e: Entity| app.world().get::<Node>(e).is_some_and(|n| n.display != Display::None);
        assert!(shown(&app, prompt), "prompt shown");
        assert_eq!(text(&app, glyph), "E");
        let words: Vec<String> = app.world().get::<Children>(prompt).expect("prompt children").iter().map(|c| text(&app, c)).collect();
        assert!(words.contains(&"Open Census and Excise Office".to_owned()), "{words:?}");

        // A creature: its name only, no glyph.
        app.world_mut().resource_mut::<Focus>().target.as_mut().expect("focus").verb = None;
        frames(&mut app, 2);
        assert!(shown(&app, prompt) && !shown(&app, glyph), "name-only prompt has no glyph");

        // A menu opens: the HUD hides; it closes: the HUD is back.
        let registry = app.world().resource::<UiRegistryRes>().0.clone();
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, "pause").expect("menu opens");
        frames(&mut app, 2);
        assert_eq!(hud_root(&mut app).1, Visibility::Hidden, "hidden under a menu");
        app.world_mut().resource_mut::<ScreenStackRes>().0.close("pause");
        frames(&mut app, 2);
        assert_eq!(hud_root(&mut app).1, Visibility::Inherited);

        // Its own edit mode is over the HUD it arranges.
        app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, HUD_EDIT_SCREEN).expect("edit mode opens");
        frames(&mut app, 2);
        assert_eq!(hud_root(&mut app).1, Visibility::Inherited, "in view under its edit mode");
        app.world_mut().resource_mut::<ScreenStackRes>().0.close(HUD_EDIT_SCREEN);
        frames(&mut app, 2);

        // The black between two places: neither the HUD nor anybody's words lie on it.
        let to = sf_world::Location::new(sf_world::WorldspaceId::new("harbour"), sf_coords::WorldPos::default());
        let traveler = app.world_mut().spawn_empty().id();
        app.insert_resource(FadeTransition::held(traveler, to, 0.0));
        frames(&mut app, 1);
        assert_eq!(hud_root(&mut app).1, Visibility::Hidden, "hidden while a journey is black");
        assert!(app.world().resource::<ScreenOverPlay>().0, "no subtitle on the black");
        app.insert_resource(FadeTransition::default());
        frames(&mut app, 1);
        assert_eq!(hud_root(&mut app).1, Visibility::Inherited);
        assert!(!app.world().resource::<ScreenOverPlay>().0);

        // The console hides it too; the free camera (no player mode) as well.
        app.world_mut().insert_resource(ConsoleOpen(true));
        frames(&mut app, 1);
        assert_eq!(hud_root(&mut app).1, Visibility::Hidden, "hidden under the console");
        app.world_mut().insert_resource(ConsoleOpen(false));
        app.world_mut().resource_mut::<PlayerMode>().on = false;
        frames(&mut app, 1);
        assert_eq!(hud_root(&mut app).1, Visibility::Hidden, "hidden on the free camera");
    }

    /// Third person: no ring and no dot, both while a bow is drawn or aimed; a lock keeps the dot on its target until Guard aims
    /// past it. No player body, no ring.
    #[test]
    fn the_reticle_is_there_while_a_shot_is_drawn_or_aimed() {
        let mut app = app();
        let shown = |app: &mut App, aim: PlayerAim, marker: bool| {
            app.insert_resource(aim).insert_resource(LockMarkerShown(marker));
            app.world_mut().run_system_cached(drive_hud).unwrap();
            (app.world().resource::<HudReticle>().0, app.world().resource::<HudView>().crosshair)
        };
        let aim = |stage, locked| PlayerAim { stage, drawn: 0.5, reloading: false, locked };
        assert_eq!(shown(&mut app, PlayerAim::default(), false), (None, false));
        assert_eq!(shown(&mut app, aim(AimStage::Draw, false), false), (Some(0.5), true));
        assert_eq!(shown(&mut app, aim(AimStage::Draw, true), true), (Some(0.5), false));
        assert_eq!(shown(&mut app, aim(AimStage::Aim, false), true), (Some(0.5), true));
        assert_eq!(shown(&mut app, PlayerAim { reloading: true, ..aim(AimStage::Off, false) }, false), (Some(0.5), false), "a reload is a gauge, no aim");
        app.world_mut().resource_mut::<PlayerMode>().body = None;
        assert_eq!(shown(&mut app, aim(AimStage::Aim, false), false), (None, false));
    }

    /// `IN47d`: a lit carryable candle prompts `E Take Candle  Q Snuff`; an owned one holds Take on
    /// Q with the ring filling; the open hold list shows its rows in order, highlight none.
    #[test]
    fn a_lit_candle_prompts_two_verbs_the_commit_ring_and_the_hold_list() {
        let mut app = app();
        let (root, _) = hud_root(&mut app);
        let candle = |extras: crate::PromptExtras, verb| FocusTarget {
            handle: sf_script::Handle(9),
            record: "light_com_candle_06".into(),
            name: "Candle".into(),
            verb,
            distance: 1.0,
            extras,
        };
        let shown = |app: &App, e: Entity| app.world().get::<Node>(e).is_some_and(|n| n.display != Display::None);
        let lit_candle = crate::PromptExtras { secondary: Some("Snuff".into()), state: vec!["lit"], ..Default::default() };
        app.world_mut().resource_mut::<Focus>().target = Some(candle(lit_candle.clone(), Some("Take".into())));
        frames(&mut app, 2);
        let prompt = app.world().resource::<HudView>().prompt.clone().expect("prompt");
        assert_eq!((prompt.verb.as_str(), prompt.target.as_deref()), ("Take", Some("Candle")));
        let second = prompt.secondary.as_ref().expect("a second verb");
        assert_eq!((second.verb.as_str(), &second.action, second.commit), ("Snuff", &mw_controls_bevy::Control::UseSecondary.id(), false));
        assert_eq!(prompt.state, ["lit"]);
        let parts = app.world().get::<HudParts>(root).expect("parts");
        let p = (parts.prompt(), parts.prompt_glyph(), parts.prompt_text(), parts.secondary_glyph(), parts.secondary_text(), parts.ring(), parts.list());
        let (row, glyph, words, glyph2, words2, ring, list) = p;
        assert_eq!((text(&app, glyph), text(&app, words)), ("E".to_owned(), "Take Candle".to_owned()));
        assert_eq!((text(&app, glyph2), text(&app, words2)), ("Q".to_owned(), "Snuff".to_owned()), "glyphs from the two actions");
        assert!(shown(&app, row) && shown(&app, glyph2) && !shown(&app, ring) && !shown(&app, list), "no ring, no list");

        // Owned: no primary (the name alone), Take (its word is Steal) held on Q, the ring half full.
        let owned = crate::PromptExtras { secondary: Some("Take".into()), commit: true, commit_progress: Some(0.5), state: vec!["owned"], ..Default::default() };
        app.world_mut().resource_mut::<Focus>().target = Some(candle(owned, None));
        frames(&mut app, 2);
        assert_eq!((text(&app, words), text(&app, words2)), ("Candle".to_owned(), "Steal".to_owned()));
        assert!(!shown(&app, glyph) && shown(&app, ring), "no E, the ring");
        let fill = app.world().get::<Children>(ring).expect("ring fill")[0];
        assert_eq!(app.world().get::<Node>(fill).map(|n| n.width), Some(Val::Percent(50.0)));

        // The hold list open: its rows in order, highlight none.
        let listed = crate::PromptExtras { rows: vec!["Take".into(), "Snuff".into()], ..lit_candle };
        app.world_mut().resource_mut::<Focus>().target = Some(candle(listed, Some("Take".into())));
        frames(&mut app, 2);
        assert!(shown(&app, list));
        let rows: Vec<String> = app.world().get::<Children>(list).expect("rows").iter().map(|c| text(&app, c)).collect();
        assert_eq!(rows, ["Take", "Snuff"]);
        assert_eq!(app.world().resource::<HudView>().prompt.as_ref().map(|p| p.highlight), Some(None), "highlight none");
    }

    /// Where taking is a theft the words say so, on whichever key the take sits; a verb without such a word keeps its own.
    #[test]
    fn an_owned_take_reads_steal() {
        let words = mw_controls_bevy::strings();
        let target = |verb: &'static str, secondary: &'static str, owned: bool| FocusTarget {
            handle: sf_script::Handle(9),
            record: "test_cup".into(),
            name: "Cup".into(),
            verb: Some(verb.into()),
            distance: 1.0,
            extras: crate::PromptExtras {
                secondary: Some(secondary.into()),
                rows: vec![verb.into(), secondary.into()],
                state: if owned { vec!["owned"] } else { Vec::new() },
                ..Default::default()
            },
        };
        let said = |t: &FocusTarget| {
            let p = use_prompt(t, Some(&words));
            assert_eq!(p.rows, [p.verb.clone(), p.secondary.clone().unwrap().verb]);
            p.rows
        };
        assert_eq!(said(&target("carry", "Take", true)), ["Carry", "Steal"]);
        assert_eq!(said(&target("Take", "carry", false)), ["Take", "Carry"]);
        assert_eq!(said(&target("Open", "Sit", true)), ["Open (not yours)", "Sit"]);
        assert_eq!(said(&target("Open", "Sit", false)), ["Open", "Sit"]);
    }

    /// One reticle: while the lock marker is on the target the centre crosshair hides, and the
    /// marker wears the crosshair's (themed) look; released, the crosshair is back.
    #[test]
    fn the_lock_marker_replaces_the_crosshair_and_wears_its_look() {
        use bevy::camera::{CameraProjection, PerspectiveProjection};
        use sf_camera_bevy::{LockOn, Lockable};
        use sf_combat_bevy::{LockMarker, LockMarkerShown, LockMarkerStyle};

        let mut app = app();
        set_view(&mut app, ViewChoice::FirstPerson);
        let (root, _) = hud_root(&mut app);
        let crosshair = app.world().get::<HudParts>(root).expect("parts").crosshair();
        let shown = |app: &App, e: Entity| app.world().get::<Node>(e).is_some_and(|n| n.display != Display::None);
        let marker = |app: &mut App| {
            let mut q = app.world_mut().query_filtered::<&Visibility, With<LockMarker>>();
            *q.single(app.world()).expect("one marker")
        };
        assert!(shown(&app, crosshair), "no lock: the crosshair");
        assert_eq!(marker(&mut app), Visibility::Hidden);

        // The marker copied the crosshair's look (4 px square, no rim; colour as themed).
        let style = *app.world().resource::<LockMarkerStyle>();
        let fill = app.world().get::<BackgroundColor>(crosshair).expect("crosshair fill").0;
        let node = app.world().get::<Node>(crosshair).expect("crosshair node").clone();
        assert_eq!((Val::Px(style.size), style.fill, style.radius, style.rim), (node.width, fill, node.border_radius, 0.0));
        let mut q = app.world_mut().query_filtered::<(&Node, &BackgroundColor), With<LockMarker>>();
        let (marker_node, marker_fill) = q.single(app.world()).expect("one marker");
        assert_eq!((marker_node.width, marker_fill.0), (node.width, fill), "marker styled");

        // The player camera renders, and the body locks a target 5 m ahead (east, eye level).
        let size = UVec2::new(1600, 1000);
        let clip = PerspectiveProjection { aspect_ratio: 1.6, ..default() }.get_clip_from_view();
        let camera = Camera {
            order: -1,
            computed: ComputedCameraValues {
                clip_from_view: clip,
                target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }),
                ..default()
            },
            ..default()
        };
        let mut cams = app.world_mut().query_filtered::<Entity, With<PlayerCamera>>();
        let cam = cams.single(app.world()).expect("player camera");
        app.world_mut().entity_mut(cam).insert(camera);
        let target = app.world_mut().spawn((Transform::from_xyz(5.0, -1.0, 0.0), Lockable { aim_height: 1.0 })).id();
        let body = app.world().resource::<PlayerMode>().body.expect("body");
        app.world_mut().entity_mut(body).insert(LockOn(target));
        frames(&mut app, 3);
        assert!(app.world().resource::<LockMarkerShown>().0);
        assert_eq!(marker(&mut app), Visibility::Inherited, "locked: the marker");
        assert!(!shown(&app, crosshair), "locked: no centre crosshair");
        assert!(!app.world().resource::<HudView>().crosshair);

        app.world_mut().entity_mut(body).remove::<LockOn>();
        frames(&mut app, 3);
        assert_eq!(marker(&mut app), Visibility::Hidden, "released: no marker");
        assert!(shown(&app, crosshair), "released: the crosshair is back");
    }

    /// The breath bar (SW-9): none dry, shown at half a breath with fill 0.5 after the vitals,
    /// gone again once the body holds a full breath.
    #[test]
    fn the_breath_bar_shows_only_while_short_of_breath() {
        let mut app = app();
        let breath_bar = |app: &App| app.world().resource::<HudView>().bars.iter().find(|b| b.id == BREATH_BAR).cloned();
        assert!(breath_bar(&app).is_none(), "dry: no breath bar");

        let body = app.world().resource::<PlayerMode>().body.expect("body");
        app.world_mut().entity_mut(body).insert(Breath { left_s: 10.0, hold_s: 20.0 });
        frames(&mut app, 2);
        let bar = breath_bar(&app).expect("half a breath: the bar");
        assert_eq!(bar.current / bar.max, 0.5);
        assert_eq!(bar.label, "Breath", "localized");
        let ids: Vec<String> = app.world().resource::<HudView>().bars.iter().map(|b| b.id.clone()).collect();
        assert_eq!(ids, [BAR_IDS[0], BAR_IDS[1], BAR_IDS[2], BREATH_BAR], "after the vitals");
        let (root, _) = hud_root(&mut app);
        assert!(app.world().get::<HudParts>(root).expect("parts").bar(BREATH_BAR).is_some(), "a bar entity");

        app.world_mut().entity_mut(body).insert(Breath { left_s: 20.0, hold_s: 20.0 });
        frames(&mut app, 2);
        assert!(breath_bar(&app).is_none(), "full: hidden");
        app.world_mut().entity_mut(body).insert(Breath { left_s: 5.0, hold_s: 20.0 });
        frames(&mut app, 2);
        assert!(breath_bar(&app).is_some());
        app.world_mut().entity_mut(body).remove::<Breath>();
        frames(&mut app, 2);
        assert!(breath_bar(&app).is_none(), "component gone: hidden");
        let (root, _) = hud_root(&mut app);
        assert!(app.world().get::<HudParts>(root).expect("parts").bar(BREATH_BAR).is_none(), "its entity despawned");
    }

    #[test]
    fn heading_is_clockwise_from_north() {
        let deg = |v: Vec3| heading_degrees(v).map(f32::round);
        assert_eq!(deg(Vec3::NEG_Z), Some(0.0));
        assert_eq!(deg(Vec3::X), Some(90.0));
        assert_eq!(deg(Vec3::Z), Some(180.0));
        assert_eq!(deg(Vec3::NEG_X), Some(270.0));
        assert_eq!(heading_degrees(Vec3::Y), None, "straight up has no heading");
    }

    /// The bars are the local player's sheet: `current/max` by role, the current in whole
    /// numbers, following a change (stats.md S5); another player's sheet is not shown.
    #[test]
    fn the_bars_read_the_local_players_sheet() {
        use crate::vitals::testing::{FATIGUE, HEALTH, MAGICKA, sheet};
        use sf_stats_bevy::sf_stats::{Cause, CauseKind, PlayerKey, StatOp, StatOwner};
        let mut app = app();
        // The clock stands still: fatigue comes back with time, and a slow machine would show some of it.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        let bars = |app: &App| app.world().resource::<HudView>().bars.iter().map(|b| (b.id.clone(), b.current, b.max)).collect::<Vec<_>>();
        let want = |h: f32, m: f32, f: f32| vec![("health".into(), h, 35.0), ("magicka".into(), m, 50.0), ("fatigue".into(), f, 200.0)];
        assert_eq!(bars(&app), want(35.0, 50.0, 200.0));
        let other = sheet(&app, StatOwner::Player(PlayerKey(7)), [1.0, 1.0, 1.0]);
        app.world_mut().spawn((PlayerCharacter { key: PlayerKey(7) }, other));
        let table = app.world().resource::<StatTableRes>().0.clone();
        let rules = app.world().resource::<sf_stats_bevy::StatRules>().0.clone();
        let mut q = app.world_mut().query::<(&PlayerCharacter, &mut Stats)>();
        let (_, mut stats) = q.iter_mut(app.world_mut()).find(|(p, _)| p.key == HOST_KEY).expect("the local sheet");
        let ops = [
            StatOp::PoolAdjust { pool: HEALTH, delta: -10.4, below_zero: false, above_max: false },
            StatOp::PoolAdjust { pool: MAGICKA, delta: -50.0, below_zero: false, above_max: false },
            StatOp::PoolAdjust { pool: FATIGUE, delta: -24.0, below_zero: false, above_max: false },
        ];
        let cause = Cause { kind: CauseKind::Debug, source: None, tick: 0 };
        assert_eq!(stats.apply(&table, &rules, &ops, cause, &mut Vec::new()), 0);
        frames(&mut app, 2);
        assert_eq!(bars(&app), want(25.0, 0.0, 176.0), "24.6 shows as 25");
    }

    fn changed_views(view: Res<HudView>, mut n: ResMut<Views>) {
        n.0 += usize::from(view.is_changed());
    }

    /// Frames in which somebody wrote the [`HudView`].
    #[derive(Resource, Default)]
    struct Views(usize);

    /// The HUD with a lit candle in focus, at rest; the counters stand at 0.
    fn at_rest() -> App {
        let mut app = app();
        app.init_resource::<HudBuilds>().init_resource::<Views>().add_systems(Update, changed_views.after(drive_hud));
        app.world_mut().resource_mut::<Focus>().target = Some(cup("Candle", "Take"));
        frames(&mut app, 3);
        counts(&mut app);
        app
    }

    fn cup(name: &str, verb: &'static str) -> FocusTarget {
        FocusTarget {
            handle: sf_script::Handle(9),
            record: "test_cup".into(),
            name: name.into(),
            verb: Some(verb.into()),
            distance: 1.0,
            extras: crate::PromptExtras { secondary: Some("Snuff".into()), state: vec!["lit"], ..Default::default() },
        }
    }

    /// (builds of bars or prompt, frames that wrote the view) since the last call.
    fn counts(app: &mut App) -> (usize, usize) {
        let builds = std::mem::take(&mut app.world_mut().resource_mut::<HudBuilds>().0);
        (builds, std::mem::take(&mut app.world_mut().resource_mut::<Views>().0))
    }

    #[test]
    fn a_still_hud_formats_nothing() {
        let mut app = at_rest();
        for i in 0..100_u8 {
            // The ray writes the target anew every frame, with another distance.
            app.world_mut().resource_mut::<Focus>().target = Some(FocusTarget { distance: 1.0 + f32::from(i) * 0.01, ..cup("Candle", "Take") });
            frames(&mut app, 1);
        }
        assert_eq!(counts(&mut app), (0, 0), "the same target, the same numbers: nothing built, nothing written");
        app.world_mut().resource_mut::<Focus>().carrying = true;
        frames(&mut app, 100);
        assert_eq!(counts(&mut app), (1, 1), "the carried keys, once");
    }

    /// Each of the HUD's inputs after a long rest: on the view in the same frame.
    #[test]
    fn a_rested_hud_shows_a_change_in_the_same_frame() {
        use crate::vitals::testing::{MAGICKA, sheet};
        let mut app = at_rest();
        let prompt = |app: &App| app.world().resource::<HudView>().prompt.clone().expect("a prompt");
        let rest = |app: &mut App| {
            frames(app, 100);
            counts(app);
        };
        let focus = |app: &mut App, t: Option<FocusTarget>| {
            app.world_mut().resource_mut::<Focus>().target = t;
            frames(app, 1);
        };
        rest(&mut app);
        focus(&mut app, Some(cup("Lantern", "Take")));
        assert_eq!(prompt(&app).target.as_deref(), Some("Lantern"));
        rest(&mut app);
        focus(&mut app, Some(cup("Lantern", "Open")));
        assert_eq!(prompt(&app).verb, "Open");
        for (extras, seen) in [
            (crate::PromptExtras { commit_progress: Some(0.5), commit: true, secondary: Some("Take".into()), ..Default::default() }, "Take ring"),
            (crate::PromptExtras { rows: vec!["Take".into()], highlight: Some(0), ..Default::default() }, "list"),
            (crate::PromptExtras { state: vec!["owned"], secondary: Some("Take".into()), ..Default::default() }, "Steal"),
        ] {
            rest(&mut app);
            focus(&mut app, Some(FocusTarget { extras: extras.clone(), ..cup("Lantern", "Open") }));
            let p = prompt(&app);
            assert_eq!((p.commit_progress, p.highlight, p.rows.len(), p.state.len()), (extras.commit_progress, extras.highlight, extras.rows.len(), extras.state.len()), "{seen}");
        }
        assert_eq!(prompt(&app).secondary.expect("a second verb").verb, "Steal");
        rest(&mut app);
        focus(&mut app, None);
        assert!(app.world().resource::<HudView>().prompt.is_none());
        rest(&mut app);
        app.world_mut().resource_mut::<Focus>().carrying = true;
        focus(&mut app, Some(cup("Lantern", "Open")));
        assert_eq!(prompt(&app).verb, "Throw");
        rest(&mut app);
        app.world_mut().resource_mut::<Focus>().carrying = false;
        frames(&mut app, 1);
        assert_eq!(prompt(&app).verb, "Open");

        // The sheet, then no sheet; the camera.
        rest(&mut app);
        let new = sheet(&app, sf_stats_bevy::sf_stats::StatOwner::Player(HOST_KEY), [35.0, 60.0, 200.0]);
        let mut q = app.world_mut().query_filtered::<Entity, With<PlayerCharacter>>();
        let character = q.single(app.world()).expect("one character");
        app.world_mut().entity_mut(character).insert(new);
        frames(&mut app, 1);
        assert_eq!(app.world().resource::<HudView>().bars[usize::from(MAGICKA.0)].max, 60.0);
        rest(&mut app);
        app.world_mut().entity_mut(character).remove::<Stats>();
        frames(&mut app, 1);
        assert!(app.world().resource::<HudView>().bars.is_empty());
        set_view(&mut app, ViewChoice::FirstPerson);
        assert!(app.world().resource::<HudView>().crosshair);
    }

    /// Another language, no language at all, another key and another device after a rest: on the screen in the same frame.
    #[test]
    fn a_rested_hud_follows_the_language_the_binding_and_the_device() {
        use sf_ui::{Device, L10nSource, LanguageIdentifier, Localizer, PadFamily};
        use sf_ui_bevy::{GamepadFamily, InputMode, UiKeymap};
        let mut app = at_rest();
        let (root, _) = hud_root(&mut app);
        let glyph = app.world().get::<HudParts>(root).expect("parts").prompt_glyph();
        let words = |app: &App| {
            let v = app.world().resource::<HudView>();
            (v.bars[0].label.clone(), v.prompt.as_ref().expect("a prompt").verb.clone())
        };
        assert_eq!((words(&app), text(&app, glyph)), (("Health".into(), "Take".into()), "E".into()));

        frames(&mut app, 100);
        let de: LanguageIdentifier = "de".parse().expect("a locale");
        let source = L10nSource { mod_id: "test".into(), locale: de.clone(), path: "test.ftl".into(), text: "hud-bar-health = Leben\nhud-use-take = Nimm\n".into() };
        app.insert_resource(UiLocalizer(Localizer::build(&[de], &[source], false).0));
        frames(&mut app, 1);
        assert_eq!(words(&app), ("Leben".into(), "Nimm".into()));
        frames(&mut app, 100);
        app.world_mut().remove_resource::<UiLocalizer>();
        frames(&mut app, 1);
        assert_eq!(words(&app), ("health".into(), "Take".into()), "the ids themselves");

        // The glyph is the HUD screen's, from the action the prompt names.
        frames(&mut app, 100);
        app.world_mut().resource_mut::<UiKeymap>().0.set(&mw_controls_bevy::Control::Use.id(), Device::Kbm, &["key:KeyK"]).expect("a free key");
        frames(&mut app, 1);
        assert_eq!(text(&app, glyph), "K");
        frames(&mut app, 100);
        app.insert_resource(InputMode(Device::Gamepad));
        frames(&mut app, 1);
        let xbox = text(&app, glyph);
        assert_ne!(xbox, "K", "the pad's button");
        frames(&mut app, 100);
        app.insert_resource(GamepadFamily(PadFamily::PlayStation));
        frames(&mut app, 1);
        assert_ne!(text(&app, glyph), xbox, "the other pad's name for it");
    }

    /// Every part the game's HUD spawns is in the shipped record file, whose defaults move, scale and fade nothing.
    #[test]
    fn the_shipped_records_know_every_part_and_change_none() {
        use sf_ui_bevy::{HudPart, HudShaped};
        type Look = (Entity, Node, UiTransform, Option<BackgroundColor>, Option<TextColor>);
        fn looks(app: &mut App) -> Vec<Look> {
            frames(app, 2);
            let mut nodes = app.world_mut().query::<(Entity, &Node, &UiTransform, Option<&BackgroundColor>, Option<&TextColor>)>();
            let mut looks: Vec<_> = nodes.iter(app.world()).map(|(e, n, t, b, c)| (e, n.clone(), *t, b.copied(), c.copied())).collect();
            looks.sort_by_key(|l| l.0);
            looks
        }
        let mut app = app();
        // No fades: only the layout may change a colour here.
        let mut toasts = app.world_mut().resource_mut::<Toasts>();
        let config = toasts.config().without_fades();
        toasts.set_config(config);
        toasts.push("A line");
        let before = looks(&mut app);
        let mut db = RecordDb::new();
        sf_ui::register_hud_kinds(&mut db).unwrap();
        let base = db.add_source("base", &[]);
        let file = sf_base::FRAMEWORK.dir().unwrap().join("framework/records/hud_parts.ron");
        let outcome = sf_records::apply_record_file(&mut db, base, &std::fs::read_to_string(file).unwrap(), sf_records::RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        add_layout(&mut app, Some(&db));
        assert_eq!(looks(&mut app), before);
        let world = app.world_mut();
        assert_eq!(world.query::<&HudShaped>().iter(world).count(), 0);
        let ids: std::collections::BTreeSet<_> = world.query::<&HudPart>().iter(world).map(|p| p.id.clone().into_owned()).collect();
        let layout = world.resource::<HudLayout>();
        // The enemy bars' nodes come with the combat plugins.
        let ids: std::collections::BTreeSet<_> = ids.into_iter().chain(["hud.target".to_owned(), "hud.boss".to_owned()]).collect();
        assert!(ids.len() >= 8 && ids.iter().all(|id| layout.parts().contains_key(id)), "{ids:?}");
        // The record says the crosshair and the mark on a target stay where they are.
        assert!(!layout.parts()["hud.crosshair"].can_move && !layout.parts()["hud.target"].can_move);
    }

    /// A layout file that does not read is told to the player once, on the HUD.
    #[test]
    fn a_layout_that_does_not_read_is_told_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("anna.hud.ron"), "(parts: nowhere)").unwrap();
        let mut app = app();
        add_layout(&mut app, None);
        let told = |app: &App| app.world().resource::<Toasts>().queue().visible().iter().filter(|t| t.text.contains("HUD layout")).count();
        frames(&mut app, 2);
        assert_eq!(told(&app), 0);
        let profile = UiProfile { profile: sf_mods::Profile::new("anna", []), dir: Some(dir.path().into()), dirty: false, last_error: None };
        app.insert_resource(profile);
        frames(&mut app, 4);
        assert_eq!(told(&app), 1);
    }

    /// A saved record file adds a part to the game's HUD while it runs, and takes it away: a bar the game has, out of its column.
    #[test]
    fn a_saved_record_adds_a_part_and_takes_it_away() {
        let mut app = app();
        add_layout(&mut app, None);
        for (row, own) in [
            ("", false),
            (r#"define(kind: "ui.hud_part", id: "hud.tide", value: (shows: Bar("fatigue"), place: (anchor: Top)))"#, true),
            ("", false),
        ] {
            let mut db = RecordDb::new();
            sf_ui::register_hud_kinds(&mut db).unwrap();
            let harbour = db.add_source("quiet_harbour", &[]);
            let outcome = sf_records::apply_record_file(&mut db, harbour, &format!("[{row}]"), sf_records::RecordFormat::Ron).unwrap();
            assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
            app.insert_resource(LiveRecords(std::sync::Arc::new(db)));
            frames(&mut app, 2);
            let parts = app.world_mut().query::<&HudParts>().single(app.world()).unwrap();
            assert_eq!((parts.shown_part("hud.tide").is_some(), parts.bar("fatigue").is_none()), (own, own), "{row}");
            assert!(parts.bar("health").is_some());
        }
    }
}
