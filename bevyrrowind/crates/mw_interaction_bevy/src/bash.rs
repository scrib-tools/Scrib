//! The `bash` verb on doors and containers (`interaction-adapter.md` "Bashing (`IN37c`)", row `IN37c2`).
//!
//! With `mw.rules.interaction.bash` on (read when a placement is indexed: `Lifetime::Respawn`), every
//! non-organic `DOOR` and `CONT` in R0 offers `bash` (only while `locked`, last on the hold list):
//! - the swing door's `door_def` (`door.rs`), a census container's furniture def and a breakable
//!   container's def (`index.rs`) get [`mw_interaction::with_bash`] in their code default, before the
//!   data layers, so a mod can still remove it;
//! - a travel door (`door.rs`, the hook's non-swing branch) and a container with neither a census
//!   nor a breakable def (`index.rs`) get the slotless [`mw_interaction::bash_def`] (class verb + `bash`).
//!
//! Organic containers (plants, ore: `ContainerFlags::ORGANIC`) never do: [`OrganicContainers`] is
//! filled from the host's record db with the breakables table (`breakable::insert_records`).
//!
//! Log: `interact: bash: N doors, M containers` per frame that indexed bashable placements.

use std::collections::HashSet;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_interaction::RecordClass;
use sf_interaction::InteractableDef;
use sf_records::RecordId;
use sf_tunables_bevy::{Id, Tunables};
use sf_world::Placement;

/// `mw.rules.interaction.bash` (`mw_interaction::tunables::BASH`), read when a placement is indexed.
#[derive(Resource, Clone, Copy, Debug)]
pub struct BashSwitch(pub Id<bool>);

/// The organic `CONT` records (plants, ore veins): never bashed.
#[derive(Resource, Clone, Debug, Default)]
pub struct OrganicContainers(pub Arc<HashSet<RecordId>>);

/// Bashable placements indexed this frame (doors, containers), for the log line.
#[derive(Resource, Default)]
pub(crate) struct BashLog {
    doors: u32,
    containers: u32,
}

/// Whether the bash switch is on (its default without the tunables).
pub(crate) fn bash_on(world: &World) -> bool {
    let read = world.get_resource::<BashSwitch>().zip(world.get_resource::<Tunables>()).map(|(s, t)| t.read(s.0));
    read.unwrap_or(mw_interaction::tunables::BASH.default_value())
}

/// `p`'s bash class when it can be bashed now: a `DOOR`, or a non-organic `CONT`, with the switch on.
pub(crate) fn bashable(world: &World, p: &Placement) -> Option<RecordClass> {
    let class = if p.class == mw_world::source::CONTAINER {
        let organic = world.get_resource::<OrganicContainers>().is_some_and(|o| o.0.contains(&p.base.id));
        (!organic).then_some(RecordClass::Container)?
    } else if p.class == sf_world::PlacementClass::Door {
        RecordClass::Door
    } else {
        return None;
    };
    bash_on(world).then_some(class)
}

/// `code` with `bash` when `p` is bashable; a bashable placement with no code def gets
/// [`mw_interaction::bash_def`].
pub(crate) fn code_default(world: &World, p: &Placement, code: Option<Arc<InteractableDef>>) -> Option<Arc<InteractableDef>> {
    let Some(class) = bashable(world, p) else { return code };
    Some(Arc::new(match code {
        Some(def) => mw_interaction::with_bash(InteractableDef::clone(&def)),
        None => mw_interaction::bash_def(&p.base.id, class),
    }))
}

/// Counts an indexed def of `p` for the log line when it offers `bash`.
pub(crate) fn count(world: &mut World, p: &Placement, def: &InteractableDef) {
    if !def.verbs.iter().any(|v| v.verb == mw_interaction::bash_verb().verb) {
        return;
    }
    let mut log = world.get_resource_or_init::<BashLog>();
    if p.class == sf_world::PlacementClass::Door {
        log.doors += 1;
    } else {
        log.containers += 1;
    }
}

/// `def` without its furniture, for while sitting is off: a bashable placement's (`class`) keeps
/// its class verb and `bash` ([`mw_interaction::bash_def`]); any other is
/// [`crate::breakable::bare_of`]. Material and destructible are `def`'s.
pub(crate) fn bare_of(class: Option<RecordClass>, def: &InteractableDef) -> InteractableDef {
    let Some(class) = class else { return crate::breakable::bare_of(def) };
    let mut bare = mw_interaction::bash_def(&def.id, class);
    bare.material = def.material.or(bare.material);
    bare.destructible.clone_from(&def.destructible);
    bare
}

/// One line per frame that indexed bashable placements.
pub(crate) fn log_indexed(log: Option<ResMut<BashLog>>) {
    let Some(mut log) = log else { return };
    if log.doors + log.containers == 0 {
        return;
    }
    info!("interact: bash: {} doors, {} containers", log.doors, log.containers);
    *log = BashLog::default();
}
