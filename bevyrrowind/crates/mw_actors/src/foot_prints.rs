//! Which print a character's feet leave in snow and ash (records `mw.foot.print`, [`mw_world::foot_prints`]). The first rule that
//! is there counts: what it wears on its feet (`item.<id>`, then `item`), else its race (`race.<id>`, then `race`); for a creature
//! `creature.<id>`, then its model (`mesh.<file name>`, which its kin share). No rule: only the plain oval.

use mw_world::foot_prints::PrintRule;
use sf_character::CharacterState;
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Creature, Npc};

use crate::equip::{EquipRules, worn_boots};
use crate::{LEVELED_CREATURE_KIND, leveled_pick};

/// The rule for the feet of the character `kind`:`id` in `state`.
pub fn rule_of<'a>(db: &'a RecordDb, rules: &EquipRules, kind: &str, id: &RecordId, state: &CharacterState) -> Option<&'a PrintRule> {
    let rule = |name: String| db.get::<PrintRule>(&RecordId::new(&name));
    if kind.eq_ignore_ascii_case(LEVELED_CREATURE_KIND) {
        let (kind, id) = leveled_pick(db, id)?;
        return rule_of(db, rules, kind, &id, state);
    }
    if let Some(creature) = db.get::<Creature>(id) {
        return rule(format!("creature.{}", id.as_str())).or_else(|| rule(format!("mesh.{}", stem(&creature.mesh))));
    }
    if let Some(worn) = worn_boots(db, rules, id, state.worn.as_deref()) {
        return rule(format!("item.{}", worn.id())).or_else(|| rule("item".to_owned()));
    }
    let race = match &state.person {
        Some(person) => person.race.as_str().to_owned(),
        None => db.get::<Npc>(id)?.race.to_string(),
    };
    rule(format!("race.{race}")).or_else(|| rule("race".to_owned()))
}

/// The file name of a model without its folders and ending.
fn stem(mesh: &str) -> &str {
    let file = mesh.rsplit(['/', '\\']).next().unwrap_or(mesh);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

#[cfg(test)]
#[path = "foot_prints_tests.rs"]
mod tests;
