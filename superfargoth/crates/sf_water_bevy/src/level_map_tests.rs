//! M2: the water level map's compose uniform, its input priority order and its settings layout.

#![allow(clippy::float_cmp)]

use bevy_math::{DVec2, IVec3, Vec4};
use bevy_render::render_resource::binding_types::uniform_buffer;
use bevy_render::render_resource::{BindGroupLayoutDescriptor, BindGroupLayoutEntries, ShaderStages};
use sf_water::level_map::LevelMapLayout;

use crate::level_map::{LevelMapInput, LevelMapInputs, LevelMapSettings, LevelMapUniform, MAX_LEVELS, run_order, uniform_for};

fn small() -> LevelMapLayout {
    LevelMapLayout { levels: 4, texels: 16, finest: 0.5 }
}

/// The uniform puts each level's low corner in render space under the floating origin, the texel
/// size and side, keeps the eye in the centre texel, and leaves the unused levels zero.
#[test]
fn the_uniform_puts_every_levels_origin_under_the_floating_origin() {
    let l = small();
    let eye = DVec2::new(600.0, -300.0);
    let cell = IVec3::new(2, 1, -1);
    let u = uniform_for(l, eye, cell, 12.5);
    assert_eq!(u.shape, Vec4::new(4.0, 16.0, 0.5, 12.5));
    let o = DVec2::new(2.0 * f64::from(sf_coords::GRID_CELL), -f64::from(sf_coords::GRID_CELL));
    for level in 0..l.levels {
        let t = l.texel_size(level);
        let origin = l.origin(level, eye);
        #[allow(clippy::cast_precision_loss)]
        let low = DVec2::new(origin[0] as f64 * t, origin[1] as f64 * t) - o;
        let got = u.origins[level as usize];
        assert!((f64::from(got.x) - low.x).abs() < 1e-3, "level {level} x: {} vs {}", got.x, low.x);
        assert!((f64::from(got.y) - low.y).abs() < 1e-3, "level {level} z: {} vs {}", got.y, low.y);
        assert!((f64::from(got.z) - t).abs() < 1e-6);
        assert!((f64::from(got.w) - l.side(level)).abs() < 1e-3);
        // The eye lies in the centre texel (texels / 2) of the level.
        let local = l.world_to_texel(level, eye, eye);
        let half = f64::from(l.texels / 2);
        assert!(local.x >= half && local.x < half + 1.0 && local.y >= half && local.y < half + 1.0, "level {level}: local {local:?}");
    }
    for level in l.levels as usize..MAX_LEVELS {
        assert_eq!(u.origins[level], Vec4::ZERO);
    }
}

fn dummy(name: &str, priority: i32) -> LevelMapInput {
    LevelMapInput {
        name: name.into(),
        priority,
        shader: bevy_asset::Handle::default(),
        entry_point: "main".into(),
        layout: BindGroupLayoutDescriptor::new("test_input", &BindGroupLayoutEntries::sequential(ShaderStages::COMPUTE, (uniform_buffer::<LevelMapUniform>(false),))),
        prepare: Box::new(|_| None),
    }
}

/// Inputs run in ascending priority (higher overwrites lower); equal priorities keep registration order.
#[test]
fn the_input_registry_runs_in_ascending_priority() {
    let mut reg = LevelMapInputs::default();
    for (name, priority) in [("a", 2), ("b", -1), ("c", 5), ("d", 2)] {
        reg.inputs.push(dummy(name, priority));
    }
    let order = run_order(&reg.inputs);
    let names: Vec<&str> = order.iter().map(|&i| reg.inputs[i].name.as_str()).collect();
    assert_eq!(names, ["b", "a", "d", "c"]);
}

/// The settings default to the M1 layout, clamp to the uniform's levels and a usable side.
#[test]
fn the_settings_make_the_layout() {
    let l = LevelMapSettings::default().layout();
    let d = LevelMapLayout::default();
    assert_eq!((l.levels, l.texels), (d.levels, d.texels));
    assert!((l.finest - d.finest).abs() < 1e-9);
    let l = LevelMapSettings { levels: 40, texels: 0, finest_m: 0.25 }.layout();
    assert_eq!((l.levels, l.texels), (u32::try_from(MAX_LEVELS).expect("fits"), 2));
    assert!((l.finest - 0.25).abs() < 1e-9);
}
