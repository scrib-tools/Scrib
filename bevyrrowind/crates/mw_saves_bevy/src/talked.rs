//! `mw/talked`: who has talked with the player before ([`Talked`]), left out while nobody has.

use bevy_ecs::prelude::*;
use mw_rpg_bevy::dialogue::{Rpg, Talked};
use sf_save_bevy::SaveSection;
use sf_save_bevy::sf_save::SectionKey;

const KEY: &str = "talked";
const VERSION: u32 = 1;

pub(crate) fn section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(crate::OWNER, KEY).expect("valid key"),
        VERSION,
        |w: &World| {
            let mut talked = w.get_resource::<Rpg>()?.state.talked.clone();
            talked.0.retain(|who| crate::stable(*who));
            Some(talked).filter(|t| !t.0.is_empty())
        },
        |w: &mut World, v: Talked| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.state.talked = v;
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use sf_records::RecordDb;
    use sf_rpg::ActorKey;
    use sf_save_bevy::{LoadDone, LoadRequest, SaveConfig, SaveDone, SaveRequest, SaveSession, SfSavePlugin};

    use super::*;

    const FERRYMAN: ActorKey = ActorKey(7 << 64);
    /// Spawned by hand: its key means nothing in another run.
    const PASSER_BY: ActorKey = ActorKey(9);

    fn game(root: &Path, met: &[ActorKey]) -> App {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..Default::default() } });
        crate::register(&mut app);
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        rpg.state.talked.0.extend(met);
        app.insert_resource(rpg).init_resource::<sf_world_bevy::WorldOverlay>().init_resource::<sf_sky_bevy::GameClock>();
        app
    }

    /// Whom the player has met after `saved` is loaded over `running`.
    fn loaded(mut saved: App, mut running: App) -> Vec<ActorKey> {
        saved.world_mut().write_message(SaveRequest::quick());
        saved.update();
        for done in saved.world_mut().resource_mut::<Messages<SaveDone>>().drain() {
            done.0.expect("saved");
        }
        let path = saved.world().resource::<SaveSession>().last_path.clone().unwrap();
        running.world_mut().write_message(LoadRequest::path(&path));
        running.update();
        for done in running.world_mut().resource_mut::<Messages<LoadDone>>().drain() {
            done.0.expect("loaded");
        }
        running.world().resource::<Rpg>().state.talked.0.iter().copied().collect()
    }

    #[test]
    fn whom_the_player_met_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(loaded(game(dir.path(), &[FERRYMAN, PASSER_BY]), game(dir.path(), &[])), [FERRYMAN]);
    }

    #[test]
    fn a_save_where_nobody_was_met_forgets_the_running_games() {
        let dir = tempfile::tempdir().unwrap();
        assert!(loaded(game(dir.path(), &[]), game(dir.path(), &[FERRYMAN])).is_empty());
    }
}
