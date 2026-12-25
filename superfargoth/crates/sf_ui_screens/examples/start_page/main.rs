//! The start page over a made-up game: `cargo run -p sf_ui_screens --example start_page`.
//!
//! Insert opens the panel with the page's states. The buttons do what they would in a game (`harbour.rs`); what has no
//! place here (Play, the mods folder) says so on one line, and Quit ends the example. The parts, the mods and the states are in `harbour.ron`,
//! the panel in `kit.ron`.

mod harbour;

use bevy::input_focus::InputFocusVisible;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, OPEN_KEY};
use sf_scenekit_bevy::{ActiveKit, KitAppExt, KitToast, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiTextPlugin};
use sf_ui_screens::{LegendShown, ScreenSystems, SfScreensPlugin, StartAct, StartPage, StartPageEvent, demo};

use harbour::{Harbour, Reply, Scene};

/// The state shown, by its place in the file, and the made-up host in it.
#[derive(Resource)]
struct Shown {
    n: usize,
    names: Vec<String>,
    harbour: Harbour,
}

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(Window { title: "sf_ui_screens: start page".into(), ..default() }), ..default() }));
    if let Err(error) = scene(&mut app) {
        error!("{error}");
        return AppExit::error();
    }
    app.run()
}

/// The whole scene but the window and Bevy's own plugins.
fn scene(app: &mut App) -> Result<(), String> {
    let scene = Scene::read()?;
    let path = harbour::files().join("kit.ron");
    let kit = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| Kit::parse(&text).map_err(|e| e.to_string()));
    let kit = kit.map_err(|e| format!("{}: {e}", path.display()))?;
    let registry = demo::sizes::registry();
    let mut stack = ScreenStackRes::default();
    stack.0.push(&registry, "start").map_err(|e| format!("the screen: {e:?}"))?;
    let names = scene.states.iter().map(|s| s.name.clone()).collect();
    app.add_plugins((TunablesPlugin, EnhancedInputPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin, ScenekitPlugin))
        .insert_resource(UiRegistryRes(registry))
        .insert_resource(stack)
        .insert_resource(InputFocusVisible(true))
        .insert_resource(LegendShown(true))
        .insert_resource(ActiveKit { scene: "start_page".into(), kit })
        .insert_resource(Shown { n: 0, names, harbour: Harbour::new(scene, 0) })
        .kit_options("start_page.states", |world| world.resource::<Shown>().names.clone())
        .kit_value("start_page.state", |world| Some(KitValue::Index(world.resource::<Shown>().n)))
        .kit_action("start_page.state", |world, value| match value {
            Some(KitValue::Index(n)) => show(world, n).unwrap_or_else(|error| error),
            other => format!("not a state: {other:?}"),
        })
        .add_systems(Startup, |world: &mut World| {
            world.spawn(Camera2d);
            open(world);
        })
        .add_systems(Update, (answer, work).chain().after(ScreenSystems::Input));
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let key = tunables.id_of(&OPEN_KEY).map_err(|e| e.to_string())?;
    tunables.set_text_by(key.into(), "insert", SetBy::Code).map(drop)
}

/// Goes to state `n` of the file as it is now.
fn show(world: &mut World, n: usize) -> Result<String, String> {
    let scene = Scene::read()?;
    let name = scene.states.get(n).ok_or("The file has no such state any more.")?.name.clone();
    let names = scene.states.iter().map(|s| s.name.clone()).collect();
    world.insert_resource(Shown { n, names, harbour: Harbour::new(scene, n) });
    open(world);
    Ok(name)
}

/// The page as it opens in the state shown.
fn open(world: &mut World) {
    let shown = world.resource::<Shown>();
    let mut page = StartPage::new(shown.harbour.model());
    if shown.harbour.on_mods_page() {
        page.activate(&StartAct::Mods);
    }
    let old: Vec<Entity> = world.query_filtered::<Entity, With<StartPage>>().iter(world).collect();
    for root in old {
        world.despawn(root);
    }
    world.spawn((UiScreenRoot("start".into()), page));
}

fn answer(mut events: MessageReader<StartPageEvent>, mut shown: ResMut<Shown>, mut toast: ResMut<KitToast>, time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    for event in events.read() {
        match shown.harbour.answer(event.intent.clone()) {
            Reply::Seen => {}
            Reply::Say(line) => toast.show(line, time.elapsed_secs()),
            Reply::Quit => _ = exit.write(AppExit::Success),
        }
    }
}

/// Time for the run under way, and the page as the host has it now.
fn work(mut shown: ResMut<Shown>, mut toast: ResMut<KitToast>, time: Res<Time>, real: Res<Time<Real>>, mut pages: Query<&mut StartPage>) {
    if let Some(line) = shown.harbour.tick(time.delta_secs_f64()) {
        toast.show(line, real.elapsed_secs());
    }
    let model = shown.harbour.model();
    for mut page in &mut pages {
        if page.model != model {
            page.model = model.clone();
        }
    }
}

#[cfg(test)]
mod tests;
