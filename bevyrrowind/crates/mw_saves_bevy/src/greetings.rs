//! `mw/greetings`: whom scripts sent to talk to the player (`ForceGreeting`) and who has not been heard to the end. The
//! script that sent them says it once and its locals are saved, so without this a load would lose the talk for good.
//! They greet anew after the load, by what the world says then. Left out while there is nobody; an older save has none.

use bevy_ecs::prelude::*;
use mw_rpg_bevy::dialogue::{restore_greetings, unheard_greetings};
use serde::{Deserialize, Serialize};
use sf_rpg::ActorKey;
use sf_save_bevy::SaveSection;
use sf_save_bevy::sf_save::SectionKey;

pub const GREETINGS: &str = "greetings";
pub const GREETINGS_VERSION: u32 = 1;

/// The section's value, in the order they talk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GreetingsSave {
    pub unheard: Vec<ActorKey>,
}

pub(crate) fn section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(crate::OWNER, GREETINGS).expect("valid key"),
        GREETINGS_VERSION,
        |w: &World| {
            // Only keys a load finds again.
            let unheard: Vec<_> = unheard_greetings(w).into_iter().filter(|who| crate::stable(*who)).collect();
            (!unheard.is_empty()).then_some(GreetingsSave { unheard })
        },
        |w: &mut World, v: GreetingsSave| restore_greetings(w, v.unheard),
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use mw_rpg::NoSheets;
    use mw_rpg_bevy::dialogue::{GlobalScripts, Rpg};
    use sf_records::{RecordDb, RecordId};
    use sf_save_bevy::{LoadDone, LoadRequest, SaveConfig, SaveDone, SaveRequest, SfSavePlugin};
    use tes3::esp::{Npc, Script, StartScript};

    use super::*;

    const MILLER: ActorKey = ActorKey(0xF00 << 64 | 1);

    /// A start script sends the miller to the player, a single time.
    fn game(root: &Path) -> App {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = "Begin tst_send\nshort doOnce\nif ( doOnce == 0 )\n\"tst_miller\"->ForceGreeting\nset doOnce to 1\nendif\nEnd\n";
        db.define(src, RecordId::new("tst_send"), Script { id: "tst_send".into(), text: text.into(), ..Default::default() }).unwrap();
        db.define(src, RecordId::new("0"), StartScript { id: "0".into(), script: "tst_send".into(), ..Default::default() }).unwrap();
        db.define(src, RecordId::new("tst_miller"), Npc { id: "tst_miller".into(), ..Default::default() }).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(MILLER, &RecordId::new("tst_miller"), "Mill Valley"));
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..Default::default() } });
        crate::register(&mut app);
        app.insert_resource(GlobalScripts::new_game(&mut rpg)).insert_resource(rpg);
        app.init_resource::<sf_world_bevy::WorldOverlay>().init_resource::<sf_sky_bevy::GameClock>();
        app
    }

    fn tick(app: &mut App) {
        app.world_mut().resource_scope(|w, mut scripts: Mut<GlobalScripts>| scripts.tick(&mut w.resource_mut::<Rpg>(), &NoSheets));
    }

    fn save(app: &mut App) {
        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        app.world_mut().resource_mut::<Messages<SaveDone>>().drain().next().expect("answered").0.expect("saved");
    }

    fn load(app: &mut App) {
        app.world_mut().write_message(LoadRequest::latest(None));
        app.update();
        app.world_mut().resource_mut::<Messages<LoadDone>>().drain().next().expect("answered").0.expect("loaded");
    }

    /// Saved with the script's `doOnce`, the one it sent still comes after the load, though the script never asks again. A
    /// save with nobody waiting has no section (as an older save), and its load forgets who waits now.
    #[test]
    fn who_waits_to_talk_comes_back_with_the_scripts_do_once() {
        let root = tempfile::tempdir().unwrap();
        let mut app = game(root.path());
        save(&mut app);
        tick(&mut app);
        assert_eq!(unheard_greetings(app.world()), [MILLER]);
        load(&mut app);
        assert_eq!(unheard_greetings(app.world()), []);

        tick(&mut app);
        save(&mut app);
        restore_greetings(app.world_mut(), Vec::new());
        load(&mut app);
        assert_eq!(unheard_greetings(app.world()), [MILLER]);
        restore_greetings(app.world_mut(), Vec::new());
        tick(&mut app);
        assert_eq!(unheard_greetings(app.world()), [], "the script asked once");
    }

    /// The bytes of a v1 section: what saves on disk hold. Another shape needs a new version and a migration.
    #[test]
    fn the_first_version_still_reads() {
        let save = GreetingsSave { unheard: vec![ActorKey(5), ActorKey(3)] };
        assert_eq!(sf_save_bevy::sf_save::encode(&save), [2, 5, 3]);
        assert_eq!(sf_save_bevy::sf_save::decode::<GreetingsSave>(&[2, 5, 3]).expect("v1 reads"), save);
    }
}
