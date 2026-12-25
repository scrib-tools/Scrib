//! Who the player is (`superfargoth/docs/specs/character-creation.md`): the host side of the framework's
//! flow (`sf_rpg::chargen`) over Morrowind's records. It answers the providers `name`, `race`, `sex`, `head`, `hair`,
//! `class` and `birthsign`; the sheet is built by `stats` ([`crate::stats::apply_identity`], the new player's path).

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_actors::Look;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerCharacter};
use serde::{Deserialize, Serialize};
use sf_character::{Person, ShapeWeights};
use sf_character_bevy::Character;
use sf_records::{RecordDb, RecordId};
use sf_rpg::Attrs;
use sf_rpg::chargen::{ChargenChoices, ChargenFlow, ChargenShow, ItemGrant, item_grants};
use sf_stats_bevy::{StatTableRes, Stats};
use tes3::esp::{Birthsign, Class, Race};

/// The flow a new game runs (`base/records/chargen.ron`).
pub const NEW_GAME_FLOW: &str = "new_game";

/// Chargen's picks, saved with the character. Absent: the `player` record (no flow, or a save from before
/// identities).
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerIdentity {
    pub name: String,
    pub race: RecordId,
    pub female: bool,
    pub class: RecordId,
    pub birthsign: Option<RecordId>,
    /// The head and hair picked. `None` (a save from before they were asked), or one this game does not have for the race
    /// and sex: the first there is ([`mw_actors::person`]); the pick stays here, so a mod that comes back brings it back.
    pub head: Option<RecordId>,
    pub hair: Option<RecordId>,
    /// The shape of body and face by name (`superfargoth/docs/specs/human-creator.md`), beside the head and hair: those are what is
    /// worn when no body with such shapes is there.
    pub shape: ShapeWeights,
}

/// Nobody: names no record, so the sheet is the `player` record's.
impl Default for PlayerIdentity {
    fn default() -> Self {
        Self { name: String::new(), race: RecordId::new(""), female: false, class: RecordId::new(""), birthsign: None, head: None, hair: None, shape: ShapeWeights::default() }
    }
}

impl PlayerIdentity {
    /// The body of this character; `None` without their race's record.
    pub(crate) fn person(&self, db: &RecordDb) -> Option<Person> {
        db.get::<Race>(&self.race)?;
        let person = mw_actors::person(db, &self.race, self.female, self.head.as_ref(), self.hair.as_ref());
        Some(Person { shape: self.shape.clone(), ..person })
    }

    /// A head and hair the race and sex have: the picked ones, else the first.
    fn fit_looks(&mut self, db: &RecordDb) {
        if let Some(person) = self.person(db) {
            (self.head, self.hair) = (person.head, person.hair);
        }
    }
}

/// The look the host's provider `name` asks for.
pub(crate) fn look_of(provider: &str) -> Option<Look> {
    match provider {
        "head" => Some(Look::Head),
        "hair" => Some(Look::Hair),
        _ => None,
    }
}

/// Every record `identity` names is there.
pub fn validate(db: &RecordDb, identity: &PlayerIdentity) -> Result<(), String> {
    if db.get::<Race>(&identity.race).is_none() {
        return Err(format!("no race {:?}", identity.race.as_str()));
    }
    if db.get::<Class>(&identity.class).is_none() {
        return Err(format!("no class {:?}", identity.class.as_str()));
    }
    match &identity.birthsign {
        Some(b) if db.get::<Birthsign>(b).is_none() => Err(format!("no birthsign {:?}", b.as_str())),
        _ => Ok(()),
    }
}

/// The character `choices` describe: nothing required missing, every record there.
pub fn identity_of(db: &RecordDb, flow: &ChargenFlow, choices: &ChargenChoices) -> Result<PlayerIdentity, String> {
    let missing = choices.missing(flow);
    if !missing.is_empty() {
        return Err(format!("nothing picked for {}", missing.join(", ")));
    }
    let pick = |provider| choices.of_host(flow, provider).ok_or_else(|| format!("the flow gives no {provider}"));
    let female = match pick("sex")? {
        "female" => true, // content: code (the sex provider's two answers)
        "male" => false,
        other => return Err(format!("sex {other:?}: want male or female")),
    };
    let mut identity = PlayerIdentity {
        name: pick("name")?.to_owned(),
        race: RecordId::new(pick("race")?),
        female,
        class: RecordId::new(pick("class")?),
        birthsign: choices.of_host(flow, "birthsign").map(RecordId::new),
        head: choices.of_host(flow, "head").map(RecordId::new),
        hair: choices.of_host(flow, "hair").map(RecordId::new),
        shape: ShapeWeights::default(),
    };
    validate(db, &identity)?;
    identity.fit_looks(db);
    Ok(identity)
}

/// The flow's defaults as a character. `None`, warned: no flow, or a default that doesn't resolve.
pub fn quick_start(db: &RecordDb) -> Option<PlayerIdentity> {
    let Some(flow) = db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)) else {
        warn!("chargen: no {NEW_GAME_FLOW:?} flow record: the `player` record's start");
        return None;
    };
    identity_of(db, flow, &ChargenChoices::defaults(flow))
        .map_err(|e| warn!("chargen: the quick start doesn't resolve ({e}): the `player` record's start"))
        .ok()
}

/// Gives the living player what the flow's `grants` say (once per new game, after the sheet is built).
pub fn give_start(world: &mut World) {
    let Some(db) = world.get_resource::<crate::stats::MwStats>().map(|s| s.db.clone()) else { return };
    let Some(flow) = db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)) else { return };
    let Some(table) = world.get_resource::<StatTableRes>().map(|t| t.0.clone()) else { return };
    let mut players = world.query::<(&PlayerCharacter, &Stats)>();
    let Some((_, sheet)) = players.iter(world).find(|(p, _)| p.key == HOST_KEY) else { return };
    let view = sheet.view(&table);
    let items = item_grants(&flow.grants, &|key| table.find(key).map(|i| view.base(i)));
    let Some(mut rpg) = world.get_resource_mut::<crate::dialogue::Rpg>() else { return };
    let rules = mw_rpg::MwEquipRules::from_records(&db);
    let loadout = &mut rpg.state.pc.loadout;
    for ItemGrant { id, count, wear } in items {
        let item = RecordId::new(&id);
        if rules.kind(&item).is_none() && wear {
            warn!("chargen: the start grant {id:?} is no record that can be worn");
            continue;
        }
        match loadout.add(item, count, Attrs::new()) {
            Ok(stack) if wear => match rules.equip(loadout, stack) {
                Ok(_) => info!("chargen: starts with {id:?}, equipped"),
                Err(e) => warn!("chargen: the start grant {id:?} is only in the bag: {e:?}"),
            },
            Ok(_) => info!("chargen: starts with {count} {id:?}"),
            Err(e) => warn!("chargen: the start grant {id:?} was not given: {e:?}"),
        }
    }
}

/// The avatar's body and what the people know of the player (race, class, sex, name in dialogue) follow
/// [`PlayerIdentity`]; without one (or without its race's record), both are the `player` record's. Written only when
/// they differ. An open creation screen shows its picks on a figure of its own ([`crate::chargen_figure`]).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn show_identity(
    identity: Option<Res<PlayerIdentity>>,
    stats: Option<Res<crate::stats::MwStats>>,
    rpg: Option<ResMut<crate::dialogue::Rpg>>,
    mut avatars: Query<&mut Character, With<PlayerAvatar>>,
    mut shown: Local<Option<PlayerIdentity>>,
) {
    let Some(stats) = stats else { return };
    let changed = identity.as_deref() != shown.as_ref();
    if changed {
        *shown = identity.as_deref().cloned();
        if let Some(i) = &*shown {
            warn_gone(i, i.person(&stats.db).as_ref());
        }
    }
    if let Some(mut rpg) = rpg
        && (changed || rpg.is_added())
    {
        rpg.set_player_identity(shown.as_ref());
    }
    for mut character in &mut avatars {
        if !changed && !character.is_added() {
            continue;
        }
        let person = shown.as_ref().and_then(|i| i.person(&stats.db));
        let differs = matches!(&*character, Character::Record { state, .. } if state.person != person);
        if differs && let Character::Record { state, .. } = &mut *character {
            state.person = person;
        }
    }
}

/// Says which picks this game's records do not have (a mod that went away).
fn warn_gone(i: &PlayerIdentity, person: Option<&Person>) {
    let Some(p) = person else {
        warn!("chargen: no race {:?}: the body of the `player` record", i.race);
        return;
    };
    for (what, picked, got) in [("head", &i.head, &p.head), ("hair", &i.hair, &p.hair)] {
        if picked.is_some() && picked != got {
            warn!("chargen: no {what} {picked:?} for this race and sex: {got:?} instead");
        }
    }
    if p.head.is_none() {
        warn!("chargen: the race {:?} has no head part at all", i.race);
    }
}

/// The console's `chargen`: who the player is, `screen` (the creation screen over this character, as `tabs` or `windows`), or (`<field> <value>`)
/// one pick changed and applied.
pub fn console(world: &mut World, line: &str) -> Result<String, String> {
    let current = world.get_resource::<PlayerIdentity>().cloned();
    let line = line.trim();
    if line.is_empty() {
        return Ok(current.map_or_else(|| "no identity: the `player` record".to_owned(), |i| describe(&i)));
    }
    let show = match line {
        "screen" => Some(None),
        "screen tabs" => Some(Some(ChargenShow::Tabs)),
        "screen windows" => Some(Some(ChargenShow::Windows)),
        _ => None,
    };
    if let Some(show) = show {
        world.write_message(crate::chargen_screen::OpenChargen { new_game: false, show });
        return Ok("the creation screen, over the player as they are".to_owned());
    }
    let (field, value) = line.split_once(char::is_whitespace).ok_or(USAGE)?;
    let value = value.trim().trim_matches('"');
    let db = world.get_resource::<crate::stats::MwStats>().ok_or("no stats in this run")?.db.clone();
    let mut identity = current.or_else(|| quick_start(&db)).ok_or("no identity to change (no flow)")?;
    match field {
        "name" => value.clone_into(&mut identity.name),
        "race" => identity.race = RecordId::new(value),
        "sex" if value == "female" || value == "male" => identity.female = value == "female",
        "head" | "hair" => {
            let ids = look_of(field).map(|look| mw_actors::looks(&db, &identity.race, identity.female, look)).unwrap_or_default();
            let id = RecordId::new(value);
            if !ids.contains(&id) {
                let ids: Vec<&str> = ids.iter().map(RecordId::as_str).collect();
                return Err(format!("no {field} {value:?} for this race and sex; there are: {}", ids.join(", ")));
            }
            *(if field == "head" { &mut identity.head } else { &mut identity.hair }) = Some(id);
        }
        "shape" if value == "none" => identity.shape = ShapeWeights::default(),
        "shape" => {
            let (name, weight) = value.rsplit_once(char::is_whitespace).ok_or(USAGE)?;
            let weight = weight.parse::<f32>().ok().filter(|w| w.is_finite()).ok_or_else(|| format!("{weight:?} is no number"))?;
            identity.shape.set(name.trim(), weight);
        }
        "class" => identity.class = RecordId::new(value),
        "birthsign" => identity.birthsign = Some(RecordId::new(value)),
        _ => return Err(USAGE.into()),
    }
    identity.fit_looks(&db);
    let text = describe(&identity);
    crate::stats::apply_identity(world, HOST_KEY, identity)?;
    Ok(text)
}

const USAGE: &str = "usage: chargen [screen [tabs|windows] | name|race|sex|head|hair|class|birthsign <value> | shape none|<name> <number>]";

pub(crate) fn describe(i: &PlayerIdentity) -> String {
    let sex = if i.female { "female" } else { "male" };
    let or_none = |id: &Option<RecordId>| id.as_ref().map_or_else(|| "none".to_owned(), |id| id.as_str().to_owned());
    let (sign, head, hair) = (or_none(&i.birthsign), or_none(&i.head), or_none(&i.hair));
    let shape = i.shape.0.iter().fold(String::new(), |all, (name, w)| all + &format!(", {name} {w}"));
    format!("{}: {sex} {} {}, born under {sign}, head {head}, hair {hair}{shape}", i.name, i.race.as_str(), i.class.as_str())
}

#[cfg(test)]
#[path = "chargen_tests.rs"]
pub(crate) mod tests;
