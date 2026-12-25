//! The player's combat glue (combat.md "C1b", combat-adapter.md "C1b: game items"): the
//! framework's `sf_combat_bevy` on the player body, with `mw_combat`'s sword sheet.
//!
//! - **Sheet.** [`mw_combat::SWORD_1H`] compiles at startup against the baked slot clips' lengths
//!   ([`crate::PlayerClips`]); its rules and slots join the player's `ActionRules`, its weapon
//!   socket tracks (joint `Weapon Bone`, else `Bip01 R Hand`) and the sheet go into
//!   `CombatData`. A slot without a baked clip is dropped by the sheet (attacks or rolls refuse);
//!   with no sheet at all the player simply has no combat.
//! - **Combatant.** Every player body gets a [`Combatant`] ([`mw_combat::fighter`]: health and
//!   stamina from the character sheet each tick, [`crate::vitals`]; the mover's capsule) and its
//!   moveset in `ActionState::mode.moveset`, kept set (rolls work sheathed).
//! - **Stance.** [`Stance`]: the ready-weapon key (F) draws and sheathes; while sheathed the
//!   attacks and the guard are withheld (`Combatant::withheld`): an attack press does nothing (owner
//!   2026-11-02: first the fighting stance, then the fight; Elden Ring has no sheathed state, but
//!   Morrowind and Skyrim attack only drawn). The avatar's `CharacterReadiness` follows it
//!   ([`show_stance`]): its held weapon (`mw_actors_bevy::held::EquippedHeld`, e.g. a level's
//!   `player_held`) mounts on `Weapon Bone` while drawn and hides while sheathed (the original
//!   shows no sheaths), and the graph's `stance` follows (`mw_actors_bevy` `feed_stance`).
//! - **Draw and sheathe clips.** F starts a [`Stance::Changing`] (`sf_character::ReadyChange`)
//!   timed by the baked clip ([`StanceClips`]: `base_anim`'s `WeaponOneHand` equip / unequip
//!   sections, the held weapon's class): the readiness flips at its `Equip Attach` /
//!   `Unequip Detach` key, not at the press. Gameplay time: [`advance_stance`] runs on the fixed
//!   tick before the combat gate, so attacks stay withheld until a draw has played out and from
//!   the first tick of a sheathe. The avatar plays the clip in the graph's `upper` (masked) slot
//!   over locomotion ([`play_stance`], playhead = the change's elapsed time), so the legs keep
//!   walking. F during a change is ignored, and on a ladder; [`PutAway`] sheathes without it. No clip baked: the change is instant (the weapon
//!   pops, as before).
//! - **Lock-on.** `sf_combat_bevy::SfLockOnPlugin` (line of sight through the physics probe): the
//!   player body is a `LockOwner`, the lock key ([`spawn_lock`], `Control::LockOn`: middle
//!   mouse, R3) locks the best `Lockable` (the training dummies) and the third-person camera frames
//!   it; `LockMarkerPlugin` draws the aim cursor on the target's chest (both views): the HUD
//!   crosshair is its template ([`tag_crosshair`]: same look, as themed) and hides meanwhile
//!   (`crate::hud`), so one cursor shows.
//! - **First person** ([`face_view`]): with the player camera in first person the commands carry
//!   `face_view`: attacks square up to the view and their `Turn` windows steer onto the soft-aim
//!   target (`SfLockOnPlugin`'s soft aim: nearest dummy within 3 m and +-30 deg of the view, picked
//!   in the attack's first 1/6 s), and the lock key does nothing (a held lock breaks). Third person
//!   unlocked soft-aims around the stick or facing.
//! - **Guard** (combat.md "C2b"): the guard key (right mouse, L1; `Control::Guard`, held) raises
//!   the sheet's `guard` move while drawn: hits from within 80 deg of the facing are guarded
//!   (damage x 0.35, stamina taken, a flinch instead of a reaction), a guarded hit that empties
//!   stamina breaks it (`guard.break`), regen runs at half rate. First person the body follows the
//!   view at the guard's turn rate (free yaw, attack pitch limits). HUD cue: not yet.
//! - **Rules.** [`ModernRules`]: `mw_combat::modern::ModernRules` as a resource (C13: Morrowind damage,
//!   armour and resistances, filled by `crate::defense`; the classic rules would replace it,
//!   combat-adapter.md "Rules").

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_log::prelude::*;
use bevy_time::prelude::*;
use bevy_time::Fixed;
use sf_action::{ActionClass, ClassSet};
use mw_game_core::player::PlayerAvatar;
use sf_action_bevy::{ActionCharacter, PlayerInput};
use sf_anim::RootMotionMode;
use sf_anim_bevy::Animator;
use sf_anim_graph::{MontageClip, SlotId, SlotRequest};
use sf_character::{Readiness, ReadyChange, ReadyClip};
use sf_character_bevy::{CharacterReadiness, CharacterSystems};
use sf_combat::{
    CombatRules, CompiledSheet, Contact, Fighter, Outcome, PoolDelta, RegenState, SocketTracks, Swing, SwingPlan, WeaponShape,
};
use sf_combat_bevy::{
    CombatData, CombatSystems, Combatant, LockMarkerPlugin, LockMarkerTemplate, LockOwner, SfCombatPlugin, SfLockOnPlugin,
};
/// The enemy bar options (C30), for the test levels' keys.
pub use sf_combat_bevy::{CombatGizmos, CombatHudSettings};
use sf_camera::ViewChoice;
use sf_camera_bevy::PlayerCamera;
use sf_physics_bevy::Physics;

use crate::avatar::PlayerFeed;
use crate::{PLAYER_CHARACTER, PlayerBody, PlayerClips};

/// A new body's health and fatigue until its sheet links ([`crate::vitals`]: the next tick's
/// refresh overwrites them); an app without stats (tests) keeps them.
pub const UNSHEETED_VITALS: [f32; 2] = [100.0, 100.0];

/// The classes a sheathed weapon withholds: the attacks and the guard (C2b: Morrowind and Skyrim
/// block only with a weapon or shield ready).
const ATTACKS: ClassSet = ClassSet::of(&[ActionClass::Light, ActionClass::Heavy, ActionClass::Guard]);

/// The modern combat rules as a resource (`mw_combat::modern::ModernRules`: `StandardRules` with
/// Morrowind's numbers and a per-character stats table, filled by `crate::defense`).
#[derive(Resource, Clone, Debug, Default)]
pub struct ModernRules(pub mw_combat::modern::ModernRules);

impl CombatRules for ModernRules {
    fn begin_swing(&self, swing: &Swing) -> SwingPlan {
        self.0.begin_swing(swing)
    }
    fn resolve_contact(&self, contact: &Contact, attacker: &Fighter, defender: &Fighter) -> Outcome {
        self.0.resolve_contact(contact, attacker, defender)
    }
    fn can_start(&self, who: &Fighter, class: ActionClass) -> bool {
        self.0.can_start(who, class)
    }
    fn cost(&self, who: &Fighter, base: f32, strength: f32) -> PoolDelta {
        self.0.cost(who, base, strength)
    }
    fn regen(&self, who: &Fighter, state: RegenState) -> PoolDelta {
        self.0.regen(who, state)
    }
}

/// The sword sheet (`None`: it didn't compile, the player has no combat; NPC fighters and dummies fight by it) and
/// the weapon classes the player's held weapon picks from. Health and fatigue are the character sheet's
/// ([`crate::vitals`], stats.md S5).
#[derive(Resource, Clone, Debug, Default)]
pub struct PlayerCombat {
    pub sheet: Option<CompiledSheet>,
    /// The table's rows ([`mw_combat::weapon_classes::WeaponClasses::rows`]), the default first; empty without a sheet.
    pub classes: Vec<ArmedClass>,
}

/// A weapon class ready to play: its compiled sheet, its draw and sheathe clips and their timing.
#[derive(Clone, Debug)]
pub struct ArmedClass {
    pub row: mw_combat::weapon_classes::WeaponClass,
    pub sheet: CompiledSheet,
    pub clips: StanceClips,
}

impl ArmedClass {
    /// A launcher whose sheet has a shot: its attacks need ammunition ([`ReadiedShot`]). One that plays the sword's sheet
    /// (its own is missing or broken) strikes as the sword does.
    #[must_use]
    pub fn shoots(&self) -> bool {
        self.row.launcher() && self.sheet.moves.moves.values().any(|m| m.hits.iter().any(|h| h.source == sf_combat::HitSource::Shot))
    }
}

impl PlayerCombat {
    /// `sheet` and the classes of `clips`' files, their sheets cooked with `p`; a sheet that is missing or doesn't
    /// compile (logged) is the sword's.
    #[must_use]
    pub fn new(sheet: Option<CompiledSheet>, clips: &PlayerClips, p: &mw_combat::windows::WindowParams) -> Self {
        let mut cooked = std::collections::HashMap::new();
        for (name, text) in &clips.files.movesets {
            if let Some(s) = compile_sheet(text, clips, p) {
                cooked.insert(name, s);
            }
        }
        let classes = sheet.iter().flat_map(|sword| {
            clips.files.classes.rows().map(|row| ArmedClass {
                row: row.clone(),
                sheet: cooked.get(&row.sheet).unwrap_or(sword).clone(),
                clips: StanceClips::from_clips(clips, row),
            })
        });
        Self { classes: classes.collect(), sheet: sheet.clone() }
    }

    /// The class of a weapon type (the file's word): its row, else the default. A launcher's row counts only with
    /// `ranged` ([`CombatTuning::ranged`]).
    #[must_use]
    pub fn class_of(&self, weapon_type: &str, ranged: bool) -> usize {
        self.classes.iter().skip(1).position(|c| (ranged || !c.row.launcher()) && c.row.types.iter().any(|t| t == weapon_type)).map_or(0, |i| i + 1)
    }

    /// The classes' sheets besides [`Self::sheet`], each once: they join the action rules and the movesets.
    #[must_use]
    pub fn class_sheets(&self) -> Vec<CompiledSheet> {
        let mut out: Vec<CompiledSheet> = Vec::new();
        for s in self.classes.iter().map(|c| &c.sheet) {
            if self.sheet.as_ref().is_none_or(|own| own.key != s.key) && out.iter().all(|o| o.key != s.key) {
                out.push(s.clone());
            }
        }
        out
    }
}

/// The weapon the player's moves and damage follow (on the body; [`arm`]): a change of the held weapon arrives here
/// once the running move, draw or sheathe has ended. An NPC fighter has it while its class has a sheet of its own
/// ([`crate::fighter_arms`]). `class` indexes [`PlayerCombat::classes`].
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Wielded {
    pub weapon: Option<sf_records::RecordId>,
    pub class: usize,
}

/// Which timing the Morrowind swings play (the feel gate's clip-source key, combat.md row C-G): AN34's
/// per-phase retime, or the clips at their own speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClipSource {
    /// AN34 phase rates (`mw.combat.clips.rate.*`).
    #[default]
    Retimed,
    /// Every phase at rate 1: Morrowind's own timing.
    Raw,
}

impl ClipSource {
    /// The other source (the key cycles them; a key-pose source joins with AN37).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Retimed => Self::Raw,
            Self::Raw => Self::Retimed,
        }
    }

    /// Its overlay name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Retimed => "Morrowind retimed",
            Self::Raw => "Morrowind raw",
        }
    }
}

/// The swing feel's live settings (combat.md row C-G): the clip source, the hit feel switch and the
/// cook's tunables (`mw_combat::windows::TUNABLES`, `mw_combat::accent::TUNABLES`; [`live_tunables`]). A
/// change re-cooks the sheet ([`retune_sheet`]) and copies the hit feel into `HitFeelSettings`; the
/// accents read it each tick. Default: the declared defaults, retimed, hit feel as `HitFeelSettings`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // independent switches, one tunable each
pub struct CombatTuning {
    pub source: ClipSource,
    /// Shake, kick, cues and rumble of a landed hit ([`sf_combat::feel::ENABLED`]); its numbers are [`Self::feel`].
    pub hit_feel: bool,
    /// The hit feel table's built-in values (`combat.feel.*`), under its rows.
    pub feel: sf_combat::FeelTuning,
    pub windows: mw_combat::windows::WindowParams,
    pub accent: mw_combat::accent::AccentParams,
    /// Morrowind poise (C3a-mw): pool formula and the framework's poise numbers.
    pub poise: mw_combat::poise::PoiseParams,
    /// A knockdown blow's push per motion value, N·s ([`mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV`]; C2c).
    pub knockdown_impulse_per_mv: f32,
    /// A hit deals the held weapon's own damage ([`mw_combat::modern::WEAPON_DAMAGE`]; `crate::defense`).
    pub weapon_damage: bool,
    /// A creature's attack deals its record's own damage ([`mw_combat::modern::CREATURE_DAMAGE`]; `crate::defense`).
    pub creature_damage: bool,
    /// Launchers play their own sheet and shoot ([`mw_combat::ranged::ENABLED`]). A draw or a flight under way when it goes
    /// off is finished.
    pub ranged: bool,
    /// NPCs shoot theirs too ([`mw_combat::ranged::NPC_ENABLED`]); see [`Self::npcs_shoot`].
    pub ranged_npc: bool,
    /// When those fight hand to hand instead: the target nearer than this, m, for so long, s ([`mw_combat::ranged::NPC_MELEE_M`],
    /// [`mw_combat::ranged::NPC_MELEE_S`]; `crate::fighter_arms`).
    pub ranged_npc_melee: (f32, f32),
    /// Creatures are hit on their own limbs instead of a capsule ([`mw_combat::modern::CREATURE_LIMBS`]; `crate::creature_fighters`).
    pub creature_limbs: bool,
    /// When world NPCs become fighters and walkers again (C17a, `mw_combat::npc`).
    pub npc: mw_combat::npc::NpcParams,
    /// Equip load (C27): the Morrowind ratio's share and the framework's roll tiers.
    pub load: mw_combat::load::LoadParams,
    pub load_tiers: sf_combat::LoadTiers,
    /// A creature move travelling at least this far is the rig's charged lunge (C6f, [`sf_combat::creature::LUNGE_M`]).
    pub lunge_m: f32,
    /// How far a landed hit is heard (C15, `mw_combat::noise`).
    pub noise: mw_combat::noise::NoiseParams,
    /// Medium and Large reactions' physics stagger (`AN41a`, `mw_combat::tint`; `crate::hit_tint`).
    pub tint: mw_combat::tint::HitTintParams,
}

impl Default for CombatTuning {
    fn default() -> Self {
        Self {
            source: ClipSource::default(),
            hit_feel: sf_combat_bevy::HitFeelSettings::default().enabled,
            feel: sf_combat::FeelTuning::default(),
            windows: mw_combat::windows::WindowParams::default(),
            accent: mw_combat::accent::AccentParams::default(),
            poise: mw_combat::poise::PoiseParams::default(),
            knockdown_impulse_per_mv: mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV.default_value(),
            weapon_damage: mw_combat::modern::WEAPON_DAMAGE.default_value(),
            creature_damage: mw_combat::modern::CREATURE_DAMAGE.default_value(),
            ranged: mw_combat::ranged::ENABLED.default_value(),
            ranged_npc: mw_combat::ranged::NPC_ENABLED.default_value(),
            ranged_npc_melee: (mw_combat::ranged::NPC_MELEE_M.default_value(), mw_combat::ranged::NPC_MELEE_S.default_value()),
            creature_limbs: mw_combat::modern::CREATURE_LIMBS.default_value(),
            npc: mw_combat::npc::NpcParams::default(),
            noise: mw_combat::noise::NoiseParams::default(),
            tint: mw_combat::tint::HitTintParams::default(),
            load: mw_combat::load::LoadParams::default(),
            load_tiers: sf_combat::LoadTiers::default(),
            lunge_m: sf_combat::creature::LUNGE_M.default_value(),
        }
    }
}

impl CombatTuning {
    /// Fighters with a launcher shoot: both switches are on.
    #[must_use]
    pub fn npcs_shoot(&self) -> bool {
        self.ranged && self.ranged_npc
    }

    /// The window params the cook uses: [`Self::windows`], every phase and reaction rate 1 for [`ClipSource::Raw`].
    pub fn cook_params(&self) -> mw_combat::windows::WindowParams {
        let mut p = self.windows;
        if self.source == ClipSource::Raw {
            p.rates = [1.0; 4];
            p.react = p.react.raw();
        }
        p
    }

    /// [`Self::windows`] and [`Self::accent`] from `read` (the tunables store's live values).
    pub fn read_tunables(&mut self, read: impl Fn(&mw_combat::sf_tunables::Def<f32>) -> f32) {
        self.windows = mw_combat::windows::WindowParams::from_values(&read);
        self.feel = sf_combat::FeelTuning::from_values(&read);
        self.accent = mw_combat::accent::AccentParams::from_values(&read);
        self.poise = mw_combat::poise::PoiseParams::from_values(&read);
        self.knockdown_impulse_per_mv = read(&mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV);
        self.npc = mw_combat::npc::NpcParams::from_values(&read);
        self.noise = mw_combat::noise::NoiseParams::from_values(&read);
        self.tint = mw_combat::tint::HitTintParams::from_values(&read);
        self.load = mw_combat::load::LoadParams::from_values(&read);
        self.load_tiers = sf_combat::LoadTiers::from_values(&read);
        self.lunge_m = read(&sf_combat::creature::LUNGE_M);
        self.ranged_npc_melee = (read(&mw_combat::ranged::NPC_MELEE_M), read(&mw_combat::ranged::NPC_MELEE_S));
    }
}

/// The tunables [`CombatTuning`] reads: the cook's windows, rates and step-in, the reactions, the accents, poise, then
/// the knockdown push, then the NPC fighters' promotion, then the combat noise, then the hit stagger tints, then the equip load (the game's
/// share, the framework's tiers).
pub fn live_tunables() -> impl Iterator<Item = &'static mw_combat::sf_tunables::Def<f32>> {
    mw_combat::windows::TUNABLES
        .into_iter()
        .chain(mw_combat::react::TUNABLES)
        .chain(mw_combat::accent::TUNABLES)
        .chain(mw_combat::poise::TUNABLES)
        .chain([&mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV])
        .chain(mw_combat::npc::TUNABLES)
        .chain(mw_combat::noise::TUNABLES)
        .chain(mw_combat::tint::TUNABLES)
        .chain(mw_combat::push::TUNABLES)
        .chain(mw_combat::load::TUNABLES)
        .chain(sf_combat::load::TUNABLES)
}

/// The framework's and the game's combat tunables, for the game catalog (`mw_devtools_bevy` `CATALOG`).
pub use mw_combat::ALL_TUNABLES as MW_COMBAT_TUNABLES;
pub use sf_combat::ALL_TUNABLES as SF_COMBAT_TUNABLES;

/// Registers every combat tunable (BG-126: by the combat plugin, not a test level), so the
/// console, `--set`, presets and mods reach them.
pub fn register_tunables(app: &mut App) {
    use sf_console_bevy::sf_tunables_bevy::TunablesAppExt;
    app.register_tunables(SF_COMBAT_TUNABLES).register_tunables(MW_COMBAT_TUNABLES);
}

/// Copies the live tunables ([`live_tunables`]) into [`CombatTuning`] when the store changed (and on
/// the first frame, so the builtin mod's values replace the declared defaults).
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // system parameters
pub fn read_tunables(
    tunables: Option<Res<sf_console_bevy::sf_tunables_bevy::Tunables>>,
    mut tuning: ResMut<CombatTuning>,
    rules: Option<ResMut<ModernRules>>,
    thud: Option<ResMut<sf_combat_bevy::ThudFeel>>,
    (npc, difficulty): (Option<ResMut<sf_combat_bevy::npc::NpcTuning>>, Option<ResMut<sf_combat_bevy::settings::CombatDifficulty>>),
    (data, lock): (Option<ResMut<CombatData>>, Option<ResMut<sf_combat_bevy::LockConfig>>),
    (flinch, sounds): (Option<ResMut<sf_combat_bevy::FlinchFeel>>, Option<ResMut<sf_combat_bevy::BlowSounds>>),
    bars: Option<ResMut<sf_combat_bevy::EnemyBarsTuning>>,
    mut seen: Local<Option<u64>>,
) {
    let Some(tunables) = tunables else { return };
    if *seen == Some(tunables.revision()) {
        return;
    }
    *seen = Some(tunables.revision());
    let read = |d: &mw_combat::sf_tunables::Def<f32>| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id));
    if let Some(mut thud) = thud {
        let on = &sf_combat::feel::RUMBLE_ON;
        let on = tunables.id_of(on).map_or_else(|_| on.default_value(), |id| tunables.read(id));
        thud.set_if_neq(sf_combat_bevy::ThudFeel(sf_combat::ThudTuning::from_values(on, read)));
    }
    if let Some(mut npc) = npc {
        let count = |d: &mw_combat::sf_tunables::Def<u32>| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id));
        let next = sf_combat_bevy::npc::NpcTuning { seed: npc.seed, ..sf_combat_bevy::npc::NpcTuning::from_values(read, count) };
        if next != *npc {
            *npc = next;
        }
    }
    let mut next = *tuning;
    next.read_tunables(read);
    let switch = |d: &mw_combat::sf_tunables::Def<bool>| tunables.id_of(d).map_or_else(|_| d.default_value(), |id| tunables.read(id));
    if let Some(mut data) = data {
        let lean = sf_combat::LeanRules {
            rate: read(&sf_combat::lean::RATE).to_radians(),
            to_target: switch(&sf_combat::lean::ENABLED),
            by_view: switch(&sf_combat::lean::VIEW_PITCH),
        };
        if data.lean != lean {
            data.lean = lean;
        }
    }
    if let Some(mut flinch) = flinch {
        flinch.set_if_neq(sf_combat_bevy::FlinchFeel(sf_combat::FlinchTuning::from_values(switch(&sf_combat::flinch::ENABLED), read)));
    }
    if let Some(mut sounds) = sounds {
        sounds.set_if_neq(sf_combat_bevy::BlowSounds(sf_combat::sounds::SoundTuning::from_values(switch, read)));
    }
    if let Some(mut bars) = bars {
        bars.set_if_neq(sf_combat_bevy::EnemyBarsTuning::from_values(switch, read));
    }
    if let Some(mut difficulty) = difficulty {
        let on = switch(&sf_combat::difficulty::EARLY_BUFFER);
        if difficulty.early_buffer != on {
            difficulty.early_buffer = on;
        }
        let assist = sf_combat::difficulty::AssistTuning::from_values(read);
        if difficulty.assist != assist {
            difficulty.assist = assist;
        }
    }
    if let Some(mut lock) = lock {
        let mut to = *lock;
        to.params.view_back = read(&sf_combat::lock::VIEW_BACK);
        to.step_inset = read(&sf_combat::lock::STEP_INSET_M);
        to.soft.reach = read(&sf_combat::aim::REACH_M);
        to.soft.cone = read(&sf_combat::aim::CONE_DEG).to_radians();
        to.soft.window = read(&sf_combat::aim::WINDOW_S);
        lock.set_if_neq(to);
    }
    next.hit_feel = switch(&sf_combat::feel::ENABLED);
    next.weapon_damage = switch(&mw_combat::modern::WEAPON_DAMAGE);
    next.creature_damage = switch(&mw_combat::modern::CREATURE_DAMAGE);
    next.ranged = switch(&mw_combat::ranged::ENABLED);
    next.ranged_npc = switch(&mw_combat::ranged::NPC_ENABLED);
    next.creature_limbs = switch(&mw_combat::modern::CREATURE_LIMBS);
    if next != *tuning {
        *tuning = next;
    }
    // The modern rules' own numbers (damage terms, poise, the hit push): rebuilt the same way, the silver
    // multiplier kept (a GMST, `crate::defense`).
    if let Some(mut rules) = rules {
        let params = mw_combat::modern::ModernParams { silver_mult: rules.0.params.silver_mult, ..mw_combat::modern::ModernParams::from_values(read) };
        if params != rules.0.params {
            rules.0.params = params;
        }
    }
}

/// Whether the player's camera is in first person (the feel gate's overlay; [`face_view`] keeps it).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerView {
    pub first_person: bool,
}

/// The baked clips the sheet was cooked from, kept to re-cook it ([`retune_sheet`]).
#[derive(Resource, Clone, Default)]
pub struct SheetClips(pub PlayerClips);

/// Re-cooks the sheet when [`CombatTuning`]'s source or cook params change (not on its first frame: the
/// startup sheet is the default cook): the new sheet replaces the player's rules (`ActionRules`, the
/// dummies' too), its moveset in `CombatData` and [`PlayerCombat`]. A run without baked clips, or a cook
/// that doesn't compile, keeps the sheet it has. ([`follow_tuning`] copies the rest.)
#[allow(clippy::needless_pass_by_value)]
pub fn retune_sheet(
    tuning: Res<CombatTuning>,
    clips: Res<SheetClips>,
    mut cooked: Local<Option<(ClipSource, mw_combat::windows::WindowParams)>>,
    mut rules: ResMut<sf_action_bevy::ActionRules>,
    mut data: ResMut<CombatData>,
    mut player: ResMut<PlayerCombat>,
    rigs: Option<Res<crate::creature_fighters::RigRules>>,
) {
    let key = (tuning.source, tuning.windows);
    let first = cooked.is_none();
    if cooked.replace(key) == Some(key) || first || clips.0.slots.is_empty() {
        return;
    }
    let Some(sheet) = load_sheet_with(&clips.0, &tuning.cook_params()) else {
        warn!("combat: the re-cooked sheet doesn't compile; the sheet in play stays");
        return;
    };
    info!("combat: sheet {} re-cooked ({})", sheet.id, tuning.source.label());
    // The creature rigs built so far keep their rules (C6f).
    let rigs = rigs.as_deref().cloned().unwrap_or_default();
    let all: Vec<crate::SlotClip> = clips.0.slots.iter().chain(&rigs.clips).cloned().collect();
    let next = PlayerCombat::new(Some(sheet.clone()), &clips.0, &tuning.cook_params());
    let mut sheets = next.class_sheets();
    for s in &sheets {
        data.movesets.insert(s.clone());
    }
    sheets.extend(rigs.sheets);
    *rules = crate::rules_with_rigs(&clips.0.files, &all, Some(&sheet), &sheets);
    data.movesets.insert(sheet);
    *player = next;
}

/// Copies [`CombatTuning`]'s hit feel switch into `HitFeelSettings` and its numbers into the hit feel table, its accent params into the avatar
/// slots (the accents read them each tick) and its poise numbers into the movesets (`crate::poise`).
#[allow(clippy::needless_pass_by_value)]
pub fn follow_tuning(
    tuning: Res<CombatTuning>,
    mut feel: ResMut<sf_combat_bevy::HitFeelSettings>,
    avatar_slots: Option<ResMut<crate::avatar::AvatarSlots>>,
    data: Option<ResMut<CombatData>>,
    load_tiers: Option<ResMut<sf_combat_bevy::CombatLoadTiers>>,
) {
    if let Some(mut tiers) = load_tiers
        && tiers.0 != tuning.load_tiers
    {
        tiers.0 = tuning.load_tiers;
    }
    if let Some(mut data) = data {
        if data.movesets.poise != tuning.poise.tuning() {
            data.movesets.poise = tuning.poise.tuning();
        }
        if data.movesets.feel.tuning != tuning.feel {
            data.movesets.feel.tuning = tuning.feel;
        }
    }
    if feel.enabled != tuning.hit_feel {
        feel.enabled = tuning.hit_feel;
        info!("combat: hit feel {}", if tuning.hit_feel { "on" } else { "off" });
    }
    if let Some(mut slots) = avatar_slots
        && slots.accent_params != tuning.accent
    {
        slots.accent_params = tuning.accent;
    }
}

/// Whether the weapon is drawn (the player body; module docs).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub enum Stance {
    #[default]
    Sheathed,
    Drawn,
    /// Drawing (`to: Drawn`) or sheathing: the clip plays, attacks are withheld.
    Changing(ReadyChange),
}

impl Stance {
    /// The readiness the held weapon shows (its mount).
    #[must_use]
    pub fn shown(self) -> Readiness {
        match self {
            Self::Sheathed => Readiness::Sheathed,
            Self::Drawn => Readiness::Drawn,
            Self::Changing(c) => c.shown(),
        }
    }

    /// The stance at rest for a readiness.
    fn rest(readiness: Readiness) -> Self {
        if readiness == Readiness::Drawn { Self::Drawn } else { Self::Sheathed }
    }
}

/// A weapon class's draw and sheathe clips' timing (from the baked slot clips' text-key events); [`ReadyClip::INSTANT`] for a clip that isn't baked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StanceClips {
    pub draw: ReadyClip,
    pub sheathe: ReadyClip,
}

impl Default for StanceClips {
    fn default() -> Self {
        Self { draw: ReadyClip::INSTANT, sheathe: ReadyClip::INSTANT }
    }
}

impl StanceClips {
    /// `row`'s clips from `clips`: each clip's length and its attach (draw) or detach (sheathe) key. A clip
    /// without the key moves the weapon halfway through (logged).
    #[must_use]
    pub fn from_clips(clips: &PlayerClips, row: &mw_combat::weapon_classes::WeaponClass) -> Self {
        let timing = |slot: &str, event: &str| {
            let Some(c) = clips.slots.iter().find(|c| c.slot == slot) else {
                info!("combat: no {slot} clip baked; the weapon pops in and out");
                return ReadyClip::INSTANT;
            };
            ReadyClip::from_clip(&c.clip, event).unwrap_or_else(|| {
                warn!("combat: the {slot} clip has no {event} key; the weapon moves halfway through it");
                ReadyClip::new(c.clip.duration * 0.5, c.clip.duration)
            })
        };
        let out = Self {
            draw: timing(&row.draw, mw_anim::events::EQUIP_ATTACH),
            sheathe: timing(&row.sheathe, mw_anim::events::UNEQUIP_DETACH),
        };
        info!(
            "combat: draw {:.2} s (attach at {:.2}), sheathe {:.2} s (detach at {:.2})",
            out.draw.length, out.draw.key, out.sheathe.length, out.sheathe.key
        );
        out
    }
}

/// The draw or sheathe clip the avatar plays (its `upper` slot and where it heads), on the body.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct StancePlay(Option<(SlotId, Readiness)>);

/// Ready / sheathe the weapon (on the player's `PlayerControls` context).
#[derive(InputAction)]
#[action_output(bool)]
pub struct ReadyWeaponAction;

/// The attack keys of strike slot `slot` off its baked clip (C4): `Min Attack`..`Max Attack` from its
/// `attack.charge` window, `Min Hit`, `Hit` (else the clip's end: the strike is cut `Start`..`Hit`), and its
/// follow slots' lengths ([`mw_combat::windows::follow_slot`]). `None` for a clip without the keys (a library swing).
pub fn strike_keys(clips: &PlayerClips, slot: &str) -> Option<mw_combat::windows::AttackKeys> {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_HIT, ATTACK_MIN_HIT};
    use mw_combat::windows::{AttackKeys, FollowSize, follow_slot};
    let clip = |s: &str| clips.slots.iter().find(|c| c.slot == s).map(|c| &c.clip);
    let strike = clip(slot)?;
    let charge = strike.events.iter().find(|e| e.name == ATTACK_CHARGE)?;
    let at = |name: &str| strike.events.iter().find(|e| e.name == name && e.payload == charge.payload).map(|e| e.time);
    let hit = at(ATTACK_HIT).unwrap_or(strike.duration);
    let lens = FollowSize::ALL.map(|size| clip(&follow_slot(slot, size)).map(|c| c.duration));
    AttackKeys::from_strike(charge.time, charge.end?, at(ATTACK_MIN_HIT), hit, lens)
        .inspect_err(|e| warn!("combat: {slot}'s keys don't cook ({e}); its authored windows stand"))
        .ok()
}

/// The keys of a launcher's draw and loose slots off their baked clips (C8b). `None`: a clip is missing or lacks them.
pub fn shot_keys(clips: &PlayerClips, draw: &str, loose: &str) -> Option<mw_combat::windows::ShotKeys> {
    use mw_anim::events::{ATTACK_CHARGE, ATTACK_RELEASE};
    let clip = |s: &str| clips.slots.iter().find(|c| c.slot == s).map(|c| &c.clip);
    let (draw, loose) = (clip(draw)?, clip(loose)?);
    let charge = draw.events.iter().find(|e| e.name == ATTACK_CHARGE)?;
    let release = loose.events.iter().find(|e| e.name == ATTACK_RELEASE)?.time;
    Some(mw_combat::windows::ShotKeys { min_attack: charge.time, max_attack: charge.end?, release, loose_len: loose.duration })
}

/// Compiles the sword sheet against `clips`' lengths, its Morrowind swings cooked from their clips' keys
/// ([`strike_keys`], `mw_combat::windows::cook_sheet`; warnings and errors logged).
pub fn load_sheet(clips: &PlayerClips) -> Option<CompiledSheet> {
    load_sheet_with(clips, &mw_combat::windows::WindowParams::default())
}

/// [`load_sheet`] with the cook's params `p` (the live tunables, [`CombatTuning::cook_params`]).
pub fn load_sheet_with(clips: &PlayerClips, p: &mw_combat::windows::WindowParams) -> Option<CompiledSheet> {
    compile_sheet(&clips.files.sword_1h, clips, p)
}

/// [`load_sheet_with`] for the sheet `text`.
fn compile_sheet(text: &str, clips: &PlayerClips, p: &mw_combat::windows::WindowParams) -> Option<CompiledSheet> {
    let len = |slot: &str| clips.slots.iter().find(|c| c.slot == slot).map(|c| c.clip.duration);
    let mut def = match clips.files.sheet(text) {
        Ok(def) => def,
        Err(e) => {
            warn!("combat sheet {}: {}; the player has no combat", e.sheet, e.message);
            return None;
        }
    };
    let cooked = mw_combat::windows::cook_sheet(&mut def, &|slot| strike_keys(clips, slot), p);
    let shots = mw_combat::windows::cook_shot(&mut def, &|draw, loose| shot_keys(clips, draw, loose), p);
    info!("combat: sheet {} cooks {cooked:?} and shots {shots:?} from the clips' text keys", def.id);
    match sf_combat::compile(&def, &len) {
        Ok(sheet) => {
            for w in &sheet.warnings {
                warn!("combat sheet {}: {w}", sheet.id);
            }
            Some(sheet)
        }
        Err(errors) => {
            for e in errors {
                warn!("combat sheet {} {:?}: {}; the player has no combat", e.sheet, e.mov, e.message);
            }
            None
        }
    }
}

/// The weapon socket tracks of `sheet`'s slot clips on the clips' skeleton (empty without one or
/// without a weapon joint: no hits land), and the rig's per-limb hurt shapes with each slot's
/// hurt joint tracks ([`hurt_limbs`]; without a ragdoll the fighters keep their capsule).
pub fn sockets(clips: &PlayerClips, sheet: &CompiledSheet) -> SocketTracks {
    let Some(skeleton) = clips.skeleton.as_deref() else { return SocketTracks::default() };
    let Some(bone) = mw_combat::WEAPON_BONES.iter().find_map(|b| skeleton.find(b)) else {
        warn!("combat: the humanoid skeleton has no weapon joint ({:?}); no hits land", mw_combat::WEAPON_BONES);
        return SocketTracks::default();
    };
    let slots = || clips.slots.iter().filter(|c| sheet.slots.iter().any(|(s, _)| *s == c.slot));
    let mut out = sf_combat_bevy::socket_tracks(skeleton, bone, slots().map(|c| (sf_action::SlotKey::of(&c.slot), &*c.clip)));
    let Some(set) = hurt_limbs(clips) else {
        warn!("combat: the humanoid skeleton has no cooked ragdoll; hurt volumes are the capsule");
        return out;
    };
    let joints: Vec<usize> = set.joints.iter().map(|&j| usize::from(j)).collect();
    #[allow(clippy::cast_precision_loss)]
    let hz = sf_action::TICK_HZ as f32;
    for c in slots() {
        out.insert_hurt(sf_action::SlotKey::of(&c.slot), sf_anim::sample_joint_tracks(skeleton, &c.clip, &joints, hz));
    }
    info!("combat: {} hurt limbs on {} joints, {} regions; bound radius {:.2} m", set.limbs.len(), set.joints.len(), set.regions.len(), set.bound.2);
    out.set_limbs(sheet.key, set);
    out
}

/// The rig's per-limb hurt shapes (character-shapes.md S1): the cooked ragdoll's shape set, posed
/// at rest by the stance clip's first frame (else the skeleton's rest pose). `None`: no skeleton
/// or no ragdoll.
#[must_use]
pub fn hurt_limbs(clips: &PlayerClips) -> Option<sf_combat::HurtSet> {
    Some(rig_limbs(clips.skeleton.as_deref()?, clips.ragdoll.as_deref()?, clips.rest.as_deref()))
}

/// Any rig's per-limb hurt shapes ([`hurt_limbs`]), a creature's too: `rest` is the clip whose first frame it stands in.
#[must_use]
pub fn rig_limbs(skeleton: &sf_anim::Skeleton, ragdoll: &sf_physics_bevy::sf_ragdoll::RagdollDef, rest: Option<&sf_anim::Clip>) -> sf_combat::HurtSet {
    let shapes = sf_physics_bevy::sf_ragdoll::ShapeSet::from_ragdoll(ragdoll, skeleton);
    let all: Vec<usize> = (0..skeleton.len()).collect();
    let rest: Vec<sf_anim::Trs> = match rest {
        Some(clip) => sf_anim::sample_joint_tracks(skeleton, clip, &all, 1.0).frame(0).to_vec(),
        None => skeleton.rest_model().iter().map(|m| {
            let (scale, rotation, translation) = m.to_scale_rotation_translation();
            sf_anim::Trs { translation, rotation, scale }
        }).collect(),
    };
    sf_combat::HurtSet::from_capsules(shapes.capsules(), ragdoll.regions.clone(), &rest)
}

/// Adds `sheet`'s NPC tactics table (the `text` of the file at `path`, as the VFS serves it) to the fighters' book; the
/// telegraph lint (C6d) goes to the log. A table that doesn't parse is logged; without the sword's its fighters only steer.
pub(crate) fn load_npc_tactics(app: &mut App, sheet: &CompiledSheet, path: &str, text: &str) {
    let floors = sf_combat::lint::TelegraphFloors::default();
    let Some(tactics) = sf_combat_bevy::npc::load_tactics(path, text, sheet, &floors) else { return };
    info!("combat: tactics for {} with {} rows", sheet.id, tactics.rows.len());
    app.world_mut().get_resource_or_init::<sf_combat_bevy::npc::TacticsBook>().insert(sheet, tactics);
}

/// The tactics tables of `classes`' own sheets, those that have a file ([`crate::PlayerFiles::class_tactics`]).
pub fn load_class_tactics(app: &mut App, classes: &[ArmedClass], files: &crate::PlayerFiles) {
    let mut seen = std::collections::HashSet::new();
    for class in classes {
        let name = &class.row.sheet;
        // A class whose sheet is missing plays the sword's, which has its own table.
        if class.sheet.id != *name || !seen.insert(name) {
            continue;
        }
        if let Some(text) = files.class_tactics.get(name) {
            load_npc_tactics(app, &class.sheet, &mw_combat::weapon_classes::tactics_path(name), text);
        }
    }
}

/// The difficulty steps of `text` ([`crate::PlayerFiles::difficulty`]) into what the options and the fight read.
pub fn load_difficulty(app: &mut App, text: &str) {
    match sf_combat::difficulty::DifficultyTable::from_ron(text) {
        Ok(table) => app.world_mut().get_resource_or_init::<sf_combat_bevy::settings::CombatDifficulty>().table = table,
        Err(e) => warn!("combat: {}: {e}; the framework's steps are used", sf_combat::difficulty::BUILTIN_PATH),
    }
}

/// The combat plugin, data and the player's glue systems. Called from [`crate::add`].
pub fn add(app: &mut App, sheet: Option<CompiledSheet>, clips: &PlayerClips) {
    if !app.is_plugin_added::<SfCombatPlugin<ModernRules>>() {
        app.add_plugins(SfCombatPlugin::<ModernRules>::default());
    }
    // The NPC fighters' glue (combat-npc.md "Duelist (C6e)"): whoever gets an `NpcEngage` fights by the tactics below.
    if !app.is_plugin_added::<sf_combat_bevy::npc::NpcFightPlugin>() {
        app.add_plugins(sf_combat_bevy::npc::NpcFightPlugin);
    }
    if !app.is_plugin_added::<SfLockOnPlugin<Physics>>() {
        app.add_plugins(SfLockOnPlugin::<Physics>::default());
    }
    // Projectiles in flight (C8a): what flies is launched by its owner (`mw_rpg_bevy::cast::bolts`,
    // `mw_rpg_bevy::shot`). A run over another ground probe has added its own before.
    if !app.world().contains_resource::<sf_combat_bevy::projectile::Projectiles>() {
        app.add_plugins(sf_combat_bevy::projectile::SfProjectilePlugin::<Physics>::default());
    }
    if !app.is_plugin_added::<LockMarkerPlugin>() {
        app.add_plugins(LockMarkerPlugin);
    }
    // The player death cycle (player-death.md); the body carries `DeathCycle` (`spawn_body`).
    if !app.is_plugin_added::<sf_death_bevy::SfDeathPlugin>() {
        app.add_plugins(sf_death_bevy::SfDeathPlugin);
    }
    // Enemy target and boss bars (C30; their options rows come with the settings plugin below).
    if !app.is_plugin_added::<sf_combat_bevy::EnemyBarsPlugin>() {
        app.add_plugins(sf_combat_bevy::EnemyBarsPlugin);
    }
    // Difficulty and assists from the options screen (C28c): the steps are the game's file (a mod's layer wins), there before the
    // plugin makes the options rows of them.
    load_difficulty(app, &clips.files.difficulty);
    if !app.is_plugin_added::<sf_combat_bevy::settings::CombatSettingsPlugin>() {
        app.add_plugins(sf_combat_bevy::settings::CombatSettingsPlugin);
    }
    app.init_resource::<ModernRules>();
    register_tunables(app);
    let combat = PlayerCombat::new(sheet.clone(), clips, &mw_combat::windows::WindowParams::default());
    if let Some(sheet) = &sheet {
        // The class sheets first: `sockets` makes one table, so its slots are every sheet's.
        let mut every = sheet.clone();
        let extra = combat.class_sheets();
        every.slots.extend(extra.iter().flat_map(|s| s.slots.iter().cloned()));
        let mut tracks = sockets(clips, &every);
        for s in &extra {
            if let Some(set) = hurt_limbs(clips).filter(|_| !tracks.is_empty()) {
                tracks.set_limbs(s.key, set);
            }
        }
        let mut data = app.world_mut().get_resource_or_init::<CombatData>();
        data.sockets = tracks;
        data.movesets.insert(sheet.clone());
        for s in extra {
            data.movesets.insert(s);
        }
        info!("combat: sheet {} with {} slots, {} moves", sheet.id, sheet.slots.len(), sheet.moves.moves.len());
        load_npc_tactics(app, sheet, mw_combat::SWORD_1H_TACTICS_PATH, &clips.files.tactics);
        load_class_tactics(app, &combat.classes, &clips.files);
    }
    crate::vitals::add(app);
    crate::takeover::add(app);
    crate::npc_fighters::add(app);
    crate::fighter_arms::add(app);
    crate::hit_feel::wake_on_hits(app);
    crate::shot_aim::add::<Physics>(app);
    app.insert_resource(combat)
        .insert_resource(SheetClips(clips.clone()))
        .init_resource::<CombatTuning>()
        .init_resource::<PlayerView>()
        .add_message::<PlayerItemUse>()
        .add_message::<NextSpell>()
        .add_message::<PutAway>()
        .add_systems(Update, ((read_tunables.before(retune_sheet).before(follow_tuning), retune_sheet, follow_tuning).before(CharacterSystems), player_item_use, next_spell))
        .init_resource::<BladeFits>()
        .add_systems(Update, ((arm, ready_weapon, put_away, show_stance).chain().after(crate::apply_mode).before(CharacterSystems), tag_crosshair, fit_blades.after(CharacterSystems)))
        .add_systems(RunFixedMainLoop, face_view.in_set(sf_action_bevy::ActionSystems::Gather))
        .add_systems(FixedUpdate, (advance_stance, withhold_item, withhold_cast, withhold_shot).chain().before(CombatSystems::Gate))
        .add_systems(PostUpdate, play_stance.after(crate::avatar::feed::<Physics>).in_set(sf_anim_bevy::AnimSystems::Probe));
    #[cfg(feature = "debug")]
    app.add_systems(Update, toggle_gizmos.in_set(mw_game_core::dev_keys::DevLetterKeys));
}

/// Frame rate, before the fixed loop: the followed body's commands face the view while its camera
/// is in first person (`Command::face_view`: attacks square up to the view and soft-aim around
/// it, no hard lock-on; camera.md "First person"; `Command::swing_pitch`: up and down too), and while it walks and stands too with the new
/// eye on (`camera.fp.rig`; `Command::turn_with_view`, first-person-eye.md FE2). The view choice
/// reaches gameplay only as these input bits, as the look does through `Command::view`.
pub(crate) fn face_view(cameras: Query<&PlayerCamera>, mut players: Query<&mut PlayerInput>, mut view: ResMut<PlayerView>) {
    for cam in &cameras {
        if let Ok(mut input) = players.get_mut(cam.follow) {
            let first_person = cam.view() == ViewChoice::FirstPerson;
            input.sampler.set_face_view(first_person);
            input.sampler.set_swing_by_view(first_person);
            input.sampler.set_turn_with_view(first_person && cam.params.eye.is_some());
            view.set_if_neq(PlayerView { first_person });
        }
    }
}

/// The HUD crosshair, once built, is the lock marker's template (the marker copies its look).
pub(crate) fn tag_crosshair(mut commands: Commands, huds: Query<&sf_ui_screens::hud::HudParts, Added<sf_ui_screens::hud::HudParts>>) {
    for parts in &huds {
        commands.entity(parts.crosshair()).insert(LockMarkerTemplate);
    }
}

/// Reads a held item's model vertices in its mount's (socket's) frame, m (BG-136): the host
/// inserts it with its VFS (`mw_actors::held::model_points_of` under the item's drawn mount
/// offset). Absent: every combatant keeps its sheet's blade.
#[derive(Resource, Clone)]
pub struct HeldPoints(pub std::sync::Arc<ReadPoints>);

/// [`HeldPoints`]' reader: an item's model vertices in its mount's frame.
pub type ReadPoints = dyn Fn(&sf_character::HeldItem) -> Option<Vec<bevy_math::Vec3>> + Send + Sync;

/// Fitted blades by sheet, item and model (each read once per sheet, whose segment they are fitted from), and the sheet
/// each combatant's blade was last fitted from.
#[derive(Resource, Default)]
pub struct BladeFits {
    fits: std::collections::HashMap<(sf_action::MovesetKey, String), WeaponShape>,
    worn: std::collections::HashMap<Entity, sf_action::MovesetKey>,
}

/// The blade a combatant swings for what it holds: its sheet's segment refitted to the main-hand
/// item's reach (`sf_combat::WeaponShape::fit`), the sheet's own when it holds none or no fit.
#[must_use]
pub fn held_blade(sheet: WeaponShape, held: &[sf_character::HeldItem], points: impl Fn(&sf_character::HeldItem) -> Option<Vec<bevy_math::Vec3>>) -> (WeaponShape, Option<sf_records::RecordId>) {
    let Some(item) = held.iter().find(|h| h.hand == sf_character::Hand::Main && h.drawn.is_some()) else { return (sheet, None) };
    points(item).and_then(|p| sheet.fit(p)).map_or((sheet, None), |w| (w, Some(item.item.clone())))
}

/// BG-136: each combatant's blade follows the weapon its character shows (`HeldProps`, on the
/// combatant or on its avatar child): the main-hand item's model refitted from the sheet's
/// segment once per model ([`BladeFits`]); one log line per fit. A new sheet refits it too: [`arm`] puts the
/// sheet's own blade back, and the props may have changed long before (BG-397).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn fit_blades(
    points: Option<Res<HeldPoints>>,
    data: Res<CombatData>,
    mut fits: ResMut<BladeFits>,
    held: Query<Ref<sf_character_bevy::HeldProps>>,
    mut combatants: Query<(Entity, &mut Combatant, Option<&Children>)>,
) {
    let Some(points) = points else { return };
    let BladeFits { fits, worn } = &mut *fits;
    worn.retain(|&e, _| combatants.contains(e));
    // The combatants, not the holders: a street holds things, a handful fight.
    for (owner, mut c, children) in &mut combatants {
        for holder in std::iter::once(owner).chain(children.into_iter().flat_map(RelationshipTarget::iter)) {
            let Ok(props) = held.get(holder) else { continue };
            let moveset = c.fighter.moveset;
            if !props.is_changed() && worn.get(&owner) == Some(&moveset) {
                continue;
            }
            let Some(sheet) = data.movesets.sheets.get(&moveset).map(|s| s.weapon) else { continue };
            worn.insert(owner, moveset);
            let items: Vec<sf_character::HeldItem> = props.props.iter().map(|p| p.item.clone()).collect();
            let main = items.iter().find(|h| h.hand == sf_character::Hand::Main && h.drawn.is_some()).cloned();
            let weapon = main.map_or(sheet, |item| {
                *fits.entry((moveset, format!("{}|{}", item.item, item.model))).or_insert_with(|| {
                    let (w, fitted) = held_blade(sheet, std::slice::from_ref(&item), &*points.0);
                    if let Some(id) = fitted {
                        info!("combat: blade of {id} ({}): tip {:.2} m (sheet {:.2} m)", item.model, w.tip(), sheet.tip());
                    } else {
                        info!("combat: {} has no blade past the hand; the sheet's ({:.2} m)", item.model, sheet.tip());
                    }
                    w
                })
            });
            if c.fighter.weapon != weapon {
                c.fighter.weapon = weapon;
            }
        }
    }
}

/// Dev key for the combat gizmos (`sf_combat_bevy::CombatGizmos`; G is the physics colliders).
#[cfg(feature = "debug")]
pub const GIZMOS_KEY: bevy_input::keyboard::KeyCode = bevy_input::keyboard::KeyCode::KeyO;

/// [`GIZMOS_KEY`] toggles the combat gizmos.
#[cfg(feature = "debug")]
#[allow(clippy::needless_pass_by_value)] // system parameters
fn toggle_gizmos(keys: Option<Res<bevy_input::ButtonInput<bevy_input::keyboard::KeyCode>>>, gizmos: Option<ResMut<CombatGizmos>>) {
    let (Some(keys), Some(mut gizmos)) = (keys, gizmos) else { return };
    if keys.just_pressed(GIZMOS_KEY) {
        gizmos.enabled = !gizmos.enabled;
        info!("combat gizmos {} (O toggles)", if gizmos.enabled { "on" } else { "off" });
    }
}

/// A new player body gets its [`Combatant`] and [`Stance`]; the held weapon's class sets its moveset ([`Wielded`]) and
/// it stays set (a restored action state may lack it). A changed weapon waits while a move of the old sheet, a draw or
/// a sheathe runs.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn arm(
    mut commands: Commands,
    combat: Res<PlayerCombat>,
    tuning: Res<CombatTuning>,
    records: Option<Res<crate::defense::DefenseRecords>>,
    dressed: crate::npc_fighters::Dressed,
    mut bodies: Query<(Entity, &mut ActionCharacter, Option<&mut Combatant>, Option<&Stance>, Option<&mut Wielded>), With<PlayerBody>>,
) {
    for (entity, mut character, combatant, stance, mut wielded) in &mut bodies {
        let weapon = records.as_ref().and_then(|r| crate::defense::held_weapon_record(r.db(), dressed.of(entity)?.1));
        let now = Wielded {
            class: combat.class_of(weapon.as_ref().map_or("none", |(_, w)| crate::defense::type_word(w.data.weapon_type)), tuning.ranged),
            weapon: weapon.map(|(id, _)| id),
        };
        let busy = wielded.as_ref().and_then(|w| combat.classes.get(w.class)).is_some_and(|c| {
            matches!(stance, Some(Stance::Changing(_))) || c.sheet.moves.moves.contains_key(&character.state.mov)
        });
        let playing = wielded.as_ref().filter(|_| busy).map_or(now.class, |w| w.class);
        let Some(sheet) = combat.classes.get(playing).map(|c| &c.sheet) else { continue };
        if !busy && wielded.as_ref().is_none_or(|w| **w != now) {
            match wielded.as_mut() {
                Some(w) => **w = now,
                None => _ = commands.entity(entity).insert(now),
            }
        }
        let armed = combatant.is_some();
        if let Some(mut c) = combatant.filter(|c| c.fighter.moveset != sheet.key) {
            c.fighter.moveset = sheet.key;
            c.fighter.weapon = sheet.weapon;
        }
        if character.state.mode.moveset != Some(sheet.key) {
            character.state.mode.moveset = Some(sheet.key);
        }
        if armed {
            continue;
        }
        let p = crate::feel::mover_params();
        let [health, fatigue] = UNSHEETED_VITALS;
        let fighter = mw_combat::fighter(PLAYER_CHARACTER, sheet, health, fatigue, (p.radius, p.height), true);
        let mut combatant = Combatant::new(fighter);
        combatant.withheld = ATTACKS;
        combatant.withheld.insert(ActionClass::Item);
        combatant.withheld.insert(ActionClass::Cast);
        commands.entity(entity).insert((combatant, Stance::Sheathed, StancePlay::default(), LockOwner::default()));
    }
}

/// The lock-on action on the player's `PlayerControls` context `body`, bound from `keymap`
/// (`Control::LockOn`; called with the other bindings, so a rebind respawns it too).
pub(crate) fn spawn_lock(commands: &mut Commands, keymap: &sf_ui::Keymap, body: Entity) {
    let lock = sf_combat_bevy::spawn_lock_action(commands, body);
    mw_controls_bevy::bind(commands, keymap, mw_controls_bevy::Control::LockOn, lock, |_, _| {});
}

/// Withholds the attacks unless drawn (so while drawing and sheathing too); the item and cast bits are
/// [`withhold_item`]'s and [`withhold_cast`]'s.
fn set_stance(stance: &mut Stance, combatant: &mut Combatant, to: Stance) {
    *stance = to;
    let kept = [ActionClass::Item, ActionClass::Cast].map(|class| (class, combatant.withheld.contains(class)));
    combatant.withheld = if to == Stance::Drawn { ClassSet::EMPTY } else { ATTACKS };
    for (class, _) in kept.into_iter().filter(|(_, withheld)| *withheld) {
        combatant.withheld.insert(class);
    }
}

/// The item the use-item press consumes is ready (C32; combat-adapter.md "Consumables (C32)"): the
/// inventory host keeps it while its quick stack has a piece left and answers the drink's
/// `sf_combat_bevy::ItemUse`. Without it (or not ready) the press does nothing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuickItem {
    pub ready: bool,
}

/// Fixed tick, before the combat gate: `Item` is withheld without a ready [`QuickItem`] and while a
/// draw or sheathe plays (both use the upper-body slot).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn withhold_item(mut bodies: Query<(&Stance, Option<&QuickItem>, &mut Combatant), With<PlayerBody>>) {
    for (stance, quick, mut combatant) in &mut bodies {
        withhold(&mut combatant, ActionClass::Item, !quick.is_some_and(|q| q.ready) || matches!(stance, Stance::Changing(_)));
    }
}

/// The ammunition record the held launcher would shoot now. The inventory host keeps it before every combat gate and spends
/// the piece as the shot leaves; `None` or absent: the draw is withheld.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadiedShot {
    pub ammo: Option<sf_records::RecordId>,
}

/// Fixed tick, before the combat gate: a launcher without a [`ReadiedShot`] is not drawn. While the player's weapon is not
/// drawn the attacks are the stance's ([`set_stance`]); a fighter without a [`Stance`] has its weapon out. A draw under way goes on: only a start asks the gate.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn withhold_shot(combat: Res<PlayerCombat>, mut bodies: Query<(Option<&Stance>, &Wielded, Option<&ReadiedShot>, &mut Combatant)>) {
    for (stance, wielded, readied, mut combatant) in &mut bodies {
        if stance.is_some_and(|s| *s != Stance::Drawn) {
            continue;
        }
        let empty = readied.is_none_or(|r| r.ammo.is_none()) && combat.classes.get(wielded.class).is_some_and(ArmedClass::shoots);
        withhold(&mut combatant, ActionClass::Light, empty);
        withhold(&mut combatant, ActionClass::Heavy, empty);
    }
}

/// Writes `class`'s withheld bit, only when it changes.
pub(crate) fn withhold(combatant: &mut Mut<Combatant>, class: ActionClass, refuse: bool) {
    if refuse != combatant.withheld.contains(class) {
        if refuse {
            combatant.withheld.insert(class);
        } else {
            combatant.withheld.remove(class);
        }
    }
}

/// The spell or power the cast press uses is ready, and how it leaves the hand: the sheet's cast move
/// whose `variant` names it plays (effects-adapter.md "A5b, as decided"). The spell host keeps it and
/// answers the move's `sf_combat_bevy::CastCue`. `None` or absent: the press does nothing.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadiedCast {
    pub variant: Option<sf_action::TagId>,
}

/// Next readied spell (on the player's `PlayerControls` context); the spell host answers [`NextSpell`].
#[derive(InputAction)]
#[action_output(bool)]
pub struct NextSpellAction;

/// The player asked for the next spell of the book.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextSpell;

/// A press of the next-spell key → [`NextSpell`].
fn next_spell(presses: Query<&ActionEvents, With<Action<NextSpellAction>>>, mut out: MessageWriter<NextSpell>) {
    if presses.iter().any(|e| e.contains(ActionEvents::START)) {
        out.write(NextSpell);
    }
}

/// What [`withhold_cast`] reads and writes on the player's body.
type CastGate = (Entity, &'static Stance, Option<&'static ReadiedCast>, Option<&'static sf_action_bevy::ActionVariant>, &'static mut Combatant);

/// Fixed tick, before the combat gate: `Cast` is withheld without a [`ReadiedCast`] and while a draw or
/// sheathe plays; the readied variant reaches the action step as [`sf_action_bevy::ActionVariant`].
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn withhold_cast(
    mut commands: Commands,
    mut bodies: Query<CastGate, With<PlayerBody>>,
) {
    for (body, stance, readied, shown, mut combatant) in &mut bodies {
        let variant = readied.and_then(|r| r.variant);
        withhold(&mut combatant, ActionClass::Cast, variant.is_none() || matches!(stance, Stance::Changing(_)));
        if shown.and_then(|s| s.0) != variant {
            commands.entity(body).insert(sf_action_bevy::ActionVariant(variant));
        }
    }
}

/// The player's drink reached its sip, or ended before it (C32): what the inventory host answers. `Used`:
/// take one piece of the quick item (`spend`) and apply it to the player (`apply`; one event with both by
/// default, `combat.use.spend_on_start` splits them). `Cancelled`: nothing applies.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerItemUse {
    Used { spend: bool, apply: bool },
    Cancelled,
}

/// The framework's item-use messages of a player body, as [`PlayerItemUse`].
#[allow(clippy::needless_pass_by_value)] // system parameters
fn player_item_use(
    mut uses: MessageReader<sf_combat_bevy::ItemUse>,
    mut cancels: MessageReader<sf_combat_bevy::ItemUseCancelled>,
    players: Query<(), With<PlayerBody>>,
    mut out: MessageWriter<PlayerItemUse>,
) {
    for u in uses.read().filter(|u| players.contains(u.who)) {
        out.write(PlayerItemUse::Used { spend: u.spend, apply: u.apply });
    }
    for _ in cancels.read().filter(|c| players.contains(c.who)) {
        out.write(PlayerItemUse::Cancelled);
    }
}

/// Whether the body plays an upper-body move (C32: a drink): a draw or sheathe waits for it.
pub(crate) fn upper_move(rules: Option<&sf_action_bevy::ActionRules>, character: &ActionCharacter) -> bool {
    rules.and_then(|r| r.rules.get(character.state.mov)).is_some_and(|r| r.rule.layer == sf_action::Layer::Upper)
}

/// Starts a draw or sheathe of `clip` towards `to`; a clip of no length ends it at once.
fn start_change(stance: &mut Stance, combatant: &mut Combatant, to: Readiness, clip: ReadyClip) {
    let change = ReadyChange::start(to, clip);
    set_stance(stance, combatant, if change.done() { Stance::rest(to) } else { Stance::Changing(change) });
}

/// The player's drawn weapon goes away (a ladder needs both hands). Nothing when it is away or on its way; nothing draws it
/// again but the player.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PutAway;

/// [`PutAway`]: the sheathe clip; at once where it cannot play (a drink has the arms) or a draw had not reached the weapon.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn put_away(
    mut asked: MessageReader<PutAway>,
    combat: Res<PlayerCombat>,
    rules: Option<Res<sf_action_bevy::ActionRules>>,
    mut bodies: Query<(&mut Stance, &mut Combatant, &ActionCharacter, &Wielded), With<PlayerBody>>,
) {
    if asked.read().last().is_none() {
        return;
    }
    for (mut stance, mut combatant, character, wielded) in &mut bodies {
        match *stance {
            Stance::Sheathed => {}
            Stance::Changing(c) if c.to == Readiness::Sheathed => {}
            s if s.shown() == Readiness::Sheathed || upper_move(rules.as_deref(), character) => set_stance(&mut stance, &mut combatant, Stance::Sheathed),
            _ => {
                let clip = combat.classes.get(wielded.class).map(|c| c.clips).unwrap_or_default().sheathe;
                start_change(&mut stance, &mut combatant, Readiness::Sheathed, clip);
            }
        }
    }
}

/// The player's body, unless a ladder carries it.
type OnItsFeet = (With<PlayerBody>, Without<sf_action_bevy::Carried>);

/// F draws a sheathed weapon and sheathes a drawn one (ignored while either plays, during an
/// upper-body move such as a drink: both play in the upper-body slot, and on a ladder).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ready_weapon(
    presses: Query<&ActionEvents, With<Action<ReadyWeaponAction>>>,
    combat: Res<PlayerCombat>,
    rules: Option<Res<sf_action_bevy::ActionRules>>,
    mut bodies: Query<(&mut Stance, &mut Combatant, &ActionCharacter, &Wielded), OnItsFeet>,
) {
    if !presses.iter().any(|e| e.contains(ActionEvents::START)) {
        return;
    }
    for (mut stance, mut combatant, character, wielded) in &mut bodies {
        let clips = combat.classes.get(wielded.class).map(|c| c.clips).unwrap_or_default();
        if upper_move(rules.as_deref(), character) {
            continue;
        }
        match *stance {
            Stance::Sheathed => start_change(&mut stance, &mut combatant, Readiness::Drawn, clips.draw),
            Stance::Drawn => start_change(&mut stance, &mut combatant, Readiness::Sheathed, clips.sheathe),
            Stance::Changing(_) => {}
        }
    }
}

/// Fixed tick, before the combat gate: a draw or sheathe advances on the gameplay clock and
/// ends in its stance (a finished draw lets attacks through on this very tick).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn advance_stance(time: Res<Time>, mut bodies: Query<(&mut Stance, &mut Combatant), With<PlayerBody>>) {
    let dt = time.delta_secs();
    for (mut stance, mut combatant) in &mut bodies {
        let Stance::Changing(mut change) = *stance else { continue };
        let to = if change.advance(dt) { Stance::rest(change.to) } else { Stance::Changing(change) };
        set_stance(&mut stance, &mut combatant, to);
    }
}

/// The avatar's readiness follows its body's [`Stance`]: the held weapon mounts while drawn,
/// and from a draw's attach key to a sheathe's detach key.
fn show_stance(mut commands: Commands, avatars: Query<(Entity, &ChildOf, Option<&CharacterReadiness>), With<PlayerAvatar>>, bodies: Query<&Stance>) {
    for (avatar, parent, shown) in &avatars {
        let Ok(stance) = bodies.get(parent.parent()) else { continue };
        let readiness = CharacterReadiness(stance.shown());
        if shown != Some(&readiness) {
            commands.entity(avatar).insert(readiness);
        }
    }
}

/// Inertialization into the draw or sheathe clip and back out, seconds.
const STANCE_BLEND_IN: f32 = 0.12;
const STANCE_BLEND_OUT: f32 = 0.2;

/// Plays the draw or sheathe clip in the avatar's `upper` slot while the body's stance changes,
/// progress-driven by the change's elapsed time (extrapolated by the fixed overstep, clamped to
/// the clip), and stops it when the change ends.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn play_stance(
    fixed: Res<Time<Fixed>>,
    combat: Res<PlayerCombat>,
    mut bodies: Query<(&Stance, &PlayerFeed, &mut StancePlay, &Wielded)>,
    mut animators: Query<&mut Animator>,
) {
    let ahead = fixed.overstep_fraction().clamp(0.0, 1.0) * fixed.timestep().as_secs_f32();
    for (stance, feed, mut play, wielded) in &mut bodies {
        let Some(mut a) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let want = match *stance {
            Stance::Changing(c) => Some((c.to, (c.elapsed + ahead).min(c.clip.length))),
            _ => None,
        };
        let asset = a.asset.clone();
        match (want, play.0) {
            (Some((to, t)), Some((slot, playing))) if playing == to => a.instance.set_slot_progress(slot, t),
            (Some((to, t)), current) => {
                if let Some((slot, _)) = current {
                    a.instance.stop_slot(&asset.binding(), slot, STANCE_BLEND_OUT);
                }
                let Some(row) = combat.classes.get(wielded.class).map(|c| &c.row) else { continue };
                let name = if to == Readiness::Drawn { &row.draw } else { &row.sheathe };
                let graph = &asset.graph;
                let (Some(slot), Some(clip)) = (graph.slot(mw_graphs::names::slots::UPPER), graph.slot_clip(name)) else {
                    bevy_log::warn_once!("player avatar: the graph has no upper slot or no clip for {name}");
                    play.0 = None;
                    continue;
                };
                let req = SlotRequest {
                    root_motion: RootMotionMode::Progress,
                    blend_in: STANCE_BLEND_IN,
                    blend_out: STANCE_BLEND_OUT,
                    ..SlotRequest::new(MontageClip::Bound(clip))
                };
                play.0 = match a.instance.play_slot(&asset.binding(), slot, req) {
                    Ok(_) => {
                        a.instance.set_slot_progress(slot, t);
                        Some((slot, to))
                    }
                    Err(e) => {
                        warn!("player avatar: {name} did not start ({e})");
                        None
                    }
                };
            }
            (None, Some((slot, _))) => {
                a.instance.stop_slot(&asset.binding(), slot, STANCE_BLEND_OUT);
                play.0 = None;
            }
            (None, None) => {}
        }
    }
}
