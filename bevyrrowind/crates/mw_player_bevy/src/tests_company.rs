//! Who walks with the player while a weapon is out: the real [`promote`](crate::npc_fighters) makes fighters of everyone
//! near it, and the game's own directive drive, corridor, combat glue and door party keep the followers with the player.
//! A flat room as navmesh in both places, a real `Streaming` over an outside and an inside; bodies as the walkers'
//! `attach` leaves them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::entity_disabling::Disabled;
use bevy_math::{DVec3, Quat};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use mw_ai::MorrowindPolicy;
use mw_game_core::doors::ARRIVAL_EYE_M;
use mw_game_core::player::HOST_KEY;
use mw_walkers_bevy::crossing::BodyCell;
use mw_walkers_bevy::directive_drive::DirectiveDrive;
use mw_walkers_bevy::follow_doors::travel_company;
use mw_walkers_bevy::poses::{ActorPoseHook, ResidentActors};
use mw_walkers_bevy::walkers::{ActionDriven, ActorSpace};
use sf_ai::{CombatConfig, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, HostileReason, PerceptClock, PerceptTarget};
use sf_ai_bevy::{AiActor, AiAwareness, AiCombat, AiDirectives, AiFleeRequest, AiFlight, AiFlightConfig, AiHostilities, AiWalks};
use sf_character::OutfitKey;
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, OutfitCacheKey, SmoothBodies};
use sf_combat_bevy::Combatant;
use sf_combat_bevy::npc::NpcEngage;
use sf_controller_bevy::{MoveIntent, Mover};
use sf_coords::WorldTransform;
use sf_nav::{GridBackend, GridCell, GridConfig, PolyFlags, QueryFilter};
use sf_nav_bevy::{NavCorridor, NavCorridorPlugin, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_records::RecordId;
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::{ActorKey, StatOwner};
use sf_world::{
    IndexParams, IndexedPlacement, Location, MemoryIndex, Partition, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef,
    RingConfig, RingRadii, SchedulerConfig, WorldspaceId,
};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, FadeTransition, PlacementSpawner, PlacementSpawners, SpawnCx, StartTravel, Streaming, StreamingAnchor, StreamingConfig,
    StreamingSystems, TravelArrived, WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use super::*;
use crate::npc_fighters::NpcFighter;
use crate::tests::Statics;
use crate::tests_npc::{armed_with, frames, tap_f};
use crate::vitals::testing::sheet;

const PARTITION: Partition = Partition::STREAMING;
/// Who walks with the player.
const FRIEND: PlacementId = PlacementId(42);
/// Who stands about, 3 m from the friend.
const STRANGER: PlacementId = PlacementId(43);
/// Somebody the inside needs so that it has a list.
const FILLER: PlacementId = PlacementId(44);
/// The walkers' walk, m/s.
const WALK: f32 = 1.6;
/// Where a follower stands, with its hysteresis (`ai.follow.*`), and a glide.
const BESIDE_M: f32 = 4.6;

fn outside() -> WorldspaceId {
    mw_world::ids::exterior()
}

fn inside() -> WorldspaceId {
    WorldspaceId::new("a made-up cellar")
}

fn at(x: f64, z: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, 0.0, z))
}

/// The player's spot in the room outside.
fn home() -> WorldPos {
    at(10.0, 12.0)
}

/// Behind the door.
fn landing() -> Location {
    Location::new(inside(), at(24.0, 12.0))
}

/// A body as `attach` leaves it, with its sheet.
struct Bodies(BTreeMap<PlacementId, Stats>);

/// The rig entities of a body: enough for [`promote`](crate::npc_fighters).
pub(crate) fn dressed(body: Entity) -> CharacterBody {
    let key = OutfitCacheKey { skeleton: "human".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    CharacterBody { body, skeleton: "human".into(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() }
}

fn mover(feet: WorldPos, origin: WorldPos) -> Mover {
    Mover::new(feet, 0.0, feel::mover_params(), origin)
}

impl PlacementSpawner for Bodies {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        let id = p.placement.id;
        let key = ActorKey(id.0);
        let body = world.spawn(Transform::IDENTITY).id();
        let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
        world.spawn((
            (CharacterPlacement(id), Character::record(mw_actors::NPC_KIND, RecordId::new("somebody")), dressed(body), self.0[&id].clone()),
            (mover(p.placement.transform.pos, PARTITION.cell_origin(cx.cell)), MoveIntent::default(), cx.local),
            (AiActor(key), mw_walkers_bevy::sight::observer(1.8), DirectiveDrive::default()),
            NavCorridor::new(key, mw_bake::nav::HUMANOID, cx.worldspace.clone(), WALK).with_filter(filter),
            (ActorSpace(cx.worldspace.clone()), BodyCell { worldspace: cx.worldspace.clone(), cell: cx.cell }),
            ChildOf(cx.parent),
        ));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
}

/// A flat 40 m room in both places.
fn navmesh() -> NavMeshes {
    let mut backend = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 40 }).unwrap();
    let row = ".".repeat(40);
    let rows = [row.as_str(); 40];
    for ws in [outside(), inside()] {
        backend
            .insert_rows(&ws, mw_bake::nav::HUMANOID, 0.5, &rows, |c| {
                (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK))
            })
            .unwrap();
    }
    NavMeshes(Box::new(backend))
}

fn index_of(ws: WorldspaceId, people: &[(PlacementId, WorldPos)], index: &mut MemoryIndex) {
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let placements: Vec<Placement> = people
        .iter()
        .map(|(id, pos)| Placement {
            id: *id,
            base: RecordRef::new("NPC_", "somebody"),
            model: None,
            transform: WorldTransform { pos: *pos, rotation: Quat::IDENTITY, scale: Vec3::ONE },
            class: PlacementClass::Actor,
            flags: PlacementFlags::empty(),
        })
        .collect();
    let (pages, _) = sf_world::build_pages(&params, placements, &|_| None);
    let directory = sf_world::build_directory(ws, &params, &pages);
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
}

/// Where a fighter stood last: `attach` builds its walker there once it is none any more.
#[derive(Component)]
struct Stood(WorldPos, WorldPos);

fn stood(bodies: Query<(Entity, &ActionBody), With<NpcFighter>>, mut commands: Commands) {
    for (e, b) in &bodies {
        commands.entity(e).insert(Stood(b.loco.position, b.frame_origin));
    }
}

#[allow(clippy::type_complexity)]
fn attach(bodies: Query<(Entity, &Stood), (Without<Mover>, Without<ActionBody>, Without<ActionDriven>)>, mut commands: Commands) {
    for (e, s) in &bodies {
        commands.entity(e).insert((mover(s.0, s.1), MoveIntent::default(), DirectiveDrive::default()));
    }
}

struct Scene {
    app: App,
    player: Entity,
    visual: Entity,
}

/// The armed player (weapon away) with the friend 3 m beside them.
fn scene() -> Scene {
    let (mut app, player) = armed_with(|app| {
        mw_walkers_bevy::sight::add::<Statics>(app);
        app.add_plugins((AssetPlugin::default(), MeshPlugin)).init_asset::<StandardMaterial>();
        app.add_plugins((NavPlugin, NavQueryPlugin, NavCorridorPlugin)).insert_resource(navmesh());
        app.insert_resource(mw_walkers_bevy::walkers::Pathgrids(Arc::default()));
        mw_walkers_bevy::walkers::add_drive(app, mw_ai::wander_library());
        let mut index = MemoryIndex::new();
        index_of(outside(), &[(FRIEND, home().offset(Vec3::X * 3.0)), (STRANGER, home().offset(Vec3::X * 5.5))], &mut index);
        index_of(inside(), &[(FILLER, at(2.0, 38.0))], &mut index);
        let ring = RingRadii::new(60.0, 70.0);
        let rings = RingConfig { active: ring, near: ring, far: RingRadii::new(100.0, 120.0), ..RingConfig::default() };
        let config = StreamingConfig { scheduler: SchedulerConfig { rings, ..SchedulerConfig::default() }, ..StreamingConfig::default() };
        app.add_plugins(WorldStreamingPlugin { config })
            .insert_resource(WorldIndexSource(Arc::new(index)))
            .insert_resource(ActiveWorldspace(Some(outside())))
            .init_resource::<ResidentActors>()
            .init_resource::<AiHostilities>()
            .add_systems(FixedUpdate, stood.after(ActionSystems::Move))
            .add_systems(Update, attach);
        mw_walkers_bevy::follow_doors::add(app);
    });
    let sheets = [FRIEND, STRANGER, FILLER].map(|id| (id, sheet(&app, StatOwner::Actor(ActorKey(id.0)), [500.0, 0.0, 100.0])));
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Actor, Arc::new(ActorPoseHook(Arc::new(Bodies(sheets.into())))));
    app.insert_resource(spawners);
    app.world_mut().resource_mut::<FadeTransition>().fade_secs = 0.02;
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(home(), 0.0);

    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &outside()).root;
    let (cell, transform) = to_grid(home());
    let visual = app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root))).id();
    let gameplay = app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root))).id();
    // The player's body and its anchor go where the travel puts them (`crate::arrive`).
    let go = move |mut arrived: MessageReader<TravelArrived>,
                   mut bodies: Query<&mut ActionBody>,
                   registry: Res<WorldspaceRegistry>,
                   mut commands: Commands| {
        for t in arrived.read() {
            let feet = t.to.pos.offset(Vec3::NEG_Y * ARRIVAL_EYE_M);
            bodies.get_mut(player).unwrap().teleport(feet, 0.0);
            let root = registry.get(&t.to.worldspace).expect("made by the travel").root;
            commands.entity(gameplay).insert((ChildOf(root), to_grid(feet)));
        }
    };
    app.add_systems(Update, go.after(StreamingSystems::Transition));
    app.world_mut().resource_mut::<Streaming>().begin_burst();
    let mut s = Scene { app, player, visual };
    s.settle();
    s
}

impl Scene {
    /// Frames until streaming stayed idle for 10 in a row (async IO needs real time).
    fn settle(&mut self) {
        let mut idle = 0;
        for _ in 0..4_000 {
            self.app.update();
            let world = self.app.world();
            let busy = world.resource::<FadeTransition>().is_active() || !world.resource::<Streaming>().is_idle();
            idle = if busy { 0 } else { idle + 1 };
            if idle >= 10 {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("streaming never stayed idle");
    }

    /// A script's order for `id`.
    fn order(&mut self, id: PlacementId, kind: DirectiveKind) {
        let mut stack = DirectiveStack::new(ActorKey(id.0), GameTime::default());
        stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), GameTime::default(), &MorrowindPolicy, &mut Vec::new());
        self.app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    }

    /// The bodies of `id`, with where each is; also in a place the player left, which parks after a while of real time.
    fn bodies(&mut self, id: PlacementId) -> Vec<(Entity, WorldspaceId)> {
        let world = self.app.world_mut();
        let mut q = world.query_filtered::<(Entity, &CharacterPlacement, &ActorSpace), Allow<Disabled>>();
        q.iter(world).filter(|(_, p, _)| p.0 == id).map(|(e, _, space)| (e, space.0.clone())).collect()
    }

    fn one(&mut self, id: PlacementId) -> Entity {
        let bodies = self.bodies(id);
        assert_eq!(bodies.len(), 1, "one body of {id:?}: {bodies:?}");
        bodies[0].0
    }

    fn feet(&mut self, id: PlacementId) -> WorldPos {
        let e = self.one(id);
        let world = self.app.world();
        world
            .get::<ActionBody>(e)
            .map(|b| b.loco.position)
            .or_else(|| world.get::<Mover>(e).map(|m| m.loco.position))
            .unwrap_or_else(|| world.get::<Stood>(e).expect("a body").0)
    }

    fn player_feet(&self) -> WorldPos {
        self.app.world().get::<ActionBody>(self.player).unwrap().loco.position
    }

    fn gap(&mut self, id: PlacementId) -> f32 {
        self.feet(id).delta_f32(self.player_feet()).length()
    }

    fn fights(&mut self, id: PlacementId) -> bool {
        let e = self.one(id);
        self.app.world().get::<NpcFighter>(e).is_some()
    }

    /// The weapon comes out, and the real promotion takes `id`'s walker.
    fn draw_beside(&mut self, id: PlacementId) {
        let e = self.one(id);
        assert!(self.app.world().get::<Mover>(e).is_some(), "a walker before");
        tap_f(&mut self.app);
        frames(&mut self.app, 3);
        assert!(self.fights(id) && self.app.world().get::<Mover>(e).is_none(), "a fighter beside a drawn weapon");
    }

    /// The player walks to `to` at `mps`; every frame `each`.
    fn go(&mut self, to: WorldPos, mps: f32, mut each: impl FnMut(&mut Self)) {
        for _ in 0..3600 {
            let left = self.player_feet().delta_f32(to).with_y(0.0);
            if left.length() < 0.1 {
                return;
            }
            let step = left.clamp_length_max(mps / 60.0);
            let mut body = self.app.world_mut().get_mut::<ActionBody>(self.player).unwrap();
            body.loco.position = body.loco.position.offset(step);
            self.app.update();
            each(self);
        }
        panic!("the player never got there");
    }

    fn travel(&mut self, to: &Location) {
        let start = StartTravel {
            traveler: self.visual,
            to: Location::new(to.worldspace.clone(), to.pos.offset(Vec3::Y * ARRIVAL_EYE_M)),
            rotation: Quat::IDENTITY,
            reload: false,
            party: true,
        };
        self.app.world_mut().write_message(start);
        self.settle();
    }

    /// `id` gets a fight with `foe`.
    fn provoke(&mut self, id: PlacementId, foe: PerceptTarget) {
        let clock = PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
        let _ = self.app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(id.0)).add(
            foe,
            HostileReason::Attacked,
            clock,
            &CombatConfig::default(),
        );
        for _ in 0..240 {
            self.app.update();
            if self.target(id).is_some() {
                return;
            }
        }
        panic!("{id:?} never got into its fight");
    }

    /// `id`, a fighter beside the player's drawn weapon, is asked to flee from the player (as a blow asks a timid person) and runs until it is safe, however long the
    /// player stands where they are. How far off it got, m.
    fn frighten(&mut self, id: PlacementId) -> f32 {
        let e = self.one(id);
        {
            // The room is small; it stays near enough to the weapon to be a fighter throughout.
            let mut cfg = self.app.world_mut().resource_mut::<AiFlightConfig>();
            (cfg.enabled, cfg.flee_m, cfg.rally_m, cfg.give_up_s) = (true, 10.0, 6.0, 4.0);
        }
        let at = Some(self.player_feet());
        let from = Some(PerceptTarget::Player(HOST_KEY));
        self.app.world_mut().write_message(AiFleeRequest { victim: e, actor: ActorKey(id.0), from, at });
        let (mut ran, mut far) = (0, 0.0_f32);
        for _ in 0..1200 {
            self.app.update();
            assert!(self.fights(id), "a fighter throughout");
            let on_the_run = self.app.world().get::<AiFlight>(e).is_some_and(|f| !f.over);
            if on_the_run {
                ran += 1;
                far = far.max(self.gap(id));
            } else if ran > 0 {
                return far;
            }
        }
        panic!("{id:?} ran for {ran} frames and was {far} m off at most");
    }

    fn target(&mut self, id: PlacementId) -> Option<CharacterId> {
        let e = self.one(id);
        self.app.world().get::<NpcEngage>(e).and_then(|g| g.target)
    }
}

fn you() -> ActorKey {
    ActorKey::player(HOST_KEY)
}

#[test]
fn a_follower_walks_on_with_the_player_while_the_weapon_is_out() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    let from = s.feet(FRIEND);
    let mut fought = true;
    s.go(home().offset(Vec3::new(4.0, 0.0, 16.0)), 1.5, |s| fought &= s.fights(FRIEND));
    frames(&mut s.app, 120);
    assert!(fought && s.fights(FRIEND), "a fighter all the way");
    let (moved, gap) = (s.feet(FRIEND).delta_f32(from).length(), s.gap(FRIEND));
    assert!(moved > 8.0 && gap < BESIDE_M, "walked {moved} m and stands {gap} m off");
    // It stands there: the walk does not run on.
    let still = s.feet(FRIEND);
    frames(&mut s.app, 120);
    let drift = s.feet(FRIEND).delta_f32(still).length();
    assert!(drift < 0.1, "{drift} m further");
    // Who has no order is a fighter too, and stays.
    assert!(s.feet(STRANGER).delta_f32(home().offset(Vec3::X * 5.5)).length() < 0.1);
}

#[test]
fn a_door_with_the_weapon_out_takes_the_follower_along_once() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    // A trip would charge for them.
    let company = s.app.world_mut().run_system_cached(travel_company).unwrap();
    assert_eq!((company.outside, company.inside), (vec![ActorKey(FRIEND.0)], vec![ActorKey(FRIEND.0)]));

    s.travel(&landing());
    assert_eq!(s.bodies(FRIEND).into_iter().map(|b| b.1).collect::<Vec<_>>(), [inside()], "one body, inside");
    assert!(s.fights(FRIEND), "the weapon is still out: a fighter as it arrived");
    let gap = s.gap(FRIEND);
    assert!((0.5..=3.0).contains(&gap), "{gap} m from the landing, not on it");

    // It follows on, and nothing puts it back when it becomes a walker again.
    let (mut last, mut jump, mut walker) = (s.feet(FRIEND), 0.0_f32, false);
    let mut watch = |s: &mut Scene| {
        let now = s.feet(FRIEND);
        jump = jump.max(now.delta_f32(last).length());
        last = now;
        walker |= !s.fights(FRIEND);
    };
    s.go(landing().pos.offset(Vec3::Z * 14.0), 1.5, &mut watch);
    tap_f(&mut s.app);
    watch(&mut s);
    for _ in 0..600 {
        s.app.update();
        watch(&mut s);
    }
    assert!(walker, "a walker again once the weapon is away");
    assert!(jump < 1.0, "put somewhere else: {jump} m in a frame");
    let gap = s.gap(FRIEND);
    assert!(gap < BESIDE_M, "followed on inside: {gap} m");
}

#[test]
fn who_fights_the_player_gives_the_fight_up_and_stays() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    s.provoke(FRIEND, PerceptTarget::Player(HOST_KEY));
    let e = s.one(FRIEND);
    assert!(s.app.world().get::<AiWalks>(e).is_none(), "a fight, no walk");
    s.travel(&landing());
    assert_eq!(s.bodies(FRIEND).into_iter().map(|b| b.1).collect::<Vec<_>>(), [outside()], "stays");
    let hostile = s.app.world().resource::<AiHostilities>().hostile(ActorKey(FRIEND.0), PerceptTarget::Player(HOST_KEY));
    assert!(!hostile && s.target(FRIEND).is_none(), "the fight is given up");
}

/// A script's `StartCombat` and `StopCombat` on a follower: once that is over the player's soft aim leaves it alone again.
/// An enemy that only lost sight of the player stays a foe.
#[test]
fn a_companion_whose_fight_is_over_is_no_foe() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    let e = s.one(FRIEND);
    let foe = |s: &Scene| s.app.world().get::<Combatant>(e).expect("a fighter").fighter.hostile;
    assert!(!foe(&s), "it only follows");
    let player = PerceptTarget::Player(HOST_KEY);
    s.provoke(FRIEND, player);
    frames(&mut s.app, 2);
    assert!(foe(&s), "it fights the player");

    // Out of sight for a moment: it knows nothing of the player, but has not forgotten the fight.
    *s.app.world_mut().get_mut::<AiAwareness>(e).unwrap() = AiAwareness::default();
    s.app.update();
    s.app.update();
    assert!(s.app.world().get::<AiCombat>(e).is_none() && foe(&s), "lost sight of the player: a foe still");

    let _ = s.app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(FRIEND.0)).drop_target(player);
    frames(&mut s.app, 3);
    assert!(s.fights(FRIEND) && !foe(&s), "the fight is over: a companion again");
}

#[test]
fn who_runs_away_stays_behind_and_pays_no_fare() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    frames(&mut s.app, 30);
    let e = s.one(FRIEND);
    let fares = |s: &mut Scene| s.app.world_mut().run_system_cached(travel_company).unwrap().outside;
    assert_eq!(fares(&mut s), [ActorKey(FRIEND.0)], "who follows comes along");
    {
        let mut cfg = s.app.world_mut().resource_mut::<AiFlightConfig>();
        // Within the door's reach all the way, and not safe before the door.
        (cfg.enabled, cfg.flee_m, cfg.rally_m, cfg.give_up_s) = (true, 8.0, 100.0, 600.0);
    }
    let (at, from) = (Some(s.player_feet()), Some(PerceptTarget::Player(HOST_KEY)));
    s.app.world_mut().write_message(AiFleeRequest { victim: e, actor: ActorKey(FRIEND.0), from, at });
    frames(&mut s.app, 10);
    assert!(s.app.world().get::<AiFlight>(e).is_some_and(|f| !f.over), "on the run");
    assert!(s.gap(FRIEND) < 11.0, "near enough for the door");
    assert!(fares(&mut s).is_empty(), "no fare");
    s.travel(&landing());
    assert_eq!(s.bodies(FRIEND).into_iter().map(|b| b.1).collect::<Vec<_>>(), [outside()], "stays behind");
}

#[test]
fn a_companion_follows_again_after_a_fight_of_its_own() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    frames(&mut s.app, 30);
    let e = s.one(FRIEND);
    assert!(s.app.world().get::<AiWalks>(e).is_some(), "no fight: the follow walks it");
    // Engaged by whoever starts fights between people (nobody but the player is seen as a foe yet: the seam itself).
    let foe = s.one(STRANGER);
    let foe = s.app.world().get::<ActionCharacter>(foe).expect("a fighter as well").id;
    s.app.world_mut().entity_mut(e).insert(NpcEngage { target: Some(foe) });
    s.go(home().offset(Vec3::Z * 9.0), 3.0, |_| {});
    let gap = s.gap(FRIEND);
    assert!(s.target(FRIEND) == Some(foe) && gap > 6.0, "it fights on where it was: {gap} m");
    assert!(s.app.world().get::<AiWalks>(e).is_none());

    s.app.world_mut().entity_mut(e).insert(NpcEngage { target: None });
    frames(&mut s.app, 240);
    assert!(s.fights(FRIEND), "still a fighter");
    let gap = s.gap(FRIEND);
    assert!(gap < BESIDE_M, "beside the player again: {gap} m");
}

#[test]
fn an_escort_leads_on_with_a_weapon_drawn() {
    let mut s = scene();
    let to = Location::new(outside(), home().offset(Vec3::new(3.0, 0.0, 14.0)));
    s.order(FRIEND, DirectiveKind::Escort { who: you(), to: to.clone() });
    s.draw_beside(FRIEND);
    frames(&mut s.app, 90);
    let left = s.feet(FRIEND).delta_f32(to.pos).length();
    assert!(left < 13.0 && s.fights(FRIEND), "sets off: {left} m to go");
    s.go(home().offset(Vec3::Z * 13.0), 1.2, |_| {});
    frames(&mut s.app, 240);
    let left = s.feet(FRIEND).delta_f32(to.pos).length();
    let served = s.app.world().resource::<AiDirectives>().get(ActorKey(FRIEND.0)).is_some_and(|d| d.serving().is_some());
    assert!(left < 1.5 && !served, "there and done: {left} m, served {served}");
}

/// `AI37`: who has a flight from the player (a blow asks for one) runs although it follows them, and follows again once it is
/// safe. As a walker again it does not go back to where it ran from.
#[test]
fn a_timid_follower_runs_from_the_drawn_weapon_and_then_follows_again() {
    let mut s = scene();
    s.order(FRIEND, DirectiveKind::Follow(you()));
    s.draw_beside(FRIEND);
    frames(&mut s.app, 30);
    let e = s.one(FRIEND);
    assert!(s.app.world().get::<AiWalks>(e).is_some(), "it follows");
    let far = s.frighten(FRIEND);
    assert!(far > 8.0, "it ran: {far} m off");

    s.go(home().offset(Vec3::Z * 9.0), 1.5, |_| {});
    frames(&mut s.app, 420);
    assert!(s.fights(FRIEND) && s.app.world().get::<AiFlight>(e).is_none(), "nothing of the flight is left");
    let gap = s.gap(FRIEND);
    assert!(gap < BESIDE_M, "beside the player again: {gap} m");

    tap_f(&mut s.app);
    let (mut walker, mut away) = (false, 0.0_f32);
    for _ in 0..600 {
        s.app.update();
        walker |= !s.fights(FRIEND);
        away = away.max(s.gap(FRIEND));
    }
    assert!(walker && away < BESIDE_M, "a walker again ({walker}), {away} m off at most");
}

#[test]
fn a_timid_escort_runs_from_the_drawn_weapon_and_then_leads_on() {
    let mut s = scene();
    let to = Location::new(outside(), home().offset(Vec3::new(3.0, 0.0, 14.0)));
    s.order(FRIEND, DirectiveKind::Escort { who: you(), to: to.clone() });
    s.draw_beside(FRIEND);
    let far = s.frighten(FRIEND);
    assert!(far > 8.0, "it ran: {far} m off");
    // It waits where it ran to, as for anybody who fell behind, until the player comes for it.
    let waits = s.feet(FRIEND);
    frames(&mut s.app, 120);
    assert!(s.fights(FRIEND) && s.feet(FRIEND).delta_f32(waits).length() < 1.0, "it waits");
    let to_it = s.player_feet().delta_f32(waits);
    s.go(s.player_feet().offset(to_it.clamp_length_max(to_it.length() - 3.0)), 3.0, |_| {});
    s.go(home().offset(Vec3::Z * 13.0), 1.2, |_| {});
    frames(&mut s.app, 600);
    let left = s.feet(FRIEND).delta_f32(to.pos).length();
    let served = s.app.world().resource::<AiDirectives>().get(ActorKey(FRIEND.0)).is_some_and(|d| d.serving().is_some());
    assert!(left < 1.5 && !served, "there and done: {left} m, served {served}");
}

/// The place an arrival without ground goes back to is a spot in the world it names, in every frame of a real fade: the
/// new world is the active one before the body is there.
#[test]
fn the_place_last_stood_on_is_never_the_old_spot_in_the_new_world() {
    #[derive(Resource, Default)]
    struct Seen(Vec<Location>);
    let mut s = scene();
    let player = s.player;
    s.app.world_mut().entity_mut(player).insert(PlayerBody);
    s.app
        .insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: None })
        .init_resource::<ArrivalSpot>()
        .init_resource::<Physics>()
        .init_resource::<Seen>()
        .add_systems(Last, |spot: Res<ArrivalSpot>, mut seen: ResMut<Seen>| seen.0.extend(spot.1.iter().map(|s| s.0.clone())));
    add_ground_guards::<Physics>(&mut s.app);
    s.settle();
    s.travel(&landing());
    s.travel(&Location::new(outside(), home()));
    let seen = std::mem::take(&mut s.app.world_mut().resource_mut::<Seen>().0);
    for (ws, spot) in [(outside(), home()), (inside(), landing().pos)] {
        let there: Vec<_> = seen.iter().filter(|l| l.worldspace == ws).collect();
        assert!(!there.is_empty(), "stood in {}", ws.as_str());
        let off = there.iter().map(|l| l.pos.delta_f32(spot).length()).fold(0.0, f32::max);
        assert!(off < 0.5, "{off} m from where the player stood in {}", ws.as_str());
    }
}
