//! The creation screen's host (`superfargoth/docs/specs/character-creation.md`): the flow `new_game` over Morrowind's
//! records, on the framework's `sf_ui_screens::chargen_screen`.
//!
//! - **Open** ([`OpenChargen`]): the flow's defaults picked (in a running game: who the player is). The providers list
//!   the playable races and classes, both sexes and every birthsign, by name; an option's text is its record's
//!   description and what it gives. The heads and hairs are those of the race and sex picked, so they follow both; a
//!   pick that no longer fits becomes the first that does. Their records have no names: they are numbered.
//! - **Preview**: the sheet and spells [`crate::stats::preview`] builds, the code a new game starts with.
//! - **The figure** beside it: the body of the picks ([`crate::chargen_figure`]).
//! - **A suggested name** comes from the people of that race and sex: one's first name, another's last.
//! - **Confirm** → [`ChargenConfirmed`]. A new game is the main menu's to start (`mw_exterior_bevy::main_menu`); in a
//!   running game (console `chargen screen`) the player becomes that character here.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_game_core::player::HOST_KEY;
use mw_rpg::checks::stat_name;
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{ChargenChoices, ChargenFlow, StepKind, StepSource};
use sf_stats_bevy::Stats;
use sf_ui::{FluentArgs, Localizer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ChargenBody, ChargenIntent, ChargenOptionView, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenTab, ScreenSystems};
use tes3::esp::{Birthsign, Class, ClassFlags, GameSetting, GameSettingValue, Npc, NpcFlags, Race, RaceFlags, Spell};

use crate::chargen::{NEW_GAME_FLOW, PlayerIdentity, identity_of, look_of};
use crate::stats::MwStats;

/// The creation screen's id.
pub const CHARGEN: &str = "chargen";

/// How many of the character's best skills the preview lists.
const PREVIEW_SKILLS: usize = 10; // tunables: const (UI layout, rows)

const SCREENS: &str = r#"
[[define]]
kind = "ui.screen"
id = "chargen"
value = { layer = "Menu", pause = "WhileOpen", implementation = { Template = "chargen" } }
"#;

/// Opens the creation screen. `new_game`: the main menu starts the game on confirm.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenChargen {
    pub new_game: bool,
}

/// The player confirmed a character; the screen has closed.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChargenConfirmed {
    pub identity: PlayerIdentity,
    pub new_game: bool,
}

/// On the open screen's root: the flow, the picks and what each step offers.
#[derive(Component, Clone, Debug)]
pub struct ChargenHost {
    flow: ChargenFlow,
    choices: ChargenChoices,
    /// Per step: option id and view.
    options: Vec<Vec<(String, ChargenOptionView)>>,
    new_game: bool,
    /// Names suggested so far.
    suggested: usize,
    /// The character the picks make, once there is one (a blank name does not matter).
    character: Option<PlayerIdentity>,
}

impl ChargenHost {
    /// The picks so far.
    #[must_use]
    pub fn choices(&self) -> &ChargenChoices {
        &self.choices
    }

    /// The character the picks make, once there is one.
    #[must_use]
    pub fn draft(&self) -> Option<&PlayerIdentity> {
        self.character.as_ref()
    }

    #[must_use]
    pub fn new_game(&self) -> bool {
        self.new_game
    }

    /// The id of the flow's step `tab`.
    #[must_use]
    pub fn step(&self, tab: usize) -> Option<&str> {
        self.flow.steps.get(tab).map(|s| s.id.as_str())
    }

    /// After a pick: the heads and hairs of the race and sex picked now, each step on one of them, and the character.
    fn follow_picks(&mut self, db: &RecordDb, l: Option<&Localizer>) {
        let pick = |provider| self.choices.of_host(&self.flow, provider).unwrap_or_default().to_owned();
        let (race, female) = (RecordId::new(&pick("race")), pick("sex") == "female"); // content: code (the sex provider's two answers)
        for (step, options) in self.flow.steps.iter().zip(&mut self.options) {
            let Some(StepSource::Host(provider)) = &step.source else { continue };
            let Some(look) = look_of(provider) else { continue };
            *options = mw_actors::looks(db, &race, female, look).into_iter().enumerate().map(|(i, id)| (id.as_str().to_owned(), numbered(l, provider, i + 1))).collect();
            let now = self.choices.get(&step.id).map(RecordId::new);
            if options.iter().any(|(id, _)| Some(RecordId::new(id)) == now) {
                continue;
            }
            match options.first() {
                Some((first, _)) => self.choices.set(step.id.clone(), first.clone()),
                None => {
                    self.choices.0.remove(&step.id);
                }
            }
        }
        // A character without a name yet still has a sheet and a body to show.
        let mut choices = self.choices.clone();
        for id in self.choices.missing(&self.flow) {
            if self.flow.steps.iter().any(|s| s.id == id && s.kind == StepKind::Text) {
                choices.set(id, "-");
            }
        }
        self.character = identity_of(db, &self.flow, &choices).ok();
    }
}

/// The `n`th head or hair as the player reads it: its record has no name, and its id is no word for a player.
fn numbered(l: Option<&Localizer>, provider: &str, n: usize) -> ChargenOptionView {
    let key = format!("chargen-{provider}-option");
    let mut args = FluentArgs::new();
    args.set("n", n);
    let name = l.filter(|l| l.has(&key)).map_or_else(|| format!("{key} {n}"), |l| l.format(&key, Some(&args)).into_owned());
    ChargenOptionView { name, text: String::new() }
}

/// Registers the host (after `stats::add`; without stats or a flow nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<OpenChargen>().add_message::<ChargenConfirmed>().add_message::<ChargenScreenEvent>();
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    let ui = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>);
    app.add_systems(
        Update,
        (
            open.run_if(ui.clone()).run_if(on_message::<OpenChargen>).before(ScreenSystems::Spawn),
            (host.run_if(ui).run_if(on_message::<ChargenScreenEvent>), become_confirmed.run_if(on_message::<ChargenConfirmed>))
                .chain()
                .after(ScreenSystems::Input)
                .before(ScreenSystems::Sync),
        ),
    );
    crate::chargen_figure::add(app);
}

fn screens() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, SCREENS, sf_records::RecordFormat::Toml).expect("creation screen");
    assert!(outcome.errors.is_empty(), "creation screen: {:?}", outcome.errors);
    UiRegistry::build(&db).0
}

/// The game has a flow to run and it is not `skip`: New Game asks who the player is.
#[must_use]
pub fn available(stats: Option<&MwStats>) -> bool {
    stats.is_some_and(|s| s.db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).is_some_and(|f| !f.skip))
}

/// A Fluent text; the key itself without one.
fn tr(l: Option<&Localizer>, key: &str) -> String {
    l.filter(|l| l.has(key)).map_or_else(|| key.to_owned(), |l| l.format(key, None).into_owned())
}

/// The flow's defaults, or the living character's picks.
fn picks_of(flow: &ChargenFlow, identity: Option<&PlayerIdentity>) -> ChargenChoices {
    let mut choices = ChargenChoices::defaults(flow);
    let Some(i) = identity else { return choices };
    for step in &flow.steps {
        let Some(StepSource::Host(provider)) = &step.source else { continue };
        let pick = match provider.as_str() {
            "name" => i.name.clone(),
            "race" => i.race.as_str().to_owned(),
            "sex" => if i.female { "female" } else { "male" }.to_owned(), // content: code (the sex provider's two answers)
            "class" => i.class.as_str().to_owned(),
            "birthsign" => i.birthsign.as_ref().map_or_else(String::new, |b| b.as_str().to_owned()),
            "head" => i.head.as_ref().map_or_else(String::new, |h| h.as_str().to_owned()),
            "hair" => i.hair.as_ref().map_or_else(String::new, |h| h.as_str().to_owned()),
            _ => continue,
        };
        choices.set(step.id.clone(), pick);
    }
    choices
}

fn open(world: &mut World) {
    let asks: Vec<OpenChargen> = world.resource_mut::<Messages<OpenChargen>>().drain().collect();
    let Some(ask) = asks.last().copied() else { return };
    let Some(stats) = world.get_resource::<MwStats>().cloned() else { return };
    let Some(flow) = stats.db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).cloned() else {
        warn!("chargen: no {NEW_GAME_FLOW:?} flow record");
        return;
    };
    if world.resource::<ScreenStackRes>().0.is_open(CHARGEN) {
        return;
    }
    let identity = world.get_resource::<PlayerIdentity>().filter(|_| !ask.new_game).cloned();
    let choices = picks_of(&flow, identity.as_ref());
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let options = flow.steps.iter().map(|s| options_of(&stats.db, l, s.source.as_ref())).collect();
    let mut host = ChargenHost { flow, choices, options, new_game: ask.new_game, suggested: 0, character: None };
    host.follow_picks(&stats.db, l);
    let model = model(world, &stats, &host);
    world.spawn((UiScreenRoot(CHARGEN.into()), ChargenScreen::new(model), host));
    let pushed = world.resource_scope(|world, mut stack: Mut<ScreenStackRes>| stack.0.push(&world.resource::<UiRegistryRes>().0, CHARGEN).map(|_| ()));
    match pushed {
        Ok(()) => info!("chargen: open"),
        Err(e) => warn!("chargen screen: {e:?}"),
    }
}

/// The screen's asks → picks, then a new model; Confirm → [`ChargenConfirmed`].
fn host(world: &mut World) {
    let events: Vec<ChargenScreenEvent> = world.resource_mut::<Messages<ChargenScreenEvent>>().drain().collect();
    let Some(stats) = world.get_resource::<MwStats>().cloned() else { return };
    for event in events {
        let Some(mut host) = world.get::<ChargenHost>(event.screen).cloned() else { continue };
        let step = |i: usize| host.flow.steps.get(i).map(|s| s.id.clone());
        match event.intent {
            ChargenIntent::Pick { tab, option } => {
                let (Some(id), Some((pick, _))) = (step(tab), host.options.get(tab).and_then(|o| o.get(option)).cloned()) else { continue };
                host.choices.set(id, pick);
            }
            ChargenIntent::Text { tab, value } => {
                let Some(id) = step(tab) else { continue };
                host.choices.set(id, value);
            }
            ChargenIntent::Suggest { tab } => {
                let Some(id) = step(tab) else { continue };
                let who = |provider| host.choices.of_host(&host.flow, provider).unwrap_or_default().to_owned();
                let names = names_of(&stats.db, &RecordId::new(&who("race")), who("sex") == "female"); // content: code (the sex provider's two answers)
                let Some(name) = suggest(&names, host.suggested) else { continue };
                host.suggested += 1;
                host.choices.set(id, name);
            }
            ChargenIntent::Confirm => match identity_of(&stats.db, &host.flow, &host.choices) {
                Ok(mut identity) => {
                    let name = identity.name.trim().to_owned();
                    identity.name = name;
                    info!("chargen: confirmed {}", crate::chargen::describe(&identity));
                    world.resource_mut::<ScreenStackRes>().0.close(CHARGEN);
                    world.write_message(ChargenConfirmed { identity, new_game: host.new_game });
                    continue;
                }
                Err(e) => {
                    warn!("chargen: not confirmed: {e}");
                    continue;
                }
            },
        }
        host.follow_picks(&stats.db, world.get_resource::<UiLocalizer>().map(|l| &l.0));
        let model = model(world, &stats, &host);
        let mut root = world.entity_mut(event.screen);
        root.insert(host);
        if let Some(mut screen) = root.get_mut::<ChargenScreen>() {
            screen.model = model;
        }
    }
}

/// In a running game the player becomes the confirmed character.
fn become_confirmed(mut confirmed: MessageReader<ChargenConfirmed>, mut commands: Commands) {
    for c in confirmed.read().filter(|c| !c.new_game).cloned() {
        commands.queue(move |world: &mut World| {
            if let Err(e) = crate::stats::apply_identity(world, HOST_KEY, c.identity) {
                warn!("chargen: not applied: {e}");
            }
        });
    }
}

/// The whole screen for the picks so far.
fn model(world: &mut World, stats: &MwStats, host: &ChargenHost) -> ChargenScreenModel {
    let missing = host.choices.missing(&host.flow);
    let ready = identity_of(&stats.db, &host.flow, &host.choices).is_ok();
    let sheet = host.character.clone().and_then(|i| crate::stats::preview(world, &i).map(|(sheet, spells)| (i, sheet, spells)));
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let picked = |i: usize| {
        let pick = RecordId::new(host.choices.get(&host.flow.steps[i].id)?);
        host.options[i].iter().position(|(id, _)| RecordId::new(id) == pick)
    };
    let review = host
        .flow
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind != StepKind::Review)
        .map(|(i, s)| {
            let pick = match s.kind {
                StepKind::PickOne => picked(i).map(|p| host.options[i][p].1.name.clone()),
                _ => host.choices.get(&s.id).map(str::to_owned),
            };
            format!("{}: {}", tr(l, &s.title), pick.unwrap_or_else(|| "-".to_owned()))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let tabs = host
        .flow
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| ChargenTab {
            title: tr(l, &s.title),
            missing: missing.contains(&s.id.as_str()),
            body: match s.kind {
                StepKind::Text => ChargenBody::Text {
                    value: host.choices.get(&s.id).unwrap_or_default().to_owned(),
                    hint: tr(l, "chargen-text-hint"),
                    suggest: matches!(&s.source, Some(StepSource::Host(h)) if h == "name").then(|| tr(l, "chargen-suggest")),
                },
                StepKind::PickOne => ChargenBody::Options { options: host.options[i].iter().map(|o| o.1.clone()).collect(), picked: picked(i) },
                StepKind::Review => ChargenBody::Review(review.clone()),
            },
        })
        .collect();
    let note = if missing.is_empty() {
        tr(l, "chargen-note-ready")
    } else {
        let titles: Vec<String> = host.flow.steps.iter().filter(|s| missing.contains(&s.id.as_str())).map(|s| tr(l, &s.title)).collect();
        format!("{} {}", tr(l, "chargen-note-missing"), titles.join(", "))
    };
    ChargenScreenModel {
        heading: tr(l, "chargen-heading"),
        tabs,
        preview: sheet.map(|(i, sheet, spells)| preview_text(l, stats, &i, &sheet, &spells)).unwrap_or_default(),
        figure: host.character.is_some() && world.contains_resource::<sf_character_bevy::Characters>(),
        note,
        confirm_label: tr(l, if host.new_game { "chargen-confirm" } else { "chargen-confirm-change" }),
        ready,
    }
}

/// Who the character is and what they start with.
fn preview_text(l: Option<&Localizer>, stats: &MwStats, identity: &PlayerIdentity, sheet: &Stats, spells: &[RecordId]) -> String {
    let db = &stats.db;
    let table = &stats.table.table;
    let idx = &stats.table.idx;
    let v = sheet.view(table);
    let mut out = vec![identity.name.clone()];
    let race = db.get::<Race>(&identity.race).map_or("", |r| r.name.as_str());
    let class = db.get::<Class>(&identity.class).map_or("", |c| c.name.as_str());
    let sex = tr(l, if identity.female { "chargen-sex-female" } else { "chargen-sex-male" });
    out.push(format!("{sex} {race} {class}"));
    out.push(String::new());
    for (key, pool) in [("chargen-health", idx.health), ("chargen-magicka", idx.magicka), ("chargen-fatigue", idx.fatigue)] {
        out.push(format!("{}  {:.0}", tr(l, key), v.max(pool)));
    }
    out.push(String::new());
    let named = |i| {
        let key = table.def(i).key.as_str();
        (stat_name(db, key).unwrap_or_else(|| key.to_owned()), v.modified(i))
    };
    out.extend(idx.attributes.iter().map(|i| named(*i)).map(|(name, value)| format!("{name}  {value:.0}")));
    out.push(String::new());
    out.push(tr(l, "chargen-best-skills"));
    let mut skills: Vec<(String, f32)> = idx.skills.iter().map(|i| named(*i)).collect();
    skills.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.extend(skills.into_iter().take(PREVIEW_SKILLS).map(|(name, value)| format!("{name}  {value:.0}")));
    let spells = spell_names(db, spells.iter());
    if !spells.is_empty() {
        out.push(String::new());
        out.push(tr(l, "chargen-spells"));
        out.extend(spells);
    }
    out.join("\n")
}

fn spell_names<'a>(db: &RecordDb, ids: impl Iterator<Item = &'a RecordId>) -> Vec<String> {
    ids.filter_map(|id| db.get::<Spell>(id)).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect()
}

/// A step's options (module docs). An option group of records: none yet (slice 4).
fn options_of(db: &RecordDb, l: Option<&Localizer>, source: Option<&StepSource>) -> Vec<(String, ChargenOptionView)> {
    let Some(StepSource::Host(provider)) = source else { return Vec::new() };
    let mut options: Vec<(String, ChargenOptionView)> = match provider.as_str() {
        "race" => db
            .iter::<Race>()
            .filter(|(_, r)| r.data.flags.contains(RaceFlags::PLAYABLE))
            .map(|(id, r)| (id.as_str().to_owned(), ChargenOptionView { name: r.name.clone(), text: race_text(db, l, r) }))
            .collect(),
        "class" => db
            .iter::<Class>()
            .filter(|(_, c)| c.data.flags.contains(ClassFlags::PLAYABLE))
            .map(|(id, c)| (id.as_str().to_owned(), ChargenOptionView { name: c.name.clone(), text: class_text(db, l, c) }))
            .collect(),
        "birthsign" => db
            .iter::<Birthsign>()
            .map(|(id, b)| {
                let spells: Vec<RecordId> = b.spells.iter().map(|s| RecordId::new(s)).collect();
                let text = paragraphs(&b.description, &[line(l, "chargen-gives", &spell_names(db, spells.iter()))]);
                (id.as_str().to_owned(), ChargenOptionView { name: b.name.clone(), text })
            })
            .collect(),
        "sex" => {
            // content: code (the sex provider's two answers)
            return ["female", "male"].map(|id| (id.to_owned(), ChargenOptionView { name: tr(l, &format!("chargen-sex-{id}")), text: String::new() })).to_vec();
        }
        // A name is typed; heads and hairs follow the race and sex picked (`follow_picks`).
        "name" | "head" | "hair" => return Vec::new(),
        other => {
            warn!("chargen: no provider {other:?}");
            return Vec::new();
        }
    };
    options.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    options
}

/// `label: a, b, c`; empty without items.
fn line(l: Option<&Localizer>, key: &str, items: &[String]) -> String {
    if items.is_empty() { String::new() } else { format!("{}: {}", tr(l, key), items.join(", ")) }
}

fn paragraphs(description: &str, lines: &[String]) -> String {
    let mut out = vec![description.trim().to_owned()];
    out.extend(lines.iter().cloned());
    out.retain(|p| !p.is_empty());
    out.join("\n\n")
}

/// The display name of the skill `index` (ESM order), if it is one.
fn skill_name(db: &RecordDb, index: i32) -> Option<String> {
    stat_name(db, mw_stats::SKILLS.get(usize::try_from(index).ok()?)?)
}

fn race_text(db: &RecordDb, l: Option<&Localizer>, race: &Race) -> String {
    let b = &race.data.skill_bonuses;
    let bonuses = [
        (b.skill_0, b.bonus_0),
        (b.skill_1, b.bonus_1),
        (b.skill_2, b.bonus_2),
        (b.skill_3, b.bonus_3),
        (b.skill_4, b.bonus_4),
        (b.skill_5, b.bonus_5),
        (b.skill_6, b.bonus_6),
    ];
    let skills: Vec<String> = bonuses.iter().filter(|(_, n)| *n != 0).filter_map(|(s, n)| Some(format!("{} +{n}", skill_name(db, *s as i32)?))).collect();
    let powers: Vec<RecordId> = race.spells.iter().map(|s| RecordId::new(s)).collect();
    paragraphs(&race.description, &[line(l, "chargen-skills", &skills), line(l, "chargen-gives", &spell_names(db, powers.iter()))])
}

fn class_text(db: &RecordDb, l: Option<&Localizer>, class: &Class) -> String {
    let d = &class.data;
    let skills = |s: [tes3::esp::SkillId; 5]| s.into_iter().filter_map(|s| skill_name(db, s as i32)).collect::<Vec<_>>();
    let attributes: Vec<String> = [d.attribute1, d.attribute2]
        .into_iter()
        .filter_map(|a| stat_name(db, mw_stats::ATTRIBUTES.get(usize::try_from(a as i32).ok()?)?))
        .collect();
    let specialization: Vec<String> = specialization(db, d.specialization as i32).into_iter().collect();
    paragraphs(
        &class.description,
        &[
            line(l, "chargen-specialization", &specialization),
            line(l, "chargen-attributes", &attributes),
            line(l, "chargen-major", &skills([d.major1, d.major2, d.major3, d.major4, d.major5])),
            line(l, "chargen-minor", &skills([d.minor1, d.minor2, d.minor3, d.minor4, d.minor5])),
        ],
    )
}

/// The specialization's name, a game setting.
fn specialization(db: &RecordDb, index: i32) -> Option<String> {
    let id = ["sSpecializationCombat", "sSpecializationMagic", "sSpecializationStealth"].get(usize::try_from(index).ok()?)?;
    match &db.get::<GameSetting>(&RecordId::new(id))?.value {
        GameSettingValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// The names of the people of `race` and that sex, sorted. A name several records share is a job (a guard's), not a person's.
fn names_of(db: &RecordDb, race: &RecordId, female: bool) -> Vec<String> {
    let mut count = std::collections::BTreeMap::<&str, usize>::new();
    for (_, npc) in db.iter::<Npc>() {
        *count.entry(npc.name.as_str()).or_default() += 1;
    }
    let mut names: Vec<String> = db
        .iter::<Npc>()
        .map(|(_, n)| n)
        .filter(|n| RecordId::new(&n.race) == *race && n.npc_flags.contains(NpcFlags::FEMALE) == female)
        .filter(|n| !n.name.trim().is_empty() && count[n.name.as_str()] == 1)
        .map(|n| n.name.trim().to_owned())
        .collect();
    names.sort();
    names
}

/// The `n`th suggestion: a first name of one, the rest of another's. Steps coprime to most lengths, so names vary.
fn suggest(names: &[String], n: usize) -> Option<String> {
    let first = names.get((n * 37 + 11) % names.len().max(1))?.split_whitespace().next()?;
    let last = names[(n * 53 + 29) % names.len()].split_once(char::is_whitespace).map(|(_, last)| last.trim());
    Some(last.filter(|l| !l.is_empty()).map_or_else(|| first.to_owned(), |last| format!("{first} {last}")))
}

#[cfg(test)]
#[path = "chargen_screen_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "chargen_looks_tests.rs"]
mod looks_tests;
