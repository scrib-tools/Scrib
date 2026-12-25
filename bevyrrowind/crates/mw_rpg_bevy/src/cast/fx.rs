//! The particles of a spell (superfargoth `docs/specs/particles.md` "Who asks"): a cast at the hand, a trail behind the bolt, a burst
//! where it strikes, a hit on whoever the spell takes hold of. Which effect: the `sf.fx.spell` record of the magic effect
//! (`base/records/spell_fx.ron`), read from the live records at every request; the tint is the magic effect's colour. The first
//! entry speaks for the cast, the trail and the burst, as it does for the cast's sound and the bolt's model.
//!
//! - **Cast**: when a cast goes off or fizzles, not when it is refused. `OpenMW` ca5e2576 plays it before it rolls
//!   (`mwmechanics/character.cpp:1590`; the roll: `spellcasting.cpp:343-363`). From the right hand of a drawn rig, else from where a
//!   bolt leaves, at the body's front.
//! - **Trail**: follows the bolt's look ([`super::bolt_look`]), model or ball, and ends with it.
//! - **Burst**: only where a body or the world is struck. Of the size the area reaches, m; without an area (or under 1 m) as its
//!   file says.
//!   What strikes a whole shape at once ([`fields`]) bursts all through it.
//! - **Hit**: at the middle of the body, once per effect and tick, for what was cast ([`is_cast`]): no potion, no ability.
//!
//! Presentation only: it asks (`sf_fx::FxRequest`) and nothing reads it back. It asks while `fx.spells.enabled` is on
//! (off in the game), drawn while `fx.enabled` is too.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_color::{LinearRgba, Srgba};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::SystemParam;
use bevy_math::Vec3;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::avatar::PlayerFeed;
use mw_player_bevy::grip::{HAND_R, hand_joint};
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_combat::field::balls;
use sf_combat::projectile::End;
use sf_combat_bevy::CombatSystems;
use sf_combat_bevy::projectile::{FieldStruck, ProjectileEnded};
use sf_controller::forward;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{CastFailReason, EffectEntry, EffectEvent, EffectKey, SourceClass};
use sf_effects_bevy::{EffectIndex, EffectMessage, SourceTableRes};
use sf_fx::{FX_SPELLS, FxPlace, FxRequest, PlayFx, SpellFx, SpellPart};
use sf_records::RecordId;
use sf_shots_bevy::look::{FlightLook, NewLooks};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::rest::when;
use sf_world_bevy::{ActiveWorldspace, WorldPosOf};

use super::bolt_look::{BoltLook, NO_COLOUR, colour};
use super::bolts::{BoltSettings, BoltsInFlight, land, land_fields};
use crate::effects::MwEffectsRes;
use crate::stats::MwStats;
use crate::worn::Enchantments;

/// Bound live from `fx.spells.enabled`.
#[derive(Resource)]
struct SpellsShow(bool);

/// Fixed tick: what asks, while spells may.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
struct Shows;

/// Registers the requests ([`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    app.insert_resource(SpellsShow(FX_SPELLS.default_value()));
    let _ = app.add_tunable(&FX_SPELLS).bind_resource(|s: &mut SpellsShow, v| s.0 = v);
    app.add_message::<FxRequest>()
        .configure_sets(FixedUpdate, Shows.run_if(|on: Res<SpellsShow>| on.0))
        .add_systems(FixedUpdate, cast_and_hit.in_set(Shows).in_set(super::HearsEffects))
        .add_systems(FixedUpdate, trail.in_set(Shows).after(NewLooks))
        .add_systems(FixedUpdate, burst.in_set(Shows).after(CombatSystems::Delivery).before(land).run_if(when(on_message::<ProjectileEnded>)))
        .add_systems(FixedUpdate, fields.in_set(Shows).after(CombatSystems::Delivery).before(land_fields).run_if(when(on_message::<FieldStruck>)));
}

/// What was cast at someone, by hand or from an item, and not drunk, worn or born with.
const fn is_cast(class: SourceClass) -> bool {
    matches!(class, SourceClass::Cast | SourceClass::Power | SourceClass::ItemCast)
}

/// Asks for the effects of a magic effect.
#[derive(SystemParam)]
struct Asks<'w> {
    live: Option<Res<'w, LiveRecords>>,
    stats: Option<Res<'w, MwStats>>,
    fx: Option<Res<'w, MwEffectsRes>>,
    out: MessageWriter<'w, FxRequest>,
}

impl Asks<'_> {
    /// The effect `magic` plays at `part`, in its colour.
    fn of(&self, magic: &EffectKey, part: SpellPart, at: FxPlace) -> Option<PlayFx> {
        let db = self.live.as_ref().map(|l| &l.0).or_else(|| self.stats.as_ref().map(|s| &s.db))?;
        let id = SpellFx::effect(db, &RecordId::new(magic.as_str()), part)?;
        let [r, g, b] = colour(self.fx.as_ref().map(|f| &*f.0), magic).unwrap_or(NO_COLOUR);
        let tint = LinearRgba::from(Srgba::rgb(r, g, b));
        Some(PlayFx { tint: Vec3::new(tint.red, tint.green, tint.blue), ..PlayFx::new(id.clone(), at) })
    }
}

/// Where somebody stands in the world the eye is in.
struct Stands {
    feet: WorldPos,
    height: f32,
    radius: f32,
    /// The way they look, unit.
    looks: Vec3,
    hand: Option<WorldPos>,
}

type Body = (Option<&'static Mover>, Option<(&'static ActionBody, &'static ActionCharacter)>, Option<&'static ActorSpace>, Option<&'static PlayerFeed>);

#[derive(SystemParam)]
struct Bodies<'w, 's> {
    index: Option<Res<'w, EffectIndex>>,
    active: Option<Res<'w, ActiveWorldspace>>,
    player: Query<'w, 's, Entity, With<PlayerBody>>,
    here: Query<'w, 's, Body>,
    rigs: Query<'w, 's, (&'static Animator, &'static SkeletonBinding)>,
    places: WorldPosOf<'w, 's>,
}

impl Bodies<'_, '_> {
    /// `None`: no body, or one in another worldspace.
    fn of(&self, who: StatOwner) -> Option<Stands> {
        let entity = match who {
            // The player's effects live on its character sheet, not on its body.
            StatOwner::Player(_) => self.player.iter().next()?,
            StatOwner::Actor(_) => self.index.as_ref()?.get(who)?,
        };
        let (mover, action, space, avatar) = self.here.get(entity).ok()?;
        let active = self.active.as_ref().and_then(|a| a.0.as_ref());
        if space.is_some_and(|s| active.is_some_and(|a| s.0 != *a)) {
            return None;
        }
        let (feet, params, looks) = if let Some((action, character)) = action {
            let view = character.command.view;
            let (sin, cos) = view.pitch.sin_cos();
            (action.loco.position, &action.params, forward(view.yaw) * cos + Vec3::Y * sin)
        } else {
            let m = mover?;
            (m.loco.position, &m.params, forward(m.loco.motion.yaw))
        };
        let hand = avatar.and_then(|f| f.animator).and_then(|e| self.rigs.get(e).ok()).and_then(|(a, joints)| self.places.get(*joints.joints.get(hand_joint(a, HAND_R)?)?));
        Some(Stands { feet, height: params.height, radius: params.radius, looks, hand })
    }
}

/// The cast at the caster's hand and the hit on whoever took it, from this tick's outcomes (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn cast_and_hit(
    mut events: MessageReader<EffectMessage>,
    sources: Option<Res<SourceTableRes>>,
    items: Option<Res<Enchantments>>,
    bolts: Res<BoltSettings>,
    bodies: Bodies,
    mut asks: Asks,
) {
    let cast = |caster, first: Option<&EffectEntry>, asks: &Asks| {
        let (first, body) = first.zip(bodies.of(caster))?;
        let front = Vec3::new(body.looks.x, 0.0, body.looks.z).normalize_or_zero() * body.radius;
        let at = body.hand.unwrap_or_else(|| body.feet.offset(Vec3::Y * (body.height * bolts.height_frac) + front));
        Some(PlayFx { dir: body.looks, ..asks.of(&first.effect, SpellPart::Cast, FxPlace::World(at))? })
    };
    let mut hits = BTreeSet::new();
    for EffectMessage(event) in events.read() {
        let play = match event {
            EffectEvent::CastSucceeded { caster, source, .. } | EffectEvent::CastFailed { caster, source, reason: CastFailReason::Fizzle, .. } => {
                cast(*caster, sources.as_ref().and_then(|s| s.0.get(source)?.effects.first()), &asks)
            }
            EffectEvent::ItemUsed { user, source, .. } => cast(*user, items.as_ref().and_then(|t| t.0.get(source)?.source.effects.first()), &asks),
            EffectEvent::Applied { target, effect, class, caster: Some(_), .. } if is_cast(*class) => bodies.of(*target).and_then(|body| {
                let play = asks.of(effect, SpellPart::Hit, FxPlace::World(body.feet.offset(Vec3::Y * (body.height * 0.5))))?;
                // A spell of three entries that look alike is one picture.
                hits.insert((*target, play.effect.clone())).then_some(play)
            }),
            _ => None,
        };
        if let Some(play) = play {
            asks.out.write(play.into());
        }
    }
}

/// A trail behind every bolt that is first seen.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn trail(looks: Query<(Entity, &FlightLook), Added<BoltLook>>, flights: Res<BoltsInFlight>, mut asks: Asks) {
    for (entity, look) in &looks {
        let Some(first) = flights.get(look.token).and_then(|d| d.entries.first()) else { continue };
        if let Some(play) = asks.of(&first.effect, SpellPart::Trail, FxPlace::Follow { entity, offset: Vec3::ZERO }) {
            asks.out.write(play.into());
        }
    }
}

/// A burst where a bolt struck, before [`land`] forgets what it carried.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn burst(mut ended: MessageReader<ProjectileEnded>, flights: Res<BoltsInFlight>, mut asks: Asks) {
    for ProjectileEnded { ended, .. } in ended.read() {
        if !matches!(ended.end, End::Character(_) | End::World) {
            continue;
        }
        let Some(first) = flights.get(ended.token).and_then(|d| d.entries.first()) else { continue };
        if let Some(play) = asks.of(&first.effect, SpellPart::Burst, FxPlace::World(ended.at)) {
            asks.out.write(PlayFx { dir: ended.normal, size: ended.burst_m.max(1.0), ..play }.into());
        }
    }
}

/// A burst in every ball of what struck at once, before [`land_fields`] forgets what it carried.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn fields(settings: Res<BoltSettings>, mut struck: MessageReader<FieldStruck>, flights: Res<BoltsInFlight>, mut asks: Asks) {
    for f in struck.read() {
        let Some((went, first)) = f.went.as_ref().zip(flights.get(f.token).and_then(|d| d.entries.first())) else { continue };
        for (at, radius) in balls(&f.strike, went, settings.field_ball_m) {
            if let Some(play) = asks.of(&first.effect, SpellPart::Burst, FxPlace::World(at)) {
                asks.out.write(PlayFx { dir: f.strike.dir, size: radius, ..play }.into());
            }
        }
    }
}
