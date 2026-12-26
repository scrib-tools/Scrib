//! Saving and loading, the engine's (`sf_save_bevy`): one key writes a quicksave, one loads the newest. The engine's sections hold
//! what lies where, what people remember and what they said, and the jobs; [`State`] is the rest. A load replaces all of it: the
//! player and every creature get a fresh body, as after a death.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use serde::{Deserialize, Serialize};
use sf_action_bevy::ActionBody;
use sf_ai_bevy::memory::{memory_load, memory_save};
use sf_combat_bevy::Combatant;
use sf_coords::WorldPos;
use sf_crafting::Notebook;
use sf_interaction_bevy::{InteractionTick, UseApproved};
use sf_mods::ModId;
use sf_rpg::rules::DialogueTick;
use sf_rpg::{CharacterRpg, PlayerKey};
use sf_save_bevy::sf_save::{SaveReason, SectionKey};
use sf_save_bevy::{
    Autosave, LoadDone, LoadError, LoadRequest, LoadSource, SaveAppExt, SaveConfig, SaveDone, SaveError, SaveIdentity, SaveRequest, SaveSection, SaveSession, SfSavePlugin, capture_baseline, read, sections,
};
use sf_ui::Layer;
use sf_ui_bevy::{GameKeys, ScreenStackRes, Spare, Toasts, UiLocalizer};
use sf_ui_screens::{CraftScreenEvent, DeathScreenEvent, DialogueRequestEvent, SheetRowChosen};
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;

use crate::fight::{self, Placed, Returned};
use crate::items::{Belongings, Laid};
use crate::making::Book;
use crate::player::{self, Entrance};
use crate::search::Searched;
use crate::talk::{Story, StorySave};
use crate::{Player, chat, controls, jobs, shouts};

/// Whose saved job is the player's.
const PLAYER: PlayerKey = PlayerKey(1);
/// The layout of [`State`]: a changed one needs the next number and a step (`SaveSection::typed_step`).
const VERSION: u32 = 4; // tunables: const (format version)

/// [`State`] before anything could be searched.
#[derive(Serialize, Deserialize)]
struct State1 {
    player: Option<(WorldPos, f32, f32)>,
    has: CharacterRpg,
    dead: BTreeMap<PlacementId, (WorldPos, f32)>,
}

/// [`State`] before an item could be used up in part.
#[derive(Serialize, Deserialize)]
struct State2 {
    player: Option<(WorldPos, f32, f32)>,
    has: CharacterRpg,
    dead: BTreeMap<PlacementId, (WorldPos, f32)>,
    searched: Searched,
}

/// [`State`] before anything could be made.
#[derive(Serialize, Deserialize)]
struct State3 {
    player: Option<(WorldPos, f32, f32)>,
    has: CharacterRpg,
    dead: BTreeMap<PlacementId, (WorldPos, f32)>,
    searched: Searched,
    laid: Laid,
}

/// What no section of the engine holds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct State {
    /// Feet, yaw and health.
    player: Option<(WorldPos, f32, f32)>,
    has: CharacterRpg,
    /// The dead creatures, where they lie and how they are turned.
    dead: BTreeMap<PlacementId, (WorldPos, f32)>,
    searched: Searched,
    laid: Laid,
    book: Notebook,
}

/// The keys that work whether a screen is open or not.
#[derive(Component, Default)]
struct SaveKeys;

#[derive(InputAction)]
#[action_output(bool)]
struct QuickSave;

#[derive(InputAction)]
#[action_output(bool)]
struct QuickLoad;

/// Where a game keeps its files below `root`: a mod's `game` has a folder of its own there.
pub(crate) fn place(root: &Path, game: Option<&ModId>) -> PathBuf {
    game.map_or_else(|| root.to_owned(), |id| root.join("mods").join(id.as_str()))
}

/// Saves of `level` go below `root`; one of another level is not this game's.
pub(crate) fn add(app: &mut App, root: PathBuf, game: Option<&ModId>, level: &str) {
    let root = place(&root, game);
    let content_id = game.map_or_else(|| format!("sf_sample/{level}"), |id| format!("sf_sample/{id}/{level}"));
    app.add_plugins(SfSavePlugin { config: SaveConfig { root, ..default() } })
        .insert_resource(SaveIdentity { content_id, ..default() })
        // Only what the player asks for.
        .insert_resource(Autosave { enabled: false, ..default() })
        .add_save_section(sections::overlay(
            |w| Some(w.resource::<WorldOverlay>().0.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()),
            |w, saved| {
                let mut overlay = w.resource_mut::<WorldOverlay>();
                *overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner) = saved;
                overlay.set_changed();
            },
        ))
        .add_save_section(sections::rpg(read(|s: &Story| s.world.clone()), |w, v| w.resource_mut::<Story>().world = v))
        .add_save_section(sections::quests(
            |w| Some(BTreeMap::from([(PLAYER, w.resource::<Story>().followed.clone())])),
            |w, mut all| w.resource_mut::<Story>().followed = all.remove(&PLAYER).unwrap_or_default(),
        ))
        .add_save_section(sections::dialogue(
            |w| Some(w.resource::<Story>().save(now(w)).memory),
            |w, memory| {
                let tick = now(w);
                let mut story = w.resource_mut::<Story>();
                story.memory = Story::load_with(StorySave { memory, ..default() }, tick, story.memory.params()).memory;
            },
        ))
        .add_save_section(sections::ai_memory(memory_save, memory_load))
        .add_save_section(
            SaveSection::value(SectionKey::new("sample", "state").expect("a valid key"), VERSION, |w| Some(state(w)), set_state)
                .check(|_, s: &State| {
                    let sound = |at: &WorldPos, n: f32| at.to_f64().is_finite() && n.is_finite();
                    let player = s.player.as_ref().is_some_and(|(at, yaw, health)| sound(at, *yaw) && health.is_finite() && *health > 0.0);
                    if player && s.dead.values().all(|(at, yaw)| sound(at, *yaw)) { Ok(()) } else { Err("no living player, or nowhere".into()) }
                })
                .typed_step(1, |State1 { player, has, dead }| State2 { player, has, dead, searched: Searched::default() })
                .typed_step(2, |State2 { player, has, dead, searched }| State3 { player, has, dead, searched, laid: Laid::default() })
                .typed_step(3, |State3 { player, has, dead, searched, laid }| State { player, has, dead, searched, laid, book: Notebook::default() })
                .order(sections::order::ADAPTER),
        )
        .on_load_reset(reset)
        .add_input_context::<SaveKeys>()
        .add_systems(PostUpdate, bind)
        // What a new game brings back (`menu.rs`).
        .add_systems(PostStartup, capture_baseline)
        .add_systems(Update, (keys, tell.after(sf_menu_bevy::leave::LeaveSystems)).chain());
}

fn now(world: &World) -> DialogueTick {
    DialogueTick(world.resource::<InteractionTick>().0.0)
}

fn state(world: &World) -> State {
    let bodies = || world.iter_entities().filter_map(|e| Some((e, e.get::<ActionBody>()?, e.get::<Combatant>()?.fighter.vitals.health.cur)));
    let stood = |b: &ActionBody| (b.loco.position, b.loco.motion.yaw);
    let player = bodies().find(|(e, ..)| e.contains::<Player>()).map(|(_, b, health)| (stood(b).0, stood(b).1, health));
    let dead = bodies().filter(|(.., health)| *health <= 0.0).filter_map(|(e, b, _)| Some((e.get::<Placed>()?.0, stood(b)))).collect();
    State {
        player,
        has: world.resource::<Belongings>().0.clone(),
        dead,
        searched: world.resource::<Searched>().clone(),
        laid: world.resource::<Laid>().clone(),
        book: world.resource::<Book>().0.clone(),
    }
}

fn set_state(world: &mut World, saved: State) {
    world.resource_mut::<Belongings>().0 = saved.has;
    world.resource_mut::<Returned>().0 = Some(saved.dead);
    *world.resource_mut::<Searched>() = saved.searched;
    *world.resource_mut::<Laid>() = saved.laid;
    world.resource_mut::<Book>().0 = saved.book;
    let placed = world.run_system_cached(fight::place);
    let entered = match saved.player {
        Some(player) => world.run_system_cached_with(enter, player).is_ok(),
        None => world.run_system_cached(player::enter).is_ok(),
    };
    if placed.is_err() || !entered {
        error!("load: the player or the creatures are not back");
    }
}

fn enter(In((at, yaw, health)): In<(WorldPos, f32, f32)>, mut entrance: Entrance) {
    entrance.player((at, yaw), Some(health));
}

/// No window stays open, and no choice made in the old game reaches the loaded one.
fn reset(world: &mut World) {
    jobs::no_news(world);
    shouts::reset(world);
    chat::hush(world);
    if let Some(mut stack) = world.get_resource_mut::<ScreenStackRes>() {
        stack.0.clear(Layer::Menu);
    }
    forget::<DeathScreenEvent>(world);
    forget::<CraftScreenEvent>(world);
    forget::<SheetRowChosen>(world);
    forget::<DialogueRequestEvent>(world);
    forget::<UseApproved>(world);
}

fn forget<M: Message>(world: &mut World) {
    if let Some(mut messages) = world.get_resource_mut::<Messages<M>>() {
        messages.clear();
    }
}

/// They work over a window too, with the keys it leaves.
fn bind(mut keys: GameKeys<SaveKeys>) {
    keys.bind(|_| Some(Spare::OfItsKeys), |commands, context| {
        let of = ActionOf::<SaveKeys>::new(context);
        [(commands.spawn((of.clone(), Action::<QuickSave>::new())).id(), controls::action(controls::QUICKSAVE)), (commands.spawn((of, Action::<QuickLoad>::new())).id(), controls::action(controls::QUICKLOAD))]
    });
}

fn keys(
    save: Query<&ActionEvents, With<Action<QuickSave>>>,
    load: Query<&ActionEvents, With<Action<QuickLoad>>>,
    session: Res<SaveSession>,
    mut saves: MessageWriter<SaveRequest>,
    mut loads: MessageWriter<LoadRequest>,
) {
    if save.iter().any(|e| e.contains(ActionEvents::START)) {
        saves.write(SaveRequest::quick());
    }
    if load.iter().any(|e| e.contains(ActionEvents::START)) {
        let quick = Some(SaveReason::Quick);
        // Nothing saved or loaded since the start: the newest of any run.
        loads.write(LoadRequest(if session.world_id == 0 { LoadSource::Newest(quick) } else { LoadSource::Latest(quick) }));
    }
}

/// One line for each save and load, whatever came of it.
fn tell(mut saved: MessageReader<SaveDone>, mut loaded: MessageReader<LoadDone>, strings: Res<UiLocalizer>, mut toasts: Option<ResMut<Toasts>>) {
    let another = |e: &LoadError| matches!(e, LoadError::Content { .. });
    let written = saved.read().map(|done| match &done.0 {
        Ok(_) => "save-done",
        Err(SaveError::Refused(_)) => "save-refused",
        Err(_) => "save-failed",
    });
    let loads = loaded.read().map(|done| match &done.0 {
        Ok(r) if r.passed_over.iter().all(|p| another(&p.error)) => "load-done",
        Ok(_) => "load-older",
        Err(LoadError::NotFound) => "load-none",
        Err(LoadError::NoneLoads { passed }) if passed.iter().all(|p| another(&p.error)) => "load-none",
        Err(_) => "load-failed",
    });
    for key in written.chain(loads) {
        let words = strings.0.text(key).unwrap_or_else(|| key.to_owned());
        info!("{words}");
        if let Some(toasts) = &mut toasts {
            toasts.push(words);
        }
    }
}
