//! The creation screen's host (`superfargoth/docs/specs/character-creation.md`): the flow `new_game` over Morrowind's
//! records, on the framework's `sf_ui_screens::chargen_screen`: one question after another. The flow's `show: windows` (or
//! [`OpenChargen::show`]) asks the same picks in one window after another ([`crate::chargen_windows`]).
//!
//! - **Open** ([`OpenChargen`]): the flow's defaults picked (in a running game: who the player is). The providers list
//!   the playable races and classes, both sexes and every birthsign, by name; an option's text is its record's
//!   description, its facts are what it gives, its picture the first file of the step's `pictures` that the player's data has. The heads and hairs are those of the race and sex picked, so they follow both; a
//!   pick that no longer fits becomes the first that does. Their records have no names: they are numbered.
//! - **Review**: the answers, and the sheet and spells [`crate::stats::preview`] builds, the code a new game starts with.
//! - **The figure** beside them: the body of the picks ([`crate::chargen_figure`]).
//! - **Other ways to a pick**: a step that is the first of a window with `ways` offers them all but the list itself. One opens in
//!   the place of the question ([`crate::chargen_ways`], on the windows' screen) and the question comes back after it: with what it
//!   led to, or by Back as it was. A class of their own stands first in the list from then on ([`ChargenHost::list_made`]).
//! - **The person's shape** ([`crate::chargen_shape`]): rows of choices and sliders, only while `character.human.enabled` is on and only here,
//!   never in the windows. Without the step a character keeps the shape they have.
//! - **A suggested name** comes from the people of that race and sex: one's first name, another's last.
//! - **Confirm** → [`ChargenConfirmed`], once every required text (the name) was asked: a default is no answer. A new game is the main menu's to start (`mw_exterior_bevy::main_menu`); in a
//!   running game (console `chargen screen`) the player becomes that character here.

use bevy_app::prelude::*;
use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_game_core::player::HOST_KEY;
use mw_rpg::checks::stat_name;
use sf_human_bevy::{Human, HumanSettings};
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{ChargenChoices, ChargenFlow, ChargenShow, ChargenStep, ChargenWalk, StepKind, StepSource, WalkStep, Way};
use sf_stats_bevy::Stats;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::{FluentArgs, Localizer};
use sf_ui_bevy::{ScreenStackRes, UiHandlesBack, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::chargen_screen::{ChargenAnswer, ChargenFacts, ChargenStay, STAY_S};
use sf_ui_screens::{ChargenBody, ChargenIntent, ChargenOptionView, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenTab, ChargenWindowsEvent, ChargenWindowsScreen, ScreenSystems};
use sf_vfs::VfsPath;
use tes3::esp::{Birthsign, Class, ClassFlags, Npc, NpcFlags, Race, RaceFlags, Spell};

use crate::chargen::{NEW_GAME_FLOW, PlayerIdentity, identity_of, look_of};
use crate::chargen_made::{DRAFT, with_class};
use crate::chargen_questions::IniQuestions;
use crate::chargen_shape::{ShapeHost, SliderShare};
use crate::chargen_ways::{Ways, titled};
use crate::created::CreatedRecords;
use crate::stats::MwStats;

/// The screen's own tunables, for the game catalog.
pub use sf_ui_screens::chargen_screen::CHARGEN_TUNABLES;

/// The creation screen's id.
pub const CHARGEN: &str = "chargen";

/// The provider of the classes.
const CLASS: &str = "class";

/// How many of the character's best skills the review lists.
const BEST_SKILLS: usize = 10; // tunables: const (UI layout, rows)

/// Opens the creation screen. `new_game`: the main menu starts the game on confirm.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenChargen {
    pub new_game: bool,
    /// `None`: as the flow's file says.
    pub show: Option<ChargenShow>,
}

/// The player confirmed a character; the screen has closed.
#[derive(Message, Clone, Debug, PartialEq)]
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
    /// The shape of the character's body and face, and what the step that asks for it stands on. Without that step it stays theirs, and a
    /// new game's has none.
    shape: ShapeHost,
    /// Who stands on the screen once there is a shape: model and clothes as the flow has them, whether or not its step is asked.
    pub(crate) human: Human,
    /// Names suggested so far.
    suggested: usize,
    /// The character the picks make, once there is one (a blank name does not matter).
    character: Option<PlayerIdentity>,
    /// Shown as windows: where in them the player is. `None`: tabs.
    pub(crate) walk: Option<ChargenWalk>,
    /// What the last Done of a window found missing.
    pub(crate) refused: Option<Lacking>,
    /// The windows' ways to a pick, the tabs' too.
    pub(crate) ways: Ways,
    /// A way opened from the tabs.
    aside: Option<Aside>,
}

/// A way to a pick in the place of the tabs.
#[derive(Clone, Debug)]
struct Aside {
    /// The window whose way it is.
    window: usize,
    /// The tabs as they were.
    screen: ChargenScreen,
    /// It is over; whether it led to a pick.
    over: Option<bool>,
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

    /// The part of the step `tab` that is open: the shaping of a person has them.
    #[must_use]
    pub fn part(&self, tab: usize) -> Option<&str> {
        self.flow.steps.get(tab).filter(|s| s.kind == StepKind::Shape).and_then(|_| self.shape.part())
    }

    /// The window that is open: shown as windows, or a way of it opened from the tabs.
    #[must_use]
    pub fn window(&self) -> Option<usize> {
        let aside = || self.aside.as_ref().filter(|a| a.over.is_none()).map(|a| a.window);
        self.walk.as_ref().map(ChargenWalk::at).or_else(aside)
    }

    /// The window the step `tab` is the first of, and its ways but the list, which the tabs show themselves.
    fn other_ways(&self, tab: usize) -> Option<(usize, Vec<usize>)> {
        let window = (0..self.flow.windows.len()).find(|w| self.asked(*w, 0) == Some(tab))?;
        let ways = self.flow.windows[window].ways.iter().enumerate();
        Some((window, ways.filter(|(_, w)| w.way != Way::Pick).map(|(i, _)| i).collect()))
    }

    /// Opens the `n`th of [`Self::other_ways`] of the step `tab` in the place of `screen`.
    fn turn_aside(&mut self, tab: usize, n: usize, screen: ChargenScreen) {
        let Some((window, ways)) = self.other_ways(tab) else { return };
        if let Some(way) = ways.get(n) {
            let shown = self.flow.windows[window].clone();
            self.ways.enter(&shown, *way);
            self.aside = Some(Aside { window, screen, over: None });
        }
    }

    /// A way was opened from the tabs and is still open.
    pub(crate) fn is_aside(&self) -> bool {
        self.aside.as_ref().is_some_and(|a| a.over.is_none())
    }

    /// Back to the tabs from a way; `taken`: with what it led to.
    pub(crate) fn come_back(&mut self, taken: bool) {
        if let Some(aside) = &mut self.aside {
            aside.over = Some(taken);
            self.ways.leave();
        }
    }

    /// Done in the open window: the tabs again, or the window that follows.
    pub(crate) fn onward(&mut self) -> Option<WalkStep> {
        if self.is_aside() {
            self.come_back(true);
            return None;
        }
        self.walk.as_mut().map(ChargenWalk::done)
    }

    /// In the tabs a class of their own is the first of its list: a move through the list would lose it else.
    fn list_made(&mut self, world: &World, db: &RecordDb, l: Option<&Localizer>) {
        let (None, Some(made)) = (&self.walk, &self.ways.made) else { return };
        let id = RecordId::new(DRAFT);
        for (step, options) in self.flow.steps.iter().zip(&mut self.options) {
            if matches!(&step.source, Some(StepSource::Host(provider)) if provider == CLASS) {
                options.retain(|(o, _)| RecordId::new(o) != id);
                options.insert(0, (DRAFT.to_owned(), viewed(db, l, &self.flow, CLASS, &id, &made.name, &made.description)));
                picture(world, db, step, &mut options[..1]);
            }
        }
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
        if self.flow.steps[step].kind == StepKind::Shape {
            return Some(self.shape.answer());
        }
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
        self.character = self.identity(db, &choices).ok();
    }

    /// The character `choices` make, in their shape.
    fn identity(&self, db: &RecordDb, choices: &ChargenChoices) -> Result<PlayerIdentity, String> {
        Ok(PlayerIdentity { shape: self.shape.shape(), ..identity_of(db, &self.flow, choices)? })
    }
}

/// The `n`th head or hair as the player reads it: its record has no name, and its id is no word for a player.
fn numbered(l: Option<&Localizer>, provider: &str, n: usize) -> ChargenOptionView {
    let key = format!("chargen-{provider}-option");
    let mut args = FluentArgs::new();
    args.set("n", n);
    let name = l.filter(|l| l.has(&key)).map_or_else(|| format!("{key} {n}"), |l| l.format(&key, Some(&args)).into_owned());
    ChargenOptionView { name, ..ChargenOptionView::default() }
}

/// The screen's tunables, registered and bound.
pub(crate) fn tune(app: &mut App) {
    app.register_tunables(CHARGEN_TUNABLES).init_resource::<ChargenStay>();
    let _ = app.add_tunable(&STAY_S).bind_resource(|s: &mut ChargenStay, v| s.0 = v);
    crate::chargen_shape::tune(app);
}

/// Registers the host (after `stats::add`; without stats or a flow nothing opens).
pub fn add(app: &mut App) {
    app.add_message::<OpenChargen>().add_message::<ChargenConfirmed>().add_message::<ChargenScreenEvent>().add_message::<ChargenWindowsEvent>();
    mw_boot_bevy::ui_screens::add(app);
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
    tune(app);
    crate::chargen_figure::add(app);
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
    let human = flow.steps.iter().find_map(|s| s.shape.as_ref()).map_or_else(Human::default, |s| {
        let plain = Human::default();
        Human { model: s.model.clone().unwrap_or(plain.model), worn: s.worn.clone(), ..plain }
    });
    // Without the human nothing would show the shape; the windows ask what they always asked.
    let shaped = show_as == ChargenShow::Tabs && world.get_resource::<HumanSettings>().is_some_and(|s| s.enabled);
    flow.steps.retain(|s| s.kind != StepKind::Shape || (shaped && s.shape.is_some()));
    let walk = (show_as == ChargenShow::Windows).then(|| ChargenWalk::chained(flow.windows.len()));
    let choices = picks_of(&flow, show_as, identity.as_ref());
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let asked = world.get_resource::<IniQuestions>().map_or(&[][..], |q| &q.0);
    let ways = if walk.is_some() || flow.windows_problem().is_none() {
        Ways::open(&stats, l, &mut flow, asked, seed())
    } else {
        flow.windows.clear();
        Ways::default()
    };
    let mut options: Vec<_> = flow.steps.iter().map(|s| options_of(&stats.db, l, &flow, s)).collect();
    // The windows show none.
    if walk.is_none() {
        for (step, offered) in flow.steps.iter().zip(&mut options) {
            picture(world, &stats.db, step, offered);
        }
    }
    // A class of the player's own is nobody else's to pick (`charactercreation.cpp`: it never enters the lists). In the tabs, where a move
    // through the list picks, the one this character has stays in it.
    if let Some(created) = world.get_resource::<CreatedRecords>() {
        for (step, offered) in flow.steps.iter().zip(&mut options) {
            let own = choices.get(&step.id).filter(|_| walk.is_none()).map(RecordId::new);
            offered.retain(|(id, _)| Some(RecordId::new(id)) == own || !created.is_made(&RecordId::new(id)));
        }
    }
    let shape = identity.map(|i| i.shape).unwrap_or_default();
    let shape = flow.steps.iter().find_map(|s| s.shape.as_ref()).map_or_else(|| ShapeHost::kept(&shape), |step| ShapeHost::asked(&stats.db, l, step, &shape));
    let host = ChargenHost { flow, choices, options, new_game: ask.new_game, shape, human, suggested: 0, character: None, walk, refused: None, ways, aside: None };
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

/// Puts `host` on `root` with the screen of its picks: the tabs, or the window that is open. The one takes the other's place in the
/// same frame: the new one's spawning takes the old one's nodes away.
pub(crate) fn show(world: &mut World, stats: &MwStats, root: Entity, mut host: ChargenHost) {
    let stats = &host.with_made(stats);
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    host.follow_picks(&stats.db, l);
    host.list_made(world, &stats.db, l);
    if let Some(window) = host.window() {
        let model = crate::chargen_windows::model(world, stats, &host, window);
        let mut root = world.entity_mut(root);
        root.insert(host).remove::<ChargenScreen>();
        match root.get_mut::<ChargenWindowsScreen>() {
            Some(mut screen) => screen.model = model,
            None => _ = root.insert(ChargenWindowsScreen::new(model)),
        }
    } else {
        let model = model(world, stats, &host);
        let before = host.aside.take();
        let mut root = world.entity_mut(root);
        root.insert(host).remove::<(ChargenWindowsScreen, UiHandlesBack)>();
        match (root.get_mut::<ChargenScreen>(), before) {
            (Some(mut screen), _) => screen.model = model,
            (None, None) => _ = root.insert(ChargenScreen::new(model)),
            (None, Some(mut before)) => {
                before.screen.come_back(model, before.over == Some(true));
                root.insert(before.screen);
            }
        }
    }
}

/// The picks → [`ChargenConfirmed`], and the screen closes. `false`: they are no character.
pub(crate) fn confirm(world: &mut World, stats: &MwStats, host: &ChargenHost) -> bool {
    let stats = &host.with_made(stats);
    match host.identity(&stats.db, &host.choices) {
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
        if host.window().is_some() {
            continue;
        }
        host.refused = None;
        let step = |i: usize| host.flow.steps.get(i).map(|s| s.id.clone());
        match event.intent {
            ChargenIntent::Pick { tab, option } => host.pick(tab, option),
            ChargenIntent::Text { tab, value } => {
                let Some(id) = step(tab) else { continue };
                host.choices.set(id, value);
            }
            ChargenIntent::Suggest { tab } => host.suggest(&stats.db, tab),
            ChargenIntent::Way { tab, way } => {
                let Some(screen) = world.get::<ChargenScreen>(event.screen).cloned() else { continue };
                host.turn_aside(tab, way, screen);
            }
            ChargenIntent::Confirm => {
                confirm(world, &stats, &host);
                continue;
            }
            asked @ (ChargenIntent::Step { tab, .. } | ChargenIntent::Slide { tab, .. } | ChargenIntent::Press { tab, .. }) => {
                let Some(step) = host.flow.steps.get(tab).and_then(|s| s.shape.as_ref()) else { continue };
                if !host.shape.ask(step, &asked) {
                    continue;
                }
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
    let share = world.get_resource::<SliderShare>().copied().unwrap_or_default().0;
    let steps = || host.flow.steps.iter().enumerate();
    let answer = |i: usize| host.picked_name(&stats.db, i).unwrap_or_default();
    let tabs = steps()
        .map(|(i, s)| ChargenTab {
            title: tr(l, &s.title),
            question: tr(l, s.question.as_ref().unwrap_or(&s.title)),
            answer: answer(i),
            missing: missing.contains(&s.id.as_str()),
            must_see: s.required && s.kind == StepKind::Text,
            ways: host.other_ways(i).map_or_else(Vec::new, |(w, ways)| {
                ways.into_iter().map(|way| titled(&stats.db, l, Some(&host.flow.windows[w].ways[way].title))).collect()
            }),
            body: match s.kind {
                StepKind::Text => ChargenBody::Text {
                    value: host.choices.get(&s.id).unwrap_or_default().to_owned(),
                    hint: tr(l, "chargen-text-hint"),
                    suggest: suggests(s).then(|| tr(l, "chargen-suggest")),
                },
                StepKind::PickOne => ChargenBody::Options { options: host.options[i].iter().map(|o| o.1.clone()).collect(), picked: host.picked(i) },
                StepKind::Shape => s.shape.as_ref().map_or_else(|| ChargenBody::Rows { page: 0, rows: Vec::new() }, |step| host.shape.body(l, step, share)),
                StepKind::Review => ChargenBody::Review {
                    rows: steps()
                        .filter(|(_, s)| s.kind != StepKind::Review)
                        .map(|(tab, s)| ChargenAnswer { label: tr(l, &s.title), value: answer(tab), tab })
                        .collect(),
                    facts: sheet.as_ref().map(|(_, sheet, spells)| numbers(l, stats, sheet, spells)).unwrap_or_default(),
                },
            },
        })
        .collect();
    let titles: Vec<String> = host.flow.steps.iter().filter(|s| missing.contains(&s.id.as_str())).map(|s| tr(l, &s.title)).collect();
    let missing = if titles.is_empty() { String::new() } else { format!("{} {}", tr(l, "chargen-note-missing"), titles.join(", ")) };
    let gone = if host.refused == Some(Lacking::Found) { crate::chargen_ways::gone(host, l) } else { String::new() };
    let note = [gone, missing].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    ChargenScreenModel {
        tabs,
        figure: host.character.is_some() && world.contains_resource::<sf_character_bevy::Characters>(),
        note,
        next_label: tr(l, "chargen-go-on"),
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

/// What the character starts with, one block of lines under another.
pub(crate) fn numbers_text(l: Option<&Localizer>, stats: &MwStats, sheet: &Stats, spells: &[RecordId]) -> String {
    let line = |(words, value): &(String, String)| format!("{words}  {value}").trim_end().to_owned();
    let block = |f: ChargenFacts| std::iter::once(f.title).chain(f.lines.iter().map(line)).collect::<Vec<_>>().join("\n");
    numbers(l, stats, sheet, spells).into_iter().map(block).collect::<Vec<_>>().join("\n\n")
}

/// What the character starts with.
fn numbers(l: Option<&Localizer>, stats: &MwStats, sheet: &Stats, spells: &[RecordId]) -> Vec<ChargenFacts> {
    let db = &stats.db;
    let table = &stats.table.table;
    let idx = &stats.table.idx;
    let v = sheet.view(table);
    let named = |i| {
        let key = table.def(i).key.as_str();
        (stat_name(db, key).unwrap_or_else(|| key.to_owned()), v.modified(i))
    };
    let shown = |(name, value): (String, f32)| (name, format!("{value:.0}"));
    let pools = [("chargen-health", idx.health), ("chargen-magicka", idx.magicka), ("chargen-fatigue", idx.fatigue)];
    let mut skills: Vec<(String, f32)> = idx.skills.iter().map(|i| named(*i)).collect();
    skills.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let groups = [
        ("chargen-pools", pools.into_iter().map(|(key, pool)| shown((tr(l, key), v.max(pool)))).collect()),
        ("chargen-start-attributes", idx.attributes.iter().map(|i| shown(named(*i))).collect()),
        ("chargen-best-skills", skills.into_iter().take(BEST_SKILLS).map(shown).collect()),
        ("chargen-spells", spell_names(db, spells.iter()).into_iter().map(|name| (name, String::new())).collect::<Vec<_>>()),
    ];
    groups.into_iter().filter(|(_, lines)| !lines.is_empty()).map(|(key, lines)| ChargenFacts { title: tr(l, key), lines }).collect()
}

pub(crate) fn spell_names<'a>(db: &RecordDb, ids: impl Iterator<Item = &'a RecordId>) -> Vec<String> {
    ids.filter_map(|id| db.get::<Spell>(id)).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect()
}

/// The record `id` of `provider` as an option, without its picture.
fn viewed(db: &RecordDb, l: Option<&Localizer>, flow: &ChargenFlow, provider: &str, id: &RecordId, name: &str, text: &str) -> ChargenOptionView {
    let facts = crate::chargen_windows::facts_of(db, l, flow, provider, id);
    ChargenOptionView { name: name.to_owned(), text: text.trim().to_owned(), picture: None, facts }
}

/// A step's options (module docs), without their pictures ([`picture`]). An option group of records: none yet (slice 4).
fn options_of(db: &RecordDb, l: Option<&Localizer>, flow: &ChargenFlow, step: &ChargenStep) -> Vec<(String, ChargenOptionView)> {
    let Some(StepSource::Host(provider)) = &step.source else { return Vec::new() };
    let option = |id: &RecordId, name: &str, text: &str| (id.as_str().to_owned(), viewed(db, l, flow, provider, id, name, text));
    let mut options: Vec<(String, ChargenOptionView)> = match provider.as_str() {
        "race" => {
            let playable = db.iter::<Race>().filter(|(_, r)| r.data.flags.contains(RaceFlags::PLAYABLE));
            playable.map(|(id, r)| option(id, &r.name, &r.description)).collect()
        }
        "class" => {
            let playable = db.iter::<Class>().filter(|(_, c)| c.data.flags.contains(ClassFlags::PLAYABLE));
            playable.map(|(id, c)| option(id, &c.name, &c.description)).collect()
        }
        "birthsign" => db.iter::<Birthsign>().map(|(id, b)| option(id, &b.name, &b.description)).collect(),
        "sex" => {
            // content: code (the sex provider's two answers)
            return ["female", "male"].map(|id| (id.to_owned(), ChargenOptionView { name: tr(l, &format!("chargen-sex-{id}")), ..ChargenOptionView::default() })).to_vec();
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

/// Each option gets the first of the step's picture files that the player's data has.
fn picture(world: &World, db: &RecordDb, step: &ChargenStep, options: &mut [(String, ChargenOptionView)]) {
    if step.pictures.is_empty() {
        return;
    }
    let (Some(vfs), Some(server)) = (world.get_resource::<mw_assets::SharedVfs>(), world.get_resource::<AssetServer>()) else { return };
    for (id, option) in options {
        let file = picture_file(db, step, id, |file| VfsPath::new(file).is_ok_and(|p| vfs.0.contains(&p)));
        option.picture = file.map(|file| server.load(format!("sf_ui_content://{file}")));
    }
}

/// The first of the step's picture files for the option `id` that is `there`. `{picture}`: what the option's record names, without
/// its ending; only signs name one.
pub(crate) fn picture_file(db: &RecordDb, step: &ChargenStep, id: &str, there: impl Fn(&str) -> bool) -> Option<String> {
    let named = match &step.source {
        Some(StepSource::Host(provider)) if provider == "birthsign" => db.get::<Birthsign>(&RecordId::new(id)).map(|b| b.texture.replace('\\', "/")),
        _ => None,
    };
    let named = named.unwrap_or_default();
    let bare = named.rsplit_once('.').map_or(named.as_str(), |(bare, _)| bare);
    step.picture_files(&[("id", id), ("picture", bare)]).find(|file| there(file))
}

/// The display name of the skill `index` (ESM order), if it is one.
fn skill_name(db: &RecordDb, index: i32) -> Option<String> {
    stat_name(db, mw_stats::SKILLS.get(usize::try_from(index).ok()?)?)
}

/// The race's skill bonuses: the skill and `+<n>`.
pub(crate) fn bonuses_of(db: &RecordDb, race: &Race) -> Vec<(String, String)> {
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
    bonuses.iter().filter(|(_, n)| *n != 0).filter_map(|(s, n)| Some((skill_name(db, *s as i32)?, format!("{n:+}")))).collect()
}

pub(crate) fn skills_of(db: &RecordDb, skills: [tes3::esp::SkillId; 5]) -> Vec<String> {
    skills.into_iter().filter_map(|s| skill_name(db, s as i32)).collect()
}

/// The class's favoured attributes.
pub(crate) fn attributes_of(db: &RecordDb, class: &Class) -> Vec<String> {
    let name = |a| stat_name(db, mw_stats::ATTRIBUTES.get(usize::try_from(a as i32).ok()?)?);
    [class.data.attribute1, class.data.attribute2].into_iter().filter_map(name).collect()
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
