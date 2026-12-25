//! What a swing at the world asks to be drawn (`surface_fx`), headless, through the game's fight: the player's sword against walls of
//! a made-up level, with the shipped records and rows of a saved file. Nothing is drawn here. And what it sounds like.

use bevy_app::Last;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_combat_bevy::swing_world::SwingMetWorld;
use sf_combat_bevy::swing_path::{BladeSwept, SwingPathPlugin, SwingPathSystems};
use sf_combat_bevy::{Combatant, HitLanded};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};
use sf_fx::{FX_ENABLED, FxPlace, FxRequest, PlayFx};
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::{BreakAction, DestructibleDef, Frame, InteractableDef, Stage, TagId};
use sf_interaction_bevy::{Blow, BlowId, BlowSystems, BlowWay, DestructionRules, Destructibles, IndexChange, InteractionPlugin};
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_records::{RecordFormat, apply_record_file};
use sf_world::{PlacementId, WorldspaceId};

use super::*;
use crate::tests::Statics;
use crate::tests_npc::{Log, armed_on, frames, strike, tap_f, walker};

/// The near face of the wall, m ahead of the player (+Z): inside the slash (tip 1.15 m), outside the body.
const WALL_Z: f32 = 0.8;

#[derive(Resource, Default)]
struct Asked(Vec<PlayFx>);

#[derive(Resource, Default)]
struct Heard(Vec<PlaySound>);

/// The shipped effects and surfaces with `text` on top.
fn records(text: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    sf_audio_bevy::sf_audio::register_kinds(&mut db).unwrap();
    db.register_serde::<sf_combat::sounds::WeaponSoundDef>(sf_combat::sounds::WEAPON_SOUND_KIND).unwrap();
    db.register_serde::<sf_combat::sounds::SurfaceSoundDef>(sf_combat::sounds::SURFACE_SOUND_KIND).unwrap();
    let source = db.add_source("base", &[]);
    for text in [&mw_base::GAME.text("records/surface_fx.ron"), &mw_base::GAME.text("records/blow_sounds.ron"), text] {
        assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty(), "{text}");
    }
    Arc::new(db)
}

/// A floor, the player at the origin looking along +Z, and `objects`.
fn level(objects: &str) -> String {
    format!(
        r#"(name: "walls", cameras: [(name: "a", eye: (0.0, 2.0, -4.0), target: (0.0, 1.0, 0.0))], spawns: [(name: "start", at: (0.0, 0.0, 0.0))],
            objects: [(shape: Ground(size: (40.0, 40.0))), {objects}])"#
    )
}

/// A wall across the swing, `words` in its entry.
fn wall(words: &str) -> String {
    level(&format!("(shape: Box(size: (6.0, 3.0, 0.4)), at: (0.0, 0.0, {}), {words})", WALL_Z + 0.2))
}

/// The armed player on `level`, its sword drawn, effects on; `with`: the feature is there at all.
fn armed(level: &str, text: &str, with: bool) -> (App, Entity) {
    armed_with(level, text, with, |_| {})
}

/// The same with `more` in the app.
fn armed_with(level: &str, text: &str, with: bool, more: impl FnOnce(&mut App)) -> (App, Entity) {
    let (mut app, player) = armed_on(level, |app| {
        app.add_plugins(TunablesPlugin).add_message::<FxRequest>();
        let _ = app.add_tunable(&FX_ENABLED);
        if with {
            surface_fx::add::<Statics>(app, Some(records(text)));
        }
        more(app);
        app.add_message::<PlaySound>().init_resource::<Heard>().add_systems(Last, |mut m: MessageReader<PlaySound>, mut h: ResMut<Heard>| h.0.extend(m.read().cloned()));
        app.init_resource::<Asked>().add_systems(Last, |mut m: MessageReader<FxRequest>, mut asked: ResMut<Asked>| {
            asked.0.extend(m.read().map(|r| match r {
                FxRequest::Play(p) => p.clone(),
                FxRequest::Stop(_) | FxRequest::Amount(..) => panic!("a blow's effect ends by itself"),
            }));
        });
    });
    enable(&mut app, true);
    tap_f(&mut app);
    frames(&mut app, 5);
    (app, player)
}

fn enable(app: &mut App, on: bool) {
    switch(app, "fx.enabled", on);
}

fn switch(app: &mut App, name: &str, on: bool) {
    app.world_mut().write_message(SetTunable::new(name, if on { "true" } else { "false" }, SetBy::Console));
    frames(app, 2);
}

/// What was heard since the last time, all of it on `who`.
fn heard(app: &mut App, who: Entity) -> Vec<String> {
    let heard = std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0);
    assert!(heard.iter().all(|p| p.at == SoundAt::Entity(who)), "{heard:?}");
    heard.iter().map(|p| p.cue.as_str().to_owned()).collect()
}

/// `n` light swings, a second each, at nobody: what was asked for.
fn swing(app: &mut App, n: usize) -> Vec<PlayFx> {
    let starts = |app: &App| app.world().resource::<Log>().starts.len();
    let before = starts(app);
    strike(app, Entity::PLACEHOLDER, 1, n);
    assert!(starts(app) >= before + n, "it swings");
    std::mem::take(&mut app.world_mut().resource_mut::<Asked>().0)
}

fn ids(asked: &[PlayFx]) -> Vec<&str> {
    asked.iter().map(|p| p.effect.as_str()).collect()
}

/// By the wall's name, at its face and out of it, once a swing; the shipped words, one nobody named, one no code knows.
#[test]
fn a_wall_throws_up_what_its_surface_names() {
    let goo = r#"[define(kind: "sf.fx.surface", id: "zorpstuff", value: (hit: "my_goo")), define(kind: "sf.fx.surface", id: "hush", value: (hit: "none"))]"#;
    for (words, effect) in [
        (r#"surface: "stone""#, "hit_stone"),
        (r#"surface: "wood""#, "hit_wood"),
        (r#"surface: "metal""#, "hit_metal"),
        ("", "hit_dust"),
        (r#"surface: "zorpstuff""#, "my_goo"),
        (r#"surface: "no_record""#, "hit_dust"),
    ] {
        let (mut app, _) = armed(&wall(words), goo, true);
        let asked = swing(&mut app, 1);
        assert_eq!(ids(&asked), [effect], "{words}");
        let FxPlace::World(at) = asked[0].at else { panic!("at a place") };
        let at = WorldPos::ORIGIN.delta_f32(at);
        assert!((at.z - WALL_Z).abs() < 1e-2 && at.y > 0.5 && at.x.abs() < 1.2, "{words}: at the wall: {at}");
        assert!(asked[0].dir.distance(Vec3::NEG_Z) < 1e-3 && asked[0].key.is_none(), "{words}: {asked:?}");
    }
    let (mut app, _) = armed(&wall(r#"surface: "hush""#), goo, true);
    assert_eq!(ids(&swing(&mut app, 1)), [""; 0], "none is nothing");
}

#[test]
fn once_a_swing_and_only_while_effects_are_on() {
    let (mut app, _) = armed(&wall(r#"surface: "stone""#), "[]", true);
    assert_eq!(ids(&swing(&mut app, 3)), ["hit_stone"; 3]);
    enable(&mut app, false);
    assert_eq!(ids(&swing(&mut app, 1)), [""; 0], "off");
    enable(&mut app, true);
    assert_eq!(ids(&swing(&mut app, 1)), ["hit_stone"], "on again, nothing left over");
}

/// Sound and dust by the wall's name, once a swing; each has a switch of its own, and with neither nobody looks for a wall.
#[test]
fn a_wall_sounds_like_its_surface_and_each_switch_is_its_own() {
    #[derive(Resource, Default)]
    struct Met(usize);
    let goo = r#"[define(kind: "sf.combat.surface_sound", id: "zorpstuff", value: (hit: ["squelch", "drip"])), define(kind: "sf.combat.surface_sound", id: "hush", value: (hit: []))]"#;
    for (words, cues) in [
        (r#"surface: "stone""#, &["blow_wall_stone"][..]),
        (r#"surface: "wood""#, &["blow_wall_wood"]),
        (r#"surface: "metal""#, &["blow_wall_metal"]),
        ("", &["blow_wall"]),
        (r#"surface: "zorpstuff""#, &["squelch", "drip"]),
        (r#"surface: "hush""#, &[]),
        (r#"surface: "no_record""#, &["blow_wall"]),
    ] {
        let (mut app, player) = armed(&wall(words), goo, true);
        assert_eq!(swing(&mut app, 1).len(), 1, "{words}");
        assert_eq!(heard(&mut app, player), cues, "{words}");
    }
    let (mut app, player) = armed(&wall(r#"surface: "stone""#), "[]", true);
    app.init_resource::<Met>().add_systems(Last, |mut m: MessageReader<SwingMetWorld>, mut met: ResMut<Met>| met.0 += m.read().count());
    let told = |app: &mut App| {
        app.world_mut().resource_mut::<Met>().0 = 0;
        let seen = swing(app, 1).len();
        (seen, heard(app, player).len(), app.world().resource::<Met>().0)
    };
    assert_eq!(told(&mut app), (1, 1, 1));
    switch(&mut app, "fx.hits.enabled", false);
    assert_eq!(told(&mut app), (0, 1, 1), "no dust");
    switch(&mut app, "combat.sound.enabled", false);
    assert_eq!(told(&mut app), (0, 0, 0), "neither: nobody looks");
    switch(&mut app, "fx.hits.enabled", true);
    assert_eq!(told(&mut app), (1, 0, 1), "no sound");
}

/// Every cue a surface names is there.
#[test]
fn shipped_surfaces_name_shipped_cues() {
    let db = records("[]");
    let named: Vec<_> = db.iter::<sf_combat::sounds::SurfaceSoundDef>().flat_map(|(_, r)| r.hit.clone()).collect();
    assert!(named.len() >= 4);
    assert!(named.iter().all(|c| db.get::<sf_audio_bevy::sf_audio::CueDef>(&RecordId::new(c)).is_some()), "{named:?}");
}

#[test]
fn a_swing_in_the_air_meets_nothing() {
    let (mut app, player) = armed(&level(""), "[]", true);
    assert_eq!(ids(&swing(&mut app, 2)), [""; 0]);
    assert_eq!(heard(&mut app, player), [""; 0]);
}

/// A saved file is taken at the next blow.
#[test]
fn a_saved_file_changes_the_next_blow() {
    let (mut app, _) = armed(&wall(r#"surface: "stone""#), "[]", true);
    swing(&mut app, 1);
    app.insert_resource(mw_boot_bevy::hot_reload::LiveRecords(records(r#"[patch(kind: "sf.fx.surface", id: "stone", set: { "hit": "my_goo" })]"#)));
    assert_eq!(ids(&swing(&mut app, 1)), ["my_goo"]);
}

/// What a fight came to: hits, move starts, deaths, the health left.
type Told = (Vec<(u32, HitLanded)>, Vec<(u32, Entity, RuleKey)>, Vec<Entity>, Option<f32>);

/// Swings at an NPC that stands at the wall until it was struck twice, then on through the reaction.
fn fight(level: &str, with: bool) -> (Told, usize) {
    let (mut app, player) = armed(level, "[]", with);
    let npc = walker(&mut app, player, 1.2);
    frames(&mut app, 5);
    strike(&mut app, npc, 2, 6);
    let asked = app.world().resource::<Asked>().0.len();
    let health = app.world().get::<Combatant>(npc).map(|c| c.fighter.vitals.health.cur);
    let log = app.world_mut().remove_resource::<Log>().unwrap();
    // The feature's own resources shift the entity numbers: who is who instead.
    let role = |e: Entity| Entity::from_raw_u32([player, npc].iter().position(|&x| x == e).map_or(9, |i| u32::try_from(i).unwrap())).unwrap();
    let hits = log.hits.into_iter().map(|(t, h)| (t, HitLanded { attacker: role(h.attacker), defender: role(h.defender), credit: h.credit.map(role), ..h }));
    let starts = log.starts.into_iter().map(|(t, e, m)| (t, role(e), m));
    ((hits.collect(), starts.collect(), log.died.into_iter().map(role).collect(), health), asked)
}

/// A wall the blade reaches only after the body: behind the NPC on the side the slash ends at. The swing landed, so it is silent,
/// though the same wall alone shows an effect.
#[test]
fn a_swing_that_struck_somebody_leaves_the_wall_alone() {
    let side = level(r#"(shape: Box(size: (0.4, 3.0, 0.3)), at: (0.95, 0.0, 0.95), surface: "stone")"#);
    let (mut app, _) = armed(&side, "[]", true);
    assert_eq!(ids(&swing(&mut app, 1)), ["hit_stone"], "alone it is met");
    let ((hits, ..), asked) = fight(&side, true);
    assert_eq!((hits.len(), asked), (2, 0), "{hits:?}");
}

/// The fight is the same to the tick with and without the feature, past a wall that is met in every swing.
#[test]
fn the_fight_does_not_know() {
    let near = level(r#"(shape: Box(size: (0.4, 3.0, 0.3)), at: (-0.95, 0.0, 0.95), surface: "stone")"#);
    let ((with, asked), (without, none)) = (fight(&near, true), fight(&near, false));
    assert!(asked > 0 && none == 0 && with.0.len() >= 2, "{asked} {none} {with:?}");
    assert_eq!(with, without);
}

const CRATE: PlacementId = PlacementId(7);

/// The blade's way as a blow on objects (the game's own is `mw_rpg_bevy` `prop_blows`).
fn blows(mut swept: MessageReader<BladeSwept>, mut out: MessageWriter<Blow>) {
    out.write_batch(swept.read().map(|s| Blow {
        id: BlowId { by: s.attacker.to_bits(), nr: u64::from(s.swing.0), part: s.hit },
        amount: 8.0,
        kind: TagId::of("zorping"),
        culprit: None,
        rays: s.rays.clone(),
        radius: s.radius,
        way: BlowWay::Swing,
    }));
}

/// The armed player before the wall, which is a thing of `material` that takes `health`: a fixed body, met by the swing as a wall too.
#[allow(clippy::default_trait_access)] // test fixture
fn before_a_crate(material: Option<&str>, health: f32, text: &str) -> App {
    let ws = WorldspaceId::new("walls");
    let (mut app, _) = armed_with(&wall(r#"surface: "stone""#), text, true, |app| {
        app.add_plugins((InteractionPlugin, SwingPathPlugin))
            .init_resource::<Physics>()
            .init_resource::<PhysicsStreaming>()
            .add_systems(FixedUpdate, blows.after(SwingPathSystems).before(BlowSystems));
    });
    let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::new(0.0, 1.5, WALL_Z + 0.2)));
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let body = physics.insert(&ws, &BodyDesc::fixed(pose, ShapeRef::Box(Vec3::new(3.0, 1.5, 0.2)), Layer::STATIC));
    physics.worlds.set_active(Some(ws.clone()));
    physics.world_mut(&ws).unwrap().refresh_queries();
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, CRATE, body);
    let gone = Stage { at: 0.0, model: None, debris: Default::default(), chunks: None, effect: None, on_break: BreakAction::SpillContents };
    let destructible = DestructibleDef { health, stages: [gone].into_iter().collect(), ignore_external: false, loot: None, salvage: Default::default() };
    let id = RecordId::new("made_up_crate");
    let material = material.map(TagId::of);
    let def = InteractableDef { id, slots: Vec::new(), verbs: Default::default(), material, destructible: Some(destructible), carry: None, adverts: Vec::new() };
    app.world_mut().write_message(IndexChange::Insert { placement: CRATE, def: Arc::new(def), object: Frame::default(), owner: Entity::PLACEHOLDER, disabled: Default::default() });
    frames(&mut app, 2);
    app
}

/// One effect a swing, its material's and not the wall's, whether it breaks or stands; a mod's own row for a word no code knows.
#[test]
fn a_blow_on_a_breakable_shows_what_it_is_made_of_and_not_the_wall_it_is_too() {
    let goo = r#"[define(kind: "sf.fx.surface", id: "zorpstuff", value: (hit: "my_goo"))]"#;
    for (material, effect) in [
        (Some("wood"), "hit_wood"),
        (Some("clay"), "hit_stone"),
        (Some("glass"), "hit_stone"),
        (Some("cloth"), "hit_dust"),
        (Some("straw"), "hit_wood"),
        (Some("zorpstuff"), "my_goo"),
        (Some("no_record"), "hit_dust"),
        (None, "hit_dust"),
    ] {
        let mut app = before_a_crate(material, 1000.0, goo);
        let asked = swing(&mut app, 2);
        assert!(app.world().resource::<Heard>().0.is_empty(), "its own sound is `impacts`', not the wall's");
        assert_eq!(ids(&asked), [effect; 2], "{material:?}");
        assert!(asked[0].dir.distance(Vec3::NEG_Z) < 1e-2, "{asked:?}");
    }
    let mut app = before_a_crate(Some("zorpstuff"), 1.0, goo);
    assert_eq!(ids(&swing(&mut app, 1)), ["my_goo"], "the blow that breaks it");
    assert!(app.world().resource::<Destructibles>().get(CRATE).is_none_or(|d| d.gone));
}

/// What a blow does nothing to is only a wall; with effects off nothing is asked and nothing is left over.
#[test]
fn a_blow_that_does_nothing_leaves_the_wall_its_own() {
    let mut app = before_a_crate(Some("wood"), 1000.0, "[]");
    enable(&mut app, false);
    assert_eq!(ids(&swing(&mut app, 1)), [""; 0], "off");
    enable(&mut app, true);
    app.world_mut().resource_mut::<DestructionRules>().set(TagId::of("zorping"), TagId::of("wood"), 0.0);
    assert_eq!(ids(&swing(&mut app, 1)), ["hit_stone"]);
}
