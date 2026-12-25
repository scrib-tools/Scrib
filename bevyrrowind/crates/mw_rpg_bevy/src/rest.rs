//! Rest and wait, the game's host (`superfargoth/docs/specs/rest.md`): the rest key or a bed's Sleep opens
//! `sf_ui_screens::rest_screen`, the framework's rule (`sf_rpg::rest`) decides refusals and Rest vs Wait, and a
//! chosen rest passes the hours behind a fade.
//!
//! - **Ask** ([`RestOpen`]): the pause menu's "Rest or wait" entry (`mw_exterior_bevy::pause_menu`, no dedicated
//!   key: owner 2026-12-20, rest.md "Reaching it"), or the shell's `RestRequested` for the player (a bed's approved `sleep`: `bed`, so sleep is offered and
//!   lying counts as on the ground), or a script's `ShowRestMenu` (a scripted bed, `dialogue/script_uses.rs`), or the player's use of an object whose
//!   record opens [`REST`] (`use_outcome`; as a bed).
//! - **Conditions** ([`measure`]): the player body's mover (`MoverMode::Swim` is under water; no ground hit and no
//!   traversal is in the air), enemies near (an `AiActor` hostile to the player, `AiHostilities`, within
//!   [`ENEMY_RADIUS_M`]; `OpenMW` `Actors::getEnemiesNearby`), and [`RestPlace`] (the place's sleep rule; Morrowind's
//!   is the cell's `RESTING_IS_ILLEGAL` flag, written from the player's cell by `crate::place`).
//! - **Refused**: the screen opens with the reasons (`rest-refused-ground`, `rest-refused-enemies`) and OK only:
//!   `OpenMW` shows a message box and no dialog.
//! - **Rest or wait** → the screen closes, a [`RestPending`] plan waits for the fade's cut (`StartBlackout`, the
//!   `FadeCutHooks`), where [`apply_pending_rest`] passes the time and restores the stats; with no fade (headless)
//!   it applies at once.
//! - **Apply**: the hours go through `Rpg::pass_time_ms` (the `MWScript` calendar globals, then the clock and the
//!   AI's fast-forward, as services do) or, with no `Rpg`, straight to the `GameClock` and `AiTimeSkips`; the
//!   player's sheet gets `StatOp::Rest { hours, sleep }` (cause `Rest`: `mw_stats` ports `OpenMW`
//!   `Actors::restoreDynamicStats`); a [`RestEnded`] follows (`mw_saves_bevy` autosaves on it).
//!
//! Ported from `OpenMW` `4e718b5` `apps/openmw/mwgui/waitdialog.cpp` (`startWaiting`, `onWaitingProgressChanged`,
//! `setCanRest`). Who comes by and breaks it off: `crate::visitors`. Not here: "until healed", other actors' restoration while the player waits.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_walkers_bevy::physics::Dead;
use sf_action_bevy::ActionBody;
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiHostilities, AiTimeSkips};
use sf_controller::MoverMode;
use sf_interaction_bevy::RestRequested;
use sf_rpg::rest::{RestConditions, RestKind, RestPlan, RestRefusal, rest_offer};
use sf_sky_bevy::GameClock;
use sf_sky_bevy::sf_ids::clock::{MS_PER_HOUR, MS_PER_MINUTE};
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui::{FluentArgs, FluentValue, Localizer};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{RestChoice, RestScreen, RestScreenEvent, RestScreenModel, ScreenSystems};
use sf_world_bevy::{FadeCutHooks, FadeTransition, StartBlackout};

use crate::dialogue::Rpg;
use crate::use_outcome::{UseScreenAsked, add_screen};
use crate::window_work::{WindowWork, came};

/// The rest screen's id, and its name in a record's `opens`.
pub const REST: &str = "rest";

const OPENMW_WAIT: &str = "OpenMW 4e718b5 files/data/mygui/openmw_wait_dialog.layout HourSlider (24 positions, 1-24 h); Skyrim's Wait menu also runs 1-24";
const OPENMW_RANGE: &str =
    "OpenMW 4e718b5 Actors::getEnemiesNearby searches the actors processing range, files/settings-default.cfg 7168 units (64 units per yard: 102.4 m)";

/// `rest.max_hours`: the most hours one rest or wait passes.
pub const MAX_HOURS: Def<i64> = def!(int "rest.max_hours" = 24)
    .range(1, 168)
    .unit(Unit::Count)
    .help("The most hours one rest or wait passes (the screen's hours run from 1 to this)")
    .source(Source::Reference(OPENMW_WAIT))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `rest.enemy_radius_m`: an enemy closer than this refuses a rest.
pub const ENEMY_RADIUS_M: Def<f32> = def!(float "rest.enemy_radius_m" = 102.4)
    .range(0.0, 500.0)
    .unit(Unit::Meters)
    .help("An actor hostile to the player within this distance refuses a rest or wait")
    .source(Source::Reference(OPENMW_RANGE))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The rest tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&MAX_HOURS, &ENEMY_RADIUS_M];

/// The tunables' live values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct RestSettings {
    pub max_hours: u32,
    pub enemy_radius_m: f32,
}

impl Default for RestSettings {
    fn default() -> Self {
        Self { max_hours: hours_of(MAX_HOURS.default_value()), enemy_radius_m: ENEMY_RADIUS_M.default_value() }
    }
}

pub(crate) fn hours_of(v: i64) -> u32 {
    u32::try_from(v.max(1)).unwrap_or(u32::MAX)
}

/// The place's sleep rule (module docs): false where sleeping is not allowed (Wait only). `crate::place` writes
/// it from the player's cell; true where no cell is known.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestPlace {
    pub sleep_allowed: bool,
}

impl Default for RestPlace {
    fn default() -> Self {
        Self { sleep_allowed: true }
    }
}

/// Asks for the rest screen; `bed`: from a bed's Sleep.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestOpen {
    pub bed: bool,
}

/// A rest or wait that passed (after the time and stats moved).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestEnded {
    pub plan: RestPlan,
}

/// The chosen rest, waiting for the fade's cut.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestPending(pub Option<RestPlan>);

/// The open screen's offer (kept for the choice).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RestOpenFor {
    bed: bool,
}

/// After the UI registry exists (`inventory_ui::add`).
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    add_screen(app, REST);
    crate::visitors::add(app);
    app.init_resource::<RestSettings>()
        .init_resource::<RestPlace>()
        .init_resource::<RestPending>()
        .init_resource::<RestOpenFor>()
        .register_tunables(TUNABLES)
        .add_message::<RestOpen>()
        .add_message::<RestEnded>()
        .add_message::<RestRequested>()
        .add_message::<StartBlackout>()
        .init_resource::<FadeCutHooks>();
    let _ = app.add_tunable(&MAX_HOURS).bind_resource(|s: &mut RestSettings, v| s.max_hours = hours_of(v));
    let _ = app.add_tunable(&ENEMY_RADIUS_M).bind_resource(|s: &mut RestSettings, v| s.enemy_radius_m = v);
    app.world_mut().resource_mut::<FadeCutHooks>().add(apply_pending_rest);
    app.add_systems(
        Update,
        (
            (ask_rest, open_rest, warn_unsafe).chain().before(ScreenSystems::Spawn).in_set(WindowWork::RestAsk).run_if(asked),
            (hours_line, host_rest).chain().after(ScreenSystems::Input).before(ScreenSystems::Sync).in_set(WindowWork::Rest).run_if(at_work),
            apply_pending_rest.run_if(not(resource_exists::<FadeTransition>)).after(host_rest),
        ),
    );
}

/// Whether something asked for a rest: a message, or a script ([`crate::window_work`]). Without the screens' registry every ask
/// waits unread.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn asked(
    registry: Option<Res<UiRegistryRes>>,
    rpg: Option<Res<Rpg>>,
    mut beds: MessageReader<RestRequested>,
    mut objects: MessageReader<UseScreenAsked>,
    mut asks: MessageReader<RestOpen>,
) -> bool {
    if registry.is_none() {
        return false;
    }
    (came(&mut beds) | came(&mut objects) | came(&mut asks)) || rpg.is_some_and(|r| r.script_uses.rest.is_some())
}

/// Whether the screen is there, or its answer came.
fn at_work(screens: Query<(), With<RestScreen>>, mut choices: MessageReader<RestScreenEvent>) -> bool {
    came(&mut choices) || !screens.is_empty()
}

fn tr(l: Option<&Localizer>, key: &str, args: &[(&str, FluentValue<'static>)]) -> String {
    let Some(l) = l.filter(|l| l.has(key)) else { return key.to_owned() };
    let mut fluent = FluentArgs::new();
    for (k, v) in args {
        fluent.set(*k, v.clone());
    }
    l.format(key, Some(&fluent)).into_owned()
}

/// A bed's Sleep or a seat's Wait for the player, their use of an object that opens [`REST`], or a script's `ShowRestMenu` → one [`RestOpen`] (the pause menu's
/// entry writes it itself).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ask_rest(
    mut beds: MessageReader<RestRequested>,
    mut objects: MessageReader<UseScreenAsked>,
    rpg: Option<ResMut<Rpg>>,
    mut out: MessageWriter<RestOpen>,
) {
    // `Rpg` counts as changed only when a script asked.
    let script = rpg.filter(|r| r.script_uses.rest.is_some()).and_then(|mut r| r.script_uses.rest.take());
    let used = beds.read().filter(|r| r.user == crate::bash::PLAYER_USER).count() + objects.read().filter(|o| o.screen == REST).count() > 0;
    if let Some(bed) = used.then_some(true).or(script) {
        out.write(RestOpen { bed });
    }
}

/// The player's conditions now (module docs). No player body: on the ground, no enemies.
pub fn measure<'a>(
    body: Option<(&ActionBody, &GlobalTransform)>,
    mut actors: impl Iterator<Item = (&'a AiActor, &'a GlobalTransform)>,
    hostilities: Option<&AiHostilities>,
    radius_m: f32,
    place: RestPlace,
    bed: bool,
) -> RestConditions {
    let (underwater, in_air) = body.map_or((false, false), |(b, _)| {
        (matches!(b.loco.mode, MoverMode::Swim { .. }), b.loco.grounded.is_none() && !b.loco.traversing)
    });
    let at = body.map(|(_, t)| t.translation());
    let player = PerceptTarget::Player(HOST_KEY);
    let enemies_near = match (at, hostilities) {
        (Some(at), Some(h)) => {
            actors.any(|(a, t)| h.hostile(a.0, player) && t.translation().distance_squared(at) <= radius_m * radius_m)
        }
        _ => false,
    };
    RestConditions { underwater, in_air, enemies_near, sleep_allowed: place.sleep_allowed, bed }
}

/// The time of day `hours` from now, as "14:50"; whole minutes, as a clock shows them.
fn time_in(clock: &GameClock, hours: u32) -> String {
    let minutes = clock.now.plus(u64::from(hours) * MS_PER_HOUR).0 / MS_PER_MINUTE % (24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The screen's model for an offer or a refusal; the time and the hours come from [`hours_line`].
fn model(l: Option<&Localizer>, offer: &Result<sf_rpg::rest::RestOffer, Vec<RestRefusal>>, max_hours: u32) -> RestScreenModel {
    let (note, can_sleep, refused) = match offer {
        Ok(o) if o.can_sleep => (tr(l, "rest-note-sleep", &[]), true, false),
        Ok(_) => (tr(l, "rest-note-wait-only", &[]), false, false),
        Err(reasons) => {
            let lines: Vec<String> = reasons
                .iter()
                .map(|r| match r {
                    RestRefusal::NotOnGround => tr(l, "rest-refused-ground", &[]),
                    RestRefusal::EnemiesNear => tr(l, "rest-refused-enemies", &[]),
                })
                .collect();
            (lines.join("\n"), false, true)
        }
    };
    RestScreenModel {
        title: tr(l, "rest-title", &[]),
        heading: String::new(),
        note,
        hours_line: String::new(),
        rest_label: tr(l, "rest-rest", &[]),
        wait_label: tr(l, "rest-wait", &[]),
        ok_label: tr(l, "rest-ok", &[]),
        can_sleep,
        refused,
        max_hours,
    }
}

/// A [`RestOpen`] → the measured verdict → the screen (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn open_rest(
    mut commands: Commands,
    mut asks: MessageReader<RestOpen>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    settings: Res<RestSettings>,
    place: Res<RestPlace>,
    mut open_for: ResMut<RestOpenFor>,
    bodies: Query<(&ActionBody, &GlobalTransform), With<PlayerBody>>,
    actors: Query<(&AiActor, &GlobalTransform), Without<Dead>>,
    hostilities: Option<Res<AiHostilities>>,
    localizer: Option<Res<UiLocalizer>>,
) {
    let Some(ask) = asks.read().last().copied() else { return };
    if stack.0.is_open(REST) {
        return;
    }
    let c = measure(bodies.iter().next(), actors.iter(), hostilities.as_deref(), settings.enemy_radius_m, *place, ask.bed);
    let offer = rest_offer(&c);
    info!("rest: asked ({}), {c:?} -> {offer:?}", if ask.bed { "bed" } else { "menu" });
    open_for.bed = ask.bed;
    let model = model(localizer.as_deref().map(|l| &l.0), &offer, settings.max_hours);
    commands.spawn((UiScreenRoot(REST.into()), RestScreen::new(model, 1)));
    if let Err(e) = stack.0.push(&registry.0, REST) {
        bevy_log::warn!("rest screen: {e:?}");
    }
}

/// Where a night is unsafe, the note of a rest screen that offers sleep says so in a second line (`visitors::unsafe_here`).
fn warn_unsafe(world: &mut World) {
    let mut screens = world.query::<&mut RestScreen>();
    if !screens.iter(world).any(|s| s.model.can_sleep) || !crate::visitors::unsafe_here(world) {
        return;
    }
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let note = format!("{}\n{}", tr(l, "rest-note-sleep", &[]), tr(l, "rest-note-unsafe", &[]));
    for mut screen in screens.iter_mut(world).filter(|s| s.model.can_sleep) {
        screen.model.note.clone_from(&note);
    }
}

/// The time now, and the hours line: how many, and until when.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hours_line(localizer: Option<Res<UiLocalizer>>, clock: Option<Res<GameClock>>, mut screens: Query<&mut RestScreen>) {
    let l = localizer.as_deref().map(|l| &l.0);
    for mut screen in &mut screens {
        let hours = screen.hours();
        let count = ("hours", i64::from(hours).into());
        let (heading, line) = match clock.as_deref() {
            Some(c) => (tr(l, "rest-heading", &[("time", time_in(c, 0).into())]), tr(l, "rest-until", &[count, ("time", time_in(c, hours).into())])),
            None => (String::new(), tr(l, "rest-hours", &[count])),
        };
        if screen.model.heading != heading {
            screen.model.heading = heading;
        }
        if !screen.model.refused && screen.model.hours_line != line {
            screen.model.hours_line = line;
        }
    }
}

/// A choice: OK on a refusal closes; Rest or Wait closes and starts the fade (or applies at once with no fade).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_rest(
    mut choices: MessageReader<RestScreenEvent>,
    mut stack: ResMut<ScreenStackRes>,
    settings: Res<RestSettings>,
    mut pending: ResMut<RestPending>,
    fade: Option<Res<FadeTransition>>,
    mut blackout: MessageWriter<StartBlackout>,
) {
    for event in choices.read() {
        stack.0.close(REST);
        let kind = match event.choice {
            RestChoice::Cancel => continue,
            RestChoice::Rest => RestKind::Sleep,
            RestChoice::Wait => RestKind::Wait,
        };
        pending.0 = Some(RestPlan::new(event.hours, kind, settings.max_hours));
        if fade.is_some() {
            blackout.write(StartBlackout);
        }
    }
}

/// Passes a pending rest (module docs): at the fade's cut, or at once without a fade.
pub fn apply_pending_rest(world: &mut World) {
    let Some(mut plan) = world.get_resource_mut::<RestPending>().and_then(|mut p| p.0.take()) else { return };
    let visit = crate::visitors::expect(world, &mut plan);
    let ms = plan.span_ms();
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.pass_time_ms(ms);
    } else if let Some(mut clock) = world.get_resource_mut::<GameClock>() {
        let from = clock.now;
        clock.skip(ms);
        let to = clock.now;
        if let Some(mut skips) = world.get_resource_mut::<AiTimeSkips>() {
            skips.record(from, to);
        }
    }
    #[allow(clippy::cast_precision_loss, reason = "whole hours, at most a few hundred")]
    let hours = plan.passed_hours() as f32;
    if let Some(mut commands) = world.get_resource_mut::<Messages<StatCommand>>() {
        commands.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rest, vec![StatOp::Rest { hours, sleep: plan.sleep() }]));
    }
    if let Some(visit) = visit {
        crate::visitors::arrive(world, visit, plan.sleep());
    }
    world.write_message(RestEnded { plan });
    info!("rest: {} {} h", if plan.sleep() { "slept" } else { "waited" }, plan.passed_hours());
}
