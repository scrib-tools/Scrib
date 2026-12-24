//! The player shoots, end to end and headless: held attack, release, flight, hit, one piece less, on made-up records: the
//! bow `bent_stick` (2-10), the crossbow `cranked_stick` (3-8), the arrow `blunt_twig` (1-5) and the bolt `wrong_twig` (1-5). What is
//! thrown: [`throw`]. The people of the world who shoot: [`people`]. The shipped bow sheet and weapon classes
//! play, with made-up clip lengths; the projectile record is the shipped file's.

#![allow(clippy::float_cmp)] // nothing lost is exactly 0

use std::sync::Arc;
use std::time::Duration;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use bevy_math::Vec3;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use mw_actors::equip::EquipRules;
use mw_combat::weapon_classes::WeaponClass;
use mw_game_core::player::{PlayerBody, PlayerCharacter};
use mw_player_bevy::combat::{self, ArmedClass, PlayerCombat, Stance, StanceClips};
use mw_player_bevy::defense::{self, DefenseRecords};
use mw_player_bevy::fighter_arms::Quiver;
use mw_player_bevy::npc_fighters::{NpcFighter, StruckByShot};
use mw_player_bevy::{PLAYER_CHARACTER, PlayerClips, rules_with_rigs};
use sf_action::{ActionClass, LockRequest, ActionState, CharacterId, CharacterParams, PlayerId as InputPlayer, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionInputPlugin, PlayerInput, SfActionPlugin};
use sf_camera::{Look, ViewChoice};
use sf_camera_bevy::{Lockable, PlayerCamera, SfCameraPlugin};
use sf_ai_bevy::{AiDamaged, AiPerceptionSystems};
use sf_character::{Hand, HeldItem, OutfitKey};
use sf_character_bevy::{Character, CharacterBody, OutfitCacheKey, SmoothBodies};
use sf_combat::projectile::{PROJECTILE_KIND, ProjectileSpec};
use sf_combat_bevy::npc::{DuelistSteer, NpcEngage};
use sf_combat_bevy::projectile::{ClearProjectiles, Projectiles, SfProjectilePlugin};
use sf_combat_bevy::{CombatData, Combatant, HitLanded};
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery, SurfaceId};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordFormat, RecordId};
use sf_rpg::{Attrs, Holder, PlayerId, RpgCommand};
use sf_stats_bevy::Stats;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_bevy::Toasts;
use tes3::esp::{Npc, Weapon, WeaponData, WeaponType};

use crate::dialogue::Rpg;
use crate::effects::test_records::NPC;
use crate::inventory::ItemRecords;
use crate::item_use::UseItemRequest;
use crate::shot::ShotsInFlight;

#[path = "shot_body_tests.rs"]
mod bodies;
#[path = "archer_people_tests.rs"]
mod people;
#[allow(clippy::default_trait_access, clippy::needless_for_each)] // test fixtures
#[path = "prop_attack_tests.rs"]
mod props;
#[path = "shot_sound_tests.rs"]
pub(crate) mod sounds;
#[path = "throw_tests.rs"]
mod throw;

/// Flat ground at 0 and a wall across `z`, if any.
#[derive(Resource, Default)]
pub(crate) struct Yard(pub(crate) Option<f32>);

impl GroundProbe for Yard {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin);
            let ground = (q.dir.y < -1e-3).then(|| (-from.y / q.dir.y, Vec3::Y));
            let wall = self.0.filter(|_| q.dir.z > 1e-3).map(|z| ((z - from.z) / q.dir.z, Vec3::NEG_Z));
            let near = [ground, wall].into_iter().flatten().filter(|(d, _)| (0.0..=q.max).contains(d)).min_by(|a, b| a.0.total_cmp(&b.0));
            *o = near.map(|(d, n)| GroundHit::new(q.origin.offset(q.dir * d), n, d, SurfaceId::default()));
        }
    }
}

fn records() -> Arc<RecordDb> {
    let mut db = Arc::try_unwrap(crate::effects::test_records::spell_db(&[("rat", 20)])).unwrap_or_else(|_| panic!("one owner"));
    sf_audio_bevy::sf_audio::register_kinds(&mut db).unwrap();
    let src = db.add_source("arrows", &[]);
    for (id, weapon_type, chop_min, chop_max) in [
        ("bent_stick", WeaponType::MarksmanBow, 2, 10),
        ("cranked_stick", WeaponType::MarksmanCrossbow, 3, 8),
        ("blunt_twig", WeaponType::Arrow, 1, 5),
        ("wrong_twig", WeaponType::Bolt, 1, 5),
        ("flung_stick", WeaponType::MarksmanThrown, 2, 4),
        ("other_flung_stick", WeaponType::MarksmanThrown, 9, 9),
        ("flat_stick", WeaponType::LongBladeOneHand, 2, 9),
        ("other_flat_stick", WeaponType::LongBladeOneHand, 2, 7),
    ] {
        let data = WeaponData { weapon_type, chop_min, chop_max, ..Default::default() };
        db.define(src, RecordId::new(id), Weapon { id: id.into(), mesh: people::melee::MODEL.into(), data, ..Default::default() }).unwrap();
    }
    for (id, carries) in people::PEOPLE {
        let mut person = db.get::<Npc>(&RecordId::new(NPC)).unwrap().clone();
        person.id = id.into();
        // Whoever has something to shoot shoots it.
        person.data.stats.as_mut().unwrap().skills[tes3::esp::SkillId::Marksman as usize] = 90;
        person.inventory = carries.iter().map(|&(count, item)| (count, item.to_owned().into())).collect();
        db.define(src, RecordId::new(id), person).unwrap();
    }
    props::define(&mut db, src);
    let shipped = mw_base::GAME.text("records/projectiles.ron");
    let outcome = sf_records::apply_record_file(&mut db, src, &shipped, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert!(db.get::<ProjectileSpec>(&RecordId::new("arrow")).is_some(), "{PROJECTILE_KIND}");
    Arc::new(db)
}

/// The hits that landed, and what of them perception (and through it the crime code) was told.
#[derive(Resource, Default)]
struct Heard {
    hits: Vec<HitLanded>,
    hurts: Vec<AiDamaged>,
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn hear(mut hits: MessageReader<HitLanded>, mut hurts: MessageReader<AiDamaged>, mut heard: ResMut<Heard>) {
    heard.hits.extend(hits.read());
    heard.hurts.extend(hurts.read());
}

/// Farther than `mw.combat.npc.promote_radius_m`: the drawn bow makes nobody a fighter here.
const FAR_M: f32 = 30.0;

pub(crate) struct Rig {
    pub(crate) app: App,
    body: Entity,
    pub(crate) target: Entity,
}

impl Rig {
    /// The player at the origin facing +Z with the bow in hand and out, 3 of `ammo` equipped, and a fighter 8 m ahead.
    fn new(on: bool, ammo: &str) -> Self {
        Self::with(on, ammo, |_, _| {})
    }

    /// The same among people with sheets, whose hurts reach perception; no fighter in the way.
    fn among_people() -> Self {
        let mut rig = Self::with(true, "blunt_twig", |app, db| {
            crate::stats::add(app, Some(db.clone()));
            app.init_resource::<Heard>().add_message::<AiDamaged>();
            mw_walkers_bevy::hurt::add(app);
            app.add_systems(FixedUpdate, hear.after(AiPerceptionSystems::Damage));
        });
        rig.app.world_mut().despawn(rig.target);
        rig
    }

    pub(crate) fn with(on: bool, ammo: &str, more: impl FnOnce(&mut App, &Arc<RecordDb>)) -> Self {
        Self::armed("bent_stick", on, ammo, more)
    }

    /// The crossbow in hand.
    fn crossbow(on: bool, ammo: &str) -> Self {
        Self::armed("cranked_stick", on, ammo, |_, _| {})
    }

    fn armed(weapon: &str, on: bool, ammo: &str, more: impl FnOnce(&mut App, &Arc<RecordDb>)) -> Self {
        let db = records();
        let sheet = sf_combat::load(&mw_combat::SWORD_1H, &|_: &str| Some(0.8)).unwrap();
        let clips = PlayerClips::default();
        // Every row with the sheet its clips would give.
        let own = |row: &WeaponClass| sf_combat::compile(&clips.files.sheet(&clips.files.movesets[&row.sheet]).unwrap(), &|_| Some(1.4)).unwrap();
        let classes: Vec<ArmedClass> =
            clips.files.classes.rows().map(|row| ArmedClass { row: row.clone(), sheet: if row.launcher() { own(row) } else { sheet.clone() }, clips: StanceClips::default() }).collect();
        let launchers: Vec<_> = classes.iter().filter(|c| c.row.launcher()).map(|c| c.sheet.clone()).collect();
        let mut app = App::new();
        app.add_plugins((TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin, TunablesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .init_resource::<Yard>()
            .init_resource::<Toasts>()
            .add_plugins((SfActionPlugin::<Yard>::default(), ActionInputPlugin))
            .insert_resource(rules_with_rigs(&clips.files, &[], Some(&sheet), &launchers));
        app.add_plugins(sf_combat_bevy::SfCombatPlugin::<combat::ModernRules>::default()).add_plugins((SfProjectilePlugin::<Yard>::default(), SfCameraPlugin::<Yard>::default()));
        mw_player_bevy::shot_aim::add::<Yard>(&mut app);
        combat::add(&mut app, Some(sheet.clone()), &clips);
        for s in launchers {
            app.world_mut().resource_mut::<CombatData>().movesets.insert(s);
        }
        combat::load_class_tactics(&mut app, &classes, &clips.files);
        app.insert_resource(PlayerCombat { sheet: Some(sheet.clone()), classes });
        defense::systems(&mut app, DefenseRecords::new(db.clone(), EquipRules::from_db(&db), 1.0));
        let mut rpg = Rpg::new(db.clone()).unwrap();
        let add = RpgCommand::AddItem { holder: Holder::Player(PlayerId::HOST), item: RecordId::new(ammo), count: 3, attrs: Attrs::new() };
        rpg.state.pc.apply(add).unwrap();
        app.insert_resource(rpg).insert_resource(ItemRecords(db.clone()));
        more(&mut app, &db);
        crate::item_use::add(&mut app);
        app.finish();
        app.cleanup();
        app.world_mut().write_message(SetTunable::new("mw.combat.ranged.enabled", on.to_string(), SetBy::Console));
        let stand = |z: f32| ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::Z * z), 0.0), MoverParams::default(), WorldPos::ORIGIN);
        let who = |id: CharacterId| ActionCharacter::new(id, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let body = app.world_mut().spawn((PlayerBody, who(PLAYER_CHARACTER), stand(0.0), PlayerInput::new(InputPlayer::new(0).unwrap()))).id();
        let mut avatar = Character::record("NPC_", RecordId::new("player"));
        let Character::Record { state, .. } = &mut avatar else { unreachable!() };
        let model = sf_vfs::VfsPath::new("a.nif").unwrap();
        state.held = Some(vec![HeldItem { item: RecordId::new(weapon), model, hand: Hand::Main, drawn: None, sheathed: None, light: None }]);
        app.world_mut().spawn((avatar, ChildOf(body)));
        let dummy = CharacterId(7);
        let p = MoverParams::default();
        let fighter = mw_combat::fighter(dummy, &sheet, 100.0, 100.0, (p.radius, p.height), true);
        let target = app.world_mut().spawn((who(dummy), stand(8.0), Combatant::new(fighter))).id();
        let mut rig = Self { app, body, target };
        let stack = rig.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks()[0].id;
        rig.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        rig.ticks(3);
        *rig.app.world_mut().get_mut::<Stance>(body).unwrap() = Stance::Drawn;
        rig.app.world_mut().get_mut::<Combatant>(body).unwrap().withheld = sf_action::ClassSet::EMPTY;
        rig.ticks(2);
        rig
    }

    /// A peaceful walker `z` m ahead.
    fn walker(&mut self, kind: &str, record: &str, z: f32) -> Entity {
        self.walker_facing(kind, record, z, 0.0)
    }

    fn walker_facing(&mut self, kind: &str, record: &str, z: f32, yaw: f32) -> Entity {
        let world = self.app.world_mut();
        let body = world.spawn(Transform::IDENTITY).id();
        let key = OutfitCacheKey { skeleton: "made_up".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
        let dressed = CharacterBody { body, skeleton: "made_up".into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
        let mover = Mover::new(WorldPos::ORIGIN.offset(Vec3::Z * z), yaw, MoverParams::default(), WorldPos::ORIGIN);
        let walker = world.spawn((Character::record(kind, RecordId::new(record)), dressed, mover, Transform::IDENTITY)).id();
        self.ticks(2);
        assert!(self.app.world().get::<Stats>(walker).is_some(), "{record} has a sheet");
        walker
    }

    fn heard(&self) -> &Heard {
        self.app.world().resource::<Heard>()
    }

    pub(crate) fn ticks(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    /// The player's camera in `view`, turned until the middle of its picture covers `point`.
    fn look_at(&mut self, view: ViewChoice, point: Vec3) {
        for body in [self.body, self.target] {
            self.app.world_mut().entity_mut(body).insert_if_new(Transform::IDENTITY);
        }
        let mut cams = self.app.world_mut().query::<(Entity, &PlayerCamera)>();
        let cam = cams.iter(self.app.world()).next().map(|(e, _)| e);
        let cam = cam.unwrap_or_else(|| self.app.world_mut().spawn((PlayerCamera::new(self.body), Transform::default())).id());
        self.app.world_mut().get_mut::<PlayerCamera>(cam).unwrap().set_view(view);
        for _ in 0..180 {
            self.ticks(1);
            let mut cam = self.app.world_mut().get_mut::<PlayerCamera>(cam).unwrap();
            let to = cam.pose().unwrap().eye.delta_f32(WorldPos::ORIGIN.offset(point)).normalize();
            cam.set_look(Look::new(to.x.atan2(to.z), to.y.asin()));
        }
        self.ticks(1);
    }

    /// The command's aim, from the origin.
    fn aim(&self) -> Option<Vec3> {
        self.app.world().get::<ActionCharacter>(self.body).unwrap().command.aim.map(|p| WorldPos::ORIGIN.delta_f32(p))
    }

    /// Attack held for `n` ticks, then let go for as long as the loose takes to send the arrow off.
    pub(crate) fn draw(&mut self, n: usize) {
        self.app.world_mut().get_mut::<PlayerInput>(self.body).unwrap().sampler.press(ActionClass::Light);
        self.ticks(n);
        self.app.world_mut().get_mut::<PlayerInput>(self.body).unwrap().sampler.release(ActionClass::Light);
        self.ticks(12);
    }

    /// The sheet the player's weapon plays.
    fn moveset(&self) -> sf_action::MovesetKey {
        self.app.world().get::<Combatant>(self.body).unwrap().fighter.moveset
    }

    fn left(&self) -> u32 {
        self.app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().map(|s| s.count).sum()
    }

    fn lost(&self) -> f32 {
        100.0 - self.app.world().get::<Combatant>(self.target).unwrap().fighter.vitals.health.cur
    }

    /// Arrows in the air; the shell's flights and this module's store never differ.
    pub(crate) fn flying(&self) -> usize {
        let n = self.app.world().resource::<ShotsInFlight>().len();
        assert_eq!(n, self.app.world().resource::<Projectiles>().0.iter().count(), "a token without a flight, or a flight without one");
        n
    }

    fn toasts(&self) -> usize {
        self.app.world().resource::<Toasts>().queue().visible().len()
    }
}

/// A full draw: the arrow is in the air, one piece gone, then the body 8 m off loses 10 + 5. The next one too.
#[test]
fn a_full_draw_flies_hits_for_bow_and_arrow_and_costs_one_arrow() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.draw(90);
    assert_eq!((rig.flying(), rig.left()), (1, 2));
    assert_eq!(rig.lost(), 0.0, "not there yet");
    rig.ticks(40);
    assert_eq!((rig.flying(), rig.left()), (0, 2));
    assert!((rig.lost() - 15.0).abs() < 1e-3, "{}", rig.lost());
    rig.ticks(60);
    rig.draw(90);
    rig.ticks(40);
    assert_eq!(rig.left(), 1);
    assert!((rig.lost() - 30.0).abs() < 1e-3, "{}", rig.lost());
}

/// Let go before the least draw: nothing flies, nothing is spent.
#[test]
fn an_early_release_keeps_the_arrow() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.draw(30);
    rig.ticks(40);
    assert_eq!((rig.flying(), rig.left(), rig.lost(), rig.toasts()), (0, 3, 0.0, 0));
}

/// The controls go in the middle of a full draw (a menu, a conversation), the button let go meanwhile or still down as they come
/// back: nothing flies, nothing is spent. A press after that, let go by the player, shoots.
#[test]
fn a_menu_over_a_drawn_bow_keeps_the_arrow() {
    use bevy_enhanced_input::prelude::{ActionMock, ContextActivity, MockSpan, TriggerState};
    use sf_action_bevy::{PlayerAction, PlayerControls, spawn_player_actions};
    for held_on in [false, true] {
        let mut rig = Rig::new(true, "blunt_twig");
        let body = rig.body;
        rig.app.world_mut().entity_mut(body).insert(PlayerControls);
        let actions = spawn_player_actions(&mut rig.app.world_mut().commands(), body);
        rig.app.world_mut().flush();
        let light = actions.iter().find(|(a, _)| *a == PlayerAction::Button(ActionClass::Light)).unwrap().1;
        let mut play = |down: bool, on: bool, ticks: usize| {
            let state = if down { TriggerState::Fired } else { TriggerState::None };
            rig.app.world_mut().entity_mut(light).insert(ActionMock::new(state, down, MockSpan::Manual));
            rig.app.world_mut().entity_mut(body).insert(ContextActivity::<PlayerControls>::new(on));
            rig.ticks(ticks);
            (rig.flying(), rig.left(), rig.app.world().get::<Combatant>(body).unwrap().fight.draw.is_some())
        };
        play(false, true, 2);
        assert_eq!(play(true, true, 90), (0, 3, true), "drawn");
        assert_eq!(play(held_on, false, 20), (0, 3, false), "the menu is open");
        assert_eq!(play(held_on, true, 90), (0, 3, false), "closed, held {held_on}");
        assert_eq!(play(false, true, 20), (0, 3, false));
        assert_eq!(play(true, true, 90), (0, 3, true));
        assert_eq!(play(false, true, 12), (1, 2, false));
    }
}

/// A game saved with the bow drawn and loaded with no button held (the action state is saved, the fight is not): the draw is
/// dropped, into a new session or over a full draw of this one, and the bow shoots as ever after.
#[test]
fn a_game_saved_with_the_bow_drawn_loads_without_a_shot() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
    rig.ticks(90);
    let saved = rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.clone();
    let fresh = Rig::new(true, "blunt_twig");
    let loco = fresh.app.world().get::<ActionCharacter>(fresh.body).unwrap().state.mov;
    assert_ne!(saved.mov, loco);
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler = sf_action::InputSampler::new();
    for mut rig in [fresh, rig] {
        rig.app.world_mut().get_mut::<ActionCharacter>(rig.body).unwrap().state = saved.clone();
        rig.ticks(1);
        assert_eq!(rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.mov, loco);
        rig.ticks(60);
        assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 3, 0.0));
        rig.draw(90);
        assert_eq!((rig.flying(), rig.left()), (1, 2));
    }
}

/// Ammunition of another kind: no draw at all, and the press says so.
#[test]
fn the_wrong_ammunition_is_never_drawn() {
    let mut rig = Rig::new(true, "wrong_twig");
    let loco = rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.mov;
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
    for _ in 0..90 {
        rig.ticks(1);
        assert_eq!(rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.mov, loco);
    }
    assert_eq!((rig.flying(), rig.left(), rig.lost(), rig.toasts()), (0, 3, 0.0, 1));
}

/// The attack button down for `ticks`, then up; the bolts spent in the 30 ticks after.
fn click(rig: &mut Rig, ticks: usize) -> u32 {
    let before = rig.left();
    rig.draw(ticks);
    rig.ticks(18);
    before - rig.left()
}

/// A click over in one tick fires one bolt, at full strength (8 + 5), and spends one; held, it aims until let go. Until the reload is over
/// no other leaves, nor is one spent; then the next click fires.
#[test]
fn a_click_fires_one_bolt_and_the_reload_holds_the_next() {
    for held in [1, 90] {
        let mut rig = Rig::crossbow(true, "wrong_twig");
        let sheet = rig.moveset();
        assert_eq!(click(&mut rig, held), 1, "held {held}");
        rig.ticks(20);
        assert_eq!((rig.flying(), rig.left()), (0, 2));
        assert!((rig.lost() - 13.0).abs() < 1e-3, "{}", rig.lost());
        let loading = |rig: &Rig| rig.app.world().get::<Combatant>(rig.body).unwrap().fight.reload(sheet).is_some();
        let mut clicks = 0;
        while loading(&rig) {
            rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
            rig.ticks(1);
            rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.release(ActionClass::Light);
            // The last tick of the reload: a press in the next one is the first that may shoot.
            if loading(&rig) {
                rig.ticks(1);
            }
            clicks += 1;
            assert!(clicks < 200, "never loaded");
            assert_eq!((rig.flying(), rig.left()), (0, 2), "click {clicks}");
        }
        assert!(clicks > 30, "{clicks}");
        rig.ticks(40);
        assert_eq!(rig.left(), 2, "no press of the reload fires late");
        assert_eq!(click(&mut rig, held), 1);
        rig.ticks(20);
        assert!((rig.lost() - 26.0).abs() < 1e-3, "{}", rig.lost());
        assert_eq!(rig.toasts(), 0);
    }
}

/// Arrows on a crossbow: no shot, and the press says why. With the switch off it swings as it always did.
#[test]
fn a_crossbow_takes_no_arrows_and_the_switch_off_is_the_old_one() {
    let mut rig = Rig::crossbow(true, "blunt_twig");
    let crossbow = rig.moveset();
    assert_eq!(click(&mut rig, 1), 0);
    rig.ticks(60);
    assert_eq!((rig.flying(), rig.left(), rig.lost(), rig.toasts()), (0, 3, 0.0, 1));
    let mut off = Rig::crossbow(false, "wrong_twig");
    assert_ne!(off.moveset(), crossbow);
    assert_eq!(click(&mut off, 1), 0);
    off.ticks(60);
    assert_eq!((off.flying(), off.left(), off.lost(), off.toasts()), (0, 3, 0.0, 0));
}

/// A menu over a crossbow held at the aim, or a game loaded in the middle of a click, keeps the bolt.
#[test]
fn a_crossbow_that_loses_its_button_keeps_the_bolt() {
    for loaded in [false, true] {
        let mut rig = Rig::crossbow(true, "wrong_twig");
        let press = |rig: &mut Rig| rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
        press(&mut rig);
        if loaded {
            rig.ticks(5);
            rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.release(ActionClass::Light);
            rig.ticks(1);
            let mut character = rig.app.world_mut().get_mut::<ActionCharacter>(rig.body).unwrap();
            character.state = postcard::from_bytes(&postcard::to_allocvec(&character.state).unwrap()).unwrap();
        } else {
            rig.ticks(60);
            rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.lose(ActionClass::Light);
        }
        rig.ticks(60);
        assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 3, 0.0), "loaded {loaded}");
        rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.release(ActionClass::Light);
        assert_eq!(click(&mut rig, 1), 1);
    }
}

/// The reticle is there from the shot until the crossbow is loaded, closing in all the way; aimed, it stays closed after that.
#[test]
fn the_reticle_closes_in_with_the_reload() {
    let mut rig = Rig::crossbow(true, "wrong_twig");
    rig.look_at(ViewChoice::ThirdPerson, Vec3::new(8.0, 2.5, 20.0));
    assert_eq!(rig.aiming().reticle(), None);
    assert_eq!(click(&mut rig, 1), 1);
    let (mut last, mut ticks) = (0.0, 0);
    while let Some(share) = rig.aiming().reticle() {
        assert!(share > last && share < 1.0, "{share} after {last}");
        (last, ticks) = (share, ticks + 1);
        assert!(ticks < 300, "never loaded");
        rig.ticks(1);
    }
    assert!(ticks > 60 && last > 0.98, "{ticks} ticks, {last}");
    rig.guard(true);
    assert_eq!(rig.aiming().reticle(), Some(1.0), "loaded and aimed");
}

/// A wall between them stops it; the arrow is spent all the same. Another place clears one in the air.
#[test]
fn a_wall_or_another_place_ends_the_flight() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.app.insert_resource(Yard(Some(4.0)));
    rig.draw(90);
    rig.ticks(60);
    assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 2, 0.0));
    rig.app.insert_resource(Yard(None));
    rig.draw(90);
    assert_eq!(rig.flying(), 1);
    rig.app.world_mut().write_message(ClearProjectiles);
    rig.ticks(40);
    assert_eq!((rig.flying(), rig.left(), rig.lost()), (0, 1, 0.0));
}

/// Off in the middle of a draw: that arrow still flies and hits, then the bow is a sword again. Off from the start: a sword,
/// whatever is in the ammunition slot.
#[test]
fn the_switch_off_is_the_old_bow_and_a_draw_under_way_is_finished() {
    let mut rig = Rig::new(true, "blunt_twig");
    let moveset = Rig::moveset;
    let bow = moveset(&rig);
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
    rig.ticks(60);
    rig.app.world_mut().write_message(SetTunable::new("mw.combat.ranged.enabled", "false".to_owned(), SetBy::Console));
    rig.draw(30);
    rig.ticks(100);
    assert_eq!((rig.flying(), rig.left()), (0, 2));
    assert!((rig.lost() - 15.0).abs() < 1e-3, "{}", rig.lost());
    let mut off = Rig::new(false, "blunt_twig");
    assert_eq!(moveset(&off), moveset(&rig));
    assert_ne!(moveset(&off), bow);
    off.draw(90);
    off.ticks(60);
    assert_eq!((off.flying(), off.left(), off.lost(), off.toasts()), (0, 3, 0.0, 0));
}

/// A real flight into a peaceful walker far from the bow: a fighter, hurt once, and the hurt names the player's body as a
/// blade's does (`mw_crime_bevy::witness::file_violence` files the assault from this very message).
#[test]
fn an_arrow_into_a_peaceful_walker_makes_a_fighter_and_names_the_archer() {
    let mut rig = Rig::among_people();
    let npc = rig.walker(mw_actors::NPC_KIND, NPC, FAR_M);
    rig.draw(90);
    let world = rig.app.world();
    assert!(world.get::<NpcFighter>(npc).is_none(), "nobody touched it yet");
    rig.ticks(120);
    let world = rig.app.world();
    assert!(world.get::<NpcFighter>(npc).is_some() && world.get::<StruckByShot>(npc).is_none());
    let Heard { hits, hurts } = rig.heard();
    let [hit] = hits[..] else { panic!("one hit: {hits:?}") };
    assert_eq!((hit.attacker, hit.defender, hit.credit), (rig.body, npc, Some(rig.body)));
    let vitals = world.get::<Combatant>(npc).unwrap().fighter.vitals.health;
    assert!(hit.damage.total() > 0.0 && (vitals.max - vitals.cur - hit.damage.total()).abs() < 1e-3, "{vitals:?}");
    let [hurt] = hurts[..] else { panic!("one hurt: {hurts:?}") };
    assert_eq!((hurt.victim, hurt.by), (npc, Some(rig.body)));
    assert!(hurt.harm > 0.0);
}

/// The archer's body is gone while the arrow flies: it hits all the same, and the messages still say whose it was.
#[test]
fn an_arrow_outlives_its_archer_and_still_names_it() {
    let mut rig = Rig::among_people();
    let npc = rig.walker(mw_actors::NPC_KIND, NPC, FAR_M);
    rig.draw(90);
    rig.app.world_mut().despawn(rig.body);
    rig.ticks(120);
    let Heard { hits, hurts } = rig.heard();
    assert_eq!(hits.iter().map(|h| (h.attacker, h.credit)).collect::<Vec<_>>(), [(rig.body, Some(rig.body))]);
    assert_eq!(hurts.iter().map(|h| (h.victim, h.by)).collect::<Vec<_>>(), [(npc, Some(rig.body))]);
}

/// The hands are bare by the time the arrow lands: its hit still says what shot it.
#[test]
fn an_arrow_lands_with_the_skill_it_left_with() {
    let mut rig = Rig::among_people();
    rig.walker(mw_actors::NPC_KIND, NPC, FAR_M);
    rig.draw(90);
    assert_eq!(rig.flying(), 1);
    let mut avatars = rig.app.world_mut().query_filtered::<&mut Character, With<ChildOf>>();
    for mut avatar in avatars.iter_mut(rig.app.world_mut()) {
        if let Character::Record { state, .. } = &mut *avatar {
            state.held = None;
        }
    }
    rig.ticks(120);
    let notes: Vec<_> = rig.heard().hits.iter().map(|h| h.note).collect();
    assert_eq!(notes, [Some(mw_player_bevy::skill_use::shot_note(WeaponType::MarksmanBow))]);
}

/// A creature whose rig has no sheet never becomes a fighter: its hit waits as long as the tunable says, then it is dropped,
/// the mark goes, and nothing lands later. Another place drops both at once.
#[test]
fn a_hit_on_a_body_that_never_fights_is_dropped_and_leaves_no_mark() {
    let mut rig = Rig::among_people();
    let rat = rig.walker(mw_actors::CREATURE_KIND, "rat", FAR_M);
    let marked = |rig: &Rig| rig.app.world().get::<StruckByShot>(rat).is_some();
    let waiting = |rig: &Rig| rig.app.world().resource::<ShotsInFlight>().landing.len();
    let until_struck = |rig: &mut Rig| {
        rig.draw(90);
        (0..120).find(|_| {
            rig.ticks(1);
            marked(rig)
        })
    };
    until_struck(&mut rig).expect("it is struck");
    rig.ticks(20);
    assert!(marked(&rig) && waiting(&rig) == 1, "0.5 s are 30 ticks");
    rig.ticks(15);
    assert!(!marked(&rig) && waiting(&rig) == 0);
    rig.ticks(60);
    until_struck(&mut rig).expect("it is struck again");
    rig.app.world_mut().write_message(ClearProjectiles);
    rig.ticks(2);
    assert!(!marked(&rig) && waiting(&rig) == 0);
    rig.ticks(60);
    assert!(rig.heard().hits.is_empty() && rig.app.world().get::<Combatant>(rat).is_none());
}

/// Both views aim at what the middle of their picture covers: the same spot on a wall, the same body in front of it, and the
/// arrow gets there. Between the third-person camera and the player, something is no target.
#[test]
fn both_views_aim_at_what_they_look_at_and_the_arrow_gets_there() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.app.insert_resource(Yard(Some(20.0)));
    let (spot, chest) = (Vec3::new(3.0, 2.5, 20.0), Vec3::new(0.0, 1.2, 8.0));
    for view in [ViewChoice::FirstPerson, ViewChoice::ThirdPerson] {
        rig.look_at(view, spot);
        let aim = rig.aim().expect("a bow is out");
        assert!(aim.distance(spot) < 0.05, "{view:?}: {aim}");
        rig.look_at(view, chest);
        let aim = rig.aim().unwrap();
        assert!(aim.distance(chest) < 0.6 && aim.z < chest.z, "the body's near side, {view:?}: {aim}");
        let before = rig.lost();
        rig.draw(90);
        rig.ticks(40);
        assert!(rig.lost() > before, "{view:?}: it hits what was aimed at");
        rig.ticks(60);
    }
    // Someone right behind the player, in the picture's middle.
    let behind = rig.app.world_mut().get::<ActionBody>(rig.target).unwrap().clone();
    let mut near = behind;
    near.loco.position = WorldPos::ORIGIN.offset(Vec3::Z * -1.2);
    rig.app.world_mut().entity_mut(rig.target).insert(near);
    rig.look_at(ViewChoice::ThirdPerson, spot);
    assert!(rig.aim().unwrap().distance(spot) < 0.05);
}

/// Nothing under the middle of the screen: the point as far as the trace goes, live. A lock wins over what the camera looks
/// at. Without a bow out there is no aim.
#[test]
fn nothing_hit_is_the_far_point_the_lock_wins_and_a_sword_never_aims() {
    let mut rig = Rig::new(true, "blunt_twig");
    let sky = Vec3::new(30.0, 60.0, 80.0);
    for (view, far) in [(ViewChoice::FirstPerson, 200.0), (ViewChoice::ThirdPerson, 80.0)] {
        rig.app.world_mut().write_message(SetTunable::new("combat.delivery.aim.trace_max_m", far.to_string(), SetBy::Console));
        rig.look_at(view, sky);
        let from_muzzle = (rig.aim().unwrap() - Vec3::Y * 1.4).length();
        assert!((from_muzzle - far).abs() < 1.0, "{view:?}: {from_muzzle}");
    }
    rig.app.world_mut().entity_mut(rig.target).insert(Lockable { aim_height: 1.1 });
    rig.look_at(ViewChoice::ThirdPerson, Vec3::new(1.5, 1.2, 8.0));
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.request_lock(LockRequest::Toggle);
    rig.ticks(3);
    assert!(rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.lock.is_some(), "locked");
    let aim = rig.aim().unwrap();
    assert!(aim.distance(Vec3::new(0.0, 1.1, 8.0)) < 1e-3, "{aim}");
    *rig.app.world_mut().get_mut::<Stance>(rig.body).unwrap() = Stance::Sheathed;
    rig.ticks(2);
    assert_eq!(rig.aim(), None);
}

/// The slider's multiple on the record's own drop, for the arrows after it.
#[test]
fn the_gravity_multiple_scales_what_the_next_arrow_drops() {
    for (value, want) in [("1", 0.35), ("0", 0.0), ("2", 0.7)] {
        let mut rig = Rig::new(true, "blunt_twig");
        rig.app.world_mut().write_message(SetTunable::new("mw.combat.ranged.gravity_mult", value.to_owned(), SetBy::Console));
        rig.draw(90);
        let scale = rig.app.world().resource::<Projectiles>().0.iter().next().expect("it flies").1.spec.gravity_scale;
        assert!((scale - want).abs() < 1e-5, "{value}: {scale}");
    }
}

use mw_player_bevy::aiming::PlayerAim;
use sf_camera::AimStage;

impl Rig {
    fn guard(&mut self, held: bool) {
        let mut input = self.app.world_mut().get_mut::<PlayerInput>(self.body).unwrap();
        if held { input.sampler.press(ActionClass::Guard) } else { input.sampler.release(ActionClass::Guard) }
        self.ticks(3);
    }

    fn cam(&mut self) -> PlayerCamera {
        self.app.world_mut().query::<&PlayerCamera>().single(self.app.world()).unwrap().clone()
    }

    fn aiming(&self) -> PlayerAim {
        *self.app.world().resource::<PlayerAim>()
    }

    fn yaw(&self) -> f32 {
        self.app.world().get::<ActionBody>(self.body).unwrap().loco.motion.yaw
    }
}

/// Guard with the bow aims, in both views, at the same spot and with the body turned to it, drawing or not, and never ends the
/// draw, whose share runs from 0 to 1; a dodge does. With the sword it guards, and nothing aims.
#[test]
fn guard_aims_a_bow_and_guards_with_a_sword() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.app.insert_resource(Yard(Some(20.0)));
    let spot = Vec3::new(8.0, 2.5, 20.0);
    for view in [ViewChoice::ThirdPerson, ViewChoice::FirstPerson] {
        rig.look_at(view, spot);
        assert_eq!(rig.aiming(), PlayerAim::default());
        rig.guard(true);
        rig.look_at(view, spot);
        assert_eq!((rig.aiming().stage, rig.aiming().reticle()), (AimStage::Aim, Some(0.0)));
        assert!(rig.aim().unwrap().distance(spot) < 0.05, "{view:?}: {:?}", rig.aim());
        assert!((rig.yaw() - rig.cam().look().yaw).abs() < 0.01, "{view:?}: the body faces the view, {}", rig.yaw());
        rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
        let mut last = 0.0;
        for _ in 0..100 {
            rig.ticks(1);
            let drawn = rig.aiming().drawn;
            assert!(drawn >= last, "{view:?}: {drawn} after {last}");
            last = drawn;
        }
        assert!((last - 1.0).abs() < 1e-6, "{view:?}: {last}");
        rig.guard(false);
        rig.guard(true);
        assert!((rig.aiming().drawn - 1.0).abs() < 1e-6, "still drawn");
        rig.guard(false);
        let mut input = rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap();
        input.sampler.press(ActionClass::Dodge);
        rig.ticks(3);
        assert!(rig.aiming().drawn == 0.0 && rig.aiming().stage == AimStage::Off, "{view:?}: a dodge ends it");
        let mut input = rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap();
        input.sampler.release(ActionClass::Dodge);
        input.sampler.release(ActionClass::Light);
        rig.ticks(90);
    }
    let mut rig = Rig::new(false, "blunt_twig");
    rig.look_at(ViewChoice::ThirdPerson, spot);
    rig.guard(true);
    assert_eq!((rig.aiming(), rig.cam().aim, rig.aim()), (PlayerAim::default(), AimStage::Off, None));
    let mov = rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.mov;
    assert_eq!(mov, RuleKey::of("sword_1h.guard"), "the sword's guard is up");
}

/// Locked, a draw is the lock's; Guard takes the shot to the screen's middle and gives it back; the lock never breaks.
#[test]
fn guard_overrides_the_lock_while_it_is_held() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.app.world_mut().entity_mut(rig.target).insert(Lockable { aim_height: 1.1 });
    rig.look_at(ViewChoice::ThirdPerson, Vec3::new(1.5, 1.2, 8.0));
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.request_lock(LockRequest::Toggle);
    rig.app.world_mut().get_mut::<PlayerInput>(rig.body).unwrap().sampler.press(ActionClass::Light);
    rig.ticks(5);
    let chest = Vec3::new(0.0, 1.1, 8.0);
    assert!(rig.aiming().locked && rig.cam().aim == AimStage::Off && rig.aim().unwrap().distance(chest) < 1e-3);
    rig.guard(true);
    let aside = Vec3::new(12.0, 3.0, 14.0);
    rig.look_at(ViewChoice::ThirdPerson, aside);
    assert!(rig.app.world().get::<ActionCharacter>(rig.body).unwrap().state.lock.is_some(), "the lock stays");
    assert_eq!(rig.cam().aim, AimStage::Aim);
    assert!(rig.aim().unwrap().normalize().dot(aside.normalize()) > 0.99, "{:?}", rig.aim());
    rig.guard(false);
    assert!(rig.aim().unwrap().distance(chest) < 1e-3, "back to the lock");
}

/// However an aim ends, the camera is exactly the one from before.
#[test]
fn the_camera_is_its_old_self_however_the_aim_ends() {
    let far = Vec3::new(0.0, 2.0, 60.0);
    for end in ["let go", "sheathe", "death", "view", "switch"] {
        let mut rig = Rig::new(true, "blunt_twig");
        rig.app.insert_resource(Yard(Some(90.0)));
        rig.look_at(ViewChoice::ThirdPerson, far);
        let before = *rig.cam().pose().unwrap();
        rig.guard(true);
        rig.ticks(60);
        assert!(rig.cam().pose().unwrap().arm_length < before.arm_length * 0.7, "{end}: closer");
        match end {
            "let go" => rig.guard(false),
            "sheathe" => *rig.app.world_mut().get_mut::<Stance>(rig.body).unwrap() = Stance::Sheathed,
            "death" => rig.app.world_mut().get_mut::<Combatant>(rig.body).unwrap().fighter.vitals.health.cur = 0.0,
            "switch" => _ = rig.app.world_mut().write_message(SetTunable::new("mw.combat.ranged.enabled", "false", SetBy::Console)),
            _ => {
                let mut q = rig.app.world_mut().query::<&mut PlayerCamera>();
                q.single_mut(rig.app.world_mut()).unwrap().set_view(ViewChoice::FirstPerson);
                rig.ticks(5);
                assert!(rig.cam().fov_widening() < 0.0, "first person: narrower");
                rig.guard(false);
                rig.ticks(60);
                assert_eq!(rig.cam().fov_widening().to_bits(), 0.0_f32.to_bits());
                q.single_mut(rig.app.world_mut()).unwrap().set_view(ViewChoice::ThirdPerson);
            }
        }
        rig.ticks(240);
        assert_eq!(rig.cam().aim, AimStage::Off, "{end}");
        let after = *rig.cam().pose().unwrap();
        assert!((after.arm_length.to_bits(), after.look) == (before.arm_length.to_bits(), before.look), "{end}: {after:?} {before:?}");
    }
}

/// The numbers are the store's, live.
#[test]
fn the_aiming_cameras_numbers_are_live() {
    let mut rig = Rig::new(true, "blunt_twig");
    rig.look_at(ViewChoice::ThirdPerson, Vec3::new(0.0, 2.0, 60.0));
    for (name, value) in [("shoulder_m", "0.9"), ("draw_arm", "0.6"), ("aim_arm", "0.3"), ("blend_s", "0.2"), ("fp_narrow", "0.4")] {
        rig.app.world_mut().write_message(SetTunable::new(format!("camera.aim.{name}"), value, SetBy::Console));
    }
    rig.ticks(3);
    let want = sf_camera::AimParams { shoulder: 0.9, draw_arm: 0.6, aim_arm: 0.3, halflife: 0.2, narrow: 0.4 };
    assert_eq!(rig.cam().params.aim, want);
}

impl Rig {
    /// An enemy 12 m ahead who holds `weapon` and carries 3 of `ammo`, out for the player.
    fn shooter(&mut self, weapon: &str, ammo: &str) -> Entity {
        self.app.world_mut().write_message(SetTunable::new("mw.combat.ranged.npc.enabled", "true".to_owned(), SetBy::Console));
        let who = self.walker(mw_actors::NPC_KIND, NPC, 12.0);
        let world = self.app.world_mut();
        let model = sf_vfs::VfsPath::new("a.nif").unwrap();
        let held = HeldItem { item: RecordId::new(weapon), model, hand: Hand::Main, drawn: None, sheathed: None, light: None };
        let mut character = world.get_mut::<Character>(who).unwrap();
        let Character::Record { state, .. } = &mut *character else { unreachable!() };
        state.held = Some(vec![held]);
        let quiver = Quiver { ammo: RecordId::new(ammo), left: 3 };
        world.entity_mut(who).insert((quiver, NpcEngage { target: Some(PLAYER_CHARACTER) }, DuelistSteer));
        who
    }

    /// The next shot in the air, within 10 s.
    fn next_shot(&mut self) -> crate::shot::Flying {
        for _ in 0..600 {
            self.ticks(1);
            let shots = self.app.world().resource::<ShotsInFlight>();
            if let Some(f) = (0..64).find_map(|token| shots.get(token)) {
                return f.clone();
            }
        }
        panic!("nothing flew");
    }
}

/// An enemy's arrow is worth its own skill and strength, not the player's, and comes out of its quiver.
#[test]
fn an_enemys_shot_is_its_own() {
    let mut rig = Rig::among_people();
    let who = rig.shooter("bent_stick", "blunt_twig");
    let shot = rig.next_shot();
    assert_eq!((shot.by, shot.ammo.as_str(), rig.left()), (who, "blunt_twig", 3));
    let world = rig.app.world();
    assert_eq!(world.get::<Quiver>(who).unwrap().left, 2);
    let (records, params) = (world.resource::<DefenseRecords>(), &world.resource::<combat::ModernRules>().0.params);
    let table = &world.resource::<sf_stats_bevy::StatTableRes>().0;
    let weapon = |id: &str| records.db().get::<Weapon>(&RecordId::new(id)).unwrap();
    let worth = |stats: &Stats| {
        let bow = defense::attack_stats(records, weapon("bent_stick"), Some((stats, table)), params);
        mw_combat::ranged::power(&bow, &defense::weapon_stats(weapon("blunt_twig")), 1.0, params).damage
    };
    let players = world.iter_entities().find_map(|e| e.get::<PlayerCharacter>().and(e.get::<Stats>())).expect("the player's sheet");
    assert_eq!(shot.shot.power.damage, worth(world.get::<Stats>(who).unwrap()));
    assert_ne!(shot.shot.power.damage, worth(players), "the two differ, so the test can tell");
}

/// What throws itself comes out of the quiver as well, by the shipped table of its sheet.
#[test]
fn an_enemy_throws_what_it_holds() {
    let mut rig = Rig::among_people();
    let who = rig.shooter("flung_stick", "flung_stick");
    let shot = rig.next_shot();
    assert_eq!((shot.by, shot.ammo.as_str(), rig.left()), (who, "flung_stick", 3));
    assert_eq!(rig.app.world().get::<Quiver>(who).unwrap().left, 2);
}
