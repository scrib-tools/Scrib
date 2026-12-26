//! The engine's plain starter sample (spec: `superfargoth/docs/specs/sample.md`).
//!
//! [`SamplePlugin`] is the whole game without a window: the level, one character on the engine's
//! chooser and mover, and the engine's third-person camera. [`ViewPlugin`] draws it, with the engine's HUD ([`HudPlugin`]). The level, the speeds and
//! the keys are text files under `base/` ([`Content`]).

mod bench;
mod bodies;
mod chat;
mod content;
mod controls;
mod death;
mod dev;
mod doors;
mod fight;
mod flames;
mod foes;
mod foreign;
mod hud;
mod items;
mod jobs;
mod lamps;
mod list;
mod making;
mod menu;
#[cfg(feature = "net")]
pub mod net;
mod options;
mod pause;
mod people;
mod pot;
mod player;
mod meters;
mod pool;
mod save;
mod search;
mod ships;
mod shots;
mod shouts;
mod talk;
mod tunables;
mod usable;
mod view;
mod word;
mod world;

use std::path::PathBuf;
use std::sync::Mutex;

use bevy::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_app_bevy::{AppPhase, AppPhasePlugin};
use sf_ai_bevy::callouts::AiCallouts;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionInputPlugin, ActionSystems, SfActionPlugin};
use sf_camera_bevy::{CameraSystems, PlayerCamera, SfCameraPlugin};
use sf_combat::HurtShape;
use sf_combat_bevy::Combatant;
use sf_level::{Level, Shape};
use sf_level_bevy::place::{self, LevelHost, PlacedAs};
use sf_menu_bevy::loading::LoadingScreenPlugin;
use sf_physics_bevy::{Physics, PhysicsPlugin, PhysicsSystems};
use sf_records::RecordId;
use sf_tunables_bevy::{Tunables, TunablesPlugin};
use sf_ui_bevy::{UiKeymap, UiLocalizer, UiRegistryRes};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspacePlugin};

use fight::Fights;
use making::Tables;
use meters::Doings;
use search::Loot;
use talk::Known;

pub use bench::Benchmark;
pub use bodies::{BODY_KIND, BodiesPlugin, Body, Dressed, Gait, Other, Worn};
pub use content::{BASE, Content, items};
pub use fight::{Blade, CREATURE_KIND, Creature, Fight, Figure, MoveFiles, PLAYER_KIND, PlayerFight, SlotTime, Throw};
pub use dev::DevTools;
pub use flames::{EnginePictures, FLAME_KIND, Flame};
pub use hud::HudPlugin;
pub use jobs::Jobs;
pub use lamps::LampPlugin;
pub use items::{Belongings, Held, Item, Items, Laid, Look, Lying};
pub use making::{Book, MakingSystems, TABLE_KIND, Table};
pub use meters::Shines;
pub use people::{People, Person, Standing};
pub use player::Player;
pub use pool::{SWIMMER_KIND, Swimmer};
pub use search::{CONTAINER_KIND, Container, Search, Searched};
pub use shots::Throws;
pub use talk::{Lines, Story, StorySave};
pub use tunables::{Feel, TUNABLES};
pub use view::ViewPlugin;

/// The level being played.
#[derive(Resource)]
pub struct ActiveLevel(pub Level);

/// The sample's simulation and camera (module docs). Needs Bevy's time and input plugins, and no `TransformPlugin`: the level
/// stands under a worldspace's root, whose transforms are `big_space`'s ([`WorldspacePlugin`]).
pub struct SamplePlugin {
    parts: Mutex<Option<Parts>>,
    saves: Option<PathBuf>,
    menu: bool,
    loading: bool,
    seed: u64,
    warnings: Vec<String>,
}

/// The files, and what was read and checked from them.
type Parts = (Content, UiKeymap, People, (Lines, AiCallouts), Jobs, Fights, Loot, Tables, Doings, bodies::Bodies, flames::Flames);

impl SamplePlugin {
    /// # Errors
    /// The controls, the level, what people say or what a job asks for or how one fights names something that isn't there; the message names it.
    pub fn new(mut content: Content) -> Result<Self, String> {
        let keymap = controls::keymap(&std::mem::take(&mut content.controls))?;
        player::start(&content.level)?;
        let people = people::people(&content.records);
        let (fights, mut warnings) = Fights::read(&content.moves, &content.records)?;
        pool::check(&content.records, fights.creatures())?;
        let bodies = bodies::Bodies::read(&content.records, content.vfs(), |id| people.0.contains_key(id) || fights.creatures().contains_key(id))?;
        let jobs = Jobs::read(&content.records, &content.strings)?;
        let flames = flames::Flames::read(&content.records)?;
        let deeds = word::deeds(&content.records, fights.creatures())?;
        let known = Known { items: &content.items, people: &people, creatures: fights.creatures(), jobs: &jobs, deeds: &deeds };
        let (loot, odd) = Loot::read(&content.records, &known)?;
        warnings.extend(odd);
        let tables = Tables::read(&content.records, &content.items)?;
        items::check(&content.level, &content.records, &content.items, &people, fights.creatures(), &loot, &tables)?;
        let doings = Doings::read(&content.records, &content.items)?;
        let lines = Lines::read(&content.records, &known, &content.strings)?;
        let callouts = shouts::read(&content.records, &lines)?;
        Ok(Self { parts: Mutex::new(Some((content, keymap, people, (lines, callouts), jobs, fights, loot, tables, doings, bodies, flames))), saves: None, menu: false, loading: false, seed: 0, warnings })
    }

    /// What [`Self::new`] found odd, but stops nothing; for whoever starts the game to tell: there is no log yet.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Saves go below `folder`, those of a mod's game in a place of their own there; without one the game saves nothing.
    /// A benchmark ([`Content::load_benchmark`]) saves nothing and reads nothing there: only its report goes there.
    #[must_use]
    pub fn saving_in(self, folder: impl Into<PathBuf>) -> Self {
        Self { saves: Some(folder.into()), ..self }
    }

    /// The number that tells this game's chances from another's; without one, every game finds the same.
    #[must_use]
    pub fn seeded(self, seed: u64) -> Self {
        Self { seed, ..self }
    }

    /// Opens on the main menu instead of in the level. Needs [`Self::saving_in`], whose engine starts a new game, and [`HudPlugin`].
    #[must_use]
    pub fn with_menu(self) -> Self {
        Self { menu: true, ..self }
    }

    /// Begins behind the loading screen, until the level can be drawn whole. Needs [`HudPlugin`]. A benchmark has its own warm-up.
    #[must_use]
    pub fn with_loading(self) -> Self {
        Self { loading: true, ..self }
    }
}

impl Plugin for SamplePlugin {
    fn build(&self, app: &mut App) {
        let taken = self.parts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        let (mut content, keymap, people, (lines, callouts), jobs, fights, loot, tables, doings, bodies, flames) = taken.expect("a plugin builds once");
        for line in &content.left_out {
            warn!("{line}");
        }
        // Measured, it is the same game for everyone: no saves, so no options kept beside them and no main menu, and the same chances.
        let benchmark = content.benchmark.take();
        let (saves, seed) = if benchmark.is_some() { (None, 0) } else { (self.saves.as_ref(), self.seed) };
        let first = if self.menu && saves.is_some() { AppPhase::Frontend } else { AppPhase::InGame };
        let loading = self.loading && benchmark.is_none();
        if loading {
            sf_menu_bevy::loading::ends_when_drawn(app, first);
            app.add_plugins(LoadingScreenPlugin { phase: true }).insert_resource(content.pictures());
        }
        app.add_plugins((
            AppPhasePlugin { after_boot: if loading { AppPhase::Loading } else { first } },
            TunablesPlugin,
            WorldspacePlugin,
            EnhancedInputPlugin,
            PhysicsPlugin::default(),
            SfActionPlugin::<Physics>::default(),
            ActionInputPlugin,
            SfCameraPlugin::<Physics>::default(),
        ));
        place::add(app);
        // The window's close button too ([`Content::window`]), whether there is anything to save or not.
        sf_menu_bevy::leave::add(app, benchmark.is_none());
        tunables::add(app);
        controls::add(app);
        usable::add(app, &content);
        items::add(app, &content.level, content.items);
        app.insert_resource(people).insert_resource(bodies).insert_resource(flames).insert_resource(lines).init_resource::<Story>();
        talk::add_settings(app);
        jobs::add(app, jobs);
        doors::add(app);
        search::add(app, loot, seed);
        making::add(app, tables);
        pot::add(app);
        fights.add(app);
        shouts::add(app, callouts);
        word::add(app, &content.records);
        chat::add(app);
        meters::add(app, doings);
        pool::add(app, &content.level, &content.records);
        ships::add(app, &content.level);
        if let Some(folder) = &content.world {
            world::add(app, folder);
        }
        if let Some(folder) = saves {
            save::add(app, folder.clone(), content.game.as_ref(), &content.level.name);
        }
        // After every plugin that declares a tunable: a value for one not declared yet is refused.
        let mut registry = app.world_mut().resource_mut::<Tunables>();
        let records = content.tunables.iter().map(|(name, record, owner)| (name.as_str(), record, owner));
        for refused in sf_tunables::presets::apply_mod_values(&mut registry, records) {
            warn!("{refused}");
        }
        app.insert_resource(UiLocalizer(content.strings)).insert_resource(UiRegistryRes(content.screens));
        app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new(&content.level.name))))
            .insert_resource(ActiveLevel(content.level))
            .insert_resource(keymap)
            // The body rides what the physics step has just moved (`sf_action_bevy`, crate docs).
            .configure_sets(FixedUpdate, PhysicsSystems::Step.before(ActionSystems::Sample))
            .add_systems(Startup, (build, player::enter, people::stand, search::stand, making::stand, fight::place).chain())
            .add_systems(PreUpdate, (tune, controls::look_speed).run_if(resource_changed::<Feel>).after(sf_tunables_bevy::TunableSystems::Bind).before(CameraSystems::Input))
            .add_systems(Update, (controls::rebind, word::follow));
        options::add(app);
        if let Some(benchmark) = benchmark {
            bench::add(app, benchmark, self.saves.as_deref(), content.game.as_ref());
        }
    }
}

/// The level in its worldspace: the engine places it (`sf_level_bevy::place`), and what can be used learns its body.
fn build(mut host: LevelHost, level: Res<ActiveLevel>, active: Res<ActiveWorldspace>, mut usables: ResMut<usable::Usables>, flames: Res<flames::Flames>) {
    let Some(ws) = &active.0 else { return };
    for placed in host.place(&level.0, ws) {
        let Some(point) = &placed.point else { continue };
        // The host stands a prop about its middle, everything else as the level has it.
        let lift = match &level.0.objects[placed.index].shape {
            Shape::Box { size } if placed.kind == PlacedAs::Prop => 0.5 * size.y,
            _ => 0.0,
        };
        let flame = level.0.objects[placed.index].interact.as_ref().and_then(|kind| flames.of.get(&RecordId::new(kind))).cloned();
        host.commands.entity(placed.entity).insert(lamps::Shines { placement: point.placement, object: point.object, lift, flame });
        if let Some(body) = placed.body {
            usables.set_body(placed.index, body, (placed.kind == PlacedAs::Prop).then_some(lift));
        }
    }
    host.place_land(&level.0, ws);
}

/// A changed tunable reaches the characters and the camera at once.
fn tune(feel: Res<Feel>, mut bodies: Query<(&mut ActionCharacter, &mut ActionBody, &mut Combatant, Option<&Creature>)>, mut cameras: Query<&mut PlayerCamera>) {
    for (mut character, mut body, mut combatant, creature) in &mut bodies {
        (character.params, body.params) = creature.map_or_else(|| feel.params(), |c| c.params(&feel));
        combatant.fighter.hurt = HurtShape::from_capsule(body.params.radius, body.params.height);
    }
    for mut camera in &mut cameras {
        camera.params.orbit.distance.normal = feel.distance;
    }
}
