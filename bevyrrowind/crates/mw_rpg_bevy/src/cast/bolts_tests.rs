//! Target spells end to end, headless: the readied cast's release sends a bolt from the player's body, which lands on whom
//! it reaches, and on nobody else. The rig is [`super::tests`]'s with the projectile shell over a made-up wall.

#![allow(clippy::float_cmp)]

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::ReadiedCast;
use mw_walkers_bevy::physics::Dead;
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey, TagId};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_combat::projectile::{Impacts, Launch, PROJECTILE_KIND, ProjectileSpec};
use sf_combat_bevy::projectile::{LaunchProjectile, ProjectileTokens, Projectiles, SfProjectilePlugin};
use sf_combat_bevy::{CastCue, CastMoment, CombatSystems};
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery, SurfaceId, forward};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_effects_bevy::{EffectCommand, Effects};
use sf_records::{RecordDb, RecordFormat, RecordId};
use sf_rpg::PlayerId;
use sf_stats_bevy::StatSystems;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::{Location, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, TravelArrived};

use super::CastRequest;
use super::bolts::{BoltSettings, BoltsInFlight, DEFAULT_BOLT};
use super::readied::Readied;
use super::tests::{HERO, app, learn, player, stat};
use crate::effects::test_records::{MIXED_SPELL, TARGET_SPELL};

/// How far off the rat stands, m: 0.7 s at Morrowind's 1000 units (14.3 m) a second.
const RANGE_M: f32 = 10.0;
/// Longer than the test record's `life_s`, in ticks.
pub(super) const A_WHOLE_FLIGHT: usize = 150;

/// The world: a wall across `z`, if any.
#[derive(Resource, Default)]
pub(super) struct Wall(pub(super) Option<f32>);

impl GroundProbe for Wall {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin).z;
            *o = self.0.map(|z| z - from).filter(|d| (0.0..=q.max).contains(d)).map(|d| GroundHit::new(q.origin.offset(q.dir * d), Vec3::NEG_Z, d, SurfaceId::default()));
        }
    }
}

pub(super) struct Rig {
    pub(super) app: App,
    pub(super) hero: Entity,
    pub(super) body: Entity,
    pub(super) rat: Entity,
}

pub(super) fn at(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

pub(super) fn space(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

/// The switch, as the console sets it (`magic.bolt.enabled`).
pub(super) fn switch(app: &mut App, on: bool) {
    if !app.is_plugin_added::<TunablesPlugin>() {
        app.add_plugins(TunablesPlugin);
    }
    app.world_mut().write_message(SetTunable::new("magic.bolt.enabled", on.to_string(), SetBy::Console));
    app.update();
}

impl Rig {
    /// The player at the origin facing +Z with `spell` alone in the book, and a rat minding its own business (a mover,
    /// no fighter) at `rat`.
    pub(super) fn new(spell: &str, rat: Vec3) -> Self {
        Self::over::<Wall>(spell, rat)
    }

    /// [`Self::new`] in the world of the probe `G`.
    pub(super) fn over<G: GroundProbe + Resource + Default>(spell: &str, rat: Vec3) -> Self {
        let mut app = app();
        switch(&mut app, true);
        app.add_plugins(SfProjectilePlugin::<G>::default()).init_resource::<G>().insert_resource(ActiveWorldspace(Some(space("here"))));
        // The game's order of the layers (`mw_player_bevy::vitals`): a cycle with the bolts' systems would panic here.
        app.configure_sets(FixedUpdate, (StatSystems::Apply.before(CombatSystems::Stats), StatSystems::Combat.after(CombatSystems::Step)));
        let hero = player(&mut app);
        let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let stand = Locomotion::new(WorldPos::ORIGIN, 0.0);
        let body = app.world_mut().spawn((PlayerBody, character, ActionBody::new(stand, MoverParams::default(), WorldPos::ORIGIN))).id();
        let mover = Mover::new(at(rat), 0.0, MoverParams::default(), WorldPos::ORIGIN);
        let rat = app.world_mut().spawn((Character::record("CREA", RecordId::new("rat")), mover)).id();
        app.update();
        let forget: Vec<EffectOp> = app.world().get::<Effects>(hero).unwrap().book.known().iter().map(|id| EffectOp::Forget { source: id.clone() }).collect();
        app.world_mut().write_message(EffectCommand::new(HERO, forget));
        app.update();
        learn(&mut app, spell);
        let mut rig = Self { app, hero, body, rat };
        rig.ticks(3);
        rig
    }

    pub(super) fn ahead(spell: &str) -> Self {
        Self::new(spell, forward(0.0) * RANGE_M)
    }

    pub(super) fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    /// The cast move from its start to its release; the bolt is in the air after it.
    pub(super) fn cast(&mut self) {
        for at in [CastMoment::Start, CastMoment::Release] {
            self.app.world_mut().write_message(CastCue { who: self.body, at });
            self.ticks(3);
        }
    }

    /// How many spells work on `who`.
    fn on(&self, who: Entity) -> usize {
        self.app.world().get::<Effects>(who).unwrap().active.sources().len()
    }

    /// Bolts in the air, by the shell and by what they will land: the two never differ.
    pub(super) fn flying(&self) -> usize {
        let (bolts, shell) = (self.app.world().resource::<BoltsInFlight>().len(), self.app.world().resource::<Projectiles>().0.iter().count());
        assert_eq!(bolts, shell, "a token without a flight, or a flight without one");
        bolts
    }

    /// Ticks after the cast until the rat has it.
    fn ticks_to_land(&mut self) -> usize {
        self.cast();
        (0..A_WHOLE_FLIGHT).find(|_| {
            self.ticks(1);
            self.on(self.rat) > 0
        }).expect("it lands")
    }
}

#[test]
fn the_readied_target_spell_flies_and_lands_on_a_bystander() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    let magicka = stat(&rig.app, rig.hero, "magicka").1;
    rig.cast();
    assert_eq!((rig.flying(), rig.on(rig.rat)), (1, 0), "in the air, not landed on the tick it is cast");
    assert_eq!(stat(&rig.app, rig.hero, "magicka").1, magicka - 5.0, "paid at the release");
    rig.ticks(20);
    assert_eq!((rig.flying(), rig.on(rig.rat)), (1, 0), "a third of a second later it is still on its way");
    rig.ticks(40);
    assert_eq!((rig.flying(), rig.on(rig.rat)), (0, 1));
    let fx = rig.app.world().get::<Effects>(rig.rat).unwrap();
    assert_eq!((&fx.active.sources()[0].source.record, fx.active.sources()[0].caster), (&RecordId::new(TARGET_SPELL), Some(HERO)));
    assert_eq!(stat(&rig.app, rig.rat, "strength").0, 10.0, "20 drained by 10");
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((rig.on(rig.rat), rig.on(rig.hero)), (1, 0), "once, and not on the caster");
}

#[test]
fn it_lands_on_an_action_body_too_and_flies_where_the_caster_looks() {
    let mut rig = Rig::new(TARGET_SPELL, forward(1.0) * 6.0 + Vec3::Y * 4.0);
    rig.cast();
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!(rig.on(rig.rat), 0, "looks straight ahead: over there nothing lands");
    // Promoted by a fight: an action body in place of the mover, without a `Combatant` still.
    let mover = rig.app.world_mut().entity_mut(rig.rat).take::<Mover>().unwrap();
    let character = ActionCharacter::new(CharacterId(7), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    rig.app.world_mut().entity_mut(rig.rat).insert((character, ActionBody::new(mover.loco, mover.params, WorldPos::ORIGIN)));
    let mut caster = rig.app.world_mut().get_mut::<ActionCharacter>(rig.body).unwrap();
    (caster.command.view.yaw, caster.command.view.pitch) = (1.0, (3.5f32 / 6.0).atan());
    rig.ticks_to_land();
}

#[test]
fn a_miss_a_wall_and_a_corpse_take_nothing() {
    let mut miss = Rig::new(TARGET_SPELL, Vec3::new(2.0, 0.0, RANGE_M));
    let mut wall = Rig::ahead(TARGET_SPELL);
    wall.app.insert_resource(Wall(Some(RANGE_M / 2.0)));
    let mut corpse = Rig::ahead(TARGET_SPELL);
    corpse.app.world_mut().entity_mut(corpse.rat).insert(Dead);
    for (what, rig) in [("miss", &mut miss), ("wall", &mut wall), ("corpse", &mut corpse)] {
        rig.cast();
        assert_eq!(rig.flying(), 1, "{what}");
        rig.ticks(A_WHOLE_FLIGHT);
        assert_eq!((rig.flying(), rig.on(rig.rat), rig.on(rig.hero)), (0, 0, 0), "{what}");
    }
}

#[test]
fn only_who_is_in_the_active_worldspace_is_hit() {
    for (of, lands) in [("elsewhere", 0), ("here", 1)] {
        for fighter in [false, true] {
            let mut rig = Rig::ahead(TARGET_SPELL);
            rig.app.world_mut().entity_mut(rig.rat).insert(ActorSpace(space(of)));
            if fighter {
                let mover = rig.app.world_mut().entity_mut(rig.rat).take::<Mover>().unwrap();
                let character = ActionCharacter::new(CharacterId(7), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
                rig.app.world_mut().entity_mut(rig.rat).insert((character, ActionBody::new(mover.loco, mover.params, WorldPos::ORIGIN)));
            }
            rig.cast();
            rig.ticks(A_WHOLE_FLIGHT);
            assert_eq!((rig.on(rig.rat), rig.flying()), (lands, 0), "{of}, fighter {fighter}");
        }
    }
}

#[test]
fn a_door_a_load_in_the_same_place_and_another_worldspace_clear_the_flight() {
    type Clear<'a> = (&'a str, &'a dyn Fn(&mut Rig));
    let arrive = |rig: &mut Rig, reload| {
        let to = Location::new(space("here"), WorldPos::ORIGIN);
        rig.app.world_mut().write_message(TravelArrived { traveler: rig.body, to, rotation: bevy_math::Quat::IDENTITY, reload });
    };
    let clears: [Clear; 3] = [
        ("a door", &|rig| arrive(rig, false)),
        ("a load", &|rig| arrive(rig, true)),
        ("another worldspace", &|rig| rig.app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(space("there"))),
    ];
    for (what, clear) in clears {
        let mut rig = Rig::ahead(TARGET_SPELL);
        rig.cast();
        rig.ticks(5);
        assert_eq!(rig.flying(), 1, "{what}");
        clear(&mut rig);
        rig.ticks(1);
        assert_eq!(rig.flying(), 0, "{what}: gone on the next tick");
        rig.ticks(A_WHOLE_FLIGHT);
        assert_eq!(rig.on(rig.rat), 0, "{what}");
        // One clear ends one tick's flights, not those after it.
        rig.ticks_to_land();
    }
}

/// `TravelArrived` comes from `Update`. A slow frame (several fixed ticks) reads it once, a fast one (no tick at all) keeps it.
#[test]
fn an_arrival_is_neither_lost_nor_read_twice_between_frames_and_ticks() {
    use bevy_time::TimeUpdateStrategy;
    use std::time::Duration;
    let mut rig = Rig::ahead(TARGET_SPELL);
    rig.cast();
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(100)));
    let to = Location::new(space("here"), WorldPos::ORIGIN);
    rig.app.world_mut().write_message(TravelArrived { traveler: rig.body, to, rotation: bevy_math::Quat::IDENTITY, reload: true });
    rig.ticks(20);
    assert_eq!(rig.flying(), 1, "20 frames in 2 ms: no tick yet");
    rig.ticks(200);
    assert_eq!(rig.flying(), 0, "the first tick reads it");

    // Three ticks a frame: the bolt cast after the arrival stays.
    rig.app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    rig.ticks(3);
    for at in [CastMoment::Start, CastMoment::Release] {
        rig.app.world_mut().write_message(CastCue { who: rig.body, at });
        rig.ticks(1);
    }
    rig.ticks(1);
    assert_eq!(rig.flying(), 1);
}

#[test]
fn a_spell_of_self_and_target_entries_lands_each_part_once() {
    let mut rig = Rig::ahead(MIXED_SPELL);
    let strength = stat(&rig.app, rig.hero, "strength").0;
    rig.cast();
    assert_eq!(stat(&rig.app, rig.hero, "strength").0, strength + 10.0, "the self part at the release");
    assert_eq!((rig.flying(), rig.on(rig.rat)), (1, 0));
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((rig.on(rig.hero), rig.on(rig.rat), rig.flying()), (1, 1, 0));
    assert_eq!((stat(&rig.app, rig.hero, "strength").0, stat(&rig.app, rig.rat, "strength").0), (strength + 10.0, 10.0));
}

/// Two bolts in the air at once each keep their own delivery.
#[test]
fn two_bolts_in_the_air_land_both() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    rig.cast();
    rig.cast();
    assert_eq!(rig.flying(), 2);
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!(rig.flying(), 0);
    assert!(rig.on(rig.rat) >= 1);
}

/// Something else's projectile (an arrow, one day) ahead of the bolt: it hits the same rat first and lands no spell, and the
/// bolt behind it still does.
#[test]
fn another_launchers_flight_lands_no_spell() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    let spec = ProjectileSpec { radius: 0.1, speed: (0.0, 0.0), gravity_scale: 0.0, drag: 0.0, life_s: 5.0, owner_grace_s: 0.2, impact: Impacts::default() };
    let token = rig.app.world_mut().resource_mut::<ProjectileTokens>().take();
    let from = at(Vec3::new(0.0, 1.0, 1.0));
    rig.app.world_mut().write_message(LaunchProjectile(Launch { token, owner: CharacterId(1), spec, from, vel: Vec3::Z * 30.0, burst_m: 0.0 }));
    rig.cast();
    let in_the_air = |rig: &Rig| (rig.app.world().resource::<BoltsInFlight>().len(), rig.app.world().resource::<Projectiles>().0.iter().count());
    assert_eq!(in_the_air(&rig), (1, 2));
    rig.ticks(18);
    assert_eq!((in_the_air(&rig), rig.on(rig.rat)), ((1, 1), 0), "the other one ended on the rat");
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((in_the_air(&rig), rig.on(rig.rat)), ((0, 0), 1));
}

/// What the cast press would start.
fn ready(rig: &Rig) -> Option<TagId> {
    rig.app.world().get::<ReadiedCast>(rig.body).unwrap().variant
}

/// As the game ships it: the spell is not offered, and one cast past the hand (the console) is paid and dropped.
#[test]
fn off_by_default_a_target_spell_is_neither_offered_nor_flies() {
    assert!(!BoltSettings::default().enabled);
    let mut rig = Rig::ahead(TARGET_SPELL);
    switch(&mut rig.app, false);
    rig.ticks(2);
    assert_eq!((ready(&rig), &rig.app.world().resource::<Readied>().source), (None, &None));
    rig.cast();
    let magicka = stat(&rig.app, rig.hero, "magicka").1;
    rig.app.world_mut().write_message(CastRequest { player: PlayerId::HOST, source: RecordId::new(TARGET_SPELL), target: None });
    rig.ticks(3);
    assert_eq!((stat(&rig.app, rig.hero, "magicka").1, rig.flying()), (magicka - 5.0, 0));
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((rig.on(rig.rat), rig.on(rig.hero)), (0, 0));
}

/// Flipped live, each way, with a bolt in the air: it flies on and lands, its token goes, and the next one is not offered.
#[test]
fn the_switch_flips_live_and_leaks_no_token() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    assert_eq!(ready(&rig), Some(TagId::of("target")));
    rig.cast();
    switch(&mut rig.app, false);
    rig.ticks(1);
    assert_eq!((rig.flying(), ready(&rig)), (1, None));
    rig.ticks(A_WHOLE_FLIGHT);
    assert_eq!((rig.flying(), rig.on(rig.rat)), (0, 1));
    switch(&mut rig.app, true);
    rig.ticks(1);
    assert_eq!(ready(&rig), Some(TagId::of("target")));
    rig.cast();
    assert_eq!(rig.flying(), 1);

    // Off between the start of the move and its release: nothing leaves the hand.
    let mut rig = Rig::ahead(TARGET_SPELL);
    rig.app.world_mut().write_message(CastCue { who: rig.body, at: CastMoment::Start });
    rig.ticks(1);
    switch(&mut rig.app, false);
    rig.app.world_mut().write_message(CastCue { who: rig.body, at: CastMoment::Release });
    rig.ticks(3);
    assert_eq!(rig.flying(), 0);
}

/// The records as a dev build has them after `text` was saved.
fn saved(text: &str) -> LiveRecords {
    let mut db = RecordDb::new();
    db.register_serde::<ProjectileSpec>(PROJECTILE_KIND).unwrap();
    let source = db.add_source("base", &[]);
    for text in [&mw_base::GAME.text("records/projectiles.ron"), text] {
        let outcome = sf_records::apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    LiveRecords(Arc::new(db))
}

/// The shipped file has the default bolt, and saving it changes the next flight, for every spell or for one effect.
#[test]
fn a_saved_record_changes_the_next_flight() {
    let mut rig = Rig::ahead(TARGET_SPELL);
    rig.app.insert_resource(saved("[]"));
    let vanilla = rig.ticks_to_land();
    let land = |text: &str| {
        let mut rig = Rig::ahead(TARGET_SPELL);
        rig.app.insert_resource(saved(text));
        rig.ticks_to_land()
    };
    let fast = land(&format!(r#"[patch(kind: "sf.combat.projectile", id: "{DEFAULT_BOLT}", set: {{ "speed": (40.0, 40.0) }})]"#));
    assert!(fast < vanilla, "40 m/s against 14.3: {fast} and {vanilla} ticks");
    let own = r#"[define(kind: "sf.combat.projectile", id: "drainattribute", value: (radius: 0.1, speed: (8.0, 8.0), life_s: 9.0, owner_grace_s: 0.2))]"#;
    let slow = land(own);
    assert!(slow > vanilla, "the effect's own record wins: {slow} and {vanilla} ticks");

    // What is in the air keeps the values it left with.
    let mut rig = Rig::ahead(TARGET_SPELL);
    rig.cast();
    rig.app.insert_resource(saved(own));
    let left = (0..A_WHOLE_FLIGHT).find(|_| {
        rig.ticks(1);
        rig.on(rig.rat) > 0
    });
    assert_eq!(left, Some(vanilla));
}
