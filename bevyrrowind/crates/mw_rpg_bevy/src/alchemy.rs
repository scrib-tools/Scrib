//! Brewing potions, the game's host (`docs/specs/crafting-adapter.md` "Alchemy", slice A2): Use on a mortar in the bag
//! opens a session, the player stages two to four ingredients, and a brew makes the potion's record and puts it in the
//! bag. The rules are `mw_crafting::alchemy`, the made records `crate::created`, the screen `crate::alchemy_screen`.
//!
//! - **Request in, event out:** [`AlchemyRequest`] changes the [`AlchemySession`] or brews; the answer is an
//!   [`AlchemyEvent`], kept as the session's `note` for the screen.
//! - **Staging moves nothing.** A slot names a stack of the bag; closing forgets it. A brew looks at every stack again.
//! - **Tools:** the best of each kind in the bag. They are never used up. Only the mortar must be there.
//! - **A brew:** per unit a seeded roll and one piece of each ingredient; a success adds a potion and uses the Alchemy
//!   skill. The rolls count the tries of the session's game as well as the tick, because the open screen stops the tick.
//! - **Refused** ([`Refusal`]), with nothing used up: no mortar, fewer than two ingredients, nothing in common, no name.
//!   `OpenMW` uses one of each ingredient up when they have nothing in common, and asks for the name first; here the
//!   suggested name is empty in that case, and the player is told the real reason.
//! - **The name** starts as the first effect the brewer can tell ([`Plan::suggested`]) and follows the ingredients until
//!   the player types one.
//! - **An object that opens [`STATION`]** (a record's `opens`, `use_outcome`) opens the same session by the same rules: the
//!   tools are still the bag's. A refusal is a toast.
//! - **Off** (`alchemy.enabled`) until the owner has seen it: a mortar then does nothing, such an object says so.
//!
//! Behaviour from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/mwmechanics/alchemy.cpp` (`create`,
//! `createSingle`, `getReadyStatus`) and `apps/openmw/mwworld/actionalchemy.cpp` (not in a fight).

use std::borrow::Cow;
use std::ops::{Deref, DerefMut};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemParam, SystemState};
use bevy_log::{info, warn};
use mw_crafting::alchemy::{self, EffectArg, EffectUse, PotionIn, PotionOut, Tools};
use mw_crafting::brewing::{Brewing, POTION};
use mw_effects::{effect_label, flag};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_stats::attr;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_crafting::{Refusal as NotStaged, Staged, Way};
use sf_effects_bevy::sf_effects::{RollSeed, roll};
use sf_records::RecordId;
use sf_rpg::{Attrs, Inventory, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTick, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_ui::Localizer;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::{CraftScreenEvent, InventoryOutcome, ListPicture, ScreenSystems};
use tes3::esp::{Apparatus, Ingredient};

use crate::alchemy_screen;
use crate::character_sheet::{stat_name, text};
use crate::dialogue::Rpg;
use crate::effects::MwEffectsRes;
use crate::fight_gate::FightGate;
use crate::inventory_ui::CarryRecords;
use crate::magic_window::{say, unmarked};
use crate::stats::MwStats;
use crate::use_outcome::{Texts, UseScreenAsked, add_screen, toast};
use crate::window_work::{WindowWork, came};

/// Salt bit of a brew's rolls, apart from a drink's and a meal's (`item_use`).
const BREW_SEED_SALT: u64 = 1 << 61; // tunables: const (seed layout)

/// The ESM index of the Alchemy skill.
const ALCHEMY: usize = 16; // tunables: const (ESM skill order, `mw_stats::SKILLS`)

/// The skill's use for a potion made (`loadskil.hpp` 59-64: `CreatePotion`).
const CREATE_POTION: u8 = 0; // tunables: const (ESM order of a skill's uses)

/// The name of brewing in a record's `opens`.
pub const STATION: &str = "alchemy";

/// `alchemy.enabled`: brewing is offered.
pub const ENABLED: Def<bool> = def!(bool "alchemy.enabled" = false)
    .help("A mortar in the bag or a brewing table opens the brewing screen; off: neither it nor a brewing table can be used")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The alchemy tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The tunables' live values.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlchemySettings {
    pub enabled: bool,
}

/// A player's session opens ([`AlchemyDoor`]).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlchemyOpen {
    pub player: PlayerId,
}

/// What the player asks of the open session.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum AlchemyRequest {
    /// This stack of the bag in the first free slot.
    Fill(StackId),
    /// Slot `n` empty again.
    Clear(usize),
    /// The potion's name.
    Name(String),
    /// How many to brew; a brew makes at most as many as the ingredients are enough for.
    Count(u32),
    Brew,
    Close,
}

/// Why nothing was brewed or staged; nothing is used up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoMortar,
    TooFew,
    NothingInCommon,
    NoName,
    /// Four ingredients are staged.
    Full,
    /// The potion cannot be made here (no player sheet, or its record cannot be stored); the log says why.
    Impossible,
}

/// What came of a request.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum AlchemyEvent {
    Refused(Refusal),
    /// `made` of `tried` potions; none made: no record.
    Brewed { made: u32, tried: u32, potion: Option<RecordId> },
}

/// The open session; [`AlchemySession::open`] is `None` while nobody brews.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct AlchemySession {
    pub open: Option<Brew>,
    /// Tries so far this run: the rolls of two brews in one tick differ (module docs).
    tries: u32,
}

/// What is staged ([`Staged`]: the stacks in slot order, and how many to brew), and the potion's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brew {
    pub staged: Staged,
    pub name: String,
    /// The player typed the name: it no longer follows the ingredients.
    typed: bool,
    /// What came of the last request.
    pub note: Option<AlchemyEvent>,
}

impl Deref for Brew {
    type Target = Staged;

    fn deref(&self) -> &Staged {
        &self.staged
    }
}

impl DerefMut for Brew {
    fn deref_mut(&mut self) -> &mut Staged {
        &mut self.staged
    }
}

/// What the staged ingredients would make.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Staged ingredients that are in the bag.
    pub ingredients: Vec<RecordId>,
    pub shared: Vec<EffectUse>,
    pub potion: PotionOut,
    pub factor: f32,
    /// Percent.
    pub chance: u32,
    /// How many the ingredients are enough for.
    pub most: u32,
    /// The first effect the brewer can tell, in words; a neutral word when they can tell none; empty without any.
    pub suggested: String,
    pub refusal: Option<Refusal>,
}

/// After the stats, the records and the item use (`inventory_ui::add`).
pub fn add(app: &mut App) {
    add_screen(app, STATION);
    app.init_resource::<AlchemySettings>()
        .init_resource::<AlchemySession>()
        .register_tunables(TUNABLES)
        .add_message::<AlchemyOpen>()
        .add_message::<AlchemyRequest>()
        .add_message::<AlchemyEvent>()
        .add_message::<PlaySound>()
        .add_message::<StatCommand>()
        .add_message::<CraftScreenEvent>()
        .configure_sets(Update, WindowWork::Alchemy.run_if(at_work))
        .add_systems(
            Update,
            (use_station, open_session, apply_requests)
                .chain()
                .after(crate::item_use::apply_item_use)
                .after(ScreenSystems::Input)
                .before(crate::inventory_ui::sync_open)
                .in_set(WindowWork::Alchemy),
        );
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut AlchemySettings, v| s.enabled = v);
}

/// Whether the window's systems, the screen's too, have something to do: a session or its screen is there, or something came
/// for them ([`crate::window_work`]).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn at_work(
    session: Res<AlchemySession>,
    stack: Option<Res<ScreenStackRes>>,
    mut stations: MessageReader<UseScreenAsked>,
    mut asks: MessageReader<AlchemyOpen>,
    mut events: MessageReader<CraftScreenEvent>,
    mut requests: MessageReader<AlchemyRequest>,
) -> bool {
    let asked = came(&mut stations) | came(&mut asks) | came(&mut events) | came(&mut requests);
    asked || session.open.is_some() || stack.is_some_and(|s| s.0.is_open(alchemy_screen::ALCHEMY))
}

/// Who may start brewing: `item_use` asks it when the player uses a tool.
#[derive(SystemParam)]
pub struct AlchemyDoor<'w, 's> {
    settings: Option<Res<'w, AlchemySettings>>,
    fight: FightGate<'w, 's>,
    opened: MessageWriter<'w, AlchemyOpen>,
}

impl AlchemyDoor<'_, '_> {
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.enabled)
    }

    /// Opens a session for `player`, unless somebody is fighting them.
    pub fn open(&mut self, player: PlayerId) -> InventoryOutcome {
        if self.fight.fighting() {
            return InventoryOutcome::Refused("alchemy-refuse-combat".to_owned());
        }
        self.opened.write(AlchemyOpen { player });
        InventoryOutcome::Used
    }
}

/// Everything a brew reads.
#[derive(SystemParam)]
pub struct Brewer<'w, 's> {
    records: CarryRecords<'w>,
    rpg: Res<'w, Rpg>,
    pub session: Res<'w, AlchemySession>,
    stats: Option<Res<'w, MwStats>>,
    effects: Option<Res<'w, MwEffectsRes>>,
    localizer: Option<Res<'w, UiLocalizer>>,
    sheets: Query<'w, 's, (&'static PlayerCharacter, &'static Stats)>,
}

impl Brewer<'_, '_> {
    pub(crate) fn words(&self) -> Option<&Localizer> {
        self.localizer.as_deref().map(|l| &l.0)
    }

    pub(crate) fn db(&self) -> &sf_records::RecordDb {
        self.records.db()
    }

    fn bag(&self) -> &Inventory {
        self.rpg.state.pc.loadout.inventory()
    }

    /// How ingredients go in; without a record, as in Morrowind.
    pub(crate) fn way(&self) -> Cow<'_, Way> {
        self.db().get(&RecordId::new(alchemy::WAY)).map_or_else(|| Cow::Owned(alchemy::usual_way()), Cow::Borrowed)
    }

    /// The bag's ingredients: stack, record, pieces.
    pub(crate) fn ingredients(&self) -> impl Iterator<Item = (StackId, &RecordId, &Ingredient, u32)> {
        self.bag().stacks().iter().filter_map(|s| Some((s.id, &s.item, self.db().get::<Ingredient>(&s.item)?, s.count)))
    }

    fn tools(&self) -> Tools {
        let mut tools = Tools::default();
        for stack in self.bag().stacks() {
            if let Some(tool) = self.db().get::<Apparatus>(&stack.item) {
                tools.offer(tool.data.apparatus_type, tool.data.quality);
            }
        }
        tools
    }

    /// The player's Alchemy, Intelligence and Luck.
    fn skill(&self) -> Option<(f32, f32, f32)> {
        let stats = self.stats.as_ref()?;
        let sheet = self.sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s)?;
        let (view, idx) = (sheet.view(&stats.table.table), &stats.table.idx);
        let attribute = |a: usize| view.modified(idx.attributes[a]);
        Some((view.modified(idx.skills[ALCHEMY]), attribute(attr::INTELLIGENCE), attribute(attr::LUCK)))
    }

    /// Whether the player can tell the effect in place `index` (of the shared ones).
    pub(crate) fn tells(&self, index: usize) -> bool {
        let wort = self.stats.as_ref().map(|s| s.gmst.wort_chance_value);
        self.skill().zip(wort).is_some_and(|((alchemy, ..), wort)| alchemy::revealed(index, alchemy, wort))
    }

    /// The effects of `ingredient` the player can tell, `None` for one they cannot (`effectsDescription` 606-634: one
    /// more for each step of `fWortChanceValue`).
    #[allow(clippy::cast_precision_loss, reason = "four effects")]
    pub(crate) fn known_effects(&self, ingredient: &Ingredient) -> Vec<Option<EffectUse>> {
        let Some(fx) = &self.effects else { return Vec::new() };
        let wort = self.stats.as_ref().map(|s| s.gmst.wort_chance_value);
        let steps = self.skill().zip(wort).map(|((alchemy, ..), wort)| (alchemy, wort));
        (0..ingredient.data.effects.len())
            .filter_map(|i| {
                let key = alchemy::effect_at(&fx.0, ingredient, i)?;
                Some(steps.is_some_and(|(alchemy, wort)| alchemy >= wort * (i + 1) as f32).then_some(key))
            })
            .collect()
    }

    /// An effect in the game's words, with the skill or attribute it works on.
    pub(crate) fn effect_name(&self, key: EffectUse) -> String {
        let (db, l) = (self.db(), self.words());
        let effect = effect_label(key.effect).map(|label| text(db, l, label, &[])).unwrap_or_default();
        let stat = self.stats.as_ref().and_then(|s| {
            let (table, idx) = (&s.table.table, &s.table.idx);
            let stat = match key.arg {
                EffectArg::None => None,
                EffectArg::Skill(n) => idx.skills.get(usize::try_from(n).ok()?),
                EffectArg::Attribute(n) => idx.attributes.get(usize::try_from(n).ok()?),
            };
            stat.map(|i| stat_name(db, l, table.def(*i)))
        });
        match stat {
            Some(stat) => say(l, "magic-effect-stat", &[("effect", effect.into()), ("stat", stat.into())]),
            None => effect,
        }
    }

    /// The effect's picture.
    pub(crate) fn effect_picture(&self, key: EffectUse) -> Option<ListPicture> {
        crate::magic_window::effect_picture(&self.effects.as_ref()?.0.info(key.effect)?.presentation.icon)
    }

    /// Whether the effect has a strength and a time worth telling.
    pub(crate) fn measured(&self, key: EffectUse) -> (bool, bool) {
        let info = self.effects.as_ref().and_then(|fx| fx.0.info(key.effect));
        info.map_or((false, false), |i| (!i.has(flag::NO_MAGNITUDE), !i.has(flag::NO_DURATION)))
    }

    /// What `brew` would make with the bag as it is now.
    #[must_use]
    pub fn plan(&self, brew: &Brew) -> Plan {
        let staged: Vec<_> = brew.slots.iter().filter_map(|slot| self.ingredients().find(|(id, ..)| id == slot)).collect();
        let tools = self.tools();
        let mut plan = Plan {
            ingredients: staged.iter().map(|(_, item, ..)| (*item).clone()).collect(),
            most: brew.most(self.bag()),
            ..Plan::default()
        };
        let (Some(fx), Some(stats), Some((skill, intelligence, luck))) = (&self.effects, &self.stats, self.skill()) else {
            plan.refusal = Some(Refusal::Impossible);
            return plan;
        };
        plan.factor = alchemy::factor(skill, intelligence, luck);
        plan.shared = alchemy::shared_effects(&fx.0, &staged.iter().map(|(_, _, i, _)| *i).collect::<Vec<_>>());
        plan.potion = alchemy::potion(&PotionIn { factor: plan.factor, tools, shared: &plan.shared, fx: &fx.0, gmst: &stats.gmst });
        plan.chance = alchemy::chance(plan.factor, &plan.potion);
        plan.suggested = match (plan.shared.first(), plan.shared.iter().enumerate().find(|(i, _)| self.tells(*i))) {
            (_, Some((_, key))) => unmarked(self.effect_name(*key)),
            (Some(_), None) => say(self.words(), "alchemy-name-unknown", &[]),
            (None, None) => String::new(),
        };
        plan.refusal = if tools.mortar.is_none() {
            Some(Refusal::NoMortar)
        } else if brew.ready(&self.way(), self.bag()).is_err() {
            Some(Refusal::TooFew)
        } else if plan.shared.is_empty() {
            Some(Refusal::NothingInCommon)
        } else if brew.name.trim().is_empty() {
            Some(Refusal::NoName)
        } else {
            None
        };
        plan
    }
}

/// The player used an object that opens [`STATION`] (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn use_station(mut asked: MessageReader<UseScreenAsked>, mut door: AlchemyDoor, mut texts: Texts) {
    let Some(ask) = asked.read().filter(|a| a.screen == STATION).last() else { return };
    let outcome = if door.enabled() { door.open(ask.player) } else { InventoryOutcome::Refused("inventory-refuse-cannot".to_owned()) };
    if let InventoryOutcome::Refused(why) = outcome {
        toast(&mut texts, &why);
    }
}

/// An [`AlchemyOpen`] of the host player starts an empty session; one that is open goes on (Use repeats while held).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn open_session(mut asks: MessageReader<AlchemyOpen>, mut session: ResMut<AlchemySession>) {
    if asks.read().any(|a| a.player == PlayerId::HOST) && session.open.is_none() {
        session.open = Some(Brew::default());
    }
}

/// Host side of [`AlchemyRequest`] (module docs). Requests without a session do nothing.
pub fn apply_requests(
    world: &mut World,
    reader: &mut SystemState<MessageReader<'static, 'static, AlchemyRequest>>,
    brewers: &mut SystemState<Brewer<'static, 'static>>,
) {
    let requests: Vec<_> = reader.get_mut(world).map(|mut r| r.read().cloned().collect()).unwrap_or_default();
    for request in requests {
        let Some(mut brew) = world.resource::<AlchemySession>().open.clone() else { continue };
        if request == AlchemyRequest::Close {
            world.resource_mut::<AlchemySession>().open = None;
            continue;
        }
        // Other ingredients: another suggested name. An emptied name stays empty until then, so it can be typed anew.
        let renames = matches!(request, AlchemyRequest::Fill(_) | AlchemyRequest::Clear(_) | AlchemyRequest::Brew);
        let mut event = None;
        match request {
            AlchemyRequest::Fill(stack) => {
                let Ok(brewer) = brewers.get(world) else { continue };
                let is_ingredient = |item: &RecordId| brewer.db().get::<Ingredient>(item).is_some();
                // Else not in the bag, not an ingredient, or its twin is staged: the screen offers none of these.
                if brew.staged.add(&brewer.way(), brewer.bag(), stack, is_ingredient) == Err(NotStaged::Full) {
                    event = Some(AlchemyEvent::Refused(Refusal::Full));
                }
            }
            AlchemyRequest::Clear(slot) => brew.remove(slot),
            AlchemyRequest::Close => {}
            AlchemyRequest::Name(name) => (brew.typed, brew.name) = (!name.trim().is_empty(), name),
            AlchemyRequest::Count(count) => brew.count = count,
            AlchemyRequest::Brew => event = Some(make(world, brewers, &brew)),
        }
        let Ok(brewer) = brewers.get(world) else { continue };
        // A stack that is used up leaves its slot, and the count is one the rest is enough for.
        brew.settle(brewer.bag());
        let plan = brewer.plan(&brew);
        if renames && !brew.typed {
            brew.name = plan.suggested;
        }
        brew.note.clone_from(&event);
        world.resource_mut::<AlchemySession>().open = Some(brew);
        if let Some(event) = event {
            world.write_message(event);
        }
    }
}

/// One Brew: `brew.count` tries, at most as many as the bag is enough for (module docs).
fn make(world: &mut World, brewers: &mut SystemState<Brewer<'static, 'static>>, brew: &Brew) -> AlchemyEvent {
    let impossible = AlchemyEvent::Refused(Refusal::Impossible);
    let Ok(brewer) = brewers.get(world) else { return impossible };
    let plan = brewer.plan(brew);
    if let Some(refusal) = plan.refusal {
        return AlchemyEvent::Refused(refusal);
    }
    let brewing = brewer.db().get::<Brewing>(&RecordId::new(POTION)).cloned().unwrap_or_default();
    let ingredients: Vec<&Ingredient> = plan.ingredients.iter().filter_map(|i| brewer.db().get(i)).collect();
    let record = alchemy::potion_record(brew.name.trim(), &ingredients, &plan.potion, &brewing.looks);
    let skill = brewer.stats.as_ref().map(|s| s.table.idx.skills[ALCHEMY]);

    let tick = world.get_resource::<StatTick>().map_or(0, |t| t.0);
    let tried = brew.count.clamp(1, plan.most.max(1));
    let first = {
        let mut session = world.resource_mut::<AlchemySession>();
        let first = session.tries;
        session.tries = first.wrapping_add(tried);
        first
    };
    let succeeds = |n: u32| {
        let seed = RollSeed((u64::from(tick) << 32) | BREW_SEED_SALT | u64::from(first.wrapping_add(n)));
        alchemy::brew_one(plan.factor, &plan.potion, percent(roll(seed, 0, 0)))
    };
    let made = (0..tried).map(|n| u32::from(succeeds(n))).sum::<u32>();

    // The record first: without it nothing is used up.
    let potion = match (made > 0).then(|| crate::created::get_or_create(world, "ALCH", POTION, &record)).transpose() {
        Ok(potion) => potion,
        Err(e) => {
            warn!("brew: {e}");
            return impossible;
        }
    };
    let loadout = &mut world.resource_mut::<Rpg>().state.pc.loadout;
    for (slot, pieces) in brew.costs(tried) {
        if let Err(e) = loadout.take(slot, pieces) {
            warn!("brew: {slot:?}: {e:?}");
        }
    }
    if let Some(Err(e)) = potion.as_ref().map(|id| loadout.add(id.clone(), made, Attrs::new())) {
        warn!("brew: {potion:?} not added: {e:?}");
    }
    if let (Some(skill), 1..) = (skill, made) {
        let uses = vec![StatOp::UseSkill { skill, use_kind: CREATE_POTION, scale: 1.0 }; made as usize];
        world.write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, uses));
    }
    if let Some(cue) = if made > 0 { brewing.made } else { brewing.failed } {
        world.write_message(PlaySound { cue, at: SoundAt::Listener });
    }
    info!("brew: {made} of {tried} ({} %), {:?}", plan.chance, potion);
    AlchemyEvent::Brewed { made, tried, potion }
}

/// A roll in [0, 1) as 0 to 99 (`Misc::Rng::roll0to99`).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a roll in [0, 1) times 100")]
pub(crate) fn percent(roll: f32) -> u32 {
    ((roll * 100.0) as u32).min(99)
}
