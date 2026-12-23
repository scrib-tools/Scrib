//! Who has no full path asks again now and then when the mesh changed far from its path's end and goal
//! (`ai.nav.corridor.far_retry_s`). The ground is a loop of 8 m tiles with a gap in its near side: the only way round leads over
//! the far side, 12 m from anything the walker's answer names.

use sf_bake::Store;
use sf_controller::{MoverParams, StaticWorld};
use sf_controller_bevy::{MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{ClassTiling, LinkRules, RegionFrame, RingLayout, TileKey, TileState};
use sf_tunables_bevy::{SetBy, Tunables};

use crate::corridor::CORRIDOR_FAR_RETRY_S;
use crate::corridor_tests::{H, RoomSoup, build_grid, filter, loc, wpos, ws};
use crate::*;

const HZ: u64 = 60;
/// The far side's middle tile, and one beside it.
const MIDDLE: (i32, i32) = (2, 2);
const BESIDE: (i32, i32) = (3, 2);

struct Loop {
    app: App,
    tiles: Vec<(TileKey, Vec<u8>)>,
}

impl Loop {
    /// Without the far side's middle.
    fn new(retry_s: f32) -> Self {
        let mut soup = RoomSoup::default();
        soup.floor(0.0, 0.0, 16.0, 8.0, 0.0);
        soup.floor(24.0, 0.0, 40.0, 8.0, 0.0);
        soup.floor(0.0, 8.0, 8.0, 16.0, 0.0);
        soup.floor(32.0, 8.0, 40.0, 16.0, 0.0);
        soup.floor(0.0, 16.0, 40.0, 24.0, 0.0);
        let mut statics = StaticWorld::new(WorldPos::ORIGIN);
        statics.rebuild();
        let (mut app, tiles) = build_grid(&soup, statics, (5, 3), LinkRules::NONE);
        let folder = tempfile::tempdir().unwrap();
        let layout = RingLayout {
            classes: vec![ClassTiling { class: H, tile_size: 8.0 }],
            default_regions: vec![RegionFrame { region: 0, origin: WorldPos::ORIGIN }],
            ..RingLayout::default()
        };
        let mut ring = BakedNavRing::new(Store::open(folder.path()).unwrap(), std::sync::Arc::default(), layout, None);
        for x in 0..5 {
            for z in 0..3 {
                let key = TileKey { ws: ws(), class: H, region: 0, x, z };
                let state = if tiles.iter().any(|(k, _)| *k == key) { TileState::Resident } else { TileState::Empty };
                ring.ring_mut().settle(key, state);
            }
        }
        app.insert_resource(ring);
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&CORRIDOR_FAR_RETRY_S).unwrap();
        t.write(id, retry_s, SetBy::CommandLine).unwrap();
        let mut this = Self { app, tiles };
        this.set(MIDDLE, false);
        this.app.update();
        this
    }

    /// Brings a tile in or takes it out, as the ring does.
    fn set(&mut self, (x, z): (i32, i32), there: bool) {
        let (key, blob) = self.tiles.iter().find(|(k, _)| (k.x, k.z) == (x, z)).unwrap();
        let mut meshes = self.app.world_mut().resource_mut::<NavMeshes>();
        if there {
            meshes.0.add_tile(key.clone(), blob).unwrap();
        } else {
            assert!(meshes.0.remove_tile(key));
        }
        let state = if there { TileState::Resident } else { TileState::Failed };
        self.app.world_mut().resource_mut::<BakedNavRing>().ring_mut().settle(key.clone(), state);
    }

    /// Somebody at the gap whose goal is across it.
    fn walker(&mut self, actor: u128, x: f32) -> Entity {
        let mut nav = NavCorridor::new(ActorKey(actor), H, ws(), 2.2).with_filter(filter());
        nav.set_goal(loc(28.0, 0.0, 4.0));
        let body = Mover::new(wpos(x, 0.0, 4.0), 0.0, MoverParams::default(), WorldPos::ORIGIN);
        self.app.world_mut().spawn((body, MoveIntent::default(), nav)).id()
    }

    fn ticks(&mut self, n: u64) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn nav(&self, who: Entity) -> &NavCorridor {
        self.app.world().get(who).unwrap()
    }

    fn searches(&mut self) -> u64 {
        self.app.world_mut().resource_mut::<NavQueries>().totals().requests
    }
}

#[test]
fn a_way_round_over_a_far_tile_is_found_after_the_wait() {
    let mut l = Loop::new(2.0);
    let who = l.walker(1, 14.0);
    l.ticks(3 * HZ);
    assert!(l.nav(who).falls_short().is_some() && !l.nav(who).awaits_tiles());
    let asked = l.searches();
    l.ticks(3 * HZ);
    assert_eq!(l.searches(), asked, "nothing changed, nobody asks");

    l.set(MIDDLE, true);
    l.ticks(2 * HZ + 2);
    assert_eq!((l.searches(), l.nav(who).falls_short()), (asked + 1, None), "one search, and it leads round");
    l.ticks(60 * HZ);
    assert!(l.nav(who).is_arrived());
}

#[test]
fn ten_far_changes_within_the_wait_cost_one_search_at_most_and_the_wait_is_a_tunable() {
    for (retry_s, at_most) in [(5.0, 1), (1.0, 5)] {
        // Wherever the walker's turn falls among the changes.
        for actor in 1..=4 {
            let mut l = Loop::new(retry_s);
            let who = l.walker(actor, 14.0);
            l.ticks(3 * HZ);
            assert!(l.nav(who).falls_short().is_some());
            let asked = l.searches();
            for i in 0..10 {
                l.set(BESIDE, i % 2 == 1);
                l.ticks(HZ / 2 - 1);
            }
            let cost = l.searches() - asked;
            assert!(cost <= at_most, "{cost} searches in five seconds, one per {retry_s} s");
            assert!(at_most == 1 || cost >= 4, "{cost}");
            l.ticks(5 * HZ);
            let settled = l.searches() - asked;
            assert!((1..=cost + 1).contains(&settled), "the last change is asked for too: {settled}");
        }
    }
}

#[test]
fn a_crowd_does_not_ask_in_one_tick_and_two_runs_ask_in_the_same_ones() {
    let run = || {
        let mut l = Loop::new(2.0);
        for actor in 0..20 {
            // As content keys are: the same low bits, or the same high ones.
            l.walker(if actor % 2 == 0 { actor << 20 } else { actor }, 14.0);
        }
        l.ticks(5 * HZ);
        l.set(BESIDE, false);
        let mut per_tick = Vec::new();
        for _ in 0..2 * HZ {
            let before = l.searches();
            l.ticks(1);
            per_tick.push(l.searches() - before);
        }
        per_tick
    };
    let first = run();
    assert_eq!(first.iter().sum::<u64>(), 20, "{first:?}");
    assert!(first.iter().all(|n| *n <= 4), "{first:?}");
    assert_eq!(first, run());
}
