//! A class of one's own (`docs/specs/chargen-classic.md`): a `CLAS` record made in play ([`crate::created`]), so whoever
//! reads classes reads it, and the save holds it in `sf/records`, which loads before the player it belongs to.
//!
//! - **While creating** it is no record: the pick is [`DRAFT`], and what needs the record reads a copy of the stats with it
//!   in ([`with_class`]).
//! - **When the character is taken** ([`become_new`]) the record is made and the character names it. In a new game that is
//!   after the baseline, which empties the list of made records.
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/charactercreation.cpp`
//! `CharacterCreation::selectCreatedClass`: playable, no services.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_rpg::chargen::FormValues;
use sf_ui_bevy::{Toasts, UiLocalizer};
use tes3::esp::{AttributeId, Class, ClassData, ClassFlags, SkillId, Specialization};

use crate::chargen::PlayerIdentity;
use crate::stats::MwStats;

/// The id a class has until its record is made: in the picks, never in a save.
pub const DRAFT: &str = "draft:class";

/// The kind of a class ([`crate::created::get_or_create`]) and its word in the id.
const CLASS: (&str, &str) = ("CLAS", "class");

/// The class a form's values say: its fields `name`, `specialization`, `attributes`, `major`, `minor` and `description`; others are
/// nobody's. Playable, no services.
pub fn class_of(values: &FormValues) -> Result<Class, String> {
    let class = |i: usize| SKILLS[i];
    let [major1, major2, major3, major4, major5] = indices(values, "major", &mw_stats::SKILLS)?.map(class);
    let [minor1, minor2, minor3, minor4, minor5] = indices(values, "minor", &mw_stats::SKILLS)?.map(class);
    let [attribute1, attribute2] = indices(values, "attributes", &mw_stats::ATTRIBUTES)?.map(|i| ATTRIBUTES[i]);
    let [specialization] = indices(values, "specialization", &mw_stats::SPECIALIZATIONS)?.map(|i| SPECIALIZATIONS[i]);
    let data = ClassData {
        attribute1,
        attribute2,
        specialization,
        major1,
        major2,
        major3,
        major4,
        major5,
        minor1,
        minor2,
        minor3,
        minor4,
        minor5,
        flags: ClassFlags::PLAYABLE,
        ..ClassData::default()
    };
    let said = |field| values.one(field).unwrap_or_default().trim().to_owned();
    Ok(Class { name: said("name"), description: said("description"), data, ..Class::default() })
}

/// The places in `ids` of the `N` values of `field`.
fn indices<const N: usize>(values: &FormValues, field: &str, ids: &[&str]) -> Result<[usize; N], String> {
    let place = |v: &String| ids.iter().position(|id| id.eq_ignore_ascii_case(v)).ok_or_else(|| format!("{v:?} is no value of {field:?}"));
    let places = values.all(field).iter().map(place).collect::<Result<Vec<_>, _>>()?;
    places.try_into().map_err(|p: Vec<_>| format!("{field:?} has {} values, a class {N}", p.len()))
}

/// The records' names for [`mw_stats::SKILLS`], [`mw_stats::ATTRIBUTES`] and [`mw_stats::SPECIALIZATIONS`], in their order.
const SKILLS: [SkillId; 27] = {
    use SkillId as S;
    [
        S::Block, S::Armorer, S::MediumArmor, S::HeavyArmor, S::BluntWeapon, S::LongBlade, S::Axe, S::Spear, S::Athletics,
        S::Enchant, S::Destruction, S::Alteration, S::Illusion, S::Conjuration, S::Mysticism, S::Restoration, S::Alchemy, S::Unarmored,
        S::Security, S::Sneak, S::Acrobatics, S::LightArmor, S::ShortBlade, S::Marksman, S::Mercantile, S::Speechcraft, S::HandToHand,
    ]
};
const ATTRIBUTES: [AttributeId; 8] = {
    use AttributeId as A;
    [A::Strength, A::Intelligence, A::Willpower, A::Agility, A::Speed, A::Endurance, A::Personality, A::Luck]
};
const SPECIALIZATIONS: [Specialization; 3] = [Specialization::Combat, Specialization::Magic, Specialization::Stealth];

/// `stats` with `class` as the record [`DRAFT`]. Nobody else sees it.
#[must_use]
pub fn with_class(stats: &MwStats, class: &Class) -> MwStats {
    let mut db = RecordDb::over(stats.db.clone());
    let content: Vec<SourceId> = (0u32..).zip(stats.db.sources()).map(|(n, _)| SourceId(n)).collect();
    let source = db.add_source("draft", &content);
    if let Err(e) = db.define(source, RecordId::new(DRAFT), Class { id: DRAFT.into(), ..class.clone() }) {
        bevy_log::warn!("chargen: a class of one's own can't be shown: {e}");
        return stats.clone();
    }
    MwStats { db: Arc::new(db), ..stats.clone() }
}

/// The living player `key` becomes the new character `identity` ([`crate::stats::apply_identity`]); where it names
/// [`DRAFT`], `made` is the class and becomes a record first; when it cannot, the player is told.
pub fn become_new(world: &mut World, key: sf_rpg::PlayerKey, mut identity: PlayerIdentity, made: Option<&Class>) -> Result<(), String> {
    if let Some(class) = made.filter(|_| identity.class == RecordId::new(DRAFT)) {
        let made = crate::created::get_or_create(world, CLASS.0, CLASS.1, class);
        if made.is_err() {
            let words = crate::chargen_screen::tr(world.get_resource::<UiLocalizer>().map(|l| &l.0), "chargen-class-lost");
            if let Some(mut toasts) = world.get_resource_mut::<Toasts>() {
                toasts.push(words);
            }
        }
        identity.class = made.map_err(|e| e.to_string())?;
    }
    crate::stats::apply_identity(world, key, identity)
}
