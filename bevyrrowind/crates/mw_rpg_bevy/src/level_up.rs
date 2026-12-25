//! The level-up, the game's host (`superfargoth/docs/specs/stats.md` "Level-up offer"): the rule set
//! (`mw_stats::OpenMwLeveling` behind `sf_stats::LevelingModel`) says when a level is ready and what it offers;
//! the framework's offer rule (`sf_rpg::level_up`, one `level.offer.*` data row per way in) says where the player
//! takes it; a choice goes back through `StatOp::LevelUp`.
//!
//! - **Ready** ([`LevelUpState`]): read from the player's sheet each frame (`LevelingModel::ready`), so a loaded
//!   game with a full tally is ready at once; `menu_entry` and `cue` follow the offer rule, for the menu and the HUD.
//! - **Ways in** ([`LevelUpAsk`]): the menu's entry ([`OfferTrigger::Menu`]), a rest that ended ([`RestEnded`]:
//!   `Slept` or `Waited`, `OpenMW` `waitdialog.cpp` `onWaitingFinished`), or any game system
//!   ([`OfferTrigger::Asked`]). An ask the rule allows while a level is ready becomes one [`LevelUpOffered`]
//!   (the screen opens on it).
//! - **Screen** ([`LEVEL_UP`], `sf_ui_screens::level_up_screen`): opened on an offer, one row per stat the rule
//!   set's `LevelingModel::offer` lists (Fluent `stat-<key>` name, base now and after, `stat-<key>-about` at the right), the
//!   class's picture, the offer's pick count; Confirm → [`LevelUpChosen`]; Back closes it and the level stays ready. The pause menu lists it while
//!   `menu_entry` (`mw_exterior_bevy::pause_menu`, no key: CONTRIBUTING "Avoid keys").
//! - **Cue** (`level.cue`): the HUD's quiet mark ([`HudMarks`] id [`LEVEL_UP`], `level-up-mark`) while ready, and one
//!   toast when it becomes ready, worded for the way in the rule allows (`level-up-ready-menu`, `-sleep`, `-other`;
//!   the sleep text is `OpenMW`'s `sLevelUpMsg` idea). The toast goes when the screen is offered or the level is taken.
//! - **Apply** ([`LevelUpChosen`]): the picks go to the player's sheet as `StatOp::LevelUp` (cause `Rules`); the
//!   rule set checks them (refused picks change nothing) and resets the tally.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_game_core::player::HOST_KEY;
use sf_ui::{FluentArgs, FluentValue, Localizer, ToastId};
use sf_vfs::VfsPath;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{HudMarks, LevelUpRow, LevelUpScreen, LevelUpScreenEvent, LevelUpScreenModel, ListDetail, ScreenSystems};
pub use sf_rpg::level_up::OfferTrigger;
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{ChargenFlow, ChargenStep, StepSource};
use sf_rpg::level_up::{CUE, LevelOfferRule, OFFER_MENU, OFFER_SLEEP, OFFER_WAIT, TUNABLES as OFFER_TUNABLES};
use sf_stats_bevy::sf_stats::{CauseKind, StatIdx, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatIndex, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::AnyDef;
use smallvec::SmallVec;

use crate::chargen::PlayerIdentity;
use crate::chargen_screen::picture_file;
use crate::rest::RestEnded;
use crate::stats::MwStats;
use crate::window_work::{WindowWork, came};

/// The level-up screen's id, also the HUD mark's id.
pub const LEVEL_UP: &str = "level_up";

/// The level-up tunables (the game catalog lists them): the framework's offer rows.
pub const TUNABLES: &[&dyn AnyDef] = OFFER_TUNABLES;

/// The offer rule's live values (the `level.offer.*` and `level.cue` rows).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelUpSettings(pub LevelOfferRule);

/// The player's level-up state, for the menu and the HUD.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LevelUpState {
    /// A level-up is ready (the rule set's `ready`).
    pub ready: bool,
    /// The menu lists the level-up (ready and `level.offer.menu`).
    pub menu_entry: bool,
    /// The quiet cue shows (ready and `level.cue`).
    pub cue: bool,
}

/// Asks for the level-up screen through one way in.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelUpAsk(pub OfferTrigger);

/// The level-up is offered now: the screen opens on it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelUpOffered(pub OfferTrigger);

/// The player's picks, to apply.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LevelUpChosen {
    pub picks: SmallVec<[StatIdx; 3]>,
}

/// On the open screen's root: the stat of each row.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelUpRows(pub Vec<StatIdx>);

/// The level-up's order in `Update`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelUpSystems {
    /// Ready state, then asks become offers.
    Offer,
}

/// Registers the host (after `rest::add`; works without stats: never ready).
pub fn add(app: &mut App) {
    app.init_resource::<LevelUpSettings>()
        .init_resource::<LevelUpState>()
        .register_tunables(TUNABLES)
        .add_message::<LevelUpAsk>()
        .add_message::<LevelUpOffered>()
        .add_message::<LevelUpChosen>()
        .add_message::<RestEnded>()
        .add_message::<StatCommand>();
    let _ = app.add_tunable(&OFFER_MENU).bind_resource(|s: &mut LevelUpSettings, v| s.0.menu = v);
    let _ = app.add_tunable(&OFFER_SLEEP).bind_resource(|s: &mut LevelUpSettings, v| s.0.sleep = v);
    let _ = app.add_tunable(&OFFER_WAIT).bind_resource(|s: &mut LevelUpSettings, v| s.0.wait = v);
    let _ = app.add_tunable(&CUE).bind_resource(|s: &mut LevelUpSettings, v| s.0.cue = v);
    mw_boot_bevy::ui_screens::add(app);
    app.init_resource::<HudMarks>().add_message::<LevelUpScreenEvent>();
    app.add_systems(
        Update,
        (
            (track_ready, cue, rest_asks, offer, open_level_up.run_if(resource_exists::<UiRegistryRes>).run_if(resource_exists::<ScreenStackRes>))
                .chain()
                .in_set(LevelUpSystems::Offer)
                .before(ScreenSystems::Spawn),
            (host_level_up.run_if(resource_exists::<ScreenStackRes>), apply_choice)
                .chain()
                .after(ScreenSystems::Input)
                .before(ScreenSystems::Sync)
                .in_set(WindowWork::LevelUp)
                .run_if(at_work),
        ),
    );
}

/// Whether the screen is there, or picks came ([`crate::window_work`]). Picks are applied without a screen stack too; what the
/// screen says waits for one.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn at_work(
    stack: Option<Res<ScreenStackRes>>,
    screens: Query<(), With<LevelUpScreen>>,
    mut events: MessageReader<LevelUpScreenEvent>,
    mut chosen: MessageReader<LevelUpChosen>,
) -> bool {
    let answered = stack.is_some() && came(&mut events);
    came(&mut chosen) || answered || !screens.is_empty()
}

/// Dev and test scenes: fills the player's level tally (progress to `iLevelUpTotal`, Strength's tally 5, Endurance's
/// 10) through a debug stat command, so a scene's panel row can show the level-up without grinding. Returns the
/// toast text; a world without the Morrowind stats does nothing.
pub fn fill_tally(world: &mut World) -> String {
    let Some(stats) = world.get_resource::<MwStats>().cloned() else { return "no stats here".to_owned() };
    let i = &stats.table.idx;
    let ops = vec![
        StatOp::CounterSet { stat: i.level_progress, value: stats.gmst.level_up_total },
        StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::STRENGTH], value: 5.0 },
        StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::ENDURANCE], value: 10.0 },
    ];
    world.write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops));
    "level tally filled".to_owned()
}

pub(crate) fn tr(l: Option<&Localizer>, key: &str, args: &[(&str, FluentValue<'static>)]) -> String {
    let Some(l) = l.filter(|l| l.has(key)) else { return key.to_owned() };
    let mut fluent = FluentArgs::new();
    for (k, v) in args {
        fluent.set(*k, v.clone());
    }
    l.format(key, Some(&fluent)).into_owned()
}

/// The player's sheet is ready to level (no stats: never).
pub fn player_ready(index: Option<&StatIndex>, stats: &Query<&Stats>, table: Option<&StatTableRes>, rules: Option<&StatRules>) -> bool {
    let (Some(index), Some(table), Some(rules)) = (index, table, rules) else { return false };
    index
        .get(StatOwner::Player(HOST_KEY))
        .and_then(|e| stats.get(e).ok())
        .is_some_and(|s| rules.0.leveling.ready(&s.view(&table.0)))
}

/// The player's sheet → [`LevelUpState`] (written only when it changes).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn track_ready(
    settings: Res<LevelUpSettings>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    table: Option<Res<StatTableRes>>,
    rules: Option<Res<StatRules>>,
    mut state: ResMut<LevelUpState>,
) {
    let ready = player_ready(index.as_deref(), &sheets, table.as_deref(), rules.as_deref());
    let fresh = LevelUpState { ready, menu_entry: settings.0.offers(ready, OfferTrigger::Menu), cue: settings.0.cue_shown(ready) };
    if fresh != *state {
        if fresh.ready && !state.ready {
            info!("level-up: ready");
        }
        *state = fresh;
    }
}

/// The cue (module docs): the HUD mark while shown, one toast when it turns on. The toast goes when the level-up is offered: it says how to get there.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn cue(
    state: Res<LevelUpState>,
    settings: Res<LevelUpSettings>,
    mut marks: ResMut<HudMarks>,
    localizer: Option<Res<UiLocalizer>>,
    mut toasts: Option<ResMut<Toasts>>,
    mut offered: MessageReader<LevelUpOffered>,
    (mut shown, mut told): (Local<bool>, Local<Option<ToastId>>),
) {
    let over = offered.read().count() > 0 || (*shown && !state.cue);
    if over
        && let (Some(toasts), Some(id)) = (toasts.as_mut(), told.take())
    {
        toasts.dismiss(id);
    }
    if state.cue == *shown {
        return;
    }
    *shown = state.cue;
    let l = localizer.as_deref().map(|l| &l.0);
    if !state.cue {
        marks.0.remove(LEVEL_UP);
        return;
    }
    marks.0.insert(LEVEL_UP.to_owned(), tr(l, "level-up-mark", &[]));
    let key = if settings.0.menu {
        "level-up-ready-menu"
    } else if settings.0.sleep {
        "level-up-ready-sleep"
    } else {
        "level-up-ready-other"
    };
    *told = toasts.map(|mut toasts| toasts.push(tr(l, key, &[])));
}

/// A rest that ended → an ask (sleep or wait).
fn rest_asks(mut ended: MessageReader<RestEnded>, mut asks: MessageWriter<LevelUpAsk>) {
    for e in ended.read() {
        asks.write(LevelUpAsk(if e.plan.sleep() { OfferTrigger::Slept } else { OfferTrigger::Waited }));
    }
}

/// Asks the rule allows while ready → one offer per frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn offer(settings: Res<LevelUpSettings>, state: Res<LevelUpState>, mut asks: MessageReader<LevelUpAsk>, mut out: MessageWriter<LevelUpOffered>) {
    let allowed = asks.read().map(|a| a.0).find(|t| settings.0.offers(state.ready, *t));
    if let Some(trigger) = allowed {
        info!("level-up: offered ({trigger:?})");
        out.write(LevelUpOffered(trigger));
    }
}

/// What a stat does, in our own words (Fluent `stat-<key>-about`), where there are any.
pub(crate) fn about(l: Option<&Localizer>, key: &str) -> Option<String> {
    let key = format!("stat-{key}-about");
    l.filter(|l| l.has(&key)).map(|l| l.format(&key, None).into_owned())
}

/// The class's own picture, of the files the character creation's records name for a class; none for a class that has only the stand-in.
pub(crate) fn class_picture(db: &RecordDb, class: &RecordId, there: impl Fn(&str) -> bool) -> Option<String> {
    let mut steps = db.iter::<ChargenFlow>().flat_map(|(_, flow)| &flow.steps).filter(|s| matches!(&s.source, Some(StepSource::Host(p)) if p == "class"));
    let id = class.as_str().to_lowercase();
    // Nobody's class (no character was made) is in every file's name.
    if id.is_empty() {
        return None;
    }
    // A name without `{id}` stands in for every class but the one it names.
    let own = |step: &ChargenStep, file: &str| file.contains(&id) || !step.pictures.iter().any(|p| p == file);
    steps.find_map(|step| picture_file(db, step, &id, |file| own(step, file) && there(file)))
}

/// The screen's model for the player's sheet now: the rule set's offer, worded (module docs).
pub fn screen_model(l: Option<&Localizer>, stats: &MwStats, rules: &StatRules, sheet: &Stats) -> (LevelUpScreenModel, Vec<StatIdx>) {
    let table = &stats.table.table;
    let view = sheet.view(table);
    let offer = rules.0.leveling.offer(&view);
    let rows = offer
        .gains
        .iter()
        .map(|&(stat, gain)| {
            let key = table.def(stat).key.as_str().to_owned();
            let name = tr(l, &format!("stat-{key}"), &[]);
            let name = if name.starts_with("stat-") { key.clone() } else { name };
            let value = view.base(stat);
            let value = tr(l, "level-up-row", &[("value", f64::from(value).into()), ("next", f64::from(value + gain).into())]);
            let detail = ListDetail { notes: about(l, &key).into_iter().collect(), ..ListDetail::default() };
            LevelUpRow { name, value, detail, pickable: true }
        })
        .collect();
    let level = f64::from(view.base(stats.table.idx.level) + 1.0);
    let model = LevelUpScreenModel {
        heading: tr(l, "level-up-heading", &[("level", level.into())]),
        note: tr(l, "level-up-note", &[("left", i64::from(offer.picks).into())]),
        rows,
        picks: offer.picks,
        picture: None,
        confirm_label: tr(l, "level-up-confirm", &[]),
    };
    (model, offer.gains.iter().map(|g| g.0).collect())
}

/// An offer → the screen over the player's sheet (once; no sheet: nothing).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn open_level_up(
    mut commands: Commands,
    mut offers: MessageReader<LevelUpOffered>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    stats: Option<Res<MwStats>>,
    rules: Option<Res<StatRules>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    localizer: Option<Res<UiLocalizer>>,
    (identity, vfs): (Option<Res<PlayerIdentity>>, Option<Res<mw_assets::SharedVfs>>),
) {
    if offers.read().count() == 0 || stack.0.is_open(LEVEL_UP) {
        return;
    }
    let (Some(stats), Some(rules), Some(index)) = (stats, rules, index) else { return };
    let Some(sheet) = index.get(StatOwner::Player(HOST_KEY)).and_then(|e| sheets.get(e).ok()) else { return };
    let (mut model, stats_of_rows) = screen_model(localizer.as_deref().map(|l| &l.0), &stats, &rules, sheet);
    let there = |file: &str| VfsPath::new(file).is_ok_and(|p| vfs.as_ref().is_some_and(|v| v.0.contains(&p)));
    model.picture = identity.and_then(|i| class_picture(&stats.db, &i.class, there)).map(|file| format!("sf_ui_content://{file}"));
    commands.spawn((UiScreenRoot(LEVEL_UP.into()), LevelUpScreen::new(model), LevelUpRows(stats_of_rows)));
    if let Err(e) = stack.0.push(&registry.0, LEVEL_UP) {
        warn!("level-up screen: {e:?}");
    }
}

/// The screen: the note follows the picks; Confirm → [`LevelUpChosen`] and the screen closes.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn host_level_up(
    mut events: MessageReader<LevelUpScreenEvent>,
    mut screens: Query<(&mut LevelUpScreen, &LevelUpRows)>,
    mut stack: ResMut<ScreenStackRes>,
    localizer: Option<Res<UiLocalizer>>,
    mut chosen: MessageWriter<LevelUpChosen>,
) {
    let l = localizer.as_deref().map(|l| &l.0);
    for (mut screen, _) in &mut screens {
        let left = usize::from(screen.model.picks).saturating_sub(screen.picked().len());
        #[allow(clippy::cast_possible_wrap, reason = "at most a few picks")]
        let note = tr(l, "level-up-note", &[("left", (left as i64).into())]);
        if screen.model.note != note {
            screen.model.note = note;
        }
    }
    for event in events.read() {
        let Ok((_, rows)) = screens.get(event.screen) else { continue };
        let picks = event.picks.iter().filter_map(|&i| rows.0.get(i).copied()).collect();
        chosen.write(LevelUpChosen { picks });
        stack.0.close(LEVEL_UP);
    }
}

/// Picks → `StatOp::LevelUp` on the player's sheet.
fn apply_choice(mut chosen: MessageReader<LevelUpChosen>, mut commands: MessageWriter<StatCommand>) {
    for c in chosen.read() {
        info!("level-up: {} picks", c.picks.len());
        commands.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![StatOp::LevelUp { picks: c.picks.clone() }]));
    }
}
