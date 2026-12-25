//! Spells made of words in the game (superfargoth magic.md "Casting", "Triggers"): the host's half of the casting clock.
//! Off (`magic.words.enabled`, the default until the owner passed them) they are neither offered nor cast, and nothing here runs.
//!
//! - **The press**: the cast move's start sends `Press` ([`super::readied`]); the move's own release says nothing, the
//!   spell keeps its time. While a cast is under way the press is withheld: there is one cast at a time.
//! - **Letting go** ([`let_go`]): the cast button is no longer down. It ends a hold and nothing else.
//! - **Blows** ([`report_blows`]): each one that landed may break its victim's cast, and is a `Struck` and a `Strikes` for
//!   the triggers. They count on the next tick, as what a weapon casts does.
//! - **Gone** ([`gone`]): the caster died, travelled, or the switch went off.
//! - **Aim** ([`aim`]): a touch strikes who stands in front at each release.
//! - **Told** ([`tell_broken`]): a broken cast; a refusal comes as every failed cast's.
//!
//! None of it runs without its cause: a button held, a blow, an arrival, a cast under way ([`ActiveCasts`]).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::ActionEvents;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_player_bevy::vitals::CombatSheet;
use mw_walkers_bevy::physics::Dead;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, PlayerAction};
use sf_combat::{GuardResult, Tier};
use sf_combat_bevy::{CombatSystems, HitLanded};
use sf_controller_bevy::Mover;
use sf_effects_bevy::sf_effects::{BrokenBy, CastInput, CastStep, SourceDef, SpellData, TriggerFact, When};
use sf_effects_bevy::{ActiveCasts, CastCommand, CastStepMessage, Casts, EffectIndex, EffectSystems, Effects, TriggerFactMessage, WordsEnabled};
use sf_records::{RecordDb, RecordId};
use sf_save_bevy::sections::SAVE_NAMESPACE;
use sf_stats_bevy::sf_stats::StatOwner;
use sf_stats_bevy::{StatIndex, StatSystems, StatTableRes, Stats};
use sf_ui::Localizer;
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world_bevy::TravelArrived;

use crate::character_sheet::text;
use super::readied::{CastSettings, leaves_as, say, touch_target};

/// A cast the player holds: the button has been down since its start.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Holding(bool);

pub(super) fn add(app: &mut App) {
    app.init_resource::<WordsEnabled>()
        .init_resource::<Holding>()
        .add_message::<CastCommand>()
        .add_message::<CastStepMessage>()
        .add_message::<TriggerFactMessage>()
        .add_message::<HitLanded>()
        .add_message::<TravelArrived>()
        .add_systems(Update, (let_go.run_if(holds), tell_broken.run_if(on_message::<CastStepMessage>)))
        .add_systems(FixedUpdate, (gone.run_if(may_be_gone), aim.run_if(somebody_casts)).before(EffectSystems::Commands))
        // Not on the switch: blows it left unread while off would count when it goes on.
        .add_systems(FixedUpdate, report_blows.run_if(on_message::<HitLanded>).after(CombatSystems::Apply).after(StatSystems::Apply));
}

/// A casting clock runs it, not the cast move.
#[must_use]
pub fn is_word(def: &SourceDef) -> bool {
    def.casting.is_some()
}

/// [`leaves_as`] for what is offered: a spell made of words only while they are on.
#[must_use]
pub fn offered_as(def: &SourceDef, bolts: bool, words: bool) -> Option<&'static str> {
    if words || !is_word(def) { leaves_as(def, bolts) } else { None }
}

/// The name of a spell made of words: the content's is a text key, a player's what they typed.
pub(crate) fn title(db: &RecordDb, l: Option<&Localizer>, id: &RecordId) -> Option<String> {
    let title = db.get::<SpellData>(id).map(|s| s.title.as_str()).filter(|t| !t.is_empty())?;
    Some(if id.as_str().starts_with(SAVE_NAMESPACE) { title.to_owned() } else { text(db, l, title, &[]) })
}

/// The cast button and the clock behind it.
#[derive(SystemParam)]
pub(super) struct Press<'w, 's> {
    buttons: Query<'w, 's, (&'static PlayerAction, &'static ActionEvents)>,
    holding: ResMut<'w, Holding>,
    out: MessageWriter<'w, CastCommand>,
}

impl Press<'_, '_> {
    fn down(&self) -> bool {
        self.buttons.iter().any(|(a, e)| *a == PlayerAction::Button(ActionClass::Cast) && e.intersects(ActionEvents::FIRE | ActionEvents::ONGOING))
    }

    fn send(&mut self, input: CastInput, target: Option<StatOwner>) {
        self.out.write(CastCommand { caster: StatOwner::Player(HOST_KEY), input, target });
    }

    /// The player casts `source`; let go before the move began, it is a tap.
    pub(super) fn press(&mut self, source: RecordId, target: Option<StatOwner>) {
        self.send(CastInput::Press(source), target);
        self.holding.0 = self.down();
        if !self.holding.0 {
            self.send(CastInput::LetGo, None);
        }
    }

    /// The cast move was knocked out of the player's hands.
    pub(super) fn staggered(&mut self) {
        self.send(CastInput::Harmed { staggered: true, guarded: false }, None);
    }
}

fn holds(holding: Res<Holding>) -> bool {
    holding.0
}

fn let_go(mut press: Press) {
    if press.holding.0 && !press.down() {
        press.holding.0 = false;
        press.send(CastInput::LetGo, None);
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn report_blows(
    on: Res<WordsEnabled>,
    mut hits: MessageReader<HitLanded>,
    fighters: Query<(&CombatSheet, Option<&ActionBody>)>,
    index: Res<EffectIndex>,
    casts: Query<&Casts>,
    mut harm: MessageWriter<CastCommand>,
    mut facts: MessageWriter<TriggerFactMessage>,
) {
    if !on.0 {
        hits.clear();
        return;
    }
    for hit in hits.read() {
        let (Ok((attacker, from)), Ok((victim, to))) = (fighters.get(hit.attacker), fighters.get(hit.defender)) else { continue };
        let (attacker, victim) = (attacker.owner, victim.owner);
        if index.get(victim).and_then(|e| casts.get(e).ok()).is_some_and(|c| c.clock.is_some()) {
            let input = CastInput::Harmed { staggered: hit.tier > Tier::Additive, guarded: hit.guard != GuardResult::Unguarded };
            harm.write(CastCommand { caster: victim, input, target: None });
        }
        let distance_m = from.zip(to).map(|(a, b)| a.loco.position.delta_f32(b.loco.position).length());
        for (on, carrier, other) in [(When::Struck, victim, attacker), (When::Strikes, attacker, victim)] {
            let fact = TriggerFact { on, carrier, other: Some(other), source: None, amount: Some(hit.damage.total()), distance_m, depth: 0 };
            facts.write(TriggerFactMessage(fact));
        }
    }
}

fn somebody_casts(active: Res<ActiveCasts>) -> bool {
    !active.is_empty()
}

/// It reads the arrivals first, always: one it left unread would break a cast that starts later.
fn may_be_gone(mut arrived: MessageReader<TravelArrived>, active: Res<ActiveCasts>) -> bool {
    let arrival = arrived.read().count() > 0;
    arrival || !active.is_empty()
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn gone(
    on: Res<WordsEnabled>,
    mut arrived: MessageReader<TravelArrived>,
    active: Res<ActiveCasts>,
    casters: Query<(&Effects, &Casts)>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    mut out: MessageWriter<CastCommand>,
) {
    let elsewhere = arrived.read().count() > 0 || !on.0;
    for (fx, _) in active.iter().filter_map(|(_, e)| casters.get(e).ok()).filter(|(_, c)| c.clock.is_some()) {
        if elsewhere || super::is_dead(fx.owner, table.as_deref(), index.as_deref(), &sheets) {
            out.write(CastCommand { caster: fx.owner, input: CastInput::Gone, target: None });
        }
    }
}

/// Whoever a touch may land on, and where it stands.
type Bystander = (&'static Stats, Option<&'static Mover>, Option<&'static ActionBody>);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn aim(
    settings: Res<CastSettings>,
    index: Res<EffectIndex>,
    mut casts: Query<&mut Casts>,
    players: Query<&ActionBody, With<PlayerBody>>,
    others: Query<Bystander, (Without<PlayerBody>, Without<Dead>)>,
) {
    let Some(mut casts) = index.get(StatOwner::Player(HOST_KEY)).and_then(|e| casts.get_mut(e).ok()).filter(|c| c.clock.is_some()) else { return };
    let Some(body) = players.iter().next() else { return };
    let near = others.iter().filter_map(|(s, mover, fighter)| {
        let at = fighter.map(|b| b.loco.position).or_else(|| mover.map(|m| m.loco.position))?;
        Some((s.owner, body.loco.position.delta_f32(at)))
    });
    casts.contact = touch_target(bevy_math::Vec3::ZERO, body.loco.motion.yaw, &settings, near);
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_broken(mut steps: MessageReader<CastStepMessage>, localizer: Option<Res<UiLocalizer>>, mut toasts: Option<ResMut<Toasts>>) {
    for step in steps.read().filter(|s| s.caster == StatOwner::Player(HOST_KEY)) {
        let CastStep::Broke(by) = step.step else { continue };
        bevy_log::info!("cast: {} is broken: {by:?}", step.source);
        let key = match by {
            BrokenBy::Harm => "spell-failed",
            BrokenBy::Silence => "spell-silenced",
            BrokenBy::Gone => continue,
        };
        if let Some(toasts) = toasts.as_mut() {
            toasts.push(say(localizer.as_deref(), key, None));
        }
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
