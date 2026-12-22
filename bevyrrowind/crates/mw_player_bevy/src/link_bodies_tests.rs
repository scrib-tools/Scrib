//! Walkers cross a navmesh ledge in a borrowed body: the game's loan, corridor, mover, action rules and crossing over a baked
//! ledge. The mantle's root tracks are stand-ins; the wander and `walkers::attach` do not run here.

use std::sync::Arc;

use bevy_app::App;
use bevy_math::Vec3;
use sf_action::{RootPath, SlotInfo, SlotTable};
use sf_action_bevy::ActionRules;
use sf_ai_bevy::link_cross::{LINK_WALKERS, LinkQueue};
use sf_anim::RootPose;
use sf_controller_bevy::{MoveIntent, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_stats_bevy::sf_stats::ActorKey;
use sf_nav::{AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BuildConfig, LinkRules, MAX_CLASSES, NavBackend, QueryFilter, TileInput, TileKey, TraverseEnvelope};
use sf_nav_bevy::{NavCorridorPlugin, NavMeshes, NavPlugin, NavQueryPlugin};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_console_bevy::sf_tunables_bevy::{Tunables, sf_tunables::SetBy};
use sf_world::{Location, WorldspaceId};

use super::*;
use crate::tests_npc::{armed_on, frames, tap_f, walker};

const LEVEL: &str = r#"(name: "yard", description: "a ledge", cameras: [(name: "a", eye: (0.0, 5.0, 9.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (20.0, 0.0, 22.0))],
    objects: [(name: "floor", shape: Ground(size: (80.0, 80.0))), (name: "ledge", shape: Box(size: (8.0, 1.0, 8.0)), at: (12.0, 0.0, 12.0))])"#;
const GROUND: AreaId = AreaId(1);
const TOP: Vec3 = Vec3::new(12.0, 1.0, 12.0);

struct Track(Vec3, f32);

impl RootPath for Track {
    fn duration(&self) -> f32 {
        self.1
    }
    fn root_at(&self, t: f32) -> RootPose {
        RootPose::new(self.0 * (t / self.1).clamp(0.0, 1.0), 0.0)
    }
}

fn ledge() -> RecastBackend {
    let envelope = TraverseEnvelope { mantle: (0.54, 2.25), vault: (0.0, 0.0), vault_depth: 0.0, vault_room: 0.0, max_drop: 0.0, max_jump_gap: 0.0, jump_rise: 0.0 };
    let links = LinkRules { envelope, spacing_m: 1.0, dedupe_m: 0.5, max_per_tile: 64, area: GROUND };
    let class = AgentClass { id: AgentClassId(0), radius: 0.3, height: 1.8, max_climb: 0.4, max_slope_deg: 45.0, can_swim: false, links };
    let cfg = BuildConfig { class, cell_size: 0.15, cell_height: 0.1, tile_cells: 160 };
    let areas = AreaTable::new(vec![AreaDef { id: GROUND, name: "ground".into(), cost: [1.0; MAX_CLASSES], flags: PolyFlags::WALK }]).unwrap();
    let mut input = TileInput { tile_x: 0, tile_z: 0, verts: Vec::new(), tris: Vec::new(), tri_areas: Vec::new(), volumes: Vec::new() };
    let mut quad = |c: [Vec3; 4], area| {
        let n = u32::try_from(input.verts.len()).unwrap();
        input.verts.extend(c);
        input.tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        input.tri_areas.extend([area; 2]);
    };
    let flat = |lo: f32, hi: f32, y: f32| [Vec3::new(lo, y, lo), Vec3::new(lo, y, hi), Vec3::new(hi, y, hi), Vec3::new(hi, y, lo)];
    let (low, high) = (flat(8.0, 16.0, 0.0), flat(8.0, 16.0, 1.0));
    quad(flat(0.0, 24.0, 0.0), GROUND);
    quad(high, GROUND);
    for i in 0..4 {
        quad([low[i], high[i], high[(i + 1) % 4], low[(i + 1) % 4]], AreaId::NULL);
    }
    let mut nav = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let blob = nav.build_tile(&input, &cfg, &areas).unwrap();
    nav.add_tile(TileKey { ws: WorldspaceId::new("test"), class: AgentClassId(0), region: 0, x: 0, z: 0 }, &blob).unwrap();
    nav
}

fn yard(on: bool) -> (App, Entity) {
    let (mut app, player) = armed_on(LEVEL, |app| {
        app.add_plugins((sf_anim_bevy::SfAnimPlugin, SfControllerPlugin::<crate::tests::Statics>::default(), NavPlugin, NavQueryPlugin, NavCorridorPlugin))
            .insert_resource(NavMeshes(Box::new(ledge())));
    });
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let mut slots = SlotTable::new().with("loco.move", SlotInfo::looping()).with("air.fall", SlotInfo::looping()).with("air.jump", SlotInfo::once(0.3)).with("air.land.normal", SlotInfo::once(0.25)).with("air.land.hard", SlotInfo::once(0.5));
    slots = sheet.fill(slots);
    for (slot, up, s) in [("traverse.mantle.waist", 1.2, 0.667), ("traverse.mantle.high", 2.38, 1.3)] {
        slots = slots.with(slot, SlotInfo::once(s)).with_root(slot, Arc::new(Track(Vec3::new(0.0, up, 2.0), s)));
    }
    app.world_mut().resource_mut::<ActionRules>().slots = Box::new(slots);
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.0.id_of(&LINK_WALKERS).unwrap();
    t.0.write(id, on, SetBy::Console).unwrap();
    (app, player)
}

fn climber(app: &mut App, player: Entity, z: f32, limits: LinkLimits) -> Entity {
    let e = walker(app, player, 1.0);
    let key = ActorKey(u128::from(e.to_bits()));
    let ws = WorldspaceId::new("test");
    let mut filter = QueryFilter::default();
    filter.links.limits = Some(limits);
    let mut nav = NavCorridor::new(key, AgentClassId(0), ws.clone(), 1.5).with_filter(filter);
    nav.set_goal(Location::new(ws, WorldPos::ORIGIN.offset(TOP.with_z(z))));
    let mut m = app.world_mut().get_mut::<Mover>(e).unwrap();
    m.loco.position = WorldPos::ORIGIN.offset(Vec3::new(5.0, 0.0, z));
    m.snap();
    app.world_mut().entity_mut(e).insert((nav, MoveIntent::default()));
    e
}

fn person() -> LinkLimits {
    LinkLimits { mantle_m: 2.3, ..LinkLimits::NONE }
}

fn feet(app: &App, e: Entity) -> Vec3 {
    let w = app.world();
    let at = w.get::<Mover>(e).map(|m| m.loco.position).or_else(|| w.get::<ActionBody>(e).map(|b| b.loco.position));
    WorldPos::ORIGIN.delta_f32(at.expect("a body"))
}

#[test]
fn two_walkers_mantle_a_ledge_in_turn_and_walk_on_as_themselves() {
    let (mut app, player) = yard(true);
    let who = [11.8, 12.2].map(|z| climber(&mut app, player, z, person()));
    let goals = who.map(|e| app.world().get::<NavCorridor>(e).unwrap().goal.clone());
    let mut lent = [false; 2];
    for _ in 0..60 * 30 {
        app.update();
        let w = app.world();
        for (i, &e) in who.iter().enumerate() {
            lent[i] |= w.get::<LentBody>(e).is_some();
            assert!(w.get::<NpcEngage>(e).is_none() && w.get::<Combatant>(e).is_none_or(|c| !c.fighter.hostile), "a peaceful climber");
        }
        assert!(who.iter().filter(|&&e| w.get::<Crossing>(e).is_some_and(Crossing::under_way)).count() <= 1, "one at a time");
        if who.iter().all(|&e| w.get::<NavCorridor>(e).unwrap().is_arrived()) {
            break;
        }
    }
    let w = app.world();
    for (i, &e) in who.iter().enumerate() {
        let nav = w.get::<NavCorridor>(e).unwrap();
        assert!(lent[i] && nav.is_arrived() && nav.goal == goals[i], "{:?} lent {}", feet(&app, e), lent[i]);
        assert!((feet(&app, e).y - 1.0).abs() < 0.1, "{:?}", feet(&app, e));
        assert!(w.get::<Mover>(e).is_some() && w.get::<ActionBody>(e).is_none() && w.get::<NpcFighter>(e).is_none() && w.get::<LentBody>(e).is_none(), "handed back");
    }
    assert!(w.resource::<LinkQueue>().0.is_empty());
}

#[test]
fn without_the_switch_or_without_moves_a_walker_stays_below() {
    for (on, limits) in [(false, person()), (true, LinkLimits::NONE)] {
        let (mut app, player) = yard(on);
        let e = climber(&mut app, player, 12.0, limits);
        for _ in 0..60 * 10 {
            app.update();
            assert!(app.world().get::<ActionBody>(e).is_none());
        }
        let nav = app.world().get::<NavCorridor>(e).unwrap();
        assert!(nav.falls_short().is_some() && nav.at_link().is_none() && feet(&app, e).y < 0.1, "{:?}", feet(&app, e));
    }
}

#[test]
fn a_fight_that_starts_on_the_ledge_keeps_the_body() {
    let (mut app, player) = yard(true);
    let e = climber(&mut app, player, 12.0, person());
    assert!((0..60 * 15).any(|_| {
        app.update();
        app.world().get::<Crossing>(e).is_some_and(Crossing::under_way)
    }));
    let near = WorldPos::ORIGIN.offset(Vec3::new(5.0, 0.0, 12.0));
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(near, 0.0);
    tap_f(&mut app);
    frames(&mut app, 120);
    let w = app.world();
    assert!(w.get::<NpcFighter>(e).is_some() && w.get::<LentBody>(e).is_none() && w.get::<Crossing>(e).is_none());
    assert!(w.resource::<LinkQueue>().0.is_empty());
    let y = feet(&app, e).y;
    assert!(y.abs() < 0.1 || (y - 1.0).abs() < 0.1, "{y}");
}
