//! A mod's `tunables/*.toml` on disk, edited while an app runs, reaches the bound resource. The steps
//! between are the ones a host's watcher runs on a changed file: rescan, route, record step, reload.

use std::path::Path;
use std::sync::Arc;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_mods::{ContentAdapter, LoadedProfile, ModId, ModRepository, NativeRecords, Profile, load_profile};
use sf_records::RecordDb;
use sf_tunables::{Def, Lifetime, Value, def};

use crate::presets::{mod_values, register_kinds, reload_mod_values};
use crate::{SetBy, Tunables, TunablesAppExt, TunablesPlugin};

const PULL: Def<f32> = def!(float "kite.pull_n" = 3.0).range(0.0, 50.0);
const TAIL: Def<bool> = def!(bool "kite.tail" = true).lifetime(Lifetime::Restart);
const TURNS: Def<u32> = def!(count "spool.turns" = 12).range(0, 100);

#[derive(Resource, Default)]
struct Kite {
    pull: f32,
    turns: u32,
}

struct Kinds;

impl ContentAdapter for Kinds {
    fn name(&self) -> &'static str {
        "kinds"
    }
    fn register_kinds(&self, db: &mut RecordDb) {
        register_kinds(db).unwrap();
    }
}

const ADAPTERS: [&dyn ContentAdapter; 2] = [&Kinds, &NativeRecords];

fn write_mod(mods: &Path, id: &str, file: &str, text: &str) {
    let path = mods.join(id).join("assets").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    let manifest = format!(
        "id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n"
    );
    std::fs::write(mods.join(id).join("mod.toml"), manifest).unwrap();
}

/// What a dev host does with a changed file; `Tunables` follow, then a frame runs.
fn saved(app: &mut App, loaded: &mut LoadedProfile, broken: &[&str]) {
    let (next, changes) = loaded.vfs.rebuild(&|_| true).unwrap();
    assert_eq!(loaded.route(&changes).records.len(), 1, "{changes:?}");
    loaded.reload_records(Arc::new(next), &ADAPTERS);
    reload_mod_values(&mut app.world_mut().resource_mut::<Tunables>(), &loaded.records, broken);
    app.update();
}

#[test]
#[allow(clippy::float_cmp)] // exact: values set by hand
fn an_edited_file_reaches_the_bound_resource() {
    let tmp = tempfile::tempdir().unwrap();
    let mods = tmp.path().join("mods");
    write_mod(&mods, "base", "records/tunables.ron", r#"[define(kind: "sf.tunable", id: "kite.pull_n", value: (value: 4.0))]"#);
    write_mod(&mods, "mine", "tunables/kite.toml", "kite.pull_n = 6.5 # stronger\n");
    let repo = ModRepository::scan(std::slice::from_ref(&mods), &ADAPTERS);
    let profile = Profile::new("p", ["base", "mine"].map(|m| ModId::new(m).unwrap()));
    let mut loaded = load_profile(&repo, &profile, &ADAPTERS, &semver::Version::new(0, 1, 0));

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).init_resource::<Kite>();
    let _pull = app.add_tunable(&PULL).bind_resource(|k: &mut Kite, v| k.pull = v);
    let _turns = app.add_tunable(&TURNS).bind_resource(|k: &mut Kite, v| k.turns = v);
    let _tail = app.add_tunable(&TAIL);
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let values = mod_values(&loaded.records);
        let refused = sf_tunables::presets::apply_mod_values(&mut t, values.iter().map(|(n, r, m)| (n.as_str(), r, m.as_str())));
        assert_eq!(refused, Vec::<String>::new());
        // Another system's value on the same layer.
        let turns = t.id("spool.turns").unwrap();
        t.set_by(turns, Value::Int(40), SetBy::Mod).unwrap();
    }
    app.update();
    let kite = |app: &App| (app.world().resource::<Kite>().pull, app.world().resource::<Kite>().turns);
    assert_eq!(kite(&app), (6.5, 40), "the later mod's file at the start");

    let mine = mods.join("mine/assets/tunables/kite.toml");
    std::fs::write(&mine, "kite.pull_n = 9.25 # stronger still\nkite.oops\n").unwrap();
    saved(&mut app, &mut loaded, &[]);
    assert_eq!(kite(&app), (9.25, 40), "saved, live, beside a bad line");

    // Out of range: the last good value stays.
    std::fs::write(&mine, "kite.pull_n = 900\n").unwrap();
    saved(&mut app, &mut loaded, &[]);
    assert_eq!(kite(&app), (9.25, 40));

    std::fs::write(&mine, "# nothing\n").unwrap();
    saved(&mut app, &mut loaded, &[]);
    assert_eq!(kite(&app), (4.0, 40), "the line removed: the earlier mod's value; the other system's stays");

    // The record file of the earlier mod reloads the same way; while it can't be read its values stay.
    let base = mods.join("base/assets/records/tunables.ron");
    std::fs::write(&base, r#"[define(kind: "sf.tunable", id: "kite.pull_n", value: (value: 5.125))]"#).unwrap();
    saved(&mut app, &mut loaded, &[]);
    assert_eq!(kite(&app), (5.125, 40));
    std::fs::write(&base, "[define(").unwrap();
    saved(&mut app, &mut loaded, &["base"]);
    assert_eq!(kite(&app), (5.125, 40));
    std::fs::write(&base, "[]").unwrap();
    saved(&mut app, &mut loaded, &[]);
    assert_eq!(kite(&app), (3.0, 40), "no record left: the default");
}
