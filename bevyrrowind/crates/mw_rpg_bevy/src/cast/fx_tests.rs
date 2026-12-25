//! What a spell asks to be drawn, headless, on the rig of [`super::bolt_look_tests`] with made-up `sf.fx.spell` records: which effect,
//! where, how often. Nothing is drawn here.

use std::sync::Arc;

use bevy_app::Last;
use bevy_ecs::prelude::*;
use bevy_color::{LinearRgba, Srgba};
use bevy_math::Vec3;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_combat_bevy::projectile::ClearProjectiles;
use sf_controller::{MoverParams, forward};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{CastFailReason, CastModel, CastPlan, CastQuery, EffectOp, EffectRules, InstanceFlags, RollSeed, SourceClass};
use sf_effects_bevy::{EffectCommand, EffectRulesRes, Effects, SourceTableRes};
use sf_fx::{FxPlace, FxRequest, PlayFx, SpellFx};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use super::bolt_look::BoltLook;
use super::bolt_look_tests::{COMET, Look};
use super::bolts_tests::{A_WHOLE_FLIGHT, Rig};
use super::tests::HERO;
use crate::effects::test_records::{BURST_SPELL, TARGET_SPELL};

const DEFAULTS: &str = r#"[define(kind: "sf.fx.spell", id: "default", value: (cast: "a_cast", trail: "a_trail", burst: "a_burst", hit: "a_hit"))]"#;
/// The side of the road: whoever stands here is not hit.
const ASIDE: Vec3 = Vec3::new(30.0, 0.0, 0.0);

/// Everything asked for so far.
#[derive(Resource, Default)]
struct Asked(Vec<PlayFx>);

impl Rig {
    fn asking(look: &Look, rat: Vec3) -> Self {
        let mut rig = Self::drawn(look, rat);
        rig.app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<FxRequest>, mut asked: ResMut<Asked>| {
            asked.0.extend(m.read().map(|r| match r {
                FxRequest::Play(p) => p.clone(),
                FxRequest::Stop(_) | FxRequest::Amount(..) => panic!("everything a spell plays ends by itself"),
            }));
        });
        rig.show(true);
        rig.save(DEFAULTS);
        rig
    }

    fn show(&mut self, on: bool) {
        self.app.world_mut().write_message(SetTunable::new("fx.spells.enabled", if on { "true" } else { "false" }, SetBy::Console));
        self.ticks(2);
    }

    /// The live records with `text` on top, as after a saved file.
    fn save(&mut self, text: &str) {
        let mut db = Arc::into_inner(self.app.world_mut().remove_resource::<LiveRecords>().unwrap().0).expect("nobody else holds them");
        if db.get::<SpellFx>(&RecordId::new("default")).is_none() {
            sf_fx::register_kinds(&mut db).unwrap();
        }
        let source = db.add_source("saved", &[]);
        assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
        self.app.insert_resource(LiveRecords(Arc::new(db)));
    }

    fn asked(&mut self) -> Vec<PlayFx> {
        std::mem::take(&mut self.app.world_mut().resource_mut::<Asked>().0)
    }

    /// The effects a cast and its whole flight ask for.
    fn shown(&mut self) -> Vec<String> {
        self.cast();
        self.ticks(A_WHOLE_FLIGHT);
        ids(&self.asked())
    }

    fn rules(&mut self, plan: CastPlan) {
        self.app.insert_resource(EffectRulesRes(Arc::new(EffectRules { cast: Box::new(Always(plan)), ..EffectRules::standard() })));
    }
}

struct Always(CastPlan);

impl CastModel for Always {
    fn plan(&self, _: &CastQuery<'_>) -> CastPlan {
        self.0
    }
}

fn ids(asked: &[PlayFx]) -> Vec<String> {
    asked.iter().map(|p| p.effect.as_str().to_owned()).collect()
}

fn place(p: &PlayFx) -> Vec3 {
    let FxPlace::World(at) = p.at else { panic!("{} is at a place", p.effect.as_str()) };
    WorldPos::ORIGIN.delta_f32(at)
}

/// With the bolt's model and without one: once each, in the effect's colour, where they belong.
#[test]
fn cast_trail_burst_ask_once() {
    let body = MoverParams::default();
    for look in [&COMET, &Look { bolt: "", ..COMET }] {
        let mut rig = Rig::asking(look, forward(0.0) * 10.0);
        rig.cast();
        let bolt = rig.app.world_mut().query_filtered::<Entity, With<BoltLook>>().single(rig.app.world()).unwrap();
        let left = rig.asked();
        assert_eq!(ids(&left), ["a_cast", "a_trail"]);
        assert!(place(&left[0]).distance(Vec3::new(0.0, body.height * 0.75, body.radius)) < 1e-3, "no rig: at the body's front");
        assert!(left[0].dir.distance(Vec3::Z) < 1e-5);
        assert_eq!(left[1].at, FxPlace::Follow { entity: bolt, offset: Vec3::ZERO });
        rig.ticks(A_WHOLE_FLIGHT);
        let landed = rig.asked();
        assert_eq!(ids(&landed), ["a_burst", "a_hit"]);
        assert!((9.0..10.0).contains(&place(&landed[0]).z) && landed[0].dir.z < -0.99, "before the rat, back at the caster");
        assert!(place(&landed[1]).distance(Vec3::new(0.0, body.height * 0.5, 10.0)) < 1e-3, "in the rat's middle");
        assert!((landed[0].size - 1.0).abs() < 1e-6, "no area: as the file says");
        let violet = LinearRgba::from(Srgba::rgb(102.0 / 255.0, 51.0 / 255.0, 1.0));
        for p in left.iter().chain(&landed) {
            assert!(p.tint.distance(Vec3::new(violet.red, violet.green, violet.blue)) < 1e-6 && p.key.is_none(), "{p:?}");
        }
        assert!(rig.app.world().get_entity(bolt).is_err(), "what the trail follows is gone");
    }
}

/// Three entries on the rat, the widest 20 feet: one burst of that size, one hit.
/// Off in the game, although the effects themselves are on: nobody asked for them yet.
#[test]
fn spells_show_nothing_until_their_switch_is_on() {
    assert!(!sf_fx::FX_SPELLS.default_value());
    let mut rig = Rig::asking(&COMET, forward(0.0) * 10.0);
    rig.show(false);
    assert_eq!(rig.shown(), [""; 0]);
    rig.show(true);
    assert!(!rig.shown().is_empty());
}

#[test]
fn an_area_is_the_bursts_size() {
    let mut rig = Rig::asking(&COMET, forward(0.0) * 10.0);
    let swap = vec![EffectOp::Forget { source: RecordId::new(TARGET_SPELL) }, EffectOp::Learn { source: RecordId::new(BURST_SPELL) }];
    rig.app.world_mut().write_message(EffectCommand::new(HERO, swap));
    rig.ticks(3);
    rig.cast();
    rig.ticks(A_WHOLE_FLIGHT);
    let asked = rig.asked();
    assert_eq!(ids(&asked), ["a_cast", "a_trail", "a_burst", "a_hit"]);
    assert!((asked[2].size - 6.096).abs() < 1e-3, "{}", asked[2].size);
}

#[test]
fn expired_flight_bursts_nothing() {
    let mut rig = Rig::asking(&COMET, ASIDE);
    assert_eq!(rig.shown(), ["a_cast", "a_trail"], "it ran out");
    rig.cast();
    rig.app.world_mut().write_message(ClearProjectiles);
    rig.ticks(3);
    assert_eq!((rig.flying(), ids(&rig.asked())), (0, vec!["a_cast".to_owned(), "a_trail".to_owned()]), "it was cleared");
}

/// `OpenMW` plays the cast before it rolls: a fizzle shows that and nothing after it. A refusal shows nothing.
#[test]
fn a_fizzled_cast_shows_the_cast_alone() {
    let mut rig = Rig::asking(&COMET, forward(0.0) * 10.0);
    rig.rules(CastPlan::Ready { cost: 0.0, chance: 0.0, cooldown: 0 });
    assert_eq!(rig.shown(), ["a_cast"]);
    rig.rules(CastPlan::Refused(CastFailReason::NoMana));
    assert_eq!(rig.shown(), [""; 0]);
}

/// The same entries on the same rat, by where they come from.
#[test]
fn a_potion_shows_no_hit() {
    let mut rig = Rig::asking(&COMET, ASIDE);
    let source = rig.app.world().resource::<SourceTableRes>().0.get(&RecordId::new(TARGET_SPELL)).unwrap().clone();
    let rat = rig.app.world().get::<Effects>(rig.rat).unwrap().owner;
    for (class, hits) in [(SourceClass::Consumable, 0), (SourceClass::Innate, 0), (SourceClass::ItemConstant, 0), (SourceClass::Cast, 1), (SourceClass::ItemCast, 1)] {
        let op = EffectOp::Inflict { source: source.source_ref(), class, caster: Some(HERO), entries: source.effects.clone(), flags: InstanceFlags::default(), rolls: RollSeed(7) };
        rig.app.world_mut().write_message(EffectCommand::new(rat, vec![op]));
        rig.ticks(3);
        assert_eq!(ids(&rig.asked()), vec!["a_hit"; hits], "{class:?}");
    }
}

/// A look of its own under a made-up name, and a field told to stay empty: a saved file, seen at the next request.
#[test]
fn one_more_look_needs_only_a_saved_file() {
    let mut rig = Rig::asking(&COMET, forward(0.0) * 10.0);
    assert_eq!(rig.shown(), ["a_cast", "a_trail", "a_burst", "a_hit"]);
    rig.save(r#"[define(kind: "sf.fx.spell", id: "drainattribute", value: (trail: "my_made_up_comet", hit: "none"))]"#);
    assert_eq!(rig.shown(), ["a_cast", "my_made_up_comet", "a_burst"]);
    rig.save(r#"[patch(kind: "sf.fx.spell", id: "default", set: { "burst": "another" })]"#);
    assert_eq!(rig.shown(), ["a_cast", "my_made_up_comet", "another"]);
}

/// A record under a name no magic effect has would never be asked for.
#[test]
fn every_shipped_record_is_a_magic_effects() {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("base", &[]);
    let applied = apply_record_file(&mut db, source, &mw_base::GAME.text("records/spell_fx.ron"), RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    let keys: Vec<_> = (0..mw_effects::EFFECT_COUNT).filter_map(mw_effects::effect_key).map(|k| RecordId::new(k.as_str())).collect();
    let records: Vec<_> = db.iter::<SpellFx>().map(|(id, _)| id.clone()).collect();
    assert!(records.len() > 1 && records.contains(&RecordId::new(sf_fx::DEFAULT)));
    for id in records {
        assert!(id.as_str() == sf_fx::DEFAULT || keys.contains(&id), "{} is no magic effect", id.as_str());
    }
}
