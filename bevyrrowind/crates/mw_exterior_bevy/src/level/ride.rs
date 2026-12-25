//! A level's mounts (superfargoth `mounts.md`): the file beside it (`levels/<name>.mounts.toml`, `sf_mount::places`) says which
//! kind stands where on the level's land. Ridden while `mounts.enabled` is on. **Kit value** `ride-now`, **action** `ride-whistle`.

use std::sync::Arc;

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::{FocusBodies, FocusBody};
use sf_app_bevy::WorldAlive;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_mount_bevy::sf_mount::{MountFile, PlacesFile, Stands};
use sf_mount_bevy::{Coat, Mount, Riding, Whistle};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::WorldspaceRegistry;

/// The level's mounts, each on the ground, and where they are.
#[derive(Resource)]
struct Mounts(Vec<(Stands, Arc<sf_mount_bevy::sf_mount::Mount>, WorldPos, PlacementId)>, WorldspaceId);

fn read(level: &Level, worldspace: &WorldspaceId, text: &str) -> Result<Mounts, String> {
    let kinds = MountFile::shipped()?;
    let mut out = Vec::new();
    for (i, s) in PlacesFile::parse(text, &kinds)?.stands.into_iter().enumerate() {
        let kind = kinds.get(&s.kind).ok_or("no such mount")?.clone();
        let y = level.land.as_ref().and_then(|l| l.ground(s.at.into())).ok_or_else(|| format!("a \"{}\" at {:?} is off the land", s.kind, s.at))?;
        let at = WorldPos::from_f64(bevy::math::DVec3::new(s.at[0], y, s.at[1]));
        out.push((s, Arc::new(kind), at, PlacementId::from_key("level", format!("{}/mount/{i}", level.name).as_bytes())));
    }
    Ok(Mounts(out, worldspace.clone()))
}

/// Adds the mounts to a run of `level`; nothing for a level without the file.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    let Some((path, text)) = super::file_text(&format!("{}.mounts.toml", level.name)) else { return };
    let mounts = match read(level, worldspace, &text) {
        Err(e) => return error!("level: {}: {e}", path.display()),
        Ok(m) => m,
    };
    info!("level: {} mounts", mounts.0.len());
    app.insert_resource(mounts)
        .add_systems(OnEnter(WorldAlive), spawn.after(super::spawn))
        .add_systems(OnExit(WorldAlive), take_down)
        .kit_action("ride-whistle", |w, _| {
            let riders: Vec<_> = w.query_filtered::<Entity, With<PlayerBody>>().iter(w).collect();
            w.write_message_batch(riders.into_iter().map(|rider| Whistle { rider }));
            "whistled".to_owned()
        })
        .kit_value("ride-now", |w| {
            let mut riders = w.try_query_filtered::<&Riding, With<PlayerBody>>()?;
            let on = riders.iter(w).next().and_then(|r| w.get::<Mount>(r.mount));
            Some(KitValue::Text(on.map_or_else(|| "on foot".to_owned(), |m| format!("{}, {:.0} m/s", m.gait().unwrap_or("stands"), m.speed()))))
        });
}

fn spawn(world: &mut World) {
    world.resource_scope(|world, mounts: Mut<Mounts>| {
        let entry = WorldspaceRegistry::ensure_in(world, &mounts.1);
        for (stands, kind, at, placement) in &mounts.0 {
            let mount = Mount::new(kind.clone(), *placement, mounts.1.clone(), *at, stands.yaw.to_radians());
            sf_mount_bevy::spawn(world, entry, mount, Coat(stands.coat, stands.saddle));
            let what = FocusBody { placement: *placement, record: format!("mount/{}", kind.name), fallback: kind.name.clone() };
            world.get_resource_or_init::<FocusBodies>().insert_loose(&mounts.1, what);
        }
    });
}

fn take_down(mut commands: Commands, mounts: Query<Entity, With<Mount>>) {
    mounts.iter().for_each(|e| commands.entity(e).despawn());
}

#[cfg(test)]
#[path = "ride_tests.rs"]
mod tests;
