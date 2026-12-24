//! The player character in the streamed view (ROADMAP 2.1; superfargoth `docs/specs/action.md`
//! A2 slice 2, `camera.md` D1): `sf_action_bevy` moves it on the fixed tick (interpolated,
//! correction spring), `sf_camera_bevy` orbits the view camera around it (collision push-in
//! against the physics world, first/third-person toggle, zoom), and the focus ray picks what
//! E activates, with the HUD's "press to use" prompt ([`hud`]: bars, compass, crosshair).
//!
//! - **Modes.** F11 switches between the player and the free (fly) camera, which stays for dev
//!   work. Interactive runs start in player mode once the start has streamed in
//!   (`exterior::Settled`); `--bench` and `--screenshot` runs, and test scenes that place their
//!   own camera (`scenes::SceneDef::fixed_camera`), keep the free camera, so every existing
//!   scene and benchmark is unchanged. Turning the player on drops it in under the
//!   camera; turning it off despawns it and hands the camera back to `FreeCamera`. The first
//!   spawn of an interior start ([`PlayerStart`]) goes to a door's arrival marker into the
//!   cell, else to the floor under the camera ([`floor_below`]), not onto the roof.
//! - **Entities.** The body ([`PlayerBody`]: `ActionCharacter`, `ActionBody`, `PlayerInput`,
//!   the `PlayerControls` context with the bindings below) is a `big_space` child of the active
//!   worldspace grid; after the interpolation [`regrid`] keeps its `CellCoord` canonical and
//!   `frame_origin` on its cell. The view camera (the streaming camera, `doors::DoorUser`) gets
//!   a `PlayerCamera` following it. The capsule is the invisible gameplay shape; the visible
//!   body is the dressed `player` record playing the humanoid graph ([`avatar`]: locomotion
//!   feed, traversal slot, first-person hide). Without characters a capsule mesh is drawn.
//! - **Doors.** The camera stays the traveler (`doors.rs`, scripts, sky and streaming key on
//!   it); on `TravelArrived` the body is teleported to the arrival marker and reparented to the
//!   new worldspace grid, the look turned to the marker's heading. Doorless link ends
//!   (teleport points) are picked from the body, not the camera behind it.
//! - **Activation.** [`Focus`] is `OpenMW`'s focus ray (`World::getFocusObject`): a camera ray
//!   through the screen centre, as long as `iMaxActivateDist` plus the camera's arm length, the
//!   arm subtracted from the hit distance; what has a name is activatable ([`activatable`]).
//!   The ray is cast on the physics world ([`focus_ray`]: statics, doors, items, the hit body
//!   mapped back to its placement) plus the actors' capsules ([`ActorShape`]); the nearest hit
//!   is the focus. Its raw hit ([`FocusHit`]) is the player's focus candidate for the
//!   interaction shell (`mw_interaction_bevy`, `IN32c1`), which also gives furniture its verb
//!   prompt. `mw_interaction_bevy` latches the interact keys (`IN47c2`; `--activate` presses into [`UsePresses`]), never while paused;
//!   the shell turns each press into one `ActivateCommand` on the next fixed tick, validated
//!   into `sf_script_bevy::Activated { target, actor: PLAYER }`; unhandled outcomes run the
//!   default action (`doors.rs` opens doors; dialogue consumes NPCs; seats seat the player).
//! - **Seam.** [`PlayerMode::paused`] suspends the controls and frees the cursor (menus,
//!   dialogue). Movement and camera feel are modern (`sf_action` rules); a classic
//!   `mw_rules` controller would replace the rules and params, not this module.
//!
//! Bindings come from the player's keymap (`controls.rs`: defaults, gamepad, hold / toggle,
//! profile, F10 keybinds screen); a keymap change respawns the body's bindings ([`rebind`]).
//! Keyboard defaults: WASD move, Shift dodge / sprint (tap rolls, hold sprints), Ctrl sneak, Caps Lock walk, Space
//! jump (modern default; Morrowind used E), Tab first/third person (Morrowind's default), mouse
//! look, wheel zoom, E use, left mouse attack, F ready weapon ([`combat`]).

pub mod avatar;
pub mod aiming;
mod camera_tune;
pub mod combat;
pub mod combat_noise;
pub mod console_pick;
pub mod defense;
pub mod skill_use;
pub mod sneak_use;
pub mod ladder_climb;
pub mod use_gesture;
mod dodge_sprint;
pub mod dummy;
pub mod feel;
pub mod focus_bodies;
pub mod fp_arms;
mod fp_eye;
pub mod fp_feel;
pub mod grip;
pub mod held;
pub mod held_page;
pub mod hit_feel;
pub mod hit_tint;
pub mod hud;
mod menu_cursor;
pub mod move_preview;
pub mod creature_fighters;
pub mod fighter_arms;
mod link_bodies;
pub mod npc_fighters;
pub mod player_view;
pub mod poise;
mod screen_edges;
pub mod shot_aim;
mod surface_fx;
pub mod swim_keys;
pub mod takeover;
pub mod vitals;
pub mod encumbrance;

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_asset::prelude::*;
use bevy_camera::prelude::*;
use bevy_camera_controller::free_camera::FreeCameraState;
use bevy_color::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input::prelude::*;
use bevy_log::prelude::*;
use bevy_math::prelude::*;
use bevy_mesh::prelude::*;
use bevy_pbr::prelude::*;
use bevy_shape::{Capsule3d, Cuboid};
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use bevy_window::{CursorGrabMode, CursorOptions, PrimaryWindow, Window};
use bevy_enhanced_input::prelude::*;
use sf_action::{
    ActionClass, ActionState, CharacterId, CharacterParams, Origin, RootPath, RuleKey, RuleSetBuilder, SlotInfo,
    SlotTable,
};
use sf_action_bevy::{
    ActionBody, ActionCharacter, ActionInputPlugin, ActionRules, ActionSystems, AwaitingGround, PhysicsHandBack, PlayerAction, PlayerControls,
    PlayerId, PlayerInput, SfActionPlugin, spawn_player_actions,
};
use sf_anim::{Clip, Skeleton};
use sf_camera::Look;
use sf_camera_bevy::{CameraAction, LookDevice, PlayerCamera, SfCameraPlugin, spawn_camera_actions};
use sf_character_bevy::CharacterPlacement;
use sf_combat::CompiledSheet;
use sf_console_bevy::ConsoleOpen;
use sf_interaction_bevy::sf_interaction::data::ClipFamilies;
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery};
use sf_controller_bevy::{AvoidObstacle, Mover};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyId, Layer, PhysicsWorld};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_records::{RecordDb, RecordId};
use sf_script::Handle as ScriptHandle;
use sf_script_bevy::{ScriptPlacements, ScriptSlot};
use sf_world::{Location, PlacementId, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::{ActiveWorldspace, FadePhase, FadeTransition, StartTravel, StreamingSystems, TravelArrived, WorldPosOf, from_grid, to_grid};

// Moved to `mw_game_core` (app-split.md slice 1); the old paths keep working.
pub use focus_bodies::{FocusBodies, FocusBody};
pub use mw_game_core::player::{FocusUpdate, PlayerBody, PlayerMode};

/// Switches between the player and the free camera.
pub const TOGGLE_KEY: KeyCode = KeyCode::F11;
/// `iMaxActivateDist` when the GMST is missing, game units (Morrowind.esm's value).
const DEFAULT_ACTIVATE_UNITS: f32 = 192.0;
/// A fall this far below the last ground puts the player back there, meters (a hole in the
/// streamed collision, not gameplay: Vvardenfell has no drop this deep).
const FALL_LIMIT_M: f32 = 200.0;
/// After an arrival the body waits until the collision this close around its feet is in
/// (half size of the square, meters): the floor under it plus a step in any direction.
const ARRIVAL_GROUND_MARGIN_M: f32 = 3.0;
/// The body moves anyway after waiting this long for its collision, seconds (a cell that never
/// comes in must not hang the game; the fade's own cap is `FadeTransition::max_hold_secs`).
const ARRIVAL_WAIT_MAX_SECS: f32 = 10.0;
/// ... and this long while its collision is still on its way with nothing to stand on yet, seconds: a slow disk is
/// no hole. The screen is no longer kept black for it.
// tunables: const (a safety net for broken content, see ARRIVAL_WAIT_MAX_SECS)
const ARRIVAL_GIVE_UP_SECS: f32 = 30.0;
/// Ground placement on an arrival release starts this far above the feet, meters (a marker sunk
/// into the floor still finds its top; `OpenMW` `World::adjustPosition` lifts 20 units).
const PLACE_ABOVE_M: f32 = 1.0;
/// ... and looks this far below the feet, meters (further down, the fall guards take over).
const PLACE_BELOW_M: f32 = 5.0;
/// An arrival over nothing at all looks for ground this far around it, meters ([`near_ground`]).
// tunables: const (a safety net for broken content, runs once at full black)
const HOLE_SEARCH_M: f32 = 32.0;
/// ... on circles, and at points along them, this far apart, meters.
// tunables: const (about a body's width, see HOLE_SEARCH_M)
const HOLE_STEP_M: f32 = 1.0;
/// Placed feet sit this far above the found ground, meters (`OpenMW` `sGroundOffset`, 1 unit).
const GROUND_OFFSET_M: f32 = 0.02;
/// The swept shape's ground stands unless the thin ray's differs by more, meters (`OpenMW`
/// `MovementSolver::traceDown`: 35 units).
const SHAPE_RAY_TOLERANCE_M: f32 = 0.5;
/// A fall this far below an interior's lowest fixed body is a fall into the void: back to the
/// arrival spot, meters (`OpenMW` `Scene::playerMoved` uses 90 units, ~1.3 m).
const INTERIOR_VOID_MARGIN_M: f32 = 2.0;
/// The player's character id on commands (NPCs don't run the action layer yet).
pub const PLAYER_CHARACTER: CharacterId = CharacterId(1);

/// The traversal slots the player's rules use (`sf_action::TRAVERSAL_RULES`).
pub const TRAVERSAL_SLOTS: &[&str] = &["traverse.mantle.waist", "traverse.mantle.high", "traverse.vault"];

/// Every slot the player plays a baked clip in: [`TRAVERSAL_SLOTS`], the combat sheet's
/// ([`mw_combat::sheet_slots`]) and every weapon class's sheet, draw and sheathe clips ([`PlayerFiles::classes`],
/// [`combat::Stance`]). The host loads their clips from the baked humanoid graph.
#[must_use]
pub fn player_slots() -> Vec<String> {
    player_slots_with(&PlayerFiles::from_base())
}

/// [`player_slots`] for the sheets and weapon classes of `files`.
#[must_use]
pub fn player_slots_with(files: &PlayerFiles) -> Vec<String> {
    let mut out: Vec<String> = TRAVERSAL_SLOTS.iter().map(|s| (*s).to_owned()).collect();
    out.extend(files.classes.rows().flat_map(|r| [r.draw.clone(), r.sheathe.clone()]));
    for sheet in std::iter::once(&files.sword_1h).chain(files.movesets.values()) {
        out.extend(files.sheet(sheet).map(|def| def.slots()).unwrap_or_default());
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.clone()));
    out
}

/// The pose clip families the player loads and plays (sit, lie, lean): every family the loaded interaction defs
/// name and each kind's fallback, from the record db (`mw_interaction::data::clip_families`; interaction.md "Using a
/// slot" 6). A skipped fallback record is logged once.
#[must_use]
pub fn pose_clip_families(db: &RecordDb) -> ClipFamilies {
    let (families, issues) = mw_interaction::data::clip_families(db);
    for i in &issues {
        bevy_log::warn!("interaction data: {} {} ({:?}): {}", i.record_kind, i.record, i.source, i.message);
    }
    families
}

/// Whether `name` is one of the game's pose clip slots (sit, lie, lean): a slot named by the contract of
/// [`sf_interaction_bevy::SeatClipSets`] (interaction.md "Using a slot" 6) whose family `families` names
/// ([`pose_clip_families`]). The host loads every baked one with [`player_slots`].
#[must_use]
pub fn is_pose_clip(name: &str, families: &ClipFamilies) -> bool {
    sf_interaction_bevy::pose_clip_family(name).is_some_and(|f| families.names(f))
}

/// The pose clips among the baked slots `names` to load ([`is_pose_clip`]), with one warning for those whose family
/// no loaded def names (a verb could never play them: a renamed family, or a name the contract reads otherwise,
/// `lean.wall.auto.loop`). Returns (load, unknown); called once per load.
pub fn pose_clips_to_load<'a>(names: impl IntoIterator<Item = &'a str>, families: &ClipFamilies) -> (Vec<&'a str>, Vec<&'a str>) {
    let (load, unknown) = sf_interaction_bevy::sort_pose_clips(names, families);
    if !unknown.is_empty() {
        let known: Vec<&str> = families.named().collect();
        bevy_log::warn!("player clips: {} baked pose clip slot(s) of a family no loaded def names, never played: {unknown:?} (families: {known:?})", unknown.len());
    }
    (load, unknown)
}

/// The pose clip sets of a body whose baked slots are `names`, with each kind's fallback family of `families` (a
/// stool without clips sits as a chair, a table station leans as a bar's; the builtin mod's
/// `sf.interact.clip_fallback` records).
#[must_use]
pub fn pose_clip_sets<'a>(names: impl IntoIterator<Item = &'a str>, families: &ClipFamilies) -> sf_interaction_bevy::SeatClipSets {
    sf_interaction_bevy::SeatClipSets::from_names(names, "").with_fallbacks(families)
}

/// A baked slot clip: its length and root track (action.md B2a; a cooked clip is a `RootPath`).
/// A traversal slot without one refuses its move (`Refused::NoRootPath`: the mantle falls back to
/// a plain jump); a combat slot without one is dropped by the sheet.
#[derive(Clone)]
pub struct SlotClip {
    pub slot: String,
    pub clip: Arc<Clip>,
}

/// The data files the player's combat and rules are built from, read through the VFS so a mod's layer wins
/// (`bevyrrowind/docs/specs/base-content.md` slice 4): the sword sheet, its NPC tactics and the framework's
/// base, traversal and seat move rules.
#[derive(Clone, Debug)]
pub struct PlayerFiles {
    /// [`mw_combat::SWORD_1H_PATH`].
    pub sword_1h: String,
    /// Which sheet and draw clips a held weapon type plays ([`mw_combat::weapon_classes`]).
    pub classes: mw_combat::weapon_classes::WeaponClasses,
    /// The sheets the classes name besides [`Self::sword_1h`] and those they include, by name.
    pub movesets: std::collections::BTreeMap<String, String>,
    /// [`mw_combat::SWORD_1H_TACTICS_PATH`]: how an NPC fights with the sword sheet.
    pub tactics: String,
    /// How an NPC fights with the sheets of [`Self::movesets`], by the sheet's name
    /// ([`mw_combat::weapon_classes::tactics_path`]); those without a file are not here.
    pub class_tactics: std::collections::BTreeMap<String, String>,
    /// The move rule files, in the order they are added: [`sf_action::BASE_RULES_PATH`], [`sf_action::TRAVERSAL_RULES_PATH`],
    /// [`sf_action::SEAT_RULES_PATH`].
    pub rules: [String; 3],
    /// [`mw_graphs::first_person::FIRST_PERSON_PATH`].
    pub first_person: String,
    /// [`mw_combat::CREATURE_SHEET_PATH`]: the template every creature rig's sheet is cut from (C6f).
    pub creature_sheet: String,
    /// The creature tactics files by lowercase skeleton name (`combat/creatures/<skeleton>.ron`,
    /// [`mw_combat::creature::tactics_path`]); a rig with one fights by it, else by the generated default.
    pub creature_tactics: std::collections::BTreeMap<String, String>,
}

impl PlayerFiles {
    /// The files as the VFS (a mod's layers over the base folders) serves them. One that is missing or cannot be read
    /// is one log line with its path and its layer's name, and the shipped file in its place; the others stay the mod's.
    #[must_use]
    pub fn from_vfs(vfs: &sf_vfs::Vfs) -> Self {
        let layer = |p: &sf_vfs::VfsPath| vfs.resolve(p).map_or_else(|| "no layer".to_owned(), |i| vfs.source(i).label().to_owned());
        let text = |path: &str| -> Result<String, String> {
            let p = sf_vfs::VfsPath::new(path).map_err(|e| format!("{path}: {e}"))?;
            let bytes = vfs.read(&p).map_err(|e| format!("{path} ({}): {e}", layer(&p)))?;
            let text = String::from_utf8(bytes).map_err(|e| format!("{path} ({}): {e}", layer(&p)))?;
            Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))
        };
        // The VFS's text when `check` can read it, else the shipped one.
        let sound = |path: &str, shipped: &str, check: &dyn Fn(&str) -> Result<(), String>| -> String {
            let named = |e: String| format!("{path} ({}): {e}", sf_vfs::VfsPath::new(path).map_or_else(|_| "?".into(), |p| layer(&p)));
            text(path).and_then(|t| check(&t).map(|()| t).map_err(named)).unwrap_or_else(|e| {
                bevy_log::warn!("player files: {e}; the shipped file is used");
                shipped.to_owned()
            })
        };
        let sheet = |t: &str| mw_combat::parse_sheet(t).map(drop).map_err(|e| e.message);
        let shipped = Self::from_base();
        let (classes, issues) = mw_combat::weapon_classes::WeaponClasses::or_shipped(text(mw_combat::weapon_classes::WEAPON_CLASSES_PATH));
        for i in issues {
            bevy_log::warn!("combat: {i}");
        }
        let mut movesets = std::collections::BTreeMap::new();
        let mut named: Vec<String> = classes.rows().map(|r| r.sheet.clone()).collect();
        while let Some(sheet) = named.pop() {
            let path = mw_combat::weapon_classes::sheet_path(&sheet);
            if path == mw_combat::SWORD_1H_PATH || movesets.contains_key(&sheet) {
                continue;
            }
            match text(&path) {
                Ok(t) => {
                    named.extend(mw_combat::parse_sheet(&t).into_iter().flat_map(|d| d.include).map(|i| i.sheet));
                    movesets.insert(sheet, t);
                }
                Err(e) => bevy_log::warn!("combat: weapon class sheet {e}; the sword sheet plays"),
            }
        }
        // Rules may name rules of another file, so each of the VFS's joins the set only if the whole still builds.
        let mut rules = shipped.rules.clone();
        for (i, path) in [sf_action::BASE_RULES_PATH, sf_action::TRAVERSAL_RULES_PATH, sf_action::SEAT_RULES_PATH].into_iter().enumerate() {
            let with = |t: &str| {
                let mut set = RuleSetBuilder::new();
                for (j, text) in rules.iter().enumerate() {
                    set.add_ron(&Origin::Framework, if i == j { t } else { text });
                }
                set.build().map(drop).map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
            };
            let kept = sound(path, &rules[i], &with);
            rules[i] = kept;
        }
        let table = |t: &str| sf_combat::npc::Tactics::from_ron(t).map(drop).map_err(|e| e.to_string());
        let class_tactics = movesets
            .keys()
            .filter_map(|name| {
                let path = mw_combat::weapon_classes::tactics_path(name);
                let kept = match shipped.class_tactics.get(name) {
                    Some(ours) => sound(&path, ours, &table),
                    None => text(&path).ok()?,
                };
                Some((name.clone(), kept))
            })
            .collect();
        Self {
            classes,
            movesets,
            class_tactics,
            sword_1h: sound(mw_combat::SWORD_1H_PATH, &shipped.sword_1h, &sheet),
            tactics: sound(mw_combat::SWORD_1H_TACTICS_PATH, &shipped.tactics, &table),
            rules,
            first_person: sound(mw_graphs::first_person::FIRST_PERSON_PATH, &shipped.first_person, &|t| {
                mw_graphs::first_person::FirstPersonBody::parse(t).map(drop)
            }),
            creature_sheet: sound(mw_combat::CREATURE_SHEET_PATH, &shipped.creature_sheet, &|t| {
                sf_combat::SheetDef::from_ron(t).map(drop).map_err(|e| e.to_string())
            }),
            creature_tactics: vfs
                .read_dir(mw_combat::CREATURE_TACTICS_DIR)
                .into_iter()
                .filter_map(|e| match e {
                    sf_vfs::DirEntry::File(p) if std::path::Path::new(p.file_name()).extension().is_some_and(|x| x.eq_ignore_ascii_case("ron")) => Some(p),
                    _ => None,
                })
                .filter_map(|p| {
                    let t = text(p.as_str()).inspect_err(|e| bevy_log::warn!("creature tactics {e}; the default ones play")).ok()?;
                    Some((p.file_name().trim_end_matches(".ron").to_ascii_lowercase(), t))
                })
                .collect(),
        }
    }

    /// The sheet `text` with its includes filled in from these files.
    ///
    /// # Errors
    /// [`mw_combat::read_sheet`]'s.
    pub fn sheet(&self, text: &str) -> Result<sf_combat::SheetDef, sf_combat::SheetError> {
        mw_combat::read_sheet(text, &|name| {
            if mw_combat::weapon_classes::sheet_path(name) == mw_combat::SWORD_1H_PATH {
                return Ok(self.sword_1h.clone());
            }
            self.movesets.get(name).cloned().ok_or_else(|| format!("no sheet {name:?}"))
        })
    }

    /// The shipped files straight from the base folders (`mw_base::GAME`, `sf_base::FRAMEWORK`), for tests and viewers
    /// that have no VFS.
    #[must_use]
    pub fn from_base() -> Self {
        let classes = mw_combat::weapon_classes::WeaponClasses::shipped();
        let own = classes.rows().filter(|r| mw_combat::weapon_classes::sheet_path(&r.sheet) != mw_combat::SWORD_1H_PATH);
        let movesets: std::collections::BTreeMap<_, _> = own.filter_map(|r| Some((r.sheet.clone(), mw_combat::shipped_sheet(&r.sheet).ok()?))).collect();
        Self {
            sword_1h: mw_combat::SWORD_1H.clone(),
            class_tactics: movesets.keys().filter_map(|name| Some((name.clone(), mw_combat::shipped_tactics(name)?))).collect(),
            movesets,
            classes,
            tactics: mw_combat::SWORD_1H_TACTICS.clone(),
            rules: [sf_action::BASE_RULES.clone(), sf_action::TRAVERSAL_RULES.clone(), sf_action::SEAT_RULES.clone()],
            first_person: mw_graphs::first_person::builtin_first_person(),
            creature_sheet: mw_combat::CREATURE_SHEET.clone(),
            creature_tactics: mw_combat::creature::shipped_tactics(),
        }
    }
}

impl Default for PlayerFiles {
    fn default() -> Self {
        Self::from_base()
    }
}

/// The clips of [`player_slots`] and the pose clips ([`is_pose_clip`]) the host could load, and
/// the skeleton they were cooked for (the weapon socket tracks are sampled on it).
#[derive(Clone, Default)]
pub struct PlayerClips {
    pub slots: Vec<SlotClip>,
    /// The sword sheet, sparring schedule and move rules ([`PlayerFiles`]); the host sets them from its VFS.
    pub files: Arc<PlayerFiles>,
    /// The pose clip families of the loaded defs ([`pose_clip_families`]): which of `slots` are pose clips, and each
    /// kind's fallback.
    pub families: ClipFamilies,
    pub skeleton: Option<Arc<Skeleton>>,
    /// The skeleton's cooked ragdoll (`ragdoll.cook`): the source of the per-limb hurt shapes
    /// (character-shapes.md S1). `None`: the fighters' hurt volume is their capsule.
    pub ragdoll: Option<Arc<sf_physics_bevy::sf_ragdoll::RagdollDef>>,
    /// The stance clip whose first frame poses the hurt shapes while no combat slot plays
    /// (Morrowind: the drawn one-hand idle, `Idle1h`). `None`: the skeleton's rest pose.
    pub rest: Option<Arc<Clip>>,
}

/// The focus ray over the records `db` (part of [`add`]; alone for a headless test of what the player can aim at).
pub fn add_focus(app: &mut App, db: Option<Arc<RecordDb>>) {
    let reach_m = activate_reach_m(db.as_deref());
    app.insert_resource(Activation { db, reach_m })
        .init_resource::<Focus>()
        .init_resource::<FocusBodies>()
        .init_resource::<UsePresses>()
        .add_systems(Update, update_focus.in_set(FocusUpdate).in_set(FocusRay).before(ScriptSlot::Update));
}

/// `clips`: the player's baked slot clips ([`PlayerClips`]).
pub fn add(app: &mut App, db: Option<Arc<RecordDb>>, start_on: bool, start: PlayerStart, clips: PlayerClips) {
    if !app.is_plugin_added::<EnhancedInputPlugin>() {
        app.add_plugins(EnhancedInputPlugin);
    }
    let first_person = clips.files.first_person.clone();
    hit_feel::add(app, db.clone());
    hud::add_layout(app, db.as_deref());
    surface_fx::add::<Physics>(app, db.clone());
    combat_noise::add(app);
    hit_tint::add(app);
    poise::add(app, db.clone());
    defense::add(app, db.clone());
    skill_use::add(app);
    sneak_use::add(app);
    ladder_climb::add(app);
    use_gesture::add(app);
    let sheet = combat::load_sheet(&clips);
    let class_sheets = combat::PlayerCombat::new(sheet.clone(), &clips, &mw_combat::windows::WindowParams::default()).class_sheets();
    let seat_names = clips.slots.iter().map(|c| &c.slot).filter(|s| is_pose_clip(s, &clips.families)).cloned();
    let avatar_slots = avatar::AvatarSlots::new(player_slots_with(&clips.files).into_iter().chain(seat_names), clips.slots.iter().map(|c| (c.slot.clone(), c.clip.duration)))
        .with_accents(clips.slots.iter().map(|c| (c.slot.as_str(), &*c.clip)));
    bevy_log::info!("player: {} attack slot clips carry accents (Morrowind sections)", avatar_slots.accent_count());
    let seat_sets = pose_clip_sets(clips.slots.iter().map(|c| c.slot.as_str()), &clips.families);
    mw_controls_bevy::add(app);
    app.add_plugins((SfActionPlugin::<Physics>::default(), ActionInputPlugin, SfCameraPlugin::<Physics>::default()))
        .insert_resource(rules_with_rigs(&clips.files, &clips.slots, sheet.as_ref(), &class_sheets))
        .insert_resource(avatar_slots)
        .insert_resource(seat_sets)
        .insert_resource(PlayerMode { on: start_on, paused: false, body: None, last_ground: None })
        .init_resource::<RestoreBody>()
        .init_resource::<ArrivalSpot>()
        .insert_resource(start)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                toggle,
                apply_mode,
                rebind,
                // The death cycle sees the respawn (a dead body gone) the same frame, its commands applied.
                respawn_on_load.before(sf_death_bevy::DeathSystems),
                arrive,
                follow_worldspace,
                obstacle,
                controls_active,
                grab_cursor,
                menu_cursor::hide_menu_cursor,
            )
                .chain(),
        )
        .add_systems(Update, swim_keys::swim_sneak_hold.after(rebind))
        .add_systems(RunFixedMainLoop, regrid.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop).after(ActionSystems::Interpolate))
        .add_systems(PostUpdate, (avatar::link, avatar::feed::<Physics>, grip::feed).chain().in_set(sf_anim_bevy::AnimSystems::Probe));
    add_ground_guards::<Physics>(app);
    held::add(app);
    held_page::add(app);
    add_focus(app, db);
    // FP-2b: the view copies' material (first person with `ComfortSettings::view_model`).
    if !app.is_plugin_added::<sf_character_bevy::ViewModelPlugin>() {
        app.add_plugins(sf_character_bevy::ViewModelPlugin);
    }
    avatar::add_first_person(app);
    dodge_sprint::add(app);
    player_view::add(app);
    fp_eye::add(app, &first_person);
    fp_feel::add(app);
    fp_arms::add(app);
    screen_edges::add(app);
    console_pick::add(app);
    hud::add(app);
    combat::add(app, sheet, &clips);
    encumbrance::add(app);
    dummy::add(app);
}

/// The guards that keep ground under the player. Before the fade: its cut makes the new worldspace the active one a
/// frame before [`arrive`] moves the body there, and a guard in between would remember the old spot in the new place.
fn add_ground_guards<P: GroundProbe + Resource>(app: &mut App) {
    app.add_systems(
        Update,
        (guard_fall, await_ground::<P>).chain().after(arrive).after(follow_worldspace).before(obstacle).before(StreamingSystems::Transition),
    );
}

/// `iMaxActivateDist` in meters. `OpenMW` `apps/openmw/mwworld/worldimp.cpp`
/// `World::getMaxActivationDistance` (commit 4e718b50) reads the GMST as an integer, in game
/// units.
fn activate_reach_m(db: Option<&RecordDb>) -> f32 {
    let units = db.map_or(DEFAULT_ACTIVATE_UNITS, |db| mw_ai::gmst_float(db, "iMaxActivateDist", DEFAULT_ACTIVATE_UNITS));
    #[allow(clippy::cast_possible_truncation, reason = "a few meters")]
    let m = (f64::from(units) * mw_world::convert::UNIT_METERS_F64) as f32;
    m
}

/// The base, traversal and combat move rules and the slot table the chooser times windows with.
/// Scaffold `PlayerSlots`: fixed clip lengths until B1's animation feed reports the real ones; the
/// traversal and seat slots take their baked clips' lengths (a seat `loop` clip loops), the
/// `sheet`'s slots its timings, and every baked slot its root track.
///
/// # Panics
/// If the framework rule files do not parse.
#[must_use]
pub fn rules(clips: &[SlotClip], sheet: Option<&CompiledSheet>) -> ActionRules {
    rules_with(&PlayerFiles::default(), clips, sheet)
}

/// [`rules`] with the move rules of `files` (the VFS's, [`PlayerFiles::from_vfs`]).
///
/// # Panics
/// If the framework rule files do not parse.
#[must_use]
pub fn rules_with(files: &PlayerFiles, clips: &[SlotClip], sheet: Option<&CompiledSheet>) -> ActionRules {
    rules_with_rigs(files, clips, sheet, &[])
}

/// [`rules_with`] and the creature rigs' sheets (C6f): their rules and slot timings join the player's (rules are keyed
/// `<sheet id>.<move>`, slots `<id>/<clip>`: no two rigs meet); `clips` carries the rigs' slot clips (root tracks).
///
/// # Panics
/// If the shipped rule files do not build (a broken package).
#[must_use]
pub fn rules_with_rigs(files: &PlayerFiles, clips: &[SlotClip], sheet: Option<&CompiledSheet>, rigs: &[CompiledSheet]) -> ActionRules {
    let mut slots = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    if let Some(sheet) = sheet {
        slots = sheet.fill(slots);
    }
    for rig in rigs {
        slots = rig.fill(slots);
    }
    // The loader took only the pose clips of known families ([`pose_clips_to_load`]): any other clip named by the
    // pose contract is one of the player's own slots.
    let own = player_slots_with(files);
    for c in clips {
        if TRAVERSAL_SLOTS.contains(&c.slot.as_str()) {
            slots = slots.with(&c.slot, SlotInfo::once(c.clip.duration));
        } else if sf_interaction_bevy::pose_clip_family(&c.slot).is_some() && !own.contains(&c.slot) {
            // A seat clip is timed under its own name: the seat rules reach it through the
            // character's aliases (`interact.sit.*`, `sf_action::Aliased`).
            let info = if c.slot.split('.').any(|s| s == "loop") { SlotInfo::looping() } else { SlotInfo::once(c.clip.duration) };
            slots = slots.with(&c.slot, info);
        }
        let root: Arc<dyn RootPath + Send + Sync> = c.clip.clone();
        slots = slots.with_root(&c.slot, root);
    }
    // `IN32c1`: sit and stand on a claimed slot (the interaction shell offers it, `mw_interaction_bevy`).
    let framework = |texts: &[String]| {
        let mut set = RuleSetBuilder::new();
        for text in texts {
            set.add_ron(&Origin::Framework, text);
        }
        set
    };
    let mut rules = framework(&files.rules);
    for sheet in sheet.into_iter().chain(rigs) {
        sheet.add_rules(&mut rules, &Origin::Mod("bevyrrowind".into()));
    }
    let rules = rules.build().unwrap_or_else(|errors| {
        for e in errors {
            bevy_log::error!("move rules: {e}");
        }
        bevy_log::error!("move rules: the shipped ones are used, without attacks");
        framework(&PlayerFiles::from_base().rules).build().expect("the shipped move rules build")
    });
    ActionRules { rules, slots: Box::new(slots) }
}

/// The capsule mesh with a facing marker, drawn only when the app runs without dressed characters
/// (no `sf_character_bevy::Characters`: headless tests, runs with characters off): the dressed body is [`avatar`].
#[derive(Resource)]
struct PlayerVisual {
    capsule: Handle<Mesh>,
    nose: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let p = feel::mover_params();
    commands.insert_resource(PlayerVisual {
        capsule: meshes.add(Capsule3d::new(p.radius, (p.height - 2.0 * p.radius).max(0.01))),
        nose: meshes.add(Cuboid::new(0.12, 0.12, 0.3)),
        material: materials.add(StandardMaterial { base_color: Color::srgb(0.75, 0.55, 0.3), perceptual_roughness: 0.8, ..Default::default() }),
    });
}

// --- bindings ---------------------------------------------------------------------------------

/// A stick axis binding: a dead zone, and the vertical axis feeds Y.
fn stick_axis(binding: &Binding, entity: &mut EntityCommands<'_>) {
    entity.insert(DeadZone::default());
    if sf_ui_bevy::is_vertical_axis(binding) {
        entity.insert(SwizzleAxis::YXZ);
    }
}

/// No modifiers.
fn plain(_: &Binding, _: &mut EntityCommands<'_>) {}

/// The player's actions on `body` (its `PlayerControls` context), bound from `keymap`
/// (`controls.rs`).
pub fn spawn_controls(commands: &mut Commands, keymap: &sf_ui::Keymap, body: Entity) {
    use mw_controls_bevy::{Control, bind};
    for (tag, action) in spawn_player_actions(commands, body) {
        match tag {
            PlayerAction::Stick => {
                // `Cardinal` keys: x right, y forward; the pad stick with a dead zone.
                bind(commands, keymap, Control::MoveRight, action, plain);
                bind(commands, keymap, Control::MoveLeft, action, |_, e| {
                    e.insert(Negate::all());
                });
                bind(commands, keymap, Control::MoveForward, action, |_, e| {
                    e.insert(SwizzleAxis::YXZ);
                });
                bind(commands, keymap, Control::MoveBack, action, |_, e| {
                    e.insert((Negate::all(), SwizzleAxis::YXZ));
                });
                bind(commands, keymap, Control::Move, action, stick_axis);
            }
            PlayerAction::Button(ActionClass::Jump) => bind(commands, keymap, Control::Jump, action, plain),
            PlayerAction::Button(ActionClass::Sneak) => bind(commands, keymap, Control::Sneak, action, plain),
            PlayerAction::Button(ActionClass::Light) => bind(commands, keymap, Control::Attack, action, plain),
            PlayerAction::Button(ActionClass::Heavy) => bind(commands, keymap, Control::HeavyAttack, action, plain),
            PlayerAction::Button(ActionClass::Guard) => bind(commands, keymap, Control::Guard, action, plain),
            // One button: tap rolls on release, hold sprints; mid-move, while the move buffers
            // Dodge, the press rolls (the separate Sprint and Dodge buttons stay unbound).
            PlayerAction::DodgeSprint => bind(commands, keymap, Control::Sprint, action, plain),
            PlayerAction::Button(ActionClass::Cast) => bind(commands, keymap, Control::Cast, action, plain),
            PlayerAction::Walk => bind(commands, keymap, Control::Walk, action, plain),
            PlayerAction::Button(_) => {}
        }
    }
    let ready = commands.spawn((ActionOf::<PlayerControls>::new(body), Action::<combat::ReadyWeaponAction>::new())).id();
    bind(commands, keymap, Control::ReadyWeapon, ready, plain);
    let next = commands.spawn((ActionOf::<PlayerControls>::new(body), Action::<combat::NextSpellAction>::new())).id();
    bind(commands, keymap, Control::NextSpell, next, plain);
    combat::spawn_lock(commands, keymap, body);
    for (tag, action) in spawn_camera_actions(commands, body) {
        match tag {
            // Mouse counts are a per-frame delta already; a stick is a rate (times delta time).
            CameraAction::Look => bind(commands, keymap, Control::Look, action, |b, e| {
                if matches!(b, Binding::MouseMotion { .. }) {
                    LookDevice::Mouse.insert_on(e);
                } else {
                    stick_axis(b, e);
                    LookDevice::Stick.insert_on(e);
                }
            }),
            CameraAction::Zoom => bind(commands, keymap, Control::Zoom, action, |_, e| {
                e.insert(SwizzleAxis::YXZ);
            }),
            CameraAction::ZoomHold => bind(commands, keymap, Control::ZoomHold, action, plain),
            // The look stick's vertical axis; the sideways one goes to Y, which a single number drops.
            CameraAction::ZoomStick => bind(commands, keymap, Control::Look, action, |b, e| {
                e.insert(DeadZone::default());
                if matches!(b, Binding::MouseMotion { .. }) {
                    e.insert(Scale::splat(0.0));
                } else if !sf_ui_bevy::is_vertical_axis(b) {
                    e.insert(SwizzleAxis::YXZ);
                }
            }),
            CameraAction::ToggleView => bind(commands, keymap, Control::ToggleView, action, plain),
            CameraAction::SwapShoulder => {}
        }
    }
}

/// A keymap change (rebind, hold / toggle) respawns the body's actions with the new bindings.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn rebind(
    mut commands: Commands,
    keymap: Res<sf_ui_bevy::UiKeymap>,
    mode: Res<PlayerMode>,
    mut seen: Local<Option<u64>>,
    actions: Query<&Actions<PlayerControls>>,
) {
    let version = keymap.0.version();
    if seen.replace(version).is_none_or(|v| v == version) {
        return;
    }
    let Some(body) = mode.body else { return };
    let Ok(existing) = actions.get(body) else { return };
    for action in existing {
        commands.entity(action).despawn();
    }
    spawn_controls(&mut commands, &keymap.0, body);
}

// --- mode ---------------------------------------------------------------------------------------

/// The player body bundle at `feet`, facing `yaw` (0 faces +Z), on the worldspace grid `root`.
/// `dressed`: the `player` record's character is drawn ([`avatar`]), else the capsule mesh.
fn spawn_body(
    commands: &mut Commands,
    visual: &PlayerVisual,
    keymap: &sf_ui::Keymap,
    (feet, yaw): (WorldPos, f32),
    root: Entity,
    dressed: bool,
) -> Entity {
    let (cell, transform) = to_grid(feet);
    let params = feel::mover_params();
    let half = params.height / 2.0;
    let measures =
        CharacterParams { gravity: params.gravity, height: params.height, radius: params.radius, ..CharacterParams::default() };
    let character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), measures);
    let body = ActionBody::new(Locomotion::new(feet, yaw), params, from_grid(&cell, &Transform::IDENTITY));
    let player = PlayerId::new(0).expect("player 0 is valid");
    let id = commands
        .spawn((
            Name::new("player"),
            PlayerBody,
            character,
            body,
            PlayerControls,
            PlayerInput::new(player),
            AvoidObstacle { position: feet, velocity: Vec3::ZERO, radius: params.radius },
            // With the feed: one entry, a bundle has at most 15.
            (
                avatar::PlayerFeed::default(),
                sf_camera_bevy::EyeAnchor::default(),
                sf_camera_bevy::EyeBody::default(),
                sf_death_bevy::DeathCycle,
                // The player's place (cell rules: rest, dialogue) follows the body.
                sf_world_bevy::PlayerPlaceSource,
            ),
            cell,
            transform,
            Visibility::default(),
            ChildOf(root),
        ))
        .id();
    spawn_controls(commands, keymap, id);
    if dressed {
        commands.spawn((avatar::avatar_bundle(), ChildOf(id)));
        return id;
    }
    let material = MeshMaterial3d(visual.material.clone());
    commands.spawn((Mesh3d(visual.capsule.clone()), material.clone(), Transform::from_xyz(0.0, half, 0.0), ChildOf(id)));
    // Facing marker at head height (yaw 0 faces +Z).
    commands.spawn((Mesh3d(visual.nose.clone()), material, Transform::from_xyz(0.0, params.height - 0.2, params.radius), ChildOf(id)));
    id
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut mode: ResMut<PlayerMode>) {
    if keys.just_pressed(TOGGLE_KEY) {
        mode.on = !mode.on;
        info!("player: {}", if mode.on { "on (F11: free camera)" } else { "off: free camera (F11: player)" });
    }
}

/// Where an interior `view` start puts the player: the free camera frames the cell from above
/// (`main.rs` `interior_view`), so feet at its eye would land on the roof.
#[derive(Resource, Clone, Debug, Default)]
pub struct PlayerStart {
    /// The interior the run starts in; cleared once the player has spawned there.
    worldspace: Option<WorldspaceId>,
    /// Arrival markers of the doors into it.
    arrivals: Vec<WorldTransform>,
}

impl PlayerStart {
    /// The arrival markers into `start` when it is an interior (it has a cell environment);
    /// exterior starts keep the drop under the camera.
    pub fn of(world: &mw_doors_bevy::WorldLinks, start: &WorldspaceId) -> Self {
        if !world.environments.contains_key(start) {
            return Self::default();
        }
        let arrivals = world
            .links
            .iter()
            .flat_map(|l| [l.two_way.then_some(&l.a), Some(&l.b)])
            .flatten()
            .filter(|end| &end.worldspace == start)
            .map(|end| end.arrival)
            .collect();
        Self { worldspace: Some(start.clone()), arrivals }
    }
}

/// The first player spawn in an interior start: at the arrival marker nearest the camera (feet
/// on the marker, facing its heading, as door travel: `doors.rs`, [`arrive`]), else on the
/// floor under the camera ([`floor_below`]), else `None` (the eye).
fn interior_spawn(arrivals: &[WorldTransform], world: Option<&PhysicsWorld>, eye: WorldPos) -> Option<(WorldPos, Option<f32>)> {
    let nearest = arrivals.iter().min_by(|a, b| eye.delta_f32(a.pos).length().total_cmp(&eye.delta_f32(b.pos).length()));
    if let Some(marker) = nearest {
        let look = Look::from_dir(mw_doors_bevy::arrival_rotation(marker.rotation) * Vec3::NEG_Z);
        return Some((marker.pos, Some(look.yaw)));
    }
    let floor = floor_below(world?, eye, MoverParams::default().height)?;
    Some((floor.offset(Vec3::Y * 0.05), None))
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn apply_mode(
    mut commands: Commands,
    mut mode: ResMut<PlayerMode>,
    mut start: ResMut<PlayerStart>,
    mut spot: ResMut<ArrivalSpot>,
    physics: Res<Physics>,
    collision: sf_physics_bevy::CollisionReady,
    settled: Option<Res<mw_game_core::exterior::Settled>>,
    visual: Res<PlayerVisual>,
    characters: Option<Res<sf_character_bevy::Characters>>,
    keymap: Res<sf_ui_bevy::UiKeymap>,
    positions: WorldPosOf,
    mut cams: Query<(Entity, &GlobalTransform, &ChildOf, &mut FreeCameraState), With<mw_doors_bevy::DoorUser>>,
) {
    let Ok((cam, global, parent, mut free)) = cams.single_mut() else { return };
    match (mode.on, mode.body) {
        (true, None) => {
            let Some(here) = settled.and_then(|_| positions.location(cam)) else { return };
            let mut look = Look::from_dir(global.forward().as_vec3());
            // Feet at the eye, the body drops onto whatever is below; from high up, just over it ([`drop_in`]).
            let mut feet = here.pos;
            if start.worldspace.as_ref() == Some(&here.worldspace) {
                // Wait for the collision under the eye before looking for the floor.
                if collision.loading(&here.worldspace, here.pos, 2.0) {
                    return;
                }
                start.worldspace = None;
                if let Some((at, yaw)) = interior_spawn(&start.arrivals, physics.world(&here.worldspace), here.pos) {
                    feet = at;
                    if let Some(yaw) = yaw {
                        look = Look::new(yaw, 0.0);
                    }
                } else {
                    warn!("player: no arrival marker or floor under the camera; spawning at the eye");
                }
            } else if start.worldspace.is_none() {
                // The ground under a camera high in the air may still be streaming in.
                if collision.loading(&here.worldspace, here.pos, 2.0) {
                    return;
                }
                feet = drop_in(physics.world(&here.worldspace), here.pos);
            }
            let body = spawn_body(&mut commands, &visual, &keymap.0, (feet, look.yaw), parent.parent(), characters.is_some());
            let mut camera = PlayerCamera::new(body);
            camera.set_look(look);
            commands.entity(cam).insert(camera);
            mode.body = Some(body);
            mode.last_ground = None;
            spot.0 = Some((feet, look.yaw));
            free.enabled = false;
            info!("player: spawned at {:.1?} in {}", here.pos.to_f64(), here.worldspace.as_str());
        }
        (true, Some(_)) => {
            // Checked every frame, for whoever switched it on; written only then.
            if free.enabled {
                free.enabled = false;
            }
        }
        (false, Some(body)) => {
            commands.entity(body).despawn();
            commands.entity(cam).remove::<PlayerCamera>();
            mode.body = None;
            // Hand the camera back without a snap (as `doors::sync_free_camera`).
            let (yaw, pitch, _) = global.rotation().to_euler(EulerRot::YXZ);
            free.yaw = yaw;
            free.pitch = pitch;
            free.velocity = Vec3::ZERO;
            free.enabled = true;
        }
        (false, None) => {}
    }
}

/// A saved body (action and mover state) for the next arrival: a save load puts it back
/// after its travel (`saves.rs`).
#[derive(Resource, Default)]
pub struct RestoreBody(pub Option<(ActionState, Locomotion)>);

/// The last arrival pose, feet and yaw (door marker, save-load position or first spawn; the
/// ground placement on release refines it): where the fall guards return the player when no
/// ground is known ([`guard_fall`]). Second: where the player last stood in this life, whatever the
/// worldspace: an arrival with no ground around it goes back there ([`await_ground`]).
#[derive(Resource, Default, Clone, Debug)]
pub struct ArrivalSpot(pub Option<(WorldPos, f32)>, pub(crate) Option<(Location, f32)>);

/// A load's arrival replaces the player's body (save.md "Loading": a load is a full replace, never
/// a merge; player-death.md "Revive"): the old body goes and a fresh one takes its place, as
/// Unreal's `GameMode::RestartPlayer` spawns a new pawn rather than repairing the old one. Every
/// piece of runtime control state the old body carried goes with it, whatever put it there: a
/// death (`sf_death_bevy` sees the dead body gone and ends the cycle), a knockdown a physics layer
/// holds (`Downed`, `PhysicsHeld`; the layer drops a takeover whose body is gone), a reaction, a
/// held input (BG-342). [`arrive`], next in the chain, then puts the saved action and mover state
/// on it; the combat glue arms it and the stats link fills its vitals from the loaded sheet.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn respawn_on_load(
    mut commands: Commands,
    mut arrived: MessageReader<TravelArrived>,
    mut mode: ResMut<PlayerMode>,
    visual: Res<PlayerVisual>,
    characters: Option<Res<sf_character_bevy::Characters>>,
    keymap: Res<sf_ui_bevy::UiKeymap>,
    mut cams: Query<&mut PlayerCamera>,
    old: Query<(&ActionBody, &ChildOf, Has<sf_death_bevy::Dead>), With<PlayerBody>>,
) {
    // Only a load's own move ([`TravelArrived::reload`]): a door travel carries the body along as
    // it is (one that arrives after the player died during its fade-out leaves the corpse dead).
    for travel in arrived.read().filter(|t| t.reload) {
        let Ok(mut camera) = cams.get_mut(travel.traveler) else { continue };
        let Ok((body, parent, dead)) = old.get(camera.follow) else { continue };
        let pose = (body.loco.position, body.loco.motion.yaw);
        let fresh = spawn_body(&mut commands, &visual, &keymap.0, pose, parent.parent(), characters.is_some());
        commands.entity(camera.follow).despawn();
        info!("player: a fresh body for the load ({} -> {fresh}{})", camera.follow, if dead { ", was dead" } else { "" });
        camera.follow = fresh;
        mode.body = Some(fresh);
    }
}

/// A door moved the camera: the body follows to the arrival marker (a load: the saved body). Public for the "leave, come
/// back" test (`mw_exterior_bevy`), which has no streamed world for the whole plugin.
pub fn arrive(
    mut commands: Commands,
    mut arrived: MessageReader<TravelArrived>,
    mut mode: ResMut<PlayerMode>,
    mut spot: ResMut<ArrivalSpot>,
    mut cams: Query<&mut PlayerCamera>,
    mut bodies: Query<(&mut ActionBody, Option<&mut ActionCharacter>), With<PlayerBody>>,
    mut restore: ResMut<RestoreBody>,
) {
    for travel in arrived.read() {
        let Ok(mut camera) = cams.get_mut(travel.traveler) else { continue };
        let Ok((mut body, character)) = bodies.get_mut(camera.follow) else { continue };
        let feet = travel.to.pos.offset(Vec3::NEG_Y * mw_doors_bevy::ARRIVAL_EYE_M);
        let look = Look::from_dir(travel.rotation * Vec3::NEG_Z);
        // A load from the main menu arrives before there is a body: its saved one must not wait here for the next
        // door, which would put the player at the save's place in another world (BG-404).
        match restore.0.take().filter(|_| travel.reload) {
            // The saved mover state is at the saved feet (`saves.rs` travels there).
            Some((state, loco)) => {
                body.restore(loco);
                if let Some(mut character) = character {
                    character.state = state;
                    // No physics layer survives a load: a move one held when the save was made (a
                    // knockdown) is handed back on the body's first step and takes its get-up
                    // exit, as OpenMW's loaded knockdown gets up (BG-342). Any other move ignores it.
                    commands.entity(camera.follow).insert(PhysicsHandBack(true));
                }
            }
            None => body.teleport(feet, look.yaw),
        }
        let (cell, _) = to_grid(feet);
        body.frame_origin = from_grid(&cell, &Transform::IDENTITY);
        camera.set_look(Look::new(look.yaw, 0.0));
        mode.last_ground = None;
        spot.0 = Some((body.loco.position, body.loco.motion.yaw));
        if travel.reload {
            spot.1 = None; // another life's place
        }
        // The cut re-streams the collision (a load reloads every resident cell): hold the body
        // until the floor under it is in (`await_ground`).
        commands.entity(camera.follow).insert(AwaitingGround);
    }
}

/// Releases the arrived body ([`AwaitingGround`]) once the collision around its feet is in and
/// the fade's destination is ready; keeps the screen black meanwhile, so the frozen frames
/// never show. Gives up after [`ARRIVAL_WAIT_MAX_SECS`], with nothing to stand on while the collision
/// still loads after [`ARRIVAL_GIVE_UP_SECS`]. On release the feet go onto the ground
/// below ([`ground_below`]), which seeds `last_ground` and the [`ArrivalSpot`]. Ground further down
/// leaves the body as is (it falls, or swims). Nothing below at all, a hole or a floor that never
/// loaded (BG-33): onto the nearest ground in sight ([`near_ground`]), else back to where the
/// player last stood (once: that place is forgotten until they stand again), else onto any ground
/// near.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn await_ground<P: GroundProbe + Resource>(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut waited: Local<f32>,
    collision: sf_physics_bevy::CollisionReady,
    active: Res<ActiveWorldspace>,
    probe: Res<P>,
    mut mode: ResMut<PlayerMode>,
    mut spot: ResMut<ArrivalSpot>,
    mut fade: ResMut<FadeTransition>,
    mut travel: MessageWriter<StartTravel>,
    cams: Query<(Entity, &PlayerCamera)>,
    // The player body (`arrive`, `guard_fall`); a training dummy waits on its own (`dummy.rs`).
    mut bodies: Query<(Entity, &mut ActionBody), (With<AwaitingGround>, With<PlayerBody>)>,
) {
    if fade.travel_ahead() {
        *waited = 0.0; // the next arrival has its whole time
        return; // held until it is there
    }
    let Some((entity, mut body)) = bodies.iter_mut().next() else {
        *waited = 0.0;
        return;
    };
    *waited += time.delta_secs();
    let feet = body.loco.position;
    // Not before the fade's destination is ready: until then the worldspace's directory may not
    // be known, and an unknown worldspace reads as "collision in".
    let arriving = matches!(fade.phase(), FadePhase::Hold { ready: None, .. });
    let loading = active.0.as_ref().is_some_and(|ws| collision.loading(ws, feet, ARRIVAL_GROUND_MARGIN_M));
    if arriving || loading {
        if *waited < ARRIVAL_WAIT_MAX_SECS {
            fade.hold();
            return;
        }
        if loading && *waited < ARRIVAL_GIVE_UP_SECS && ground_below(&*probe, feet, &body.params).is_none() {
            return;
        }
        warn!("player: no collision at {:.1?} after {:.0} s; moving anyway", feet.to_f64(), *waited);
    }
    commands.entity(entity).remove::<AwaitingGround>();
    *waited = 0.0;
    let ground = if let Some(ground) = ground_below(&*probe, feet, &body.params) {
        feet.offset(Vec3::Y * ground)
    } else if probe.probe_one(ProbeQuery::down(feet, FLOOR_SEARCH_M)).is_some() {
        return;
    } else if let Some(near) = near_ground(&*probe, feet, &body.params, true) {
        warn!("player: nothing below {:.1?}; onto the ground at {:.1?}", feet.to_f64(), near.to_f64());
        near
    } else if let Some((to, yaw)) = spot.1.take()
        && let Some((cam, _)) = cams.iter().find(|(_, c)| c.follow == entity)
    {
        warn!("player: no ground around {:.1?}; back to {:.1?} in {}", feet.to_f64(), to.pos.to_f64(), to.worldspace.as_str());
        let to = Location::new(to.worldspace, to.pos.offset(Vec3::Y * mw_doors_bevy::ARRIVAL_EYE_M));
        // `Look` faces +Z at yaw 0, a rotation -Z.
        travel.write(StartTravel { traveler: cam, to, rotation: Quat::from_rotation_y(yaw + std::f32::consts::PI), reload: false, party: true });
        commands.entity(entity).insert(AwaitingGround);
        return;
    } else if let Some(near) = near_ground(&*probe, feet, &body.params, false) {
        warn!("player: no ground in sight of {:.1?}; onto the ground at {:.1?}", feet.to_f64(), near.to_f64());
        near
    } else {
        warn!("player: no ground around {:.1?} and no place to go back to", feet.to_f64());
        return;
    };
    let mut loco = body.loco.clone();
    loco.position = ground.offset(Vec3::Y * GROUND_OFFSET_M);
    loco.vertical_speed = 0.0;
    mode.last_ground = Some(loco.position);
    spot.0 = Some((loco.position, loco.motion.yaw));
    body.restore(loco);
}

/// The ground height under `feet`, relative to them (meters, up), within
/// [`PLACE_ABOVE_M`] above and [`PLACE_BELOW_M`] below. Two stages (`OpenMW`
/// `MovementSolver::traceDown`, `movementsolver.cpp:90`, commit 4e718b50): a sphere of the body's
/// radius swept down, then a thin ray; the ray wins when the two disagree by more than
/// [`SHAPE_RAY_TOLERANCE_M`] or the sphere's ground is too steep (door destinations that
/// intersect other geometry once the body's width counts). A cast that starts inside a solid
/// counts as no hit.
pub(crate) fn ground_below(probe: &impl GroundProbe, feet: WorldPos, params: &MoverParams) -> Option<f32> {
    let from = feet.offset(Vec3::Y * PLACE_ABOVE_M);
    let max = PLACE_ABOVE_M + PLACE_BELOW_M;
    let started_out = |h: &GroundHit| h.distance > 1e-3;
    let shape = probe.probe_one(ProbeQuery::sphere(from, Vec3::NEG_Y, max, params.radius)).filter(started_out);
    let ray = probe.probe_one(ProbeQuery::down(from, max)).filter(started_out);
    let height = |h: GroundHit| feet.delta_f32(h.point).y;
    match (shape, ray) {
        (Some(s), Some(r)) if (height(s) - height(r)).abs() > SHAPE_RAY_TOLERANCE_M || !s.walkable(params.min_normal_y()) => Some(height(r)),
        (Some(s), _) => Some(height(s)),
        (None, r) => r.map(height),
    }
}

/// The nearest place around `feet` where a body can stand: circles outward to [`HOLE_SEARCH_M`], at
/// the feet's height first ([`ground_below`]), then on whatever is further down. `in_sight`: only over
/// points a straight level line from the spot reaches, so not behind a wall or outside the room.
fn near_ground(probe: &impl GroundProbe, feet: WorldPos, params: &MoverParams, in_sight: bool) -> Option<WorldPos> {
    let chest = feet.offset(Vec3::Y * (params.height * 0.5));
    let stands = |at: WorldPos| {
        let on = ProbeQuery::sphere(at.offset(Vec3::Y * PLACE_ABOVE_M), Vec3::NEG_Y, PLACE_ABOVE_M + SHAPE_RAY_TOLERANCE_M, params.radius);
        let flat = probe.probe_one(on).is_some_and(|h| h.distance > 1e-3 && h.walkable(params.min_normal_y()));
        // Ground on every side too: at an edge the body would slide off, back into the hole.
        let held = || {
            [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].into_iter().all(|side| {
                let from = at.offset(side * params.radius + Vec3::Y * PLACE_ABOVE_M);
                probe.probe_one(ProbeQuery::down(from, PLACE_ABOVE_M + SHAPE_RAY_TOLERANCE_M)).is_some()
            })
        };
        let room = || probe.probe_one(ProbeQuery::ray(at.offset(Vec3::Y * GROUND_OFFSET_M), Vec3::Y, params.height)).is_none();
        flat && held() && room()
    };
    for deep in [false, true] {
        let mut radius = HOLE_STEP_M;
        while radius <= HOLE_SEARCH_M {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred points at most")]
            let points = (std::f32::consts::TAU * radius / HOLE_STEP_M).ceil() as u16;
            for i in 0..points {
                let (sin, cos) = (std::f32::consts::TAU * f32::from(i) / f32::from(points)).sin_cos();
                let dir = Vec3::new(sin, 0.0, cos);
                if in_sight && probe.probe_one(ProbeQuery::ray(chest, dir, radius + params.radius)).is_some() {
                    continue;
                }
                let over = feet.offset(dir * radius);
                let ground = if deep {
                    probe.probe_one(ProbeQuery::down(over, FLOOR_SEARCH_M)).filter(|h| h.distance > 1e-3).map(|h| h.point)
                } else {
                    ground_below(probe, over, params).map(|y| over.offset(Vec3::Y * y))
                };
                if let Some(at) = ground.filter(|at| stands(*at)) {
                    return Some(at);
                }
            }
            radius += HOLE_STEP_M;
        }
    }
    None
}

/// The body lives on the camera's worldspace grid (doors move the camera between grids).
fn follow_worldspace(
    mut commands: Commands,
    cams: Query<(&PlayerCamera, &ChildOf)>,
    bodies: Query<&ChildOf, With<PlayerBody>>,
) {
    for (camera, parent) in &cams {
        if let Ok(body_parent) = bodies.get(camera.follow)
            && body_parent.parent() != parent.parent()
        {
            commands.entity(camera.follow).insert(ChildOf(parent.parent()));
        }
    }
}

/// After the interpolation: the drawn root back into canonical grid coordinates.
fn regrid(mut bodies: Query<(&mut ActionBody, &mut CellCoord, &mut Transform), With<PlayerBody>>) {
    for (mut body, mut cell, mut transform) in &mut bodies {
        let world = body.frame_origin.offset(transform.translation);
        let (c, local) = to_grid(world);
        if *cell != c {
            *cell = c;
        }
        transform.translation = local.translation;
        body.frame_origin = from_grid(&c, &Transform::IDENTITY);
    }
}

/// A hole in the collision drops the body; three guards put it back and hold it until the
/// ground there is in ([`AwaitingGround`]): [`FALL_LIMIT_M`] below its last ground (back
/// there); in an interior, [`INTERIOR_VOID_MARGIN_M`] below the cell's lowest fixed body (back
/// to the [`ArrivalSpot`]; `OpenMW` `Scene::playerMoved`, `scene.cpp:575`, commit 4e718b50); in
/// the exterior, under the world's kill height (back to the last ground, else the arrival spot).
/// A grounded frame costs one check; a falling one a world lookup and a comparison.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn guard_fall(
    mut commands: Commands,
    mut mode: ResMut<PlayerMode>,
    mut spot: ResMut<ArrivalSpot>,
    physics: Res<Physics>,
    active: Res<ActiveWorldspace>,
    mut bodies: Query<(&mut ActionBody, Has<AwaitingGround>), With<PlayerBody>>,
) {
    let Some(entity) = mode.body else { return };
    let Ok((mut body, waiting)) = bodies.get_mut(entity) else { return };
    let here = body.loco.render_position();
    if body.loco.grounded.is_some() {
        // Standing still leaves both unchanged.
        if mode.last_ground != Some(here) {
            mode.last_ground = Some(here);
        }
        if let Some(ws) = active.0.as_ref().filter(|_| !waiting) {
            let yaw = body.loco.motion.yaw;
            let known = spot.1.as_ref().is_some_and(|(stood, facing)| stood.worldspace == *ws && (stood.pos, *facing) == (here, yaw));
            if !known {
                match &mut spot.1 {
                    Some((stood, facing)) if stood.worldspace == *ws => (stood.pos, *facing) = (here, yaw),
                    other => *other = Some((Location::new(ws.clone(), here), yaw)),
                }
            }
        }
        return;
    }
    if waiting {
        return;
    }
    let yaw = body.loco.motion.yaw;
    let last = mode.last_ground.map(|g| (g, yaw));
    let back = if let Some((ground, _)) = last
        && ground.delta_f32(here).y < -FALL_LIMIT_M
    {
        warn!("player: fell {FALL_LIMIT_M} m (no collision below?); back to {:.1?}", ground.to_f64());
        last
    } else {
        let Some((ws, world)) = active.0.as_ref().and_then(|ws| Some((ws, physics.world(ws)?))) else { return };
        let y = here.to_f64().y;
        if ws.as_str() == mw_world::ids::EXTERIOR {
            if !world.kill_height().is_some_and(|kill| y < kill) {
                return;
            }
            warn!("player: fell under the kill height of {}; back to the last ground or arrival", ws.as_str());
            last.or(spot.0)
        } else {
            if !world.lowest_fixed().is_some_and(|low| y < low - f64::from(INTERIOR_VOID_MARGIN_M)) {
                return;
            }
            warn!("player: fell into the void under {}; back to the arrival spot", ws.as_str());
            spot.0.or(last)
        }
    };
    let Some((feet, yaw)) = back else { return };
    body.teleport(feet, yaw);
    body.frame_origin = from_grid(&to_grid(feet).0, &Transform::IDENTITY);
    commands.entity(entity).insert(AwaitingGround);
}

/// NPCs steer around the player (ORCA obstacle, `walkers.rs`).
fn obstacle(mut bodies: Query<(&ActionBody, &mut AvoidObstacle), With<PlayerBody>>) {
    for (body, mut o) in &mut bodies {
        o.position = body.loco.render_position();
        o.velocity = body.loco.motion.velocity;
    }
}

/// [`PlayerMode::paused`] switches the player's input context off. A dead body's stays off
/// (`sf_death_bevy` owns it until the player is back). A comparison every frame, never a test for a
/// changed mode: others write the activity too (a revive while paused switches it on). Inserted only
/// when it differs, since every insert is a command, a sync point and an input observer's run.
#[allow(clippy::type_complexity)] // system parameters
fn controls_active(
    mode: Res<PlayerMode>,
    mut commands: Commands,
    bodies: Query<(Entity, &ContextActivity<PlayerControls>), (With<PlayerBody>, Without<sf_death_bevy::Dead>)>,
) {
    for (body, activity) in &bodies {
        if **activity == mode.paused {
            commands.entity(body).insert(ContextActivity::<PlayerControls>::new(!mode.paused));
        }
    }
}

/// The cursor is grabbed and hidden while gameplay owns the mouse ([`wants_grab`]): the player's
/// views and the free camera (F11) alike. While wanted the grab is held every frame, not only set
/// on the edge: other writers drop it, notably Bevy's free camera controller, whose right button
/// grab ends with the cursor freed and shown on the release (`run_freecamera_controller`, before
/// `Update`). Freeing happens once, on the edge, so whoever freed it (a menu, the console's
/// click-select) keeps it.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn grab_cursor(
    mode: Res<PlayerMode>,
    console: Option<Res<ConsoleOpen>>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut grabbed: Local<bool>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else { return };
    let want = wants_grab(&mode, window.focused, console.is_some_and(|c| c.0));
    if want {
        if cursor.grab_mode != GAMEPLAY_GRAB || cursor.visible {
            cursor.grab_mode = GAMEPLAY_GRAB;
            cursor.visible = false;
        }
    } else if *grabbed {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    *grabbed = want;
}

/// Gameplay owns the mouse: a body is driven or the free camera flies (F11: the player is off),
/// nothing paused it (menus, dialogue), the console is closed, the window has focus. Not while the
/// player is wanted but has no body yet (the spawn waits for the world).
fn wants_grab(mode: &PlayerMode, focused: bool, console: bool) -> bool {
    (mode.body.is_some() || !mode.on) && !mode.paused && !console && focused
}

/// How gameplay grabs the cursor. On Windows, winit's `Locked` clips the cursor to one pixel at
/// wherever it is when the grab lands, which is outside the window when focus came from elsewhere
/// (taskbar, terminal): the cursor stays there, visible, and clicks go to the window behind.
/// `Confined` with the cursor hidden clips it to the window's centre instead (winit
/// `refresh_os_cursor`). Elsewhere `Locked` is right (macOS has no `Confined`; X11 falls back to it).
/// Mouse look reads raw motion, so neither mode affects it.
const GAMEPLAY_GRAB: CursorGrabMode = if cfg!(target_os = "windows") { CursorGrabMode::Confined } else { CursorGrabMode::Locked };

// --- activation ---------------------------------------------------------------------------------

/// The activation rules' data: records and the reach.
#[derive(Resource)]
struct Activation {
    db: Option<Arc<RecordDb>>,
    /// `iMaxActivateDist`, meters.
    reach_m: f32,
}

/// The records a fighter's weapon and armour are read from, replaced (items made in play). Not a change to who builds
/// tables from them: the content is the same.
pub fn set_item_records(world: &mut World, records: Arc<RecordDb>) {
    if let Some(mut defense) = world.get_resource_mut::<defense::DefenseRecords>() {
        defense.bypass_change_detection().db = records.clone();
    }
    if let Some(mut feel) = world.get_resource_mut::<hit_feel::HitFeelRecords>() {
        feel.bypass_change_detection().db = records.clone();
    }
    let Some(mut poise) = world.get_resource_mut::<poise::PoiseRecords>() else { return };
    let old = std::mem::replace(&mut poise.bypass_change_detection().db, records.clone());
    poise::redress_replaced(world, &old, &records);
}

/// The records the focus prompt names things from, replaced (records made in play); nothing in a run without records.
pub fn set_focus_records(world: &mut World, records: Arc<RecordDb>) {
    if let Some(mut activation) = world.get_resource_mut::<Activation>()
        && activation.db.is_some()
    {
        activation.db = Some(records);
    }
}

/// What E activates now: the HUD's prompt; `mw_scripts_bevy` latches a press on it into
/// [`UsePresses`], which `mw_interaction_bevy` turns into an `ActivateCommand` (`IN32c1`).
#[derive(Resource, Default, Debug)]
pub struct Focus {
    pub target: Option<FocusTarget>,
    /// The ray's first hit within reach, activatable or not (a nameless static such as a chair):
    /// the player's focus candidate for the interaction shell (`mw_interaction_bevy`).
    pub hit: Option<FocusHit>,
    /// Where the ray met [`Self::hit`].
    pub at: Option<WorldPos>,
    /// The player holds something in its hands (`mw_interaction_bevy::carry`, IN-CARRY-KEYS): no
    /// target nor hit, and the HUD prompts the carried keys (attack throws, interact puts down).
    pub carrying: bool,
}

/// The focus ray's raw first hit: the placement (its script handle) and its distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusHit {
    pub handle: ScriptHandle,
    /// From the player's side (the camera arm subtracted), meters.
    pub distance: f32,
}

/// Use presses latched in `Update` on the focused target, each consumed once by the next fixed
/// tick (`mw_interaction_bevy` writes one `ActivateCommand` per press): a frame with no fixed tick
/// loses none, a frame with two doubles none.
#[derive(Resource, Default, Debug)]
pub struct UsePresses(pub VecDeque<ScriptHandle>);

/// The focus ray's system (inside [`FocusUpdate`]): systems that refine [`Focus`] before the HUD
/// and the Use press read it order `.in_set(FocusUpdate).after(FocusRay)`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FocusRay;

#[derive(Clone, Debug)]
pub struct FocusTarget {
    pub handle: ScriptHandle,
    /// Base record id.
    pub record: String,
    /// The record's display name.
    pub name: String,
    /// The prompt's verb (`None`: the name only, as Morrowind's tooltip). Row words are borrowed,
    /// a data label (`sf.interact.verb`, `IN48d`) is owned.
    pub verb: Option<Cow<'static, str>>,
    /// From the player's side (the camera arm subtracted), meters.
    pub distance: f32,
    /// The second verb, the ring, the hold list and state tags (`mw_interaction_bevy` fills them
    /// from the interaction focus; the ray writes none).
    pub extras: PromptExtras,
}

/// A [`FocusTarget`]'s prompt beyond its primary verb (interaction-actions.md "The model").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromptExtras {
    /// The Use Secondary key's verb (`None`: no second valid verb).
    pub secondary: Option<Cow<'static, str>>,
    /// The secondary must be held to commit (the ring shows).
    pub commit: bool,
    /// How far that hold has filled (0-1), while it runs.
    pub commit_progress: Option<f32>,
    /// The hold list's rows in order while it is open (empty: closed).
    pub rows: Vec<Cow<'static, str>>,
    /// The highlighted row (`None`: none).
    pub highlight: Option<usize>,
    /// The target's state tags (`lit`, `owned`).
    pub state: Vec<&'static str>,
}

/// A record's display name and its prompt verb.
pub type Activatable = (String, Option<&'static str>);

/// Whether a record can be activated, with its name and the prompt's verb. `OpenMW` focuses what
/// has a tooltip (`MWClass::*::hasToolTip`: a non-empty name; statics have none,
/// `apps/openmw/mwclass/*.cpp`, commit 4e718b50); activation then is the class's
/// `activate`: NPCs talk, doors and containers open, books read, items are taken, carryable
/// lights too; a living creature or a fixed light shows its name only. The verbs are the
/// activation table's (`mw_interaction::activation`, [`mw_interaction::primary`]: the class's first
/// offered row; a light's `Carryable` the only condition known here, `IN32c2`).
pub fn activatable(db: &RecordDb, record: &str) -> Option<Activatable> {
    use mw_interaction::{Condition, RecordClass as C, primary};
    use tes3::esp::{
        Activator, Alchemy, Apparatus, Armor, Book, Clothing, Container, Creature, Door, Ingredient, Light, LightFlags, Lockpick,
        MiscItem, Npc, Probe, RepairItem, Weapon,
    };
    let id = RecordId::new(record);
    let verb = |class, holds: &dyn Fn(Condition) -> bool| primary(class, holds, |_| true).map(|row| row.prompt);
    let named = |name: &str, class| (!name.is_empty()).then(|| (name.to_owned(), verb(class, &|_| false)));
    macro_rules! classes {
        ($($ty:ty => $class:expr),* $(,)?) => {
            $(if let Some(r) = db.get::<$ty>(&id) { return named(&r.name, $class); })*
        };
    }
    classes! {
        Npc => C::Npc,
        Door => C::Door,
        Container => C::Container,
        Activator => C::Activator,
        Book => C::Book,
        Creature => C::Creature,
        Weapon => C::Weapon,
        Armor => C::Armor,
        Clothing => C::Clothing,
        Ingredient => C::Ingredient,
        MiscItem => C::MiscItem,
        Alchemy => C::Alchemy,
        Apparatus => C::Apparatus,
        Lockpick => C::Lockpick,
        Probe => C::Probe,
        RepairItem => C::RepairItem,
    }
    if let Some(l) = db.get::<Light>(&id) {
        let carry = l.data.flags.contains(LightFlags::CAN_CARRY);
        return (!l.name.is_empty()).then(|| (l.name.clone(), verb(C::Light, &|c| carry && c == Condition::Carryable)));
    }
    None
}

/// The prompt's verb on a dead body of `record` (an `NPC_` or `CREA`): the class's first row offered
/// while dead ("Search", `mw_rpg_bevy::body_loot`; interaction-adapter.md "Activation per record class").
pub fn dead_body_verb(db: &RecordDb, record: &str) -> Option<&'static str> {
    use mw_interaction::{Condition, RecordClass as C, primary};
    let id = RecordId::new(record);
    let class = if db.get::<tes3::esp::Npc>(&id).is_some() {
        C::Npc
    } else if db.get::<tes3::esp::Creature>(&id).is_some() {
        C::Creature
    } else {
        return None;
    };
    primary(class, |c| c == Condition::Dead, |_| true).map(|row| row.prompt)
}

/// A fighter's corpse as the focus ray reads it.
type Corpses = (&'static CorpseShape, &'static CharacterPlacement, &'static mw_walkers_bevy::walkers::ActorSpace);

/// Where a fighter's corpse lies for the focus ray: combat took its mover, so its last feet and
/// capsule are kept at death (`npc_fighters::bury`). A walker's corpse keeps its parked mover.
#[derive(Component, Clone, Copy, Debug)]
pub struct CorpseShape {
    pub feet: WorldPos,
    pub radius: f32,
    pub height: f32,
}

/// Whose body the focus ray hit last, so that [`update_focus`] walks the loaded placements once per thing looked at and not
/// once per frame (`PhysicsStreaming` answers placement -> body only).
#[derive(Default)]
pub(crate) struct LastOwner(Option<(BodyId, Owner)>);

pub(crate) enum Owner {
    /// Asked again on every use whether it is loaded here and still has this body: a body's id says nothing by itself (each
    /// worldspace counts its own, a rebuilt one starts over), the two maps do.
    Placement(ScriptHandle),
    /// No loaded placement of this worldspace has the body (a splinter of a broken thing). True for exactly as long as nobody
    /// has written the loaded placements or the streamed bodies since: their change ticks, compared rather than `is_changed`,
    /// which would miss a write during a frame that never got here (a menu, a fade). In the game something writes them every
    /// frame, so such a body is searched for every frame, as ever; nobody can say sooner that its placement came.
    Nobody(WorldspaceId, [bevy_ecs::change_detection::Tick; 2]),
}

/// How often [`LastOwner`] walked the loaded placements.
#[cfg(test)]
#[derive(Resource, Default)]
struct OwnerScans(usize);

impl LastOwner {
    /// The loaded placement of `ws` whose body is `body`; `scanned` is told when that took the walk over all of them.
    fn of(
        &mut self,
        body: BodyId,
        ws: &WorldspaceId,
        placements: &Res<ScriptPlacements>,
        streaming: &Res<PhysicsStreaming>,
        scanned: impl FnOnce(),
    ) -> Option<ScriptHandle> {
        let has = |h: ScriptHandle| streaming.body(ws, PlacementId(h.0)) == Some(body);
        let written = [placements.last_changed(), streaming.last_changed()];
        match &self.0 {
            Some((b, Owner::Placement(h))) if *b == body && has(*h) && placements.loaded.get(h).is_some_and(|p| p.worldspace == ws.as_str()) => {
                return Some(*h);
            }
            Some((b, Owner::Nobody(w, seen))) if *b == body && w == ws && *seen == written => return None,
            _ => {}
        }
        scanned();
        let found = placements.loaded.iter().find(|(h, p)| p.worldspace == ws.as_str() && has(**h)).map(|(h, _)| *h);
        self.0 = Some((body, found.map_or_else(|| Owner::Nobody(ws.clone(), written), Owner::Placement)));
        found
    }
}

/// An actor with a mover, as a ray reads it.
type Movers = (&'static Mover, &'static CharacterPlacement, &'static mw_walkers_bevy::walkers::ActorSpace, Has<mw_walkers_bevy::physics::Dead>);

/// What a ray through the world can meet, and which placement that is: the player's focus and the console's click
/// ([`console_pick`]) read the same. Never the player.
#[derive(SystemParam)]
pub(crate) struct Aimable<'w, 's> {
    physics: Res<'w, Physics>,
    streaming: Option<Res<'w, PhysicsStreaming>>,
    placements: Res<'w, ScriptPlacements>,
    listed: Res<'w, FocusBodies>,
    actors: Query<'w, 's, Movers, Without<PlayerBody>>,
    corpses: Query<'w, 's, Corpses, (With<mw_walkers_bevy::physics::Dead>, Without<Mover>)>,
}

impl Aimable<'_, '_> {
    /// The actors within `near` metres of `here`, and which of them are dead.
    fn actor_shapes(&self, here: &Location, near: f32) -> (Vec<ActorShape>, Vec<ScriptHandle>) {
        let mut dead = Vec::new();
        let mut shapes: Vec<ActorShape> = self
            .actors
            .iter()
            .filter(|(m, _, space, _)| space.0 == here.worldspace && here.pos.delta_f32(m.loco.render_position()).length() < near)
            .map(|(m, p, _, is_dead)| {
                if is_dead {
                    dead.push(ScriptHandle(p.0.0));
                }
                ActorShape { handle: ScriptHandle(p.0.0), feet: m.loco.render_position(), radius: m.params.radius, height: m.params.height }
            })
            .collect();
        for (c, p, space) in &self.corpses {
            if space.0 == here.worldspace && here.pos.delta_f32(c.feet).length() < near {
                dead.push(ScriptHandle(p.0.0));
                shapes.push(ActorShape { handle: ScriptHandle(p.0.0), feet: c.feet, radius: c.radius, height: c.height });
            }
        }
        (shapes, dead)
    }

    /// The hit body's placement: a level's own object, else a streamed one (statics, doors, items: `PhysicsStreaming`
    /// keeps placement -> body, `last` the way back; `scanned` is told when that took the walk over all of them).
    fn owner(&self, worldspace: &WorldspaceId, body: BodyId, last: &mut LastOwner, scanned: impl FnOnce()) -> Option<ScriptHandle> {
        if let Some(b) = self.listed.get(worldspace, body) {
            return Some(ScriptHandle(b.placement.0));
        }
        last.of(body, worldspace, &self.placements, self.streaming.as_ref()?, scanned)
    }
}

/// `OpenMW`'s focus ray (`World::getFocusObject`, `apps/openmw/mwworld/worldimp.cpp`, commit
/// 4e718b50): from the camera through the screen centre, `iMaxActivateDist` plus the camera
/// distance long; the hit distance minus the camera distance must be within `iMaxActivateDist`.
/// Ours starts at the player's own depth: somebody between the camera and the player is behind them, not in reach (BG-405).
/// The first thing the ray hits is the focus ([`focus_ray`]): a wall or a static in front
/// blocks, and what it hits shows a prompt only if it is [`activatable`]. Terrain doesn't
/// block (`OpenMW`'s default `terrain obstructs focus` is off).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn update_focus(
    mut focus: ResMut<Focus>,
    activation: Res<Activation>,
    aimable: Aimable,
    fade: Res<FadeTransition>,
    mode: Res<PlayerMode>,
    cams: Query<(Entity, &GlobalTransform, Option<&PlayerCamera>), With<mw_doors_bevy::DoorUser>>,
    positions: WorldPosOf,
    mut names: Local<HashMap<String, Option<Activatable>>>,
    (bodies, rules): (Query<&ActionCharacter, With<PlayerBody>>, Option<Res<ActionRules>>),
    localizer: Option<Res<sf_ui_bevy::UiLocalizer>>,
    (mut last, mut called): (Local<LastOwner>, Local<LastName>),
    #[cfg(test)] (mut scans, mut words): (Option<ResMut<OwnerScans>>, Option<ResMut<WordsBuilt>>),
) {
    // Its words are used again while the player looks at the same thing.
    let shown = focus.target.take();
    focus.hit = None;
    focus.at = None;
    let Some(db) = activation.db.as_deref() else { return };
    if activation.is_changed() {
        names.clear(); // other records: the same id may name another thing now (a load)
    }
    // A body that is down (knocked down or dead under physics) can do nothing: nothing in focus, no prompt (BG-344).
    let down = mode.body.and_then(|b| bodies.get(b).ok()).is_some_and(|c| rules.as_deref().is_some_and(|r| r.down(c)));
    if fade.is_active() || mode.paused || down {
        return;
    }
    let Ok((cam, global, camera)) = cams.single() else { return };
    let Some(here) = positions.location(cam) else { return };
    let arm = camera.and_then(PlayerCamera::pose).map_or(0.0, |p| p.arm_length);
    let reach = activation.reach_m;
    let (shapes, dead) = aimable.actor_shapes(&here, reach + arm + 2.0);
    let owner = |body: BodyId| {
        aimable.owner(&here.worldspace, body, &mut last, || {
            #[cfg(test)]
            if let Some(n) = scans.as_mut() {
                n.0 += 1;
            }
        })
    };
    let world = aimable.physics.world(&here.worldspace);
    let picked = focus_ray(world, here.pos, global.forward().as_vec3(), arm, reach, owner, &shapes);
    let Some((handle, distance)) = picked else { return };
    focus.hit = Some(FocusHit { handle, distance });
    focus.at = Some(here.pos.offset(global.forward().as_vec3() * (arm + distance)));
    // Its verbs are its def's alone: the interaction adapter's prompt fills them in.
    if let Some(b) = aimable.listed.of(&here.worldspace, PlacementId(handle.0)) {
        let name = called.of(b, localizer.as_ref(), || {
            #[cfg(test)]
            if let Some(n) = words.as_mut() {
                n.0 += 1;
            }
        });
        let (record, name) = same_words(shown, handle, &b.record, name);
        focus.target = Some(FocusTarget { handle, record, name, verb: None, distance, extras: PromptExtras::default() });
        return;
    }
    let Some(placed) = aimable.placements.loaded.get(&handle) else { return };
    if !names.contains_key(&placed.record) {
        names.insert(placed.record.clone(), activatable(db, &placed.record));
    }
    let Some(Some((name, verb))) = names.get(&placed.record) else { return };
    // A dead body offers its search, whatever the living record offers.
    let verb = if dead.contains(&handle) { dead_body_verb(db, &placed.record) } else { *verb };
    let (record, name) = same_words(shown, handle, &placed.record, name);
    focus.target = Some(FocusTarget { handle, record, name, verb: verb.map(Cow::Borrowed), distance, extras: PromptExtras::default() });
}

/// The record and name of the target `handle`: those of `shown`, the frame before's, while they still say the same.
fn same_words(shown: Option<FocusTarget>, handle: ScriptHandle, record: &str, name: &str) -> (String, String) {
    match shown {
        Some(t) if t.handle == handle && t.record == record && t.name == name => (t.record, t.name),
        _ => (record.to_owned(), name.to_owned()),
    }
}

/// What the prompt called the last [`FocusBody`], so that its text key is looked up once per thing looked at
/// and language, not once per frame.
#[derive(Default)]
struct LastName(Option<(FocusBody, Option<bevy_ecs::change_detection::Tick>, String)>);

/// How often [`LastName`] looked a name up.
#[cfg(test)]
#[derive(Resource, Default)]
struct WordsBuilt(usize);

impl LastName {
    /// The name of `body` in `localizer`'s words; `built` is told when it was looked up.
    fn of(&mut self, body: &FocusBody, localizer: Option<&Res<sf_ui_bevy::UiLocalizer>>, built: impl FnOnce()) -> &str {
        let written = localizer.map(DetectChanges::last_changed);
        if !self.0.as_ref().is_some_and(|(b, w, _)| b == body && *w == written) {
            built();
            self.0 = Some((body.clone(), written, focus_bodies::name(body, localizer.map(|l| &**l))));
        }
        self.0.as_ref().map_or("", |(.., name)| name)
    }
}

/// What the focus ray hits in the physics world: placed statics, doors and items. Terrain is
/// left out (see [`update_focus`]), characters are tested as [`ActorShape`]s, and a held item
/// (`Layer::HELD`) doesn't hide what is behind it.
const FOCUS_LAYERS: Layer = Layer::STATIC.union(Layer::PROP).union(Layer::DEBRIS);

/// An actor as the focus ray sees it: an upright capsule at the mover's feet. Actors are tested
/// analytically, not through the physics world: a character's kinematic capsule exists only
/// while its mover simulates (`sf_physics_bevy` skips `Dormant` movers), a standing NPC out
/// of processing range must still be talked to, and the player's own capsule must not catch
/// the third-person ray.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ActorShape {
    pub handle: ScriptHandle,
    pub feet: WorldPos,
    pub radius: f32,
    pub height: f32,
}

/// The nearest thing a ray from `eye` along `dir` (normalized) hits past the player, who stands `arm` metres down the ray
/// (0 in first person), within `max` meters of them:
/// a physics body of `world` ([`FOCUS_LAYERS`], mapped to its placement by `owner`; a body
/// with no placement blocks) or an actor. Returns the hit's handle and distance from the player.
pub(crate) fn focus_ray(
    world: Option<&PhysicsWorld>,
    eye: WorldPos,
    dir: Vec3,
    arm: f32,
    max: f32,
    owner: impl FnOnce(BodyId) -> Option<ScriptHandle>,
    actors: &[ActorShape],
) -> Option<(ScriptHandle, f32)> {
    let (met, distance) = first_met(world, FOCUS_LAYERS, eye.offset(dir * arm), dir, max, actors)?;
    let handle = match met {
        Met::Actor(handle) => handle,
        Met::Body(body) => owner(body)?,
    };
    Some((handle, distance))
}

/// What a ray meets first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Met {
    Actor(ScriptHandle),
    Body(BodyId),
}

/// The nearest of `world`'s bodies on `layers` and the `actors` along `dir` (normalized) from `origin`, within `max`
/// meters, and how far it is.
pub(crate) fn first_met(world: Option<&PhysicsWorld>, layers: Layer, origin: WorldPos, dir: Vec3, max: f32, actors: &[ActorShape]) -> Option<(Met, f32)> {
    let mut best = world.and_then(|w| w.probe(layers).cast(&ProbeQuery::ray(origin, dir, max))).map(|(body, hit)| (Met::Body(body), hit.distance));
    for a in actors {
        let base = origin.delta_f32(a.feet);
        let r = a.radius.max(0.05);
        let lo = base + Vec3::Y * r;
        let hi = base + Vec3::Y * (a.height - r).max(r);
        if let Some(t) = ray_capsule(dir, lo, hi, r)
            && t <= max
            && best.is_none_or(|(_, bt)| t < bt)
        {
            best = Some((Met::Actor(a.handle), t));
        }
    }
    best
}

/// Distance along `dir` (normalized, from the origin) to the capsule around the segment
/// `lo`-`hi` of radius `r`: the cylinder side and the end spheres, nearest first. `None` when
/// the ray misses or starts inside.
fn ray_capsule(dir: Vec3, lo: Vec3, hi: Vec3, r: f32) -> Option<f32> {
    let sphere = |center: Vec3| {
        let along = center.dot(dir);
        let disc = along * along - (center.length_squared() - r * r);
        (disc >= 0.0).then(|| along - disc.sqrt()).filter(|t| *t >= 0.0)
    };
    let mut best = sphere(lo).into_iter().chain(sphere(hi)).reduce(f32::min);
    let len = (hi - lo).length();
    if len > 1e-4 {
        // The infinite cylinder around the axis, in the plane perpendicular to it.
        let axis = (hi - lo) / len;
        let flat_dir = dir - axis * dir.dot(axis);
        let flat_origin = -lo + axis * lo.dot(axis);
        let qa = flat_dir.length_squared();
        let qb = flat_dir.dot(flat_origin);
        let disc = qb * qb - qa * (flat_origin.length_squared() - r * r);
        if qa > 1e-8 && disc >= 0.0 {
            let t = (-qb - disc.sqrt()) / qa;
            let along_axis = (dir * t - lo).dot(axis);
            if t >= 0.0 && (0.0..=len).contains(&along_axis) {
                best = Some(best.map_or(t, |s| s.min(t)));
            }
        }
    }
    best
}

/// The highest a body starts over the ground when it drops in under the camera, metres: no fall that hurts.
// tunables: const (a safe start, below any fall that costs health)
const DROP_IN_M: f32 = 2.0;

/// Where a body drops in under the camera's `eye`: there, or [`DROP_IN_M`] over the ground when the eye is higher
/// (a view of a town from the air; the fall killed the player, BG-371). No ground in reach: the eye.
fn drop_in(world: Option<&PhysicsWorld>, eye: WorldPos) -> WorldPos {
    let ground = world.and_then(|w| w.probe(Layer::STATIC | Layer::TERRAIN).cast(&ProbeQuery::ray(eye, Vec3::NEG_Y, FLOOR_SEARCH_M)));
    ground.filter(|(_, hit)| hit.distance > DROP_IN_M).map_or(eye, |(_, hit)| hit.point.offset(Vec3::Y * DROP_IN_M))
}

/// How far down [`floor_below`] looks, meters.
const FLOOR_SEARCH_M: f32 = 200.0;
/// The highest ceiling over an interior floor, meters (Morrowind's halls stay well under it).
const CEILING_M: f32 = 60.0;

/// The floor under `eye` in an interior: down from the eye, the first surface with at least
/// `head_room` free above it and a ceiling within [`CEILING_M`]. A start above the room
/// (`main.rs` `interior_view` frames the cell from above) passes the roof's top (nothing
/// above it) and the roof's slab (no head room) on the way down.
pub(crate) fn floor_below(world: &PhysicsWorld, eye: WorldPos, head_room: f32) -> Option<WorldPos> {
    const STEP_M: f32 = 0.05;
    let probe = world.probe(Layer::STATIC);
    let mut from = eye;
    let mut fallen = 0.0;
    for _ in 0..64 {
        let (_, down) = probe.cast(&ProbeQuery::ray(from, Vec3::NEG_Y, FLOOR_SEARCH_M - fallen))?;
        if down.distance <= 1e-3 {
            // Inside a solid primitive: step through it.
            from = from.offset(Vec3::NEG_Y * (2.0 * STEP_M));
            fallen += 2.0 * STEP_M;
            continue;
        }
        let up = probe.cast(&ProbeQuery::ray(down.point.offset(Vec3::Y * STEP_M), Vec3::Y, CEILING_M));
        if up.is_some_and(|(_, h)| h.distance + STEP_M >= head_room) {
            return Some(down.point);
        }
        fallen += down.distance + STEP_M;
        from = down.point.offset(Vec3::NEG_Y * STEP_M);
    }
    None
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_focus;
#[cfg(test)]
mod tests_idle;
#[cfg(test)]
mod tests_avatar;
#[cfg(test)]
mod tests_console_pick;
#[cfg(test)]
mod tests_held;
#[cfg(test)]
mod tests_zoom;
#[cfg(test)]
mod tests_menu_cursor;
#[cfg(test)]
mod tests_body_lab;
#[cfg(test)]
mod tests_pose_families;
#[cfg(test)]
mod tests_feel;
#[cfg(test)]
mod tests_creature_strikes;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_combat;
#[cfg(test)]
mod tests_hit_fx;
#[cfg(test)]
mod tests_surface_fx;
#[cfg(test)]
mod tests_npc;
#[cfg(test)]
mod tests_company;
#[cfg(test)]
mod tests_sparring;
#[cfg(test)]
mod tests_vitals;
#[cfg(test)]
mod tests_weapon_class;
#[cfg(test)]
mod tests_fp_ride;
