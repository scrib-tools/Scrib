//! A script's message as the player reads it: names, the place, globals and keys, through a running script and the
//! screen's side. Made-up records.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_controls_bevy::Control;
use sf_records::RecordDb;
use sf_ui_bevy::{MessageBoxes, Toasts, UiKeymap};
use tes3::esp::{Class, GlobalValue, GlobalVariable, Race, Script, StartScript};

use super::{Rpg, global_scripts, id, show_events};
use crate::chargen::PlayerIdentity;

const TEXT: &str = "Begin zq_start
short done
if ( done == 0 )
\tset zq_owed to 3
\tMessageBox \"^PCName, ^Name of the ^Race (^Class) owes ^zq_owed in ^Cell. Rank: ^PCRank^Rank^Faction.\"
\tset zq_owed to 5
\tMessageBox \"Press ^ActionJump. %PCName\"
\tset done to 1
endif
End
";

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("zq_owed"), GlobalVariable { id: "zq_owed".into(), value: GlobalValue::Short(0), ..Default::default() }).unwrap();
    db.define(src, id("zq_start"), Script { id: "zq_start".into(), text: TEXT.into(), ..Default::default() }).unwrap();
    db.define(src, id("0"), StartScript { id: "0".into(), script: "zq_start".into(), ..Default::default() }).unwrap();
    db.define(src, id("zq_folk"), Race { id: "zq_folk".into(), name: "Marshfolk".into(), ..Default::default() }).unwrap();
    db.define(src, id("zq_trade"), Class { id: "zq_trade".into(), name: "Reedcutter".into(), ..Default::default() }).unwrap();
    db
}

#[test]
fn a_script_message_names_the_player_and_a_global() {
    let mut rpg = Rpg::new(Arc::new(records())).unwrap();
    rpg.set_player_identity(Some(&PlayerIdentity { name: "Ilbe".into(), race: id("zq_folk"), class: id("zq_trade"), ..Default::default() }));
    rpg.set_player_cell("Low Dock");
    let mut keymap = mw_controls_bevy::keymap();
    keymap.set(&Control::Jump.id(), sf_ui::Device::Kbm, &["key:KeyP"]).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    global_scripts::add(&mut app, &mut rpg);
    super::script_audio::add(&mut app);
    app.insert_resource(rpg)
        .insert_resource(UiKeymap(keymap))
        .init_resource::<Toasts>()
        .init_resource::<MessageBoxes>()
        .add_systems(Update, show_events);
    (0..4).for_each(|_| app.update());
    let shown: Vec<&str> = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.as_str()).collect();
    assert_eq!(
        shown,
        [
            "Ilbe, Ilbe of the Marshfolk (Reedcutter) owes 3 in Low Dock. Rank: .",
            // The formatter eats a `%P`, as in the original.
            "Press P. PCName",
        ]
    );
}
