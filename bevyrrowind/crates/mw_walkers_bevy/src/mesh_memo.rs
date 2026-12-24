//! What a walker last asked the navmesh about the ground under it: somebody who stands still asks once, not every tick.
//! A standing body creeps by fractions of a millimetre, so the answer holds within [`SAME_PLACE_M`] of where it was asked, until
//! its corridor's class or filter or the resident tiles change ([`MeshRevision`]).

use bevy_ecs::prelude::*;
use sf_coords::WorldPos;
use sf_nav::{AgentClassId, QueryFilter};
use sf_nav_bevy::NavMeshes;
use sf_world::{Location, WorldspaceId};

/// How far from where it asked a body still stands on the same spot, m.
// tunables: const (maths: a tolerance far below the search extent and a step)
pub(crate) const SAME_PLACE_M: f32 = 0.01;

/// Counts the changes of [`NavMeshes`] (tiles come and go, doors change their polygons). A count, not change detection:
/// a walker that was paused while the mesh changed still sees it when it goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MeshRevision(u64);

impl MeshRevision {
    /// Call once per run of the system that keeps it.
    pub(crate) fn note(&mut self, meshes: Option<&Res<NavMeshes>>) -> Self {
        if meshes.is_some_and(DetectChanges::is_changed) {
            self.0 += 1;
        }
        *self
    }
}

#[derive(Clone, Debug)]
struct Asked {
    revision: MeshRevision,
    at: Location,
    class: AgentClassId,
    filter: QueryFilter,
    on: bool,
}

/// The last question and its answer.
#[derive(Clone, Debug, Default)]
pub(crate) struct MeshMemo(Option<Asked>);

impl MeshMemo {
    /// The kept answer for `pos` in `worldspace`, if it still holds there.
    pub(crate) fn kept(&self, revision: MeshRevision, (worldspace, pos): (&WorldspaceId, WorldPos), (class, filter): (AgentClassId, &QueryFilter)) -> Option<bool> {
        let holds = |a: &&Asked| {
            a.revision == revision
                && a.at.worldspace == *worldspace
                && a.at.pos.delta_f32(pos).length() <= SAME_PLACE_M
                && a.class == class
                && a.filter == *filter
        };
        self.0.as_ref().filter(holds).map(|a| a.on)
    }

    /// Whether `at` is on the navmesh: the kept answer, else `ask`'s.
    pub(crate) fn on(&mut self, revision: MeshRevision, at: &Location, (class, filter): (AgentClassId, &QueryFilter), ask: impl FnOnce() -> bool) -> bool {
        if let Some(on) = self.kept(revision, (&at.worldspace, at.pos), (class, filter)) {
            return on;
        }
        let on = ask();
        self.0 = Some(Asked { revision, at: at.clone(), class, filter: filter.clone(), on });
        on
    }
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;
    use sf_coords::WorldPos;
    use sf_nav::PolyFlags;
    use sf_world::WorldspaceId;

    use super::*;

    #[test]
    fn it_asks_again_only_when_something_changed() {
        let mut memo = MeshMemo::default();
        let mut asked = 0;
        let here = Location::new(WorldspaceId::new("yard"), WorldPos::ORIGIN);
        let there = Location::new(WorldspaceId::new("yard"), WorldPos::ORIGIN.offset(Vec3::X));
        let hall = Location::new(WorldspaceId::new("hall"), WorldPos::ORIGIN);
        let walks = QueryFilter::default();
        let mut barred = walks.clone();
        barred.exclude = PolyFlags::WALK;
        let mut on = |rev: u64, at: &Location, class: u8, filter: &QueryFilter, answer: bool| {
            let got = memo.on(MeshRevision(rev), at, (AgentClassId(class), filter), || {
                asked += 1;
                answer
            });
            (got, asked)
        };
        assert_eq!(on(0, &here, 0, &walks, true), (true, 1));
        for _ in 0..100 {
            assert_eq!(on(0, &here, 0, &walks, false), (true, 1), "nothing changed: the kept answer");
        }
        assert_eq!(on(1, &here, 0, &walks, false), (false, 2), "the tiles changed");
        let crept = Location::new(WorldspaceId::new("yard"), WorldPos::ORIGIN.offset(Vec3::X * 0.5 * SAME_PLACE_M));
        assert_eq!(on(1, &crept, 0, &walks, true), (false, 2), "it only crept");
        assert_eq!(on(1, &there, 0, &walks, true), (true, 3), "the body moved");
        assert_eq!(on(1, &hall, 0, &walks, false), (false, 4), "another place");
        assert_eq!(on(1, &hall, 1, &walks, true), (true, 5), "another class");
        assert_eq!(on(1, &hall, 1, &barred, false), (false, 6), "another filter");
    }
}
