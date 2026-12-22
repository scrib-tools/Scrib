//! The far forest drawn by the ground's own surface (big-world-rendering.md "T2 in the terrain"): a generic input, off
//! until a writer (`sf_bigworld_bevy`) fills [`CanopyLayer`]. The terrain binds the writer's two textures, copies its
//! shader parameters into its own buffer, compiles the `CANOPY` code into the ground's pipelines and grows the culling
//! bounds by the lift. What the numbers mean is the writer's (`sf_bigworld_bevy::shaders::canopy`): the terrain never
//! reads them. Heights read by physics, water, blending and the far shadow never include the lift.

use bevy_asset::{Assets, Handle};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use sf_terrain::cdlod::{CdlodSettings, MAX_LOD, NodeKey};

use crate::TerrainMaterial;

/// Shader parameter slots (`vec4<f32>`) of the canopy (`common.wesl` `P_CANOPY`).
// tunables: const (layout: four shared slots and one for each of the eight cover levels)
pub const CANOPY_SLOTS: usize = 12;

/// The forest canopy on the ground. Default: off, and none of its code is in the ground's pipelines.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CanopyLayer {
    pub enabled: bool,
    /// Cover, a filterable 2D array (binding 124). `None` keeps the layer off.
    pub cover: Option<Handle<Image>>,
    /// Crowns, a filterable 2D texture with mips (binding 125). `None` keeps the layer off. Both textures are read with
    /// the ground layers' sampler (repeating, trilinear, anisotropic).
    pub crowns: Option<Handle<Image>>,
    /// Copied as they are to the shader's `P_CANOPY` slots, in render space: rewritten every frame by the writer.
    pub slots: [[f32; 4]; CANOPY_SLOTS],
    /// The most the canopy raises any point of the ground, metres. Changing it rebuilds the patches' bounds, so whole
    /// steps are better than a value that creeps.
    pub max_lift_m: f32,
    /// Distance from the camera before which nothing is raised, metres.
    pub start_m: f32,
}

impl CanopyLayer {
    /// Whether the ground draws it: switched on, with both textures there.
    #[must_use]
    pub const fn is_on(&self) -> bool {
        self.enabled && self.cover.is_some() && self.crowns.is_some()
    }

    /// What the patches' bounds depend on.
    pub(crate) fn reach(&self) -> CanopyReach {
        if self.is_on() && self.max_lift_m > 0.0 {
            CanopyReach { lift_m: self.max_lift_m, start_m: self.start_m }
        } else {
            CanopyReach::default()
        }
    }
}

/// How high and from which distance on the canopy raises the ground ([`CanopyLayer`]); default: nowhere.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CanopyReach {
    pub lift_m: f32,
    pub start_m: f32,
}

impl CanopyReach {
    /// What the bounds of a selected node of `lod`, `span_m` between its lowest and highest ground, grow by upwards:
    /// the whole lift where any of its points can lie past the start. A node is drawn at a level only where part of it
    /// is within that level's range (the coarsest has none), so its farthest point is at most its own diagonal beyond.
    pub fn margin_m(self, cdlod: &CdlodSettings, lod: i8, span_m: f32) -> f32 {
        if self.lift_m <= 0.0 {
            return 0.0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let side = NodeKey::node_samples(lod) as f32 * NodeKey::spacing(0);
        let farthest = cdlod.range(lod) + (2.0 * side * side + span_m * span_m).sqrt();
        if lod >= MAX_LOD || farthest > self.start_m { self.lift_m } else { 0.0 }
    }
}

/// Gives the canopy's textures and pipeline switch to the ground material when they changed. The material is only
/// touched then: a touched material is prepared again.
pub(crate) fn attach_canopy(layer: Res<CanopyLayer>, mut materials: ResMut<Assets<TerrainMaterial>>) {
    let on = layer.is_on();
    // Off lets go of the textures: the layout then binds Bevy's fallback images.
    let want = |h: &Option<Handle<Image>>| if on { h.clone() } else { None };
    let (cover, crowns) = (want(&layer.cover), want(&layer.crowns));
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, m)| m.canopy != on || m.canopy_cover != cover || m.canopy_crowns != crowns)
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = materials.get_mut(id) {
            m.canopy = on;
            m.canopy_cover.clone_from(&cover);
            m.canopy_crowns.clone_from(&crowns);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::{App, TaskPoolPlugin, Update};
    use bevy_asset::{AssetApp, AssetPlugin};

    use super::*;
    use crate::material::TerrainKey;

    fn layer(images: &mut Assets<Image>) -> CanopyLayer {
        CanopyLayer {
            enabled: true,
            cover: Some(images.add(Image::default())),
            crowns: Some(images.add(Image::default())),
            slots: [[0.0; 4]; CANOPY_SLOTS],
            max_lift_m: 20.0,
            start_m: 1000.0,
        }
    }

    /// The material's key follows the layer on and off again, and a layer without a texture stays off.
    #[test]
    fn the_layer_switches_the_material_and_back() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<TerrainMaterial>()
            .init_resource::<CanopyLayer>()
            .add_systems(Update, attach_canopy);
        let id = app.world_mut().resource_mut::<Assets<TerrainMaterial>>().add(TerrainMaterial::default());
        let on = layer(&mut app.world_mut().resource_mut::<Assets<Image>>());
        let seen = |app: &mut App, l: CanopyLayer| {
            app.insert_resource(l);
            app.update();
            let m = app.world().resource::<Assets<TerrainMaterial>>().get(&id).expect("material");
            (TerrainKey::from(m).canopy, m.canopy_cover.is_some(), m.canopy_crowns.is_some())
        };
        assert_eq!(seen(&mut app, CanopyLayer::default()), (false, false, false));
        assert_eq!(seen(&mut app, on.clone()), (true, true, true));
        assert_eq!(seen(&mut app, CanopyLayer { crowns: None, ..on.clone() }), (false, false, false));
        assert_eq!(seen(&mut app, on.clone()), (true, true, true));
        assert_eq!(seen(&mut app, CanopyLayer { enabled: false, ..on }), (false, false, false));
    }

    /// No point of a selected node that the canopy can raise lies outside the bounds: past the start every level's
    /// margin holds the lift, and near levels pay nothing.
    #[test]
    #[allow(clippy::float_cmp, clippy::cast_possible_truncation, reason = "the lift is passed on as it is")]
    fn bounds_hold_the_lift_wherever_it_can_start() {
        let cdlod = CdlodSettings::default();
        let reach = CanopyReach { lift_m: 20.0, start_m: 1000.0 };
        for lod in sf_terrain::cdlod::MIN_LOD..=MAX_LOD {
            let side = NodeKey::node_samples(lod) as f32 * 0.5;
            // The far corner of a node whose near corner is just inside its level's range.
            let far = cdlod.range(lod) + side * 2f32.sqrt();
            if far > reach.start_m || lod == MAX_LOD {
                assert_eq!(reach.margin_m(&cdlod, lod, 0.0), 20.0, "lod {lod} reaches {far} m");
            }
        }
        assert_eq!(reach.margin_m(&cdlod, 0, 5.0), 0.0, "the ground at the feet is far from the start");
        let near = CanopyReach { start_m: 1e9, ..reach };
        assert_eq!(near.margin_m(&cdlod, MAX_LOD, 0.0), 20.0, "the coarsest level has no range");
        assert_eq!(CanopyReach::default().margin_m(&cdlod, MAX_LOD, 0.0), 0.0);
        let mut images = Assets::<Image>::default();
        let on = layer(&mut images);
        assert_eq!(on.reach(), reach);
        assert_eq!(CanopyLayer { enabled: false, ..on }.reach(), CanopyReach::default());
    }
}
