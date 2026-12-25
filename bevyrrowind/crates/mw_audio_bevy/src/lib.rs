//! Morrowind audio glue (superfargoth audio.md, ROADMAP 2.6): `mw_audio`'s bank, cues and
//! playlists into `sf_audio_bevy`, plus the few systems that turn game facts into sounds.
//!
//! - Listener: `SpatialListener` on the door-using camera (first and third person alike).
//! - Doors: a load door the player opens plays its `DOOR` open sound beside the camera, as a
//!   child of it, so the sound travels with the player through the load.
//! - Swinging doors: each toggle of a swing door (the door shell's `DoorChanged`: an approved
//!   `open` / `close` by any user, or close-behind) plays the door's open or close sound at it.
//! - Loop emitters: lights with a sound and vanilla sound activators (`mw_audio::loop_script`)
//!   get a `LoopEmitter` child when their cell's near level spawns (a placement-spawner hook,
//!   like `scripts.rs`'s); they unload with the cell. `emitter_census` logs how many are loaded
//!   and audible.
//! - Music ([`music`]): the moods of the `sf.audio.music` records, by whether somebody fights the player and whether the
//!   player is dead.
//! - Scripts ([`script_sound`]): the voice lines and tracks a script plays (`Say`, `StreamMusic`).
//! - Footsteps: animated movers near the listener step on their clips' `SoundGen` text keys (the
//!   graph's `footstep` events); movers without an animator fall back to a `StrideTimer`. The
//!   sound follows the vanilla boots weight rule (`Footwear`).
//! - A shooter's clips ([`clip_sounds`]): the `Sound: <id>` keys of its moves, the pull and the release of a shot.
//! - Interior beds: vanilla interiors get their ambience from sound activators (positional, the
//!   emitters above); the `AmbienceLayers` "cell" bed table for the modern preset is a follow-up.
//!
//! Dev builds only (`dev` feature) until the owner hears them (visual-checks.md AU-3..AU-5):
//! - NPC voices ([`voices`]): the bark presenter. Idle chatter and [`voices::SayVoice`] go out as
//!   `sf_rpg::barks::BarkCue`s; the RPG host picks the line (`mw_rpg_bevy::dialogue::barks`,
//!   DQ-25b, also the greeting's Hello) and this plays each `BarkLine`, one per NPC, on the Voice
//!   bus (speech ducks music), with the [`voices::LipSync`] loudness on the speaker. Without this
//!   plugin no line is voiced, so no NPC greets (`OpenMW`: a greeting whose `say` fails goes
//!   straight to Done).
//! - Boots: an NPC's footsteps follow the boots it wears (`mw_actors` auto-equip, weight class).

mod clip_sounds;
mod cue_records;
mod impacts;
mod music;
mod script_sound;

pub use script_sound::end_script_sounds;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, PostStartup, Update};
use bevy_asset::{AssetServer, UntypedHandle};
use bevy_audio::SpatialListener;
use bevy_ecs::prelude::*;
use bevy_log::{debug, info};
use bevy_math::Vec3;
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use mw_audio::Footwear;
use mw_interaction::{DefaultAction, runs_default};
use sf_audio::{FootstepMap, Foot, StrideTimer};
use sf_audio_bevy::{AudioBank, AudioCues, LoopEmitter, PlaySound, SfAudioPlugin, SoundAt, SpatialVoice, Voice};
use sf_action_bevy::ActionBody;
use sf_anim_bevy::AnimEvent;
use sf_character_bevy::ViewArms;
use sf_controller_bevy::Mover;
use sf_records::{RecordDb, RecordId};
use sf_vfs::Vfs;
use sf_world::{DoorLink, IndexedPlacement, Level, PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, DoorLinks, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx};

/// Footsteps of other movers play within this distance of the listener.
const STEP_RANGE_M: f32 = 15.0;
/// Per-frame travel above this is a teleport or an origin shift, not a step.
const STEP_JUMP_M: f32 = 3.0;

/// What the glue systems need from `mw_audio`.
#[derive(Resource)]
struct MwAudio {
    doors: HashMap<RecordId, mw_audio::DoorSounds>,
    footsteps: FootstepMap,
}

/// A walking body's footsteps: a mover's or an action body's (the player, fighters). The distance ones are a mover's
/// without an animator.
#[derive(Component, Default)]
pub struct Footsteps {
    timer: StrideTimer,
    last: Option<Vec3>,
    pub footwear: Footwear,
}

/// Adds the audio plugin with the content's sounds and music. `db` is the loaded content
/// (`None`: synthetic runs, silent apart from what other plugins add to the bank).
pub fn add(app: &mut App, db: Option<Arc<RecordDb>>, vfs: &Arc<Vfs>) {
    let sounds = db.as_deref().map(|db| mw_audio::vfs_sounds(db, vfs)).unwrap_or_default();
    info!(
        "audio: {} sounds, {} cues, {} door sounds, {} loop emitter bases",
        sounds.bank.0.len(),
        sounds.cues.groups.len(),
        sounds.doors.len(),
        sounds.emitters.len()
    );
    let emitters = Arc::new(sounds.emitters);
    // The volume sliders of the options screen (`sf_ui` audio page) feed the mixer live.
    let files = Some(sf_vfs::SharedVfs::new(Arc::clone(vfs)));
    app.add_plugins((SfAudioPlugin { bank: sounds.bank, playback: true, vfs: files }, sf_audio_bevy::settings::SettingsAudioPlugin))
        // What a shot sounds like: `sf.audio.flight`, sent along by whoever launches it (`mw_rpg_bevy::shot`).
        .add_plugins(sf_audio_bevy::flight::FlightAudioPlugin)
        .insert_resource(AudioCues(sounds.cues))
        .insert_resource(MwAudio { doors: sounds.doors, footsteps: sounds.footsteps })
        .add_message::<sf_interaction_bevy::UseApproved>()
        .add_message::<sf_interaction_bevy::DoorChanged>()
        .add_systems(PostStartup, move |spawners: Option<ResMut<PlacementSpawners>>| hook_emitters(spawners, &emitters))
        .add_systems(
            Update,
            (
                attach_listener,
                door_sounds.after(sf_interaction_bevy::ActivationSystems::Default),
                swing_door_sounds.after(sf_interaction_bevy::DoorSystems::Default),
                add_footsteps,
                anim_footsteps,
                clip_sounds::anim_sounds.run_if(on_message::<AnimEvent>),
                footsteps,
                emitter_census,
            )
                .before(sf_audio_bevy::AudioSystems),
        );
    if let Some(db) = &db {
        cue_records::add(app, db);
        impacts::add(app, db);
        music::add(app, db, vfs);
        script_sound::add(app, db, vfs);
    }
    #[cfg(feature = "dev")]
    if let Some(db) = db {
        app.insert_resource(Boots { rules: mw_actors::equip::EquipRules::from_db(&db), db: Arc::clone(&db) })
            .add_plugins(voices::VoicePlugin { db })
            .add_systems(
                Update,
                boots_footwear.after(add_footsteps).before(anim_footsteps).before(footsteps).before(sf_audio_bevy::AudioSystems),
            );
    }
}

/// Adds sounds another builder resolved (the weather's) that the bank lacks.
pub fn merge_bank(app: &mut App, bank: &sf_audio::SoundBank) {
    let mut ours = app.world_mut().resource_mut::<AudioBank>();
    for (id, file) in &bank.0 {
        ours.0.0.entry(id.clone()).or_insert_with(|| file.clone());
    }
}

fn attach_listener(mut commands: Commands, cams: Query<Entity, (With<mw_doors_bevy::DoorUser>, Without<SpatialListener>)>) {
    for cam in &cams {
        commands.entity(cam).insert(SpatialListener::new(0.2));
    }
}

/// The open sound of a load door the player activated (swing doors sound from their toggles:
/// [`swing_door_sounds`]).
fn door_sounds(
    mut approved: MessageReader<sf_interaction_bevy::UseApproved>,
    placements: Option<Res<sf_script_bevy::ScriptPlacements>>,
    links: Option<Res<DoorLinks>>,
    audio: Res<MwAudio>,
    cams: Query<(Entity, &GlobalTransform), With<mw_doors_bevy::DoorUser>>,
    mut play: MessageWriter<PlaySound>,
) {
    let (Some(placements), Some(links)) = (placements, links) else { return };
    for o in approved.read().filter(|o| o.activation.actor == sf_script_bevy::PLAYER && runs_default(DefaultAction::TravelDoor, o.verb)) {
        let Some(door) = placements.get(o.activation.target) else { continue };
        let Some(open) = audio.doors.get(&RecordId::new(&door.record)).and_then(|s| s.open.clone()) else { continue };
        if !is_load_door(&links, o.activation.target) {
            continue;
        }
        let (Ok((cam, global)), Some(player)) = (cams.single(), placements.player.as_ref()) else { continue };
        #[allow(clippy::cast_possible_truncation)]
        let world = Vec3::from_array(std::array::from_fn(|i| (door.position[i] - player.position[i]) as f32));
        let (_, rotation, _) = global.to_scale_rotation_translation();
        play.write(PlaySound { cue: open, at: SoundAt::Offset(cam, rotation.inverse() * world) });
    }
}

fn is_load_door(links: &DoorLinks, door: sf_script::Handle) -> bool {
    let id = PlacementId(door.0);
    links.0.iter().flat_map(DoorLink::exits).any(|(from, _)| from.door == Some(id))
}

/// Kept through a fight: a walker that turns fighter and back swaps its [`Mover`] for an [`ActionBody`] and stays shod.
#[allow(clippy::type_complexity)] // system parameters
fn add_footsteps(mut commands: Commands, bodies: Query<Entity, Or<(Added<Mover>, Added<ActionBody>)>>) {
    for e in &bodies {
        commands.entity(e).insert_if_new(Footsteps::default());
    }
}

/// The body whose steps `animator`'s events are: itself or its nearest parent with [`Footsteps`]. A first-person view's
/// own arms ([`ViewArms`]) beside the body are nobody's: their clips step along with the body's.
fn stepper<S>(animator: Entity, parents: &Query<&ChildOf>, arms: &Query<(), With<ViewArms>>, steps: impl Fn(Entity) -> Option<S>) -> Option<S> {
    let mut at = animator;
    loop {
        if arms.contains(at) {
            return None;
        }
        if let Some(s) = steps(at) {
            return Some(s);
        }
        at = parents.get(at).ok()?.parent();
    }
}

/// Animated bodies step on their clips' `SoundGen: Left/Right` text keys
/// (`mw_anim::events::FOOTSTEP`, payload the foot), as the graph's leading clip
/// fires them at its playback rate: the sound lands on the plant (AN-3). Only
/// a dominant clip's keys count (weight ≥ 0.5), so a crossfade doesn't step twice.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn anim_footsteps(
    audio: Res<MwAudio>,
    mut events: MessageReader<AnimEvent>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    bodies: Query<(Entity, Option<&Mover>, Option<&ActionBody>, &GlobalTransform, &Footsteps)>,
    (parents, arms): (Query<&ChildOf>, Query<(), With<ViewArms>>),
    mut play: MessageWriter<PlaySound>,
) {
    let ear = listener.iter().next().map(GlobalTransform::translation);
    for e in events.read() {
        if &*e.name != mw_anim::events::FOOTSTEP || e.weight < 0.5 {
            continue;
        }
        let (Some(ear), Some(foot)) = (ear, e.payload.as_deref()) else { continue };
        let Some((entity, mover, action, global, steps)) = stepper(e.entity, &parents, &arms, |b| bodies.get(b).ok()) else { continue };
        let grounded = mover.map(|m| &m.loco).or(action.map(|a| &a.loco)).is_some_and(|l| l.grounded.is_some());
        if !grounded || global.translation().distance(ear) > STEP_RANGE_M {
            continue;
        }
        if let Some(cue) = audio.footsteps.resolve(foot, Some(steps.footwear.surface())) {
            debug!("audio: {entity} steps {foot} ({:?})", steps.footwear);
            play.write(PlaySound { cue: cue.clone(), at: SoundAt::Entity(entity) });
        }
    }
}

/// Movers without an animator: one step per stride of grounded travel
/// (`mw_audio::stride_m` from the speed).
fn footsteps(
    time: Res<Time>,
    audio: Res<MwAudio>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    mut movers: Query<(Entity, &Mover, &GlobalTransform, &mut Footsteps)>,
    mut play: MessageWriter<PlaySound>,
) {
    let dt = time.delta_secs();
    let Some(ear) = listener.iter().next().map(GlobalTransform::translation) else { return };
    for (e, mover, global, mut steps) in &mut movers {
        if mover.animator.is_some() {
            continue;
        }
        let pos = global.translation();
        let Some(last) = steps.last.replace(pos) else { continue };
        let travel = (pos - last).with_y(0.0).length();
        if mover.loco.grounded.is_none() || travel < 1e-4 || travel > STEP_JUMP_M || dt <= 0.0 {
            steps.timer.reset();
            continue;
        }
        let Some(foot) = steps.timer.advance(travel, mw_audio::stride_m(travel / dt)) else { continue };
        if pos.distance(ear) > STEP_RANGE_M {
            continue;
        }
        let event = if foot == Foot::Left { "left" } else { "right" };
        if let Some(cue) = audio.footsteps.resolve(event, Some(steps.footwear.surface())) {
            play.write(PlaySound { cue: cue.clone(), at: SoundAt::Entity(e) });
        }
    }
}

/// Logs the loaded loop emitters and how many are inside their audible range (on change, at
/// most every 5 s): the Balmora / Vivec voice count that decides virtual-voice culling.
fn emitter_census(
    time: Res<Time<Real>>,
    emitters: Query<(), With<LoopEmitter>>,
    voices: Query<(&Voice, &SpatialVoice, &GlobalTransform)>,
    listener: Query<&GlobalTransform, With<SpatialListener>>,
    mut next: Local<f32>,
    mut last: Local<(usize, usize)>,
) {
    *next -= time.delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 5.0;
    let Some(ear) = listener.iter().next().map(GlobalTransform::translation) else { return };
    let loaded = emitters.iter().count();
    let audible = voices.iter().filter(|(v, s, g)| v.looping && s.0.gain(g.translation().distance(ear)) > 0.0).count();
    if *last != (loaded, audible) {
        *last = (loaded, audible);
        info!("audio: {loaded} loop emitters loaded, {audible} audible");
    }
}

/// Wraps the light and activator spawners so a near-level spawn of an emitter base adds its
/// `LoopEmitter` (a child of the level group at the placement, unloaded with it).
fn hook_emitters(spawners: Option<ResMut<PlacementSpawners>>, emitters: &Arc<HashMap<RecordId, RecordId>>) {
    let Some(mut spawners) = spawners else { return };
    for class in [PlacementClass::Light, mw_world::source::ACTIVATOR, PlacementClass::Static, PlacementClass::Dynamic] {
        spawners.wrap(class, |inner| Arc::new(EmitterHook { inner, emitters: emitters.clone() }));
    }
}

struct EmitterHook {
    inner: Arc<dyn PlacementSpawner>,
    emitters: Arc<HashMap<RecordId, RecordId>>,
}

impl PlacementSpawner for EmitterHook {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        let spawned = self.inner.spawn(world, cx, placement);
        let Some(cue) = (cx.level == Level::Near).then(|| self.emitters.get(&placement.placement.base.id)).flatten() else {
            return spawned;
        };
        world.spawn((Name::new("loop emitter"), LoopEmitter { cue: cue.clone() }, cx.local, ChildOf(cx.parent)));
        spawned + 1
    }
    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        self.inner.needs_model(placement)
    }
    fn prepare(&self, assets: &AssetServer, placement: &IndexedPlacement, model: Option<&LoadedModel>) -> Option<UntypedHandle> {
        self.inner.prepare(assets, placement, model)
    }
    fn activate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.inner.activate(world, cx, placement);
    }
    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        self.inner.deactivate(world, cx, placement);
    }
}

/// Boots weight classes for footsteps (vanilla: the boots slot's armour class, shoes and bare
/// feet alike `Bare`).
#[cfg(feature = "dev")]
#[derive(Resource)]
struct Boots {
    db: Arc<RecordDb>,
    rules: mw_actors::equip::EquipRules,
}

#[cfg(feature = "dev")]
impl Boots {
    /// What an NPC record wears on its feet: the same auto-equip pick that dresses it
    /// (`MwActors::default_equipment`: levelled lists rolled by record, beast races without boots).
    fn of(&self, id: &RecordId) -> Footwear {
        use mw_actors::equip::{EquipSlot, auto_equip, npc_skills};
        let Some(npc) = self.db.get::<tes3::esp::Npc>(id) else { return Footwear::Bare };
        let beast = self
            .db
            .get::<tes3::esp::Race>(&RecordId::new(&npc.race))
            .is_some_and(|r| r.data.flags.contains(tes3::esp::RaceFlags::BEAST_RACE));
        let inventory = npc.inventory.iter().map(|(count, item)| (*count, item.as_str()));
        let items = mw_actors::held::inventory_items(&self.db, id, inventory, mw_actors::held::LevelledSeed::BY_RECORD);
        let worn = auto_equip(&self.db, &self.rules, items.iter().map(RecordId::as_str), &npc_skills(&self.db, npc), beast);
        self.class(worn.iter().find(|(slot, _)| *slot == EquipSlot::Boots).map(|(_, i)| i))
    }

    /// What a character wears on its feet now: the state equipment wrote over its record, else its record's own pick.
    fn worn_by(&self, id: &RecordId, worn: Option<&[RecordId]>) -> Footwear {
        use mw_actors::equip::{EquipSlot, Item};
        let Some(worn) = worn else { return self.of(id) };
        let items = worn.iter().filter_map(|i| Item::find(&self.db, &RecordId::new(i.as_str().split('#').next()?)));
        self.class(items.into_iter().find(|i| i.slots().contains(&EquipSlot::Boots)).as_ref())
    }

    fn class(&self, boots: Option<&mw_actors::equip::Item<'_>>) -> Footwear {
        use mw_actors::equip::{Item, WeightClass};
        match boots {
            Some(Item::Armor(boots)) => match self.rules.weight_class(boots) {
                WeightClass::Light => Footwear::Light,
                WeightClass::Medium => Footwear::Medium,
                WeightClass::Heavy => Footwear::Heavy,
            },
            _ => Footwear::Bare,
        }
    }
}

/// Bodies step in the boots their character wears, also after a change of boots. The character is the body itself (a
/// walker) or its child (the player's avatar).
#[cfg(feature = "dev")]
#[allow(clippy::needless_pass_by_value)]
fn boots_footwear(
    boots: Res<Boots>,
    characters: Query<(Entity, Ref<sf_character_bevy::Character>, Option<&ChildOf>)>,
    mut steps: Query<&mut Footsteps>,
) {
    for (e, character, parent) in &characters {
        let body = if steps.contains(e) { Some(e) } else { parent.map(ChildOf::parent) };
        let Some(mut steps) = body.and_then(|b| steps.get_mut(b).ok()) else { continue };
        if !character.is_changed() && !steps.is_added() {
            continue;
        }
        if let sf_character_bevy::Character::Record { id, state, .. } = &*character {
            steps.footwear = boots.worn_by(id, state.worn.as_deref());
        }
    }
}

/// The open or close sound of one swing door toggle (`DoorChanged`: any user, or close-behind),
/// at the door; the door shell owns the open state, so the message's `open` picks the cue. Only
/// swing doors register with the shell, so a load door never gets here.
#[allow(clippy::needless_pass_by_value)]
fn swing_door_sounds(
    mut changed: MessageReader<sf_interaction_bevy::DoorChanged>,
    placements: Option<Res<sf_script_bevy::ScriptPlacements>>,
    audio: Res<MwAudio>,
    cams: Query<&GlobalTransform, With<mw_doors_bevy::DoorUser>>,
    mut play: MessageWriter<PlaySound>,
) {
    let Some(placements) = placements else {
        changed.clear();
        return;
    };
    for sf_interaction_bevy::DoorChanged(change) in changed.read() {
        let Some(door) = placements.get(sf_script::Handle(change.placement.0)) else { continue };
        let Some(sounds) = audio.doors.get(&RecordId::new(&door.record)) else { continue };
        let Some(cue) = (if change.open { &sounds.open } else { &sounds.close }).clone() else { continue };
        let (Ok(cam), Some(player)) = (cams.single(), placements.player.as_ref()) else { continue };
        #[allow(clippy::cast_possible_truncation)]
        let offset = Vec3::from_array(std::array::from_fn(|i| (door.position[i] - player.position[i]) as f32));
        play.write(PlaySound { cue, at: SoundAt::Point(cam.translation() + offset) });
    }
}

/// NPC voices (`mw_audio::voice`): who wants to speak, the line's voice on the speaker, its
/// loudness for lip-sync. Which line is the RPG host's (`mw_rpg_bevy::dialogue::barks`, DQ-25b:
/// `sf_rpg::barks` over the compiled Voice rules); this module is the bark presenter.
///
/// - **Cues out.** The director's idle chatter and [`SayVoice`] requests become [`BarkCue`]s
///   (`bark.idle`, `bark.attack`, ...). The walkers' greeting asks the RPG host directly.
/// - **Lines in.** Each [`BarkLine`] plays its INFO's sound on the speaker (Voice bus) and marks it
///   [`Speaking`]; one line per NPC ([`VoiceDirector::begin`], `OpenMW` `sayActive`). When the voice
///   ends, the speaker is free again and the queue is told ([`BarkQueue::finished`]); a line that
///   cannot play (no sound, no file, the speaker busy or not loaded) is reported at once. A
///   [`BarkCut`] stops the speaker's voice.
#[cfg(feature = "dev")]
pub mod voices {
    use std::collections::HashMap;
    use std::sync::Arc;

    use bevy_app::{App, Plugin, Update};
    use bevy_asset::{AssetServer, Assets, Handle};
    use bevy_audio::{AudioSink, AudioSinkPlayback, Decodable, Source, SpatialAudioSink, SpatialListener};
    use bevy_ecs::prelude::*;
    use bevy_log::{debug, info, warn};
    use bevy_math::Vec3;
    use bevy_tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
    use bevy_time::Time;
    use bevy_transform::components::GlobalTransform;
    use mw_audio::voice::{ENVELOPE_HZ, Envelope, VoiceDirector, VoiceRules, VoiceSense, VoiceTopic, voice_cue};
    use mw_rpg::{MwDialogue, voice_concept};
    use mw_walkers_bevy::greeting::Greeting;
    use sf_audio_bevy::{AudioBank, AudioSystems, CueInstance, PlaySound, Sound, SoundAt};
    use sf_character_bevy::{Character, CharacterPlacement};
    use sf_records::{RecordDb, RecordId};
    use sf_rpg::ActorKey;
    use sf_rpg::barks::{BarkCue, BarkCut, BarkLine, BarkPresenter, BarkQueue, BarkUrgency};
    use sf_rpg::rules::DialogueTick;

    /// A line whose voice never started (beyond its range, over a cap) ends after this.
    const START_GRACE_S: f32 = 0.5;
    /// Slower than this, an NPC stands idle (idle chatter).
    const IDLE_SPEED_MPS: f32 = 0.2;
    /// Speakers' origins are at their feet, the listener is an eye: distances are eye to eye.
    const EYE_M: f32 = 1.6;
    /// Decoded envelopes kept (a few KB each); the cache restarts past it.
    const ENVELOPE_CACHE: usize = 256;

    /// Ask an NPC to bark a Morrowind voice topic (a [`BarkCue`] of its concept; AI and crime
    /// write `BarkCue`s themselves).
    #[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
    pub struct SayVoice {
        pub actor: Entity,
        pub topic: VoiceTopic,
    }

    /// How urgent a voice topic is (dialogue-rules.md "Barks": `Ambient < Greet < Reaction <
    /// Alarm < Combat`).
    pub fn urgency(topic: VoiceTopic) -> BarkUrgency {
        match topic {
            VoiceTopic::Idle => BarkUrgency::Ambient,
            VoiceTopic::Hello => BarkUrgency::Greet,
            VoiceTopic::Thief | VoiceTopic::Intruder => BarkUrgency::Reaction,
            VoiceTopic::Alarm => BarkUrgency::Alarm,
            VoiceTopic::Attack | VoiceTopic::Hit | VoiceTopic::Flee => BarkUrgency::Combat,
        }
    }

    /// An NPC that can speak.
    #[derive(Component, Debug, Default)]
    pub struct Speaker {
        last: Option<Vec3>,
        speed_mps: f32,
    }

    /// The line an NPC is saying (removed when its voice ends).
    #[derive(Component, Debug)]
    pub struct Speaking {
        pub cue: RecordId,
        path: String,
        elapsed: f32,
        heard: bool,
    }

    /// Lip-sync hook: the playing line's loudness now (0..1), for the face animation; on the
    /// speaker while [`Speaking`].
    #[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
    pub struct LipSync {
        pub level: f32,
    }

    #[derive(Resource)]
    struct VoiceContent {
        db: Arc<RecordDb>,
        dialogue: MwDialogue,
    }

    #[derive(Resource)]
    pub struct Director(pub VoiceDirector);

    /// The actor key of each speaking entity (a despawned speaker's key is gone with it).
    #[derive(Resource, Default)]
    struct Saying(HashMap<Entity, ActorKey>);

    #[derive(Resource, Default)]
    struct Envelopes {
        ready: HashMap<String, Arc<Envelope>>,
        loading: HashMap<String, Handle<Sound>>,
        decoding: Vec<(String, Task<Envelope>)>,
    }

    /// Needs `SfAudioPlugin` (the bank with `mw_audio`'s voice cues) first.
    pub struct VoicePlugin {
        pub db: Arc<RecordDb>,
    }

    impl Plugin for VoicePlugin {
        fn build(&self, app: &mut App) {
            let dialogue = match MwDialogue::from_records(&self.db) {
                Ok(d) => d,
                Err(e) => {
                    warn!("audio: NPC voices off: {e}");
                    return;
                }
            };
            let rules = VoiceRules::from_db(&self.db);
            info!("audio: NPC voices on ({rules:?})");
            app.insert_resource(VoiceContent { db: Arc::clone(&self.db), dialogue })
                .insert_resource(Director(VoiceDirector::new(rules, 0x5eed)))
                .insert_resource(BarkPresenter)
                .init_resource::<Saying>()
                .init_resource::<Envelopes>()
                .add_message::<SayVoice>()
                .add_message::<BarkCue>()
                .add_message::<BarkLine>()
                .add_message::<BarkCut>()
                .add_systems(
                    Update,
                    (add_speakers, npc_voices, present_lines, track_lines, end_lines, envelopes).chain().before(AudioSystems),
                );
        }
    }

    /// The RPG host's key of an actor: its placement id, else the entity
    /// (`mw_rpg_bevy::dialogue::key`).
    pub fn key(e: Entity, placement: Option<&CharacterPlacement>) -> ActorKey {
        placement.map_or(ActorKey(u128::from(e.to_bits())), |p| ActorKey(p.0.0))
    }

    /// The line a script makes `e` speak is its line like any other: its mouth moves with it, and no other one starts over it.
    pub(crate) fn script_line(commands: &mut Commands, e: Entity, actor: ActorKey, cue: RecordId, path: String) {
        commands.queue(move |world: &mut World| {
            let Some(mut director) = world.get_resource_mut::<Director>() else { return };
            director.0.begin(actor);
            world.resource_mut::<Saying>().0.insert(e, actor);
            if let Ok(mut speaker) = world.get_entity_mut(e) {
                speaker.insert((Speaking { cue, path, elapsed: 0.0, heard: false }, LipSync::default()));
            }
        });
    }

    #[allow(clippy::needless_pass_by_value)]
    fn add_speakers(mut commands: Commands, content: Res<VoiceContent>, fresh: Query<(Entity, &Character), Added<Character>>) {
        for (e, character) in &fresh {
            let Character::Record { id, .. } = character else { continue };
            if content.db.get::<tes3::esp::Npc>(id).is_some() {
                commands.entity(e).try_insert(Speaker::default());
            }
        }
    }

    /// Idle chatter from the director, plus [`SayVoice`] requests, become [`BarkCue`]s.
    #[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
    fn npc_voices(
        time: Res<Time>,
        tick: Option<Res<DialogueTick>>,
        mut director: ResMut<Director>,
        mut says: MessageReader<SayVoice>,
        listener: Query<&GlobalTransform, With<SpatialListener>>,
        mut speakers: Query<(Entity, &mut Speaker, &GlobalTransform, Option<&CharacterPlacement>, Option<&Greeting>)>,
        mut cues: MessageWriter<BarkCue>,
    ) {
        let dt = time.delta_secs();
        let now = tick.map_or(DialogueTick(0), |t| *t);
        let Some(ear) = listener.iter().next().map(GlobalTransform::translation) else { return };
        let mut senses = Vec::new();
        for (e, mut s, global, placement, greeting) in &mut speakers {
            let pos = global.translation();
            if let Some(last) = s.last.replace(pos)
                && dt > 0.0
            {
                s.speed_mps = (pos - last).length() / dt;
            }
            // Named gaps: the player is the listener (the door-using camera) until the player
            // character exists (ROADMAP 2.1 A2), every NPC sees the player (no line-of-sight or
            // sneak test yet) and is free to talk (no combat or conversation state yet).
            senses.push(VoiceSense {
                actor: key(e, placement),
                distance_m: (pos + Vec3::Y * EYE_M).distance(ear),
                aware: true,
                free: true,
                idle: s.speed_mps < IDLE_SPEED_MPS,
                greeting: greeting.is_some_and(Greeting::in_progress),
            });
        }
        for request in director.0.update(dt, &senses) {
            cues.write(BarkCue::new(request.actor, voice_concept(request.topic.name()), urgency(request.topic), now));
        }
        for say in says.read() {
            let Ok((e, _, _, placement, _)) = speakers.get(say.actor) else { continue };
            cues.write(BarkCue::new(key(e, placement), voice_concept(say.topic.name()), urgency(say.topic), now));
        }
    }

    /// Plays each [`BarkLine`]'s voice on its speaker, or reports at once a line that cannot
    /// play; stops the voice of a [`BarkCut`] speaker.
    #[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)]
    fn present_lines(
        content: Res<VoiceContent>,
        bank: Res<AudioBank>,
        mut director: ResMut<Director>,
        mut saying: ResMut<Saying>,
        mut queue: Option<ResMut<BarkQueue>>,
        mut lines: MessageReader<BarkLine>,
        mut cuts: MessageReader<BarkCut>,
        speakers: Query<(Entity, Option<&CharacterPlacement>, Option<&Children>), With<Speaker>>,
        voices: Query<&CueInstance>,
        mut play: MessageWriter<PlaySound>,
        mut commands: Commands,
    ) {
        if lines.is_empty() && cuts.is_empty() {
            return;
        }
        let by_key: HashMap<ActorKey, (Entity, Option<&Children>)> =
            speakers.iter().map(|(e, placement, children)| (key(e, placement), (e, children))).collect();
        for cut in cuts.read() {
            let Some((e, children)) = by_key.get(&cut.speaker) else { continue };
            for c in children.iter().flat_map(|c| c.iter()) {
                if voices.get(c).is_ok() {
                    commands.entity(c).try_despawn();
                }
            }
            commands.entity(*e).try_remove::<(Speaking, LipSync)>();
        }
        for line in lines.read() {
            let started = by_key.get(&line.speaker).is_some_and(|(e, _)| {
                let Some(info) = content.dialogue.info(&line.line.response) else { return false };
                if info.sound_path.trim().is_empty() {
                    return false;
                }
                let cue = voice_cue(&info.sound_path);
                let Some(file) = bank.0.get(&cue) else { return false };
                if !director.0.begin(line.speaker) {
                    return false;
                }
                debug!("audio: {:?} says {}: {}", line.speaker, line.concept.as_str(), info.text);
                play.write(PlaySound { cue: cue.clone(), at: SoundAt::Entity(*e) });
                commands
                    .entity(*e)
                    .try_insert((Speaking { cue, path: file.path.clone(), elapsed: 0.0, heard: false }, LipSync::default()));
                saying.0.insert(*e, line.speaker);
                true
            });
            if !started && let Some(queue) = queue.as_deref_mut() {
                queue.finished(line.speaker);
            }
        }
    }

    /// Follows each line's voice (a child of the speaker): its playback time drives the
    /// lip-sync level; once it is gone (or never started) the line ends.
    #[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
    fn track_lines(
        time: Res<Time>,
        envelopes: Res<Envelopes>,
        mut lines: Query<(Entity, &mut Speaking, &mut LipSync, Option<&Children>)>,
        voices: Query<(&CueInstance, Option<&AudioSink>, Option<&SpatialAudioSink>)>,
        mut commands: Commands,
    ) {
        for (e, mut line, mut lip, children) in &mut lines {
            line.elapsed += time.delta_secs();
            let voice = children.into_iter().flatten().filter_map(|c| voices.get(*c).ok()).find(|(cue, ..)| cue.0 == line.cue);
            let Some((_, sink, spatial)) = voice else {
                if line.heard || line.elapsed > START_GRACE_S {
                    commands.entity(e).try_remove::<(Speaking, LipSync)>();
                }
                continue;
            };
            line.heard = true;
            let t = sink.map(AudioSink::position).or_else(|| spatial.map(SpatialAudioSink::position)).map_or(line.elapsed, |p| p.as_secs_f32());
            lip.level = envelopes.ready.get(&line.path).map_or(0.0, |env| env.at(t));
        }
    }

    /// A finished line (or a despawned speaker) frees the NPC for the next one, here and in the
    /// bark queue.
    fn end_lines(
        mut ended: RemovedComponents<Speaking>,
        mut director: ResMut<Director>,
        mut saying: ResMut<Saying>,
        mut queue: Option<ResMut<BarkQueue>>,
    ) {
        for e in ended.read() {
            let Some(actor) = saying.0.remove(&e) else { continue };
            director.0.end(actor);
            if let Some(queue) = queue.as_deref_mut() {
                queue.finished(actor);
            }
        }
    }

    /// Decodes each new line's file off the main thread into its loudness envelope (cached).
    #[allow(clippy::needless_pass_by_value)]
    fn envelopes(
        server: Option<Res<AssetServer>>,
        sources: Option<Res<Assets<Sound>>>,
        mut env: ResMut<Envelopes>,
        new: Query<&Speaking, Added<Speaking>>,
    ) {
        let (Some(server), Some(sources)) = (server, sources) else { return };
        for line in &new {
            let pending = env.ready.contains_key(&line.path)
                || env.loading.contains_key(&line.path)
                || env.decoding.iter().any(|(p, _)| *p == line.path);
            if !pending {
                env.loading.insert(line.path.clone(), server.load(line.path.clone()));
            }
        }
        let loaded: Vec<(String, Sound)> = env
            .loading
            .iter()
            .filter_map(|(path, handle)| sources.get(handle).map(|s| (path.clone(), s.clone())))
            .collect();
        for (path, source) in loaded {
            env.loading.remove(&path);
            env.decoding.push((path, AsyncComputeTaskPool::get().spawn(async move { decode(&source) })));
        }
        // A broken file is known as one without loudness: not read and logged again at its next line.
        let broken: Vec<String> = env.loading.iter().filter(|(_, h)| server.load_state(h.id()).is_failed()).map(|(path, _)| path.clone()).collect();
        for path in broken {
            env.loading.remove(&path);
            env.ready.insert(path, Arc::default());
        }
        let mut done = Vec::new();
        env.decoding.retain_mut(|(path, task)| match block_on(poll_once(task)) {
            Some(result) => {
                done.push((std::mem::take(path), result));
                false
            }
            None => true,
        });
        for (path, result) in done {
            if env.ready.len() >= ENVELOPE_CACHE {
                env.ready.clear();
            }
            env.ready.insert(path, Arc::new(result));
        }
    }

    /// The decoder has opened this file before: a [`Sound`] is one it can play.
    fn decode(source: &Sound) -> Envelope {
        let decoder = source.decoder();
        let (channels, rate) = (decoder.channels().get(), decoder.sample_rate().get());
        Envelope::from_samples(decoder, channels, rate, ENVELOPE_HZ)
    }
}

#[cfg(test)]
mod counts;
#[cfg(test)]
mod music_tests;
#[cfg(test)]
mod impacts_tests;
#[cfg(test)]
mod script_sound_tests;
#[cfg(test)]
mod door_tests;

#[cfg(all(test, feature = "dev"))]
mod tests {
    use std::time::Duration;

    use bevy_app::TaskPoolPlugin;
    use bevy_time::{TimePlugin, TimeUpdateStrategy};
    use bevy_transform::components::Transform;
    use mw_audio::voice::VoiceTopic;
    use sf_audio::Bus;
    use sf_audio_bevy::{AudioEvent, AudioMixer, CueInstance};
    use sf_character::CharacterState;
    use sf_character_bevy::Character;
    use sf_rpg::barks::{BarkCue, BarkCut, BarkLine, BarkPresenter, BarkUrgency};
    use sf_rpg::rules::{DialogueTick, LineRef};
    use sf_rpg::PlayerId;
    use tes3::esp::{
        Armor, ArmorData, ArmorType, Dialogue, DialogueInfo, DialogueType2, FixedString, Npc, NpcData, NpcStats,
    };

    use mw_walkers_bevy::greeting::{Greeting, GreetingState};

    use super::voices::{Director, LipSync, SayVoice, Speaking, VoicePlugin, key};
    use super::*;

    const HELLO: &str = "voice/vo/d/m/hlo_test.mp3";

    fn id(s: &str) -> RecordId {
        RecordId::new(s)
    }

    fn info(topic: &str, info: &str, race: &str, sound: &str) -> (RecordId, DialogueInfo) {
        let mut i = DialogueInfo { id: info.into(), speaker_race: race.into(), sound_path: sound.into(), text: "Hm?".into(), ..DialogueInfo::default() };
        i.data.speaker_rank = -1;
        i.data.player_rank = -1;
        (mw_rpg::response_id(topic, info), i)
    }

    /// A Dunmer with a Hello, an Attack, an Idle and a silent Flee line, wearing light boots; a
    /// heavy-booted Nord.
    fn db() -> Arc<RecordDb> {
        let mut db = RecordDb::new();
        db.register::<Dialogue>("DIAL").unwrap();
        db.register::<DialogueInfo>("INFO").unwrap();
        db.register::<Npc>("NPC_").unwrap();
        db.register::<Armor>("ARMO").unwrap();
        let esm = db.add_source("Test.esm", &[]);
        for topic in ["hello", "attack", "idle", "flee"] {
            db.define(esm, id(topic), Dialogue { id: topic.into(), dialogue_type: DialogueType2::Voice, ..Dialogue::default() }).unwrap();
        }
        for (key, i) in [
            info("hello", "h1", "dark elf", "Vo\\d\\m\\Hlo_test.mp3"),
            info("attack", "a1", "", "Vo\\d\\m\\Atk_test.mp3"),
            info("idle", "i1", "dark elf", "Vo\\d\\m\\Idl_test.mp3"),
            info("flee", "f1", "", ""),
        ] {
            db.define(esm, key, i).unwrap();
        }
        for (boots, weight) in [("light_boots", 5.0), ("heavy_boots", 20.0)] {
            let data = ArmorData { armor_type: ArmorType::Boots, weight, armor_rating: 10, ..ArmorData::default() };
            db.define(esm, id(boots), Armor { id: boots.into(), data, ..Armor::default() }).unwrap();
        }
        for (npc, race, boots) in [("dunmer", "Dark Elf", "light_boots"), ("nord", "Nord", "heavy_boots")] {
            let mut n = Npc {
                id: npc.into(),
                race: race.into(),
                inventory: vec![(1, FixedString(boots.to_owned()))],
                data: NpcData { stats: Some(NpcStats { skills: [30; 27], ..NpcStats::default() }), ..NpcData::default() },
                ..Npc::default()
            };
            n.ai_data.hello = 30;
            db.define(esm, id(npc), n).unwrap();
        }
        Arc::new(db)
    }

    #[derive(Resource, Default)]
    struct Cues(Vec<BarkCue>);

    fn hear(mut cues: MessageReader<BarkCue>, mut out: ResMut<Cues>) {
        out.0.extend(cues.read().cloned());
    }

    fn app(db: &Arc<RecordDb>) -> App {
        let sounds = mw_audio::build(db, |raw| Some(raw.to_ascii_lowercase()));
        let mut app = App::new();
        // `MinimalPlugins` minus the frame counter and runner (`app.update()` drives it).
        app.add_plugins((TaskPoolPlugin::default(), TimePlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
            .add_plugins(SfAudioPlugin { bank: sounds.bank, playback: false, vfs: None })
            .insert_resource(AudioCues(sounds.cues))
            .add_plugins(VoicePlugin { db: Arc::clone(db) })
            .init_resource::<Cues>()
            .add_systems(Update, hear.after(sf_audio_bevy::AudioSystems));
        script_sound::duck_music(&mut app);
        // An eye 1.6 m above the floor the NPCs stand on.
        let eye = Transform::from_xyz(0.0, 1.6, 0.0);
        app.world_mut().spawn((SpatialListener::new(0.2), eye, GlobalTransform::from(eye)));
        app
    }

    /// A placed NPC with the walkers' greeting component (idle: no greeting yet).
    fn npc(app: &mut App, record: &str, at: Vec3) -> Entity {
        let character = Character::Record { kind: "npc".into(), id: id(record), state: CharacterState::default() };
        let placed = (Transform::from_translation(at), GlobalTransform::from_translation(at));
        app.world_mut().spawn((character, placed, Greeting::default())).id()
    }

    /// What the RPG host sends once it chose `topic`'s INFO `info` for `e`.
    fn say_line(app: &mut App, e: Entity, topic: &str, info: &str) {
        let response = mw_rpg::response_id(topic, info);
        let line = BarkLine {
            speaker: key(e, None),
            listener: PlayerId::HOST,
            concept: mw_rpg::voice_concept(topic),
            rule: response.clone(),
            line: LineRef { topic: id(topic), response },
            urgency: BarkUrgency::Greet,
            tick: DialogueTick(0),
            replies: None,
            recall: None,
        };
        app.world_mut().write_message(line);
    }

    fn voice_cues(app: &mut App) -> Vec<(RecordId, Bus)> {
        let events: Vec<AudioEvent> = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect();
        events.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, bus, .. } = e { Some((cue, bus)) } else { None }).collect()
    }

    fn cues(app: &mut App) -> Vec<(String, BarkUrgency)> {
        std::mem::take(&mut app.world_mut().resource_mut::<Cues>().0).into_iter().map(|c| (c.concept.as_str().to_owned(), c.urgency)).collect()
    }

    fn speaking(app: &App, e: Entity) -> bool {
        app.world().resource::<Director>().0.speaking(key(e, None))
    }

    fn voice_of(app: &mut App, e: Entity) -> Option<Entity> {
        app.world_mut().query::<(Entity, &CueInstance, &ChildOf)>().iter(app.world()).find(|(_, _, p)| p.parent() == e).map(|(v, ..)| v)
    }

    #[test]
    fn a_bark_line_plays_on_the_voice_bus_once_one_line_at_a_time() {
        let db = db();
        let mut app = app(&db);
        assert!(app.world().get_resource::<BarkPresenter>().is_some(), "the host knows lines are voiced");
        let quiet = npc(&mut app, "dunmer", Vec3::new(1.0, 0.0, 0.0));
        let near = npc(&mut app, "dunmer", Vec3::new(2.0, 0.0, 0.0));
        app.update();
        app.update();
        // Nothing of the voices' own but cues: no line, no voice.
        assert!(voice_cues(&mut app).is_empty() && app.world().get::<Speaking>(quiet).is_none());
        say_line(&mut app, near, "hello", "h1");
        app.update();
        assert_eq!(voice_cues(&mut app), vec![(id(HELLO), Bus::Voice)], "the Hello plays once");
        assert!(app.world().get::<Speaking>(near).is_some() && app.world().get::<LipSync>(near).is_some());
        // The line's voice is the speaker's child; speech ducks the music.
        let voice = voice_of(&mut app, near).expect("a voice under the speaker");
        for _ in 0..3 {
            app.update();
        }
        assert!(voice_cues(&mut app).is_empty(), "said once, not again");
        assert!(app.world().resource::<AudioMixer>().0.bus_gain(Bus::Music) < 0.5);
        // A second line while the first plays is dropped (one line per actor).
        say_line(&mut app, near, "attack", "a1");
        app.update();
        assert!(voice_cues(&mut app).is_empty());
        // The voice ends: the line ends, the next line plays.
        app.world_mut().despawn(voice);
        app.update();
        assert!(app.world().get::<Speaking>(near).is_none() && !speaking(&app, near));
        say_line(&mut app, near, "attack", "a1");
        app.update();
        assert_eq!(voice_cues(&mut app), vec![(id("voice/vo/d/m/atk_test.mp3"), Bus::Voice)]);
    }

    #[test]
    fn a_silent_line_plays_nothing_and_a_cut_stops_the_voice() {
        let db = db();
        let mut app = app(&db);
        let near = npc(&mut app, "dunmer", Vec3::new(2.0, 0.0, 0.0));
        app.update();
        say_line(&mut app, near, "flee", "f1");
        app.update();
        assert!(voice_cues(&mut app).is_empty() && !speaking(&app, near), "no sound: nothing plays");
        say_line(&mut app, near, "hello", "h1");
        app.update();
        assert!(speaking(&app, near) && voice_of(&mut app, near).is_some());
        app.world_mut().write_message(BarkCut { speaker: key(near, None) });
        app.update();
        app.update();
        assert!(voice_of(&mut app, near).is_none(), "the cut line's voice is gone");
        assert!(app.world().get::<Speaking>(near).is_none() && !speaking(&app, near));
    }

    #[test]
    fn idle_chatter_and_say_requests_go_out_as_bark_cues() {
        let db = db();
        let mut app = app(&db);
        // Chatter every frame, so only the greeting can keep it quiet.
        app.world_mut().resource_mut::<Director>().0.rules.idle_odds = 1.0e9;
        let near = npc(&mut app, "dunmer", Vec3::new(2.0, 0.0, 0.0));
        app.world_mut().get_mut::<Greeting>(near).unwrap().greet.state = GreetingState::InProgress;
        for _ in 0..5 {
            app.update();
        }
        assert!(cues(&mut app).is_empty(), "no idle cue while greeting");
        app.world_mut().get_mut::<Greeting>(near).unwrap().greet.state = GreetingState::Done;
        app.update();
        assert!(cues(&mut app).contains(&("bark.idle".to_owned(), BarkUrgency::Ambient)));
        app.world_mut().resource_mut::<Director>().0.rules.idle_odds = 0.0;
        app.world_mut().write_message(SayVoice { actor: near, topic: VoiceTopic::Attack });
        app.update();
        assert_eq!(cues(&mut app), [("bark.attack".to_owned(), BarkUrgency::Combat)]);
        assert!(voice_cues(&mut app).is_empty(), "a cue is not a line: the RPG host picks it");
    }

    #[test]
    fn a_despawned_speaker_frees_its_voice_slot() {
        let db = db();
        let mut app = app(&db);
        let near = npc(&mut app, "dunmer", Vec3::new(2.0, 0.0, 0.0));
        app.update();
        say_line(&mut app, near, "hello", "h1");
        app.update();
        assert!(speaking(&app, near));
        app.world_mut().entity_mut(near).despawn();
        app.update();
        assert!(!speaking(&app, near));
    }


    #[test]
    fn boots_set_the_footstep_class() {
        let db = db();
        let boots = Boots { rules: mw_actors::equip::EquipRules::from_db(&db), db: Arc::clone(&db) };
        assert_eq!(boots.of(&id("dunmer")), Footwear::Light);
        assert_eq!(boots.of(&id("nord")), Footwear::Heavy);
        assert_eq!(boots.of(&id("nobody")), Footwear::Bare);
    }
}

#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod clip_sounds_tests;
