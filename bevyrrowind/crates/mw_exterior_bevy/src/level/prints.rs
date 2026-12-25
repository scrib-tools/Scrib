//! A level's `prints` (superfargoth test-levels.md "Part 2"): lines of steps already in the snow or ash when the level opens. They
//! go the way of any foot that comes down (`crate::trails::foot_stamps`): an oval ([`TrailStamp`]) and the shape near the camera
//! ([`PrintMark`]), each as soon as there is snow or ash to press and the camera is near. While shaped prints are off only the
//! ovals lie there; the shapes follow when they are switched on. A panel's button `level.prints.again` presses them once more.

use bevy::math::DVec3;
use bevy::prelude::*;
use sf_app_bevy::WorldAlive;
use sf_app_bevy::bevy_state::prelude::OnEnter;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_surface_bevy::sf_surface::trail::{FOOT_HALF_M, MAX_STAMPS, STAMP_RANGE_M};
use sf_surface_bevy::{PrintMark, PrintSettings, PrintShapes, SurfaceOrigin, SurfaceSystems, SurfaceWeatherCamera, TrailFrame, TrailStamp};

/// The most prints pressed in one frame: the ring takes [`MAX_STAMPS`], and people walk too.
const PER_FRAME: usize = MAX_STAMPS / 2;

/// One foot of the level's lines, and what of it is still to be pressed.
#[derive(Clone, Debug)]
struct Foot {
    mark: PrintMark,
    oval: bool,
    shape: bool,
}

#[derive(Resource)]
struct Lines {
    all: Vec<Foot>,
    waiting: Vec<Foot>,
}

/// Presses `level`'s lines of prints; nothing for a level without them.
pub(super) fn add(app: &mut App, level: &Level) {
    if level.prints.is_empty() {
        return;
    }
    let all = feet_of(level);
    app.insert_resource(Lines { waiting: all.clone(), all })
        .add_systems(OnEnter(WorldAlive), again)
        .add_systems(PostUpdate, press.after(crate::exterior::surface_glue).before(SurfaceSystems))
        .kit_action("level.prints.again", |world, _| {
            world.resource_mut::<Lines>().again();
            "Pressed again".to_owned()
        });
}

/// The feet of every line, on the level's land (0 where it has none).
fn feet_of(level: &Level) -> Vec<Foot> {
    let ground = |p: Vec2| level.land.as_ref().and_then(|l| l.ground(p.as_dvec2())).unwrap_or(0.0);
    level
        .prints
        .iter()
        .flat_map(|line| line.steps().map(move |step| (line, step)))
        .map(|(line, step)| {
            let at = WorldPos::from_f64(DVec3::new(f64::from(step.at.x), ground(step.at), f64::from(step.at.y)));
            let mark = PrintMark { at, forward: step.forward, half_m: FOOT_HALF_M, scale: line.size, depth: 1.0, shape: RecordId::new(&line.shape), left: step.left };
            Foot { mark, oval: true, shape: true }
        })
        .collect()
}

impl Lines {
    fn again(&mut self) {
        self.waiting.clone_from(&self.all);
    }
}

fn again(mut lines: ResMut<Lines>) {
    lines.again();
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn press(
    mut lines: ResMut<Lines>,
    trail: Res<TrailFrame>,
    settings: Res<PrintSettings>,
    shapes: Res<PrintShapes>,
    origin: Res<SurfaceOrigin>,
    cameras: Query<&GlobalTransform, With<SurfaceWeatherCamera>>,
    mut ovals: MessageWriter<TrailStamp>,
    mut marks: MessageWriter<PrintMark>,
) {
    let Some(camera) = cameras.iter().next().map(GlobalTransform::translation) else { return };
    if lines.waiting.is_empty() || !(trail.on && trail.depth_m > 0.0) {
        return;
    }
    let mut left = PER_FRAME;
    lines.waiting.retain_mut(|foot| {
        let PrintMark { at, forward, half_m, depth, .. } = foot.mark;
        let now = foot.oval || settings.on;
        if left == 0 || !now || origin.0.delta_f32(at).distance(camera) > STAMP_RANGE_M {
            return true;
        }
        left -= 1;
        if foot.oval {
            ovals.write(TrailStamp { at, forward, half_m, depth });
            foot.oval = false;
        }
        if foot.shape && settings.on {
            if shapes.index(&foot.mark.shape).is_none() {
                warn_once!("level: no print shape {}", foot.mark.shape.as_str());
            }
            marks.write(foot.mark.clone());
            foot.shape = false;
        }
        foot.shape
    });
}

#[cfg(test)]
#[path = "prints_tests.rs"]
mod tests;
