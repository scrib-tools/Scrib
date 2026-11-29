//! The game's bash inputs (`IN37c3`; interaction-adapter.md "Bashing (IN37c)"): the shell
//! (`sf_interaction_bevy` `bash.rs`) queues and lands blows; this module fills its two host inputs.
//!
//! - **Rules** ([`BashSettings`] -> `InteractionBashRules`): every `mw.rules.interaction.bash*`
//!   tunable bound live, turned into the shell's rules by `mw_interaction::bash_rules` with GMST
//!   `fWeaponDamageMult` (the wear per force) whenever a tunable changes.
//! - **Blows** (`BashBlows`): each frame (`Update`, before `BashSystems::Press`) the host player's
//!   blow from its sheet's modified Strength, the `PlayerAvatar`'s `CharacterReadiness` and the
//!   loadout's `CarriedRight` weapon (`mw_interaction::blow`: a drawn unbroken melee weapon, else
//!   fists); when it differs from the last, `BashBlows` becomes a closure giving it to the host
//!   player and `None` to anyone else (NPC bashing is the AI lane's, later). The switch off gives
//!   `None` to everyone, so no blow runs.
//! - Known gap (adapter spec): nothing fills the player's `CarriedRight` yet (the held weapon is
//!   `mw_actors_bevy::held::EquippedHeld`), so a live bash is fists until an equip screen writes the slot.
//!
//! This crate sees the sheet, the loadout and the GMSTs; `mw_interaction_bevy` does not depend on it.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerCharacter};
use mw_interaction::{BashParams, BlowFacts, HeldWeapon, bash_rules, blow};
use mw_rpg::{MwSlot, item_health};
use mw_stats::{MwGmst, attr};
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;
use sf_interaction_bevy::sf_interaction::{Blow, UserKey};
use sf_interaction_bevy::{BashBlows, BashSystems, InteractionBashRules};
use sf_records::RecordDb;
use sf_rpg::CharacterRpg;
use sf_stats_bevy::Stats;
use tes3::esp::Weapon;

use crate::dialogue::Rpg;
use crate::stats::MwStats;

/// The host player's claim key (the shell's `PLAYER_USER`).
pub const PLAYER_USER: UserKey = UserKey::Player(HOST_KEY);

/// The bash tunables (`mw.rules.interaction.bash*`), bound live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BashSettings(pub BashParams);

type FloatDef = sf_tunables_bevy::Def<f32>;
/// The [`BashParams`] field a float tunable sets.
type FieldOf = fn(&mut BashParams) -> &mut f32;

/// Registers the bash inputs (host; the app calls it beside the breakables' hook).
pub fn add(app: &mut App) {
    bind_settings(app);
    app.add_systems(
        Update,
        (sync_rules.run_if(resource_changed::<BashSettings>), refresh_blow).chain().before(BashSystems::Press),
    );
}

/// Binds every `mw.rules.interaction.bash*` tunable to [`BashSettings`].
fn bind_settings(app: &mut App) {
    use mw_interaction::tunables as t;
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<BashSettings>();
    let _ = app.add_tunable(&t::BASH).bind_resource(|s: &mut BashSettings, v| s.0.enabled = v);
    let floats: [(&FloatDef, FieldOf); 9] = [
        (&t::BASH_BLUNT, |p| &mut p.blunt),
        (&t::BASH_BLADE, |p| &mut p.blade),
        (&t::BASH_HAND, |p| &mut p.hand),
        (&t::BASH_THRESHOLD_METAL, |p| &mut p.threshold_metal),
        (&t::BASH_THRESHOLD_STONE, |p| &mut p.threshold_stone),
        (&t::BASH_SELF_PER_FORCE, |p| &mut p.self_per_force),
        (&t::BASH_CONTENTS_RISK_PER_FORCE, |p| &mut p.contents_risk_per_force),
        (&t::BASH_CONTENTS_RISK_MAX, |p| &mut p.contents_risk_max),
        (&t::BASH_FIST_FORCE, |p| &mut p.fist_force),
    ];
    for (def, field) in floats {
        let _ = app.add_tunable(def).bind_resource(move |s: &mut BashSettings, v| *field(&mut s.0) = v);
    }
}

/// The GMSTs: the content's snapshot, vanilla without stats.
fn gmst(stats: Option<&MwStats>) -> MwGmst {
    stats.map_or_else(MwGmst::vanilla, |s| s.gmst.clone())
}

/// The shell's rules from the live settings (module docs, "Rules").
fn sync_rules(settings: Res<BashSettings>, stats: Option<Res<MwStats>>, rules: Option<ResMut<InteractionBashRules>>) {
    let Some(mut rules) = rules else { return };
    let fresh = bash_rules(&settings.0, gmst(stats.as_deref()).weapon_damage_mult);
    if rules.0 != fresh {
        rules.0 = fresh;
    }
}

/// The right hand's melee facts of `pc` (`None`: empty, or not a `WEAP` record).
#[must_use]
pub fn held_weapon(pc: &CharacterRpg, db: &RecordDb) -> Option<HeldWeapon> {
    let stack = pc.loadout.inventory().get(pc.loadout.slot(MwSlot::CarriedRight.id())?)?;
    let w = db.get::<Weapon>(&stack.item)?;
    let d = &w.data;
    let max_condition = i32::from(d.health);
    Some(HeldWeapon {
        kind: d.weapon_type,
        best_max: f32::from(d.chop_max.max(d.slash_max).max(d.thrust_max)),
        condition: item_health(&stack.attrs, max_condition),
        max_condition,
    })
}

/// The host player's blow now (`None`: bashing off, or no player sheet).
fn player_blow(world_facts: &PlayerFacts<'_>, settings: &BashParams) -> Option<Blow> {
    if !settings.enabled {
        return None;
    }
    let stats = world_facts.stats?;
    let sheet = world_facts.sheet?;
    let strength = sheet.view(&stats.table.table).modified(stats.table.idx.attributes[attr::STRENGTH]);
    let g = &stats.gmst;
    let weapon = world_facts.rpg.and_then(|r| held_weapon(&r.state.pc, &stats.db));
    let facts = BlowFacts {
        strength,
        drawn: world_facts.drawn,
        weapon,
        str_base: g.damage_strength_base,
        str_mult: g.damage_strength_mult,
    };
    Some(blow(&facts, settings))
}

/// What [`player_blow`] reads.
struct PlayerFacts<'a> {
    stats: Option<&'a MwStats>,
    sheet: Option<&'a Stats>,
    rpg: Option<&'a Rpg>,
    drawn: bool,
}

/// The blow [`refresh_blow`] last wrote (`written`: false until its first run).
#[derive(Default)]
struct LastBlow {
    written: bool,
    blow: Option<Blow>,
}

/// The frame's host blow into `BashBlows` when it changed (module docs, "Blows").
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn refresh_blow(
    settings: Res<BashSettings>,
    stats: Option<Res<MwStats>>,
    rpg: Option<Res<Rpg>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    avatar: Query<&CharacterReadiness, With<PlayerAvatar>>,
    blows: Option<ResMut<BashBlows>>,
    mut last: Local<LastBlow>,
) {
    let Some(mut blows) = blows else { return };
    let facts = PlayerFacts {
        stats: stats.as_deref(),
        sheet: sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s),
        rpg: rpg.as_deref(),
        drawn: avatar.iter().any(|r| r.0 == Readiness::Drawn),
    };
    let now = player_blow(&facts, &settings.0);
    if last.written && last.blow == now {
        return;
    }
    *last = LastBlow { written: true, blow: now };
    blows.0 = Box::new(move |user| if user == PLAYER_USER { now } else { None });
}
