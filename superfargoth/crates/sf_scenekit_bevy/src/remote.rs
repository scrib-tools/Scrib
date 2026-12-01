//! BRP: `sf.scenekit/press` `{ "row": "<id>", "value": <bool | number | text | null> }` changes a
//! row as a panel click does ([`crate::press`]) and answers its confirmation;
//! `sf.scenekit/open` `{ "open": bool }` opens or closes the panel. Agents drive and verify a scene
//! this way without the owner's window.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_remote::{BrpError, BrpResult, RemoteMethodSystemId, RemoteMethods};
use serde_json::Value;

/// The press method's name.
pub const PRESS: &str = "sf.scenekit/press";
/// The open method's name.
pub const OPEN: &str = "sf.scenekit/open";

fn invalid(message: impl Into<String>) -> BrpError {
    BrpError { code: bevy_remote::error_codes::INVALID_PARAMS, message: message.into(), data: None }
}

fn press_system(In(params): In<Option<Value>>, world: &mut World) -> BrpResult {
    let p = params.ok_or_else(|| invalid("params { row, value? } expected"))?;
    let row = p.get("row").and_then(Value::as_str).ok_or_else(|| invalid("\"row\" must be a row id"))?.to_owned();
    let value = crate::value_from_json(world, &row, p.get("value")).map_err(invalid)?;
    crate::press(world, &row, value).map(|m| serde_json::json!({ "message": m })).map_err(invalid)
}

fn open_system(In(params): In<Option<Value>>, world: &mut World) -> BrpResult {
    let open = params.as_ref().and_then(|p| p.get("open")).and_then(Value::as_bool).ok_or_else(|| invalid("\"open\" must be a bool"))?;
    crate::set_open(world, open);
    Ok(serde_json::json!({ "open": open }))
}

pub(crate) fn register(app: &mut App) {
    let world = app.world_mut();
    if !world.contains_resource::<RemoteMethods>() {
        return;
    }
    let ids = [(PRESS, world.register_system(press_system)), (OPEN, world.register_system(open_system))];
    let mut methods = world.resource_mut::<RemoteMethods>();
    for (name, id) in ids {
        methods.insert(name, RemoteMethodSystemId::Instant(id));
    }
}
