//! `sf/quests`: the quest each player follows. The host's is [`Rpg::quests`]; no other player has one yet.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use mw_game_core::player::HOST_KEY;
use mw_rpg_bevy::dialogue::Rpg;
use sf_save_bevy::{SaveSection, sections};

pub(crate) fn section() -> SaveSection {
    sections::quests(
        |w: &World| {
            let own = &w.get_resource::<Rpg>()?.quests;
            (!own.is_default()).then(|| BTreeMap::from([(HOST_KEY, own.clone())]))
        },
        |w, mut v| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.quests = v.remove(&HOST_KEY).unwrap_or_default();
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use bevy_app::App;
    use bevy_ecs::message::Messages;
    use sf_records::{RecordDb, RecordId};
    use sf_rpg::tracked::{PlayerQuests, TrackCommand};
    use sf_rpg::{EntryDraft, GameTime, RpgCommand, StageFlags};
    use sf_save_bevy::sf_save::SaveFile;
    use sf_save_bevy::{LoadDone, LoadRequest, SaveConfig, SaveDone, SaveRequest, SaveSession, SfSavePlugin};
    use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, QuestState};

    use super::*;

    const KETTLE: &str = "tst_kettle";

    fn game(root: &Path) -> App {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let dial = Dialogue { id: KETTLE.into(), dialogue_type: DialogueType2::Journal, ..Dialogue::default() };
        let name = DialogueInfo { id: "name".into(), text: "The Lost Kettle".into(), quest_state: Some(QuestState::Name), ..DialogueInfo::default() };
        db.define(src, mw_records::keys::info(&dial, &name), name).unwrap();
        db.define(src, RecordId::new(KETTLE), dial).unwrap();
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..Default::default() } });
        crate::register(&mut app);
        app.insert_resource(Rpg::new(Arc::new(db)).unwrap()).init_resource::<sf_world_bevy::WorldOverlay>().init_resource::<sf_sky_bevy::GameClock>();
        app
    }

    fn follow_the_kettle(app: &mut App) {
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        let entry = Some(EntryDraft { source: None, text: "It is gone.".into(), time: GameTime::default() });
        rpg.state.world.apply(RpgCommand::SetStage { quest: RecordId::new(KETTLE), stage: 10, flags: StageFlags::default(), entry }).unwrap();
        assert!(rpg.track(TrackCommand::Track(RecordId::new(KETTLE))));
    }

    /// The save, and whether it has the section.
    fn save(app: &mut App) -> (PathBuf, bool) {
        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        for done in app.world_mut().resource_mut::<Messages<SaveDone>>().drain() {
            done.0.expect("saved");
        }
        let path = app.world().resource::<SaveSession>().last_path.clone().unwrap();
        let has = SaveFile::open(std::fs::read(&path).unwrap()).unwrap().entry(&sections::key(sections::QUESTS)).is_some();
        (path, has)
    }

    fn load(app: &mut App, save: &Path) -> PlayerQuests {
        app.world_mut().write_message(LoadRequest::path(save));
        app.update();
        for done in app.world_mut().resource_mut::<Messages<LoadDone>>().drain() {
            done.0.expect("loaded");
        }
        app.world().resource::<Rpg>().quests.clone()
    }

    #[test]
    fn the_followed_quest_and_an_untrack_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = game(dir.path());
        follow_the_kettle(&mut app);
        let (path, has) = save(&mut app);
        assert!(has);
        assert_eq!(load(&mut game(dir.path()), &path).tracked(), Some(&RecordId::new(KETTLE)));

        assert!(app.world_mut().resource_mut::<Rpg>().track(TrackCommand::Untrack));
        let (path, has) = save(&mut app);
        assert!(has);
        let back = load(&mut game(dir.path()), &path);
        assert!(back.tracked().is_none() && !back.is_default(), "still off");
    }

    #[test]
    fn a_save_without_a_followed_quest_drops_the_last_worlds() {
        let dir = tempfile::tempdir().unwrap();
        let (path, has) = save(&mut game(dir.path()));
        assert!(!has, "nothing to save");
        let mut other = game(dir.path());
        follow_the_kettle(&mut other);
        assert!(load(&mut other, &path).is_default());
    }
}
