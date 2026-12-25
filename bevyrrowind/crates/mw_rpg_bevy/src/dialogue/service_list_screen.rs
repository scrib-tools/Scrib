//! The service list screen over the dialogue (slice A3, services.md "Screens"): the stock
//! `sf_ui_screens` [`ServiceListScreen`] on a list service [`Rpg`] opened (training, travel, spells, repair), as `trade_screen.rs` opens the trade screen.
//!
//! - **Open**: a `ServiceOpened` event of shape `List` for the conversation's speaker pushes
//!   [`SERVICE_SCREEN`] over the dialogue (both Menu screens). Its rows are the host's open list
//!   ([`Rpg::service_list`]: the `EntriesListed` sent with the opening), its title the service's
//!   button GMST (`sServiceTrainingTitle`), the player's gold from the loadout.
//! - **Labels**: row labels, refusal reasons and the title are GMST keys, an item row's label its record
//!   id; their texts go into [`ServiceLabels`] as rows arrive (the key itself when the content has no
//!   such GMST). What a service says of an empty list and a purchase is Fluent ([`list_texts`]).
//! - **Requests in** ([`host_list`]): the screen's `BuyEntry` requests go to
//!   [`Rpg::service_request`] with the conversation; its Close (Back) closes the
//!   host's list ([`Rpg::close_service_list`]) and the screen, back to the dialogue.
//! - **Events out** ([`list_events`]): `EntriesListed`, `EntryBought` and `EntryRefused` feed the
//!   view (`ServiceListView::apply_event`); the gold follows the RPG state.
//! - **Sound**: a purchase is the feel action `service.bought` with the service's name; `ui.feel` rows say what is heard.
//! - **Confirmation** ([`confirm_time_passing`]): rows that pass game time ask first (training's
//!   2 hours, travel), services.md "Screens" (modern; Morrowind buys on click).
//! - **Close**: a closed dialogue (goodbye, which also closes the host's lists) closes the
//!   screen ([`close_list`]).
//!
//! Net-ready (services.md "Co-op"): the screen only sends requests, the host owns the list and
//! its rows, and the view changes only from the host's events.

use std::collections::HashMap;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_rpg::{MwService, TRAINING_HOURS, spell_effects_label};
use sf_records::RecordId;
use sf_rpg::service::{
    EntryDetail, EntryId, EntryState, LabelRef, ServiceEntry, ServiceEventKind, ServiceKind, ServiceShape,
};
use sf_rpg::{ActorKey, PlayerId};
use sf_rpg_ui::ServiceListView;
use sf_stats_bevy::StatTick;
use sf_ui::Layer;
use sf_ui_bevy::motion::UiFeelEvent;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::ItemInfo;
use sf_ui_screens::{
    DialogueScreen, ListPicture, ListTexts, ScreenSystems, ServiceIntent, ServiceLabels, ServiceListScreen,
    ServiceScreenEvent,
};
use tes3::esp::Spell;

use super::persuasion::gmst_text;
use super::services::{ServiceEventMessage, label_fallback, relist_services, send_service_events};
use super::{ActiveTalk, DialogueSheets, Rpg, host_dialogue, id};
use crate::inventory::GOLD;
use crate::inventory_ui::item_info;
use crate::magic_window::{Page, SpellTexts};
use crate::window_work::{WindowWork, came};

/// The service list screen's id (`records/screens.ron`).
pub const SERVICE_SCREEN: &str = "service";

/// Row height and viewport of the list, in rows (a trainer's 3 skills, a guide's destinations).
const ROW_EXTENT: f32 = 1.0;
const VIEWPORT_ROWS: f32 = 8.0;

/// On a service list screen's root: the provider and the service it shows.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct OpenServiceList {
    pub provider: ActorKey,
    pub kind: ServiceKind,
}

/// Rows that pass game time ask "are you sure?" first: training (a skill row, 2 hours) and
/// travel (a destination). services.md "Screens": `PassTime` over an hour, `Teleport`.
pub fn confirm_time_passing(entry: &ServiceEntry) -> bool {
    matches!(
        entry.detail,
        EntryDetail::Stat { .. } | EntryDetail::Destination { .. }
    )
}

/// The list screen's hosting, from `dialogue::add`.
pub fn add(app: &mut App) {
    app.add_message::<UiFeelEvent>().add_systems(
        Update,
        (
            host_list
                .after(ScreenSystems::Input)
                .after(host_dialogue)
                .before(relist_services)
                .before(send_service_events),
            (list_events, close_list).chain().after(send_service_events).in_set(WindowWork::ServiceList).run_if(at_work),
        ),
    );
}

/// Whether a list is open, or the host said something of a service ([`crate::window_work`]).
fn at_work(mut events: MessageReader<ServiceEventMessage>, lists: Query<(), With<OpenServiceList>>) -> bool {
    came(&mut events) || !lists.is_empty()
}

/// The screen's requests → [`Rpg::service_request`] with the open conversation; Close → the
/// host's list closes.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn host_list(
    mut events: MessageReader<ServiceScreenEvent>,
    mut rpg: ResMut<Rpg>,
    active: Option<ResMut<ActiveTalk>>,
    lists: Query<&OpenServiceList>,
    mut dialogues: Query<&mut DialogueScreen>,
    sheets: DialogueSheets,
    tick: Option<Res<StatTick>>,
) {
    let Some(mut active) = active else {
        events.clear();
        return;
    };
    let tick = tick.map_or(0, |t| u64::from(t.0));
    let Ok(mut window) = dialogues.get_mut(active.screen) else {
        events.clear();
        return;
    };
    for event in events.read() {
        // The trade screen's events: `trade_screen.rs`.
        let Ok(open) = lists.get(event.screen) else {
            continue;
        };
        match &event.intent {
            ServiceIntent::Request(request) => {
                rpg.service_request(&mut active.talk, &mut window.view, request, &sheets, tick);
            }
            ServiceIntent::Close => {
                let player = active.talk.session.ctx().player;
                rpg.close_service_list(player, open.provider);
                debug!("service list: {:?} closed", open.kind);
            }
        }
    }
}

/// The Fluent messages a service's list uses instead of the general ones (`service-empty`, bought).
fn list_texts(kind: &ServiceKind) -> ListTexts {
    let key = |k: &str| Some(LabelRef(id(k)));
    match MwService::from_kind(kind) {
        Some(MwService::Training) => ListTexts { act: key("service-train-act"), note: key("service-train-note"), ..ListTexts::default() },
        Some(MwService::Travel) => ListTexts { act: key("service-travel-act"), ..ListTexts::default() },
        Some(MwService::Repair) => ListTexts { empty: key("service-repair-empty"), bought: key("service-repair-done"), act: key("service-repair-act"), note: None },
        Some(MwService::Spells) => ListTexts { empty: key("service-spells-empty"), bought: key("service-spells-done"), act: key("service-spells-act"), note: None },
        _ => ListTexts::default(),
    }
}

/// The pictures of the rows that are about an item.
fn pictures(rpg: &Rpg, entries: &[ServiceEntry]) -> HashMap<EntryId, ListPicture> {
    let db = &rpg.content.records;
    let of = |item: &RecordId| ListPicture::of(&ItemInfo { model: crate::item_pictures::model(db, item), ..item_info(db, item) });
    entries.iter().filter(|e| matches!(e.detail, EntryDetail::Item { .. })).map(|e| (e.id.clone(), of(&e.label.0))).collect()
}

/// The texts of a list's label keys (row labels, a skill row's stat, refusal reasons): an item's
/// name, the place `provider`'s destination lands at, the UI string (Fluent) or the GMST of that key,
/// else the key. A spell's row: its name, and what it does as the magic window says it (`spells`). A row's own id has its
/// label too: a row that is gone is still named in "bought".
fn add_texts(
    labels: &mut ServiceLabels,
    rpg: &Rpg,
    l10n: Option<&UiLocalizer>,
    spells: Option<&Page>,
    provider: ActorKey,
    entries: &[ServiceEntry],
) {
    let text = |key: &RecordId| {
        rpg.travel_place(provider, key)
            .map(str::to_owned)
            .or_else(|| l10n.and_then(|l| l.0.text(key.as_str())))
            .unwrap_or_else(|| gmst_text(&rpg.content.records, key.as_str(), key.as_str()))
    };
    for e in entries {
        let label = match &e.detail {
            EntryDetail::Item { .. } => item_info(&rpg.content.records, &e.label.0).name,
            _ => match rpg.content.records.get::<Spell>(&e.id.0) {
                Some(spell) if e.detail == EntryDetail::Text(spell_effects_label(&e.id.0)) => {
                    let about = spells.and_then(|s| s.about(&e.id.0)).unwrap_or_default();
                    labels.texts.insert(spell_effects_label(&e.id.0).0, about);
                    if spell.name.is_empty() { e.id.0.to_string() } else { spell.name.clone() }
                }
                _ => text(&e.label.0),
            },
        };
        if let EntryDetail::Stat { stat, .. } = &e.detail {
            labels.texts.insert(stat.clone(), label.clone());
        }
        labels.texts.insert(e.id.0.clone(), label.clone());
        labels.texts.insert(e.label.0.clone(), label);
        if let EntryState::Refused(why) = &e.state {
            labels.texts.insert(why.0.clone(), text(&why.0));
        }
    }
}

/// A new list view for `kind` with `provider`: its title, the host's rows, the player's gold.
fn list_view(rpg: &Rpg, provider: ActorKey, kind: &ServiceKind) -> ServiceListView {
    let service = MwService::from_kind(kind);
    let title = LabelRef(RecordId::new(
        service.map_or(kind.0.as_str(), |s| s.label_gmst()),
    ));
    let mut view = ServiceListView::new(provider, kind.clone(), title, ROW_EXTENT, VIEWPORT_ROWS)
        .with_confirm(confirm_time_passing);
    view.set_player_gold(rpg.state.pc.loadout.count(&id(GOLD)));
    if let Some(list) = rpg.service_list(PlayerId::HOST, provider) {
        view.set_entries(list.entries.clone());
    }
    view
}

/// Host events → the list screens: `ServiceOpened` of shape `List` opens one over the dialogue,
/// the list's events feed its view; the gold follows the RPG state.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn list_events(
    mut commands: Commands,
    mut events: MessageReader<ServiceEventMessage>,
    rpg: Res<Rpg>,
    active: Option<Res<ActiveTalk>>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    mut screens: Query<(&mut ServiceListScreen, &OpenServiceList)>,
    mut labels: Option<ResMut<ServiceLabels>>,
    l10n: Option<Res<UiLocalizer>>,
    spells: SpellTexts,
    mut feel: MessageWriter<UiFeelEvent>,
) {
    let spells = spells.page();
    for ServiceEventMessage(event) in events.read().filter(|e| e.0.player == PlayerId::HOST) {
        match &event.kind {
            ServiceEventKind::ServiceOpened {
                kind,
                shape: ServiceShape::List,
                ..
            } => {
                let speaker = active.as_deref().map(|a| a.talk.speaker);
                if speaker != Some(event.provider) {
                    warn!(
                        "service list: {kind:?} with {:?} outside its conversation",
                        event.provider
                    );
                    continue;
                }
                if stack
                    .0
                    .top(Layer::Menu)
                    .is_none_or(|top| top.id.as_str() != "dialogue")
                {
                    info!("service list: {kind:?} not shown, another menu is over the dialogue");
                    continue;
                }
                let view = list_view(&rpg, event.provider, kind);
                let texts = list_texts(kind);
                if let Some(labels) = labels.as_deref_mut() {
                    let title = view.title().0.clone();
                    let fallback =
                        MwService::from_kind(kind).map_or(title.as_str(), |s| label_fallback(s));
                    let text = gmst_text(&rpg.content.records, title.as_str(), fallback);
                    labels.texts.insert(title.clone(), text);
                    for LabelRef(key) in [&texts.empty, &texts.bought, &texts.act, &texts.note].into_iter().flatten() {
                        if let Some(text) = l10n.as_deref().and_then(|l| l.0.template(key.as_str(), &["entry", "price", "n"])) {
                            // The one number in them is how long training takes.
                            labels.texts.insert(key.clone(), text.replace("{n}", &TRAINING_HOURS.to_string()));
                        }
                    }
                    if let Some(list) = rpg.service_list(PlayerId::HOST, event.provider) {
                        add_texts(labels, &rpg, l10n.as_deref(), spells.as_ref(), event.provider, &list.entries);
                    }
                }
                let shown = rpg.service_list(PlayerId::HOST, event.provider).map(|l| pictures(&rpg, &l.entries)).unwrap_or_default();
                commands.spawn((
                    UiScreenRoot(SERVICE_SCREEN.into()),
                    ServiceListScreen::new(view).with_texts(texts).with_pictures(shown),
                    OpenServiceList {
                        provider: event.provider,
                        kind: kind.clone(),
                    },
                ));
                if let Err(e) = stack.0.push(&registry.0, SERVICE_SCREEN) {
                    warn!("service list: {e:?}");
                }
            }
            kind => {
                if let (ServiceEventKind::EntriesListed { entries, .. }, Some(labels)) =
                    (kind, labels.as_deref_mut())
                {
                    add_texts(labels, &rpg, l10n.as_deref(), spells.as_ref(), event.provider, entries);
                }
                if let ServiceEventKind::EntryBought { kind, .. } = kind {
                    // content: code (an action; its sound is a `ui.feel` row)
                    feel.write(UiFeelEvent { variant: Some(kind.0.to_string()), ..UiFeelEvent::new("service.bought", None) });
                }
                for (mut screen, open) in &mut screens {
                    if open.provider == event.provider {
                        if let ServiceEventKind::EntriesListed { entries, .. } = kind {
                            screen.pictures = pictures(&rpg, entries);
                        }
                        screen.view.apply_event(kind);
                    }
                }
            }
        }
    }
    if rpg.is_changed() {
        let gold = rpg.state.pc.loadout.count(&id(GOLD));
        for (mut screen, _) in &mut screens {
            if screen.view.player_gold() != gold {
                screen.view.set_player_gold(gold);
            }
        }
    }
}

/// List screens follow their dialogue: a closed dialogue (goodbye) or a closed view (Back)
/// closes the screen (the router despawns a closed root).
fn close_list(mut stack: ResMut<ScreenStackRes>, roots: Query<&ServiceListScreen, With<OpenServiceList>>) {
    for screen in &roots {
        if !stack.0.is_open("dialogue") || screen.view.is_closed() {
            stack.0.close(SERVICE_SCREEN);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Training over the dialogue, headless: the host's dialogue, list and stat systems over
    //! synthetic records and sheets, exact assertions (prices against `mw_rpg`'s A1 rule with the
    //! host's own barter terms).
    use std::sync::Arc;

    use bevy_time::{Time, TimeUpdateStrategy};
    use mw_game_core::player::HOST_KEY;
    use mw_rpg::{MwTradeHost, NoSheets, TrainingIn, skill_entry, training_price};
    use mw_stats::{MwGmst, MwTable, SkillInfo, class_skill, openmw_rules};
    use sf_records::{RecordDb, SourceId};
    use sf_rpg::Attrs;
    use sf_rpg::service::{EntryRefusal, ServiceEvent, ServiceRequest};
    use sf_rpg_ui::{ActionId, DialogueFocus, DialogueRequest, ListNav, ListOutcome, RowReason};
    use sf_sky_bevy::GameClock;
    use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
    use sf_stats_bevy::sf_stats::{Inputs, Sheet, StatOp, StatOwner};
    use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
    use sf_ui_screens::DialogueRequestEvent;
    use tes3::esp::{
        GameSetting, GameSettingValue, GlobalValue, GlobalVariable, Npc, ServiceFlags,
    };

    use super::super::services::{OpenList, advance_sky, sync_clock};
    use super::super::{PERSUASION_ACTION, View, add_ui_router, end_closed_talk, send_stat_commands};
    use super::super::services::teach_spells;
    use super::*;
    use crate::stats::MwStats;

    mod making;
    mod repair;
    mod spells;

    const TRAINER: ActorKey = ActorKey(5);
    const LONG_BLADE: usize = 5;
    const DESTRUCTION: usize = 10;
    const SPEECHCRAFT: usize = 25;

    /// `trainer` (offers `services`, 100 gold), the five calendar globals at 9:00 on 16 Last Seed 427,
    /// `sSkillLongblade` = "Long Blade".
    fn records(services: ServiceFlags) -> (RecordDb, SourceId) {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let mut trainer = Npc {
            id: "trainer".into(),
            name: "Trainer".into(),
            ..Default::default()
        };
        trainer.ai_data.services = services;
        trainer.data.gold = 100;
        trainer.data.disposition = 50;
        db.define(src, id("trainer"), trainer).unwrap();
        db.define(src, id(GOLD), tes3::esp::MiscItem::default())
            .unwrap();
        for (name, value) in [
            ("GameHour", GlobalValue::Float(9.0)),
            ("DaysPassed", GlobalValue::Short(1)),
            ("Day", GlobalValue::Short(16)),
            ("Month", GlobalValue::Short(7)),
            ("Year", GlobalValue::Short(427)),
        ] {
            let g = GlobalVariable {
                id: name.into(),
                value,
                ..Default::default()
            };
            db.define(src, id(&name.to_lowercase()), g).unwrap();
        }
        let label = GameSetting {
            id: "sSkillLongblade".into(),
            value: GameSettingValue::String("Long Blade".into()),
            ..Default::default()
        };
        db.define(src, id("sSkillLongblade"), label).unwrap();
        (db, src)
    }

    /// Every skill governed by Strength.
    fn table() -> MwTable {
        MwTable::with_skills(std::array::from_fn(|_| SkillInfo {
            governing: 0,
            specialization: 0,
            use_values: [1.0, 0.0, 0.0, 0.0],
        }))
        .unwrap()
    }

    /// Trainer: Long Blade, Destruction, Speechcraft 60, Personality 50. Player: Strength 30,
    /// Personality 50, Long Blade 20 (a major skill), Destruction 30 (= Strength), Speechcraft 60.
    fn sheets(t: &MwTable) -> (Sheet, Sheet) {
        let rules = openmw_rules(t, &MwGmst::vanilla());
        let skill = |n: usize, value| StatOp::SetBase {
            stat: t.idx.skills[n],
            value,
        };
        let personality = StatOp::SetBase {
            stat: t.idx.attributes[6],
            value: 50.0,
        };
        let make = |owner, ops: &[StatOp]| {
            let inputs = Inputs {
                is_player: matches!(owner, StatOwner::Player(_)),
                ..Inputs::default()
            };
            let (sheet, rejected) = mw_stats::new_sheet(t, &rules, owner, &inputs, ops);
            assert_eq!(rejected, 0);
            sheet
        };
        let trainer = make(
            StatOwner::Actor(TRAINER),
            &[
                personality.clone(),
                skill(LONG_BLADE, 60.0),
                skill(DESTRUCTION, 60.0),
                skill(SPEECHCRAFT, 60.0),
            ],
        );
        let player = make(
            StatOwner::Player(HOST_KEY),
            &[
                personality,
                StatOp::SetBase {
                    stat: t.idx.attributes[0],
                    value: 30.0,
                },
                StatOp::SetBase {
                    stat: t.idx.class_skills[LONG_BLADE],
                    value: class_skill::MAJOR,
                },
                skill(LONG_BLADE, 20.0),
                skill(DESTRUCTION, 30.0),
                skill(SPEECHCRAFT, 60.0),
            ],
        );
        (player, trainer)
    }

    /// An app with the dialogue's, the list's and the stats' host systems: the player (`gold`
    /// gold) talking to the trainer, a sky clock at its default.
    fn app(gold: u32) -> (App, Entity) {
        app_with(gold, ServiceFlags::OFFERS_TRAINING, |_, _| ())
    }

    /// [`app`] with another service and more records.
    fn app_with(gold: u32, services: ServiceFlags, more: impl FnOnce(&mut RecordDb, SourceId)) -> (App, Entity) {
        let (mut db, src) = records(services);
        more(&mut db, src);
        let db = Arc::new(db);
        let mut rpg = Rpg::new(db.clone()).unwrap();
        assert!(rpg.add_actor(TRAINER, &id("trainer"), "Balmora"));
        rpg.state
            .pc
            .loadout
            .add(id(GOLD), gold, Attrs::new())
            .unwrap();
        let (talk, view) = rpg.open(TRAINER, &NoSheets).unwrap();
        let t = table();
        let (player, trainer) = sheets(&t);
        let rules = openmw_rules(&t, &MwGmst::vanilla());
        let mut app = App::new();
        add_ui_router(&mut app);
        // The tests count the fixed ticks by hand: on the wall clock a slow frame would run one more.
        app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        app.add_plugins(SfStatsPlugin)
            .add_message::<ServiceEventMessage>()
            .add_message::<crate::dialogue::SaleVetoed>()
            .add_message::<crate::dialogue::GoodsSold>()
            .add_message::<ServiceScreenEvent>()
            .add_message::<DialogueRequestEvent>()
            .insert_resource(StatTableRes(Arc::new(t.table.clone())))
            .insert_resource(StatRules(Arc::new(rules)))
            .insert_resource(MwStats {
                table: Arc::new(t),
                gmst: MwGmst::vanilla(),
                db: db.clone(),
            })
            .insert_resource(Time::<()>::default())
            // The effects layer brings Bevy's clock: `stat_tick` alone runs fixed ticks, never the time a frame took.
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO))
            .insert_resource(GameClock::default())
            .insert_resource(rpg)
            .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
            .init_resource::<ScreenStackRes>()
            .init_resource::<ServiceLabels>()
            .add_systems(
                Update,
                (
                    sync_clock,
                    host_dialogue,
                    end_closed_talk,
                    send_stat_commands,
                    teach_spells,
                    relist_services,
                    send_service_events,
                    advance_sky,
                )
                    .chain(),
            );
        add(&mut app);
        app.world_mut().spawn(Stats::new(
            StatOwner::Player(HOST_KEY),
            player,
            Inputs {
                is_player: true,
                ..Inputs::default()
            },
        ));
        app.world_mut().spawn(Stats::new(
            StatOwner::Actor(TRAINER),
            trainer,
            Inputs::default(),
        ));
        let screen = app
            .world_mut()
            .spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view)))
            .id();
        app.insert_resource(ActiveTalk { talk, screen, cause: sf_rpg::talk::TalkCause::Activate });
        app.world_mut()
            .resource_mut::<ScreenStackRes>()
            .0
            .push(&mw_boot_bevy::ui_screens::screens(), "dialogue")
            .unwrap();
        if services.intersects(ServiceFlags::OFFERS_SPELLS | ServiceFlags::OFFERS_SPELLMAKING) {
            crate::effects::add(&mut app, &db);
        }
        if services.contains(ServiceFlags::OFFERS_SPELLMAKING) {
            // The real screens too: the spellmaker's is worked with a pad.
            use bevy::prelude::{AssetPlugin, ImagePlugin, PickingPlugin, TransformPlugin};
            app.add_plugins((TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
                .add_plugins((PickingPlugin, bevy::picking::InteractionPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin))
                .add_plugins(sf_tunables_bevy::TunablesPlugin);
            crate::dialogue::spellmaking::add(&mut app);
        }
        app.finish();
        (app, screen)
    }

    /// The game's English words.
    fn words() -> UiLocalizer {
        let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
        let path = "l10n/en/bevyrrowind.ftl";
        let source = sf_ui::L10nSource { mod_id: "bevyrrowind".into(), locale: en.clone(), path: path.into(), text: mw_base::GAME.text(path) };
        let (l, issues) = sf_ui::Localizer::build(&[en], &[source], false);
        assert!(issues.is_empty(), "{issues:?}");
        UiLocalizer(l)
    }

    /// `text` without Fluent's isolation marks.
    fn plain(text: &str) -> String {
        crate::magic_window::unmarked(text.into())
    }

    fn say(app: &mut App, screen: Entity, request: DialogueRequest) {
        app.world_mut()
            .write_message(DialogueRequestEvent { screen, request });
        app.update();
    }

    fn is_open(app: &App, id: &str) -> bool {
        app.world().resource::<ScreenStackRes>().0.is_open(id)
    }

    fn list(app: &mut App) -> Option<Entity> {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, With<OpenServiceList>>();
        q.iter(app.world()).next()
    }

    fn view(app: &mut App, screen: Entity) -> &mut ServiceListView {
        &mut app
            .world_mut()
            .get_mut::<ServiceListScreen>(screen)
            .unwrap()
            .into_inner()
            .view
    }

    fn send(app: &mut App, screen: Entity, outcome: ListOutcome) {
        let intent = match outcome {
            ListOutcome::Request(r) => ServiceIntent::Request(r),
            ListOutcome::Close => ServiceIntent::Close,
        };
        app.world_mut()
            .write_message(ServiceScreenEvent { screen, intent });
        app.update();
    }

    /// One stats fixed tick: the queued stat commands apply.
    fn stat_tick(app: &mut App) {
        app.world_mut().run_schedule(FixedFirst);
        app.world_mut().run_schedule(FixedUpdate);
    }

    fn sheet(app: &mut App, owner: StatOwner) -> Sheet {
        let mut q = app.world_mut().query::<&Stats>();
        q.iter(app.world())
            .find(|s| s.owner == owner)
            .unwrap()
            .sheet
            .clone()
    }

    fn gold(app: &App) -> u64 {
        app.world()
            .resource::<Rpg>()
            .state
            .pc
            .loadout
            .count(&id(GOLD))
    }

    fn global(app: &App, name: &str) -> Option<f32> {
        app.world()
            .resource::<Rpg>()
            .state
            .globals
            .get(&id(name))
            .copied()
    }

    /// Training, then the list screen over the dialogue.
    fn open_list(app: &mut App, dialogue: Entity) -> Entity {
        open_service(app, dialogue, MwService::Training)
    }

    /// `service`'s button, then its list screen over the dialogue.
    fn open_service(app: &mut App, dialogue: Entity, service: MwService) -> Entity {
        say(app, dialogue, DialogueRequest::Action { action: ActionId::new(service.id()), option: None });
        app.update();
        let screen = list(app).expect("the button opened the list screen");
        let layer: Vec<_> = app
            .world()
            .resource::<ScreenStackRes>()
            .0
            .layer(Layer::Menu)
            .iter()
            .map(|s| s.id.as_str().to_owned())
            .collect();
        assert_eq!(layer, ["dialogue", SERVICE_SCREEN], "over the dialogue");
        screen
    }

    /// The price `mw.services.training` gives for a player base skill with the host's terms.
    fn price(app: &mut App, pc_base: f32, trainer: f32) -> i64 {
        let t = table();
        let (player, npc) = (
            sheet(app, StatOwner::Player(HOST_KEY)),
            sheet(app, StatOwner::Actor(TRAINER)),
        );
        let sheets = OneSheets {
            table: t,
            player,
            npc,
        };
        let rpg = app.world().resource::<Rpg>();
        let v = View {
            c: &rpg.content,
            s: &rpg.state,
            g: &rpg.script_locals,
            sheets: &sheets,
        };
        let terms = v.barter_terms(PlayerId::HOST, TRAINER).unwrap();
        let input = TrainingIn::new(terms, pc_base, trainer, 30.0, &MwGmst::vanilla());
        i64::from(training_price(&input).price)
    }

    struct OneSheets {
        table: MwTable,
        player: Sheet,
        npc: Sheet,
    }

    impl mw_rpg::MwSheets for OneSheets {
        fn table(&self) -> Option<&MwTable> {
            Some(&self.table)
        }

        fn player(&self, _player: PlayerId) -> Option<&Sheet> {
            Some(&self.player)
        }

        fn actor(&self, _actor: ActorKey) -> Option<&Sheet> {
            Some(&self.npc)
        }
    }

    fn label(s: &str) -> LabelRef {
        LabelRef(id(s))
    }

    #[test]
    fn a_trainer_shows_a_training_button() {
        let (app, dialogue) = app(1000);
        let actions: Vec<_> = app
            .world()
            .get::<DialogueScreen>(dialogue)
            .unwrap()
            .view
            .actions()
            .iter()
            .map(|a| (a.id.clone(), a.label.clone()))
            .collect();
        assert_eq!(
            actions,
            [
                (ActionId::new(PERSUASION_ACTION), "Persuasion".into()),
                (ActionId::new("mw.training"), "Training".into())
            ]
        );
    }

    #[test]
    fn the_list_shows_the_trainers_best_three_with_openmw_prices() {
        let (mut app, dialogue) = app(1000);
        let screen = open_list(&mut app, dialogue);
        let prices = [
            price(&mut app, 20.0, 60.0),
            price(&mut app, 30.0, 60.0),
            price(&mut app, 60.0, 60.0),
        ];
        assert!(prices.iter().all(|p| *p > 0));
        let v = view(&mut app, screen);
        assert_eq!(v.title(), &label("sServiceTrainingTitle"));
        assert_eq!(v.player_gold(), 1000);
        let order = v.order().to_vec();
        assert_eq!(
            order,
            [
                skill_entry(LONG_BLADE),
                skill_entry(DESTRUCTION),
                skill_entry(SPEECHCRAFT)
            ]
        );
        let rows: Vec<_> = order
            .iter()
            .map(|e| {
                let r = v.row(e).unwrap();
                (r.entry.price, r.reason.clone())
            })
            .collect();
        assert_eq!(
            rows,
            [
                (prices[0], None),
                (
                    prices[1],
                    Some(RowReason::Refused(label("sNotifyMessage17")))
                ),
                (
                    prices[2],
                    Some(RowReason::Refused(label("sServiceTrainingWords")))
                ),
            ]
        );
        assert_eq!(
            v.row(&order[0]).unwrap().entry.detail,
            EntryDetail::Stat {
                stat: id("longblade"),
                current: 20,
                next: 21
            }
        );
        let labels = app.world().resource::<ServiceLabels>();
        assert_eq!(labels.text(&id("sServiceTrainingTitle")), "Training");
        assert_eq!(
            (
                labels.text(&id("sSkillLongblade")),
                labels.text(&id("longblade"))
            ),
            ("Long Blade".into(), "Long Blade".into())
        );
        let host = app.world().resource::<Rpg>();
        assert_eq!(
            host.service_list(PlayerId::HOST, TRAINER)
                .map(|l| l.kind.clone()),
            Some(MwService::Training.kind())
        );
    }

    #[test]
    fn training_raises_the_skill_moves_the_gold_and_passes_two_hours() {
        let (mut app, dialogue) = app(1000);
        let screen = open_list(&mut app, dialogue);
        let long_blade = skill_entry(LONG_BLADE);
        let paid = view(&mut app, screen).row(&long_blade).unwrap().entry.price;
        let pool = app.world().resource::<Rpg>().services.gold(TRAINER);
        assert_eq!(
            pool,
            Some(100),
            "the trainer's purse opened at its base gold"
        );
        let before = app.world().resource::<GameClock>().now;
        // A asks first (2 hours pass), yes buys.
        assert_eq!(view(&mut app, screen).activate(&long_blade), None);
        assert_eq!(view(&mut app, screen).asking(), Some(&long_blade));
        let buy = view(&mut app, screen).confirm().expect("yes buys");
        send(&mut app, screen, buy);
        assert_eq!(gold(&app), 1000 - u64::try_from(paid).unwrap());
        assert_eq!(
            app.world().resource::<Rpg>().services.gold(TRAINER),
            Some(100 + paid),
            "the price goes into the trainer's pool"
        );
        // 9:00 on 16 Last Seed + 2 h: the MWScript calendar and the game clock.
        assert_eq!(
            ["gamehour", "dayspassed", "day", "month", "year"].map(|g| global(&app, g)),
            [Some(11.0), Some(1.0), Some(16.0), Some(7.0), Some(427.0)]
        );
        let now = app.world().resource::<GameClock>().now;
        assert_eq!(now.0 - before.0, 2 * MS_PER_HOUR, "the game clock skipped exactly 2 h");
        // The stamps read the clock (synced before the next dialogue host run).
        app.update();
        assert_eq!(app.world().resource::<Rpg>().game_time(), sf_rpg::GameTime::from(now));
        // The raise applies on the next stats tick: Long Blade 21, one major-skill level-up
        // point (`iLevelUpMajorMult` 1), as a trainer level-up.
        let t = table();
        let before = sheet(&mut app, StatOwner::Player(HOST_KEY));
        stat_tick(&mut app);
        let after = sheet(&mut app, StatOwner::Player(HOST_KEY));
        let read = |s: &Sheet, stat| s.view(&t.table).base(stat);
        assert_eq!(
            (
                read(&before, t.idx.skills[LONG_BLADE]),
                read(&after, t.idx.skills[LONG_BLADE])
            ),
            (20.0, 21.0)
        );
        assert_eq!(
            (
                read(&before, t.idx.level_progress),
                read(&after, t.idx.level_progress)
            ),
            (0.0, 1.0)
        );
        // The list re-lists from the raised sheet, still open over the dialogue.
        app.update();
        app.update();
        let now = gold(&app);
        let v = view(&mut app, screen);
        assert_eq!(
            v.row(&long_blade).unwrap().entry.detail,
            EntryDetail::Stat {
                stat: id("longblade"),
                current: 21,
                next: 22
            }
        );
        assert_eq!(v.player_gold(), now);
        assert!(matches!(
            v.toast(),
            Some(sf_rpg_ui::ListToast::Bought { price, .. }) if *price == paid
        ));
        assert!(is_open(&app, SERVICE_SCREEN) && is_open(&app, "dialogue"));
    }

    /// `BuyEntry` for `entry` straight from the screen's root; the events it produced.
    fn buy(app: &mut App, screen: Entity, entry: EntryId) -> Vec<ServiceEvent> {
        buy_from(app, screen, MwService::Training, entry)
    }

    fn buy_from(app: &mut App, screen: Entity, service: MwService, entry: EntryId) -> Vec<ServiceEvent> {
        let request = ServiceRequest::BuyEntry {
            provider: TRAINER,
            kind: service.kind(),
            entry,
        };
        let mut seen = app
            .world_mut()
            .resource_mut::<Messages<ServiceEventMessage>>()
            .get_cursor_current();
        send(app, screen, ListOutcome::Request(request));
        let messages = app.world().resource::<Messages<ServiceEventMessage>>();
        seen.read(messages).map(|m| m.0.clone()).collect()
    }

    fn refused(events: &[ServiceEvent]) -> Vec<EntryRefusal> {
        events
            .iter()
            .filter_map(|e| match &e.kind {
                ServiceEventKind::EntryRefused { reason, .. } => Some(reason.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn training_is_refused_when_the_trainer_is_not_better_or_the_attribute_caps_it() {
        let (mut app, dialogue) = app(1000);
        let screen = open_list(&mut app, dialogue);
        // Disabled rows don't buy from the screen...
        assert_eq!(
            view(&mut app, screen).activate(&skill_entry(SPEECHCRAFT)),
            None
        );
        assert_eq!(view(&mut app, screen).asking(), None);
        // ...and the host refuses a forged request with the same reasons.
        let not_better = buy(&mut app, screen, skill_entry(SPEECHCRAFT));
        let capped = buy(&mut app, screen, skill_entry(DESTRUCTION));
        assert_eq!(
            (refused(&not_better), refused(&capped)),
            (
                vec![EntryRefusal::Refused(label("sServiceTrainingWords"))],
                vec![EntryRefusal::Refused(label("sNotifyMessage17"))]
            )
        );
        let not_offered = buy(&mut app, screen, skill_entry(0));
        assert_eq!(refused(&not_offered), [EntryRefusal::Unknown]);
        assert_eq!(gold(&app), 1000, "nothing paid");
        assert_eq!(global(&app, "gamehour"), None, "no time passed");
        assert!(
            app.world()
                .resource::<Messages<sf_stats_bevy::StatCommand>>()
                .is_empty()
        );
    }

    #[test]
    fn training_is_refused_when_the_gold_is_short() {
        let (mut app, dialogue) = app(10);
        let screen = open_list(&mut app, dialogue);
        let long_blade = skill_entry(LONG_BLADE);
        let v = view(&mut app, screen);
        assert!(v.row(&long_blade).unwrap().entry.price > 10);
        assert_eq!(
            v.row(&long_blade).unwrap().reason,
            Some(RowReason::TooExpensive)
        );
        assert_eq!(v.activate(&long_blade), None, "a greyed row");
        let events = buy(&mut app, screen, long_blade);
        assert_eq!(refused(&events), [EntryRefusal::TooExpensive]);
        assert_eq!(gold(&app), 10);
    }

    #[test]
    fn back_closes_the_list_back_to_the_dialogue() {
        let (mut app, dialogue) = app(1000);
        let screen = open_list(&mut app, dialogue);
        let close = view(&mut app, screen)
            .nav(ListNav::Back)
            .expect("Back closes");
        send(&mut app, screen, close);
        app.update();
        assert!(!is_open(&app, SERVICE_SCREEN) && is_open(&app, "dialogue"));
        assert!(list(&mut app).is_none(), "its root despawned");
        assert!(
            app.world().get_resource::<ActiveTalk>().is_some(),
            "the conversation goes on"
        );
        assert_eq!(
            app.world()
                .resource::<Rpg>()
                .service_list(PlayerId::HOST, TRAINER),
            None::<&OpenList>
        );
        // Training again opens a fresh list.
        let again = open_list(&mut app, dialogue);
        assert_eq!(view(&mut app, again).order().len(), 3);
    }

    /// However the dialogue closes under an open list (Back, goodbye, a stack close late in the
    /// frame), the talk settles once (it closes the host's list) and the list screen follows;
    /// the router despawns both roots.
    #[test]
    fn every_dialogue_close_closes_the_list_and_drops_both_roots() {
        use super::super::{DialogueClose, close_dialogue};
        for how in [DialogueClose::Back, DialogueClose::Goodbye, DialogueClose::PostUpdate, DialogueClose::Last] {
            let (mut app, dialogue) = app(1000);
            open_list(&mut app, dialogue);
            let late = matches!(how, DialogueClose::PostUpdate | DialogueClose::Last);
            assert_eq!(close_dialogue(&mut app, dialogue, how), late, "{how:?}: settled on the frame expected");
            assert!(!is_open(&app, SERVICE_SCREEN) && !is_open(&app, "dialogue"), "{how:?}");
            assert!(app.world().get_resource::<ActiveTalk>().is_none(), "{how:?}: the talk ended");
            assert_eq!(
                app.world().resource::<Rpg>().service_list(PlayerId::HOST, TRAINER),
                None::<&OpenList>,
                "{how:?}: the host's list closed"
            );
            assert!(list(&mut app).is_none(), "{how:?}: the list root despawned");
            assert!(app.world().get_entity(dialogue).is_err(), "{how:?}: the dialogue root despawned");
        }
    }

    #[test]
    fn goodbye_closes_the_list_and_the_dialogue() {
        let (mut app, dialogue) = app(1000);
        open_list(&mut app, dialogue);
        say(&mut app, dialogue, DialogueRequest::Goodbye);
        app.update();
        assert!(!is_open(&app, SERVICE_SCREEN) && !is_open(&app, "dialogue"));
        assert!(list(&mut app).is_none(), "the list root despawned");
        assert!(app.world().get_resource::<ActiveTalk>().is_none());
        assert_eq!(
            app.world()
                .resource::<Rpg>()
                .service_list(PlayerId::HOST, TRAINER),
            None::<&OpenList>,
            "goodbye closed the host's list"
        );
    }
}
