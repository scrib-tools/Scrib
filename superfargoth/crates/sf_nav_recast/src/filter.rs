//! Our [`QueryFilter`] as Detour's (`dtQueryFilter`): a polygon passes on our include/exclude
//! flags and a finite area cost; moving across a polygon costs meters times its area's cost, plus what the filter
//! adds for a link.

use navmesh_rs::detour::{self, MeshTile, Poly};
use sf_nav::{AreaId, PolyFlags, QueryFilter};

use crate::baked_link;

pub(crate) struct DtFilter<'a>(pub &'a QueryFilter);

impl DtFilter<'_> {
    /// The filter's extra meters of an off-mesh polygon, 0 for ground.
    fn link_cost(&self, tile: &MeshTile, poly: &Poly) -> f32 {
        let costs = &self.0.links;
        if poly.poly_type() != detour::POLYTYPE_OFFMESH_CONNECTION || costs.is_free() {
            return 0.0;
        }
        // Detour stores the links' end vertices last, two each, in the connections' order.
        let base = (tile.verts.len() / 3).saturating_sub(2 * tile.off_mesh_cons.len());
        let link = usize::from(poly.verts[0])
            .checked_sub(base)
            .and_then(|v| tile.off_mesh_cons.get(v / 2))
            .and_then(baked_link);
        link.map_or(0.0, |l| costs.cost(l.kind, || l.id))
    }
}

impl detour::QueryFilter for DtFilter<'_> {
    #[inline]
    fn pass_filter(&self, _r: detour::PolyRef, tile: &MeshTile, poly: &Poly) -> bool {
        self.0
            .passes(AreaId(poly.area()), PolyFlags::from_bits_retain(poly.flags))
            && self.link_cost(tile, poly).is_finite()
    }

    #[inline]
    fn cost(
        &self,
        pa: &[f32; 3],
        pb: &[f32; 3],
        _prev: Option<(detour::PolyRef, &MeshTile, &Poly)>,
        cur: (detour::PolyRef, &MeshTile, &Poly),
        _next: Option<(detour::PolyRef, &MeshTile, &Poly)>,
    ) -> f32 {
        let d = glam::Vec3::from_array(*pa).distance(glam::Vec3::from_array(*pb));
        d * self.0.area_cost(AreaId(cur.2.area())) + self.link_cost(cur.1, cur.2)
    }
}
