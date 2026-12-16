//! What of the staged body is drawn at a place of its picture, and which places the body covers: for a mouse that takes hold
//! of what the body wears, or lets something go on it.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{Rect, UVec2, Vec2, Vec3};
use sf_character_bevy::{PosedBody, RecordId, StagePicks};

use crate::shot::StageLens;
use crate::stage::{NEAR, StagePicture, StageView};

/// Cells over the height of a node the body's outline is drawn in: about half a centimetre of a whole body.
const ROWS: u32 = 192; // tunables: const (resolution of a hit test, a few pixels of the screen)

/// Asks the stages about their bodies. Every question poses the whole body: for a press, not for every frame.
#[derive(SystemParam)]
pub struct StageAsk<'w, 's> {
    views: Query<'w, 's, (&'static StageView, &'static StagePicture)>,
    picks: StagePicks<'w, 's>,
}

impl StageAsk<'_, '_> {
    /// The body on the stage of the node `stage`, as it was last drawn. `None` until the stage has a camera and what the body
    /// wears is prepared.
    #[must_use]
    pub fn look(&self, stage: Entity) -> Option<Seen<'_>> {
        let (view, picture) = self.views.get(stage).ok()?;
        Some(Seen { lens: picture.lens()?, body: self.picks.pose(view.subject)? })
    }

    /// How the stage's camera sees now.
    #[must_use]
    pub fn lens(&self, stage: Entity) -> Option<StageLens> {
        self.views.get(stage).ok()?.1.lens()
    }
}

/// A body on its stage at one moment. Places are 0 to 1 from the top left corner of the node.
pub struct Seen<'a> {
    lens: StageLens,
    body: PosedBody<'a>,
}

impl Seen<'_> {
    /// The worn or held item drawn at `at`; `None` on the bare body and beside it.
    #[must_use]
    pub fn item_at(&self, at: Vec2) -> Option<RecordId> {
        let (from, toward) = self.lens.ray(at);
        self.body.hit(from, toward)?.owner.cloned()
    }

    /// The places the body, its clothes and what it holds cover: rectangles side by side, none where the body is not on the
    /// node. `aspect`: the node's width / height.
    #[must_use]
    pub fn area(&self, aspect: f32) -> Vec<Rect> {
        cover(&self.lens, self.body.triangles(), aspect)
    }
}

/// The cells the triangles touch, joined along the rows.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // cells of a small grid
pub(crate) fn cover(lens: &StageLens, triangles: impl Iterator<Item = [Vec3; 3]>, aspect: f32) -> Vec<Rect> {
    let cells = UVec2::new((ROWS as f32 * aspect.clamp(0.01, 100.0)).ceil() as u32, ROWS);
    let grid = cells.as_vec2();
    let mut on = vec![false; (cells.x * cells.y) as usize];
    for corners in triangles.filter_map(|t| lens.places(t, NEAR)) {
        let t = corners.map(|c| c * grid);
        let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        if hi.min_element() < 0.0 || lo.x >= grid.x || lo.y >= grid.y {
            continue;
        }
        let (first, last) = (lo.max(Vec2::ZERO).as_uvec2(), hi.min(grid - 1.0).as_uvec2());
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let cell = &mut on[(y * cells.x + x) as usize];
                *cell = *cell || touches(&t, Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
    let mut out = Vec::new();
    for (y, row) in on.chunks(cells.x as usize).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| a == b) {
            if run[0] {
                let at = |x: usize, y: usize| Vec2::new(x as f32, y as f32) / grid;
                out.push(Rect::from_corners(at(x, y), at(x + run.len(), y + 1)));
            }
            x += run.len();
        }
    }
    out
}

/// Whether the triangle touches the cell around `middle` (both inside each other's bounds already): no edge has the whole
/// cell on its outer side.
fn touches(t: &[Vec2; 3], middle: Vec2) -> bool {
    let turn = (t[1] - t[0]).perp_dot(t[2] - t[0]);
    (0..3).all(|i| {
        let edge = t[(i + 1) % 3] - t[i];
        let reach = edge.abs().element_sum() * 0.5;
        edge.perp_dot(middle - t[i]) * turn.signum() >= -reach
    })
}

#[cfg(test)]
mod tests {
    use bevy_math::Affine3A;

    use super::*;
    use crate::shot::StageShot;

    /// A ray through a place and that place's points agree, off the frame's centre and on a turned body; a triangle's cover
    /// holds its inside and not the corner beside its long edge; one that is larger than the node covers all of it.
    #[test]
    fn places_rays_and_cover_agree() {
        let root = Affine3A::from_rotation_translation(bevy_math::Quat::from_rotation_y(2.0), Vec3::new(40.0, 3.0, -7.0));
        let shot = StageShot { eye: Vec3::new(0.2, 1.4, 3.0), shown: Vec3::Y, aim: Vec3::new(0.5, 1.0, 0.0), fov_deg: 40.0 };
        let lens = StageLens::new(&shot, &root, Vec2::new(2.0, 1.0), 16.0 / 9.0);
        let point = |x: f32, y: f32| {
            let (from, toward) = lens.ray(Vec2::new(x, y));
            from + toward * 2.5
        };
        for (x, y) in [(0.3, 0.2), (0.9, 0.8), (0.0, 1.0)] {
            let [back] = lens.places([point(x, y)], NEAR).unwrap();
            assert!(back.distance(Vec2::new(x, y)) < 1e-3, "{back}");
        }
        let on = |area: &[Rect], x: f32, y: f32| area.iter().any(|r| r.contains(Vec2::new(x, y)));
        let half = cover(&lens, [[point(0.2, 0.2), point(0.8, 0.2), point(0.2, 0.8)]].into_iter(), 8.0 / 9.0);
        assert!(on(&half, 0.25, 0.25) && on(&half, 0.45, 0.45) && !on(&half, 0.6, 0.6) && !on(&half, 0.1, 0.3));
        let all = cover(&lens, [[point(-3.0, -3.0), point(9.0, -3.0), point(-3.0, 9.0)]].into_iter(), 8.0 / 9.0);
        assert!([(0.01, 0.01), (0.99, 0.99), (0.5, 0.5)].iter().all(|&(x, y)| on(&all, x, y)));
        let behind = lens.ray(Vec2::splat(0.5));
        assert!(cover(&lens, [[behind.0 - behind.1; 3]].into_iter(), 1.0).is_empty(), "behind the eye: nowhere");
    }
}
