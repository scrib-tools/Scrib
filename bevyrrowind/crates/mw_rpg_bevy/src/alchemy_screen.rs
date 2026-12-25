//! The brewing screen (`docs/specs/crafting-adapter.md` "Alchemy"): `sf_ui_screens::craft_screen` over the session of
//! `crate::alchemy`. The world waits while it is open (`records/screens.ron`).
//!
//! - **Opens** with a session, **closes** with it; leaving the screen by any way (Back, the stack cleared) ends the
//!   session, and nothing staged was ever taken from the bag.
//! - **The list** is the bag's ingredients that are not staged, by name. One that shares an effect the player can tell with a
//!   staged one stands first; those that share one unknown to the player do not, that would give it away.
//! - **The one in question** has its picture and a line per effect the player can tell, marked where a staged one has it
//!   too, then how many they cannot tell.
//! - **The line beside Brew** says what came of the last request, else what is missing, in the game's own words where its
//!   data has them.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_crafting::alchemy::EffectUse;
use mw_effects::magnitude_unit;
use sf_records::RecordId;
use sf_rpg::StackId;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::InventoryData;
use sf_ui_screens::{CraftIntent, CraftItemView, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftSlotView, DetailBlock, DetailLine, ListDetail, ListPicture, ScreenSystems};

use crate::alchemy::{AlchemyEvent, AlchemyOpen, AlchemyRequest, AlchemySession, Brew, Brewer, Plan, Refusal};
use crate::dialogue::{Rpg, gmst_text};
use crate::inventory_ui::carry_info;
use crate::magic_window::{magnitude_text, number, say};
use crate::window_work::WindowWork;

/// The screen's id.
pub const ALCHEMY: &str = "alchemy";

/// After `alchemy::add`.
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.add_message::<CraftScreenEvent>();
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<Rpg>);
    app.add_systems(
        Update,
        (
            // Not before the first of the group: its condition is asked there, after everything that opens the window.
            forward.after(crate::alchemy::use_station).before(crate::alchemy::apply_requests),
            (follow, refresh).chain().after(crate::alchemy::apply_requests).before(ScreenSystems::Sync),
        )
            .in_set(WindowWork::Alchemy)
            .run_if(ready),
    );
}

/// What the player did → requests.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn forward(
    mut events: MessageReader<CraftScreenEvent>,
    screens: Query<&UiScreenRoot>,
    session: Res<AlchemySession>,
    mut out: MessageWriter<AlchemyRequest>,
) {
    for event in events.read().filter(|e| screens.get(e.screen).is_ok_and(|root| root.0.as_str() == ALCHEMY)) {
        let count = session.open.as_ref().map_or(1, |b| b.count);
        out.write(match &event.intent {
            CraftIntent::Add(key) => match u32::try_from(*key) {
                Ok(stack) => AlchemyRequest::Fill(StackId(stack)),
                Err(_) => continue,
            },
            // Brewing shows no pages and offers no taste.
            CraftIntent::Page(_) | CraftIntent::Taste(_) => continue,
            CraftIntent::Remove(slot) => AlchemyRequest::Clear(*slot),
            CraftIntent::Name(name) => AlchemyRequest::Name(name.clone()),
            CraftIntent::Less => AlchemyRequest::Count(count.saturating_sub(1)),
            CraftIntent::More => AlchemyRequest::Count(count.saturating_add(1)),
            CraftIntent::Make => AlchemyRequest::Brew,
        });
    }
}

/// The screen and the session open and end together (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(
    mut commands: Commands,
    mut opened: MessageReader<AlchemyOpen>,
    mut session: ResMut<AlchemySession>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
) {
    let asked = opened.read().count() > 0;
    match (session.open.is_some(), stack.0.is_open(ALCHEMY)) {
        (true, false) if asked => match stack.0.push(&registry.0, ALCHEMY) {
            Ok(_) => _ = commands.spawn((UiScreenRoot(ALCHEMY.into()), CraftScreen::default())),
            Err(e) => {
                warn!("brewing screen: {e:?}");
                session.open = None;
            }
        },
        (true, false) => session.open = None,
        (false, true) => _ = stack.0.close(ALCHEMY),
        _ => {}
    }
}

/// The open screen follows the session, the bag and the sheet.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(brewer: Brewer, mut screens: Query<(&UiScreenRoot, &mut CraftScreen)>) {
    let Some(brew) = &brewer.session.open else { return };
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == ALCHEMY) {
        let model = model(&brewer, brew);
        if screen.model != model {
            screen.model = model;
        }
    }
}

fn model(brewer: &Brewer, brew: &Brew) -> CraftScreenModel {
    let plan = brewer.plan(brew);
    let tr = |key: &str| say(brewer.words(), key, &[]);
    let pieces = |count: u32| say(brewer.words(), "alchemy-count", &[("count", i64::from(count).into())]);
    let picture = |item: &RecordId| Some(ListPicture::of(&carry_info(brewer.db(), &InventoryData::default(), item)));
    let staged: Vec<_> = brew.slots.iter().filter_map(|slot| brewer.ingredients().find(|(id, ..)| id == slot)).collect();
    let known: Vec<EffectUse> = staged.iter().flat_map(|(_, _, i, _)| brewer.known_effects(i)).flatten().collect();
    let slot = |(_, item, ingredient, count): &(StackId, &RecordId, &tes3::esp::Ingredient, u32)| CraftSlotView {
        picture: picture(item),
        text: ingredient.name.clone(),
        value: pieces(*count),
        detail: effects(brewer, &brewer.known_effects(ingredient), &[]),
        filled: true,
    };
    let mut slots: Vec<_> = staged.iter().map(slot).collect();
    slots.resize_with(usize::from(brewer.way().places).max(slots.len()), || CraftSlotView { text: tr("alchemy-slot-empty"), ..CraftSlotView::default() });
    // A second stack of a staged ingredient cannot join it: left out too.
    let free = brewer.ingredients().filter(|(_, item, ..)| !plan.ingredients.contains(item));
    let mut items: Vec<_> = free
        .map(|(id, item, ingredient, count)| {
            let has = brewer.known_effects(ingredient);
            CraftItemView {
                key: u64::from(id.0),
                picture: picture(item),
                name: ingredient.name.clone(),
                value: pieces(count),
                matches: has.iter().flatten().any(|key| known.contains(key)),
                detail: effects(brewer, &has, &known),
                taste: false,
            }
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name).then(a.key.cmp(&b.key)));
    CraftScreenModel {
        heading: tr("alchemy-title"),
        matches_title: tr("alchemy-matches"),
        items_title: tr(if items.iter().any(|i| i.matches) { "alchemy-others" } else { "alchemy-ingredients" }),
        items,
        no_items: tr("alchemy-no-ingredients"),
        slots_title: tr("alchemy-slots"),
        slots,
        result_title: tr("alchemy-potion"),
        result: result(brewer, &plan),
        name_label: tr("alchemy-name"),
        name: brew.name.clone(),
        // Too little chosen: no "1 of 0", the note says what to choose.
        amount: if plan.most == 0 || plan.refusal == Some(Refusal::TooFew) { String::new() } else { say(brewer.words(), "alchemy-amount", &[("count", i64::from(brew.count).into()), ("most", i64::from(plan.most).into())]) },
        less: brew.count > 1,
        more: brew.count < plan.most,
        note: note(brewer, brew, &plan),
        make_label: tr("alchemy-brew"),
        add_label: tr("alchemy-add"),
        remove_label: tr("alchemy-remove"),
        ready: plan.refusal.is_none(),
        ..CraftScreenModel::default()
    }
}

/// A line per effect the player can tell, marked when it is one of `shared`, then how many they cannot (`None`).
fn effects(brewer: &Brewer, known: &[Option<EffectUse>], shared: &[EffectUse]) -> ListDetail {
    let line = |key: &EffectUse| DetailLine {
        picture: brewer.effect_picture(*key),
        name: brewer.effect_name(*key),
        about: if shared.contains(key) { say(brewer.words(), "alchemy-effect-shared", &[]) } else { String::new() },
        ..DetailLine::default()
    };
    let lines = known.iter().flatten().map(line).chain(hidden(brewer, known.iter().filter(|k| k.is_none()).count())).collect();
    ListDetail { blocks: vec![DetailBlock { title: say(brewer.words(), "magic-effects", &[]), lines }], ..ListDetail::default() }
}

/// The line for `count` effects the player cannot tell; none for none.
fn hidden(brewer: &Brewer, count: usize) -> Option<DetailLine> {
    let name = || say(brewer.words(), "alchemy-effects-hidden", &[("count", count.into())]);
    (count > 0).then(|| DetailLine { name: name(), ..DetailLine::default() })
}

/// What the potion does, a line per effect, then the chance.
#[allow(clippy::cast_precision_loss, reason = "points and seconds")]
fn result(brewer: &Brewer, plan: &Plan) -> ListDetail {
    let l = brewer.words();
    if plan.potion.effects.is_empty() {
        let why = say(l, if plan.shared.is_empty() { "alchemy-no-effects" } else { "alchemy-too-weak" }, &[]);
        return ListDetail { notes: vec![why], ..ListDetail::default() };
    }
    let (told, untold): (Vec<&_>, Vec<&_>) = plan.potion.effects.iter().partition(|e| brewer.tells(e.index));
    let effects = told.into_iter().map(|e| {
        let (points, seconds) = brewer.measured(e.key);
        let mut parts = Vec::new();
        if points {
            let strength = e.magnitude as f32;
            parts.push(magnitude_text(l, magnitude_unit(e.key.effect), strength, strength));
        }
        if seconds {
            parts.push(say(l, "magic-effect-seconds", &[("seconds", number(e.duration as f32))]));
        }
        DetailLine { picture: brewer.effect_picture(e.key), name: brewer.effect_name(e.key), about: parts.join(", "), ..DetailLine::default() }
    });
    let chance = DetailLine {
        name: say(l, "magic-fact-chance", &[]),
        value: say(l, "alchemy-chance", &[("chance", i64::from(plan.chance).into())]),
        ..DetailLine::default()
    };
    let lines = effects.chain(hidden(brewer, untold.len())).chain([chance]).collect();
    ListDetail { blocks: vec![DetailBlock { title: String::new(), lines }], ..ListDetail::default() }
}

/// The line beside Brew (module docs). The game's texts: `OpenMW` `ca5e2576` `apps/openmw/mwgui/alchemywindow.cpp`
/// 130-157; it has none for the rest.
fn note(brewer: &Brewer, brew: &Brew, plan: &Plan) -> String {
    let own = |key: &str| say(brewer.words(), key, &[]);
    let games = |gmst: &str, key: &str| gmst_text(brewer.db(), gmst, &own(key));
    let refused = |refusal: Refusal| match refusal {
        Refusal::NoMortar => games("sNotifyMessage45", "alchemy-no-mortar"),
        Refusal::TooFew => games("sNotifyMessage6a", "alchemy-too-few"),
        Refusal::NoName => games("sNotifyMessage37", "alchemy-no-name"),
        Refusal::NothingInCommon => own("alchemy-nothing-in-common"),
        Refusal::Full => own("alchemy-full"),
        Refusal::Impossible => own("alchemy-impossible"),
    };
    let made = |made: u32, tried: u32| say(brewer.words(), "alchemy-made", &[("made", i64::from(made).into()), ("tried", i64::from(tried).into())]);
    match &brew.note {
        Some(AlchemyEvent::Refused(refusal)) => refused(*refusal),
        Some(AlchemyEvent::Brewed { made: 0, .. }) => games("sNotifyMessage8", "alchemy-made-none"),
        Some(AlchemyEvent::Brewed { made: 1, tried: 1, .. }) => gmst_text(brewer.db(), "sPotionSuccess", &made(1, 1)),
        Some(AlchemyEvent::Brewed { made: n, tried, .. }) => made(*n, *tried),
        None => plan.refusal.map_or_else(String::new, refused),
    }
}
