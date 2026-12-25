//! The Sneak use `Sneak_AvoidNotice` (stats S9, `docs/bugs.md` BG-341): sneaking unnoticed in sight of
//! someone trains Sneak.
//!
//! - **Structure** (`OpenMW` `ca5e2576` `mwmechanics/actors.cpp:1948-2016`, `Actors::updateSneaking`): while the
//!   player sneaks (stance Sneak, not swimming: `mechanicsmanagerimp.cpp:372-383`), a timer accumulates the tick
//!   time; any observer within `fSneakUseDist` (game units, the GMST record) who notices the player resets it to 0;
//!   when one avoided notice and the timer is past `fSneakUseDelay` (seconds, the GMST record), the delay is taken off
//!   and one use `Sneak_AvoidNotice` (kind 0) is earned. Observers: living, awake (not `Dormant`, the processing range)
//!   actors, walkers and fighters alike ([`AiBody`]), that are not with the player ([`crate::screen_edges::is_ally`]; a
//!   follower who turned on the player counts, as for the screen edges; `OpenMW` skips it).
//! - **Noticed** comes from the detection the game runs, not a second roll (`mw_ai::awareness::awareness_check` is not
//!   called): the observer's `sf_ai` awareness meter toward the player (`sf_ai_bevy` sight, one meter per observer,
//!   `mw_walkers_bevy::sight::add`). Band Alerted is noticed (`superfargoth/docs/specs/crime.md` "Prompt and HUD": the
//!   sneak eye's Detected). A sight contact within [`CONTACT_WINDOW_S`] below Alerted is avoided notice, for an
//!   observer whose meter can climb (`sf_ai_bevy::perception::concerned`: on watch, hostile, or the player is
//!   concerning). An unconcerned observer's meter never rises (`ai.awareness.unconcerned_cap`): its contact is notice,
//!   as for the screen edges (`screen_edges.rs` `noticed`), so standing in plain view of a passer-by never trains.
//! - **The sneak eye** (`sf_ui_screens` [`StealthEyeView`], crime.md "Prompt and HUD"; off: `ui.stealth.enabled`) is
//!   written from the same pass over the same observers, so it never says hidden while the skill says noticed. It shows
//!   the worst of them at any distance: whoever sees the player can witness a crime. `fSneakUseDist` bounds only the skill.
//! - **Decided**: the timer banks at most one delay while nobody avoided notice. `OpenMW` lets it grow without bound
//!   ("Sneaking time accumulates even with no observer in range") and then pays one use per tick until it drains: a
//!   minute alone would pay sixty uses at the first observer.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_walkers_bevy::physics::Dead;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{AwarenessBand, AwarenessMeter, Exposure, PerceptTarget};
use sf_ai_bevy::body::{self, AiBody};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiHostilities, AiPerceptClock, AiPerceptionSettings, AiPerceptionSystems, perception};
use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;
use sf_console_bevy::sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_controller::{Gait, MoverMode};
use sf_controller_bevy::Dormant;
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::CauseKind;
use sf_ui_screens::{EyeState, StealthEye, StealthEyeSettings, StealthEyeView};
use tes3::esp::{GameSetting, GameSettingValue};

use crate::defense::DefenseRecords;
use crate::skill_use::{kind, use_op};
use crate::vitals::{CombatSheet, SheetOps};

const HOST: PerceptTarget = PerceptTarget::Player(HOST_KEY);

/// `skill_use.sneak_contact_s`: how recent an observer's sight contact with the player still counts as being in its sight.
pub const CONTACT_WINDOW_S: Def<f32> = def!(float "skill_use.sneak_contact_s" = 0.5)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("An observer that saw the sneaking player this recently, and is not alerted, counts as avoided notice (Sneak use)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&CONTACT_WINDOW_S];

/// `fSneakUseDelay`, `fSneakUseDist` fallbacks when the content has none (`OpenMW` `ca5e2576`
/// `apps/opencs/model/world/defaultgmsts.cpp:1807-1808`).
// tunables: const (record fallbacks; the values are GMST records, content)
const SNEAK_USE_DELAY: f32 = 1.0;
// tunables: const (record fallbacks; the values are GMST records, content)
const SNEAK_USE_DIST: f32 = 500.0;

/// The live [`TUNABLES`] values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SneakUseSettings {
    pub contact_window_s: f32,
}

impl Default for SneakUseSettings {
    fn default() -> Self {
        Self { contact_window_s: CONTACT_WINDOW_S.default_value() }
    }
}

/// What one observer made of the sneaking player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    /// Not in its sight lately.
    Unseen,
    /// In its sight, not noticed.
    Avoided,
    /// Noticed.
    Noticed,
}

/// One observer's [`Notice`] from its meter (module docs): `concerned` is whether its meter can climb toward the
/// player, `now` the perception tick, `window_ticks` how recent a contact still counts.
#[must_use]
pub fn observer_notice(meter: &AwarenessMeter, concerned: bool, now: u64, window_ticks: u64) -> Notice {
    let Some(entry) = meter.get(HOST) else { return Notice::Unseen };
    if entry.band == AwarenessBand::Alerted {
        return Notice::Noticed;
    }
    let recent = entry.last_contact.is_some_and(|c| now.saturating_sub(c) <= window_ticks);
    match (recent, concerned) {
        (false, _) => Notice::Unseen,
        (true, true) => Notice::Avoided,
        (true, false) => Notice::Noticed,
    }
}

/// The Sneak use timer (`mSneakSkillTimer`, module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SneakClock {
    pub timer_s: f32,
}

impl SneakClock {
    /// One tick of `dt_s`; `notice` is the strongest observer's [`Notice`]. Whether a use is earned.
    pub fn step(&mut self, sneaking: bool, notice: Notice, dt_s: f32, delay_s: f32) -> bool {
        if !sneaking {
            self.timer_s = 0.0;
            return false;
        }
        self.timer_s = if notice == Notice::Noticed { 0.0 } else { self.timer_s + dt_s };
        if notice == Notice::Avoided && self.timer_s > delay_s {
            self.timer_s -= delay_s;
            return true;
        }
        if notice != Notice::Avoided {
            self.timer_s = self.timer_s.min(delay_s);
        }
        false
    }
}

/// A GMST record as a number, else `fallback`.
#[allow(clippy::cast_precision_loss)] // an integer GMST
fn gmst(records: Option<&DefenseRecords>, name: &str, fallback: f32) -> f32 {
    match records.and_then(|r| r.db().get::<GameSetting>(&RecordId::new(name))).map(|g| &g.value) {
        Some(GameSettingValue::Float(v)) => *v,
        Some(GameSettingValue::Integer(v)) => *v as f32,
        _ => fallback,
    }
}

/// What the observers together made of the sneaking player: the Sneak skill's [`Notice`] and the sneak eye.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Watched {
    notice: Notice,
    exposure: Exposure,
    /// How aware the most aware is, 0 to 1.
    level: f32,
}

impl Watched {
    const NOBODY: Self = Self { notice: Notice::Unseen, exposure: Exposure::Hidden, level: 0.0 };

    /// With one observer more: the worst of them counts. Who is not `near` means nothing to the skill; the eye shows
    /// what they know all the same.
    fn and(self, meter: &AwarenessMeter, notice: Notice, near: bool) -> Self {
        let (band, level) = meter.get(HOST).map_or((AwarenessBand::Unaware, 0.0), |e| (e.band, e.level));
        // The eye never says hidden to somebody the skill calls noticed: an unconcerned onlooker's meter stays low.
        let exposure = if notice == Notice::Noticed { Exposure::Detected } else { band.exposure() };
        let notice = if near { notice } else { Notice::Unseen };
        Self { notice: self.notice.max(notice), exposure: self.exposure.max(exposure), level: self.level.max(level) }
    }

    fn eye(self) -> StealthEye {
        let state = match self.exposure {
            Exposure::Hidden => EyeState::Shut,
            Exposure::Caution => EyeState::Half,
            Exposure::Searched => EyeState::Searched,
            Exposure::Detected => EyeState::Open,
        };
        StealthEye { state, level: self.level }
    }
}

/// The world the observers live in.
#[derive(bevy_ecs::system::SystemParam)]
struct Observers<'w, 's> {
    clock: Option<Res<'w, AiPerceptClock>>,
    perception: Option<Res<'w, AiPerceptionSettings>>,
    hostilities: Option<Res<'w, AiHostilities>>,
    directives: Option<Res<'w, AiDirectives>>,
    #[allow(clippy::type_complexity)]
    actors: Query<'w, 's, (&'static AiActor, &'static AiAwareness, AiBody, Has<perception::AiWatchful>, Option<&'static perception::AiSeeks>), (Without<Dormant>, Without<Dead>)>,
}

impl Observers<'_, '_> {
    /// Everybody who counts, on the player at `at`; `range_m` is how far away one can still be for the skill.
    fn watch(&self, at: WorldPos, concerning: bool, contact_window_s: f32, range_m: f32) -> Watched {
        let Some(c) = self.clock.as_deref() else { return Watched::NOBODY };
        let period = self.perception.as_deref().map_or(1, |s| s.budget.sight_period_ticks(c.tick_s));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a short window in ticks
        let window = ((contact_window_s / c.tick_s.max(f32::EPSILON)).ceil() as u64).max(2 * u64::from(period.max(1)));
        self.actors
            .iter()
            .filter(|(actor, ..)| !crate::screen_edges::is_ally(self.directives.as_deref(), self.hostilities.as_deref(), actor.0))
            .fold(Watched::NOBODY, |all, (actor, meter, body, watchful, sought)| {
                let near = body::loco(body).position.delta_f32(at).length() <= range_m;
                let hostile = self.hostilities.as_ref().is_some_and(|h| h.hostile(actor.0, HOST)) || perception::seeks(sought, HOST);
                let notice = observer_notice(&meter.0, perception::concerned(watchful, concerning, hostile), c.tick, window);
                all.and(&meter.0, notice, near)
            })
    }
}

type Sneaker<'a> = (&'a ActionBody, &'a ActionCharacter, Option<&'a CombatSheet>, Has<perception::AiConcerning>, Has<sf_death_bevy::Dead>);

/// The host player's sneaking each fixed tick into [`SneakClock`] and the Sneak use (module docs), and what the
/// observers know of it into the HUD's sneak eye while that is on.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn sneak_uses(
    time: Res<Time<Fixed>>,
    settings: Res<SneakUseSettings>,
    records: Option<Res<DefenseRecords>>,
    observers: Observers,
    bodies: Query<Sneaker, With<PlayerBody>>,
    (eye_settings, mut eye): (Option<Res<StealthEyeSettings>>, Option<ResMut<StealthEyeView>>),
    mut clock: Local<SneakClock>,
    mut sheets: SheetOps,
) {
    let mut show = |now: Option<StealthEye>| {
        if let Some(eye) = eye.as_mut() {
            eye.set_if_neq(StealthEyeView(now.filter(|_| eye_settings.as_ref().is_some_and(|s| s.enabled))));
        }
    };
    let Some((body, character, link, concerning, dead)) = bodies.iter().next() else { return show(None) };
    let sneaking = character.output.intent.gait == Gait::Sneak && !matches!(body.loco.mode, MoverMode::Swim { .. });
    let watched = if sneaking {
        #[allow(clippy::cast_possible_truncation)] // a distance
        let range_m = (f64::from(gmst(records.as_deref(), "fSneakUseDist", SNEAK_USE_DIST)) * mw_world::convert::UNIT_METERS_F64) as f32;
        observers.watch(body.loco.position, concerning, settings.contact_window_s, range_m)
    } else {
        Watched::NOBODY
    };
    show((sneaking && !dead).then(|| watched.eye()));
    let delay = gmst(records.as_deref(), "fSneakUseDelay", SNEAK_USE_DELAY);
    if clock.step(sneaking, watched.notice, time.delta_secs(), delay)
        && let Some(link) = link
        && let Some(op) = sheets.table().and_then(|t| use_op(t, "sneak", kind::AVOID_NOTICE))
    {
        sheets.apply(link.owner, CauseKind::Rules, |_| vec![op]);
    }
}

/// Registers the tunables and the use source (after the AI's sight, which updates the meters).
pub(crate) fn add(app: &mut App) {
    add_settings(app);
    app.add_systems(FixedUpdate, sneak_uses.after(AiPerceptionSystems::Sight).run_if(resource_exists::<Time<Fixed>>));
}

fn add_settings(app: &mut App) {
    app.init_resource::<SneakUseSettings>().register_tunables(TUNABLES);
    let _ = app.add_tunable(&CONTACT_WINDOW_S).bind_resource(|s: &mut SneakUseSettings, v| s.contact_window_s = v);
}

#[cfg(test)]
#[path = "tests_sneak_use.rs"]
mod tests;
