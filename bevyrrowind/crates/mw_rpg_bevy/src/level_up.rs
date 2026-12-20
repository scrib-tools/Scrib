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
//! - **Apply** ([`LevelUpChosen`]): the picks go to the player's sheet as `StatOp::LevelUp` (cause `Rules`); the
//!   rule set checks them (refused picks change nothing) and resets the tally.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_game_core::player::HOST_KEY;
use sf_rpg::level_up::{CUE, LevelOfferRule, OFFER_MENU, OFFER_SLEEP, OFFER_WAIT, OfferTrigger, TUNABLES as OFFER_TUNABLES};
use sf_stats_bevy::sf_stats::{CauseKind, StatIdx, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatIndex, StatRules, StatTableRes, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::AnyDef;
use smallvec::SmallVec;

use crate::rest::RestEnded;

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
    app.add_systems(Update, (track_ready, rest_asks, offer, apply_choice).chain().in_set(LevelUpSystems::Offer));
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

/// Picks → `StatOp::LevelUp` on the player's sheet.
fn apply_choice(mut chosen: MessageReader<LevelUpChosen>, mut commands: MessageWriter<StatCommand>) {
    for c in chosen.read() {
        info!("level-up: {} picks", c.picks.len());
        commands.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![StatOp::LevelUp { picks: c.picks.clone() }]));
    }
}
