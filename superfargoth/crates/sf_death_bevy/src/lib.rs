//! The player death cycle (`superfargoth/docs/specs/player-death.md`), the save-reload family: no
//! penalty, back to a save.
//!
//! - **Who.** A combatant with [`DeathCycle`] is the local player; the game puts it on the body it
//!   spawns. One at a time.
//! - **Death.** `CombatantDied` for it, with its health still at 0 when `Update` reads it (a bout
//!   that refills health in the same fixed step never counts): the body gets [`Dead`], its
//!   `PlayerControls` context is switched off (moves, actions and the camera's own input), the
//!   camera following it goes to the third-person view (`OpenMW` `CharacterController::playRandomDeath`
//!   → `useDeathCamera`: first person has no death animation), and every save is refused
//!   ([`SaveGate::refuse`] with [`DEAD_REFUSAL`]: an autosave of a dead player would ruin the
//!   reload). The body itself dies through the game's takeover (ragdoll, death clip).
//! - **Beat, fade, screen.** [`PlayerDeath`] counts `death.beat_s`, then fades over `death.fade_s`
//!   ([`PlayerDeath::fade`], 0..1, for the game's backdrop), then stands at [`DeathPhase::Screen`]
//!   with the newest save's meta ([`PlayerDeath::recent`]). The screen has no timeout (Xbox
//!   Accessibility Guideline 116).
//! - **Load most recent.** [`LoadMostRecent`] → `LoadRequest::latest(None)` (`OpenMW`
//!   `StateManager::askLoadRecent`: the newest save of any kind). A failed load leaves the screen up.
//! - **Revive.** The cycle ends when the dead body is gone (a load or a new game respawned the
//!   player, Unreal's `RestartPlayer` pattern) or its health is above 0 again: saves are allowed,
//!   input and the view as they were come back.
//! - **The death screen** opens from this and closes with it: [`DeathWindow`] (`screen.rs`).

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::ContextActivity;
use bevy_time::Time;
use sf_action_bevy::PlayerControls;
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_combat_bevy::{CombatantDied, Combatant};
use sf_save::{SaveMeta, SlotDir};
use sf_save_bevy::{LoadDone, LoadRequest, SaveConfig, SaveGate, SaveSession, SaveStorage};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

mod screen;
#[cfg(test)]
mod tests;

pub use screen::{DEATH_SCREEN, DeathWindow, death_screen_waits, load_chosen};

/// The [`SaveGate`] refusal held while the player is dead.
pub const DEAD_REFUSAL: &str = "the player is dead";

/// `death.beat_s`: the body falls before anything covers it.
pub const BEAT_S: Def<f32> = def!(float "death.beat_s" = 2.5)
    .range(0.0, 15.0)
    .unit(Unit::Seconds)
    .help("Time after the player's death before the fade to the death screen starts")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `death.fade_s`: the fade from the dead body to the death screen.
pub const FADE_S: Def<f32> = def!(float "death.fade_s" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Length of the fade from the dead body to the death screen")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This crate's tunables, for the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&BEAT_S, &FADE_S];

/// The local player's body: its death starts the cycle (the game adds it where it spawns the body).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DeathCycle;

/// On the [`DeathCycle`] body while it is dead.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Dead;

/// Asks for the newest save (the death screen's first entry); ignored before the screen or with
/// no save.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadMostRecent;

/// Where the cycle stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeathPhase {
    #[default]
    Alive,
    /// The body falls; nothing covers it yet.
    Beat,
    /// The backdrop fades in ([`PlayerDeath::fade`]).
    Fade,
    /// The death screen stands until a choice.
    Screen,
}

/// Seconds of the beat and the fade (`death.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct DeathTiming {
    pub beat_s: f32,
    pub fade_s: f32,
}

impl Default for DeathTiming {
    fn default() -> Self {
        Self { beat_s: BEAT_S.default_value(), fade_s: FADE_S.default_value() }
    }
}

/// The cycle's state; the game's death screen and backdrop read it.
#[derive(Resource, Clone, Debug, Default)]
pub struct PlayerDeath {
    phase: DeathPhase,
    body: Option<Entity>,
    /// Seconds since the death.
    elapsed: f32,
    /// The camera that followed the body, and its view before the death view.
    camera: Option<(Entity, ViewChoice)>,
    /// The newest save of the world, read when the screen comes up.
    recent: Option<SaveMeta>,
    /// A [`LoadMostRecent`] was sent and its `LoadDone` has not come back.
    loading: bool,
}

impl PlayerDeath {
    pub fn phase(&self) -> DeathPhase {
        self.phase
    }

    pub fn is_dead(&self) -> bool {
        self.phase != DeathPhase::Alive
    }

    /// The dead body, while dead.
    pub fn body(&self) -> Option<Entity> {
        self.body
    }

    /// Seconds since the death (0 while alive).
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// The backdrop's cover, 0 (none) to 1 (full): 0 in the beat, rising through the fade, 1 on
    /// the screen.
    pub fn fade(&self, timing: &DeathTiming) -> f32 {
        match self.phase {
            DeathPhase::Alive | DeathPhase::Beat => 0.0,
            DeathPhase::Fade if timing.fade_s > 0.0 => ((self.elapsed - timing.beat_s) / timing.fade_s).clamp(0.0, 1.0),
            DeathPhase::Fade | DeathPhase::Screen => 1.0,
        }
    }

    /// The newest save the screen offers (`None`: no save, the entry is absent).
    pub fn recent(&self) -> Option<&SaveMeta> {
        self.recent.as_ref()
    }

    /// A load asked while dead (the most recent save or a chosen one) is on its way.
    pub fn loading(&self) -> bool {
        self.loading
    }
}

/// The cycle's systems, in `Update` (after the fixed steps that write `CombatantDied`).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DeathSystems;

/// The death cycle. Works with or without `SfSavePlugin` (no save: no first entry, nothing to
/// refuse).
#[derive(Default)]
pub struct SfDeathPlugin;

impl Plugin for SfDeathPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CombatantDied>()
            .add_message::<LoadMostRecent>()
            .add_message::<LoadRequest>()
            .add_message::<LoadDone>()
            .init_resource::<PlayerDeath>()
            .init_resource::<DeathTiming>()
            .add_systems(Update, (revive, die, step, load_most_recent, note_loads).chain().in_set(DeathSystems).run_if(cycle_has_work));
        app.register_tunables(TUNABLES);
        let _bound = app.add_tunable(&BEAT_S).bind_resource(|t: &mut DeathTiming, v| t.beat_s = v);
        let _bound = app.add_tunable(&FADE_S).bind_resource(|t: &mut DeathTiming, v| t.fade_s = v);
    }
}

/// Whether the cycle has anything to do this frame: the player is dead, or a death or a load came. Asked once for the
/// whole chain, which is left out otherwise.
///
/// Every reader is emptied every frame, also while the player is dead: a message the systems have read must not start
/// them again later. A request that [`load_most_recent`] writes itself starts one more frame, which finds nothing.
fn cycle_has_work(
    state: Res<PlayerDeath>,
    mut deaths: MessageReader<CombatantDied>,
    mut asks: MessageReader<LoadMostRecent>,
    mut requests: MessageReader<LoadRequest>,
    mut done: MessageReader<LoadDone>,
) -> bool {
    let came = [deaths.read().count(), asks.read().count(), requests.read().count(), done.read().count()];
    state.is_dead() || came.iter().any(|&n| n > 0)
}

/// `CombatantDied` of the [`DeathCycle`] body, still dead → the cycle starts.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn die(
    mut deaths: MessageReader<CombatantDied>,
    bodies: Query<&Combatant, With<DeathCycle>>,
    mut cameras: Query<(Entity, &mut PlayerCamera)>,
    gate: Option<ResMut<SaveGate>>,
    mut state: ResMut<PlayerDeath>,
    mut commands: Commands,
) {
    let mut died = None;
    for d in deaths.read() {
        if bodies.get(d.who).is_ok_and(|c| c.fighter.dead()) {
            died = Some(d.who);
        }
    }
    let Some(body) = died else { return };
    if state.is_dead() {
        return;
    }
    log::info!("sf_death_bevy: the player died ({body})");
    commands.entity(body).insert((Dead, ContextActivity::<PlayerControls>::INACTIVE));
    let camera = cameras.iter_mut().find(|(_, c)| c.follow == body).map(|(e, mut c)| {
        let was = c.view();
        c.set_view(ViewChoice::ThirdPerson);
        (e, was)
    });
    if let Some(mut gate) = gate {
        gate.refuse(DEAD_REFUSAL);
    }
    *state = PlayerDeath { phase: DeathPhase::Beat, body: Some(body), camera, ..PlayerDeath::default() };
}

/// Beat → fade → screen.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn step(
    time: Res<Time>,
    timing: Res<DeathTiming>,
    config: Option<Res<SaveConfig>>,
    storage: Option<Res<SaveStorage>>,
    session: Option<Res<SaveSession>>,
    mut state: ResMut<PlayerDeath>,
) {
    if matches!(state.phase, DeathPhase::Alive | DeathPhase::Screen) {
        return;
    }
    state.elapsed += time.delta_secs();
    if state.elapsed >= timing.beat_s {
        state.phase = DeathPhase::Fade;
    }
    if state.elapsed >= timing.beat_s + timing.fade_s {
        state.phase = DeathPhase::Screen;
        state.recent = match (config, storage, session) {
            (Some(config), Some(storage), Some(session)) if session.world_id != 0 => {
                SlotDir::world(&config.root, config.mode, session.world_id).latest(&*storage.0, None).and_then(|e| e.meta.ok())
            }
            _ => None,
        };
    }
}

/// Any load asked while dead (the screen's "Choose a save" too, not only [`LoadMostRecent`]) holds
/// the screen closed until its [`LoadDone`] ([`PlayerDeath::loading`]). After [`load_most_recent`]:
/// a request in the frame a previous load ended still counts.
fn note_loads(mut asked: MessageReader<LoadRequest>, mut state: ResMut<PlayerDeath>) {
    if asked.read().last().is_some() && state.is_dead() {
        state.loading = true;
    }
}

/// [`LoadMostRecent`] on the screen, with a save → `LoadRequest::latest(None)`; a `LoadDone`
/// ends the wait (an error leaves the screen up).
fn load_most_recent(
    mut asks: MessageReader<LoadMostRecent>,
    mut done: MessageReader<LoadDone>,
    mut state: ResMut<PlayerDeath>,
    mut out: MessageWriter<LoadRequest>,
) {
    if done.read().last().is_some() {
        state.loading = false;
    }
    if asks.read().last().is_none() || state.phase != DeathPhase::Screen || state.recent.is_none() || state.loading {
        return;
    }
    state.loading = true;
    out.write(LoadRequest::latest(None));
}

/// The dead body gone or alive again → back to life: saves allowed, input and view restored.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn revive(
    bodies: Query<Option<&Combatant>>,
    mut cameras: Query<&mut PlayerCamera>,
    gate: Option<ResMut<SaveGate>>,
    mut state: ResMut<PlayerDeath>,
    mut commands: Commands,
) {
    let Some(body) = state.body else { return };
    // Gone (despawned by a load's respawn or a new game), or healed; a body that lost its
    // `Combatant` (a takeover) stays dead.
    let alive = bodies.get(body).map_or(true, |c| c.is_some_and(|c| !c.fighter.dead()));
    if !alive {
        return;
    }
    log::info!("sf_death_bevy: the player is back ({body})");
    // `try_`: a healed corpse may be despawned by the game's respawn in this same frame.
    if let Ok(mut e) = commands.get_entity(body) {
        e.try_remove::<Dead>().try_insert(ContextActivity::<PlayerControls>::ACTIVE);
    }
    if let Some((camera, view)) = state.camera
        && let Ok(mut c) = cameras.get_mut(camera)
    {
        c.set_view(view);
    }
    if let Some(mut gate) = gate {
        gate.allow(DEAD_REFUSAL);
    }
    *state = PlayerDeath::default();
}
