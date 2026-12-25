//! A live character on its own stage, for a screen that shows the body (a dressing view, a character sheet).
//!
//! Put a [`StageView`] on a UI node: while it is there, the subject's body, clothes and held things are drawn a second
//! time by a camera of their own, with studio lights that reach nothing else, into an image of the node's size on the
//! screen. The game's camera, its exposure and the world's lights are left alone, and the world is never in the way.
//!
//! The picture is live. A change of parts (an equip) or of size is drawn into a second image; the old one stays on the
//! screen until the new one is whole, so no frame shows half a body: one drawn frame when the parts' pipelines are known.
//! [`StagePicture::ready`] tells when the first one is there.
//!
//! **Edges:** the picture is drawn larger than the node (`stage.supersample`) and averaged down. Temporal anti-aliasing
//! smears while the camera glides, FXAA and SMAA miss dark hair on a clear background, and MSAA leaves cut-out textures
//! jagged unless their materials ask for alpha to coverage; supersampling treats edges, cut-outs and highlights alike.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::embedded_asset;
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::prelude::*;
use bevy_transform::TransformSystems;
use bevy_ui::UiSystems;
use bevy_ui_render::UiMaterialPlugin;
use sf_character_bevy::StageCopySystems;
use sf_tunables_bevy::TunablesAppExt;

#[cfg(test)]
mod gpu_tests;
mod backdrop;
mod look;
mod pick;
mod shot;
mod stage;
pub mod tunables;

pub use backdrop::StageBackdrop;
pub use look::StageMaterial;
pub use pick::{Seen, StageAsk};
pub use shot::{StageLens, StageShot};
pub use stage::{StageCamera, StageLamp, StagePicture, StageView};
pub use tunables::TUNABLES;

/// When the stage moves its camera and lights, in `PostUpdate`: the body's pose and the layout are this frame's.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StageSystems;

/// Draws every [`StageView`]. Needs `sf_character_bevy`'s plugin for the copies, and `sf_picture_bevy`'s to know when
/// they can be drawn (without it: after `stage.settle_frames`).
pub struct StagePlugin;

impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/stage_picture.wesl");
        app.register_tunables(TUNABLES).add_plugins(UiMaterialPlugin::<StageMaterial>::default());
        add_systems(app);
    }
}

fn add_systems(app: &mut App) {
    app.add_observer(stage::strike).add_systems(PostUpdate, backdrop::dim.before(UiSystems::Prepare)).add_systems(
        PostUpdate,
        stage::drive
            .in_set(StageSystems)
            .after(StageCopySystems)
            .after(TransformSystems::Propagate)
            .after(UiSystems::PostLayout)
            .before(VisibilitySystems::UpdateFrusta),
    );
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use bevy_math::Vec2;
    use bevy_ui::ComputedNode;
    use sf_character_bevy::{OnStage, StageCopy};
    use sf_picture_bevy::{DrawProbe, LightSet};

    use super::*;

    /// The first picture, an equip and a resize each wait for the probe, the old picture staying on the node; the node gone,
    /// nothing is left. The copies are made by hand here (`sf_character_bevy` tests its own).
    #[test]
    fn a_change_keeps_the_old_picture_until_the_new_one_is_whole_and_closing_leaves_nothing() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StageMaterial>()
            .init_resource::<DrawProbe>();
        add_systems(&mut app);
        let before = app.world().entities().count_spawned();
        let world = app.world_mut();
        let body = world.spawn(GlobalTransform::from_xyz(3.0, 1.0, 2.0)).id();
        let part = |world: &mut World| world.spawn((StageCopy, Visibility::Visible, ChildOf(body))).id();
        let shirt = part(world);
        let shot = StageShot { eye: Vec3::new(0.0, 1.0, 3.0), shown: Vec3::Y, aim: Vec3::Y, fov_deg: 40.0 };
        let lights = LightSet::from_tunables(&sf_tunables::Tunables::default());
        let view = StageView { subject: body, shot, blend_s: 0.4, lights, glow: LinearRgba::WHITE, glow_scale: Vec2::ONE, frame: Vec2::new(2.0, 1.0) };
        let sized = |x: f32| ComputedNode { size: Vec2::new(x, 720.0), ..ComputedNode::DEFAULT };
        let node = world.spawn((view, sized(640.0))).id();
        let picture = |app: &App| app.world().get::<StagePicture>(node).unwrap().image().cloned();
        // `drive` asks anew after a change; until the probe says yes the node keeps what it has.
        let settle = |app: &mut App, was: Option<Handle<Image>>| {
            (0..4).for_each(|_| app.update());
            assert_eq!(picture(app), was, "not whole yet");
            app.world().resource::<DrawProbe>().answer(true);
            (0..6).for_each(|_| app.update());
            assert!(picture(app).is_some() && picture(app) != was, "the new one");
            picture(app)
        };
        let first = settle(&mut app, None);
        assert!(app.world().get::<OnStage>(body).is_some());
        let camera = app.world_mut().query_filtered::<&GlobalTransform, With<StageCamera>>().single(app.world()).unwrap().translation();
        assert!((camera - Vec3::new(3.0, 2.0, 5.0)).length() < 1e-4, "ahead of the body: {camera}");
        part(app.world_mut());
        app.world_mut().despawn(shirt);
        let second = settle(&mut app, first.clone());
        part(app.world_mut());
        let again = settle(&mut app, second);
        assert_eq!(again, first, "the two images take turns");
        app.world_mut().entity_mut(node).insert(sized(800.0));
        let third = settle(&mut app, again);
        let size = app.world().resource::<Assets<Image>>().get(&third.unwrap()).unwrap().size();
        assert_eq!(size, UVec2::new(1600, 1440), "the node's real size, twice as large");
        app.world_mut().despawn(node);
        app.update();
        assert!(app.world().get::<OnStage>(body).is_none());
        app.world_mut().despawn(body);
        app.update();
        // The observer's and the systems' own entities came before the count.
        assert_eq!(app.world_mut().query_filtered::<(), Or<(With<StageCamera>, With<StageLamp>)>>().iter(app.world()).count(), 0);
        assert!(app.world().entities().count_spawned() <= before + 1, "nothing left behind");
    }

    /// A shaped person instead of a character: the view gets its picture, and another shape is a change like an equip.
    #[test]
    fn a_human_on_stage_gets_its_picture_and_keeps_it_until_the_next_shape_is_whole() {
        use sf_character_bevy::SfCharacterPlugin;
        use sf_human_bevy::sf_human::HumanShape;
        use sf_human_bevy::{Human, HumanBody, HumanPlugin, HumanSettings};

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin))
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .init_asset::<StageMaterial>()
            .init_resource::<DrawProbe>()
            .add_plugins((SfCharacterPlugin, HumanPlugin));
        add_systems(&mut app);
        // The switch's own default comes with the first frame.
        app.update();
        app.insert_resource(HumanSettings { enabled: true });
        let shaped = |app: &mut App, who: Entity, shape: &HumanShape| {
            for _ in 0..1000 {
                app.update();
                if app.world().get::<HumanBody>(who).unwrap().shape() == Some(shape) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("no figure of {shape:?}");
        };
        let who = app.world_mut().spawn(Human::default()).id();
        let shot = StageShot { eye: Vec3::new(0.0, 1.0, 3.0), shown: Vec3::Y, aim: Vec3::Y, fov_deg: 40.0 };
        let lights = LightSet::from_tunables(&sf_tunables::Tunables::default());
        let view = StageView { subject: who, shot, blend_s: 0.4, lights, glow: LinearRgba::WHITE, glow_scale: Vec2::ONE, frame: Vec2::ONE };
        let node = app.world_mut().spawn((view, ComputedNode { size: Vec2::new(640.0, 720.0), ..ComputedNode::DEFAULT })).id();
        let picture = |app: &App| app.world().get::<StagePicture>(node).unwrap().image().cloned();
        let answered = |app: &mut App| {
            app.world().resource::<DrawProbe>().answer(true);
            (0..6).for_each(|_| app.update());
            picture(app)
        };
        shaped(&mut app, who, &HumanShape::default());
        (0..4).for_each(|_| app.update());
        assert_eq!(picture(&app), None, "not drawable yet");
        let first = answered(&mut app);
        assert!(first.is_some(), "ready");
        let tall = HumanShape(vec![("legs".to_owned(), 1.0)]);
        app.world_mut().get_mut::<Human>(who).unwrap().shape = tall.clone();
        shaped(&mut app, who, &tall);
        assert!(app.world().get::<StagePicture>(node).unwrap().changing(), "asked for in the frame the new figure is there");
        assert_eq!(picture(&app), first, "the one before stays on the node");
        let second = answered(&mut app);
        assert!(second.is_some() && second != first);
    }
}
