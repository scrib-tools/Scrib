use std::borrow::Cow;
use std::path::{Path, PathBuf};

use bevy_camera::{Camera, Camera3d, CompositingSpace, RenderTargetInfo};
use bevy_core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy_core_pipeline::tonemapping::tonemapping;
use bevy_core_pipeline::upscaling::upscaling;
use bevy_ecs::system::RunSystemOnce;
use bevy_math::{Vec2, Vec4};
use bevy_render::MainWorld;
use bevy_render::render_resource::ShaderType;
use bevy_render::sync_world::RenderEntity;
use bevy_ui_render::ui_pass;
use sf_view_bevy::Offscreen;
use wesl::syntax::{ModulePath, PathOrigin};

use super::*;
use crate::render::{Framing, Order, Orders, decode, extract, frame, pass_order, tight};

const ASKED: UVec2 = UVec2::new(256, 144);

fn picture(shade: u8) -> ViewPicture {
    ViewPicture { size: UVec2::ONE, rgba: vec![shade; 4] }
}

/// The GPU's side played by hand.
#[test]
fn a_question_gets_its_own_answer_once() {
    let mut p = ViewPictures::default();
    let gpu = p.inbox.clone();
    let first = p.ask(ASKED);
    assert_eq!(p.answer(first), Poll::Pending);
    gpu.put(first, Some(picture(1)));
    assert_eq!(p.answer(first), Poll::Ready(Some(picture(1))));
    assert_eq!((p.answer(first), p.asked), (Poll::Ready(None), None), "once, and nothing is left to draw");

    // Two in a row: the first one's late picture is not the second one's, in either order.
    let (second, third) = (p.ask(ASKED), p.ask(ASKED));
    assert_eq!(p.answer(second), Poll::Ready(None), "given up");
    gpu.put(second, Some(picture(2)));
    assert_eq!(p.answer(third), Poll::Pending);
    gpu.put(third, Some(picture(3)));
    gpu.put(second, Some(picture(2)));
    assert_eq!(p.answer(third), Poll::Ready(Some(picture(3))));

    // Given up: a late one waits for nobody and does not reach the next.
    let fourth = p.ask(ASKED);
    p.cancel();
    gpu.put(fourth, Some(picture(4)));
    assert_eq!((p.answer(fourth), p.asked), (Poll::Ready(None), None));
    let fifth = p.ask(ASKED);
    assert_eq!(p.answer(fifth), Poll::Pending);
    gpu.put(fifth, None);
    assert_eq!(p.answer(fifth), Poll::Ready(None), "declined");

    // The app is gone, the GPU is not.
    let last = p.ask(ASKED);
    drop(p);
    gpu.put(last, Some(picture(6)));
}

fn camera(size: UVec2, order: isize) -> (Camera3d, Camera) {
    let mut camera = Camera { order, ..Camera::default() };
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 });
    (Camera3d::default(), camera)
}

/// The game's world and the render world's, without a renderer.
struct Worlds(World);

impl Worlds {
    fn new() -> Self {
        let pictures = ViewPictures::default();
        let mut render = World::new();
        render.insert_resource(Orders::new(pictures.inbox.clone()));
        render.init_resource::<MainWorld>();
        render.resource_mut::<MainWorld>().insert_resource(pictures);
        Self(render)
    }

    /// A camera and its render entity.
    fn spawn(&mut self, camera: impl Bundle) -> (Entity, Entity) {
        let render = self.0.spawn_empty().id();
        (self.0.resource_mut::<MainWorld>().spawn((camera, RenderEntity::from(render))).id(), render)
    }

    fn pictures(&mut self) -> Mut<'_, ViewPictures> {
        self.0.resource_mut::<MainWorld>().into_inner().resource_mut::<ViewPictures>()
    }

    /// One frame's extraction: the view the pass will run on.
    fn frame(&mut self) -> Option<Order> {
        self.0.run_system_once(extract).expect("runs");
        self.0.resource::<Orders>().want
    }
}

#[test]
fn a_pass_is_ordered_only_for_an_open_question_and_on_the_games_front_view() {
    let mut w = Worlds::new();
    let screen = UVec2::new(2560, 1440);
    let (_, back) = w.spawn(camera(screen, 0));
    let (front, front_render) = w.spawn(camera(screen, 1));
    w.spawn((camera(screen, 2), Offscreen));
    let (idle, _) = w.spawn(camera(screen, 3));
    w.0.resource_mut::<MainWorld>().get_mut::<Camera>(idle).unwrap().is_active = false;
    assert_eq!(w.frame(), None, "nobody asked");

    let id = w.pictures().ask(ASKED);
    let order = Order { id, size: ASKED, view: front_render, pipeline: None };
    assert_eq!((w.frame(), w.frame()), (Some(order), Some(order)), "again until it is drawn");
    w.0.resource_mut::<MainWorld>().despawn(front);
    assert_eq!(w.frame().map(|o| o.view), Some(back));
    // Drawn, its pixels still on their way: not drawn twice.
    w.0.resource_mut::<Orders>().seen = id;
    assert_eq!(w.frame(), None);
    assert_eq!(w.pictures().answer(id), Poll::Pending);

    let id = w.pictures().ask(ASKED);
    assert_eq!(w.frame().map(|o| o.id), Some(id));
    w.pictures().cancel();
    assert_eq!(w.frame(), None);
}

#[test]
fn without_a_view_the_answer_is_none_at_once() {
    let mut w = Worlds::new();
    w.spawn((camera(ASKED, 0), Offscreen));
    let minimised = w.spawn(camera(UVec2::ZERO, 0)).0;
    let id = w.pictures().ask(ASKED);
    assert_eq!((w.frame(), w.pictures().answer(id)), (None, Poll::Ready(None)));
    // Back again: the next question is seen to.
    *w.0.resource_mut::<MainWorld>().get_mut::<Camera>(minimised).unwrap() = camera(ASKED, 0).1;
    let id = w.pictures().ask(ASKED);
    assert_eq!((w.frame().map(|o| o.id), w.pictures().answer(id)), (Some(id), Poll::Pending));
}

#[test]
fn the_picture_is_the_middle_of_the_view_and_no_texel_is_left_out() {
    let whole = |size: UVec2| frame(size, UVec2::ZERO, size, ASKED).unwrap();
    let full = Vec4::new(0.0, 0.0, 1.0, 1.0);
    assert_eq!(whole(UVec2::new(2560, 1440)), (Framing { part: full, size: ASKED.as_vec2(), taps: UVec2::splat(5) }, ASKED));
    assert_eq!(whole(UVec2::new(1920, 1080)).0.taps, UVec2::splat(4), "7.5 texels a pixel");
    assert_eq!(whole(ASKED).0.taps, UVec2::ONE);
    // Wider: the sides go. Taller: top and bottom.
    assert_eq!(whole(UVec2::new(5120, 1440)).0.part, Vec4::new(0.25, 0.0, 0.5, 1.0));
    assert_eq!(whole(UVec2::new(2560, 2880)).0.part, Vec4::new(0.0, 0.25, 1.0, 0.5));
    // A smaller view stays as small as it is.
    let (small, size) = whole(UVec2::new(128, 100));
    assert_eq!((small.taps, small.size, size), (UVec2::ONE, Vec2::new(128.0, 72.0), UVec2::new(128, 72)));
    // A view on the right half of its texture.
    let half = frame(UVec2::new(2560, 720), UVec2::new(1280, 0), UVec2::new(1280, 720), ASKED).unwrap().0;
    assert_eq!(half.part, Vec4::new(0.5, 0.0, 0.5, 1.0));
    assert_eq!(frame(ASKED, UVec2::ZERO, UVec2::ZERO, ASKED), None);
    assert_eq!(frame(ASKED, UVec2::ZERO, ASKED, UVec2::ZERO), None);
}

#[test]
fn rows_lose_their_padding_and_channels_keep_their_order() {
    let size = UVec2::new(2, 2);
    let raw = [[1, 2, 3, 255, 4, 5, 6, 255, 0, 0, 0, 0], [7, 8, 9, 255, 10, 11, 12, 255, 0, 0, 0, 0]].concat();
    let rgba = vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];
    assert_eq!(tight(&raw, size, 12), Some(ViewPicture { size, rgba: rgba.clone() }));
    assert_eq!(tight(&raw[..20], size, 12), Some(ViewPicture { size, rgba: rgba.clone() }), "the last row needs no padding");
    assert_eq!(tight(&rgba, size, 8), Some(ViewPicture { size, rgba: rgba.clone() }));
    assert_eq!(tight(&raw[..19], size, 12), None);
    assert_eq!((tight(&raw, size, 7), tight(&raw, UVec2::ZERO, 12)), (None, None));
}

/// In the schedule Bevy runs for a 3D camera, in whatever order the plugins add their systems.
#[test]
fn the_picture_is_taken_after_post_processing_and_before_the_ui() {
    let known = [type_of(tonemapping), type_of(ui_pass), type_of(upscaling)];
    for first in 0..4 {
        for backwards in [false, true] {
            let mut added = vec![
                ui_pass.after(Core3dSystems::PostProcess).before(upscaling),
                upscaling.after(Core3dSystems::PostProcess),
                pass_order(),
                tonemapping.in_set(Core3dSystems::PostProcess),
            ];
            added.rotate_left(first);
            if backwards {
                added.reverse();
            }
            let mut schedule = Core3d::base_schedule();
            for system in added {
                schedule.add_systems(system);
            }
            schedule.initialize(&mut World::new()).expect("no cycle");
            let runs: Vec<_> = schedule.systems().expect("built").map(|(_, s)| known.iter().position(|k| *k == s.system_type())).collect();
            assert_eq!(runs, [Some(0), None, Some(1), Some(2)], "tonemapping, the picture, UI, blit");
        }
    }
}

fn type_of<M>(system: impl IntoSystem<(), (), M>) -> std::any::TypeId {
    IntoSystem::into_system(system).system_type()
}

/// Module paths to files: the vendored `bevy_render` and this crate.
struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let package = match &path.origin {
            PathOrigin::Package(p) => p.rsplit('/').next().unwrap_or(p),
            _ => "",
        };
        let root = if package == "bevy_render" { here.join("../../vendor/bevy_render/src") } else { here.join("src") };
        let file: PathBuf = path.components.iter().fold(root, |f, c| f.join(c)).with_extension("wesl");
        std::fs::read_to_string(&file).map(Cow::Owned).map_err(|e| wesl::error::ResolveError::ModuleNotFound(path.clone(), format!("{}: {e}", file.display())))
    }

    /// As `bevy_shader`'s resolver: `importer/package` is `package`.
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        match &path.origin {
            PathOrigin::Package(p) if p.contains('/') => {
                ModulePath { origin: PathOrigin::Package(p.rsplit('/').next().unwrap_or(p).to_string()), components: path.components.clone() }
            }
            _ => path.clone(),
        }
    }
}

/// No GPU, no picture: linked as Bevy's shader cache does, for each encoding a view can have, and validated by naga.
#[test]
fn the_shader_compiles_for_every_encoding_and_reads_what_the_pass_writes() {
    let path = ModulePath { origin: PathOrigin::Package("sf_view_picture_bevy".into()), components: vec!["view_picture".into()] };
    for (space, curve) in [(None, None), (Some(CompositingSpace::Linear), None), (Some(CompositingSpace::Srgb), Some("srgb_to_linear")), (Some(CompositingSpace::Oklab), Some("oklab_to_linear_rgb"))] {
        let mut options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
        // The pipeline cache sets a def that is on, and drops the others.
        for def in ["SRGB_TO_LINEAR", "OKLAB_TO_LINEAR"] {
            options.features.flags.insert(def.into(), (decode(space) == Some(def)).into());
        }
        let wgsl = wesl::compile(&path, &options, &Files).map_err(|e| e.diagnostic().render_plain()).expect("links").to_string();
        for name in ["srgb_to_linear", "oklab_to_linear_rgb"] {
            assert_eq!(wgsl.contains(name), curve == Some(name), "{space:?}: {name}");
        }
        let module = naga::front::wgsl::parse_str(&wgsl).map_err(|e| e.emit_to_string(&wgsl)).expect("parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .map_err(|e| e.emit_to_string(&wgsl))
            .expect("validates");
        let span = module.types.iter().find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { span, .. } if t.name.as_deref().is_some_and(|n| n.contains("Framing")) => Some(u64::from(*span)),
            _ => None,
        });
        assert_eq!(span, Some(Framing::min_size().get()));
        assert!(module.entry_points.iter().any(|e| e.name == "fragment"));
    }
}
