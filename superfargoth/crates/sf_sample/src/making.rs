//! Making: a table (`records/making.ron`) placed by the level is used, the engine's making screen (`sf_ui_screens::craft_screen`)
//! opens, and what the player throws together comes out as an item with its powers on it. The rules are the engine's
//! (`sf_crafting`); here are the table, the maker and the words. What is staged lives on the screen: closed, it is forgotten.
//! For a save: [`Book`], the notebook. Without the window: `pot.rs`.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_crafting::{Done, Maker, Making, Notebook, Outcome, Refusal, Staged, Traits, What};
use sf_death_bevy::DeathSystems;
use sf_interaction_bevy::sf_interaction::{Frame, TagId};
use sf_interaction_bevy::{ActivationSystems, IndexChange, InteractionData, UseApproved};
use sf_level::{Material, Shape};
use sf_physics_bevy::Physics;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, Attrs, StackId};
use sf_ui::{FluentArgs, Localizer};
use sf_ui_bevy::{UiCommands, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{CraftIntent, CraftItemView, CraftPageView, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftSlotView, ListDetail, ScreenSystems};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;

use crate::death::alive;
use crate::items::{self, Belongings, Items, Look};
use crate::usable::{Usable, Usables};
use crate::{ActiveLevel, Feel};

/// The record kind of a table.
pub const TABLE_KIND: &str = "sample.table";
/// The verb that opens the screen; its key and words are records.
const MAKE: &str = "make"; // content: code (the verb this module runs)
const SCREEN: &str = "making"; // content: code (the screen this module fills)

/// Where things are made (`sample.table`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub shape: Shape,
    #[serde(default)]
    pub material: Material,
    /// What the prompt calls it: a key of `l10n/`, or the words themselves.
    pub name: String,
    /// The `sf.interact.def` whose verbs it offers.
    pub interact: String,
    /// The `sf.craft.way` it works by.
    pub way: String,
    /// How much stronger what is made here gets; 1 changes nothing.
    #[serde(default = "even")]
    pub factor: f32,
    /// How near a thing lies that can go in too, from the foot of the table's middle; meters. 0: nothing that lies there.
    #[serde(default)]
    pub near: f32,
}

const fn even() -> f32 {
    1.0 // tunables: const (a factor that changes nothing)
}

/// Every kind of table, and the records of making.
#[derive(Resource)]
pub(crate) struct Tables {
    pub tables: BTreeMap<RecordId, Table>,
    pub making: Making,
}

impl Tables {
    /// # Errors
    /// A record of making is wrong, or names what is not there; the message names it.
    pub fn read(records: &RecordDb, items: &Items) -> Result<Self, String> {
        let (making, issues) = Making::build(records);
        if !issues.is_empty() {
            return Err(issues.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
        }
        let traits = records.iter::<Traits>().map(|(id, _)| (id, id.clone()));
        let named = records.iter::<Outcome>().flat_map(|(id, o)| {
            let needs = o.needs.iter().flat_map(|n| &n.any).filter_map(|w| if let What::Item(item) = w { Some(item) } else { None });
            needs.chain([&o.item]).map(move |item| (id, RecordId::new(item)))
        });
        if let Some((id, item)) = traits.chain(named).find(|(_, item)| !items.0.contains_key(item)) {
            return Err(format!("making, `{id}`: there is no item `{item}`"));
        }
        if let Some((id, page)) = items.0.iter().filter_map(|(id, i)| Some((id, i.page.as_ref()?))).find(|(_, p)| making.page(&RecordId::new(p)).is_none()) {
            return Err(format!("{id}: `page` names no page: `{page}`"));
        }
        let tables: BTreeMap<_, _> = records.iter::<Table>().map(|(id, t)| (id.clone(), t.clone())).collect();
        for (id, table) in &tables {
            let Some(way) = making.way(&RecordId::new(&table.way)) else { return Err(format!("{id}: `way` names no way of making: `{}`", table.way)) };
            if way.otherwise.is_none() {
                return Err(format!("{id}: the way `{}` has no `otherwise`, so not everything put in gives something", table.way));
            }
            if !(table.factor.is_finite() && table.factor > 0.0) {
                return Err(format!("{id}: `factor` is more than 0"));
            }
            if !(table.near.is_finite() && table.near >= 0.0) {
                return Err(format!("{id}: `near` is 0 or more"));
            }
        }
        Ok(Self { tables, making })
    }
}

/// What the player has learned of making.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Book(pub Notebook);

/// A table that stands in the level.
#[derive(Component)]
pub(crate) struct Stands {
    pub placement: PlacementId,
    pub at: WorldPos,
    pub way: RecordId,
    pub factor: f32,
    pub near: f32,
}

/// Reads the page that `item` is into the notebook; what the player is told of it. `None`: it is no page.
pub(crate) fn read(item: &RecordId, items: &Items, making: &Tables, book: &mut Book, strings: &Localizer) -> Option<String> {
    let (words, making) = (Words { strings, items }, &making.making);
    let id = RecordId::new(items.0.get(item)?.page.as_ref()?);
    let page = making.page(&id)?;
    let new = book.0.find(making, &id);
    let on_it: Vec<_> = page.items.iter().map(|i| RecordId::new(i)).collect();
    let written = book.0.page(&RecordId::new(&page.way), &on_it)?;
    let mut told = FluentArgs::new();
    told.set("item", words.outcome(making, &written.outcome));
    Some(strings.format(if new { "page-new" } else { "page-known" }, Some(&told)).into_owned())
}

/// On the open screen: the table, what is in the places, and what came of the last thing done.
#[derive(Component)]
struct AtTable {
    way: RecordId,
    factor: f32,
    staged: Staged,
    note: String,
}

/// The systems of an open screen.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MakingSystems;

pub(crate) fn add(app: &mut App, tables: Tables) {
    app.insert_resource(tables).init_resource::<Book>();
}

pub(crate) fn add_window(app: &mut App) {
    app.add_systems(Update, open.run_if(asked).run_if(alive).in_set(MakingSystems).after(DeathSystems).after(ActivationSystems::Default).before(ScreenSystems::Spawn))
        .add_systems(Update, (act, show).chain().run_if(any_with_component::<AtTable>).in_set(MakingSystems).after(ScreenSystems::Input).before(ScreenSystems::Sync));
}

/// The level's tables at their places.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn stand(
    mut commands: Commands,
    level: Res<ActiveLevel>,
    tables: Res<Tables>,
    active: Res<ActiveWorldspace>,
    mut data: ResMut<InteractionData>,
    mut physics: ResMut<Physics>,
    mut usables: ResMut<Usables>,
    mut index: MessageWriter<IndexChange>,
) {
    let Some(ws) = &active.0 else { return };
    for (id, placement, at) in items::placed(&level.0) {
        let Some(table) = tables.tables.get(&id) else { continue };
        let frame = Frame { translation: WorldPos::ORIGIN.delta_f32(at.pos), rotation: at.rotation };
        let mut usable = Usable::new(None, placement, frame, &table.shape);
        (usable.body, usable.name) = (items::solid(&mut physics, ws, &table.shape, at), Some(table.name.clone()));
        usables.0.push(usable);
        let stands = Stands { placement, at: at.pos, way: RecordId::new(&table.way), factor: table.factor, near: table.near };
        let look = Look { shape: table.shape.clone(), material: table.material };
        let place = Transform::from_translation(frame.translation).with_rotation(frame.rotation);
        let owner = commands.spawn((Name::new(id.to_string()), look, stands, place, Visibility::default())).id();
        items::offer(&mut data, &mut index, (TABLE_KIND, &table.interact), placement, frame, owner);
    }
}

fn asked(mut uses: MessageReader<UseApproved>) -> bool {
    uses.read().any(|u| u.verb == Some(TagId::of(MAKE)))
}

fn open(mut commands: Commands, mut uses: MessageReader<UseApproved>, tables: Query<&Stands>, mut screens: UiCommands) {
    let Some(last) = uses.read().filter(|u| u.verb == Some(TagId::of(MAKE))).last() else { return };
    let Some(table) = tables.iter().find(|t| t.placement.0 == last.activation.target.0) else { return };
    let at = AtTable { way: table.way.clone(), factor: table.factor, staged: Staged::default(), note: String::new() };
    match screens.push(SCREEN) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(SCREEN.into()), CraftScreen::default(), at)),
        Err(e) => error!("no making screen: {e}"),
    }
}

/// A page's number on the screen: what stands on it, so it stays when another page comes.
fn key(items: &[RecordId]) -> u64 {
    let mut hasher = DefaultHasher::new();
    items.hash(&mut hasher);
    hasher.finish()
}

/// What the player asks for on the screen.
#[allow(clippy::too_many_arguments)] // system parameters
fn act(
    mut events: MessageReader<CraftScreenEvent>,
    mut open: Query<&mut AtTable>,
    tables: Res<Tables>,
    feel: Res<Feel>,
    items: Res<Items>,
    strings: Res<UiLocalizer>,
    mut has: ResMut<Belongings>,
    mut book: ResMut<Book>,
) {
    let (making, words) = (&tables.making, Words { strings: &strings.0, items: &items });
    for event in events.read() {
        let Ok(mut at) = open.get_mut(event.screen) else { continue };
        let at = &mut *at;
        let Some(way) = making.way(&at.way) else { continue };
        let fits = |item: &RecordId| making.fits(way, item);
        let bag = &has.0.loadout;
        let done = match &event.intent {
            CraftIntent::Add(stack) => u32::try_from(*stack).map_err(|_| Refusal::Gone).and_then(|id| at.staged.add(way, bag.inventory(), StackId(id), fits)),
            CraftIntent::Page(page) => {
                let page = book.0.pages().find(|(w, items, _)| **w == at.way && key(items) == *page);
                page.ok_or(Refusal::Gone).and_then(|(_, items, _)| at.staged.fill(way, bag, items, fits))
            }
            CraftIntent::Make => {
                let maker = Maker { skill: feel.skill, table: at.factor };
                at.staged.make(making, &at.way, maker, &mut has.0.loadout, &mut book.0).map(|done| {
                    at.note = words.made(&done);
                    info!("{}", at.note);
                })
            }
            CraftIntent::Taste(stack) => u32::try_from(*stack).map_err(|_| Refusal::Gone).and_then(|id| {
                let (item, tag) = at.staged.taste(making, &at.way, StackId(id), &mut has.0.loadout, &mut book.0)?;
                let mut learned = FluentArgs::new();
                learned.set("item", words.item(&item));
                learned.set("trait", words.of_trait(tag.as_str()));
                at.note = words.strings.format("making-learned", Some(&learned)).into_owned();
                info!("{}", at.note);
                Ok(())
            }),
            CraftIntent::Remove(place) => {
                at.staged.remove(*place);
                Ok(())
            }
            CraftIntent::Less => {
                at.staged.count = at.staged.count.saturating_sub(1);
                Ok(())
            }
            CraftIntent::More => {
                at.staged.count = at.staged.count.saturating_add(1);
                Ok(())
            }
            CraftIntent::Name(_) => Ok(()),
        };
        match done {
            Err(why) => at.note = words.refused(why),
            Ok(()) if !matches!(event.intent, CraftIntent::Make | CraftIntent::Taste(_)) => at.note.clear(),
            Ok(()) => {}
        }
        at.staged.settle(has.0.loadout.inventory());
    }
}

/// The open screen follows the places, the bag, the notebook and the maker.
fn show(mut screens: Query<(Ref<AtTable>, &mut CraftScreen)>, tables: Res<Tables>, feel: Res<Feel>, items: Res<Items>, strings: Res<UiLocalizer>, has: Res<Belongings>, book: Res<Book>) {
    let words = Words { strings: &strings.0, items: &items };
    for (at, mut screen) in &mut screens {
        if at.is_changed() || has.is_changed() || book.is_changed() || feel.is_changed() {
            screen.model = model(&at, &tables.making, feel.skill, &words, &has, &book.0).unwrap_or_default();
        }
    }
}

fn model(at: &AtTable, making: &Making, skill: f32, words: &Words, has: &Belongings, book: &Notebook) -> Option<CraftScreenModel> {
    let (way, bag) = (making.way(&at.way)?, &has.0.loadout);
    let (stock, fits) = (bag.inventory(), |item: &RecordId| making.fits(way, item));
    let (costs, staged) = (at.staged.costs(1), at.staged.items(stock));
    let left = stock.stacks().iter().filter(|s| fits(&s.item) && (way.twins || !staged.contains(&s.item))).filter_map(|s| {
        let left = s.count - costs.iter().find(|(id, _)| *id == s.id).map_or(0, |(_, n)| *n).min(s.count);
        let notes = [words.traits(making, book, &s.item), words.powers(making, &s.attrs)].into_iter().filter(|t| !t.is_empty()).collect();
        let taste = way.taste.is_some() && book.untold(making, &s.item).is_some();
        (left > 0).then(|| CraftItemView {
            key: s.id.0.into(),
            name: words.item(&s.item),
            value: left.to_string(),
            detail: ListDetail { notes, ..ListDetail::default() },
            taste,
            ..CraftItemView::default()
        })
    });
    let mut pages: Vec<_> = book.pages().filter(|(w, ..)| **w == at.way).map(|(_, items, page)| {
        let name = words.outcome(making, &page.outcome);
        let text = items.iter().map(|i| words.item(i)).collect::<Vec<_>>().join(", ");
        CraftPageView { key: key(items), name, text, ready: Staged::default().fill(way, bag, items, fits).is_ok() }
    }).collect();
    pages.sort_by(|a, b| (&a.name, &a.text).cmp(&(&b.name, &b.text)));
    let mut slots: Vec<_> = staged.iter().map(|item| CraftSlotView { text: words.item(item), filled: true, ..CraftSlotView::default() }).collect();
    slots.resize_with(usize::from(way.places).max(slots.len()), || CraftSlotView { text: words.say("making-empty"), ..CraftSlotView::default() });
    let ready = at.staged.ready(way, stock);
    let made = making.mix(&at.way, &staged, Maker { skill, table: at.factor }).filter(|_| ready.is_ok());
    // An unknown result is one "?", whatever hides behind it: neither how many pieces nor how many powers.
    let result = made.map_or_else(Vec::new, |made| {
        let expected = book.expect(making, &at.way, &staged, &made);
        let thing = if expected.outcome.is_some() { words.pieces(&made.item, made.amount) } else { words.say("making-unknown") };
        std::iter::once(thing).chain(expected.powers.iter().flatten().map(|(id, strength)| words.power(making, id, *strength))).collect()
    });
    let most = at.staged.most(stock);
    let mut times = FluentArgs::new();
    times.set("count", at.staged.count);
    times.set("most", most);
    Some(CraftScreenModel {
        heading: words.say(&way.label),
        items_title: words.say("making-items"),
        items: left.collect(),
        no_items: words.say("making-no-items"),
        taste_label: way.taste.as_deref().map_or_else(String::new, |t| words.say(t)),
        pages_title: words.say("making-pages"),
        pages,
        slots_title: words.say("making-slots"),
        slots,
        result_title: words.say("making-result"),
        result: ListDetail { notes: result, ..ListDetail::default() },
        amount: words.strings.format("making-times", Some(&times)).into_owned(),
        less: at.staged.count > 1,
        more: at.staged.count < most,
        note: if at.note.is_empty() { ready.err().map_or_else(String::new, |why| words.refused(why)) } else { at.note.clone() },
        make_label: words.say("making-make"),
        add_label: words.say("making-add"),
        remove_label: words.say("making-remove"),
        ready: ready.is_ok(),
        ..CraftScreenModel::default()
    })
}

pub(crate) struct Words<'a> {
    pub strings: &'a Localizer,
    pub items: &'a Items,
}

impl Words<'_> {
    pub fn say(&self, key: &str) -> String {
        self.strings.text(key).unwrap_or_else(|| key.to_owned())
    }

    pub fn item(&self, id: &RecordId) -> String {
        self.items.0.get(id).map_or_else(|| id.to_string(), |i| self.say(&i.name))
    }

    /// What comes out, by its item.
    fn outcome(&self, making: &Making, id: &RecordId) -> String {
        making.outcome(id).map_or_else(|| id.to_string(), |o| self.item(&RecordId::new(&o.item)))
    }

    fn pieces(&self, id: &RecordId, n: u32) -> String {
        if n == 1 { self.item(id) } else { format!("{} ({n})", self.item(id)) }
    }

    pub fn made(&self, done: &Done) -> String {
        format!("{} {}", self.say("making-made"), self.pieces(&done.made.item, done.pieces))
    }

    /// Trait `a.b` is called `trait-a-b`.
    fn of_trait(&self, tag: &str) -> String {
        self.strings.text(&format!("trait-{}", tag.replace('.', "-"))).unwrap_or_else(|| tag.to_owned())
    }

    /// What `item` is, as far as the player knows.
    fn traits(&self, making: &Making, book: &Notebook, item: &RecordId) -> String {
        let all = making.traits(item).into_iter().flat_map(|t| t.0.keys());
        all.map(|t| if book.known(item).any(|k| k == t) { self.of_trait(t.as_str()) } else { self.say("making-unknown") }).collect::<Vec<_>>().join(", ")
    }

    fn power(&self, making: &Making, id: &RecordId, strength: f32) -> String {
        let label = making.power(id).map_or(id.as_str(), |p| p.label.as_str());
        let mut args = FluentArgs::new();
        args.set("amount", (f64::from(strength) * 100.0).round() / 100.0);
        self.strings.format(label, Some(&args)).into_owned()
    }

    /// What the powers on a stack are; empty: it has none.
    pub fn powers(&self, making: &Making, attrs: &Attrs) -> String {
        let powers = attrs.iter().filter_map(|(id, value)| match value {
            AttrValue::Float(strength) if making.power(id).is_some() => Some(self.power(making, id, *strength)),
            _ => None,
        });
        powers.collect::<Vec<_>>().join(", ")
    }

    pub fn refused(&self, why: Refusal) -> String {
        self.say(match why {
            Refusal::Full => "making-full",
            Refusal::Twin => "making-twin",
            Refusal::Unfit | Refusal::NoWay => "making-unfit",
            Refusal::Gone => "making-gone",
            Refusal::TooFew => "making-too-few",
            Refusal::NoRoom => "making-no-room",
            Refusal::Known => "making-known",
        })
    }
}
