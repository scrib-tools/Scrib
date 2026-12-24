//! What a fight sounds like (superfargoth `docs/specs/combat-hit-feel.md` "Sounds"), from the records of `base/records/hit_feel.ron`
//! (`sound`) and `blow_sounds.ron`. Presentation: it plays (`PlaySound`), nothing reads it back, and no view is asked.
//!
//! - **Swing** ([`play_swings`]): the `swing` of the weapon in hand, on whoever swings, as the blade starts to move
//!   ([`SwingCue`]). A miss is this alone.
//! - **Hit** ([`play_hit_sounds`]): the row of the struck material, then the weapon's `hit` on top, on the struck body.
//! - **Guarded**: only the row of the weapon the defender guards with, by its type's word; with none in hand the row [`GUARD`]. This does
//!   not touch `HitMaterial::guard`, which says the armour skill trained.
//!
//! Hits come with their cue (`combat.feel.enabled`). `combat.sound.enabled` off: nothing here plays.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_action::TagId;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_character_bevy::HeldProps;
use sf_combat::GuardResult;
use sf_combat::sounds::WeaponSounds;
use sf_combat_bevy::{BlowSounds, CombatData, CombatSystems, HitFeelCue, SwingCue};
use sf_records::RecordId;

use crate::hit_feel::{HitFeelRecords, HitSystems, held_word};
use crate::npc_fighters::Dressed;

/// The material of a guard without a weapon in it.
const GUARD: TagId = TagId::of("guard");
/// The word of bare hands, and of a creature's own weapons.
const NONE: &str = "none";

/// The `sf.combat.weapon_sound` rows (`hit_feel::load_rows` keeps them).
#[derive(Resource, Default)]
pub(crate) struct WeaponRows(pub WeaponSounds);

pub(crate) fn add(app: &mut App, records: bool) {
    app.add_message::<PlaySound>().init_resource::<WeaponRows>().init_resource::<BlowSounds>().add_message::<SwingCue>();
    if records {
        app.add_systems(FixedUpdate, play_hit_sounds.in_set(HitSystems).after(CombatSystems::Apply))
            .add_systems(FixedUpdate, play_swings.after(CombatSystems::Apply).run_if(on_message::<SwingCue>));
    }
}

fn play(out: &mut MessageWriter<PlaySound>, cues: &[String], on: Entity) {
    out.write_batch(cues.iter().map(|c| PlaySound { cue: RecordId::new(c), at: SoundAt::Entity(on) }));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn play_swings(
    mut swings: MessageReader<SwingCue>,
    (records, live): (Res<HitFeelRecords>, Option<Res<LiveRecords>>),
    rows: Res<WeaponRows>,
    (dressed, shown): (Dressed, Query<&HeldProps>),
    mut out: MessageWriter<PlaySound>,
) {
    let db = live.as_ref().map_or(&records.db, |l| &l.0);
    for s in swings.read() {
        let weapon = held_word(db, &dressed, &shown, s.who).unwrap_or(NONE);
        play(&mut out, rows.0.swing(TagId::of(weapon)), s.who);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn play_hit_sounds(
    mut cues: MessageReader<HitFeelCue>,
    (records, live): (Res<HitFeelRecords>, Option<Res<LiveRecords>>),
    (on, data, rows): (Res<BlowSounds>, Res<CombatData>, Res<WeaponRows>),
    (dressed, shown): (Dressed, Query<&HeldProps>),
    mut out: MessageWriter<PlaySound>,
) {
    if !on.0.on {
        cues.clear();
        return;
    }
    let db = live.as_ref().map_or(&records.db, |l| &l.0);
    let table = &data.movesets.feel;
    for c in cues.read() {
        let guarded = c.guard != GuardResult::Unguarded;
        let material = if guarded { held_word(db, &dressed, &shown, c.defender).map_or(GUARD, TagId::of) } else { c.material };
        if let Some(sound) = table.feel(c.class, c.tier, material).sound {
            play(&mut out, table.sound_names(sound), c.defender);
        }
        if !guarded {
            let weapon = held_word(db, &dressed, &shown, c.attacker).unwrap_or(NONE);
            play(&mut out, rows.0.hit(TagId::of(weapon)), c.defender);
        }
    }
}

#[cfg(test)]
#[path = "tests_blow_sounds.rs"]
mod tests;
