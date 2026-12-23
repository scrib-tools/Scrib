//! Who speaks a script's line now, for `SayDone` (`OpenMW` `apps/openmw/mwscript/soundextensions.cpp` `OpSayDone`,
//! `apps/openmw/mwsound/soundmanagerimp.cpp` `sayDone` at 4e718b50, which counts a line only once it plays):
//!
//! - **Coming**: a `Say` puts its speaker into the copy the scripts read ([`Rpg::line_comes`]), and [`sync`] keeps them
//!   there until [`super::show_events`] has sent the line to audio.
//! - **Audible**: audio reads the lines after [`ScriptSaysSent`] in the same frame and writes [`ScriptLines`]: who it
//!   started, for as long as the voice is there (out of earshot too, silent). A line that never starts (no file, the speaker gone, the switch off) is
//!   in neither, so no script waits for it.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use mw_rpg::{ResultEffect, Target};
use sf_rpg::ActorKey;

use super::{Rpg, id};

/// The speakers whose script line is audible (`None`: the player). Without the set nobody plays script lines, and
/// `SayDone` is always 1.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptLines(pub Option<BTreeSet<Option<ActorKey>>>);

impl ScriptLines {
    /// Whether nothing `speaker` says is coming or audible.
    pub(super) fn done(&self, speaker: Option<ActorKey>) -> bool {
        self.0.as_ref().is_none_or(|s| !s.contains(&speaker))
    }

    fn add(&mut self, line: &ResultEffect) {
        if let (Some(speakers), ResultEffect::Say { target, .. }) = (&mut self.0, line) {
            speakers.insert(if let Target::Ref(key) = target { Some(ActorKey(*key)) } else { None });
        }
    }
}

/// The system that sends a frame's [`super::ScriptSay`]s.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScriptSaysSent;

impl Rpg {
    /// `line`, its speaker resolved, waits to be sent.
    pub(super) fn line_comes(&mut self, line: &ResultEffect) {
        self.content.script_lines.add(line);
    }
}

/// The scripts' copy of [`ScriptLines`], with the lines that wait to be sent (where and why as [`super::sync_ai_runs`]).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn sync(audible: Res<ScriptLines>, mut rpg: ResMut<Rpg>) {
    let mut lines = audible.clone();
    for event in &rpg.events {
        lines.add(event);
    }
    if rpg.content.script_lines != lines {
        rpg.content.script_lines = lines;
    }
}

/// The running global script `text` (named `name`), the short `global` and the NPC `npc`, with what the script plays and no
/// screens or player: for tests of who plays it.
#[doc(hidden)]
pub fn add_script_alone(app: &mut bevy_app::App, (name, text): (&str, &str), global: &str, (key, npc): (ActorKey, &str)) {
    use tes3::esp::{GlobalValue, GlobalVariable, Npc, Script, StartScript};
    let mut db = sf_records::RecordDb::new();
    mw_records::register_kinds(&mut db).expect("the kinds");
    let src = db.add_source("test", &[]);
    let value = GlobalVariable { id: global.into(), value: GlobalValue::Short(0), ..Default::default() };
    db.define(src, id(global), value).expect("a global");
    db.define(src, id(npc), Npc { id: npc.into(), name: npc.into(), ..Default::default() }).expect("an NPC");
    db.define(src, id(name), Script { id: name.into(), text: text.into(), ..Default::default() }).expect("a script");
    let start = StartScript { id: "0".into(), script: name.into(), ..Default::default() };
    db.define(src, id("0"), start).expect("its start");
    let mut rpg = Rpg::new(std::sync::Arc::new(db)).expect("the records make dialogue");
    assert!(rpg.add_actor(key, &id(npc), ""));
    super::global_scripts::add(app, &mut rpg);
    super::script_audio::add(app);
    app.init_resource::<sf_ui_bevy::Toasts>()
        .init_resource::<sf_ui_bevy::MessageBoxes>()
        .insert_resource(rpg)
        .add_systems(bevy_app::Update, super::show_events.in_set(ScriptSaysSent));
}
