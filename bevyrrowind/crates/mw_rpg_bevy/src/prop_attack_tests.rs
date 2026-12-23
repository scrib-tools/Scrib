//! From the attack button to the loot on the ground (C14): the made-up box `old_box` holds three made-up coins, somebody stands
//! behind it, and the player swings or shoots. Every step is the game's own chain; only the blade's way is written here, for there are
//! no clips.

use mw_interaction::breakable::{Source as BreakSource, destructible_def, material};
use mw_interaction::{BreakFacts, BreakParams, Eligibility, LOOSE_STATE_OWNER, LooseItem, SpillParams, damage_rules};
use mw_scripts_bevy::{ActivePlacement, ActivePlacements};
use sf_combat::SocketTracks;
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::{Frame, InteractableDef};
use sf_interaction_bevy::{BlowLanded, Destroyed, DestructionRules, Destructibles, IndexChange, InteractionPlugin};
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_records::SourceId;
use sf_world::{IndexedPlacement, Partition, Placement, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{PlacementSpawners, WorldOverlay};
use tes3::esp::{Container, MiscItem};

use super::*;
use crate::bash::{BashSettings, PLAYER_USER};

const BOX: PlacementId = PlacementId(70);
const MODEL: &str = "o\\contain_crate_made_up.nif";

pub(super) fn define(db: &mut RecordDb, src: SourceId) {
    let coin = MiscItem { id: "bent_coin".into(), mesh: "m\\bent_coin.nif".into(), ..Default::default() };
    db.define(src, RecordId::new("bent_coin"), coin).unwrap();
    let inventory = vec![(3, "bent_coin".to_owned().into())];
    let held = Container { id: "old_box".into(), mesh: MODEL.into(), inventory, ..Default::default() };
    db.define(src, RecordId::new("old_box"), held).unwrap();
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("made_up")
}

/// The blade before the shoulder, level, from the right to the left within the strike's window.
const LEVEL: &str = r"[(t: 0.0, at: (-0.3, 1.25, 0.2), turn: (110.0, 0.0, 0.0)), (t: 0.55, at: (-0.3, 1.25, 0.3), turn: (110.0, 0.0, 0.0)),
    (t: 0.8, at: (0.2, 1.25, 0.3), turn: (240.0, 0.0, 0.0))]";

/// The player with `weapon` in hand, the box `half` big standing on the ground with its middle `z` m ahead, somebody 1.3 m ahead.
fn yard(weapon: &str, half: f32, z: f32) -> Rig {
    yard_with(weapon, "blunt_twig", half, z)
}

/// The same with 3 of `ammo`.
fn yard_with(weapon: &str, ammo: &str, half: f32, z: f32) -> Rig {
    let mut rig = Rig::armed(weapon, true, ammo, |app, _| {
        app.add_plugins(InteractionPlugin)
            .init_resource::<Physics>()
            .init_resource::<PhysicsStreaming>()
            .init_resource::<BashSettings>()
            .init_resource::<PlacementSpawners>()
            .init_resource::<ActivePlacements>()
            .init_resource::<WorldOverlay>()
            .init_resource::<Broken>();
        crate::breakable::add(app, |_| SpillParams::default());
        crate::prop_blows::add(app);
        app.add_systems(Update, note);
    });
    let app = &mut rig.app;
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let paths: Vec<String> = sheet.slots.iter().map(|(slot, _)| format!("\"{slot}\": {LEVEL}")).collect();
    app.world_mut().resource_mut::<CombatData>().sockets = SocketTracks::from_ron(&format!("{{{}}}", paths.join(",")), &|_| Some(0.8)).unwrap();
    let mut rules = DestructionRules::default();
    damage_rules(&BreakParams::default()).into_iter().for_each(|(k, m, f)| rules.set(k, m, f));
    app.insert_resource(rules);
    let user = sf_interaction_bevy::InteractionUser { user: PLAYER_USER, actor: sf_script_bevy::PLAYER, priority: Default::default(), tags: Default::default() };
    app.world_mut().entity_mut(rig.body).insert(user);
    let pose = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, half, z)), ..WorldTransform::IDENTITY };
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let body = physics.insert(&ws(), &BodyDesc::fixed(pose, ShapeRef::Box(Vec3::splat(half)), Layer::STATIC));
    physics.worlds.set_active(Some(ws()));
    physics.world_mut(&ws()).unwrap().refresh_queries();
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws(), BOX, body);
    let facts = BreakFacts { source: BreakSource::Container, id: "old_box", model: MODEL, organic: false, activate_script: false, named_by_script: false };
    let (classes, _) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    let Eligibility::Breakable(breakable) = classes.classify(&facts) else { panic!("a crate's model") };
    let id = RecordId::new("old_box");
    let destructible = destructible_def(&id, &breakable, &BreakParams::default());
    let def = InteractableDef { id: id.clone(), slots: Vec::new(), verbs: Default::default(), material: Some(material::WOOD), destructible, carry: None, adverts: Vec::new() };
    app.world_mut().write_message(IndexChange::Insert { placement: BOX, def: Arc::new(def), object: Frame::default(), owner: Entity::PLACEHOLDER, disabled: Default::default() });
    let cell_entity = app.world_mut().spawn_empty().id();
    let class = mw_world::source::CONTAINER;
    let placement = Placement { id: BOX, base: RecordRef::new("CONT", "old_box"), model: None, transform: pose, class, flags: PlacementFlags::empty() };
    let placement = IndexedPlacement { placement, radius: half };
    app.world_mut().resource_mut::<ActivePlacements>().0.insert(BOX, ActivePlacement { placement, worldspace: ws(), cell: Default::default(), cell_entity });
    app.world_mut().get_mut::<ActionBody>(rig.target).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::Z * 1.3);
    rig.ticks(2);
    rig
}

/// Everything that landed on an object and everything that broke.
#[derive(Resource, Default)]
struct Broken(Vec<BlowLanded>, Vec<Destroyed>);

fn note(mut landed: MessageReader<BlowLanded>, mut broke: MessageReader<Destroyed>, mut out: ResMut<Broken>) {
    out.0.extend(landed.read().copied());
    out.1.extend(broke.read().copied());
}

impl Rig {
    fn gone(&self) -> bool {
        self.app.world().resource::<Destructibles>().get(BOX).is_none_or(|d| d.gone)
    }

    /// What lies on the ground: the item and how many.
    fn loot(&self) -> Vec<(String, u32)> {
        let overlay = self.app.world().resource::<WorldOverlay>().0.read().unwrap();
        let placed = overlay.apply(&ws(), Partition::Single, Default::default(), &[]);
        let count = |id| LooseItem::decode(overlay.state(id, LOOSE_STATE_OWNER)?).map(|l| l.count);
        placed.iter().filter_map(|p| Some((p.placement.base.id.as_str().to_owned(), count(p.placement.id)?))).collect()
    }

    /// One press of the attack button and the whole swing.
    fn swing(&mut self) {
        self.draw(4);
        self.ticks(80);
    }

    fn check_the_broken_box(&self) {
        let Broken(landed, broke) = self.app.world().resource::<Broken>();
        assert!(broke.len() == 1 && broke[0].0.culprit == Some(PLAYER_USER), "{broke:?}");
        assert!(landed.iter().all(|l| l.material == Some(material::WOOD) && l.culprit == Some(PLAYER_USER)), "{landed:?}");
        assert_eq!(self.loot(), vec![("bent_coin".to_owned(), 3)]);
        assert!(self.app.world().resource::<ActivePlacements>().0.is_empty());
    }
}

/// How many presses it takes, the first one's loss of whoever stands behind it, and whether a press is one blow.
fn presses(rig: &mut Rig) -> (usize, f32) {
    let mut lost = 0.0;
    for n in 1..40 {
        rig.swing();
        if n == 1 {
            lost = rig.lost();
        }
        assert_eq!(rig.app.world().resource::<Broken>().0.len(), n, "a press is one blow");
        if rig.gone() {
            return (n, lost);
        }
    }
    panic!("it never breaks");
}

#[test]
fn the_attack_button_breaks_a_low_crate_and_its_loot_lies_on_the_ground() {
    let mut rig = yard("flat_stick", 0.4, 1.0);
    let (n, _) = presses(&mut rig);
    rig.check_the_broken_box();
    println!("a level swing at 1.25 m, a crate 0.8 m high: {n} presses");
    // Who stands behind one is hit as if it were not there.
    let mut rig = yard("flat_stick", 0.3, 0.65);
    let (_, lost) = presses(&mut rig);
    rig.check_the_broken_box();
    let mut without = yard("flat_stick", 0.3, -3.0);
    without.swing();
    assert!(lost > 0.0 && (without.lost() - lost).abs() < 1e-4, "{lost} against {}", without.lost());
}

#[test]
fn a_level_swing_passes_over_it_without_the_fan_under_the_blade() {
    let mut rig = yard("flat_stick", 0.4, 1.0);
    rig.set("interact.blow.low_m", 0.0);
    rig.swing();
    assert!(rig.app.world().resource::<Broken>().0.is_empty(), "measured: the blade's own way misses a low crate");
}

/// `n` more of `item` in the player's pack.
fn give(rig: &mut Rig, item: &str, count: u32) {
    let add = RpgCommand::AddItem { holder: Holder::Player(PlayerId::HOST), item: RecordId::new(item), count, attrs: Attrs::new() };
    rig.app.world_mut().resource_mut::<Rpg>().state.pc.apply(add).unwrap();
}

/// Shoots until the box is gone; how many it took. Each one is a blow, over however many ticks it flies.
fn shots(rig: &mut Rig) -> usize {
    for n in 1..40 {
        rig.draw(90);
        rig.ticks(60);
        assert_eq!(rig.flying(), 0);
        assert_eq!(rig.app.world().resource::<Broken>().0.len(), n, "a shot is one blow");
        if rig.gone() {
            return n;
        }
    }
    panic!("it never breaks");
}

#[test]
fn arrows_and_throws_that_strike_a_crate_break_it() {
    for (weapon, ammo) in [("bent_stick", "blunt_twig"), ("flung_stick", "flung_stick")] {
        // The box is 1.8 m high, its near side what stops the flight; whoever stands behind it feels nothing.
        let mut rig = yard_with(weapon, ammo, 0.9, 5.0);
        rig.app.world_mut().get_mut::<ActionBody>(rig.target).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::Z * 8.0);
        rig.app.insert_resource(Yard(Some(4.1)));
        give(&mut rig, ammo, 40);
        let n = shots(&mut rig);
        rig.check_the_broken_box();
        assert_eq!(rig.lost(), 0.0);
        assert!(rig.app.world().resource::<Broken>().0.iter().all(|l| l.kind == mw_interaction::breakable::kind::ARROW && l.normal.z < -0.9));
        println!("{weapon}: {n} shots");
    }
}

#[test]
fn an_arrow_breaks_what_it_passes_and_flies_on() {
    // Nothing stops this flight: how it is with a light loose thing.
    let mut rig = yard_with("bent_stick", "blunt_twig", 0.9, 5.0);
    rig.app.world_mut().get_mut::<ActionBody>(rig.target).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::Z * 8.0);
    rig.draw(90);
    rig.ticks(60);
    assert_eq!(rig.app.world().resource::<Broken>().0.len(), 1);
    assert!((rig.lost() - 15.0).abs() < 1e-3, "{}", rig.lost());
    // Behind the last one it reached, or cleared away: no blow.
    let mut rig = yard_with("bent_stick", "blunt_twig", 0.9, 12.0);
    rig.app.world_mut().get_mut::<ActionBody>(rig.target).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::Z * 8.0);
    rig.draw(90);
    rig.ticks(60);
    assert!(rig.lost() > 0.0 && rig.app.world().resource::<Broken>().0.is_empty());
    let mut rig = yard_with("bent_stick", "blunt_twig", 0.9, 12.0);
    rig.app.world_mut().get_mut::<ActionBody>(rig.target).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::Z * -8.0);
    rig.draw(90);
    assert_eq!(rig.flying(), 1);
    rig.app.world_mut().write_message(ClearProjectiles);
    rig.ticks(60);
    assert!(rig.app.world().resource::<Broken>().0.is_empty());
}
