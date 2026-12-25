//! Saves, part 1 (ROADMAP 2.5; superfargoth `docs/specs/save.md`, `net.md` "Saves"): the game's
//! sections on `sf_save_bevy` and quicksave / quickload.
//!
//! - **Sections** (one file per save, versioned sections, stable ids only, never entity bits):
//!   - `sf/overlay`: the placement overlay ([`WorldOverlay`]): taken or removed placements by
//!     `PlacementId` (and physics' moved items, its blobs).
//!   - `sf/records`: the records made in play ([`CreatedRecords`]), loaded before everything that names one. An
//!     older save without it loads none.
//!   - `sf/rpg`: quests, journal, known topics (`RpgState::world`).
//!   - `sf/clock`: the sky clock (day and hour, time scale) and the sim tick.
//!   - `sf/weather`: the world weather's seed and overrides (`sf_weather_bevy::WorldWeather`;
//!     DECISIONS we1: scripted `ChangeWeather` / `ModRegion` changes are timestamped overrides
//!     in it), and the surface state (`sf_weather_bevy::WorldSurface`: wetness, puddles, snow and
//!     ash cover; v1 saves without it warm up from the weather). The wind's live sources are not
//!     saved (`wind: None`): they are presentation.
//!   - `sf/character/<host key>`: the host character: worldspace + feet position, facing, the
//!     gameplay body (`ActionState`, `Locomotion`; restored through `RestoreBody`), the
//!     inventory (`RpgState::pc`), and an `mw` extension blob ([`PlayerExt`]: first / third
//!     person, who the player is, the skill books that taught them).
//!   - Effects: the player's in its `CharacterSave` (`effects`, v4), an NPC's or creature's in
//!     the overlay `effects` blob beside its `stats` blob (`mw_rpg_bevy::effects`); `sf/effects`
//!     holds the effect instance counter. Older saves load with none active.
//!   - `sf/services`: merchant purses (`Rpg::services`; placement-id actors only). Old saves
//!     without it load with none: each merchant restocks to its base on its next open. Open
//!     trade sessions are never saved and close on load.
//!   - `sf/quests` ([`quests`]): the quest each player follows; a save without it follows none until the next frame picks.
//!   - `sf/map`: what each player uncovered and found on the map, their pins, where they last stood outside
//!     (`sf_map_bevy::map_section`); an old save without it loads an empty map.
//!   - `sf/wildlife`: who was killed in the herds of wild animals (`sf_wildlife_bevy::save`); without it nobody is missing.
//!   - `mw/rpg` ([`MwRpgSave`]): the rest of `RpgState`: NPC dialogue state (disposition changes,
//!     greetings), container inventories, script locals and globals. Actor keys that are not
//!     placement ids (entity bits of spawned characters: `dialogue.rs` `actor_key`) are left out.
//!   - `mw/put_in` ([`PutIn`]): what players put into containers, so a break never destroys it.
//!   - `mw/talked` ([`talked`]): who has talked with the player, so that they do not greet them as a stranger again; in a
//!     save from before the section everybody does once more.
//!   - `mw/deaths` ([`Deaths`]): how many actors of each base record died, and the deaths no `OnDeath` read yet.
//!     Bodies already dead in a save from before the section are not counted.
//!   - `mw/ai_runs` (`MA2c3b`, [`AiRunsSave`]): what the AI script reads answer
//!     (`mw_walkers_bevy::script_ai::AiRuns`: `GetAIPackageDone`, `GetCurrentAIPackage`), as
//!     `OpenMW` saves `AiSequence::mDone` / `mLastAiPackage`; placement-id actors only. A save from
//!     before the section loads with none (not done, no package until the next AI tick).
//!   - `mw/follow_ends` ([`FollowEndsSave`]): where the follow orders scripts gave end
//!     (`mw_walkers_bevy::follow_ends::FollowEnds`), by actor and the directive id `sf/ai` saves; placement-id actors
//!     only. In a save from before the section such an order has no end point: it runs until its hours are over or a
//!     script gives another.
//!   - `mw/scripts` (DQ-4b2b, v2 DQ-5c): the global script instances, running or stopped, and the
//!     local (object) ones, live and parked, with their locals by name and type
//!     (`mw_rpg_bevy::dialogue::GlobalScripts::snapshot`; a v1 save loads with no local). Load replaces
//!     them wholesale against the live script set (a script gone from the content is dropped,
//!     locals remapped by name; each case logged once); a save from before the section restarts
//!     the new game's start list.
//!   - `mw/questions` ([`questions`]): the boxes with buttons nobody answered yet and the answers no script read yet. An older
//!     save has none: a script that had asked waits for ever, as it did.
//! - **Files**: `<user data>/saves/single/<world id>/<n>-quick.sfsave` (save.md "Slots and
//!   files"; `<user data>` is the mods user folder, `mw_mods::UserDirs`, also holding
//!   `profiles/`). Two quicksaves rotate.
//! - **Keys**: quicksave and quickload are rebindable keymap actions (`controls.rs`,
//!   [`mw_controls_bevy::Control::QuickSave`]): F5 / F9, the modern PC convention (Skyrim,
//!   Fallout 4, Oblivion, The Witcher 3; Morrowind had F5 quicksave and F9 quickload too). No
//!   gamepad default (consoles have none; the save menu is part 2).
//! - **Identity** (`sf/meta`): content id, profile, load order and profile fingerprint from the
//!   profile the boot resolved ([`GameProfile`], from `mw_boot_bevy::mods::profile_identity`),
//!   copied into `SaveIdentity` whenever it changes. Load does not compare them yet (save.md
//!   "Mod-list changes", S3).
//! - **Quickload** restores in the running game behind a blackout (`load_behind_fade`): at the
//!   fade's cut every section is replaced (save.md "Loading"), and the character section's
//!   `StartTravel { reload: true }` moves the player to the saved spot (the door-travel path, so
//!   another worldspace works) and respawns every resident cell from the loaded overlay in the same
//!   frame: items taken after the save come back, moved ones go back, removed ones stay out.
//!   With no save made or loaded in this run (a fresh start), quickload takes the newest
//!   quicksave of any world, so "save, quit, start, F9" resumes.
//! - **Save/load screen** (part 2): [`menu`], from the pause menu and the main menu.
//! - **Continue** (the main menu): `LoadSource::Newest` of any reason. It, quickload and the death screen go past saves that
//!   do not load, and [`notices`] names the newest of those.
//! - **Notices**: "Quicksaved" / "Saved" / "Loaded" toasts (`sf_ui_bevy::Toasts`, when the UI runs; strings `saves-*`), else log.
//! - Not yet (leftovers): the load-side identity check and mod diff (S3), an open talk (one a script began opens anew: [`greetings`]), the host's profile `PlayerKey`
//!   (a constant for now), localized notices.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::prelude::*;
use bevy_transform::prelude::*;
use bevy_enhanced_input::prelude::*;
use mw_rpg::NpcStates;
use mw_rpg_bevy::chargen::PlayerIdentity;
use mw_rpg_bevy::created::CreatedRecords;
use serde::{Deserialize, Serialize};
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_ai::DirectiveId;
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_rpg::service::WorldServices;
use sf_rpg::{ActorKey, CharacterRpg};
use mw_boot_bevy::mods::ProfileIdentity;
use sf_save_bevy::sf_save::{ModRef, SaveReason, SectionKey, list_worlds, parse_file_name};
use sf_save_bevy::{
    LoadDone, LoadRequest, LoadSource, LoadTransition, SaveAppExt, SaveConfig, SaveDone, SaveGate, SaveIdentity, SaveRequest, SaveSection, SaveSession,
    SaveStorage, SfSavePlugin, sections,
};
use sf_sky_bevy::GameClock;
use sf_weather_bevy::{WeatherRecords, WorldSurface, WorldWeather};
use sf_world::{Location, WorldspaceId};
use sf_travel_bevy::{ActiveTrips, TravelSystems};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, FadeCutHooks, FadeTransition, StartBlackout, StartTravel, Streaming, StreamingSystems, WorldOverlay, from_grid};

use mw_controls_bevy::{QuickLoadAction, QuickSaveAction};
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use mw_game_core::player::PlayerBody;
use mw_player_bevy::RestoreBody;
use mw_rpg_bevy::dialogue::{Deaths, GlobalScripts, PutIn, Rpg, RpgState, ScriptsSave};
use mw_rpg_bevy::reading::{BooksUsed, set_books_used};
use mw_walkers_bevy::follow_ends::FollowEnds;
use mw_walkers_bevy::script_ai::{AiPackageKind, AiRun, AiRuns};

mod capture;
mod checks;
#[cfg(test)]
mod counts;
pub mod death;
mod greetings;
#[cfg(test)]
mod job_tests;
pub mod menu;
mod pictures;
mod quests;
mod questions;
#[cfg(test)]
mod rest_tests;
mod talked;
mod waiting;
pub use menu::{OpenSaveLoad, SAVELOAD};
pub use pictures::PictureRead;

/// The adapter's section owner.
pub const OWNER: &str = "mw";
/// `mw/rpg`: [`MwRpgSave`].
pub const RPG: &str = "rpg";
pub const RPG_VERSION: u32 = 1;
/// `mw/scripts`: the global and local script instances (`Option<ScriptsSave>`; `None` only in a
/// save from before the section). v1 held the globals only (`Option<GlobalsSnapshot>`): its step
/// keeps them and starts the locals empty (DQ-5c).
pub const SCRIPTS: &str = "scripts";
pub const SCRIPTS_VERSION: u32 = 2;
/// `mw/deaths`: [`mw_rpg_bevy::dialogue::Deaths`].
pub const DEATHS: &str = "deaths";
pub const DEATHS_VERSION: u32 = 1;
/// `mw/put_in`: [`mw_rpg_bevy::dialogue::PutIn`].
pub const PUT_IN: &str = "put_in";
pub const PUT_IN_VERSION: u32 = 1;
/// `mw/ai_runs`: [`AiRunsSave`].
pub const AI_RUNS: &str = "ai_runs";
pub const AI_RUNS_VERSION: u32 = 1;
/// `mw/follow_ends`: [`FollowEndsSave`].
pub const FOLLOW_ENDS: &str = "follow_ends";
pub const FOLLOW_ENDS_VERSION: u32 = 1;
/// Version of the host character's `mw` extension blob ([`PlayerExt`]). v2: the player's starting
/// clothes are in the bag (v1's shape; the version is the mark that they were given, so a v1 save
/// gets them once, on load: [`restore_characters`]). v3: who the player is ([`PlayerIdentity`]); an
/// older save has none and loads as the `player` record. v4: the skill books that already taught them
/// ([`BooksUsed`]); an older save has read none. v5: their head and hair; an older one has the first of their race and
/// sex, as before. v6: the shape of their body and face; an older one has none.
pub const PLAYER_EXT_VERSION: u32 = 6;
/// The host's character key (`mw_game_core::player::HOST_KEY`).
pub use mw_game_core::player::HOST_KEY;
/// The save gate's blocker while a door fade runs (save.md "Saving" 1: never during a crossing).
const FADE_BLOCKER: &str = "door fade";

/// `mw/rpg`: the part of [`RpgState`] the framework sections don't hold.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MwRpgSave {
    pub npcs: NpcStates,
    pub inventories: BTreeMap<ActorKey, CharacterRpg>,
    pub locals: BTreeMap<(ActorKey, RecordId), f32>,
    pub globals: BTreeMap<RecordId, f32>,
}

/// `mw/ai_runs`: each placement-id actor's [`AiRun`] (the walkers' runs with stable keys).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRunsSave {
    pub runs: BTreeMap<ActorKey, AiRunSave>,
}

/// One actor's [`AiRun`] as saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRunSave {
    pub done: bool,
    pub last: Option<SavedPackage>,
}

/// [`AiPackageKind`] as saved (its own type: the save format never follows a code rename).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPackage {
    Wander,
    Travel,
    Escort,
    Follow,
    Activate,
}

impl From<AiPackageKind> for SavedPackage {
    fn from(kind: AiPackageKind) -> Self {
        match kind {
            AiPackageKind::Wander => Self::Wander,
            AiPackageKind::Travel => Self::Travel,
            AiPackageKind::Escort => Self::Escort,
            AiPackageKind::Follow => Self::Follow,
            AiPackageKind::Activate => Self::Activate,
        }
    }
}

impl From<SavedPackage> for AiPackageKind {
    fn from(kind: SavedPackage) -> Self {
        match kind {
            SavedPackage::Wander => Self::Wander,
            SavedPackage::Travel => Self::Travel,
            SavedPackage::Escort => Self::Escort,
            SavedPackage::Follow => Self::Follow,
            SavedPackage::Activate => Self::Activate,
        }
    }
}

impl AiRunsSave {
    /// The runs of placement-id actors that differ from the default (an absent entry reads the same).
    pub fn of(runs: &AiRuns) -> Self {
        let runs = runs
            .0
            .iter()
            .filter(|(k, r)| stable(**k) && **r != AiRun::default())
            .map(|(k, r)| (*k, AiRunSave { done: r.done, last: r.last.map(SavedPackage::from) }))
            .collect();
        Self { runs }
    }

    pub fn into_runs(self) -> AiRuns {
        AiRuns(self.runs.into_iter().map(|(k, r)| (k, AiRun { done: r.done, last: r.last.map(AiPackageKind::from) })).collect())
    }
}

/// `mw/follow_ends`: the end point of each follow order a script gave a placement-id actor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FollowEndsSave {
    pub ends: BTreeMap<(ActorKey, DirectiveId), Location>,
}

impl FollowEndsSave {
    pub fn of(ends: &FollowEnds) -> Self {
        Self { ends: ends.iter().filter(|(k, ..)| stable(*k)).map(|(k, id, end)| ((k, id), end.clone())).collect() }
    }

    pub fn into_ends(self) -> FollowEnds {
        self.ends.into_iter().map(|((k, id), end)| (k, id, end)).collect()
    }
}

/// The host character's `mw` extension blob.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerExt {
    pub view: ViewChoice,
    pub identity: Option<PlayerIdentity>,
    pub books_used: BTreeSet<RecordId>,
}

/// The first version of [`PlayerExt`] that says who the player is.
const IDENTITY_SINCE: u32 = 3;

/// [`PlayerExt`] up to v2.
#[derive(Serialize, Deserialize)]
struct PlayerExtV2 {
    view: ViewChoice,
}

/// [`PlayerExt`] at v3.
#[derive(Serialize, Deserialize)]
struct PlayerExtV3 {
    view: ViewChoice,
    identity: Option<PlayerIdentityV3>,
}

/// [`PlayerIdentity`] at v3 and v4 (no head or hair yet): its own struct, so a field added to today's leaves those saves readable.
#[derive(Serialize, Deserialize)]
struct PlayerIdentityV3 {
    name: String,
    race: RecordId,
    female: bool,
    class: RecordId,
    birthsign: Option<RecordId>,
}

impl From<PlayerIdentityV3> for PlayerIdentity {
    fn from(old: PlayerIdentityV3) -> Self {
        let PlayerIdentityV3 { name, race, female, class, birthsign } = old;
        Self { name, race, female, class, birthsign, ..Self::default() }
    }
}

impl From<PlayerExtV3> for PlayerExt {
    fn from(old: PlayerExtV3) -> Self {
        Self { view: old.view, identity: old.identity.map(Into::into), ..Self::default() }
    }
}

/// [`PlayerExt`] at v4.
#[derive(Serialize, Deserialize)]
struct PlayerExtV4 {
    view: ViewChoice,
    identity: Option<PlayerIdentityV3>,
    books_used: BTreeSet<RecordId>,
}

impl From<PlayerExtV4> for PlayerExt {
    fn from(old: PlayerExtV4) -> Self {
        Self { view: old.view, identity: old.identity.map(Into::into), books_used: old.books_used }
    }
}

/// [`PlayerIdentity`] at v5: no shape yet.
#[derive(Serialize, Deserialize)]
struct PlayerIdentityV5 {
    name: String,
    race: RecordId,
    female: bool,
    class: RecordId,
    birthsign: Option<RecordId>,
    head: Option<RecordId>,
    hair: Option<RecordId>,
}

impl From<PlayerIdentityV5> for PlayerIdentity {
    fn from(old: PlayerIdentityV5) -> Self {
        let PlayerIdentityV5 { name, race, female, class, birthsign, head, hair } = old;
        Self { name, race, female, class, birthsign, head, hair, ..Self::default() }
    }
}

/// [`PlayerExt`] at v5.
#[derive(Serialize, Deserialize)]
struct PlayerExtV5 {
    view: ViewChoice,
    identity: Option<PlayerIdentityV5>,
    books_used: BTreeSet<RecordId>,
}

impl From<PlayerExtV5> for PlayerExt {
    fn from(old: PlayerExtV5) -> Self {
        Self { view: old.view, identity: old.identity.map(Into::into), books_used: old.books_used }
    }
}

/// Who the loaded character is, as the save has it, when this build cannot read it (BG-388): every save of this game
/// writes it back unchanged, so a build that can read it still finds the name, race and class.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
struct UnreadPlayer(Option<(String, sections::VersionedBlob)>);

/// The saved blob at its own version's shape; `None`: a newer or broken one.
fn decode_player_ext(blob: &sections::VersionedBlob) -> Option<PlayerExt> {
    let decoded = match blob.version {
        ..=2 => sf_save_bevy::sf_save::decode::<PlayerExtV2>(&blob.bytes).map(|e| PlayerExt { view: e.view, ..PlayerExt::default() }),
        3 => sf_save_bevy::sf_save::decode::<PlayerExtV3>(&blob.bytes).map(PlayerExt::from),
        4 => sf_save_bevy::sf_save::decode::<PlayerExtV4>(&blob.bytes).map(PlayerExt::from),
        5 => sf_save_bevy::sf_save::decode::<PlayerExtV5>(&blob.bytes).map(PlayerExt::from),
        PLAYER_EXT_VERSION => sf_save_bevy::sf_save::decode::<PlayerExt>(&blob.bytes).map(|mut e| {
            if let Some(identity) = &mut e.identity {
                identity.shape = identity.shape.finite();
            }
            e
        }),
        newer => {
            warn!("load: the player's mw blob is version {newer}, this build reads {PLAYER_EXT_VERSION}");
            return None;
        }
    };
    decoded.map_err(|e| warn!("load: the player's mw blob: {e}")).ok()
}

/// A placement id, not entity bits (`dialogue.rs` keys characters without a placement by their
/// entity's 64 bits; placement ids are 128-bit hashes).
fn stable(key: ActorKey) -> bool {
    key.0 > u128::from(u64::MAX)
}

/// `sf/services`: the merchant purses of placement-id actors (as [`MwRpgSave`], spawned
/// characters' entity-bit keys are left out). Purses of actors gone from the content are not
/// dropped on load yet: the actor registry fills as cells stream (leftover).
fn services_save(services: &WorldServices) -> WorldServices {
    let mut copy = services.clone();
    copy.drop_missing(stable);
    copy
}

impl MwRpgSave {
    pub fn of(state: &RpgState) -> Self {
        Self {
            npcs: state.npcs.clone(),
            inventories: state.inventories.iter().filter(|(k, _)| stable(**k)).map(|(k, v)| (*k, v.clone())).collect(),
            locals: state.locals.iter().filter(|((k, _), _)| stable(*k)).map(|(k, v)| (k.clone(), *v)).collect(),
            globals: state.globals.clone(),
        }
    }

    pub fn apply(self, state: &mut RpgState) {
        state.npcs = self.npcs;
        state.inventories = self.inventories;
        state.locals = self.locals;
        state.globals = self.globals;
    }
}

/// The content the game runs (`mw_boot_bevy::mods::ProfileIdentity`): `sf/meta`'s identity.
/// The app inserts it from the boot's resolved profile; a change rewrites [`SaveIdentity`].
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct GameProfile(pub ProfileIdentity);

/// Copies the profile into the save identity (content id, profile, load order, fingerprint);
/// the party and versions stay as they are.
fn fill_identity(identity: &mut SaveIdentity, profile: &ProfileIdentity) {
    mw_boot_bevy::mods::CONTENT_ID.clone_into(&mut identity.content_id);
    env!("CARGO_PKG_VERSION").clone_into(&mut identity.build_id);
    identity.profile.clone_from(&profile.profile);
    identity.load_order =
        profile.load_order.iter().map(|m| ModRef { id: m.id.clone(), version: m.version.clone(), manifest_hash: m.manifest_hash }).collect();
    identity.profile_fingerprint = profile.fingerprint;
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync_identity(profile: Option<Res<GameProfile>>, mut identity: ResMut<SaveIdentity>) {
    if let Some(profile) = profile
        && profile.is_changed()
    {
        fill_identity(&mut identity, &profile.0);
    }
}

/// `mw/deaths`: the RPG state's [`Deaths`]; left out while nobody died.
fn deaths_section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(OWNER, DEATHS).expect("valid key"),
        DEATHS_VERSION,
        |w: &World| w.get_resource::<Rpg>().map(|r| r.state.deaths.clone()).filter(|d| *d != Deaths::default()),
        |w: &mut World, v: Deaths| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.state.deaths = v;
            }
        },
    )
}

/// `mw/put_in`: the RPG state's [`PutIn`] (an older save does not know: what was put in before counts as loot).
fn put_in_section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(OWNER, PUT_IN).expect("valid key"),
        PUT_IN_VERSION,
        |w: &World| {
            let mut put_in = w.get_resource::<Rpg>()?.state.put_in.clone();
            put_in.0.retain(|store, _| stable(*store));
            Some(put_in).filter(|p| !p.0.is_empty())
        },
        |w: &mut World, v: PutIn| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.state.put_in = v;
            }
        },
    )
}

fn follow_ends_section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(OWNER, FOLLOW_ENDS).expect("valid key"),
        FOLLOW_ENDS_VERSION,
        |w: &World| w.get_resource::<FollowEnds>().map(FollowEndsSave::of).filter(|s| !s.ends.is_empty()),
        |w: &mut World, v: FollowEndsSave| {
            *w.get_resource_or_insert_with(FollowEnds::default) = v.into_ends();
        },
    )
}

/// `sf/records`: the records made in play. First of all sections (`order::RECORDS`): bags, stores and dropped things
/// name their ids.
fn records_section() -> SaveSection {
    sections::records(|w| w.get_resource::<CreatedRecords>().map(|c| c.overlay().clone()), mw_rpg_bevy::created::replace)
}

fn forget_new_game_toggles(world: &mut World) {
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.forget_new_game_toggles();
    }
}

/// What the effects of the world before a load were about to do.
fn forget_effect_out(world: &mut World) {
    if let Some(mut pending) = world.get_resource_mut::<sf_effects_bevy::PendingEffectOut>() {
        pending.0.clear();
    }
}

/// Registers the game's sections (after `SfSavePlugin`; the app and the headless test) and the
/// identity sync from [`GameProfile`].
pub fn register(app: &mut App) {
    app.add_systems(First, sync_identity);
    app.on_load_reset(close_menus);
    app.on_load_reset(sf_map_bevy::forget_map);
    app.on_load_reset(sf_wildlife_bevy::save::forget_wildlife);
    app.on_load_reset(forget_rest);
    app.on_load_reset(forget_new_game_toggles);
    // NPC and creature sheets ride the overlay (`mw_rpg_bevy::stats`).
    app.world_mut().resource_mut::<sections::BlobVersions>().declare(mw_rpg_bevy::stats::STATS_BLOB, mw_rpg_bevy::stats::STATS_BLOB_VERSION);
    // Their effects too (`mw_rpg_bevy::effects`); effect output in flight is dropped on load.
    app.world_mut().resource_mut::<sections::BlobVersions>().declare(mw_rpg_bevy::effects::EFFECTS_BLOB, mw_rpg_bevy::effects::EFFECTS_BLOB_VERSION);
    app.on_load_reset(forget_effect_out);
    app.on_load_reset(forget_commands);
    app.add_save_section(sections::overlay(
        snapshot_overlay,
        set_overlay,
    ))
    .add_save_section(records_section())
    .add_save_section(sections::rpg(
        |w| w.get_resource::<Rpg>().map(|r| r.state.world.clone()),
        |w, v| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.state.world = v;
            }
        },
    ))
    .add_save_section(sections::services(
        |w| w.get_resource::<Rpg>().map(|r| services_save(&r.services)).filter(|s| !s.purses.is_empty()),
        |w, v| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                rpg.services = v;
                rpg.close_service_sessions();
            }
        },
    ))
    .add_save_section(quests::section())
    .add_save_section(talked::section())
    .add_save_section(sections::clock(
        |w| w.get_resource::<GameClock>().copied(),
        |w, v| {
            // The saved instant and scale; the dev freeze (`paused`) stays this session's.
            if let Some(mut t) = w.get_resource_mut::<GameClock>() {
                let paused = t.paused;
                *t = v;
                t.paused = paused;
            }
        },
    ))
    .add_save_section(sections::weather(
        |w| {
            w.get_resource::<WorldWeather>().map(|ww| sections::WeatherSave {
                weather: ww.0.clone(),
                wind: None,
                surface: surface_save(w),
            })
        },
        |w, v| {
            if let Some(mut ww) = w.get_resource_mut::<WorldWeather>() {
                ww.0 = v.weather;
            }
            restore_surface(w, v.surface.as_ref());
        },
    ))
    .add_save_section(sections::effects(
        |w| w.get_resource::<sf_effects_bevy::EffectIds>().map(|ids| sections::EffectsWorldSave { ids: ids.0 }),
        |w, v| {
            if let Some(mut ids) = w.get_resource_mut::<sf_effects_bevy::EffectIds>() {
                ids.0 = v.ids;
            }
        },
    ))
    // What the players uncovered and found on the map.
    .add_save_section(sf_map_bevy::map_section())
    // Who was killed in the herds, until they have grown back.
    .add_save_section(sf_wildlife_bevy::save::wildlife_section())
    // Every actor's directive stack (scripted AITravel, followers...), by stable actor key.
    .add_save_section(sections::ai(sf_ai_bevy::ai_save, sf_ai_bevy::ai_load))
    // Locks, traps and ownership play changed, each player's stolen goods (crime LW7, LW-WIRE).
    .add_save_section(sections::crime(sf_crime_bevy::crime_save, sf_crime_bevy::crime_load))
    // What `GetAIPackageDone` / `GetCurrentAIPackage` read (load replaces the runs wholesale).
    .add_save_section(SaveSection::value(
        SectionKey::new(OWNER, AI_RUNS).expect("valid key"),
        AI_RUNS_VERSION,
        |w: &World| w.get_resource::<AiRuns>().map(AiRunsSave::of).filter(|s| !s.runs.is_empty()),
        |w: &mut World, v: AiRunsSave| {
            *w.get_resource_or_insert_with(AiRuns::default) = v.into_runs();
        },
    ))
    // Where the follow orders scripts gave end, by the directive ids of the stacks above.
    .add_save_section(follow_ends_section())
    // What the players' sheets and effects were asked for and no fixed tick carried out.
    .add_save_section(waiting::section())
    // Who died, for the kill counts of quests and the scripts' `OnDeath` (an older save counts from now on).
    .add_save_section(deaths_section())
    .add_save_section(put_in_section())
    .add_save_section(sections::characters(host_character, restore_characters))
    .add_save_section(SaveSection::value(
        SectionKey::new(OWNER, RPG).expect("valid key"),
        RPG_VERSION,
        |w: &World| w.get_resource::<Rpg>().map(|r| MwRpgSave::of(&r.state)),
        |w: &mut World, v: MwRpgSave| {
            if let Some(mut rpg) = w.get_resource_mut::<Rpg>() {
                v.apply(&mut rpg.state);
            }
        },
    ))
    .add_save_section(scripts_section())
    // After the scripts: their load forgets who waited.
    .add_save_section(greetings::section())
    // After the scripts too: what they asked is forgotten with them, and only who runs again is asked for.
    .add_save_section(questions::section());
}

fn scripts_section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(OWNER, SCRIPTS).expect("valid key"),
        SCRIPTS_VERSION,
        |w: &World| w.get_resource::<GlobalScripts>().zip(w.get_resource::<Rpg>()).map(|(g, rpg)| Some(g.snapshot(rpg))),
        load_global_scripts,
    )
    .typed_step(1, scripts_v1_to_v2)
}

/// `mw/scripts` v1 → v2: the globals kept, no local instance (v1 saved none: they start fresh
/// as the region syncs). v1's value is `Option<GlobalsSnapshot>`, the type v2 still embeds:
/// a later change to `GlobalsSnapshot`'s shape freezes v1's copy here.
fn scripts_v1_to_v2(v1: Option<mw_rpg_bevy::dialogue::GlobalsSnapshot>) -> Option<ScriptsSave> {
    v1.map(|globals| ScriptsSave { globals, ..ScriptsSave::default() })
}

/// `mw/scripts` on load: the saved instances replace the live ones; a save without the section
/// (`None`, from before it) restarts the new game's start list.
fn load_global_scripts(world: &mut World, saved: Option<ScriptsSave>) {
    if !world.contains_resource::<GlobalScripts>() {
        return;
    }
    world.resource_scope(|world, mut scripts: Mut<GlobalScripts>| {
        let Some(mut rpg) = world.get_resource_mut::<Rpg>() else { return };
        match &saved {
            Some(snapshot) => scripts.load(snapshot, &mut rpg),
            None => scripts.restart(&mut rpg),
        }
    });
}

/// A copy of the live overlay with the resident items physics moved and the resident actors that
/// moved written in, as their deactivation would (save.md "One path for unload and save"): a crate
/// knocked over and still resident saves where it lies, a corpse where its ragdoll came to rest, a chair in someone's hands
/// on the floor below. Object states too: a use
/// is in the items at once and in the overlay a tick later.
fn snapshot_overlay(world: &World) -> Option<sf_world::PlacementOverlay> {
    let mut copy = world.get_resource::<WorldOverlay>()?.0.read().unwrap_or_else(PoisonError::into_inner).clone();
    sf_physics_bevy::stream::persist_moved_items(world, &mut copy);
    sf_interaction_bevy::furniture::persist_moved_furniture(world, &mut copy);
    mw_interaction_bevy::object_states::persist_object_states(world, &mut copy);
    mw_walkers_bevy::poses::persist_actor_poses(world, &mut copy);
    mw_rpg_bevy::stats::persist_actor_stats(world, &mut copy);
    Some(copy)
}

/// The loaded overlay replaces the live one. The resident cells respawn from it at the
/// travel's cut (`StartTravel::reload`, `Streaming::reload_resident`): taken items come back,
/// moved ones go back, removed ones stay out.
fn set_overlay(world: &mut World, overlay: sf_world::PlacementOverlay) {
    let Some(live) = world.get_resource::<WorldOverlay>() else { return };
    *live.0.write().unwrap_or_else(PoisonError::into_inner) = overlay;
}

/// Load is a full replace (save.md "Loading"): every menu and modal closes (dialogue,
/// journal, inventory, keybinds, message boxes), so the controls and the camera resume when
/// the fade ends (`dialogue.rs` pauses them only while a menu is open). The waiting message
/// boxes go too: their askers are the old game's.
fn close_menus(world: &mut World) {
    if let Some(mut stack) = world.get_resource_mut::<sf_ui_bevy::ScreenStackRes>() {
        stack.0.clear(sf_ui::Layer::Modal);
        stack.0.clear(sf_ui::Layer::Menu);
    }
    if let Some(mut boxes) = world.get_resource_mut::<sf_ui_bevy::MessageBoxes>() {
        boxes.clear();
    }
}

/// The player's gameplay body: the action state and the mover state.
fn player_body(world: &World) -> Option<sections::CharacterBody> {
    let mut q = world.try_query_filtered::<(Entity, &sf_action_bevy::ActionCharacter, &sf_action_bevy::ActionBody), With<PlayerBody>>()?;
    let (entity, character, body) = q.iter(world).next()?;
    Some(sections::CharacterBody { action: character.state.clone(), locomotion: body.resting(world.get(entity)) })
}

/// Where the player stands: the body's feet and facing, else the free camera's eye lowered to
/// feet height. `facing` is radians about +y with 0 = -z (`CharacterSave`).
fn player_pose(world: &World) -> Option<(Location, f32, ViewChoice)> {
    let worldspace = world.get_resource::<ActiveWorldspace>()?.0.clone()?;
    let view = world.try_query::<&PlayerCamera>().and_then(|mut q| q.iter(world).next().map(PlayerCamera::view)).unwrap_or_default();
    if let Some(body) = world.try_query_filtered::<(Entity, &sf_action_bevy::ActionBody), With<PlayerBody>>()
        .and_then(|mut q| q.iter(world).next().map(|(e, b)| b.resting(world.get(e))))
        .map(|loco| (loco.render_position(), loco.motion.yaw))
    {
        // Body yaw is `Look`'s (0 = +z).
        return Some((Location::new(worldspace, body.0), wrap(body.1 + std::f32::consts::PI), view));
    }
    let mut cams = world.try_query_filtered::<(&CellCoord, &Transform), With<DoorUser>>()?;
    let (cell, transform) = cams.iter(world).next()?;
    let eye = from_grid(cell, transform);
    let (yaw, _, _) = transform.rotation.to_euler(EulerRot::YXZ);
    Some((Location::new(worldspace, eye.offset(Vec3::NEG_Y * ARRIVAL_EYE_M)), wrap(yaw), view))
}

fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

/// The surface state for `sf/weather` (`None` without the weather plugin).
fn surface_save(world: &World) -> Option<sf_weather_bevy::sf_surface::SurfaceSave> {
    let book = &world.get_resource::<WeatherRecords>()?.0;
    Some(world.get_resource::<WorldSurface>()?.save(book))
}

/// Restores the surface state of `sf/weather` (`None`: a v1 save; it warms up from the weather).
fn restore_surface(world: &mut World, save: Option<&sf_weather_bevy::sf_surface::SurfaceSave>) {
    let Some(book) = world.get_resource::<WeatherRecords>().map(|r| r.0.clone()) else { return };
    if let Some(mut s) = world.get_resource_mut::<WorldSurface>() {
        s.restore(save, &book);
    }
}

/// The host character (one until co-op): saved whenever the RPG host runs, pose or not.
fn host_character(world: &World) -> Vec<sections::CharacterSave> {
    let Some(rpg) = world.get_resource::<Rpg>() else { return Vec::new() };
    let (location, facing, view) =
        player_pose(world).unwrap_or_else(|| (Location::new(WorldspaceId::new(""), WorldPos::default()), 0.0, ViewChoice::default()));
    let identity = world.get_resource::<PlayerIdentity>().cloned();
    let unread = world.get_resource::<UnreadPlayer>().and_then(|u| u.0.clone()).filter(|_| identity.is_none());
    let (name, blob) = unread.unwrap_or_else(|| {
        let name = identity.as_ref().map_or_else(|| "Player".to_owned(), |i| i.name.clone());
        let books_used = world.get_resource::<BooksUsed>().map(|b| b.0.clone()).unwrap_or_default();
        let bytes = sf_save_bevy::sf_save::encode(&PlayerExt { view, identity, books_used });
        (name, sections::VersionedBlob { version: PLAYER_EXT_VERSION, bytes })
    });
    let ext = BTreeMap::from([(OWNER.to_owned(), blob)]);
    vec![sections::CharacterSave {
        player: HOST_KEY,
        name,
        location,
        facing,
        body: player_body(world),
        rpg: rpg.state.pc.clone(),
        stats: mw_rpg_bevy::stats::player_sheet_save(world, HOST_KEY),
        effects: mw_rpg_bevy::effects::player_effects_save(world, HOST_KEY),
        ext,
    }]
}

/// The host's inventory (with the starting clothes when the save is from before they were in the
/// bag) and stats sheet back, and the player to the saved spot through the door fade.
fn restore_characters(world: &mut World, all: Vec<sections::CharacterSave>) {
    world.insert_resource(UnreadPlayer::default());
    let Some(host) = all.into_iter().find(|c| c.player == HOST_KEY) else { return };
    let ext = host.ext.get(OWNER);
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.state.pc = host.rpg;
        if ext.is_none_or(|b| b.version < 2) {
            info!("load: a save from before the starting clothes were in the bag: given once");
            rpg.give_starting_outfit();
        }
    }
    let saved = ext;
    let ext = saved.and_then(decode_player_ext);
    // Older ones hold no identity to keep, and their version would give the starting clothes at every load.
    if let (Some(blob), None) = (saved.filter(|b| b.version >= IDENTITY_SINCE), &ext) {
        world.insert_resource(UnreadPlayer(Some((host.name.clone(), blob.clone()))));
    }
    // Always, so the books of the character that was playing teach the loaded one again.
    set_books_used(world, ext.as_ref().map(|e| e.books_used.clone()).unwrap_or_default());
    // Before the sheet: stats and spells the save lacks come from who the player is. None saved: the `player` record.
    match ext.as_ref().and_then(|e| e.identity.clone()) {
        Some(identity) => world.insert_resource(identity),
        None => {
            world.remove_resource::<PlayerIdentity>();
        }
    }
    mw_rpg_bevy::stats::restore_player_sheet(world, HOST_KEY, host.stats.as_ref(), host.effects.as_ref());
    if host.location.worldspace.as_str().is_empty() {
        return;
    }
    let Some(cam) = world.try_query_filtered::<Entity, With<DoorUser>>().and_then(|mut q| q.iter(world).next()) else { return };
    if let (Some(ext), Some(mut camera)) = (ext, world.get_mut::<PlayerCamera>(cam))
        && camera.view() != ext.view
    {
        camera.set_view(ext.view);
    }
    let to = Location::new(host.location.worldspace, host.location.pos.offset(Vec3::Y * ARRIVAL_EYE_M));
    info!("load: player to {:.1?} in {}", to.pos.to_f64(), to.worldspace.as_str());
    if let Some(body) = host.body
        && let Some(mut restore) = world.get_resource_mut::<RestoreBody>()
    {
        restore.0 = Some((body.action, body.locomotion));
    }
    // Runs at the blackout's cut (`load_behind_fade`): the fade executes this travel in the same
    // frame, and `reload` respawns the resident cells from the loaded overlay (save.md "Loading").
    world.write_message(StartTravel { traveler: cam, to, rotation: Quat::from_rotation_y(host.facing), reload: true, party: false });
}

/// The app: the plugin with the user-data folder, the sections, keys, notices and the gate.
pub fn add(app: &mut App) {
    let root = save_root();
    info!("saves: {}", root.display());
    app.add_plugins(SfSavePlugin { config: SaveConfig { root, ..Default::default() } });
    if let Some(profile) = mw_boot_bevy::mods::profile_identity() {
        app.insert_resource(GameProfile(profile));
    } else {
        warn!("saves: no resolved mod profile; saves carry no content identity");
    }
    register(app);
    behind_fades(app);
    app.add_systems(Update, (keys, notices).chain().after(gate_fade));
    menu::add(app);
    capture::add(app);
    travel_autosave(app);
}

/// D2: a door or travel that is not a load's own move ([`sf_world_bevy::TravelArrived::reload`]
/// false) ends in an [`sf_save_bevy::AutosaveTrigger::Travel`] (its switch `save.autosave.on_travel`
/// decides; the gate holds it while dead or blocked, and a load drops it). The arrival carries its
/// travel's flag, so a door travel a blackout dropped leaves nothing behind for the load's arrival.
fn travel_autosave(app: &mut App) {
    // The rest plugin owns the message; registering it here too is idempotent, so the reader never depends on plugin order.
    app.add_message::<mw_rpg_bevy::rest::RestEnded>();
    app.add_systems(Update, (autosave_on_arrival, autosave_on_rest));
}

/// A rest or wait that passed ([`mw_rpg_bevy::rest::RestEnded`]) asks for an [`sf_save_bevy::AutosaveTrigger::Rest`]
/// (its switch `save.autosave.on_rest` decides). Not for one that somebody broke off: the last autosave would hold the
/// attack, with the good one gone. Not for a player who died meanwhile; a load drops the rest itself
/// ([`forget_rest`]).
fn autosave_on_rest(
    mut ended: MessageReader<mw_rpg_bevy::rest::RestEnded>,
    death: Option<Res<sf_death_bevy::PlayerDeath>>,
    mut out: MessageWriter<sf_save_bevy::AutosaveTrigger>,
) {
    if ended.read().filter(|e| e.plan.interrupt_at.is_none()).count() > 0 && !death.is_some_and(|d| d.is_dead()) {
        out.write(sf_save_bevy::AutosaveTrigger::Rest);
    }
}

/// What the last game asked of the sheets and spell books and no fixed tick carried out yet (the tick stands while a
/// screen is open): a brew's skill use, a paid spell. A load brings back what they were paid with, so they go too; the save's
/// own come back from it ([`waiting`]).
/// Bevy's `Messages::clear` moves the start of both buffers up to the message count, so no reader finds the old ones,
/// and one written afterwards still reaches it: the resets run before the sections, whose commands stay.
fn forget_commands(world: &mut World) {
    if let Some(mut stats) = world.get_resource_mut::<Messages<sf_stats_bevy::StatCommand>>() {
        stats.clear();
    }
    if let Some(mut effects) = world.get_resource_mut::<Messages<sf_effects_bevy::EffectCommand>>() {
        effects.clear();
    }
    // A press or a blow of the last game, for its casting clocks and its triggers.
    if let Some(mut casts) = world.get_resource_mut::<Messages<sf_effects_bevy::CastCommand>>() {
        casts.clear();
    }
    if let Some(mut facts) = world.get_resource_mut::<Messages<sf_effects_bevy::TriggerFactMessage>>() {
        facts.clear();
    }
}

/// A rest still waiting for its cut, or just over, belongs to the world a load replaces or the main menu ends.
pub fn forget_rest(world: &mut World) {
    if let Some(mut pending) = world.get_resource_mut::<mw_rpg_bevy::rest::RestPending>() {
        pending.0 = None;
    }
    if let Some(mut ended) = world.get_resource_mut::<Messages<mw_rpg_bevy::rest::RestEnded>>() {
        ended.clear();
    }
}

fn autosave_on_arrival(mut arrived: MessageReader<sf_world_bevy::TravelArrived>, mut out: MessageWriter<sf_save_bevy::AutosaveTrigger>) {
    for _ in arrived.read().filter(|a| !a.reload) {
        out.write(sf_save_bevy::AutosaveTrigger::Travel);
    }
}

/// A decoded load applies at a fade's cut (save.md "Loading" step 4): the save runner starts a
/// blackout (queued behind a door fade if one runs), whose cut hook applies the load; the
/// character section's `StartTravel { reload }` then moves the player and reloads the resident
/// cells in that same frame.
fn load_behind_fade(app: &mut App) {
    app.insert_resource(LoadTransition {
        begin: Some(Arc::new(|world: &mut World| {
            world.write_message(StartBlackout);
        })),
    });
    app.world_mut().get_resource_or_init::<FadeCutHooks>().add(|world| {
        sf_save_bevy::apply_pending_load(world);
    });
}

/// `<user data>` (the mods user folder), else `./userdata`.
fn save_root() -> PathBuf {
    mw_boot_bevy::mods::user_data().unwrap_or_else(|| PathBuf::from("userdata"))
}

/// Loads apply at a fade's cut, and no save is taken while the player is between places or in one that is not there.
pub fn behind_fades(app: &mut App) {
    load_behind_fade(app);
    // Before the trips advance: the frame a trip ends in is still blocked. The place is judged on what streaming found
    // this frame, before the frame's end takes a save.
    app.add_systems(Update, (gate_fade.before(TravelSystems), gate_place.after(StreamingSystems::Drive)));
}

/// The [`SaveGate`] refusal while the active place cannot be had.
const NO_PLACE: &str = "the place is not in the loaded content";
/// The [`SaveGate`] blocker until streaming knows whether the active place is there (the fade can give up before a slow disk answers).
const PLACE_UNKNOWN: &str = "the place is being looked up";
/// The [`SaveGate`] blocker while a door or a trip led into such a place and the player is being brought back: a save waits, so that quitting
/// meanwhile still keeps what was played.
const COMING_BACK: &str = "the player is being brought back";

/// No save of any kind in a place the content does not have (BG-561): the player falls there, and quick, timed and exit
/// saves of the fall would push the good ones out.
fn gate_place(
    streaming: Option<Res<Streaming>>,
    active: Option<Res<ActiveWorldspace>>,
    spot: Option<Res<mw_player_bevy::ArrivalSpot>>,
    fade: Option<Res<FadeTransition>>,
    mut gate: ResMut<SaveGate>,
    mut held: Local<Option<&'static str>>,
) {
    let now = streaming.zip(active).and_then(|(s, a)| {
        let ws = a.0.as_ref()?;
        if s.is_unavailable(ws) {
            let back = spot.is_some_and(|s| s.has_way_back()) || fade.is_some_and(|f| f.travel_ahead());
            Some(if back { COMING_BACK } else { NO_PLACE })
        } else {
            (!s.has_directory(ws)).then_some(PLACE_UNKNOWN)
        }
    });
    if now == *held {
        return;
    }
    *held = now;
    gate.allow(NO_PLACE);
    gate.unblock(PLACE_UNKNOWN);
    gate.unblock(COMING_BACK);
    match now {
        Some(NO_PLACE) => gate.refuse(NO_PLACE),
        Some(wait) => gate.block(wait),
        None => {}
    }
}

/// No saving while a fade runs or a trip is bought (a save in between would hold a fare without its journey).
fn gate_fade(fade: Option<Res<FadeTransition>>, trips: Option<Res<ActiveTrips>>, mut gate: ResMut<SaveGate>) {
    let active = fade.is_some_and(|f| f.is_active()) || trips.is_some_and(|t| !t.is_empty());
    if active != gate.blockers().any(|b| b == FADE_BLOCKER) {
        if active {
            gate.block(FADE_BLOCKER);
        } else {
            gate.unblock(FADE_BLOCKER);
        }
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn keys(
    save_keys: Query<&ActionEvents, With<Action<QuickSaveAction>>>,
    load_keys: Query<&ActionEvents, With<Action<QuickLoadAction>>>,
    fade: Option<Res<FadeTransition>>,
    session: Res<SaveSession>,
    localizer: Option<Res<sf_ui_bevy::UiLocalizer>>,
    mut saves: MessageWriter<SaveRequest>,
    mut loads: MessageWriter<LoadRequest>,
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {

    if started(&save_keys) {
        saves.write(SaveRequest::quick());
    }
    if !started(&load_keys) {
        return;
    }
    if fade.is_some_and(|f| f.is_active()) {
        notice(toasts.as_deref_mut(), &menu::tr(localizer.as_ref().map(|l| &l.0), "saves-cant-load", &[]));
        return;
    }
    // A fresh run: the newest quicksave of any world.
    let quick = Some(SaveReason::Quick);
    loads.write(LoadRequest(if session.world_id == 0 { LoadSource::Newest(quick) } else { LoadSource::Latest(quick) }));
}

/// There is a save of any world, readable or not, or the backup of one: by the files' names, none is opened.
pub fn any_save(storage: &SaveStorage, config: &SaveConfig) -> bool {
    let fs = &*storage.0;
    let is_save = |file: &PathBuf| {
        let backup = file.extension().is_some_and(|e| e == "bak");
        let save = if backup { file.with_extension("") } else { file.clone() };
        parse_file_name(&save).is_some()
    };
    list_worlds(fs, &config.root, config.mode).iter().any(|(_, dir)| fs.list(dir.dir()).unwrap_or_default().iter().any(is_save))
}

/// `A` started this frame.
fn started<A: InputAction>(actions: &Query<&ActionEvents, With<Action<A>>>) -> bool {
    actions.iter().any(|e| e.contains(ActionEvents::START))
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn notices(
    mut saved: MessageReader<SaveDone>,
    (mut asked, mut loaded): (MessageReader<LoadRequest>, MessageReader<LoadDone>),
    mut quick: Local<bool>,
    unread: Option<Res<UnreadPlayer>>,
    localizer: Option<Res<sf_ui_bevy::UiLocalizer>>,
    calendar: Option<Res<sf_calendar::CalendarView>>,
    mut toasts: Option<ResMut<sf_ui_bevy::Toasts>>,
) {
    let l = localizer.as_ref().map(|l| &l.0);
    for done in saved.read() {
        match &done.0 {
            Ok(r) => {
                info!("saved {} ({} B, {} sections)", r.path.display(), r.bytes, r.sections);
                match r.reason {
                    SaveReason::Quick => notice(toasts.as_deref_mut(), &menu::tr(l, "saves-done-quick", &[])),
                    SaveReason::Manual => notice(toasts.as_deref_mut(), &menu::tr(l, "saves-done", &[])),
                    _ => {}
                }
            }
            Err(e) => notice(toasts.as_deref_mut(), &menu::tr(l, "saves-failed", &[("error", e.to_string().into())])),
        }
    }
    if let Some(LoadRequest(source)) = asked.read().last() {
        *quick = matches!(source, LoadSource::Latest(Some(SaveReason::Quick)) | LoadSource::Newest(Some(SaveReason::Quick)));
    }
    for done in loaded.read() {
        match &done.0 {
            Ok(r) => {
                info!("loaded {} (prepare {:?}, apply {:?})", r.path.display(), r.prepare, r.apply);
                let told = menu::fell_back(l, calendar.as_deref(), &r.passed_over, &r.meta);
                notice(toasts.as_deref_mut(), &told.unwrap_or_else(|| menu::tr(l, "saves-loaded", &[])));
                if unread.as_ref().is_some_and(|u| u.0.is_some()) {
                    let text = localizer.as_ref().map_or_else(|| UNREAD_TEXT.to_owned(), |l| l.0.format(UNREAD_TEXT, None).into_owned());
                    notice(toasts.as_deref_mut(), &text);
                }
            }
            Err(e) => notice(toasts.as_deref_mut(), &menu::load_failed(l, calendar.as_deref(), e, *quick)),
        }
    }
}

/// Told once, at a load whose player cannot be read ([`UnreadPlayer`]).
const UNREAD_TEXT: &str = "load-player-unread";

fn notice(toasts: Option<&mut sf_ui_bevy::Toasts>, text: &str) {
    info!("saves: {text}");
    if let Some(t) = toasts {
        t.push(text);
    }
}

#[cfg(test)]
mod tests {
    //! Save, fresh state, load on real data (skips without a Morrowind install).

    mod classes;
    mod commands;
    mod repairs;
    mod spells;

    use bevy_ecs::message::Messages;
    use sf_save_bevy::sf_save::SaveMode;
    use mw_install::MorrowindInstall;
    use mw_rpg_bevy::dialogue::{LocalKey, RegionCell};
    use mw_rpg::NoSheets;
    use sf_rpg::PlayerId;
    use sf_rpg_ui::DialogueRequest;
    use sf_world::PlacementId;
    use sf_coords::WorldTransform;

    use super::*;

    const FARGOTH: ActorKey = ActorKey(0xF00 << 64 | 1);
    const BARREL: ActorKey = ActorKey(0xF00 << 64 | 7);
    const TAKEN: PlacementId = PlacementId(0xF00 << 64 | 9);

    fn app(root: PathBuf, rpg: Rpg) -> App {
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root, background: false, ..Default::default() } });
        register(&mut app);
        app.insert_resource(rpg).insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        app
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("bw-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    /// The registration alone (no install): sections over whatever resources the test inserts.
    fn bare_app(root: PathBuf) -> App {
        let mut app = App::new();
        app.add_plugins(SfSavePlugin { config: SaveConfig { root, background: false, ..Default::default() } });
        register(&mut app);
        app
    }

    fn save(app: &mut App) {
        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        let saved: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
        saved[0].0.as_ref().expect("saved");
    }

    fn load(app: &mut App) {
        app.world_mut().write_message(LoadRequest::latest(Some(SaveReason::Quick)));
        app.update();
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        loaded[0].0.as_ref().expect("loaded");
    }

    /// A load over a game that asks something leaves no box: the queue goes with the Modal layer, or the box stays
    /// drawn without keyboard and pad (`sf_ui_bevy`, `clearing_takes_the_box_off_the_screen`).
    #[test]
    fn a_load_leaves_no_message_box() {
        let root = temp_root("boxes");
        let mut app = bare_app(root.clone());
        app.insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        app.init_resource::<sf_ui_bevy::MessageBoxes>();
        save(&mut app);
        let shown = |app: &App| app.world().resource::<sf_ui_bevy::MessageBoxes>().0.version();
        let mut boxes = app.world_mut().resource_mut::<sf_ui_bevy::MessageBoxes>();
        for text in ["Pull it?", "Take it?"] {
            boxes.show(text, vec!["Yes".into(), "No".into()], &sf_ui_bevy::MessageBoxConfig::default());
        }
        let up = shown(&app);
        load(&mut app);
        assert!(app.world().resource::<sf_ui_bevy::MessageBoxes>().0.is_empty());
        assert_ne!(shown(&app), up, "so the drawn one goes");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// F9 in the running game with the newest quicksave damaged: the one before it is loaded and the player is told.
    #[test]
    fn quickload_goes_past_a_damaged_quicksave_and_says_so() {
        let root = temp_root("quickload-damaged");
        let mut app = bare_app(root.clone());
        app.init_resource::<GameClock>().init_resource::<sf_ui_bevy::Toasts>().add_systems(Update, (keys, notices).chain());
        app.world_mut().resource_mut::<GameClock>().now = sf_sky_bevy::GameInstant(1000);
        save(&mut app);
        let good = app.world().resource::<SaveSession>().last_path.clone().unwrap();
        app.world_mut().resource_mut::<GameClock>().now = sf_sky_bevy::GameInstant(2000);
        save(&mut app);
        let newest = app.world().resource::<SaveSession>().last_path.clone().unwrap();
        let mut bytes = std::fs::read(&newest).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&newest, bytes).unwrap();

        let key = app.world_mut().spawn((Action::<QuickLoadAction>::new(), ActionEvents::START)).id();
        app.update();
        app.world_mut().despawn(key);
        app.update();
        let done: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        assert_eq!(done.len(), 1);
        let report = done[0].0.as_ref().expect("the good one loads");
        assert_eq!((&report.path, report.passed_over.len(), report.passed_over[0].path == newest), (&good, 1, true));
        assert_eq!(app.world().resource::<GameClock>().now, sf_sky_bevy::GameInstant(1000));
        let told: Vec<_> = app.world().resource::<sf_ui_bevy::Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
        assert!(told.iter().any(|t| t == "saves-fell-back-damaged"), "{told:?}");
        assert!(newest.is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Saved, not saved and loaded are said with the game's strings: a made-up language here, and the builtin file has the lines.
    #[test]
    fn a_save_and_a_load_are_told_in_the_games_words() {
        use sf_ui::{L10nSource, LanguageIdentifier, Localizer};
        const LINES: &str = "saves-done-quick = zo quick\nsaves-done = zo done\nsaves-loaded = zo loaded\nsaves-failed = zo failed { $error }\n";
        let builtin = mw_controls_bevy::strings();
        for key in LINES.lines().filter_map(|l| l.split(' ').next()) {
            assert!(builtin.0.has(key), "bevyrrowind.ftl has no line {key}");
        }
        let locale: LanguageIdentifier = "en".parse().unwrap();
        let source = L10nSource { mod_id: "made-up".into(), locale: locale.clone(), path: String::new(), text: LINES.into() };
        let root = temp_root("told");
        let mut app = bare_app(root.clone());
        app.init_resource::<GameClock>()
            .init_resource::<sf_ui_bevy::Toasts>()
            .insert_resource(sf_ui_bevy::UiLocalizer(Localizer::build(&[locale], &[source], false).0))
            .add_systems(Update, notices);
        let told = |app: &mut App| {
            app.update();
            app.update();
            let toasts = std::mem::take(&mut *app.world_mut().resource_mut::<sf_ui_bevy::Toasts>());
            toasts.queue().visible().iter().map(|t| t.text.clone()).collect::<Vec<_>>()
        };
        app.world_mut().write_message(SaveRequest::quick());
        assert_eq!(told(&mut app), ["zo quick"]);
        app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
        assert_eq!(told(&mut app), ["zo done"]);
        app.world_mut().write_message(LoadRequest::latest(Some(SaveReason::Quick)));
        assert_eq!(told(&mut app), ["zo loaded"]);
        app.world_mut().resource_mut::<SaveGate>().refuse("why");
        app.world_mut().write_message(SaveRequest::quick());
        let failed = told(&mut app);
        assert!(failed.len() == 1 && failed[0].starts_with("zo failed ") && failed[0].contains("why"), "{failed:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What is missing is what was asked for: no quicksave though a manual save is there, and no save at all though every
    /// damaged one is a quicksave.
    #[test]
    fn a_failed_load_names_what_was_asked_for() {
        let root = temp_root("asked");
        let mut app = bare_app(root.clone());
        app.init_resource::<GameClock>().init_resource::<sf_ui_bevy::Toasts>().add_systems(Update, notices);
        save(&mut app);
        let quick = app.world().resource::<SaveSession>().last_path.clone().unwrap();
        let manual = quick.with_file_name("000001-manual.sfsave");
        let mut told = |source: LoadSource| {
            app.insert_resource(sf_ui_bevy::Toasts::default());
            app.world_mut().write_message(LoadRequest(source));
            app.update();
            app.update();
            let toasts = app.world().resource::<sf_ui_bevy::Toasts>();
            toasts.queue().visible().iter().map(|t| t.text.clone()).collect::<Vec<_>>()
        };
        let quicksave = Some(SaveReason::Quick);
        std::fs::write(&quick, b"not a save").unwrap();
        assert_eq!(told(LoadSource::Latest(quicksave)), ["saves-no-quick-loads"]);
        assert_eq!(told(LoadSource::Latest(None)), ["saves-none-loads"]);
        std::fs::rename(&quick, &manual).unwrap();
        assert_eq!(told(LoadSource::Latest(quicksave)), ["saves-no-quick"]);
        std::fs::remove_file(&manual).unwrap();
        assert_eq!(told(LoadSource::Latest(None)), ["saves-none"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// D2: a door travel arrival asks for an autosave; a load's own move (`reload`) does not, even right
    /// after a door travel that a blackout's cut dropped (it never arrived).
    #[test]
    fn a_door_travel_arrival_asks_for_an_autosave_but_a_load_does_not() {
        use sf_save_bevy::AutosaveTrigger;
        use sf_world_bevy::TravelArrived;
        let mut app = App::new();
        app.add_message::<StartTravel>().add_message::<TravelArrived>().add_message::<AutosaveTrigger>();
        travel_autosave(&mut app);
        let camera = app.world_mut().spawn_empty().id();
        let to = Location::new(mw_world::ids::exterior(), WorldPos::ORIGIN);
        let go = |app: &mut App, reload: bool| {
            app.world_mut().write_message(StartTravel { traveler: camera, to: to.clone(), rotation: Quat::IDENTITY, reload, party: false });
        };
        let arrive = |app: &mut App, reload: bool| {
            app.world_mut().write_message(TravelArrived { traveler: camera, to: to.clone(), rotation: Quat::IDENTITY, reload });
        };
        let triggers = |app: &mut App| app.world_mut().resource_mut::<Messages<AutosaveTrigger>>().drain().collect::<Vec<_>>();
        go(&mut app, true);
        arrive(&mut app, true);
        app.update();
        assert!(triggers(&mut app).is_empty(), "a load's move");
        go(&mut app, false);
        app.update();
        assert!(triggers(&mut app).is_empty(), "not yet there");
        arrive(&mut app, false);
        app.update();
        assert_eq!(triggers(&mut app), [AutosaveTrigger::Travel]);
        // A door travel dropped at a blackout's cut, then the load's own arrival: no autosave.
        go(&mut app, false);
        app.update();
        go(&mut app, true);
        arrive(&mut app, true);
        app.update();
        assert!(triggers(&mut app).is_empty(), "the load's arrival after a dropped door travel");
    }

    /// A finished rest asks for a rest autosave.
    #[test]
    fn a_rest_that_passed_asks_for_an_autosave() {
        use mw_rpg_bevy::rest::RestEnded;
        use sf_rpg::rest::{RestKind, RestPlan};
        use sf_save_bevy::AutosaveTrigger;
        let mut app = App::new();
        app.add_message::<RestEnded>().add_message::<AutosaveTrigger>().add_message::<sf_world_bevy::TravelArrived>();
        travel_autosave(&mut app);
        app.update();
        assert!(app.world_mut().resource_mut::<Messages<AutosaveTrigger>>().drain().next().is_none());
        app.world_mut().write_message(RestEnded { plan: RestPlan::new(8, RestKind::Sleep, 24) });
        app.update();
        let got: Vec<_> = app.world_mut().resource_mut::<Messages<AutosaveTrigger>>().drain().collect();
        assert_eq!(got, [AutosaveTrigger::Rest]);
    }

    /// Broken off by a visitor: the save from before stays the last one.
    #[test]
    fn a_rest_that_was_broken_off_asks_for_no_autosave() {
        use mw_rpg_bevy::rest::RestEnded;
        use sf_rpg::rest::{RestKind, RestPlan};
        use sf_save_bevy::AutosaveTrigger;
        let mut app = App::new();
        app.add_message::<AutosaveTrigger>().add_message::<sf_world_bevy::TravelArrived>();
        travel_autosave(&mut app);
        let plan = RestPlan { interrupt_at: Some(3), ..RestPlan::new(8, RestKind::Sleep, 24) };
        app.world_mut().write_message(RestEnded { plan });
        app.update();
        assert!(app.world_mut().resource_mut::<Messages<AutosaveTrigger>>().drain().next().is_none());
    }

    /// Dead when the rest ends: nothing to autosave.
    #[test]
    fn a_rest_the_player_died_in_asks_for_no_autosave() {
        use mw_rpg_bevy::rest::RestEnded;
        use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
        use sf_death_bevy::{DeathCycle, PlayerDeath, SfDeathPlugin};
        use sf_rpg::rest::{RestKind, RestPlan};
        use sf_save_bevy::AutosaveTrigger;
        let mut app = App::new();
        app.add_plugins(SfDeathPlugin).init_resource::<bevy_time::Time>();
        app.add_message::<AutosaveTrigger>().add_message::<sf_world_bevy::TravelArrived>();
        travel_autosave(&mut app);
        let fighter = Fighter {
            id: sf_action::CharacterId(1),
            moveset: sf_action::MovesetKey::of("test"),
            vitals: Vitals { health: Pool { cur: 0.0, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
            weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
            hurt: HurtShape::from_capsule(0.3, 1.8),
            offense: Offense { attack: 10.0 },
            defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
            hostile: false,
            min_tier: Tier::Small,
            poise: PoiseSpec::default(),
        };
        let who = app.world_mut().spawn((sf_combat_bevy::Combatant::new(fighter), DeathCycle)).id();
        app.world_mut().write_message(sf_combat_bevy::CombatantDied { who, killer: None });
        app.update();
        assert!(app.world().resource::<PlayerDeath>().is_dead());
        app.world_mut().write_message(RestEnded { plan: RestPlan::new(8, RestKind::Sleep, 24) });
        app.update();
        assert!(app.world_mut().resource_mut::<Messages<AutosaveTrigger>>().drain().next().is_none());
    }

    /// A finished rest writes one autosave; one that ends, or still waits for its cut, while a load runs writes none.
    #[test]
    fn a_rest_autosaves_once_and_a_load_drops_it() {
        use mw_rpg_bevy::rest::{RestEnded, RestPending};
        use sf_rpg::rest::{RestKind, RestPlan};
        use sf_save_bevy::sf_save::SaveReason;
        use sf_save_bevy::{LoadDone, LoadRequest, SaveDone, SaveRequest};
        let root = temp_root("rest-autosave");
        let mut app = bare_app(root.clone());
        app.insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        app.add_message::<sf_world_bevy::TravelArrived>();
        travel_autosave(&mut app);
        let plan = RestPlan::new(8, RestKind::Sleep, 24);
        let reasons = |app: &mut App| {
            // The trigger is read the frame after the rest; a message lives two frames.
            app.update();
            app.update();
            let done = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect::<Vec<_>>();
            done.into_iter().map(|d| d.0.expect("saved").reason).collect::<Vec<_>>()
        };
        app.world_mut().write_message(SaveRequest::quick());
        assert_eq!(reasons(&mut app), [SaveReason::Quick]);
        app.world_mut().write_message(RestEnded { plan });
        assert_eq!(reasons(&mut app), [SaveReason::Auto]);
        app.insert_resource(RestPending(Some(plan)));
        app.world_mut().write_message(RestEnded { plan });
        app.world_mut().write_message(LoadRequest::latest(Some(SaveReason::Quick)));
        assert_eq!(reasons(&mut app), []);
        assert!(app.world_mut().resource_mut::<Messages<LoadDone>>().drain().any(|d| d.0.is_ok()));
        assert_eq!(app.world().resource::<RestPending>().0, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_save_carries_the_game_profile_identity() {
        let root = temp_root("identity");
        let mut app = bare_app(root.clone());
        let profile = ProfileIdentity {
            profile: "default".to_owned(),
            load_order: vec![
                mw_boot_bevy::mods::ModIdentity { id: "mw".to_owned(), version: "0.1.0".to_owned(), manifest_hash: [1; 32] },
                mw_boot_bevy::mods::ModIdentity { id: "morrowind-data".to_owned(), version: "1.6.1820".to_owned(), manifest_hash: [2; 32] },
            ],
            fingerprint: [7; 32],
        };
        app.insert_resource(GameProfile(profile));
        save(&mut app);

        let storage = app.world().resource::<SaveStorage>().0.clone();
        let (_, dir) = list_worlds(&*storage, &root, SaveMode::Single).into_iter().next().expect("one world");
        let entry = dir.latest(&*storage, None).expect("a save");
        let meta = entry.meta.as_ref().expect("readable meta");
        assert_eq!(meta.content_id, mw_boot_bevy::mods::CONTENT_ID);
        assert_eq!(meta.profile, "default");
        assert_eq!(meta.load_order.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["mw", "morrowind-data"]);
        assert_eq!(meta.load_order[1].manifest_hash, [2; 32]);
        assert_eq!(meta.profile_fingerprint, [7; 32]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `sf/services` through the game's registration (no install): a save without purses writes
    /// no section, and loading it (like a save from before the section) leaves no purses; a
    /// placement-id merchant's purse round-trips, an entity-bits key is left out.
    #[test]
    fn merchant_purses_round_trip_and_a_save_without_them_loads_empty() {
        use sf_rpg::GameTime;
        use sf_rpg::service::Purse;

        let root = temp_root("services");
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let mut app = app(root.clone(), Rpg::new(Arc::new(db)).unwrap());
        let purse = Purse { gold: 137, last_restock: GameTime { day: 2, minute: 615 } };
        let spawned = ActorKey(42);
        let set_purses = |app: &mut App| {
            let mut rpg = app.world_mut().resource_mut::<Rpg>();
            rpg.services.purses.insert(FARGOTH, purse);
            rpg.services.purses.insert(spawned, purse);
        };

        save(&mut app);
        set_purses(&mut app);
        load(&mut app);
        assert_eq!(app.world().resource::<Rpg>().services, WorldServices::default(), "no section: no purses");

        set_purses(&mut app);
        save(&mut app);
        app.world_mut().resource_mut::<Rpg>().services = WorldServices::default();
        load(&mut app);
        let loaded = &app.world().resource::<Rpg>().services;
        assert_eq!(loaded.purses.iter().map(|(k, p)| (*k, *p)).collect::<Vec<_>>(), [(FARGOTH, purse)]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// INV-6b: a save from before the starting clothes were in the bag (a v1 `mw` blob, or none) gets
    /// them once, worn where the slot is free, what is worn kept; the next save carries the mark, so
    /// the second load adds nothing. Loading writes no file.
    #[test]
    fn an_old_save_gets_the_starting_clothes_once_and_keeps_what_is_worn() {
        use tes3::esp::{Armor, ArmorData, ArmorType, Clothing, ClothingData, ClothingType, Npc};

        let root = temp_root("outfit");
        let id = RecordId::new;
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (item, clothing_type) in [("shirt", ClothingType::Shirt), ("pants", ClothingType::Pants), ("shoes", ClothingType::Shoes)] {
            let data = ClothingData { clothing_type, ..Default::default() };
            db.define(src, id(item), Clothing { id: item.into(), data, ..Default::default() }).unwrap();
        }
        let data = ArmorData { armor_type: ArmorType::Boots, ..Default::default() };
        db.define(src, id("boots"), Armor { id: "boots".into(), data, ..Default::default() }).unwrap();
        let inventory = ["shirt", "pants", "shoes"].map(|i| (1, tes3::esp::FixedString(i.into()))).to_vec();
        db.define(src, id("player"), Npc { id: "player".into(), inventory, ..Default::default() }).unwrap();
        let mut app = app(root.clone(), Rpg::new(Arc::new(db)).unwrap());
        let worn = |app: &App| {
            let pc = &app.world().resource::<Rpg>().state.pc;
            mw_rpg::worn_items(&pc.loadout).iter().map(|i| i.as_str().to_owned()).collect::<Vec<_>>()
        };
        let bag = |app: &App| {
            let pc = &app.world().resource::<Rpg>().state.pc;
            let mut all: Vec<_> = pc.loadout.inventory().stacks().iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect();
            all.sort();
            all
        };
        let one = |items: &[&str]| items.iter().map(|i| ((*i).to_owned(), 1)).collect::<Vec<_>>();

        // The old save: boots on, no clothes anywhere.
        {
            let mut rpg = app.world_mut().resource_mut::<Rpg>();
            let rules = mw_rpg::MwEquipRules::from_records(rpg.records());
            let boots = rpg.state.pc.loadout.add(id("boots"), 1, sf_rpg::Attrs::default()).unwrap();
            rules.equip(&mut rpg.state.pc.loadout, boots).unwrap();
        }
        let mut old = host_character(app.world());
        old[0].ext.get_mut(OWNER).unwrap().version = 1;
        let mut older = old.clone();
        older[0].ext.clear();
        for save in [older, old] {
            restore_characters(app.world_mut(), save);
            assert_eq!(worn(&app), ["boots", "shirt", "pants"], "the boots stay on");
            assert_eq!(bag(&app), one(&["boots", "pants", "shirt", "shoes"]), "the shoes are in the bag");
        }

        let files = |root: &PathBuf| {
            let mut dirs = vec![root.clone()];
            let mut all = BTreeMap::new();
            while let Some(dir) = dirs.pop() {
                for e in std::fs::read_dir(dir).unwrap() {
                    let path = e.unwrap().path();
                    if path.is_dir() { dirs.push(path) } else { drop(all.insert(path.clone(), std::fs::read(&path).unwrap())) }
                }
            }
            all
        };
        save(&mut app);
        let written = files(&root);
        assert!(!written.is_empty());
        app.world_mut().resource_mut::<Rpg>().state = RpgState::default();
        load(&mut app);
        assert_eq!((worn(&app), bag(&app)), (vec!["boots".into(), "shirt".into(), "pants".into()], one(&["boots", "pants", "shirt", "shoes"])));
        assert_eq!(files(&root), written, "loading writes nothing");

        // Undressed on purpose, then saved: stays undressed.
        let slots: Vec<_> = app.world().resource::<Rpg>().state.pc.loadout.equipped().map(|(s, _)| s).collect();
        for slot in slots {
            app.world_mut().resource_mut::<Rpg>().state.pc.loadout.unequip(slot);
        }
        save(&mut app);
        load(&mut app);
        assert_eq!(worn(&app), Vec::<String>::new());
        assert_eq!(bag(&app), one(&["boots", "pants", "shirt", "shoes"]));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The writer of version 1: the same bytes, the mark 1.
    fn host_character_v1(world: &World) -> Vec<sections::CharacterSave> {
        let mut all = host_character(world);
        for c in &mut all {
            c.ext.get_mut(OWNER).unwrap().version = 1;
        }
        all
    }

    /// INV-6b, the real file: a save written the way version 1 wrote it (the `mw` blob marked 1, the
    /// bytes of `PlayerExt` as they were) is loaded through the game's registration. The clothes are
    /// given once; the worn boots stay; the save written after carries the mark, and a second load
    /// adds nothing.
    #[test]
    fn a_version_1_save_file_gets_the_clothes_once_through_the_real_load() {
        use tes3::esp::{Armor, ArmorData, ArmorType, Clothing, ClothingData, ClothingType, Npc};

        let root = temp_root("outfit-file");
        let id = RecordId::new;
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (item, clothing_type) in [("shirt", ClothingType::Shirt), ("pants", ClothingType::Pants), ("shoes", ClothingType::Shoes)] {
            let data = ClothingData { clothing_type, ..Default::default() };
            db.define(src, id(item), Clothing { id: item.into(), data, ..Default::default() }).unwrap();
        }
        let data = ArmorData { armor_type: ArmorType::Boots, ..Default::default() };
        db.define(src, id("boots"), Armor { id: "boots".into(), data, ..Default::default() }).unwrap();
        let inventory = ["shirt", "pants", "shoes"].map(|i| (1, tes3::esp::FixedString(i.into()))).to_vec();
        db.define(src, id("player"), Npc { id: "player".into(), inventory, ..Default::default() }).unwrap();
        let db = Arc::new(db);
        let mut writer = App::new();
        writer.add_plugins(SfSavePlugin { config: SaveConfig { root: root.clone(), background: false, ..Default::default() } });
        writer.add_save_section(sections::characters(host_character_v1, restore_characters));
        writer.insert_resource(Rpg::new(db.clone()).unwrap()).insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        {
            let mut rpg = writer.world_mut().resource_mut::<Rpg>();
            let rules = mw_rpg::MwEquipRules::from_records(rpg.records());
            let boots = rpg.state.pc.loadout.add(id("boots"), 1, sf_rpg::Attrs::default()).unwrap();
            rules.equip(&mut rpg.state.pc.loadout, boots).unwrap();
        }
        writer.world_mut().write_message(SaveRequest::quick());
        writer.update();
        let v1_file = writer.world_mut().resource_mut::<Messages<SaveDone>>().drain().next().unwrap().0.expect("saved").path;
        drop(writer);

        let mut app = app(root.clone(), Rpg::new(db).unwrap());
        let worn = |app: &App| {
            let pc = &app.world().resource::<Rpg>().state.pc;
            mw_rpg::worn_items(&pc.loadout).iter().map(|i| i.as_str().to_owned()).collect::<Vec<_>>()
        };
        let bag = |app: &App| {
            let pc = &app.world().resource::<Rpg>().state.pc;
            let mut all: Vec<_> = pc.loadout.inventory().stacks().iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect();
            all.sort();
            all
        };
        let all = ["boots", "pants", "shirt", "shoes"].map(|i| (i.to_owned(), 1)).to_vec();
        app.world_mut().write_message(LoadRequest::path(v1_file));
        app.update();
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        loaded[0].0.as_ref().expect("the version 1 file loads");
        assert_eq!(worn(&app), ["boots", "shirt", "pants"], "the boots stay, the clothes go on");
        assert_eq!(bag(&app), all);
        save(&mut app);
        app.world_mut().resource_mut::<Rpg>().state = RpgState::default();
        load(&mut app);
        assert_eq!((worn(&app), bag(&app)), (vec!["boots".into(), "shirt".into(), "pants".into()], all.clone()), "nothing is added twice");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A save from before identities: the `mw` blob at version 2, its bytes without one.
    fn host_character_v2(world: &World) -> Vec<sections::CharacterSave> {
        let mut all = host_character(world);
        for c in &mut all {
            let bytes = sf_save_bevy::sf_save::encode(&PlayerExtV2 { view: ViewChoice::default() });
            c.ext.insert(OWNER.to_owned(), sections::VersionedBlob { version: 2, bytes });
        }
        all
    }

    /// Who the player is comes back with the save; a save without it loads as the `player` record, its sheet as
    /// saved, never the identity of the game it is loaded into.
    #[test]
    fn who_the_player_is_is_saved_and_an_older_save_has_nobody() {
        let root = temp_root("identity");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let look = |id: &str| Some(RecordId::new(id));
        let who = PlayerIdentity { name: "Made Up".into(), female: true, head: look("long face"), hair: look("red braid"), shape: sf_character::ShapeWeights(vec![("jaw width".into(), -0.5), ("height".into(), 1.25)]), ..PlayerIdentity::default() };
        let mut new = app(root.clone(), Rpg::new(db.clone()).unwrap());
        new.world_mut().insert_resource(who.clone());
        save(&mut new);
        new.world_mut().remove_resource::<PlayerIdentity>();
        load(&mut new);
        assert_eq!(new.world().get_resource::<PlayerIdentity>(), Some(&who));
        assert_eq!(host_character(new.world())[0].name, "Made Up");

        let mut writer = App::new();
        writer.add_plugins(SfSavePlugin { config: SaveConfig { root: root.clone(), background: false, ..Default::default() } });
        writer.add_save_section(sections::characters(host_character_v2, restore_characters));
        writer.insert_resource(Rpg::new(db).unwrap()).insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        writer.world_mut().write_message(SaveRequest::quick());
        writer.update();
        let old = writer.world_mut().resource_mut::<Messages<SaveDone>>().drain().next().unwrap().0.expect("saved").path;
        new.world_mut().write_message(LoadRequest::path(old));
        new.update();
        let done: Vec<_> = new.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        done[0].0.as_ref().expect("the older file loads");
        assert_eq!(new.world().get_resource::<PlayerIdentity>(), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The `mw` blob as version 4 wrote it, byte for byte: version 3's, then the books that taught the player.
    const V4_BLOB: &[u8] = b"\x01\x01\x07Made Up\x08zorpfolk\x01\x07zorpist\x01\x08zorpsign\x01\x09zorp tome";

    /// A save from before heads and hair were asked (v4) is still the same character, with neither, and keeps its books.
    #[test]
    fn a_player_saved_before_heads_and_hair_loads_as_they_were() {
        let loaded = decode_player_ext(&sections::VersionedBlob { version: 4, bytes: V4_BLOB.to_vec() }).expect("a v4 player loads");
        assert_eq!(loaded.view, ViewChoice::ThirdPerson);
        let id = RecordId::new;
        let who = PlayerIdentity { name: "Made Up".into(), race: id("zorpfolk"), female: true, class: id("zorpist"), birthsign: Some(id("zorpsign")), ..PlayerIdentity::default() };
        assert_eq!(loaded.identity, Some(who));
        assert_eq!(loaded.books_used, [id("zorp tome")].into());
    }

    /// The `mw` blob as version 5 wrote it, byte for byte: version 4's, a head and a hair at the end of the identity.
    const V5_BLOB: &[u8] = b"\x01\x01\x07Made Up\x08zorpfolk\x01\x07zorpist\x01\x08zorpsign\x01\x09long face\x01\x09red braid\x01\x09zorp tome";

    /// A save from before shapes (v5) is still the same character with the same face, and has no shape.
    #[test]
    fn a_player_saved_before_shapes_loads_as_they_were() {
        let loaded = decode_player_ext(&sections::VersionedBlob { version: 5, bytes: V5_BLOB.to_vec() }).expect("a v5 player loads");
        let id = RecordId::new;
        let who = PlayerIdentity {
            name: "Made Up".into(),
            race: id("zorpfolk"),
            female: true,
            class: id("zorpist"),
            birthsign: Some(id("zorpsign")),
            head: Some(id("long face")),
            hair: Some(id("red braid")),
            ..PlayerIdentity::default()
        };
        assert_eq!(loaded, PlayerExt { view: ViewChoice::ThirdPerson, identity: Some(who), books_used: [id("zorp tome")].into() });
    }

    /// The `mw` blob as version 3 wrote it, byte for byte: third person, then the identity. Written down, not encoded here, so
    /// the older layout stays readable whatever happens to today's types.
    const V3_BLOB: &[u8] = b"\x01\x01\x07Made Up\x08zorpfolk\x01\x07zorpist\x01\x08zorpsign";

    fn used(app: &App) -> Vec<&str> {
        app.world().resource::<BooksUsed>().0.iter().map(RecordId::as_str).collect()
    }

    /// The books that taught the player come back with them, and only theirs: a save that read nothing empties the set.
    #[test]
    fn used_books_come_back_with_the_character() {
        let root = temp_root("books");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db).unwrap());
        let before = save_file(&mut app);
        set_books_used(app.world_mut(), ["Zorp Tome", "zorp note"].map(RecordId::new).into());
        let after = save_file(&mut app);
        load_file(&mut app, before.clone());
        assert!(used(&app).is_empty(), "a save without them, over a player with them: {:?}", used(&app));
        load_file(&mut app, after.clone());
        assert_eq!(app.world().resource::<BooksUsed>().0, ["zorp tome", "ZORP NOTE"].map(RecordId::new).into());
        assert_ne!(before, after, "two files");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Version 3 knew the player and no books: they stay who they are, and every book can still teach.
    #[test]
    fn a_save_before_books_loads_with_none() {
        let blob = sections::VersionedBlob { version: 3, bytes: V3_BLOB.to_vec() };
        let who = PlayerIdentity {
            name: "Made Up".into(),
            race: RecordId::new("zorpfolk"),
            female: true,
            class: RecordId::new("zorpist"),
            birthsign: Some(RecordId::new("zorpsign")),
            ..PlayerIdentity::default()
        };
        let id = RecordId::new;
        let identity = PlayerIdentityV3 { name: "Made Up".into(), race: id("zorpfolk"), female: true, class: id("zorpist"), birthsign: Some(id("zorpsign")) };
        let v3 = PlayerExtV3 { view: ViewChoice::ThirdPerson, identity: Some(identity) };
        assert_eq!(sf_save_bevy::sf_save::encode(&v3), V3_BLOB, "what this build takes for version 3");
        let root = temp_root("before-books");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db).unwrap());
        set_books_used(app.world_mut(), [RecordId::new("zorp tome")].into());
        let mut old = host_character(app.world());
        old[0].ext.insert(OWNER.to_owned(), blob);
        restore_characters(app.world_mut(), old);
        assert!(used(&app).is_empty(), "{:?}", used(&app));
        assert_eq!(app.world().get_resource::<PlayerIdentity>(), Some(&who));
        assert_eq!(app.world().resource::<UnreadPlayer>(), &UnreadPlayer::default());
        // Written again, it is today's version and still the same player.
        let blob = host_character(app.world())[0].ext[OWNER].clone();
        assert_eq!(blob.version, PLAYER_EXT_VERSION);
        assert_eq!(decode_player_ext(&blob).unwrap().identity, Some(who));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// BG-388: a save whose player this build cannot read (a newer version, broken bytes) loads as nobody, and every save
    /// after it still holds those bytes and the name. A new identity or a good load ends that.
    #[test]
    fn who_the_player_is_survives_a_build_that_cannot_read_it() {
        let whole = sf_save_bevy::sf_save::encode(&PlayerExt { view: ViewChoice::default(), identity: Some(PlayerIdentity { name: "Made Up".into(), ..Default::default() }), ..Default::default() });
        let cut = whole[..whole.len() / 2].to_vec();
        for (n, blob) in [(PLAYER_EXT_VERSION + 1, vec![7, 0, 255, 3]), (PLAYER_EXT_VERSION, cut)].into_iter().enumerate() {
            let blob = sections::VersionedBlob { version: blob.0, bytes: blob.1 };
            assert_eq!(decode_player_ext(&blob), None);
            let root = temp_root(&format!("unread-{n}"));
            let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
            let mut app = app(root.clone(), Rpg::new(db).unwrap());
            app.world_mut().insert_resource(PlayerIdentity { name: "Made Up".into(), ..Default::default() });
            save(&mut app);
            let mut foreign = host_character(app.world());
            foreign[0].ext.insert(OWNER.to_owned(), blob.clone());
            restore_characters(app.world_mut(), foreign);
            assert_eq!(app.world().get_resource::<PlayerIdentity>(), None);
            // Twice: what was kept is itself saved, loaded and kept.
            for _ in 0..2 {
                let again = save_file(&mut app);
                app.world_mut().insert_resource(UnreadPlayer::default());
                app.world_mut().write_message(LoadRequest::path(again));
                app.update();
                let c = &host_character(app.world())[0];
                assert_eq!((c.name.as_str(), &c.ext[OWNER]), ("Made Up", &blob));
            }
            // Somebody again: theirs is saved, and stays after a load.
            let who = PlayerIdentity { name: "Someone".into(), ..Default::default() };
            app.world_mut().insert_resource(who.clone());
            let good = save_file(&mut app);
            app.world_mut().write_message(LoadRequest::path(good));
            app.update();
            assert_eq!(app.world().get_resource::<PlayerIdentity>(), Some(&who));
            assert_eq!(app.world().resource::<UnreadPlayer>(), &UnreadPlayer::default());
            assert_eq!(host_character(app.world())[0].ext[OWNER].version, PLAYER_EXT_VERSION);
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    /// What the drop tests count at every step: per item, the pieces in the bag and on the ground, the stolen pieces in the
    /// ledger and on the ground (the mark in the placement's blob), and the dagger's condition wherever it lies.
    #[derive(Debug, PartialEq, Eq)]
    struct Count {
        bag: BTreeMap<String, u32>,
        floor: BTreeMap<String, u32>,
        stolen_bag: u32,
        stolen_floor: u32,
        armor_health: Option<i64>,
    }

    impl Count {
        fn total(&self, item: &str) -> u32 {
            self.bag.get(item).unwrap_or(&0) + self.floor.get(item).unwrap_or(&0)
        }
    }

    /// A quick save, and the file it wrote (a fresh app has its own world id: its `latest` is another slot).
    fn save_file(app: &mut App) -> PathBuf {
        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        let saved: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
        saved[0].0.as_ref().expect("saved").path.clone()
    }

    fn load_file(app: &mut App, file: PathBuf) {
        app.world_mut().write_message(LoadRequest::path(file));
        app.update();
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        loaded[0].0.as_ref().expect("the file loads");
    }

    const DROP_WS: &str = "test";

    fn drop_db() -> Arc<sf_records::RecordDb> {
        use tes3::esp::{Armor, ArmorType, MiscItem};
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, RecordId::new("misc_bottle"), MiscItem { id: "misc_bottle".into(), mesh: "m\\bottle.nif".into(), ..Default::default() }).unwrap();
        let mut cuirass = Armor { id: "iron_cuirass".into(), mesh: "a\\cuirass.nif".into(), ..Default::default() };
        cuirass.data.health = 400;
        cuirass.data.armor_type = ArmorType::Cuirass;
        db.define(src, RecordId::new("iron_cuirass"), cuirass).unwrap();
        Arc::new(db)
    }

    /// The game's registration plus the drop and take of the inventory and the crime host's mark.
    fn drop_app(root: PathBuf, db: &Arc<sf_records::RecordDb>) -> App {
        use mw_game_core::player::HOST_KEY;
        use sf_crime::PlaceView;
        use sf_crime_bevy::{CrimePlayer, CrimeView, StolenLedgers};
        let mut app = app(root, Rpg::new(db.clone()).unwrap());
        mw_rpg_bevy::inventory::add(&mut app, Some(db.clone()));
        let player = CrimePlayer {
            id: PlayerId::HOST,
            key: HOST_KEY,
            handle: sf_script_bevy::PLAYER,
            place: PlaceView { worldspace: None, pos: WorldPos::default() },
            exterior: WorldPos::default(),
        };
        app.init_resource::<mw_scripts_bevy::ActivePlacements>()
            .init_resource::<StolenLedgers>()
            .insert_resource(CrimeView { players: vec![player], ..Default::default() })
            .insert_resource(mw_crime_bevy::STOLEN_MARK);
        app
    }

    fn ws() -> WorldspaceId {
        WorldspaceId::new(DROP_WS)
    }

    /// The placements the overlay holds in `ws`, their loose item and the stolen lots in their blob.
    type Lying = (PlacementId, RecordId, mw_interaction::LooseItem, Option<Vec<u8>>, sf_world::IndexedPlacement);

    fn lying(app: &App) -> Vec<Lying> {
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        overlay
            .apply(&ws(), sf_world::Partition::Single, IVec3::default(), &[])
            .into_iter()
            .filter(|p| overlay.is_spawned(p.placement.id))
            .map(|p| {
                let id = p.placement.id;
                let loose = mw_interaction::LooseItem::decode(overlay.state(id, mw_interaction::LOOSE_STATE_OWNER).unwrap()).unwrap();
                let mark = overlay.state(id, mw_crime_bevy::STOLEN_MARK.blob).map(<[u8]>::to_vec);
                (id, p.placement.base.id.clone(), loose, mark, sf_world::IndexedPlacement { placement: p.placement, radius: 0.0 })
            })
            .collect()
    }

    fn count(app: &App) -> Count {
        let health = RecordId::new(mw_rpg::ATTR_HEALTH);
        let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().to_vec();
        let mut c = Count { bag: BTreeMap::new(), floor: BTreeMap::new(), stolen_bag: 0, stolen_floor: 0, armor_health: None };
        for s in &stacks {
            *c.bag.entry(s.item.as_str().to_owned()).or_default() += s.count;
            if let Some(sf_rpg::AttrValue::Int(h)) = s.attrs.get(&health) {
                c.armor_health = Some(*h);
            }
        }
        for (_, item, loose, mark, _) in lying(app) {
            *c.floor.entry(item.as_str().to_owned()).or_default() += loose.count;
            if let Some(h) = loose.health {
                c.armor_health = Some(i64::from(h));
            }
            if let Some(blob) = mark {
                let lots: Vec<(sf_crime::OwnerKey, sf_crime::Lot)> = postcard::from_bytes(&blob[1..]).unwrap();
                c.stolen_floor += lots.iter().map(|(_, l)| l.count).sum::<u32>();
            }
        }
        c.stolen_bag = app
            .world()
            .resource::<sf_crime_bevy::StolenLedgers>()
            .get(PlayerId::HOST)
            .map_or(0, |l| l.stolen_count(&RecordId::new("misc_bottle")));
        c
    }

    /// The ground's cell is streamed in: its placements are live (`ActivePlacements`).
    fn stream_in(app: &mut App) {
        for (id, _, _, _, placement) in lying(app) {
            let entry = mw_scripts_bevy::ActivePlacement { placement, worldspace: ws(), cell: IVec3::default(), cell_entity: Entity::PLACEHOLDER };
            app.world_mut().resource_mut::<mw_scripts_bevy::ActivePlacements>().0.insert(id, entry);
        }
    }

    /// The cell is left: the live placements go (their hooks run), the overlay keeps what lies there.
    fn stream_out(app: &mut App) -> usize {
        let ids: Vec<PlacementId> = app.world().resource::<mw_scripts_bevy::ActivePlacements>().0.keys().copied().collect();
        for id in &ids {
            mw_scripts_bevy::ActivePlacements::deactivate(app.world_mut(), *id).expect("it was live");
        }
        ids.len()
    }

    fn take_all(app: &mut App) {
        for (id, item, _, _, _) in lying(app) {
            let request = mw_rpg_bevy::inventory::TakeRequest {
                player: PlayerId::HOST,
                target: id,
                record: item,
                kind: mw_rpg_bevy::inventory::TakeKind::Item,
            };
            app.world_mut().write_message(request);
            app.world_mut().run_schedule(Update);
        }
    }

    /// INV4 through real save files: 5 bottles (2 of them stolen) and a worn dagger at 120 condition; 4 bottles and the
    /// dagger are put down, saved, loaded into a fresh app, taken back, saved, loaded again. The total of every item, the
    /// stolen pieces and the condition are the same at every step. With `leave_the_area`, the cell is unloaded and loaded
    /// again from the overlay between the load and the take (headless: `ActivePlacements` and the overlay's `apply`, the
    /// two ends of the streaming's spawn and deactivate; the streaming itself is `sf_world_bevy` `tests.rs`
    /// `reload_resident_respawns_cells_from_the_loaded_overlay`).
    fn drop_round_trip(name: &str, leave_the_area: bool) {
        use sf_crime::{OwnerKey, Taken};
        let root = temp_root(name);
        let db = drop_db();
        let (bottle, dagger) = (RecordId::new("misc_bottle"), RecordId::new("iron_cuirass"));
        let mut app = drop_app(root.clone(), &db);
        let (bottles, worn) = {
            let mut rpg = app.world_mut().resource_mut::<Rpg>();
            let rules = mw_rpg::MwEquipRules::from_records(rpg.records());
            let attrs = sf_rpg::Attrs::new().with(mw_rpg::ATTR_HEALTH, sf_rpg::AttrValue::Int(120));
            let bottles = rpg.state.pc.loadout.add(bottle.clone(), 5, sf_rpg::Attrs::new()).unwrap();
            let worn = rpg.state.pc.loadout.add(dagger.clone(), 1, attrs).unwrap();
            rules.equip(&mut rpg.state.pc.loadout, worn).unwrap();
            (bottles, worn)
        };
        assert_eq!(mw_rpg::worn_items(&app.world().resource::<Rpg>().state.pc.loadout).len(), 1, "the cuirass is worn");
        let stolen = Taken {
            item: bottle.clone(),
            owner: OwnerKey::Actor(ActorKey(7)),
            count: 2,
            day: 3,
            at: WorldPos::default(),
            currency: false,
            victim_dead: false,
        };
        assert!(app.world_mut().resource_mut::<sf_crime_bevy::StolenLedgers>().of_mut(PlayerId::HOST).record_taken(stolen));
        let start = count(&app);
        let all = |c: &Count| (c.total("misc_bottle"), c.total("iron_cuirass"), c.stolen_bag + c.stolen_floor, c.armor_health);
        assert_eq!(all(&start), (5, 1, 2, Some(120)));

        // Put down: 4 of the 5 bottles (so one stolen piece leaves with them) and the worn dagger.
        let ground = WorldTransform::IDENTITY;
        for (stack, n) in [(bottles, 4), (worn, 1)] {
            assert!(mw_rpg_bevy::item_drop::drop_stack(app.world_mut(), stack, n, &ws(), ground).is_some());
        }
        let dropped = count(&app);
        assert_eq!(all(&dropped), (5, 1, 2, Some(120)), "nothing lost or doubled by the drop");
        assert_eq!((dropped.bag.get("misc_bottle"), dropped.floor.get("misc_bottle"), dropped.floor.get("iron_cuirass")), (Some(&1), Some(&4), Some(&1)));
        assert_eq!((dropped.stolen_bag, dropped.stolen_floor), (1, 1), "one stolen piece stayed, one lies with the bottles");
        assert!(mw_rpg::worn_items(&app.world().resource::<Rpg>().state.pc.loadout).is_empty(), "the cuirass is off");
        let file = save_file(&mut app);
        drop(app);

        // A fresh app (a new process): load.
        let mut app = drop_app(root.clone(), &db);
        load_file(&mut app, file);
        assert_eq!(count(&app), dropped, "the load gives back exactly what was saved");
        stream_in(&mut app);
        if leave_the_area {
            assert_eq!(stream_out(&mut app), 2, "both lie in the cell that is left");
            assert_eq!(count(&app), dropped, "the overlay keeps them while the cell is out");
            stream_in(&mut app);
            assert_eq!(app.world().resource::<mw_scripts_bevy::ActivePlacements>().0.len(), 2, "both live again");
        }
        take_all(&mut app);
        let back = count(&app);
        assert_eq!(all(&back), (5, 1, 2, Some(120)), "the take gives back count, condition and stolen mark");
        assert_eq!((back.floor.len(), back.bag.get("misc_bottle"), back.bag.get("iron_cuirass")), (0, Some(&5), Some(&1)));
        assert_eq!((back.stolen_bag, back.stolen_floor), (2, 0));
        let file = save_file(&mut app);
        drop(app);

        let mut app = drop_app(root.clone(), &db);
        load_file(&mut app, file);
        assert_eq!(count(&app), back, "saved and loaded after the take");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dropped_stack_and_worn_piece_survive_a_real_save_and_come_back_whole() {
        drop_round_trip("drop", false);
    }

    #[test]
    fn a_dropped_pile_survives_the_cell_being_unloaded_and_loaded_again() {
        drop_round_trip("drop-area", true);
    }

    // ---- records made in play

    fn brew(name: &str) -> tes3::esp::Alchemy {
        tes3::esp::Alchemy { name: name.into(), mesh: "m\\flask.nif".into(), ..Default::default() }
    }

    /// Makes a potion called `name` and puts one in the player's bag.
    fn make(app: &mut App, name: &str) -> RecordId {
        let id = mw_rpg_bevy::created::get_or_create(app.world_mut(), "ALCH", "potion", &brew(name)).unwrap();
        app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(id.clone(), 1, sf_rpg::Attrs::new()).unwrap();
        id
    }

    /// What the bag's records and the talk's records call `id`.
    fn called(app: &App, id: &RecordId) -> Option<String> {
        let bag = app.world().resource::<mw_rpg_bevy::inventory::ItemRecords>().0.get::<tes3::esp::Alchemy>(id).map(|p| p.name.clone());
        let talk = app.world().resource::<Rpg>().records().get::<tes3::esp::Alchemy>(id).map(|p| p.name.clone());
        assert_eq!(bag, talk);
        bag
    }

    /// Dropped, saved, loaded in a new process, its cell left and entered, picked up, saved and loaded again: it keeps
    /// its name, its model and its count.
    #[test]
    fn a_created_potion_survives_save_and_load() {
        let (root, db) = (temp_root("created"), drop_db());
        let mut app = drop_app(root.clone(), &db);
        let (kept, dropped) = (make(&mut app, "Kept"), make(&mut app, "Dropped"));
        let stack = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().find(|s| s.item == dropped).unwrap().id;
        mw_rpg_bevy::item_drop::drop_stack(app.world_mut(), stack, 1, &ws(), WorldTransform::IDENTITY).expect("it can lie in the world");
        let before = count(&app);
        let file = save_file(&mut app);

        let mut app = drop_app(root.clone(), &db);
        assert_eq!(called(&app, &kept), None);
        load_file(&mut app, file);
        assert_eq!((called(&app, &kept).as_deref(), called(&app, &dropped).as_deref()), (Some("Kept"), Some("Dropped")));
        assert_eq!(count(&app), before);
        let (_, _, _, _, lies) = lying(&app).remove(0);
        assert_eq!(lies.placement.model.as_ref().map(|m| m.as_str().to_owned()), mw_world_model(&app, &dropped), "it has its model");
        assert!(lies.placement.model.is_some());
        stream_in(&mut app);
        assert_eq!(stream_out(&mut app), 1);
        stream_in(&mut app);
        take_all(&mut app);
        assert_eq!(count(&app).bag, BTreeMap::from([(kept.as_str().to_owned(), 1), (dropped.as_str().to_owned(), 1)]));
        let file = save_file(&mut app);
        let mut app = drop_app(root.clone(), &db);
        load_file(&mut app, file);
        assert_eq!((called(&app, &dropped).as_deref(), count(&app).floor.len()), (Some("Dropped"), 0));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn mw_world_model(app: &App, id: &RecordId) -> Option<String> {
        let db = &app.world().resource::<mw_rpg_bevy::inventory::ItemRecords>().0;
        db.get::<tes3::esp::Alchemy>(id).map(|p| format!("meshes/{}", p.mesh.replace('\\', "/")))
    }

    /// Brewed by the game's own host, not only stored: the name, the effects and the count come back in a new process.
    #[test]
    fn a_brewed_potion_survives_save_and_load() {
        use mw_game_core::player::HOST_KEY;
        use mw_rpg_bevy::alchemy::{self, AlchemyEvent, AlchemyOpen, AlchemyRequest, AlchemySession};
        use mw_rpg_bevy::effects::test_records;
        use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
        use sf_stats_bevy::{StatCommand, StatTableRes};
        use tes3::esp::{Alchemy, Apparatus, ApparatusData, EffectId, Ingredient, IngredientData, MagicEffect, MagicEffectData};
        let root = temp_root("brewed");
        let mut db = test_records::db(&[]);
        {
            let db = Arc::get_mut(&mut db).unwrap();
            let src = db.add_source("brewing", &[]);
            let heal = MagicEffectData { base_cost: 5.0, speed: 1.0, ..Default::default() };
            db.define(src, RecordId::new("restorehealth"), MagicEffect { effect_id: EffectId::RestoreHealth, data: heal, ..Default::default() }).unwrap();
            for id in ["leaf", "root"] {
                let none = EffectId::None;
                let data = IngredientData { effects: [EffectId::RestoreHealth, none, none, none], weight: 0.2, ..Default::default() };
                db.define(src, RecordId::new(id), Ingredient { id: id.into(), data, ..Default::default() }).unwrap();
            }
            let data = ApparatusData { quality: 1.0, ..Default::default() };
            db.define(src, RecordId::new("mortar"), Apparatus { id: "mortar".into(), data, ..Default::default() }).unwrap();
        }
        let start = |root: PathBuf| {
            let mut app = drop_app(root, &db);
            if !app.world().contains_resource::<StatTableRes>() {
                mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
            }
            alchemy::add(&mut app);
            app.add_plugins(bevy_time::TimePlugin).insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
            app.update();
            app
        };
        let mut app = start(root.clone());
        let table = app.world().resource::<StatTableRes>().0.clone();
        let ops = ["alchemy", "intelligence", "luck"].map(|k| StatOp::SetBase { stat: table.find(k).unwrap(), value: 100.0 });
        app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops.to_vec()));
        let stacks = ["mortar", "leaf", "root"].map(|i| app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(i), 2, sf_rpg::Attrs::new()).unwrap());
        app.update();
        app.update();
        app.world_mut().write_message(AlchemyOpen { player: PlayerId::HOST });
        app.update();
        let steps = [AlchemyRequest::Fill(stacks[1]), AlchemyRequest::Fill(stacks[2]), AlchemyRequest::Name("Mine".into()), AlchemyRequest::Count(2), AlchemyRequest::Brew];
        for step in steps {
            app.world_mut().write_message(step);
            app.update();
        }
        let note = app.world().resource::<AlchemySession>().open.as_ref().and_then(|b| b.note.clone());
        let Some(AlchemyEvent::Brewed { made: 2, potion: Some(id), .. }) = note else { panic!("{note:?}") };
        let record = |app: &App| app.world().resource::<mw_rpg_bevy::inventory::ItemRecords>().0.get::<Alchemy>(&id).cloned();
        let before = (record(&app), count(&app).bag);
        assert_eq!(before.0.as_ref().map(|p| (p.name.as_str(), p.effects.len())), Some(("Mine", 1)));
        let file = save_file(&mut app);

        let mut app = start(root.clone());
        assert_eq!(record(&app), None);
        load_file(&mut app, file);
        assert_eq!((record(&app), count(&app).bag), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A ring made and enchanted in play, saved while worn and loaded in a new process: it acts there, once.
    #[test]
    #[allow(clippy::float_cmp, reason = "exact values: saves are logic")]
    fn a_worn_ring_enchanted_in_play_acts_once_after_a_load() {
        use std::time::Duration;

        use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
        use mw_rpg_bevy::created::get_or_create;
        use mw_rpg_bevy::worn::WornSettings;
        use sf_effects_bevy::Effects;
        use sf_stats_bevy::sf_stats::StatOwner;
        use sf_stats_bevy::{StatTableRes, Stats};
        use tes3::esp::{AttributeId2, Clothing, ClothingType, Effect, EffectId2, EffectRange, EnchantType, Enchanting, SkillId2};

        let root = temp_root("worn-created");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let start = || {
            let mut app = drop_app(root.clone(), &db);
            app.add_plugins(TimePlugin)
                .insert_resource(Time::<Fixed>::from_hz(60.0))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
            mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
            mw_rpg_bevy::item_use::add(&mut app);
            // The first frame writes the tunables' defaults.
            app.update();
            app.world_mut().resource_mut::<WornSettings>().enabled = true;
            app
        };
        // Strength and the number of running sources, some ticks on.
        let read = |app: &mut App| {
            for _ in 0..4 {
                app.update();
            }
            let table = app.world().resource::<StatTableRes>().0.clone();
            let mut q = app.world_mut().query::<(&Stats, &Effects)>();
            let (s, fx) = q.iter(app.world()).find(|(s, _)| s.owner == StatOwner::Player(HOST_KEY)).expect("the player");
            (s.view(&table).modified(table.find("strength").unwrap()), fx.active.sources().len())
        };
        let mut app = start();
        let (base, innate) = read(&mut app);
        let might = Effect {
            magic_effect: EffectId2::FortifyAttribute,
            skill: SkillId2::None,
            attribute: AttributeId2::Strength,
            range: EffectRange::OnSelf,
            area: 0,
            duration: 1,
            min_magnitude: 11,
            max_magnitude: 11,
        };
        let mut ench = Enchanting { effects: vec![might], ..Default::default() };
        ench.data.enchant_type = EnchantType::ConstantEffect;
        let ench = get_or_create(app.world_mut(), "ENCH", "enchantment", &ench).unwrap();
        let mut ring = Clothing { enchanting: ench.as_str().into(), ..Default::default() };
        ring.data.clothing_type = ClothingType::Ring;
        let ring = get_or_create(app.world_mut(), "CLOT", "ring", &ring).unwrap();
        let stack = app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(ring, 1, sf_rpg::Attrs::new()).unwrap();
        app.world_mut().write_message(mw_rpg_bevy::item_use::UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        assert_eq!(read(&mut app), (base + 11.0, innate + 1));
        let file = save_file(&mut app);

        let mut app = start();
        assert_eq!(read(&mut app), (base, innate));
        load_file(&mut app, file);
        assert_eq!(read(&mut app), (base + 11.0, innate + 1));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Another save's records replace this game's, and a new game starts with none.
    #[test]
    fn loading_an_older_save_forgets_created_records() {
        let (root, db) = (temp_root("created-older"), drop_db());
        let mut app = drop_app(root.clone(), &db);
        sf_save_bevy::capture_baseline(app.world_mut());
        let empty = save_file(&mut app);
        let id = make(&mut app, "Tonic");
        let one = save_file(&mut app);
        load_file(&mut app, empty);
        assert_eq!(called(&app, &id), None, "not in that save");
        assert_eq!((make(&mut app, "Other"), called(&app, &id).as_deref()), (id.clone(), Some("Other")), "that game goes on by itself");
        load_file(&mut app, one);
        assert_eq!(called(&app, &id).as_deref(), Some("Tonic"));
        sf_save_bevy::apply_baseline(app.world_mut()).unwrap();
        assert_eq!(called(&app, &id), None);
        assert_eq!(*app.world().resource::<CreatedRecords>().overlay(), sections::RecordOverlay::default());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A save from before the section, made by an app without the resource: it loads, and with it no created record.
    #[test]
    fn a_save_without_the_section_loads() {
        let (root, db) = (temp_root("created-none"), drop_db());
        let mut old = drop_app(root.clone(), &db);
        old.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new("misc_bottle"), 3, sf_rpg::Attrs::new()).unwrap();
        old.world_mut().remove_resource::<CreatedRecords>();
        let file = save_file(&mut old);
        let has_section = |file: &PathBuf| std::fs::read(file).unwrap().windows(8).any(|w| w == b"\x07records");
        assert!(!has_section(&file), "the file has no such section");
        let mut app = drop_app(root.clone(), &db);
        let id = make(&mut app, "Tonic");
        assert!(has_section(&save_file(&mut app)), "a save of today has it");
        load_file(&mut app, file);
        assert_eq!((called(&app, &id), count(&app).bag), (None, BTreeMap::from([("misc_bottle".to_owned(), 3)])));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Loaded with other mods: the potion is there. Without the kind of record it is (stands for a mod that is gone) it
    /// is kept in the save and is back when the kind is.
    #[test]
    fn a_created_potion_survives_a_changed_mod_list() {
        let (root, db) = (temp_root("created-mods"), drop_db());
        let mut app = drop_app(root.clone(), &db);
        let id = make(&mut app, "Tonic");
        let file = save_file(&mut app);

        let mut bare = sf_records::RecordDb::new();
        bare.register::<tes3::esp::MiscItem>("MISC").unwrap();
        let mut app = drop_app(root.clone(), &Arc::new(bare));
        load_file(&mut app, file);
        assert_eq!(called(&app, &id), None);
        let file = save_file(&mut app);

        let mut more = sf_records::RecordDb::over(db);
        let src = more.add_source("another mod", &[]);
        more.define(src, RecordId::new("p_theirs"), brew("Theirs")).unwrap();
        let mut app = drop_app(root.clone(), &Arc::new(more));
        load_file(&mut app, file);
        assert_eq!((called(&app, &id).as_deref(), called(&app, &RecordId::new("p_theirs")).as_deref()), (Some("Tonic"), Some("Theirs")));
        assert_eq!(count(&app).bag, BTreeMap::from([(id.as_str().to_owned(), 1)]));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A mod that brings a record under the id of a potion in the save: the bag's potion stays what the player made.
    #[test]
    fn content_with_the_id_of_a_created_potion_does_not_replace_it() {
        let (root, db) = (temp_root("created-clash"), drop_db());
        let mut app = drop_app(root.clone(), &db);
        let id = make(&mut app, "Tonic");
        let file = save_file(&mut app);
        let mut more = sf_records::RecordDb::over(db);
        let src = more.add_source("a mod", &[]);
        more.define(src, id.clone(), brew("Theirs")).unwrap();
        let mut app = drop_app(root.clone(), &Arc::new(more));
        load_file(&mut app, file);
        assert_eq!(called(&app, &id).as_deref(), Some("Tonic"));
        assert_ne!(make(&mut app, "Second"), id);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ids_do_not_repeat_after_a_load() {
        let (root, db) = (temp_root("created-ids"), drop_db());
        let mut app = drop_app(root.clone(), &db);
        let first = [make(&mut app, "One"), make(&mut app, "Two")];
        let file = save_file(&mut app);
        let mut app = drop_app(root.clone(), &db);
        load_file(&mut app, file);
        let third = make(&mut app, "Three");
        assert!(!first.contains(&third), "{third}");
        assert_eq!(make(&mut app, "One"), first[0], "the same potion is still the same record");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The created records are in place before the first section that names an id (`order`): probed at the overlay's place.
    #[test]
    fn created_records_load_before_what_names_them() {
        #[derive(Resource)]
        struct Seen(bool);
        let (root, db) = (temp_root("created-order"), drop_db());
        let probed = |root: PathBuf| {
            let mut app = drop_app(root, &db);
            let probe = SaveSection::value(
                SectionKey::new(OWNER, "probe").unwrap(),
                1,
                |_: &World| Some(0u8),
                |w: &mut World, _: u8| {
                    let seen = w.resource::<mw_rpg_bevy::inventory::ItemRecords>().0.get::<tes3::esp::Alchemy>(&RecordId::new("save:potion.0")).is_some();
                    w.insert_resource(Seen(seen));
                },
            );
            app.add_save_section(probe.order(sections::order::RECORDS + 1));
            app
        };
        let mut app = probed(root.clone());
        make(&mut app, "Tonic");
        let file = save_file(&mut app);
        let mut app = probed(root.clone());
        load_file(&mut app, file);
        assert!(app.world().resource::<Seen>().0);
        const { assert!(sections::order::RECORDS < sections::order::OVERLAY) };
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `MA22a`: `sf/ai` through the game's registration (no install). A world without AI state
    /// writes no section, and loading it (like a save from before the section) clears the store;
    /// a keyed NPC's scripted `AITravel` stack comes back exactly.
    #[test]
    fn a_scripted_travel_stack_round_trips_and_a_save_without_ai_loads_none() {
        use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, ModernPolicy};
        use sf_ai_bevy::AiDirectives;

        let root = temp_root("ai");
        let mut app = bare_app(root.clone());
        app.init_resource::<AiDirectives>();
        let now = GameTime { day: 3, minute: 600 };
        let to = Location::new(WorldspaceId::from("wilderness"), WorldPos::new(IVec3::new(2, -1, 0), Vec3::new(10.0, 20.0, 3.0)));
        let mut stack = DirectiveStack::new(FARGOTH, now);
        stack.push(DirectiveSpec::new(DirectiveKind::GoTo(to), DirectiveSource::Script), now, &ModernPolicy, &mut Vec::new());

        save(&mut app);
        app.world_mut().resource_mut::<AiDirectives>().insert(stack.clone());
        load(&mut app);
        assert!(app.world().resource::<AiDirectives>().is_empty(), "no section: no AI state");

        app.world_mut().resource_mut::<AiDirectives>().insert(stack.clone());
        save(&mut app);
        // A stack the save doesn't know goes: load is a full replace.
        app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(BARREL, now));
        load(&mut app);
        let store = app.world().resource::<AiDirectives>();
        assert_eq!(store.iter().collect::<Vec<_>>(), [&stack]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `MA2c3b`: `mw/ai_runs` through the game's registration (no install). The AI script reads
    /// answer after a load as before the save: a done package on an emptied stack (`OpenMW`
    /// `mDone` with `mLastAiPackage` none) and a travel still running; an entity-bits key is left
    /// out; a save without the section loads with no runs.
    #[test]
    fn the_ai_script_reads_round_trip_and_a_save_without_them_loads_none() {
        let root = temp_root("ai-runs");
        let mut app = bare_app(root.clone());
        app.init_resource::<AiRuns>();
        let spawned = ActorKey(42);
        let set_runs = |app: &mut App| {
            let mut runs = app.world_mut().resource_mut::<AiRuns>();
            runs.0.insert(FARGOTH, AiRun { done: true, last: None });
            runs.0.insert(BARREL, AiRun { done: false, last: Some(AiPackageKind::Travel) });
            runs.0.insert(spawned, AiRun { done: true, last: Some(AiPackageKind::Wander) });
        };

        save(&mut app);
        set_runs(&mut app);
        load(&mut app);
        assert_eq!(*app.world().resource::<AiRuns>(), AiRuns::default(), "no section: no runs");

        set_runs(&mut app);
        save(&mut app);
        app.world_mut().resource_mut::<AiRuns>().0.insert(FARGOTH, AiRun { done: false, last: Some(AiPackageKind::Follow) });
        load(&mut app);
        let runs = app.world().resource::<AiRuns>();
        assert_eq!(runs.get(FARGOTH), AiRun { done: true, last: None }, "GetAIPackageDone 1, GetCurrentAIPackage -1");
        assert_eq!(runs.get(BARREL), AiRun { done: false, last: Some(AiPackageKind::Travel) });
        assert_eq!(runs.0.len(), 2, "the entity-bits key is not saved");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `mw/follow_ends` through the game's registration: the end points of script follows come back under the ids of
    /// their directives, a load replaces them, an entity-bits key is left out. A save made before the section existed
    /// holds none (an empty store writes no section) and loads without one.
    #[test]
    fn the_end_points_of_script_follows_round_trip_and_an_older_save_loads_none() {
        let root = temp_root("follow-ends");
        let mut app = bare_app(root.clone());
        let end = |x: f64| Location::new(WorldspaceId::new("made_up_hall"), WorldPos::from_f64(bevy_math::DVec3::new(x, 1.5, -4.0)));
        let ends: FollowEnds =
            [(FARGOTH, DirectiveId(3), end(12.0)), (BARREL, DirectiveId(1), end(-7.25))].into_iter().collect();
        let mut live = ends.clone();
        live.insert(ActorKey(42), DirectiveId(1), end(0.0));

        save(&mut app);
        app.insert_resource(live.clone());
        load(&mut app);
        assert!(app.world().resource::<FollowEnds>().is_empty(), "an older save has no end points");

        app.insert_resource(live);
        save(&mut app);
        app.insert_resource([(FARGOTH, DirectiveId(9), end(1.0))].into_iter().collect::<FollowEnds>());
        load(&mut app);
        assert_eq!(*app.world().resource::<FollowEnds>(), ends);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The bytes of a `mw/follow_ends` v1 section: what saves on disk hold. A change of its shape needs a new version and
    /// a migration, not a new array here.
    #[test]
    fn the_first_version_of_the_follow_ends_still_reads() {
        #[rustfmt::skip]
        let v1: &[u8] = &[
            1, 5, 3, // one end point: the actor, the directive
            12, 109, 97, 100, 101, 95, 117, 112, 95, 104, 97, 108, 108, // the worldspace's name
            0, 0, 0, 0, 0, 64, 65, 0, 0, 192, 63, 0, 0, 128, 192, // where in it
        ];
        let save = FollowEndsSave {
            ends: BTreeMap::from([(
                (ActorKey(5), DirectiveId(3)),
                Location::new(WorldspaceId::new("made_up_hall"), WorldPos::from_f64(bevy_math::DVec3::new(12.0, 1.5, -4.0))),
            )]),
        };
        assert_eq!(sf_save_bevy::sf_save::encode(&save), v1);
        assert_eq!(sf_save_bevy::sf_save::decode::<FollowEndsSave>(v1).expect("v1 reads"), save);
    }

    /// A piece of furniture held in the air when the game is saved stands on the floor below after the load.
    #[test]
    fn furniture_in_the_hands_is_on_the_floor_after_a_load() {
        use bevy_app::FixedUpdate;
        use sf_interaction_bevy::{Furniture, InteractionPlugin, LoosenFurniture};
        use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
        use sf_physics_bevy::{Physics, PhysicsStreaming};
        use sf_world::{Placement, PlacementClass, PlacementFlags, RecordRef};

        const STOOL: PlacementId = PlacementId(80);
        let root = temp_root("furniture");
        let mut app = bare_app(root.clone());
        app.add_plugins(InteractionPlugin).init_resource::<WorldOverlay>().init_resource::<Physics>().init_resource::<PhysicsStreaming>();
        let ws = WorldspaceId::from("made_up");
        let at = |x: f32, y: f32| WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(x, y, 0.0)), ..WorldTransform::IDENTITY };
        let placement = Placement {
            id: STOOL,
            base: RecordRef::new("stat", "made_up_stool"),
            model: None,
            transform: at(0.0, 0.3),
            class: PlacementClass::Static,
            flags: PlacementFlags::empty(),
        };
        let mut physics = app.world_mut().resource_mut::<Physics>();
        physics.insert(&ws, &BodyDesc::fixed(at(0.0, -0.5), ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
        let body = physics.insert(&ws, &BodyDesc::fixed(placement.transform, ShapeRef::Box(Vec3::splat(0.3)), Layer::STATIC));
        app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, STOOL, body);
        app.world_mut().resource_mut::<Furniture>().list(&ws, IVec3::ZERO, placement, Some(RecordId::new("stool")));
        app.world_mut().write_message(LoosenFurniture { placement: STOOL });
        app.world_mut().run_schedule(FixedUpdate);
        let mut physics = app.world_mut().resource_mut::<Physics>();
        let w = physics.world_mut(&ws).unwrap();
        assert!(w.set_layer(body, Layer::HELD) && w.set_pose(body, at(4.0, 1.7)));
        w.refresh_queries();

        save(&mut app);
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().placed(STOOL).is_none(), "the live overlay is as it was");
        load(&mut app);
        let to = app.world().resource::<WorldOverlay>().0.read().unwrap().placed(STOOL).expect("saved").1.transform.pos;
        assert!(at(4.0, 0.3).pos.delta_f32(to).length() < 0.01, "{to:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scripted_weather_and_the_seed_round_trip() {
        let root = temp_root("weather");
        let mut app = bare_app(root.clone());
        let mut state = sf_weather_bevy::sf_weather::WeatherState::new(0xBEEF);
        assert!(mw_weather::script::change_weather(&mut state, "Bitter Coast Region", 4, 30.5));
        assert!(!state.overrides.is_empty());
        app.insert_resource(WorldWeather(state.clone()));
        save(&mut app);

        app.insert_resource(WorldWeather::default());
        load(&mut app);
        assert_eq!(app.world().resource::<WorldWeather>().0, state, "seed and the ChangeWeather override are back");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_ring_barrel_and_fargoths_quest_round_trip() {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let db = Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db);
        let barrel = RecordId::new("chargen barrel fatigue");
        let quest = RecordId::new("ms_fargothring");
        let root = std::env::temp_dir().join(format!("bw-saves-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        // Take the ring barrel, finish Fargoth's quest, take a loose item, move the clock.
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(!mw_rpg_bevy::inventory::take_all(&mut rpg.state, &db, PlayerId::HOST, BARREL, &barrel, 1).is_empty());
        assert!(rpg.add_actor(FARGOTH, &RecordId::new("fargoth"), "Seyda Neen"));
        let (mut talk, mut view) = rpg.open(FARGOTH, &NoSheets).unwrap();
        rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(RecordId::new("ring")), &NoSheets);
        let yes = view.choices()[1].value;
        rpg.request(&mut talk, &mut view, &DialogueRequest::Choose(yes), &NoSheets);
        assert_eq!(rpg.state.world.quests.stage(&quest), 100);
        // Three rats died, one of them unseen by its script (`mw/deaths`).
        rpg.state.deaths.counts.insert(RecordId::new("rat_cave_fgrh"), 3);
        rpg.state.deaths.unseen.insert(ActorKey(0xF00 << 64 | 0xB));
        rpg.state.put_in.note(BARREL, RecordId::new("misc_com_bottle_01"));
        assert!(rpg.state.talked.0.contains(&FARGOTH));
        let before = rpg.state.clone();
        let mut app = app(root.clone(), rpg);
        app.world().resource::<WorldOverlay>().0.write().unwrap().remove(TAKEN);
        // Day 3, 18:00 (clock.md: integer game ms).
        app.world_mut().resource_mut::<GameClock>().now = sf_sky_bevy::GameInstant(3 * 86_400_000 + 64_800_000);

        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        let saved: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
        let report = saved[0].0.as_ref().expect("saved");
        assert!(report.per_owner.contains_key(OWNER) && report.per_owner.contains_key("sf"), "{:?}", report.per_owner);

        // Fresh state, then quickload.
        app.insert_resource(Rpg::new(db.clone()).unwrap()).insert_resource(WorldOverlay::default()).insert_resource(GameClock::default());
        app.world_mut().write_message(LoadRequest::latest(Some(SaveReason::Quick)));
        app.update();
        let loaded: Vec<_> = app.world_mut().resource_mut::<Messages<LoadDone>>().drain().collect();
        loaded[0].0.as_ref().expect("loaded");

        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        assert_eq!(rpg.state, before, "the whole RPG state round-trips");
        assert_eq!(rpg.state.world.quests.stage(&quest), 100);
        assert!(rpg.state.world.journal.for_quest(&quest).next().is_some(), "journal entries are back");
        assert!(mw_rpg_bevy::inventory::take_all(&mut rpg.state, &db, PlayerId::HOST, BARREL, &barrel, 1).is_empty(), "the barrel stays empty");
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().is_removed(TAKEN));
        assert_eq!(app.world().resource::<GameClock>().now, sf_sky_bevy::GameInstant(3 * 86_400_000 + 64_800_000));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Stats through the game's save path (stats.md "Saves"): the player's sheet in its
    /// `CharacterSave`, a touched NPC's in the overlay (`stats` blob) and back on its next spawn;
    /// an untouched NPC writes nothing; a character section without a sheet (a v2 save) rebuilds
    /// the player's from the record.
    #[test]
    fn player_and_npc_sheets_round_trip() {
        use bevy_ecs::system::RunSystemOnce;
        use sf_character_bevy::{Character, CharacterPlacement};
        use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatOp, StatOwner};
        use sf_stats_bevy::{StatRules, StatTableRes, Stats};

        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
        let db = Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db);
        let root = temp_root("stats");
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
        let (fargoth, guard) = (PlacementId(0xF00 << 64 | 0x2A), PlacementId(0xF00 << 64 | 0x2B));
        let npc = |id: &str, p: PlacementId| (Character::record("NPC_", RecordId::new(id)), CharacterPlacement(p));
        let spawn_npcs = |app: &mut App| {
            let a = app.world_mut().spawn(npc("fargoth", fargoth)).id();
            let b = app.world_mut().spawn(npc("imperial guard", guard)).id();
            app.world_mut().run_system_once(mw_rpg_bevy::stats::attach_actor_stats).unwrap();
            (a, b)
        };
        let (f, _) = spawn_npcs(&mut app);

        // Touch the player and Fargoth.
        let table = app.world().resource::<StatTableRes>().0.clone();
        let rules = app.world().resource::<StatRules>().0.clone();
        let t = app.world().resource::<mw_rpg_bevy::stats::MwStats>().table.clone();
        let cause = Cause { kind: CauseKind::Debug, source: None, tick: 1 };
        let touch = [
            StatOp::SetBase { stat: t.idx.attributes[0], value: 77.0 },
            StatOp::PoolAdjust { pool: t.idx.health, delta: -5.0, below_zero: false, above_max: false },
            StatOp::UseSkill { skill: t.idx.skills[5], use_kind: 0, scale: 1.0 },
        ];
        let player = |app: &mut App| {
            let mut q = app.world_mut().query::<(&mw_game_core::player::PlayerCharacter, &Stats)>();
            q.single(app.world()).unwrap().1.sheet.to_save(&table)
        };
        let fresh_player = player(&mut app);
        {
            let mut q = app.world_mut().query::<&mut Stats>();
            for mut s in q.iter_mut(app.world_mut()) {
                if matches!(s.owner, StatOwner::Player(_)) || s.owner == StatOwner::Actor(ActorKey(fargoth.0)) {
                    assert_eq!(s.apply(&table, &rules, &touch, cause, &mut Vec::new()), 0);
                }
            }
        }
        let (player_before, fargoth_before) = (player(&mut app), app.world().get::<Stats>(f).unwrap().sheet.to_save(&table));
        assert_ne!(player_before, fresh_player);
        save(&mut app);

        // Fresh state: new player sheet, no NPCs, empty overlay; then load and respawn.
        restore_player_sheet_fresh(&mut app);
        assert_eq!(player(&mut app), fresh_player);
        let mut q = app.world_mut().query_filtered::<Entity, With<CharacterPlacement>>();
        for e in q.iter(app.world()).collect::<Vec<_>>() {
            app.world_mut().despawn(e);
        }
        app.insert_resource(WorldOverlay::default());
        load(&mut app);
        assert_eq!(player(&mut app), player_before, "the player's sheet round-trips");
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
        assert!(overlay.state(fargoth, mw_rpg_bevy::stats::STATS_BLOB).is_some());
        assert!(overlay.state(guard, mw_rpg_bevy::stats::STATS_BLOB).is_none(), "an untouched NPC saves nothing");
        let (f, g) = spawn_npcs(&mut app);
        assert_eq!(app.world().get::<Stats>(f).unwrap().sheet.to_save(&table), fargoth_before, "Fargoth's sheet comes back on spawn");
        assert!(!app.world().get::<Stats>(g).unwrap().sheet.changed_since_init());

        // A character section from before stats (v2 → v3: `stats: None`) rebuilds the sheet.
        let mut old = host_character(app.world());
        old[0].stats = None;
        restore_characters(app.world_mut(), old);
        assert_eq!(player(&mut app), fresh_player);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Effects through the game's save path, no install (effects.md "Saves", E4): the player's
    /// fortify and drain in its `CharacterSave`, a creature's fortify in its overlay `effects`
    /// blob; after a load the modified values and the remaining durations are equal and the
    /// effects still expire on time; a character section without effects (a v3 save) and a
    /// placement without the blob load with none active.
    #[test]
    #[allow(clippy::float_cmp, clippy::too_many_lines, reason = "exact values: saves are logic; one round trip")]
    fn a_fortify_and_a_drain_survive_a_save_round_trip() {
        use std::time::Duration;

        use bevy_ecs::system::RunSystemOnce;
        use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
        use sf_character_bevy::{Character, CharacterPlacement};
        use sf_effects_bevy::sf_effects::{ArgRef, EffectEntry, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
        use sf_effects_bevy::{EffectCommand, EffectIds, Effects};
        use sf_stats_bevy::sf_stats::StatOwner;
        use sf_stats_bevy::{StatTableRes, Stats};

        let root = temp_root("effects");
        let db = mw_rpg_bevy::effects::test_records::db(&[("rat", 20)]);
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        let step = |app: &mut App, seconds: f64| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(seconds)));
        };
        app.add_plugins(TimePlugin).insert_resource(Time::<Fixed>::from_hz(60.0));
        step(&mut app, 1.0 / 60.0);
        mw_rpg_bevy::stats::add(&mut app, Some(db));
        app.update();
        let rat_at = PlacementId(0xF00 << 64 | 0x2C);
        let spawn_rat = |app: &mut App| {
            let e = app.world_mut().spawn((Character::record("CREA", RecordId::new("rat")), CharacterPlacement(rat_at))).id();
            app.world_mut().run_system_once(mw_rpg_bevy::stats::attach_actor_stats).unwrap();
            app.world_mut().flush();
            e
        };
        let rat = spawn_rat(&mut app);
        let (hero, rat_owner) = (StatOwner::Player(HOST_KEY), StatOwner::Actor(ActorKey(rat_at.0)));

        let fortify = sf_effects_bevy::sf_effects::EffectKey::new("FortifyAttribute");
        let drain = sf_effects_bevy::sf_effects::EffectKey::new("DrainAttribute");
        let entry = |effect: &sf_effects_bevy::sf_effects::EffectKey, seconds: f32, magnitude: f32| EffectEntry {
            effect: effect.clone(),
            arg: Some(ArgRef::Stat("strength".into())),
            range: Range::OnSelf,
            area: 0.0,
            duration: seconds,
            magnitude: (magnitude, magnitude),
        };
        let inflict = |record: &str, entries: Vec<EffectEntry>| EffectOp::Inflict {
            source: SourceRef { record: RecordId::new(record), item: None },
            class: SourceClass::Consumable,
            caster: None,
            entries: entries.into_iter().collect(),
            flags: InstanceFlags::default(),
            rolls: RollSeed(3),
        };
        app.world_mut().write_message(EffectCommand::new(hero, vec![inflict("p_hero", vec![entry(&fortify, 2.0, 10.0), entry(&drain, 1.0, 5.0)])]));
        app.world_mut().write_message(EffectCommand::new(rat_owner, vec![inflict("p_rat", vec![entry(&fortify, 2.0, 7.0)])]));
        for _ in 0..10 {
            app.update();
        }

        let table = app.world().resource::<StatTableRes>().0.clone();
        let str_idx = table.find("strength").unwrap();
        let read = |app: &mut App, owner: StatOwner| {
            let mut q = app.world_mut().query::<(&Stats, &Effects)>();
            let (s, fx) = q.iter(app.world()).find(|(s, _)| s.owner == owner).expect("the character");
            let left: Vec<_> = fx.active.sources().iter().flat_map(|s| &s.effects).map(|e| e.duration.map(|d| d - e.elapsed)).collect();
            (s.view(&table).modified(str_idx), left)
        };
        let (hero_before, rat_before) = (read(&mut app, hero), read(&mut app, rat_owner));
        let base_str = read(&mut app, hero).0 - 5.0;
        assert_eq!(rat_before.0, 27.0);
        assert_eq!(hero_before.1, [Some(110), Some(50)]);
        let ids_before = *app.world().resource::<EffectIds>();

        // Save with time stopped, then a fresh state: new player, no creature, empty overlay. The
        // creature is parked (CW-9: its worldspace left, `Disabled`): a resident actor saves all the same.
        step(&mut app, 0.0);
        app.world_mut().entity_mut(rat).insert(bevy_ecs::entity_disabling::Disabled);
        save(&mut app);
        restore_player_sheet_fresh(&mut app);
        assert!(app.world_mut().query::<&Effects>().iter(app.world()).all(|fx| fx.owner != hero || fx.active.is_empty()));
        app.world_mut().despawn(rat);
        app.insert_resource(WorldOverlay::default()).insert_resource(EffectIds::default());
        load(&mut app);
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().state(rat_at, mw_rpg_bevy::effects::EFFECTS_BLOB).is_some());
        spawn_rat(&mut app);
        assert_eq!(read(&mut app, hero), hero_before, "the player's modified Strength and remaining durations");
        assert_eq!(read(&mut app, rat_owner), rat_before, "the creature's, from its overlay blob");
        assert_eq!(*app.world().resource::<EffectIds>(), ids_before, "the counter is back");

        // Time runs again: the drain ends 50 ticks on, the fortifies 110.
        step(&mut app, 1.0 / 60.0);
        for _ in 0..49 {
            app.update();
        }
        assert_eq!(read(&mut app, hero).0, base_str + 5.0);
        app.update();
        assert_eq!(read(&mut app, hero).0, base_str + 10.0, "the drain ended on time");
        for _ in 0..60 {
            app.update();
        }
        assert_eq!((read(&mut app, hero).0, read(&mut app, rat_owner).0), (base_str, 20.0), "the fortifies ended on time");

        // A v3 character section (no effects) loads with none active.
        let mut old = host_character(app.world());
        old[0].effects = None;
        restore_characters(app.world_mut(), old);
        assert!(read(&mut app, hero).1.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[allow(clippy::float_cmp, reason = "exact values: saves are logic")]
    fn abilities_survive_a_save_round_trip_once() {
        use std::time::Duration;

        use bevy_ecs::system::RunSystemOnce;
        use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
        use mw_rpg_bevy::effects::test_records::{NPC, SIGN};
        use sf_character_bevy::{Character, CharacterPlacement};
        use sf_effects_bevy::{EffectIds, Effects};
        use sf_stats_bevy::sf_stats::StatOwner;
        use sf_stats_bevy::{StatTableRes, Stats};

        let root = temp_root("abilities");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        let step = |app: &mut App, seconds: f64| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(seconds)));
        };
        app.add_plugins(TimePlugin).insert_resource(Time::<Fixed>::from_hz(60.0));
        app.insert_resource(PlayerIdentity { birthsign: Some(RecordId::new(SIGN)), ..PlayerIdentity::default() });
        step(&mut app, 1.0 / 60.0);
        mw_rpg_bevy::stats::add(&mut app, Some(db));
        app.update();
        let npc_at = PlacementId(0xF00 << 64 | 0x3D);
        let spawn_npc = |app: &mut App| {
            let e = app.world_mut().spawn((Character::record("NPC_", RecordId::new(NPC)), CharacterPlacement(npc_at))).id();
            app.world_mut().run_system_once(mw_rpg_bevy::stats::attach_actor_stats).unwrap();
            app.world_mut().flush();
            e
        };
        let npc = spawn_npc(&mut app);
        for _ in 0..3 {
            app.update();
        }
        let (hero, npc_owner) = (StatOwner::Player(HOST_KEY), StatOwner::Actor(ActorKey(npc_at.0)));
        let table = app.world().resource::<StatTableRes>().0.clone();
        let idx = |k: &str| table.find(k).unwrap();
        // Strength (effective base, modified), magicka (max, current), Resist Fire, active
        // sources, book.
        let read = |app: &mut App, owner: StatOwner| {
            let mut q = app.world_mut().query::<(&Stats, &Effects)>();
            let (s, fx) = q.iter(app.world()).find(|(s, _)| s.owner == owner).expect("the character");
            let v = s.view(&table);
            let records: Vec<_> = fx.active.sources().iter().map(|s| s.source.record.clone()).collect();
            let values = [v.effective_base(idx("strength")), v.modified(idx("strength")), v.max(idx("magicka")), v.current(idx("magicka")), v.modified(idx("resistfire"))];
            (values, records, fx.book.known().to_vec())
        };
        let (hero_before, npc_before) = (read(&mut app, hero), read(&mut app, npc_owner));
        assert_eq!(hero_before.0, [50.0, 50.0, 60.0, 60.0, 50.0], "race and birthsign abilities");
        assert_eq!(npc_before.0[..2], [45.0, 45.0], "race and record abilities");
        assert_eq!((hero_before.1.len(), npc_before.1.len()), (2, 2));

        // Save, then a fresh state (a new player relearns its start spells; no NPC, empty
        // overlay), then load: the saved sets come back, nothing is learned on top.
        step(&mut app, 0.0);
        save(&mut app);
        restore_player_sheet_fresh(&mut app);
        app.world_mut().despawn(npc);
        app.insert_resource(WorldOverlay::default()).insert_resource(EffectIds::default());
        load(&mut app);
        let blob = app.world().resource::<WorldOverlay>().0.read().unwrap().state(npc_at, mw_rpg_bevy::stats::STATS_BLOB).is_some();
        assert!(!blob, "the NPC's sheet is untouched: only its effects blob is saved");
        spawn_npc(&mut app);
        assert_eq!(read(&mut app, hero), hero_before, "the player's Strength 50, not 60");
        assert_eq!(read(&mut app, npc_owner), npc_before, "the NPC's Strength 45, not 50");
        step(&mut app, 1.0 / 60.0);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!((read(&mut app, hero), read(&mut app, npc_owner)), (hero_before, npc_before), "and stays so");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Pool fortifies through the game's save path: an ability's Fortify Magicka learned in play
    /// (a `Permanent` modifier on the derived pool, re-registered without shifting again) with
    /// magicka partly spent, and a temporary Fortify Health (the current over the max): equal
    /// after a load, the fortify still ends on time, and `Forget` still takes the 20 off.
    #[test]
    #[allow(clippy::float_cmp, reason = "exact values: saves are logic")]
    fn pool_fortifies_survive_a_save_round_trip() {
        use std::time::Duration;

        use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
        use mw_rpg_bevy::effects::test_records::{HEAL_SPELL, POOL_ABILITY};
        use sf_effects_bevy::sf_effects::{EffectEntry, EffectKey, EffectOp, InstanceFlags, Range, RollSeed, SourceClass, SourceRef};
        use sf_effects_bevy::{EffectCommand, EffectIds, Effects};
        use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
        use sf_stats_bevy::{StatCommand, StatTableRes, Stats};

        let root = temp_root("pool-fortify");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        let step = |app: &mut App, seconds: f64| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(seconds)));
        };
        app.add_plugins(TimePlugin).insert_resource(Time::<Fixed>::from_hz(60.0));
        step(&mut app, 1.0 / 60.0);
        mw_rpg_bevy::stats::add(&mut app, Some(db));
        app.update();
        let hero = StatOwner::Player(HOST_KEY);
        let table = app.world().resource::<StatTableRes>().0.clone();
        let (magicka, health) = (table.find("magicka").unwrap(), table.find("health").unwrap());
        // (magicka max, current, health max, current, active source records)
        let read = |app: &mut App| {
            let mut q = app.world_mut().query::<(&Stats, &Effects)>();
            let (s, fx) = q.iter(app.world()).find(|(s, _)| s.owner == hero).expect("the player");
            let v = s.view(&table);
            let records: Vec<_> = fx.active.sources().iter().map(|s| s.source.record.to_string()).collect();
            ([v.max(magicka), v.current(magicka), v.max(health), v.current(health)], records)
        };
        let full = read(&mut app).0;
        assert_eq!(full[..2], [40.0, 40.0]);

        let fortify = EffectEntry {
            effect: EffectKey::new("FortifyHealth"),
            arg: None,
            range: Range::OnSelf,
            area: 0.0,
            duration: 2.0,
            magnitude: (30.0, 30.0),
        };
        let potion = EffectOp::Inflict {
            source: SourceRef { record: RecordId::new("p_hero"), item: None },
            class: SourceClass::Consumable,
            caster: None,
            entries: [fortify].into_iter().collect(),
            flags: InstanceFlags::default(),
            rolls: RollSeed(3),
        };
        let learn = EffectOp::Learn { source: RecordId::new(POOL_ABILITY) };
        // As a spell bought from a seller.
        let bought = EffectOp::Learn { source: RecordId::new(HEAL_SPELL) };
        app.world_mut().write_message(EffectCommand::new(hero, vec![learn, bought, potion]));
        app.update();
        let spend = StatOp::PoolSetCurrent { pool: magicka, value: 30.0 };
        app.world_mut().write_message(StatCommand::new(hero, CauseKind::Debug, vec![spend]));
        for _ in 0..9 {
            app.update();
        }
        let before = read(&mut app);
        assert_eq!(before.0, [60.0, 30.0, full[2], full[3] + 30.0]);

        step(&mut app, 0.0);
        save(&mut app);
        restore_player_sheet_fresh(&mut app);
        app.insert_resource(WorldOverlay::default()).insert_resource(EffectIds::default());
        load(&mut app);
        assert_eq!(read(&mut app), before, "magicka 30 / 60 and health over its max, not shifted twice");
        let mut books = app.world_mut().query::<(&Stats, &Effects)>();
        let (_, fx) = books.iter(app.world()).find(|(s, _)| s.owner == hero).expect("the player");
        assert!(fx.book.knows(&RecordId::new(HEAL_SPELL)), "still known");

        // The fortify ends 110 ticks on; the ability stays until forgotten.
        step(&mut app, 1.0 / 60.0);
        for _ in 0..110 {
            app.update();
        }
        assert_eq!(read(&mut app).0, [60.0, 30.0, full[2], full[3]]);
        let forget = EffectOp::Forget { source: RecordId::new(POOL_ABILITY) };
        app.world_mut().write_message(EffectCommand::new(hero, vec![forget]));
        app.update();
        assert_eq!(read(&mut app).0, [40.0, 10.0, full[2], full[3]]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Adapter A5a: a power cast through the host's `CastRequest` records its use on the world
    /// clock; the use survives a save round trip, so a recast right after the load is refused
    /// (24 game hours, `spells.cpp` `canUsePower`) and spends nothing.
    #[test]
    #[allow(clippy::float_cmp, reason = "exact values: saves are logic")]
    fn a_used_power_still_recharges_after_a_save_round_trip() {
        use std::time::Duration;

        use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
        use mw_rpg_bevy::cast::CastRequest;
        use mw_rpg_bevy::effects::test_records::RACE_POWER;
        use sf_effects_bevy::sf_effects::GameMinutes;
        use sf_effects_bevy::{EffectClock, EffectIds, Effects};
        use sf_rpg::PlayerId;
        use sf_stats_bevy::sf_stats::StatOwner;
        use sf_stats_bevy::{StatTableRes, Stats};

        let root = temp_root("power-recharge");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        app.add_plugins(TimePlugin)
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        mw_rpg_bevy::stats::add(&mut app, Some(db));
        app.update();
        let hero = StatOwner::Player(HOST_KEY);
        let power = RecordId::new(RACE_POWER);
        let table = app.world().resource::<StatTableRes>().0.clone();
        let magicka = table.find("magicka").unwrap();
        // (magicka current, the power's last use)
        let read = |app: &mut App| {
            let mut q = app.world_mut().query::<(&Stats, &Effects)>();
            let (s, fx) = q.iter(app.world()).find(|(s, _)| s.owner == hero).expect("the player");
            (s.view(&table).current(magicka), fx.book.power_used(&power))
        };
        let cast = |app: &mut App| {
            let request = CastRequest { player: PlayerId::HOST, source: power.clone(), target: None };
            app.world_mut().write_message(request);
            for _ in 0..3 {
                app.update();
            }
        };
        assert_eq!(read(&mut app), (40.0, None));
        cast(&mut app);
        let clock = app.world().resource::<EffectClock>().0;
        let used = read(&mut app);
        assert_eq!(used, (35.0, Some(clock)), "cost 5, used now");

        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        save(&mut app);
        restore_player_sheet_fresh(&mut app);
        app.insert_resource(WorldOverlay::default()).insert_resource(EffectIds::default());
        load(&mut app);
        assert_eq!(read(&mut app), used, "the use is kept");

        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        cast(&mut app);
        assert_eq!(read(&mut app), used, "refused while recharging: nothing spent");
        assert!(app.world().resource::<EffectClock>().0 < GameMinutes(clock.0 + GameMinutes::DAY.0));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// DQ-4b2a's fixture: `dq_start` (journals `dq_q` 10 once, guarded by its local `done`) on
    /// the start list (`SSCR`), the `dq_q` journal with its stage 10; `with_script: false` drops
    /// the script record (content changed since the save).
    fn script_records(with_script: bool) -> sf_records::RecordDb {
        script_records_in(with_script).0
    }

    /// [`script_records`] and its source, for fixtures that add to it.
    fn script_records_in(with_script: bool) -> (sf_records::RecordDb, sf_records::SourceId) {
        use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Script, StartScript};
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        if with_script {
            let text = "Begin dq_start
short done
if ( done == 0 )
	Journal \"dq_q\" 10
	set done to 1
endif
End
";
            let script = Script { id: "dq_start".into(), text: text.into(), ..Default::default() };
            db.define(src, RecordId::new("dq_start"), script).unwrap();
        }
        let start = StartScript { id: "0".into(), script: "dq_start".into(), ..Default::default() };
        db.define(src, RecordId::new("0"), start).unwrap();
        let dial = Dialogue { id: "dq_q".into(), dialogue_type: DialogueType2::Journal, ..Default::default() };
        let mut stage = DialogueInfo { id: "dq_q10".into(), text: "It began.".into(), ..Default::default() };
        stage.data.disposition = 10;
        db.define(src, mw_records::keys::info(&dial, &stage), stage).unwrap();
        db.define(src, RecordId::new("dq_q"), dial).unwrap();
        (db, src)
    }

    /// The chest in the start cell and the one far away (DQ-5b1's shape).
    const NEAR: u32 = 1;
    const FAR: u32 = 2;

    /// [`script_records`] with its global, plus DQ-5b1's local shape: `dq_obj` (counts its runs
    /// in its local `n`) on the container `dq_chest`, chest [`NEAR`] in exterior (0, 0), [`FAR`]
    /// in (5, 5); `with_local: false` drops `dq_obj`'s record (the chests still name it).
    fn local_records(with_local: bool) -> sf_records::RecordDb {
        use tes3::esp::{Cell, Container, Reference, Script};
        let (mut db, src) = script_records_in(true);
        if with_local {
            let text = "Begin dq_obj\nshort n\nset n to n + 1\nEnd\n";
            let script = Script { id: "dq_obj".into(), text: text.into(), ..Default::default() };
            db.define(src, RecordId::new("dq_obj"), script).unwrap();
        }
        let chest = Container { id: "dq_chest".into(), script: "dq_obj".into(), ..Default::default() };
        db.define(src, RecordId::new("dq_chest"), chest).unwrap();
        for (grid, refr_index) in [((0, 0), NEAR), ((5, 5), FAR)] {
            let mut cell = Cell::default();
            cell.data.grid = grid;
            let r = Reference { mast_index: 0, refr_index, id: "dq_chest".into(), ..Reference::default() };
            cell.references.insert((0, refr_index), r);
            db.define(src, mw_records::keys::exterior(grid), cell).unwrap();
        }
        db
    }

    fn chest(refr_index: u32) -> LocalKey {
        LocalKey::Placement(mw_world::ids::placement_id("test", refr_index).0)
    }

    /// The chest's live instance: (running, `n`).
    fn live(app: &App, refr_index: u32) -> Option<(bool, f64)> {
        let scripts = app.world().resource::<GlobalScripts>();
        scripts.locals().get(chest(refr_index)).map(|i| (!i.paused, i.locals.0[0]))
    }

    /// `n` ticks with the player in `centre` (the game writes it from the player's cell).
    fn tick_at(app: &mut App, centre: &RegionCell, n: usize) {
        app.world_mut().resource_mut::<GlobalScripts>().set_region_centre(Some(centre.clone()));
        tick_scripts(app, n);
    }

    /// A fresh new game over `db`: its `Rpg` and its globals (start list started, nothing run).
    fn new_game(app: &mut App, db: &Arc<sf_records::RecordDb>) {
        let mut rpg = Rpg::new(db.clone()).unwrap();
        app.insert_resource(GlobalScripts::new_game(&mut rpg)).insert_resource(rpg);
    }

    /// `n` global ticks (the game runs them on `FixedUpdate`).
    fn tick_scripts(app: &mut App, n: usize) {
        app.world_mut().resource_scope(|world, mut scripts: Mut<GlobalScripts>| {
            let mut rpg = world.resource_mut::<Rpg>();
            for _ in 0..n {
                scripts.tick(&mut rpg, &NoSheets);
            }
        });
    }

    /// `dq_start`'s (running, locals), when it has an instance.
    type Instance = Option<(bool, Vec<f64>)>;

    /// `dq_start`'s instance and the `dq_q` journal's stages.
    fn script_state(app: &App) -> (Instance, Vec<Option<i32>>) {
        let scripts = app.world().resource::<GlobalScripts>();
        let instance = scripts.instances().get("dq_start").map(|i| (i.running, i.locals.0.clone()));
        let quest = RecordId::new("dq_q");
        let stages = app.world().resource::<Rpg>().state.world.journal.for_quest(&quest).map(|e| e.stage).collect();
        (instance, stages)
    }

    /// `mw/scripts` (DQ-4b2b): a start-list global that ran (its guard `done` = 1) is back
    /// running with `done` = 1 over a fresh new game (instance reset, `done` = 0), and its
    /// journal line is not added a second time on the next ticks.
    #[test]
    fn a_running_global_and_its_locals_survive_a_save_round_trip() {
        let root = temp_root("scripts");
        let db = Arc::new(script_records(true));
        let mut app = bare_app(root.clone());
        new_game(&mut app, &db);
        tick_scripts(&mut app, 3);
        let ran = (Some((true, vec![1.0])), vec![Some(10)]);
        assert_eq!(script_state(&app), ran, "ran once, guard set");
        save(&mut app);

        new_game(&mut app, &db);
        assert_eq!(script_state(&app), (Some((true, vec![0.0])), vec![]), "a fresh new game");
        load(&mut app);
        assert_eq!(script_state(&app), ran, "running, done = 1, the journal line back");
        assert!(app.world().resource::<GlobalScripts>().load_reports().is_empty());
        tick_scripts(&mut app, 3);
        assert_eq!(script_state(&app), ran, "the guard holds: no second journal line");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A save whose global is gone from the content loads with one report and no instance; a
    /// save from before the section (no globals resource when saved) restarts the start list.
    #[test]
    fn a_removed_global_loads_with_one_report_and_an_old_save_restarts_the_start_list() {
        let root = temp_root("scripts-gone");
        let db = Arc::new(script_records(true));
        let mut app = bare_app(root.clone());
        new_game(&mut app, &db);
        tick_scripts(&mut app, 1);
        save(&mut app);

        new_game(&mut app, &Arc::new(script_records(false)));
        load(&mut app);
        let scripts = app.world().resource::<GlobalScripts>();
        assert!(scripts.instances().get("dq_start").is_none(), "dropped");
        let reports: Vec<_> = scripts.load_reports().iter().map(|r| format!("{r:?}")).collect();
        assert_eq!(reports, [r#"UnknownScript { script: "dq_start" }"#]);
        tick_scripts(&mut app, 2);

        app.world_mut().remove_resource::<GlobalScripts>();
        save(&mut app);
        new_game(&mut app, &db);
        tick_scripts(&mut app, 1);
        load(&mut app);
        let (instance, _) = script_state(&app);
        assert_eq!(instance, Some((true, vec![0.0])), "the start list again, not yet run");
        assert!(app.world().resource::<GlobalScripts>().load_reports().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `mw/scripts` v2 (DQ-5c): a local in the region that counted to 3 is back at 3 and running
    /// over a fresh new game (whose own instance had restarted at 1), and keeps counting.
    #[test]
    fn a_live_local_and_its_locals_survive_a_save_round_trip() {
        let root = temp_root("locals");
        let db = Arc::new(local_records(true));
        let start = RegionCell::Exterior(0, 0);
        let mut app = bare_app(root.clone());
        new_game(&mut app, &db);
        tick_at(&mut app, &start, 3);
        assert_eq!(live(&app, NEAR), Some((true, 3.0)));
        save(&mut app);

        new_game(&mut app, &db);
        tick_at(&mut app, &start, 1);
        assert_eq!(live(&app, NEAR), Some((true, 1.0)), "a fresh new game");
        load(&mut app);
        assert_eq!(live(&app, NEAR), Some((true, 3.0)), "restored, running");
        let scripts = app.world().resource::<GlobalScripts>();
        assert!(scripts.local_load_reports().is_empty() && scripts.load_reports().is_empty());
        tick_at(&mut app, &start, 2);
        assert_eq!(live(&app, NEAR), Some((true, 5.0)), "the next sync keeps it: it counts on");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A parked instance (its chest left the region) keeps its locals through a save and a load
    /// and resumes with them when the player comes back; a restored live instance outside the
    /// player's region is parked with its locals at the next sync.
    #[test]
    fn a_parked_local_survives_a_save_round_trip_and_resumes_on_return() {
        let root = temp_root("locals-parked");
        let db = Arc::new(local_records(true));
        let (start, far) = (RegionCell::Exterior(0, 0), RegionCell::Exterior(5, 5));
        let mut app = bare_app(root.clone());
        new_game(&mut app, &db);
        tick_at(&mut app, &start, 2);
        tick_at(&mut app, &far, 1);
        assert_eq!((live(&app, NEAR), live(&app, FAR)), (None, Some((true, 1.0))), "near parked at 2");
        save(&mut app);

        new_game(&mut app, &db);
        load(&mut app);
        assert_eq!((live(&app, NEAR), live(&app, FAR)), (None, Some((true, 1.0))), "near still parked");
        tick_at(&mut app, &far, 1);
        assert_eq!((live(&app, NEAR), live(&app, FAR)), (None, Some((true, 2.0))));
        tick_at(&mut app, &start, 1);
        assert_eq!((live(&app, NEAR), live(&app, FAR)), (Some((true, 3.0)), None), "near resumed from 2");

        load(&mut app);
        tick_at(&mut app, &start, 1);
        assert_eq!(live(&app, NEAR), Some((true, 3.0)), "loaded parked, back in the region: from 2");
        assert_eq!(live(&app, FAR), None, "the loaded live one outside the region is parked");
        tick_at(&mut app, &far, 1);
        assert_eq!(live(&app, FAR), Some((true, 2.0)), "with its locals: from 1");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A v1 save (globals only, as DQ-4b2b wrote it) migrates: the global is back with its
    /// locals, the locals start fresh as the region syncs.
    #[test]
    fn a_v1_scripts_save_loads_its_globals_and_starts_the_locals_fresh() {
        let root = temp_root("locals-v1");
        let db = Arc::new(local_records(true));
        let start = RegionCell::Exterior(0, 0);
        let mut old = App::new();
        old.add_plugins(SfSavePlugin { config: SaveConfig { root: root.clone(), background: false, ..Default::default() } });
        old.add_save_section(SaveSection::value(
            SectionKey::new(OWNER, SCRIPTS).expect("valid key"),
            1,
            |w: &World| w.get_resource::<GlobalScripts>().zip(w.get_resource::<Rpg>()).map(|(g, rpg)| Some(g.snapshot(rpg).globals)),
            |_: &mut World, _: Option<mw_rpg_bevy::dialogue::GlobalsSnapshot>| {},
        ));
        new_game(&mut old, &db);
        tick_at(&mut old, &start, 3);
        assert_eq!(live(&old, NEAR), Some((true, 3.0)));
        save(&mut old);

        let mut app = bare_app(root.clone());
        new_game(&mut app, &db);
        // The same world (the old build's session), so `latest` finds its quicksave.
        let world_id = old.world().resource::<SaveSession>().world_id;
        app.world_mut().resource_mut::<SaveSession>().world_id = world_id;
        assert_eq!(script_state(&app).0, Some((true, vec![0.0])), "a fresh new game");
        load(&mut app);
        assert_eq!(script_state(&app).0, Some((true, vec![1.0])), "the global's guard is back");
        let scripts = app.world().resource::<GlobalScripts>();
        assert!(scripts.locals().is_empty(), "v1 saved no local");
        assert!(scripts.local_load_reports().is_empty() && scripts.load_reports().is_empty());
        tick_at(&mut app, &start, 1);
        assert_eq!(live(&app, NEAR), Some((true, 1.0)), "started zeroed, ran once");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A save whose local script is gone from the content: one report per instance (the live
    /// one, then the parked one), each with its key; neither is restored.
    #[test]
    fn a_removed_local_script_loads_with_one_report_per_instance() {
        let root = temp_root("locals-gone");
        let mut app = bare_app(root.clone());
        new_game(&mut app, &Arc::new(local_records(true)));
        tick_at(&mut app, &RegionCell::Exterior(0, 0), 1);
        tick_at(&mut app, &RegionCell::Exterior(5, 5), 1);
        save(&mut app);

        new_game(&mut app, &Arc::new(local_records(false)));
        load(&mut app);
        let scripts = app.world().resource::<GlobalScripts>();
        assert!(scripts.locals().is_empty());
        let reports: Vec<_> = scripts.local_load_reports().iter().map(|(k, r)| (*k, format!("{r:?}"))).collect();
        let gone = r#"UnknownScript { script: "dq_obj" }"#.to_owned();
        assert_eq!(reports, [(chest(FAR), gone.clone()), (chest(NEAR), gone)]);
        assert!(scripts.load_reports().is_empty(), "the global is unaffected");
        tick_at(&mut app, &RegionCell::Exterior(0, 0), 1);
        assert_eq!(live(&app, NEAR), None, "no record: nothing runs");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn restore_player_sheet_fresh(app: &mut App) {
        mw_rpg_bevy::stats::restore_player_sheet(app.world_mut(), HOST_KEY, None, None);
    }

    /// Deaths are saved (save.md "Dead actors"): a killed NPC's death (the overlay's fact, written by the walkers when
    /// its `Dead` lands), where its body came to rest, its searched marker and its looted store come back after a save,
    /// a fresh state and a load; spawned again (dressed) it is laid out dead there, a living NPC beside it is not. A
    /// save with no fact in it (one from before deaths were kept: the overlay section is unchanged) loads with nobody
    /// dead.
    #[test]
    #[allow(clippy::too_many_lines)] // one round trip, read top to bottom
    fn a_killed_npc_stays_dead_with_its_looted_store_after_a_load() {
        use bevy_math::{DVec3, IVec3, Quat, Vec3};
        use bevy_transform::components::Transform;
        use mw_rpg_bevy::body_loot::SEARCHED_BLOB;
        use mw_rpg_bevy::effects::test_records::NPC;
        use mw_walkers_bevy::physics::{Dead, Kill, kills};
        use mw_walkers_bevy::poses::{ActorPoseHook, ResidentActors};
        use mw_walkers_bevy::walkers::ActorSpace;
        use sf_character_bevy::death::{CharacterDied, DeathFact, DiedBefore, death_of, mark_died_before};
        use sf_character::Readiness;
        use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, CharacterReadiness, OutfitCacheKey, SmoothBodies};
        use sf_coords::{WorldPos, WorldTransform};
        use sf_rpg::{Attrs, CharacterRpg};
        use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, RecordRef, WorldspaceId};
        use sf_world_bevy::{ActivateCx, PlacementSpawner, SpawnCx, WorldspaceRoot};

        /// The pose hook's inner spawner: spawns nothing.
        struct Nothing;
        impl PlacementSpawner for Nothing {
            fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
                0
            }
        }
        let ws = WorldspaceId::new("test_exterior");
        let fell_at = WorldPos::from_f64(DVec3::new(10.0, 0.0, 10.0));
        // Where the ragdoll brought it to rest: 3 m on and 2 m down from where it fell.
        let slid = Vec3::new(3.0, -2.0, 0.0);
        let rest = fell_at.offset(slid);
        // A dressed body of `p` under a cell at `fell_at`, its rig `rig` from its root.
        let dressed = |app: &mut App, p: PlacementId, rig: Vec3| {
            let world = app.world_mut();
            let root = world.spawn((WorldspaceRoot { id: ws.clone(), layer: 0 }, Transform::IDENTITY)).id();
            let (coord, local) = sf_world_bevy::to_grid(fell_at);
            let cell = world.spawn((coord, local, ChildOf(root))).id();
            let key = OutfitCacheKey { skeleton: "meshes/base_anim.nif".into(), outfit: sf_character::OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
            let rig = world.spawn((Transform::from_translation(rig), ChildOf(cell))).id();
            let body = CharacterBody { body: rig, skeleton: key.skeleton.clone(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
            let e = world.spawn((Character::record("NPC_", RecordId::new(NPC)), CharacterPlacement(p), body, ActorSpace(ws.clone()), Transform::IDENTITY, ChildOf(cell))).id();
            world.entity_mut(rig).insert(ChildOf(e));
            e
        };

        let root = temp_root("deaths");
        let db = mw_rpg_bevy::effects::test_records::spell_db(&[]);
        let mut app = app(root.clone(), Rpg::new(db.clone()).unwrap());
        app.insert_resource(sf_world_bevy::OverlayReset { now_ms: 7_000, ..Default::default() })
            .init_resource::<ResidentActors>()
            .add_message::<Kill>()
            .add_message::<CharacterDied>()
            .add_systems(Update, ((mark_died_before, mw_walkers_bevy::deaths::lay_out_dead, kills).chain(), mw_walkers_bevy::deaths::remember_deaths));
        let (dead_at, living_at) = (PlacementId(0xDEAD << 64 | 1), PlacementId(0xDEAD << 64 | 2));
        let npc = |app: &mut App, p: PlacementId| app.world_mut().spawn((Character::record("NPC_", RecordId::new(NPC)), CharacterPlacement(p), Transform::IDENTITY)).id();
        let death = |app: &App, p: PlacementId| death_of(&app.world().resource::<WorldOverlay>().0.read().unwrap(), p);
        let fresh = |app: &mut App| {
            let mut q = app.world_mut().query_filtered::<Entity, With<CharacterPlacement>>();
            for e in q.iter(app.world()).collect::<Vec<_>>() {
                app.world_mut().despawn(e);
            }
            app.insert_resource(WorldOverlay::default()).insert_resource(Rpg::new(db.clone()).unwrap());
        };
        let spawned_dead = |app: &mut App| {
            let (dead, living) = (npc(app, dead_at), npc(app, living_at));
            app.update();
            app.update();
            (app.world().get::<DiedBefore>(dead).copied(), app.world().get::<DiedBefore>(living).copied())
        };

        // Its cell is Active (its placement listed), so the save writes where it lies.
        let listed = Placement {
            id: dead_at,
            base: RecordRef::new("NPC_", NPC),
            model: None,
            transform: WorldTransform { pos: fell_at, rotation: Quat::IDENTITY, scale: Vec3::ONE },
            class: PlacementClass::Actor,
            flags: PlacementFlags::empty(),
        };
        let cell_entity = app.world_mut().spawn_empty().id();
        let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity, discard: false };
        ActorPoseHook(Arc::new(Nothing)).activate(app.world_mut(), &cx, &IndexedPlacement { placement: listed, radius: 0.5 });
        let killed = dressed(&mut app, dead_at, Vec3::ZERO);
        npc(&mut app, living_at);
        app.update();
        let mut looted = CharacterRpg::default();
        let _ = looted.loadout.add(RecordId::new("gold_001"), 7, Attrs::new());
        app.world_mut().resource_mut::<Rpg>().state.inventories.insert(ActorKey(dead_at.0), looted.clone());
        app.world_mut().entity_mut(killed).insert((Dead, CharacterReadiness(Readiness::Drawn)));
        app.update();
        let died = Some(DeathFact { died_ms: 7_000 });
        assert_eq!((death(&app, dead_at), death(&app, living_at)), (died, None));
        // Searched, and its ragdoll slid it down a slope before the save.
        app.world().resource::<WorldOverlay>().0.write().unwrap().set_state(dead_at, SEARCHED_BLOB, Vec::new());
        let rig = app.world().get::<CharacterBody>(killed).unwrap().body;
        app.world_mut().get_mut::<Transform>(rig).unwrap().translation = slid;

        save(&mut app);
        fresh(&mut app);
        assert_eq!(death(&app, dead_at), None, "a fresh state");
        load(&mut app);
        assert_eq!((death(&app, dead_at), death(&app, living_at)), (died, None), "the death came back");
        assert_eq!(app.world().resource::<Rpg>().state.inventories.get(&ActorKey(dead_at.0)), Some(&looted), "its looted store too");
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
        assert!(overlay.state(dead_at, SEARCHED_BLOB).is_some(), "still searched");
        let (_, lies) = overlay.placed(dead_at).expect("its resting place saved");
        assert!(lies.transform.pos.delta_f32(rest).length() < 1e-4, "where it came to rest: {:?}", lies.transform.pos);
        assert_eq!(spawned_dead(&mut app), (died.map(DiedBefore), None), "spawned again: dead stays dead, the living one lives");
        let again = dressed(&mut app, dead_at, Vec3::ZERO);
        app.update();
        app.update();
        assert!(app.world().get::<Dead>(again).is_some(), "laid out dead");
        assert_eq!(app.world().get::<CharacterReadiness>(again), Some(&CharacterReadiness(Readiness::Drawn)), "its weapon out, as it died");

        // A save with no death in it.
        fresh(&mut app);
        save(&mut app);
        load(&mut app);
        assert_eq!(death(&app, dead_at), None);
        assert_eq!(spawned_dead(&mut app), (None, None), "nobody dead");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A made-up land with one place at its middle, and what the game's `map_ui` adds of the framework.
    fn map_app(root: PathBuf) -> App {
        use sf_map::{CompassRule, DiscoverRule, LocKey, MapBook, MapLayer, MapPlace, PlaceKind, Rect2};
        use sf_records::RecordId;

        let id = RecordId::new;
        let layer = MapLayer { id: land(), bounds_m: Rect2::new(Vec2::ZERO, Vec2::splat(1024.0)), reveal_cell_m: None, m_per_px: 4.0, style: id("ink") };
        let kind = PlaceKind {
            icon: String::new(),
            label_class: String::new(),
            label_priority: 1,
            zoom_min: None,
            zoom_max: None,
            compass: CompassRule::Never,
            reveals_footprint: false,
        };
        let place = MapPlace {
            id: id("mill"),
            layer: land(),
            name: LocKey("mill".into()),
            match_name: "mill".into(),
            kind: id("spot"),
            pos: MILL,
            footprint: None,
            region: None,
            discover: DiscoverRule::Near { radius_m: Some(50.0) },
        };
        let params = sf_map::MapParams::default();
        let (book, issues) = MapBook::build([(land().0, layer)], [(id("spot"), kind)], [(id("mill"), place)], [], [], &params);
        assert_eq!(issues, []);
        let mut app = bare_app(root);
        app.add_plugins(sf_map_bevy::MapPlugin).insert_resource(sf_map_bevy::MapBookRes(book));
        app
    }

    const MILL: Vec2 = Vec2::splat(500.0);

    fn land() -> sf_map::MapLayerId {
        sf_map::MapLayerId::new("made.up.land")
    }

    fn explore(app: &mut App, at: Vec2) {
        app.world_mut().resource_mut::<sf_map_bevy::MapMarks>().here = Some(sf_map_bevy::MapSpot { layer: land(), at });
        app.world_mut().resource_mut::<sf_map_bevy::MapExplorers>().set(PlayerId::HOST, land(), at);
        app.world_mut().run_schedule(FixedUpdate);
    }

    /// Whether the mill is known, and whether the land at `at` is uncovered.
    fn known(app: &App, at: Vec2) -> (bool, bool) {
        let map = app.world().resource::<sf_map_bevy::MapRevealRes>().0.player(PlayerId::HOST);
        map.map_or((false, false), |m| (!m.places.is_empty(), m.is_revealed(&land(), at)))
    }

    fn nothing_known(app: &mut App) {
        app.world_mut().run_schedule(FixedUpdate);
        let world = app.world();
        assert_eq!(*world.resource::<sf_map_bevy::MapRevealRes>(), sf_map_bevy::MapRevealRes::default(), "nobody stamps the old place either");
        assert_eq!(*world.resource::<sf_map_bevy::MapMarks>(), sf_map_bevy::MapMarks::default());
    }

    #[test]
    fn found_places_are_saved_a_new_game_knows_none_and_a_load_replaces_the_map() {
        let root = temp_root("map");
        let mut app = map_app(root.clone());
        app.update();
        sf_save_bevy::capture_baseline(app.world_mut());
        explore(&mut app, MILL);
        assert_eq!(known(&app, MILL), (true, true));
        let file = save_file(&mut app);

        sf_save_bevy::apply_baseline(app.world_mut()).unwrap();
        nothing_known(&mut app);

        // Loaded over a game that walked elsewhere: the saved map, not both.
        let far = Vec2::splat(20.0);
        explore(&mut app, far);
        assert_eq!(known(&app, far), (false, true));
        load_file(&mut app, file);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(known(&app, MILL), (true, true));
        assert_eq!(known(&app, far), (true, false));
        let map = app.world().resource::<sf_map_bevy::MapRevealRes>().0.player(PlayerId::HOST).unwrap();
        assert_eq!(map.last_stamp, Some((land(), MILL)), "where the arrow goes when this is a load indoors");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_pin_survives_save_and_load() {
        use sf_map::{MapCommand, NewPin, PinOp};
        let root = temp_root("map-pin");
        let mut app = map_app(root.clone());
        app.update();
        let pinned = |app: &App| app.world().resource::<sf_map_bevy::MapRevealRes>().0.player(PlayerId::HOST).map_or_else(Vec::new, |p| p.pins.pins().to_vec());
        let ask = |app: &mut App, op| {
            app.world_mut().write_message(sf_map_bevy::MapCommandMsg(MapCommand::Pin(PlayerId::HOST, op)));
            app.world_mut().run_schedule(FixedUpdate);
        };
        let new = |pos| PinOp::Add(NewPin { layer: land(), pos, icon: RecordId::new("dot"), text: None, tracked: false });
        ask(&mut app, new(MILL));
        let saved = pinned(&app);
        assert!(matches!(&saved[..], [p] if p.pos == MILL), "{saved:?}");
        let file = save_file(&mut app);
        // Taken away and another put elsewhere: the load brings back the saved one only.
        ask(&mut app, PinOp::Remove(saved[0].id));
        ask(&mut app, new(Vec2::splat(20.0)));
        load_file(&mut app, file);
        assert_eq!(pinned(&app), saved);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Saved with nothing explored, a file has no `sf/map`: the same as one from before the section.
    #[test]
    fn a_save_without_a_map_loads_an_empty_one() {
        let root = temp_root("map-old");
        let mut app = map_app(root.clone());
        save(&mut app);
        explore(&mut app, MILL);
        load(&mut app);
        nothing_known(&mut app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
