//! `view level:<name>` (the CLI entry, which takes the clap `ViewFlags`); the levels themselves
//! are `mw_exterior_bevy::level` (TS1, `docs/specs/test-levels.md`).

use std::sync::Arc;
use std::time::Instant;

use mw_exterior_bevy::exterior::ExteriorOptions;
use mw_exterior_bevy::level::{LevelSetup, STARTED, actors, find, nav, pick_camera, rock_lab, scatter, texture_lab::{self, LabContent}, texture_stream_lab, weather_lab, worldspace};
use mw_install::MorrowindInstall;
use sf_level::Level;

/// `view level:<name>`: content (actors and records stay available), then the
/// streamed viewer in the level's worldspace. `--camera <name>` picks one of
/// the level's cameras; raw "ex,ey,ez,tx,ty,tz" still works.
pub(crate) fn view(install: &MorrowindInstall, name: &str, flags: crate::ViewFlags) -> crate::Result {
    let (vfs, options) = options(install, name, flags)?;
    mw_exterior_bevy::exterior::run(vfs, options)
}

/// What [`view`] opens: the content and the viewer's options in the level.
pub(crate) fn options(install: &MorrowindInstall, name: &str, mut flags: crate::ViewFlags) -> crate::Result<(Arc<sf_vfs::Vfs>, ExteriorOptions)> {
    let started = *STARTED.get_or_init(Instant::now);
    let (source, mut level) = find(name)?;
    lab_overrides(&mut level, &flags)?;
    let texture_lab = lab_content(&mut level, &flags);
    let rock_lab = (level.name == rock_lab::LEVEL).then(|| rock_lab::RockLabContent::new(flags.lab.rock_textures.as_deref()));
    let camera = pick_camera(&level, &mut flags.camera).clone();
    println!(
        "level {} ({source}): {} objects, cameras {}",
        level.name,
        level.objects.len(),
        level.cameras.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")
    );
    let (vfs, content) = mw_boot_bevy::load(install, false)?;
    let mut vfs = flags.delight(install, vfs, &content.db)?;
    // The texture-stream lab's charts: generated once into the cache, a loose top layer of the VFS (the
    // game's default asset source), so they load and stream like any game texture (textures.md S4d).
    if level.name == texture_stream_lab::NAME {
        let dir = mw_boot_bevy::bake::cache_root(flags.cache.clone())?.join("labs").join(texture_stream_lab::NAME);
        vfs = texture_stream_lab::mount(&vfs, &dir)?;
    }
    println!("content loaded in {:.2} s", started.elapsed().as_secs_f32());
    let ws = worldspace(&level.name);
    let start = crate::StreamStart::Placed { worldspace: ws.clone(), eye: camera.eye.as_dvec3(), target: camera.target.as_dvec3() };
    // The level's own hour and weather (anim-lab: clear noon) unless the command line sets them.
    flags.hour = flags.hour.or(level.hour);
    if flags.weather.is_none()
        && let Some(w) = &level.weather
    {
        flags.weather = Some(mw_environment_bevy::weather::parse_weather(w)?);
    }
    let flags_weather = flags.weather.clone();
    let mut options = flags.exterior_options(install, &content.db, format!("Bevyrrowind - level {}", level.name), start)?;
    if let (Some(name), Some(weather)) = (&level.climates, options.weather.as_mut()) {
        let hours = options.day * 24.0 + options.hour;
        weather_lab::lay(weather, name, &ws, flags_weather.as_ref(), hours)?;
    }
    let actors = actors::resolve(&level, &content.db);
    scatter::resolve_models(&mut level, &content.db);
    let mut placed = actors::resolve_placed(&level, &content.db);
    nav::stand(&level, &mut placed, &options.store, &options.manifest);
    let solids = nav::solids(&placed, &options.store, &options.manifest);
    options.actors = Some(Arc::new(content.db));
    options.level = Some(LevelSetup { level: Arc::new(level), worldspace: ws, actors: actors.into(), placed, solids, texture_lab, rock_lab, camera: camera.name });
    Ok((Arc::new(vfs), options))
}

/// The light-lab flags (`--lab-lights`, `--lab-ring`, `--lab-radius`, `--lab-orbit`) edit the
/// level's [`sf_level::LightRig`]: a perf sweep steps one of them per run.
fn lab_overrides(level: &mut Level, flags: &crate::ViewFlags) -> crate::Result<()> {
    let lab = &flags.lab;
    if lab.lights.is_none() && lab.ring.is_none() && lab.radius.is_none() && lab.orbit.is_none() {
        return Ok(());
    }
    let Some(rig) = level.lights.as_mut() else {
        return Err(format!("level {}: --lab-* flags need a level with `lights`", level.name).into());
    };
    rig.count = lab.lights.unwrap_or(rig.count);
    if let Some(radius) = lab.ring {
        rig.layout = sf_level::LightLayout::Ring { radius };
    }
    rig.radius = lab.radius.unwrap_or(rig.radius);
    rig.orbit = lab.orbit.unwrap_or(rig.orbit);
    let problems = level.problems();
    if problems.is_empty() { Ok(()) } else { Err(format!("level {}: {problems:?}", level.name).into()) }
}

/// The texture lab's content (`level:texture-lab`, or any level given `--lab-textures` /
/// `--lab-models`): the flags' lists or the defaults, with a `swatch-N` / `model-N` camera each.
fn lab_content(level: &mut Level, flags: &crate::ViewFlags) -> Option<LabContent> {
    let lab = &flags.lab;
    if level.name != texture_lab::LEVEL && lab.textures.is_none() && lab.models.is_none() {
        return None;
    }
    let content = LabContent::new(lab.textures.as_deref(), lab.models.as_deref());
    content.add_cameras(level);
    Some(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_records::RecordId;
    use sf_world::PlacementClass;
    use tes3::esp::{LightFlags, Npc};

    /// The perception lab (AI47) on the real records: its six guards resolve as NPC actors and
    /// its six street lights as lit `LIGH` placements with a mesh, so each one is a lamp the NPCs'
    /// light inputs (MA16 `LightHook`) see; its three things to throw (IN36) as items. Skips (passes) without a Morrowind install.
    #[test]
    fn perception_lab_resolves_on_the_install() {
        let (_, level) = find("perception-lab").expect("level parses and validates");
        assert_eq!((level.actors.len(), level.placed.len()), (6, 9), "six guards; six lamps and three things to throw");
        assert!(level.cameras.iter().any(|c| c.name == "hearing"));
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let (_, content) = mw_boot_bevy::load(&install, false).expect("content loads");
        let db = &content.db;
        let guards = actors::resolve(&level, db);
        assert_eq!(guards.len(), 6, "every guard id resolves");
        assert!(guards.iter().all(|g| g.kind == "NPC_" && db.get::<Npc>(&RecordId::new(&g.def.id)).is_some()));
        let placed = actors::resolve_placed(&level, db);
        assert_eq!(placed.len(), 9, "every placed id resolves");
        let (lamps, things): (Vec<_>, Vec<_>) = placed.iter().partition(|p| &*p.base.kind == "LIGH");
        assert_eq!((lamps.len(), things.len()), (6, 3));
        assert!(things.iter().all(|p| &*p.base.kind == "MISC" && p.model.is_some()), "IN36: items with a mesh");
        for p in lamps {
            assert_eq!((p.class, &*p.base.kind), (PlacementClass::Light, "LIGH"), "{}", p.base.id.as_str());
            assert!(p.model.is_some(), "{}: a lamp with a mesh", p.base.id.as_str());
            let light = db.get::<tes3::esp::Light>(&RecordId::new(p.base.id.as_str())).expect("LIGH record");
            let flags = light.data.flags;
            // `mw_walkers_bevy::light_inputs::light_record`: a gameplay light, lit when placed.
            assert!(light.data.radius > 0 && !flags.contains(LightFlags::NEGATIVE) && !flags.contains(LightFlags::OFF_BY_DEFAULT));
            #[allow(clippy::cast_precision_loss)]
            let reach = mw_world::convert::meters(light.data.radius as f32);
            eprintln!("{}: reach {reach:.1} m at {:?}", p.base.id.as_str(), p.transform.pos);
        }
        let ids: std::collections::HashSet<_> = placed.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), 9, "placement ids are distinct");
    }
    /// BG-79: where a placed lamp's light ends up in its model. The game moves the light to the
    /// model's `AttachLight` node (`mw_assets::lights::attach_lights`); without one it stays at the
    /// model root, as `OpenMW` does (`components/sceneutil/lightutil.cpp` `addLight`, 388d36cd).
    /// The shadow lab's candle has the node at its flame (0.39 m up); its street light has none, so
    /// its light sits at the hook with the whole lantern hanging below it (to -0.70 m): the lantern
    /// is between its own light and everything under it. Skips without an install.
    #[test]
    fn shadow_lab_lamps_attach_points() {
        let (_, level) = find("shadow-lab").expect("level parses and validates");
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let (vfs, content) = mw_boot_bevy::load(&install, false).expect("content loads");
        let placed = actors::resolve_placed(&level, &content.db);
        let attach = |id: &str| {
            let p = placed.iter().find(|p| p.base.id.as_str() == id).expect("placed in the lab");
            let model = p.model.as_ref().expect("a lamp with a mesh");
            let nif = mw_nif::load(&vfs.read(&sf_vfs::VfsPath::new(model.as_str()).unwrap()).unwrap()).expect("model parses");
            let world = mw_nif::world_transforms(&nif);
            let node = nif.nodes.iter().zip(&world).find(|(n, _)| n.name.eq_ignore_ascii_case("AttachLight")).map(|(_, t)| t.translation.y);
            (node, mw_nif::visible_bounds(&nif).expect("visible geometry"))
        };
        let (candle, _) = attach("light_com_candle_01");
        assert!(candle.is_some_and(|y| (0.3..0.5).contains(&y)), "candle light at its flame: {candle:?}");
        let (street, (lo, hi)) = attach("light_de_streetlight_01");
        assert_eq!(street, None, "the street light has no AttachLight: its light stays at the hook");
        assert!(lo[1] < -0.6 && hi[1] < 0.05, "the lantern hangs below its light: {lo:?}..{hi:?}");
        // BG-119 (SH-52): its baked emitter puts the light inside the lantern's glowing glass, and
        // only part of the lantern is its enclosure (the rest casts).
        let model = mw_bake::model_path("l/light_de_streetlight_01.nif").expect("path");
        let nif = mw_nif::load(&vfs.read(&sf_vfs::VfsPath::new(&model).unwrap()).unwrap()).expect("model parses");
        let emitter = mw_bake::lamps::detect(&nif, None);
        let (glo, ghi) = mw_bake::lamps::glow_bounds(&nif).expect("the lantern glows");
        let at = emitter.light_at.expect("a light position");
        assert!((0..3).all(|i| at[i] >= glo[i] - 1e-3 && at[i] <= ghi[i] + 1e-3), "the light inside the glass: {at:?} in {glo:?}..{ghi:?}");
        let meshes = nif.nodes.iter().filter(|n| n.mesh.is_some_and(|m| !nif.meshes[m].collision)).count();
        assert!(!emitter.enclosure.is_empty() && emitter.enclosure.len() < meshes, "a part of the lantern is its enclosure: {emitter:?}");
    }
}
