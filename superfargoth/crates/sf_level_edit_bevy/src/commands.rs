//! The console's commands on the selected object of a level, and what a click on one selects.

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_shape::Ray3d;
use bevy_transform::components::GlobalTransform;
use glam::Vec3;
use sf_console_bevy::overlay::ConsoleSelection;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Invocation, Param};
use sf_console_bevy::{ConsoleAppExt, PickHit};
use sf_level_bevy::place::{LevelPart, LevelProp};

use crate::{Change, LevelEdit, begin, change, met, save, undo};

/// The commands and the picker (crate docs). After the console's own plugins.
pub struct LevelEditPlugin;

impl Plugin for LevelEditPlugin {
    fn build(&self, app: &mut App) {
        let number = |name: &str| Param::new(name, ArgKind::float());
        app.init_resource::<ConsoleSelection>()
            .add_console_picker(pick)
            .add_console_command(
                CommandSpec::new("level.move").help("Move the selected object of the level by so many metres (east, up, south)").param(number("x")).param(number("y")).param(number("z")),
                |mut inv| {
                    let by = Vec3::from_array(["x", "y", "z"].map(|n| arg(&inv, n)));
                    run(&mut inv, Change::Move(by))
                },
            )
            .add_console_command(CommandSpec::new("level.turn").help("Turn the selected object of the level by so many degrees").param(number("degrees")), |mut inv| {
                let by = arg(&inv, "degrees");
                run(&mut inv, Change::Turn(by))
            })
            .add_console_command(CommandSpec::new("level.scale").help("Make the selected object of the level so many times as large").param(number("times")), |mut inv| {
                let by = arg(&inv, "times");
                run(&mut inv, Change::Scale(by))
            })
            .add_console_command(CommandSpec::new("level.copy").help("Put a second one beside the selected object of the level, and select it"), |mut inv| run(&mut inv, Change::Copy))
            .add_console_command(CommandSpec::new("level.delete").help("Take the selected object out of the level"), |mut inv| run(&mut inv, Change::Delete))
            .add_console_command(CommandSpec::new("level.undo").help("Take the last change of the level back"), |mut inv| {
                let now = undo(inv.ctx)?;
                tell(&mut inv, now);
                Ok(())
            })
            .add_console_command(CommandSpec::new("level.save").help("Keep the level as it stands as a new level file").param(Param::rest("name")), |inv| {
                let path = save(inv.ctx, inv.args.str("name").unwrap_or_default().trim().trim_matches('"'))?;
                inv.log.info(&format!("saved {}", path.display()));
                Ok(())
            });
    }
}

#[allow(clippy::cast_possible_truncation)]
fn arg(inv: &Invocation<'_, World>, name: &str) -> f32 {
    inv.args.float(name).unwrap_or_default() as f32
}

fn run(inv: &mut Invocation<'_, World>, what: Change) -> Result<(), String> {
    let selected = inv.ctx.resource::<ConsoleSelection>().0.ok_or("nothing selected: click an object, or `prid <name>`")?;
    let now = change(inv.ctx, selected, what)?;
    tell(inv, now);
    Ok(())
}

/// Selects what the object is now, and says where it stands.
fn tell(inv: &mut Invocation<'_, World>, now: Option<Entity>) {
    inv.ctx.resource_mut::<ConsoleSelection>().0 = now;
    let object = now.and_then(|e| inv.ctx.resource::<LevelEdit>().standing(inv.ctx.get::<LevelPart>(e)?.index));
    let line = object.map_or_else(
        || "gone".to_owned(),
        |o| format!("{}: at {:.2} {:.2} {:.2}, turned {:.0}, {:?}", o.name.as_deref().unwrap_or("object"), o.at.x, o.at.y, o.at.z, o.yaw, o.shape),
    );
    inv.log.info(&line);
}

/// A click: the nearest object of the level along its ray.
fn pick(In(ray): In<Ray3d>, world: &mut World) -> Option<PickHit> {
    if !begin(world) {
        return None;
    }
    let look = |In(ray): In<Ray3d>, edit: Res<LevelEdit>, parts: Query<(Entity, &LevelPart, &GlobalTransform, Has<LevelProp>)>| met(ray, &edit, &parts);
    let (entity, distance) = world.run_system_cached_with(look, ray).ok()??;
    Some(PickHit { entity: Some(entity), distance, label: None })
}
