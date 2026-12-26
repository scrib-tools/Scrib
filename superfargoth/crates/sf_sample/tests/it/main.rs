//! The sample without a window: the real files, real key presses, fixed time steps.

use std::time::Duration;

mod attack;
mod bench;
mod bodies;
mod callouts;
mod changes;
mod controls;
mod death;
mod dev;
mod door;
mod fight;
mod flames;
mod foreign;
mod gossip;
mod guide;
mod host;
mod items;
mod job;
mod loading;
mod making;
mod menu;
mod meters;
#[cfg(feature = "net")]
mod net;
mod options;
mod pause;
mod playtest;
mod pool;
mod save;
mod search;
mod ship;
mod shots;
mod start;
mod talk;
mod use_objects;
mod world;
mod yard;

use bevy::MinimalPlugins;
use bevy::image::TextureAtlasPlugin;
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use sf_action_bevy::{ActionBody, TICK_HZ};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_sample::{BASE, Content, HudPlugin, Player, SamplePlugin};
use sf_ui_screens::hud::HudParts;

struct Run {
    app: App,
    player: Entity,
    hud: Option<Entity>,
}

impl Run {
    fn new(content: Content) -> Self {
        Self::saving(content, None)
    }

    /// With its saves below `folder`.
    fn saving(content: Content, folder: Option<&std::path::Path>) -> Self {
        Self::opened(content, folder, false)
    }

    /// On the main menu, or in the level.
    fn opened(content: Content, folder: Option<&std::path::Path>, menu: bool) -> Self {
        Self::built(content, folder, menu, |_| {})
    }

    /// `more` adds to the app before its first frame.
    fn built(content: Content, folder: Option<&std::path::Path>, menu: bool, more: impl FnOnce(&mut App)) -> Self {
        Self::numbered(content, folder, menu, more, 0)
    }

    /// As [`Self::built`], with the number the program starts with.
    fn numbered(content: Content, folder: Option<&std::path::Path>, menu: bool, more: impl FnOnce(&mut App), seed: u64) -> Self {
        Self::made(content, folder, menu, more, |game| game.seeded(seed))
    }

    /// As [`Self::built`], with what the program asks of the game before that.
    fn made(content: Content, folder: Option<&std::path::Path>, menu: bool, more: impl FnOnce(&mut App), asks: impl FnOnce(SamplePlugin) -> SamplePlugin) -> Self {
        let mut app = App::new();
        let (styles, window) = (content.styles(), content.window());
        let mut game = asks(SamplePlugin::new(content).expect("the files are sound"));
        if let Some(folder) = folder {
            game = game.saving_in(folder);
        }
        if menu {
            game = game.with_menu();
        }
        app.add_plugins((styles, MinimalPlugins, InputPlugin))
            .add_plugins((AssetPlugin::default(), window, ImagePlugin::default(), TextureAtlasPlugin, TextPlugin, PickingPlugin, InteractionPlugin, UiPlugin))
            .add_plugins((game, HudPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(TICK_HZ))));
        more(&mut app);
        app.finish();
        app.cleanup();
        app.update();
        let (player, hud) = (Self::find_player(&mut app), Self::find_hud(&mut app));
        Self { app, player, hud }
    }

    fn find_player(app: &mut App) -> Entity {
        app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).expect("one player")
    }

    fn find_hud(app: &mut App) -> Option<Entity> {
        app.world_mut().query_filtered::<Entity, With<HudParts>>().single(app.world()).ok()
    }

    fn start() -> Self {
        let mut run = Self::new(Content::load("start").expect("the sample's files load"));
        run.frames(120);
        run
    }

    fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.app.update();
            // Back from the dead they have another body.
            if self.app.world().get::<Player>(self.player).is_none() {
                self.player = Self::find_player(&mut self.app);
            }
            // The main menu has none.
            if self.hud.is_none_or(|hud| self.app.world().get::<HudParts>(hud).is_none()) {
                self.hud = Self::find_hud(&mut self.app);
            }
            assert!(self.feet().is_finite(), "the character's position is not a number");
        }
    }

    fn body(&self) -> &ActionBody {
        self.app.world().get::<ActionBody>(self.player).expect("the player has a body")
    }

    fn feet(&self) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.body().loco.position)
    }

    fn grounded(&self) -> bool {
        self.body().loco.grounded.is_some()
    }

    fn key(&mut self, key: KeyCode, down: bool) {
        let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down { keys.press(key) } else { keys.release(key) }
    }

    /// Runs with `keys` down until `done`, at most `most` frames; whether it got there.
    fn until(&mut self, keys: &[KeyCode], most: u32, done: impl Fn(&Self) -> bool) -> bool {
        for k in keys { self.key(*k, true); }
        let there = (0..most).any(|_| {
            self.frames(1);
            done(self)
        });
        for k in keys { self.key(*k, false); }
        self.frames(30);
        there
    }

    fn tap(&mut self, key: KeyCode) {
        self.key(key, true);
        self.frames(3);
        self.key(key, false);
        self.frames(5);
    }

    /// The key and the verb the HUD shows, `None` while it shows no prompt.
    fn prompt(&self) -> Option<(&str, &str)> {
        let world = self.app.world();
        let hud = self.hud.and_then(|root| world.get::<HudParts>(root)).expect("the HUD is open");
        let text = |part: Entity| world.get::<Text>(part).map_or("", |t| t.0.as_str());
        let shown = world.get::<Node>(hud.prompt()).is_some_and(|n| n.display != Display::None);
        shown.then(|| (text(hud.prompt_glyph()), text(hud.prompt_text())))
    }
}

/// The sample's files with `line` added to the level's objects.
fn with_line(line: &str) -> Content {
    let text = BASE.text("assets/levels/start.ron");
    let more = text.replacen("objects: [", &format!("objects: [\n{line}"), 1);
    assert_ne!(text, more);
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&more).expect("the level parses");
    content
}
