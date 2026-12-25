//! The brewing screen (`docs/specs/crafting-adapter.md` "Alchemy"): `sf_ui_screens::craft_screen` over the session of
//! `crate::alchemy`. The world waits while it is open (`records/screens.ron`).
//!
//! - **Opens** with a session, **closes** with it; leaving the screen by any way (Back, Close, the stack cleared) ends the
//!   session, and nothing staged was ever taken from the bag.
//! - **The list** is the bag's ingredients that are not staged, by name, each with the effects the player can tell. One
//!   that shares such an effect with a staged one is marked; those that share one unknown to the player are not, that
//!   would give it away.
//! - **The line beside Brew** says what came of the last request, else what is missing, in the game's own words where its
//!   data has them.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_crafting::alchemy::EffectUse;
use mw_effects::magnitude_unit;
use sf_rpg::StackId;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{CraftIntent, CraftItemView, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftSlotView, ScreenSystems};

use crate::alchemy::{AlchemyEvent, AlchemyOpen, AlchemyRequest, AlchemySession, Brew, Brewer, Plan, Refusal};
use crate::dialogue::{Rpg, gmst_text};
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
            CraftIntent::Close => AlchemyRequest::Close,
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
    let pieces = |name: &str, count: u32| format!("{name} {}", say(brewer.words(), "alchemy-count", &[("count", i64::from(count).into())]));
    let mut slots = Vec::new();
    let mut known: Vec<EffectUse> = Vec::new();
    let mut items = Vec::new();
    for slot in &brew.slots {
        if let Some((_, _, ingredient, count)) = brewer.ingredients().find(|(id, ..)| id == slot) {
            slots.push(CraftSlotView { text: pieces(&ingredient.name, count), filled: true });
            known.extend(brewer.known_effects(ingredient).into_iter().flatten());
        }
    }
    let places = usize::from(brewer.way().places);
    slots.resize_with(places.max(slots.len()), || CraftSlotView { text: tr("alchemy-slot-empty"), filled: false });
    // A second stack of a staged ingredient cannot join it: left out too.
    for (id, _, ingredient, count) in brewer.ingredients().filter(|(_, item, ..)| !plan.ingredients.contains(item)) {
        let effects = brewer.known_effects(ingredient);
        let text = effects.iter().map(|e| e.map_or_else(|| tr("alchemy-effect-hidden"), |key| brewer.effect_name(key)));
        items.push(CraftItemView {
            key: u64::from(id.0),
            name: pieces(&ingredient.name, count),
            text: text.collect::<Vec<_>>().join(", "),
            matches: effects.iter().flatten().any(|key| known.contains(key)),
            taste: false,
        });
    }
    items.sort_by(|a, b| a.name.cmp(&b.name).then(a.key.cmp(&b.key)));
    CraftScreenModel {
        heading: tr("alchemy-title"),
        items_title: tr("alchemy-ingredients"),
        items,
        no_items: tr("alchemy-no-ingredients"),
        slots,
        result_title: tr("alchemy-potion"),
        result: result(brewer, &plan),
        name_label: tr("alchemy-name"),
        name: brew.name.clone(),
        amount: say(brewer.words(), "alchemy-amount", &[("count", i64::from(brew.count).into()), ("most", i64::from(plan.most).into())]),
        less: brew.count > 1,
        more: brew.count < plan.most,
        note: note(brewer, brew, &plan),
        make_label: tr("alchemy-brew"),
        close_label: tr("alchemy-close"),
        ready: plan.refusal.is_none(),
        ..CraftScreenModel::default()
    }
}

/// What the potion does, a line per effect, then the chance.
#[allow(clippy::cast_precision_loss, reason = "points and seconds")]
fn result(brewer: &Brewer, plan: &Plan) -> Vec<String> {
    let l = brewer.words();
    if plan.potion.effects.is_empty() {
        return vec![say(l, if plan.shared.is_empty() { "alchemy-no-effects" } else { "alchemy-too-weak" }, &[])];
    }
    let effects = plan.potion.effects.iter().map(|e| {
        if !brewer.tells(e.index) {
            return say(l, "alchemy-effect-hidden", &[]);
        }
        let (points, seconds) = brewer.measured(e.key);
        let mut parts = vec![brewer.effect_name(e.key)];
        if points {
            let strength = e.magnitude as f32;
            parts.push(magnitude_text(l, magnitude_unit(e.key.effect), strength, strength));
        }
        if seconds {
            parts.push(say(l, "magic-effect-seconds", &[("seconds", number(e.duration as f32))]));
        }
        parts.join(", ")
    });
    effects.chain([say(l, "alchemy-chance", &[("chance", i64::from(plan.chance).into())])]).collect()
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
