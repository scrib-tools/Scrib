//! The creation screen's host (`superfargoth/docs/specs/character-creation.md`): the flow `new_game` over Morrowind's
//! records, on the framework's `sf_ui_screens::chargen_screen`: a tab per step. The flow's `show: windows` (or
//! [`OpenChargen::show`]) asks the same picks in one window after another ([`crate::chargen_windows`]).
//!
//! - **Open** ([`OpenChargen`]): the flow's defaults picked (in a running game: who the player is). The providers list
//!   the playable races and classes, both sexes and every birthsign, by name; an option's text is its record's
//!   description and what it gives. The heads and hairs are those of the race and sex picked, so they follow both; a
//!   pick that no longer fits becomes the first that does. Their records have no names: they are numbered.
//! - **Preview**: the sheet and spells [`crate::stats::preview`] builds, the code a new game starts with.
//! - **The figure** beside it: the body of the picks ([`crate::chargen_figure`]).
//! - **A suggested name** comes from the people of that race and sex: one's first name, another's last.
//! - **Confirm** → [`ChargenConfirmed`], once every required text (the name) was asked: a default is no answer. A new game is the main menu's to start (`mw_exterior_bevy::main_menu`); in a
//!   running game (console `chargen screen`) the player becomes that character here.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_game_core::player::HOST_KEY;
use mw_rpg::checks::stat_name;
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{ChargenChoices, ChargenFlow, ChargenShow, ChargenStep, ChargenWalk, StepKind, StepSource};
use sf_stats_bevy::Stats;
use sf_ui::{FluentArgs, Localizer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ChargenBody, ChargenIntent, ChargenOptionView, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenTab, ChargenWindowsEvent, ChargenWindowsScreen, ScreenSystems};
use tes3::esp::{Birthsign, Class, ClassFlags, Npc, NpcFlags, Race, RaceFlags, Spell};

use crate::chargen::{NEW_GAME_FLOW, PlayerIdentity, identity_of, look_of};
use crate::chargen_made::{DRAFT, with_class};
use crate::chargen_questions::IniQuestions;
use crate::chargen_ways::Ways;
use crate::created::CreatedRecords;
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
    /// `None`: as the flow's file says.
    pub show: Option<ChargenShow>,
}

/// The player confirmed a character; the screen has closed.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChargenConfirmed {
    pub identity: PlayerIdentity,
    pub new_game: bool,
    /// The class of their own that `identity` names, no record yet: whoever takes the character makes it
    /// ([`crate::chargen_made::become_new`]).
    pub made: Option<Class>,
}

/// On the open screen's root: the flow, the picks and what each step offers.
#[derive(Component, Clone, Debug)]
pub struct ChargenHost {
    pub(crate) flow: ChargenFlow,
    pub(crate) choices: ChargenChoices,
    /// Per step: option id and view.
    pub(crate) options: Vec<Vec<(String, ChargenOptionView)>>,
    new_game: bool,
    /// Names suggested so far.
    suggested: usize,
    /// The character the picks make, once there is one (a blank name does not matter).
    character: Option<PlayerIdentity>,
    /// Shown as windows: where in them the player is. `None`: tabs.
    pub(crate) walk: Option<ChargenWalk>,
    /// What the last Done of a window found missing.
    pub(crate) refused: Option<Lacking>,
    /// The windows' ways to a pick.
    pub(crate) ways: Ways,
}

/// Why the windows' picks are no character yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lacking {
    /// This step of the flow.
    Step(usize),
    /// This field of the open form.
    Field(usize),
    /// What the answers to the questions came to.
    Found,
    /// Something no step says.
    Unknown,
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

    /// The window that is open, if this is shown as windows.
    #[must_use]
    pub fn window(&self) -> Option<usize> {
        self.walk.as_ref().map(ChargenWalk::at)
    }

    /// The step part `part` of window `window` asks: the parts are the window's steps that the flow has.
    pub(crate) fn asked(&self, window: usize, part: usize) -> Option<usize> {
        self.flow.windows.get(window)?.steps.iter().filter_map(|s| self.flow.step(&s.id)).nth(part)
    }

    /// `stats` with the class of their own, if they made one.
    fn with_made(&self, stats: &MwStats) -> MwStats {
        self.ways.made.as_ref().map_or_else(|| stats.clone(), |class| with_class(stats, class))
    }

    pub(crate) fn pick(&mut self, step: usize, option: usize) {
        if let Some((pick, _)) = self.options.get(step).and_then(|o| o.get(option)) {
            self.choices.set(self.flow.steps[step].id.clone(), pick.clone());
        }
    }

    /// [`Self::pick`] in a window: another race or sex takes the first head and hair of its own (`OpenMW` `race.cpp` `recountParts`), where
    /// the tabs keep one that fits.
    pub(crate) fn pick_anew(&mut self, step: usize, option: usize) {
        let before = self.picked(step);
        self.pick(step, option);
        let provider = |s: &ChargenStep| if let Some(StepSource::Host(provider)) = &s.source { provider.clone() } else { String::new() };
        let whose = provider(&self.flow.steps[step]);
        if before == self.picked(step) || !["race", "sex"].contains(&whose.as_str()) {
            return;
        }
        for look in self.flow.steps.iter().filter(|s| look_of(&provider(s)).is_some()) {
            self.choices.0.remove(&look.id);
        }
    }

    /// Another name for the text step `step`, from the people of the race and sex picked.
    pub(crate) fn suggest(&mut self, db: &RecordDb, step: usize) {
        let Some(id) = self.flow.steps.get(step).map(|s| s.id.clone()) else { return };
        let who = |provider| self.choices.of_host(&self.flow, provider).unwrap_or_default().to_owned();
        let names = names_of(db, &RecordId::new(&who("race")), who("sex") == "female"); // content: code (the sex provider's two answers)
        if let Some(name) = suggest(&names, self.suggested) {
            self.suggested += 1;
            self.choices.set(id, name);
        }
    }

    /// The place of the step's pick in its options.
    pub(crate) fn picked(&self, step: usize) -> Option<usize> {
        let pick = RecordId::new(self.choices.get(&self.flow.steps[step].id)?);
        self.options[step].iter().position(|(id, _)| RecordId::new(id) == pick)
    }

    /// The step's pick as the player reads it. A class of one's own is in no list.
    pub(crate) fn picked_name(&self, db: &RecordDb, step: usize) -> Option<String> {
        let pick = self.choices.get(&self.flow.steps[step].id)?;
        match self.flow.steps[step].kind {
            StepKind::PickOne => self.name_of(db, step, pick),
            _ => Some(pick.to_owned()),
        }
    }

    /// The name of `pick` in the list of `step`, or of a class that is in no list; `None`: there is no such pick.
    pub(crate) fn name_of(&self, db: &RecordDb, step: usize, pick: &str) -> Option<String> {
        let id = RecordId::new(pick);
        let listed = self.options[step].iter().find(|(o, _)| RecordId::new(o) == id).map(|o| o.1.name.clone());
        listed.or_else(|| match &self.flow.steps[step].source {
            Some(StepSource::Host(provider)) if provider == "class" => db.get::<Class>(&id).map(|c| c.name.clone()),
            _ => None,
        })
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
    app.add_message::<OpenChargen>().add_message::<ChargenConfirmed>().add_message::<ChargenScreenEvent>().add_message::<ChargenWindowsEvent>();
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    let ui = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>);
    app.add_systems(
        Update,
        (
            open.run_if(ui.clone()).run_if(on_message::<OpenChargen>).before(ScreenSystems::Spawn),
            (
                host.run_if(ui.clone()).run_if(on_message::<ChargenScreenEvent>),
                crate::chargen_windows::host.run_if(ui).run_if(on_message::<ChargenWindowsEvent>),
                become_confirmed.run_if(on_message::<ChargenConfirmed>),
            )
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

/// The host has texts to offer for this step.
pub(crate) fn suggests(step: &ChargenStep) -> bool {
    matches!(&step.source, Some(StepSource::Host(h)) if h == "name")
}

/// A Fluent text; the key itself without one.
pub(crate) fn tr(l: Option<&Localizer>, key: &str) -> String {
    l.filter(|l| l.has(key)).map_or_else(|| key.to_owned(), |l| l.format(key, None).into_owned())
}

/// What the creation opens with, or the living character's picks.
fn picks_of(flow: &ChargenFlow, show: ChargenShow, identity: Option<&PlayerIdentity>) -> ChargenChoices {
    let mut choices = match show {
        ChargenShow::Tabs => ChargenChoices::defaults(flow),
        ChargenShow::Windows => ChargenChoices::for_windows(flow),
    };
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
    let Some(mut flow) = stats.db.get::<ChargenFlow>(&RecordId::new(NEW_GAME_FLOW)).cloned() else {
        warn!("chargen: no {NEW_GAME_FLOW:?} flow record");
        return;
    };
    if world.resource::<ScreenStackRes>().0.is_open(CHARGEN) {
        return;
    }
    let identity = world.get_resource::<PlayerIdentity>().filter(|_| !ask.new_game).cloned();
    let mut show_as = ask.show.unwrap_or(flow.show);
    if show_as == ChargenShow::Windows && crate::chargen_windows::unshowable(&flow) {
        show_as = ChargenShow::Tabs;
    }
    let walk = (show_as == ChargenShow::Windows).then(|| ChargenWalk::chained(flow.windows.len()));
    let choices = picks_of(&flow, show_as, identity.as_ref());
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let asked = world.get_resource::<IniQuestions>().map_or(&[][..], |q| &q.0);
    let ways = if walk.is_some() { Ways::open(&stats, l, &mut flow, asked, seed()) } else { Ways::default() };
    let mut options: Vec<_> = flow.steps.iter().map(|s| options_of(&stats.db, l, s.source.as_ref())).collect();
    // A class of the player's own is nobody else's to pick (`charactercreation.cpp`: it never enters the lists).
    if let Some(created) = world.get_resource::<CreatedRecords>() {
        for offered in &mut options {
            offered.retain(|(id, _)| !created.is_made(&RecordId::new(id)));
        }
    }
    let host = ChargenHost { flow, choices, options, new_game: ask.new_game, suggested: 0, character: None, walk, refused: None, ways };
    let root = world.spawn(UiScreenRoot(CHARGEN.into())).id();
    show(world, &stats, root, host);
    let pushed = world.resource_scope(|world, mut stack: Mut<ScreenStackRes>| stack.0.push(&world.resource::<UiRegistryRes>().0, CHARGEN).map(|_| ()));
    match pushed {
        Ok(()) => info!("chargen: open"),
        Err(e) => warn!("chargen screen: {e:?}"),
    }
}

/// Another number each time the screen opens: the clock.
fn seed() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs().wrapping_mul(1_000_000_000).wrapping_add(u64::from(d.subsec_nanos())))
}

/// Puts `host` on `root` with the screen of its picks: the tabs, or the window that is open.
pub(crate) fn show(world: &mut World, stats: &MwStats, root: Entity, mut host: ChargenHost) {
    let stats = &host.with_made(stats);
    host.follow_picks(&stats.db, world.get_resource::<UiLocalizer>().map(|l| &l.0));
    if let Some(window) = host.window() {
        let model = crate::chargen_windows::model(world, stats, &host, window);
        let mut root = world.entity_mut(root);
        root.insert(host);
        match root.get_mut::<ChargenWindowsScreen>() {
            Some(mut screen) => screen.model = model,
            None => _ = root.insert(ChargenWindowsScreen::new(model)),
        }
    } else {
        let model = model(world, stats, &host);
        let mut root = world.entity_mut(root);
        root.insert(host);
        match root.get_mut::<ChargenScreen>() {
            Some(mut screen) => screen.model = model,
            None => _ = root.insert(ChargenScreen::new(model)),
        }
    }
}

/// The picks → [`ChargenConfirmed`], and the screen closes. `false`: they are no character.
pub(crate) fn confirm(world: &mut World, stats: &MwStats, host: &ChargenHost) -> bool {
    let stats = &host.with_made(stats);
    match identity_of(&stats.db, &host.flow, &host.choices) {
        Ok(mut identity) => {
            let name = identity.name.trim().to_owned();
            identity.name = name;
            info!("chargen: confirmed {}", crate::chargen::describe(&identity));
            world.resource_mut::<ScreenStackRes>().0.close(CHARGEN);
            let made = host.ways.made.clone().filter(|_| identity.class == RecordId::new(DRAFT));
            world.write_message(ChargenConfirmed { identity, new_game: host.new_game, made });
            true
        }
        Err(e) => {
            warn!("chargen: not confirmed: {e}");
            false
        }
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
            ChargenIntent::Pick { tab, option } => host.pick(tab, option),
            ChargenIntent::Text { tab, value } => {
                let Some(id) = step(tab) else { continue };
                host.choices.set(id, value);
            }
            ChargenIntent::Suggest { tab } => host.suggest(&stats.db, tab),
            ChargenIntent::Confirm => {
                confirm(world, &stats, &host);
                continue;
            }
        }
        show(world, &stats, event.screen, host);
    }
}

/// In a running game the player becomes the confirmed character.
fn become_confirmed(mut confirmed: MessageReader<ChargenConfirmed>, mut commands: Commands) {
    for c in confirmed.read().filter(|c| !c.new_game).cloned() {
        commands.queue(move |world: &mut World| {
            if let Err(e) = crate::chargen_made::become_new(world, HOST_KEY, c.identity, c.made.as_ref()) {
                warn!("chargen: not applied: {e}");
            }
        });
    }
}

/// The whole screen for the picks so far.
fn model(world: &mut World, stats: &MwStats, host: &ChargenHost) -> ChargenScreenModel {
    let missing = host.choices.missing(&host.flow);
    let ready = identity_of(&stats.db, &host.flow, &host.choices).is_ok();
    let sheet = preview_of(world, stats, host);
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let review = host
        .flow
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind != StepKind::Review)
        .map(|(i, s)| format!("{}: {}", tr(l, &s.title), host.picked_name(&stats.db, i).unwrap_or_else(|| "-".to_owned())))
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
            must_see: s.required && s.kind == StepKind::Text,
            body: match s.kind {
                StepKind::Text => ChargenBody::Text {
                    value: host.choices.get(&s.id).unwrap_or_default().to_owned(),
                    hint: tr(l, "chargen-text-hint"),
                    suggest: suggests(s).then(|| tr(l, "chargen-suggest")),
                },
                StepKind::PickOne => ChargenBody::Options { options: host.options[i].iter().map(|o| o.1.clone()).collect(), picked: host.picked(i) },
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

/// The character the picks make, with their sheet and spells.
pub(crate) fn preview_of(world: &mut World, stats: &MwStats, host: &ChargenHost) -> Option<(PlayerIdentity, Stats, Vec<RecordId>)> {
    let identity = host.character.clone()?;
    let (sheet, spells) = crate::stats::preview(world, stats, &identity)?;
    Some((identity, sheet, spells))
}

/// Who the character is and what they start with.
fn preview_text(l: Option<&Localizer>, stats: &MwStats, identity: &PlayerIdentity, sheet: &Stats, spells: &[RecordId]) -> String {
    let db = &stats.db;
    let mut out = vec![identity.name.clone()];
    let race = db.get::<Race>(&identity.race).map_or("", |r| r.name.as_str());
    let class = db.get::<Class>(&identity.class).map_or("", |c| c.name.as_str());
    let sex = tr(l, if identity.female { "chargen-sex-female" } else { "chargen-sex-male" });
    out.push(format!("{sex} {race} {class}"));
    out.push(String::new());
    out.push(numbers_text(l, stats, sheet, spells));
    out.join("\n")
}

/// What the character starts with.
pub(crate) fn numbers_text(l: Option<&Localizer>, stats: &MwStats, sheet: &Stats, spells: &[RecordId]) -> String {
    let db = &stats.db;
    let table = &stats.table.table;
    let idx = &stats.table.idx;
    let v = sheet.view(table);
    let mut out = Vec::new();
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

pub(crate) fn spell_names<'a>(db: &RecordDb, ids: impl Iterator<Item = &'a RecordId>) -> Vec<String> {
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

/// The race's skill bonuses, `<skill> +<n>`.
pub(crate) fn bonuses_of(db: &RecordDb, race: &Race) -> Vec<String> {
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
    bonuses.iter().filter(|(_, n)| *n != 0).filter_map(|(s, n)| Some(format!("{} +{n}", skill_name(db, *s as i32)?))).collect()
}

pub(crate) fn skills_of(db: &RecordDb, skills: [tes3::esp::SkillId; 5]) -> Vec<String> {
    skills.into_iter().filter_map(|s| skill_name(db, s as i32)).collect()
}

/// The class's favoured attributes.
pub(crate) fn attributes_of(db: &RecordDb, class: &Class) -> Vec<String> {
    let name = |a| stat_name(db, mw_stats::ATTRIBUTES.get(usize::try_from(a as i32).ok()?)?);
    [class.data.attribute1, class.data.attribute2].into_iter().filter_map(name).collect()
}

fn race_text(db: &RecordDb, l: Option<&Localizer>, race: &Race) -> String {
    let powers: Vec<RecordId> = race.spells.iter().map(|s| RecordId::new(s)).collect();
    paragraphs(&race.description, &[line(l, "chargen-skills", &bonuses_of(db, race)), line(l, "chargen-gives", &spell_names(db, powers.iter()))])
}

fn class_text(db: &RecordDb, l: Option<&Localizer>, class: &Class) -> String {
    let d = &class.data;
    paragraphs(
        &class.description,
        &[
            line(l, "chargen-specialization", &specialization_of(db, class)),
            line(l, "chargen-attributes", &attributes_of(db, class)),
            line(l, "chargen-major", &skills_of(db, [d.major1, d.major2, d.major3, d.major4, d.major5])),
            line(l, "chargen-minor", &skills_of(db, [d.minor1, d.minor2, d.minor3, d.minor4, d.minor5])),
        ],
    )
}

/// The game settings that name [`mw_stats::SPECIALIZATIONS`].
pub(crate) const SPECIALIZATION_NAMES: [&str; 3] = ["sSpecializationCombat", "sSpecializationMagic", "sSpecializationStealth"];

/// The name of the class's specialization, a game setting; empty without one.
pub(crate) fn specialization_of(db: &RecordDb, class: &Class) -> Vec<String> {
    let id = usize::try_from(class.data.specialization as i32).ok().and_then(|i| SPECIALIZATION_NAMES.get(i));
    id.map(|id| crate::dialogue::gmst_text(db, id, "")).filter(|name| !name.is_empty()).into_iter().collect()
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
pub(crate) mod looks_tests;
