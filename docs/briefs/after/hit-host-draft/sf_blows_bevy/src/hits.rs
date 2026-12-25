//! What a fight between bodies sounds like and shows, from the records `sf.combat.hit_feel` (`sound`, `vfx`) and `sf.combat.weapon_sound`.
//!
//! - **Rows** (`load_rows`, `Update`): the `sf.combat.hit_feel` records become the table of `Movesets::feel`, again after a saved file. A
//!   row that cannot be is one error in the log, the others count.
//! - **Swing** ([`play_swings`]): the `swing` of the weapon in hand, on whoever swings, as the blade starts to move
//!   ([`SwingCue`]). A miss is this alone.
//! - **Hit** ([`play_hit_sounds`]): the row of the struck material, then the weapon's `hit` on top, on the struck body.
//! - **Guarded**: only the row of the weapon the defender guards with, by its word; with none in hand the row [`GUARD`]. This does
//!   not touch `HitMaterial::guard`, which says the armour skill trained.
//! - **Particles** ([`show_hits`]): each `HitLanded` asks once for the effect its row names (`vfx`), at the contact, along attacker to
//!   defender. A guarded one meets the weapon in the defender's hand; bare hands: the body's material. Hit feel off changes nothing
//!   here; `fx.hits.enabled` off: nobody asks.
//!
//! Sounds of hits come with their cue (`combat.feel.enabled`). `combat.sound.enabled` off: nothing here plays.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::StaticSystemParam;
use bevy_log::{error, warn};
use sf_action::TagId;
use sf_action_bevy::ActionBody;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_combat::sounds::{WeaponSoundDef, WeaponSounds};
use sf_combat::{GuardResult, HitFeelRowDef, HitFeelTable};
use sf_combat_bevy::{BlowSounds, CombatData, CombatSystems, HitFeelCue, HitLanded, StruckMaterial, SwingCue};
use sf_fx::{EffectDef, FxPlace, FxRequest, NOTHING, PlayFx};
use sf_records::{RecordDb, RecordId};

use crate::{BlowRecords, HitsShow, WeaponWords, add_switch};

/// The material of a guard without a weapon in it.
pub const GUARD: TagId = TagId::of("guard");
/// The word of bare hands, and of a creature's own weapons.
pub const NONE: TagId = TagId::of("none");

/// The `sf.combat.weapon_sound` rows (`load_rows` keeps them).
#[derive(Resource, Default)]
pub struct WeaponRows(pub WeaponSounds);

/// Fixed tick, after `CombatSystems::Apply`: what follows a landed hit (its effect and sounds here, a game's own beside them). The set
/// runs only in a tick with a new hit or hit cue ([`wake_on_hits`]).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HitSystems;

/// [`HitSystems`] rests until something landed. The condition reads with cursors of its own in every tick, so its systems,
/// which keep theirs meanwhile, miss nothing. For whoever adds the fight, once the messages are there.
pub fn wake_on_hits(app: &mut App) {
    app.configure_sets(FixedUpdate, HitSystems.after(CombatSystems::Apply).run_if(on_message::<HitLanded>.or_eager(on_message::<HitFeelCue>)));
}

/// Sounds and effects of the blows between fighters, by the records `db`; without any only what others write to is there.
pub fn add<W: WeaponWords>(app: &mut App, db: Option<Arc<RecordDb>>) {
    app.add_message::<PlaySound>().init_resource::<WeaponRows>().init_resource::<BlowSounds>().add_message::<SwingCue>();
    let Some(db) = db else { return };
    add_switch(app);
    app.add_message::<FxRequest>()
        .insert_resource(BlowRecords(db))
        .add_systems(Update, load_rows.run_if(resource_changed::<BlowRecords>))
        .add_systems(
            FixedUpdate,
            (
                show_hits::<W>.in_set(HitSystems).run_if(|on: Res<HitsShow>| on.0),
                play_hit_sounds::<W>.in_set(HitSystems),
                play_swings::<W>.run_if(on_message::<SwingCue>),
            )
                .after(CombatSystems::Apply),
        );
}

/// The rows into the table, at the start and after a saved file (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn load_rows(records: Res<BlowRecords>, mut data: ResMut<CombatData>, mut weapons: ResMut<WeaponRows>) {
    let db: &RecordDb = &records.0;
    let mut table = HitFeelTable::default();
    table.tuning = data.movesets.feel.tuning;
    for (id, row) in db.iter::<HitFeelRowDef>() {
        if let Err(e) = table.add(row) {
            error!("{}: {e}; the row is left out", id.as_str());
        } else if let Some(vfx) = row.feel.vfx.as_deref().filter(|v| *v != NOTHING && db.get::<EffectDef>(&RecordId::new(v)).is_none()) {
            warn!("hit feel {}: no effect {vfx}; the hit shows nothing", id.as_str());
        }
    }
    data.movesets.feel = table;
    let mut rows = WeaponSounds::default();
    for (id, row) in db.iter::<WeaponSoundDef>() {
        if let Err(e) = rows.add(row) {
            error!("{}: {e}; the row is left out", id.as_str());
        }
    }
    weapons.0 = rows;
}

/// Each landed hit's particles (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn show_hits<W: WeaponWords>(
    mut hits: MessageReader<HitLanded>,
    records: Res<BlowRecords>,
    data: Res<CombatData>,
    struck: StruckMaterial,
    words: StaticSystemParam<W::Param>,
    bodies: Query<&ActionBody>,
    mut out: MessageWriter<FxRequest>,
) {
    for h in hits.read() {
        let guard = (h.guard != GuardResult::Unguarded).then(|| W::held(&words, h.defender)).flatten();
        let table = &data.movesets.feel;
        let feel = table.feel(h.feel, h.tier, guard.unwrap_or_else(|| struck.of(h)));
        let Some(effect) = feel.vfx.and_then(|v| table.vfx_name(v)).map(RecordId::new).filter(|id| records.0.get::<EffectDef>(id).is_some()) else { continue };
        let play = PlayFx::new(effect, FxPlace::World(h.point));
        let along = bodies.get_many([h.attacker, h.defender]).ok().and_then(|[a, d]| {
            let way = a.loco.position.delta_f32(d.loco.position);
            way.with_y(0.0).try_normalize()
        });
        out.write(PlayFx { dir: along.unwrap_or(play.dir), ..play }.into());
    }
}

fn play(out: &mut MessageWriter<PlaySound>, cues: &[String], on: Entity) {
    out.write_batch(cues.iter().map(|c| PlaySound { cue: RecordId::new(c), at: SoundAt::Entity(on) }));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn play_swings<W: WeaponWords>(mut swings: MessageReader<SwingCue>, rows: Res<WeaponRows>, words: StaticSystemParam<W::Param>, mut out: MessageWriter<PlaySound>) {
    for s in swings.read() {
        play(&mut out, rows.0.swing(W::held(&words, s.who).unwrap_or(NONE)), s.who);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn play_hit_sounds<W: WeaponWords>(
    mut cues: MessageReader<HitFeelCue>,
    (on, data, rows): (Res<BlowSounds>, Res<CombatData>, Res<WeaponRows>),
    words: StaticSystemParam<W::Param>,
    mut out: MessageWriter<PlaySound>,
) {
    if !on.0.on {
        cues.clear();
        return;
    }
    let table = &data.movesets.feel;
    for c in cues.read() {
        let guarded = c.guard != GuardResult::Unguarded;
        let material = if guarded { W::held(&words, c.defender).unwrap_or(GUARD) } else { c.material };
        if let Some(sound) = table.feel(c.class, c.tier, material).sound {
            play(&mut out, table.sound_names(sound), c.defender);
        }
        if !guarded {
            play(&mut out, rows.0.hit(W::held(&words, c.attacker).unwrap_or(NONE)), c.defender);
        }
    }
}
