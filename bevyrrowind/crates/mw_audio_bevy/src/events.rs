//! What locks, traps, chests and raised skills sound like (superfargoth `docs/specs/event-sounds.md`): the game's messages looked up in
//! the `sf.audio.event` records, again when a dev build reloads them. `audio.event.enabled` (off): nothing of it is heard.
//!
//! The words of an event are this file's, one per message and outcome ([`outcome_word`]); those of a thing are its record's id, then
//! its kind (`mw_audio::thing_word`). A sound plays where the thing stands.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_transform::components::GlobalTransform;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_rpg_bevy::inventory::ContainerOpened;
use sf_audio::{EVENT_ENABLED, EventSounds};
use sf_audio_bevy::{AudioBank, AudioCues, AudioSystems, PlaySound, SoundAt};
use sf_crime::{LockOutcome, REASON_LOCKED};
use sf_crime_bevy::LockAttempted;
use sf_interaction_bevy::UseRefused;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_records::{RecordDb, RecordId};
use sf_script_bevy::ScriptPlacements;
use sf_stats_bevy::StatMessage;
use sf_stats_bevy::sf_stats::{IncreaseSource, StatEvent, StatOwner};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;

/// The records and whether they are heard.
#[derive(Resource, Clone)]
pub(crate) struct EventAudio {
    pub on: bool,
    pub sounds: EventSounds,
    pub db: Arc<RecordDb>,
}

pub(super) fn add(app: &mut App, db: &Arc<RecordDb>) {
    let sounds = load(db, app.world().resource::<AudioCues>(), app.world().resource::<AudioBank>());
    app.insert_resource(EventAudio { on: EVENT_ENABLED.default_value(), sounds, db: Arc::clone(db) });
    let _ = app.add_tunable(&EVENT_ENABLED).bind_resource(|s: &mut EventAudio, v| s.on = v);
    app.add_message::<UseRefused>()
        .add_message::<LockAttempted>()
        .add_message::<ContainerOpened>()
        .add_message::<StatMessage>()
        .add_systems(Update, reload.run_if(resource_exists_and_changed::<LiveRecords>).before(things).before(raises))
        .add_systems(Update, (things, raises).run_if(|a: Res<EventAudio>| a.on).before(AudioSystems));
}

fn load(db: &RecordDb, cues: &AudioCues, bank: &AudioBank) -> EventSounds {
    let sounds = EventSounds::load(db);
    let missing: Vec<&str> =
        sounds.all().into_iter().filter(|c| !cues.0.groups.contains_key(*c) && !bank.0.0.contains_key(*c)).map(RecordId::as_str).collect();
    if !missing.is_empty() {
        warn!("audio: sf.audio.event names sounds that are not there: {}", missing.join(", "));
    }
    sounds
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn reload(live: Res<LiveRecords>, cues: Res<AudioCues>, bank: Res<AudioBank>, mut events: ResMut<EventAudio>) {
    events.sounds = load(&live.0, &cues, &bank);
}

/// The event of an attempt at a lock or a trap; none: nothing happened that is heard.
const fn outcome_word(outcome: LockOutcome) -> Option<&'static str> {
    Some(match outcome {
        LockOutcome::Unlocked => "lock.opened", // content: code (event word)
        LockOutcome::Failed => "lock.failed", // content: code (event word)
        LockOutcome::ToolBroken => "lock.tool_broken", // content: code (event word)
        LockOutcome::Impossible => "lock.impossible", // content: code (event word)
        LockOutcome::Jammed => "lock.jammed", // content: code (event word)
        LockOutcome::Forced => "lock.forced", // content: code (event word)
        LockOutcome::Damaged { .. } => "lock.struck", // content: code (event word)
        LockOutcome::Disarmed => "trap.disarmed", // content: code (event word)
        LockOutcome::TrapSprung => "trap.sprung", // content: code (event word)
        LockOutcome::Busy => return None,
    })
}

/// A locked thing refuses, a lock or a trap is tried, a container opens: heard where the thing stands.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn things(
    (mut refused, mut attempted, mut opened): (MessageReader<UseRefused>, MessageReader<LockAttempted>, MessageReader<ContainerOpened>),
    audio: Res<EventAudio>,
    placements: Option<Res<ScriptPlacements>>,
    cams: Query<&GlobalTransform, With<mw_doors_bevy::DoorUser>>,
    mut play: MessageWriter<PlaySound>,
) {
    let locked = refused.read().filter(|r| r.reason == TagId::of(REASON_LOCKED)).map(|r| ("locked", PlacementId(r.activation.target.0))); // content: code (event word)
    let tried = attempted.read().filter_map(|a| Some((outcome_word(a.outcome)?, a.object)));
    let shown = opened.read().map(|o| ("opened", o.target)); // content: code (event word)
    for (event, thing) in locked.chain(tried).chain(shown).collect::<Vec<_>>() {
        let Some(placements) = &placements else { continue };
        let Some(record) = placements.get(sf_script::Handle(thing.0)).map(|p| RecordId::new(&p.record)) else { continue };
        let words = [Some(record.as_str()), mw_audio::door_opens_with(&audio.db, &record), mw_audio::thing_word(&audio.db, &record)];
        let words: Vec<&str> = words.into_iter().flatten().collect();
        let Some(cue) = audio.sounds.cue(event, &words) else { continue };
        let Some(at) = cams.single().ok().and_then(|cam| crate::point_of(placements, cam, thing)) else { continue };
        info!("audio: {event} on {record}");
        play.write(PlaySound { cue: cue.clone(), at: SoundAt::Point(at) });
    }
}

/// A skill of the player went up; several at once are heard once.
pub(crate) fn raises(mut events: MessageReader<StatMessage>, audio: Res<EventAudio>, mut play: MessageWriter<PlaySound>) {
    let raised = |e: &StatMessage| matches!(e.0, StatEvent::SkillRaised { owner: StatOwner::Player(_), source, .. } if source != IncreaseSource::Penalty);
    let any = events.read().filter(|e| raised(e)).count() > 0;
    // content: code (event word)
    if let Some(cue) = audio.sounds.cue("skill.raised", &[]).filter(|_| any) {
        play.write(PlaySound { cue: cue.clone(), at: SoundAt::Listener });
    }
}
