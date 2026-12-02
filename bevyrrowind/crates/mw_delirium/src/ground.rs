//! The real world under a Delirium body (`bevyrrowind/docs/specs/delirium-reactions.md` D4): the static triangles
//! around it, fed to its own collision world as one chunk (`Collision::add_chunk`) in place of the flat scratch floor,
//! and replaced (`remove_chunk` + `add_chunk`) once the body has moved half a patch from where it was taken.
//!
//! The host asks its physics world for the triangles (the framework's `PhysicsWorld::static_triangles`) inside
//! [`Ground::query_half`] around a point, turns them into sim space (Z up; a proper rotation keeps their winding) and
//! hands them over as a [`Patch`]; [`build`] makes the body's new collision world from it off the frame (the agent
//! adopts it whole: `Takeover::adopt_ground`), [`Ground::load`] swaps it in place (tests, tools). Bevy-free.
//!
//! Size: a body travels at most 2.9 m along a 150 N s push (`takeover_real_install.rs`
//! `the_floor_holds_the_farthest_push`, ledger `AN40c`), so a patch is taken again whenever the pelvis is half a patch
//! from where the last one was: [`PATCH_HALF_M`] then keeps a limb's reach (1 m) plus the margin of the recentre's own
//! latency (a frame or two) on every side. Cost grows with the patch's triangles twice over: the load, and every step,
//! as Delirium's contact grid has 8 m cells (`kv 65`) that each part's query scans (ledger 2026-12-04 D4: a 2 000
//! triangle patch made a takeover step 1.1-1.3 ms against 0.67 on the flat floor). Delirium's own docs suggest ~15 m
//! (upstream `docs/modding.md`) for a whole street of walkers sharing one world; ours is one small world per body.

use delirium::collision::Collision;
use delirium::prelude::*;

/// Half the patch's horizontal side, m: half of it the recentre distance, the rest a limb (1 m) and the recentre's
/// latency (module docs).
// tunables: const (capacity of the body's own collision world: it must hold a limb's reach past the recentre, measured)
pub const PATCH_HALF_M: f32 = 3.0;

/// Half the patch's height, m: a fall down a flight of steps or off a ledge stays inside it; a deeper fall leaves it
/// (high falls are D9).
// tunables: const (capacity: the vertical reach of the same patch)
pub const PATCH_DEPTH_M: f32 = 3.0;

/// The chunk key of the patch in the body's collision world.
const PATCH_KEY: u64 = 1;

/// The chunk key of Delirium's own fixed geometry (`Collision::add` / `add_floor`): the flat scratch floor.
const FLOOR_KEY: u64 = u64::MAX;

/// Static triangles around a point, sim space.
#[derive(Clone, Debug, Default)]
pub struct Patch {
    /// Where it was taken (the query box's centre).
    pub centre: Vec3,
    /// Wound counter-clockwise seen from outside (Delirium's own floor winding: normals up).
    pub triangles: Vec<[Vec3; 3]>,
}

/// The real ground a body stands on: whether it has one, and where its patch was taken.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ground {
    centre: Option<Vec3>,
    /// Triangles in the loaded patch.
    pub triangles: usize,
}

/// A collision world holding only `patch` (sim space) and its ground, for an agent to adopt
/// (`Takeover::adopt_ground`, `TintAgent::adopt_ground`): the build runs off the frame. `None` for an empty patch (the
/// agent keeps its flat floor).
pub fn build(patch: &Patch) -> Option<(Collision, Ground)> {
    let (mut world, mut ground) = (Collision::default(), Ground::default());
    ground.load(&mut world, patch).then_some((world, ground))
}

impl Ground {
    /// The query box's half extents in sim space (Z up), m.
    pub fn query_half() -> Vec3 {
        Vec3::new(PATCH_HALF_M, PATCH_HALF_M, PATCH_DEPTH_M)
    }

    /// Whether a real patch is loaded (else the flat floor).
    pub fn real(&self) -> bool {
        self.centre.is_some()
    }

    /// The lowest point the patch reaches (sim z): a part below it fell out of the known world.
    pub fn bottom(&self) -> Option<f32> {
        self.centre.map(|c| c.z - PATCH_DEPTH_M)
    }

    /// Loads `patch` into `world` in place of the flat floor and of an earlier patch. An empty patch (no physics, or
    /// nothing static around) changes nothing: the flat floor stays. Whether it loaded.
    pub fn load(&mut self, world: &mut Collision, patch: &Patch) -> bool {
        if patch.triangles.is_empty() {
            return false;
        }
        world.remove_chunk(FLOOR_KEY);
        world.remove_chunk(PATCH_KEY);
        let positions: Vec<[f32; 3]> = patch.triangles.iter().flat_map(|t| t.map(|v| v.to_array())).collect();
        #[allow(clippy::cast_possible_truncation)]
        let triangles: Vec<[u32; 3]> = (0..patch.triangles.len() as u32).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect();
        world.add_chunk(PATCH_KEY, &positions, &triangles, &vec![0; triangles.len()]);
        self.centre = Some(patch.centre);
        self.triangles = patch.triangles.len();
        true
    }

    /// Where a new patch should be taken for a body at `at` (sim): `Some(at)` once it is half a patch from the loaded
    /// patch's centre (horizontally, or half its depth vertically); `None` while it is well inside, or on the flat
    /// floor (no physics world around it: nothing to ask).
    pub fn wants(&self, at: Vec3) -> Option<Vec3> {
        let c = self.centre?;
        let d = at - c;
        (d.truncate().length() > 0.5 * PATCH_HALF_M || d.z.abs() > 0.5 * PATCH_DEPTH_M).then_some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(height: f32, lo: Vec2, hi: Vec2) -> [[Vec3; 3]; 2] {
        let corners = [lo.extend(height), Vec3::new(hi.x, lo.y, height), hi.extend(height), Vec3::new(lo.x, hi.y, height)];
        [[corners[0], corners[1], corners[2]], [corners[0], corners[2], corners[3]]]
    }

    #[test]
    fn a_patch_replaces_the_flat_floor_and_an_empty_one_keeps_it() {
        // The engine numbers (the floor's size cap, the collision grid's cell).
        let _ = delirium_data::kv::unlock_own(None);
        let mut world = Collision::default();
        world.add_floor(0.0, 0.0, 0.0, 2.0, 0);
        let mut ground = Ground::default();
        assert!(!ground.load(&mut world, &Patch::default()));
        assert_eq!(world.ground(Vec3::new(0.5, 0.5, 1.0), 3.0), Some(0.0), "the flat floor stays");
        // A step: the high side (x < 0) at 0.4 m, the low side at 0.
        let mut tris = quad(0.4, Vec2::new(-3.0, -3.0), Vec2::new(0.0, 3.0)).to_vec();
        tris.extend(quad(0.0, Vec2::new(0.0, -3.0), Vec2::new(3.0, 3.0)));
        assert!(ground.load(&mut world, &Patch { centre: Vec3::ZERO, triangles: tris.clone() }));
        assert_eq!(world.len(), 4, "the floor's 32 triangles gone, the patch's 4 in");
        assert!((world.ground(Vec3::new(-1.0, 0.0, 2.0), 3.0).unwrap() - 0.4).abs() < 1e-5);
        assert!(world.ground(Vec3::new(1.0, 0.0, 2.0), 3.0).unwrap().abs() < 1e-5);
        // A reload replaces it.
        assert!(ground.load(&mut world, &Patch { centre: Vec3::X, triangles: tris[..2].to_vec() }));
        assert_eq!((world.len(), ground.triangles), (2, 2));
        assert_eq!(world.ground(Vec3::new(1.0, 0.0, 2.0), 3.0), None);
    }

    #[test]
    fn a_new_patch_is_wanted_past_half_of_it() {
        let _ = delirium_data::kv::unlock_own(None);
        let mut ground = Ground::default();
        assert_eq!(ground.wants(Vec3::splat(100.0)), None, "flat floor: nothing to ask");
        let mut world = Collision::default();
        ground.load(&mut world, &Patch { centre: Vec3::ZERO, triangles: quad(0.0, Vec2::splat(-1.0), Vec2::splat(1.0)).to_vec() });
        let (half, depth) = (0.5 * PATCH_HALF_M, 0.5 * PATCH_DEPTH_M);
        assert_eq!(ground.wants(Vec3::new(half - 0.1, 0.0, depth - 0.1)), None);
        assert_eq!(ground.wants(Vec3::new(half + 0.1, 0.0, 0.0)), Some(Vec3::new(half + 0.1, 0.0, 0.0)));
        assert_eq!(ground.wants(Vec3::new(0.0, 0.0, -depth - 0.1)), Some(Vec3::new(0.0, 0.0, -depth - 0.1)));
        assert_eq!(ground.bottom(), Some(-PATCH_DEPTH_M));
    }
}
