//! A shelter redraw spread over frames (BG-356). A view that lives one frame makes Bevy specialise, queue and prepare every
//! caster it lists in that frame: thousands for the far level, two frames' worth of work. A depth map keeps the nearest
//! caster, so the same casters drawn in parts, in any order, over several frames give the same map: the first part clears
//! the target, the others load it (`sf_sky_bevy::sun_view::ViewPart`). The level takes the map in once every part was drawn
//! (`SunViewReport` answers for the whole redraw), and holds its last one until then.
//!
//! One view a frame over all five maps, the near level's first. `casters_per_frame` 0: every map whole, in the frame that
//! asked for it (the A/B arm).

use std::collections::VecDeque;

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_sky_bevy::sun_view::{SunViewRequest, ViewPart};
use sf_tunables::{Def, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

/// `surface.shelter.casters_per_frame`: [`ShelterSlicing::casters_per_frame`].
pub const SHELTER_CASTERS_PER_FRAME: Def<u32> = def!(count "surface.shelter.casters_per_frame" = 700)
    .range(0, 20_000)
    .unit(Unit::Count)
    .help("A shelter map with more casters than this is drawn in parts, one a frame; 0 draws every map whole at once")
    .source(Source::Guess);

/// A level's redraw, all its maps together, never takes more parts than this: it has to end before the next one is due (the near
/// level's every 30 frames) and leave the other level frames of its own.
// tunables: const (a bound that keeps the refresh interval, whatever the caster count)
const MAX_PARTS: usize = 12;

/// The live value of this module's tunable.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ShelterSlicing {
    /// [`SHELTER_CASTERS_PER_FRAME`].
    pub casters_per_frame: u32,
}

impl Default for ShelterSlicing {
    fn default() -> Self {
        Self { casters_per_frame: SHELTER_CASTERS_PER_FRAME.default_value() }
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<ShelterSlicing>();
    let _ = app.add_tunable(&SHELTER_CASTERS_PER_FRAME).bind_resource(|s: &mut ShelterSlicing, v| s.casters_per_frame = v);
}

/// The five maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Map {
    Shelter,
    Canopy,
    Underside,
    FarShelter,
    FarCanopy,
}

impl Map {
    fn far(self) -> bool {
        matches!(self, Self::FarShelter | Self::FarCanopy)
    }
}

/// The parts still to draw, in order.
#[derive(Debug, Default)]
pub(crate) struct Slices(VecDeque<(Map, SunViewRequest)>);

impl Slices {
    /// Forgets a level's parts: its redraw was called off, or a new one replaces it.
    pub(crate) fn drop_level(&mut self, far: bool) {
        self.0.retain(|(map, _)| map.far() != far);
    }

    /// Takes in one level's redraw, its maps cut in parts of `per` casters (0: whole), larger ones where that would be more than
    /// [`MAX_PARTS`] in all.
    pub(crate) fn push_level(&mut self, far: bool, maps: Vec<(Map, SunViewRequest)>, per: u32) {
        self.drop_level(far);
        let per = if per == 0 { 0 } else { per.max(least_part(&maps)) };
        let parts = maps.into_iter().flat_map(|(map, request)| cut(request, per).into_iter().map(move |part| (map, part)));
        if far {
            self.0.extend(parts);
        } else {
            let rest = std::mem::take(&mut self.0);
            self.0 = parts.chain(rest).collect();
        }
    }

    /// This frame's views: the next part, or with `per` 0 everything.
    pub(crate) fn next(&mut self, per: u32) -> Vec<(Map, SunViewRequest)> {
        let n = if per == 0 { self.0.len() } else { self.0.len().min(1) };
        self.0.drain(..n).collect()
    }
}

/// The smallest part, in casters, that keeps `maps` within [`MAX_PARTS`]: each map may end in a part that is not full.
fn least_part(maps: &[(Map, SunViewRequest)]) -> u32 {
    let casters: usize = maps.iter().map(|(_, r)| r.casters.len()).sum();
    u32::try_from(casters.div_ceil(MAX_PARTS - maps.len().min(MAX_PARTS - 1))).unwrap_or(u32::MAX)
}

/// The request as parts that list its casters once.
fn cut(request: SunViewRequest, per: u32) -> Vec<SunViewRequest> {
    let count = request.casters.len();
    let parts = if per == 0 { 1 } else { count.div_ceil(per as usize).max(1) };
    if parts == 1 {
        return vec![request];
    }
    let chunks = request.casters.chunks(count.div_ceil(parts));
    // Rounding up can fill fewer chunks than asked for.
    let of = u32::try_from(chunks.len()).expect("fewer parts than casters");
    (0..).zip(chunks).map(|(index, casters)| SunViewRequest { casters: casters.to_vec(), part: ViewPart { index, of }, ..request }).collect()
}

#[cfg(test)]
mod tests {
    use bevy_math::Mat4;
    use bevy_render::sync_world::MainEntity;

    use super::*;

    fn request(casters: u32, serial: u64) -> SunViewRequest {
        let e = |i| Entity::from_raw_u32(i).expect("an index");
        SunViewRequest {
            light: e(1),
            camera: e(2),
            subview: 0,
            image: bevy_asset::AssetId::default(),
            size: 4,
            view_from_world: Mat4::IDENTITY,
            clip_from_world: Mat4::IDENTITY,
            casters: (10..10 + casters).map(|i| (Entity::PLACEHOLDER, MainEntity::from(e(i)))).collect(),
            serial,
            part: ViewPart::default(),
        }
    }

    #[test]
    fn the_parts_list_every_caster_once() {
        for (casters, per) in [(0, 700), (1, 700), (700, 700), (701, 700), (5100, 700), (13, 4), (25, 2), (5100, 0)] {
            let whole = request(casters, 7);
            let parts = cut(whole.clone(), per);
            assert_eq!(parts.iter().flat_map(|p| p.casters.clone()).collect::<Vec<_>>(), whole.casters, "{casters} by {per}");
            assert!(!parts.is_empty());
            for (i, p) in parts.iter().enumerate() {
                assert_eq!((p.part.index as usize, p.part.of as usize, p.serial), (i, parts.len(), 7), "{casters} by {per}");
            }
        }
        assert_eq!(cut(request(5100, 0), 700).len(), 8);
    }

    /// BG-430: the near level's three maps share one queue, so the bound holds for them together.
    #[test]
    fn a_levels_maps_together_stay_within_the_bound() {
        for near in [[0, 0, 0], [5100, 900, 5100], [100_000, 1, 0], [30_000, 30_000, 30_000], [8401, 1, 1]] {
            let mut s = Slices::default();
            s.push_level(false, [Map::Shelter, Map::Canopy, Map::Underside].into_iter().zip(near.map(|n| request(n, 1))).collect(), 700);
            assert!(s.0.len() <= MAX_PARTS, "{near:?}: {} parts", s.0.len());
            assert_eq!(s.0.iter().map(|(_, r)| r.casters.len()).sum::<usize>(), near.iter().sum::<u32>() as usize, "{near:?}");
        }
        // Few casters: parts of the size asked for.
        let mut s = Slices::default();
        s.push_level(false, vec![(Map::Shelter, request(1400, 1)), (Map::Canopy, request(10, 1))], 700);
        assert_eq!(s.0.len(), 3);
    }

    #[test]
    fn one_view_a_frame_the_near_maps_first_and_a_new_redraw_replaces_the_old() {
        let mut s = Slices::default();
        s.push_level(true, vec![(Map::FarShelter, request(10, 1)), (Map::FarCanopy, request(1, 1))], 4);
        s.push_level(false, vec![(Map::Shelter, request(5, 2)), (Map::Canopy, request(0, 2))], 4);
        let order = |s: &mut Slices, per| std::iter::from_fn(|| Some(s.next(per)).filter(|v| !v.is_empty())).map(|v| v.iter().map(|(m, r)| (*m, r.serial, r.part.index)).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(s.next(4).len(), 1);
        // The near level is asked for again before its first redraw ended: from its first part.
        s.push_level(false, vec![(Map::Shelter, request(5, 3))], 4);
        let want = [(Map::Shelter, 3, 0), (Map::Shelter, 3, 1), (Map::FarShelter, 1, 0), (Map::FarShelter, 1, 1), (Map::FarShelter, 1, 2), (Map::FarCanopy, 1, 0)];
        assert_eq!(order(&mut s, 4), want.map(|w| vec![w]).to_vec());
        // All at once.
        s.push_level(true, vec![(Map::FarShelter, request(10, 4)), (Map::FarCanopy, request(1, 4))], 0);
        assert_eq!(order(&mut s, 0), [vec![(Map::FarShelter, 4, 0), (Map::FarCanopy, 4, 0)]]);
    }
}
