//! The screen for repairing one's own gear (`docs/specs/crafting-adapter.md` "Repair by the player", slice RP3):
//! `sf_ui_screens::list_screen` over the session of `crate::self_repair`. The world waits while it is open
//! (`records/screens.ron`).
//!
//! - **Opens** with a session, **closes** with it; leaving the screen by any way (Back, the stack cleared) ends the session.
//! - **Left** the damaged weapons and armour with their condition; choosing one is one try.
//! - **Right** the focused piece: its picture, what came of the last try, in the game's own words where its data has them,
//!   what stops the next, its condition with a bar, and the tool in use with its uses and quality.
//! - **The focus** stays on the piece that was tried. One that is whole leaves the list: the next takes its place, the one
//!   before it at the end of the list ([`settle`]). With none the screen says so and shows the tool.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use mw_rpg::Damaged;
use sf_records::{RecordDb, RecordId};
use sf_rpg::StackId;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::InventoryData;
use sf_ui_screens::{DetailBlock, DetailLine, ListDetail, ListGroup, ListPicture, ListRow, ListRowChosen, ListScreen, ListScreenModel, ScreenSystems};

use crate::dialogue::{Rpg, gmst_text};
use crate::inventory::ItemRecords;
use crate::inventory_ui::{carry_info, item_info};
use crate::magic_window::say;
use crate::self_repair::{Bench, Refusal, RepairEvent, RepairOpen, RepairRequest, RepairSession, Repairing, apply_requests, bench, open_session};
use crate::window_work::WindowWork;

/// The screen's id.
pub const SELF_REPAIR: &str = "self_repair";

/// After `self_repair::add`.
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.add_message::<ListRowChosen>();
    let ready = resource_exists::<UiRegistryRes>.and_then(resource_exists::<ScreenStackRes>).and_then(resource_exists::<Rpg>);
    app.add_systems(
        Update,
        (
            // Not before the first of the group: its condition is asked there, after everything that opens the window.
            forward.after(open_session).before(apply_requests),
            (follow, refresh).chain().after(apply_requests).before(ScreenSystems::Sync),
        )
            .in_set(WindowWork::SelfRepair)
            .run_if(ready),
    );
}

/// The chosen rows → requests.
fn forward(mut chosen: MessageReader<ListRowChosen>, mut out: MessageWriter<RepairRequest>) {
    for row in chosen.read().filter(|c| c.screen.as_str() == SELF_REPAIR) {
        if let Ok(stack) = row.key.parse() {
            out.write(RepairRequest::Mend(StackId(stack)));
        }
    }
}

/// The screen and the session open and end together (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn follow(
    mut commands: Commands,
    mut opened: MessageReader<RepairOpen>,
    mut session: ResMut<RepairSession>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
) {
    let asked = opened.read().count() > 0;
    match (session.open.is_some(), stack.0.is_open(SELF_REPAIR)) {
        (true, false) if asked => match stack.0.push(&registry.0, SELF_REPAIR) {
            Ok(_) => _ = commands.spawn((UiScreenRoot(SELF_REPAIR.into()), ListScreen::default())),
            Err(e) => {
                warn!("repair screen: {e:?}");
                session.open = None;
            }
        },
        (true, false) => session.open = None,
        (false, true) => _ = stack.0.close(SELF_REPAIR),
        _ => {}
    }
}

/// What the screen is written from.
#[derive(SystemParam)]
struct Read<'w> {
    session: Res<'w, RepairSession>,
    rpg: Res<'w, Rpg>,
    records: Option<Res<'w, ItemRecords>>,
    localizer: Option<Res<'w, UiLocalizer>>,
}

/// The open screen follows the session and the bag.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refresh(read: Read, mut screens: Query<(&UiScreenRoot, &mut ListScreen)>) {
    let (Some(at), Some(records)) = (&read.session.open, &read.records) else { return };
    let words = Words { db: &records.0, l: read.localizer.as_deref() };
    let model = words.model(at, &bench(&records.0, &read.rpg.state.pc.loadout, at));
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == SELF_REPAIR) {
        if screen.model != model {
            let tried = match &at.note {
                Some(RepairEvent::Tried { stack, .. }) => Some(stack.0.to_string()),
                _ => None,
            };
            settle(&mut screen, model.clone(), tried);
        }
    }
}

/// `model` on the screen, the focus where the player looks for it (module docs). `tried`: the row of the last try, whose
/// stack may have joined another.
fn settle(screen: &mut ListScreen, model: ListScreenModel, tried: Option<String>) {
    let (at, was) = (screen.focus(), screen.focused().map(|r| r.key.clone()));
    screen.model = model;
    if !was.into_iter().chain(tried).any(|key| screen.focus_key(&key)) {
        screen.focus_at(at);
    }
}

struct Words<'a> {
    db: &'a RecordDb,
    l: Option<&'a UiLocalizer>,
}

impl Words<'_> {
    fn own(&self, key: &str) -> String {
        say(self.l.map(|l| &l.0), key, &[])
    }

    /// The game's own text, else ours.
    fn games(&self, gmst: &str, key: &str) -> String {
        gmst_text(self.db, gmst, &self.own(key))
    }

    fn name(&self, item: &RecordId) -> String {
        item_info(self.db, item).name
    }

    fn picture(&self, item: &RecordId) -> ListPicture {
        ListPicture::of(&carry_info(self.db, &InventoryData::default(), item))
    }

    #[allow(clippy::cast_precision_loss, reason = "condition points")]
    fn model(&self, at: &Repairing, bench: &Bench) -> ListScreenModel {
        let l = self.l.map(|l| &l.0);
        let (notes, tool) = (self.lines(at, bench), self.tool(bench));
        // "Left" only after something was repaired here.
        let mended = matches!(at.note, Some(RepairEvent::Tried { .. }));
        let piece = |d: &Damaged| {
            let value = say(l, "self-repair-condition", &[("condition", d.condition.into()), ("best", d.max.into())]);
            let condition = DetailLine {
                name: self.own("self-repair-fact-condition"),
                value: value.clone(),
                fraction: Some((d.condition as f32 / d.max as f32).clamp(0.0, 1.0)),
                ..DetailLine::default()
            };
            let blocks = vec![DetailBlock { title: String::new(), lines: vec![condition] }, tool.clone()];
            ListRow {
                key: d.stack.0.to_string(),
                picture: Some(self.picture(d.item)),
                name: self.name(d.item),
                value,
                muted: bench.tool.is_none(),
                detail: ListDetail { notes: notes.clone(), blocks, ..ListDetail::default() },
                ..ListRow::default()
            }
        };
        ListScreenModel {
            title: self.games("sRepair", "self-repair-title"),
            about: self.own("self-repair-about"),
            groups: vec![ListGroup {
                title: self.own("self-repair-pieces"),
                value_title: self.own("self-repair-fact-condition"),
                rows: bench.rows.iter().map(piece).collect(),
            }],
            empty: self.own(if mended { "self-repair-nothing-left" } else { "self-repair-nothing" }),
            rest: ListDetail { notes: notes.clone(), blocks: vec![tool.clone()], ..ListDetail::default() },
            act: self.games("sRepair", "self-repair-title"),
        }
    }

    /// The tool in use, its uses and quality.
    fn tool(&self, bench: &Bench) -> DetailBlock {
        let line = bench.tool.map(|(_, item, tool)| {
            let quality = (f64::from(tool.quality) * 100.0).round() / 100.0;
            let about = say(self.l.map(|l| &l.0), "self-repair-tool-state", &[
                ("uses-word", self.games("sUses", "self-repair-uses").into()),
                ("uses", tool.uses.into()),
                ("quality-word", self.games("sQuality", "self-repair-quality").into()),
                ("quality", quality.into()),
            ]);
            DetailLine { picture: Some(self.picture(item)), name: self.name(item), about, ..DetailLine::default() }
        });
        let line = line.unwrap_or_else(|| DetailLine { name: self.own("self-repair-tool-none"), ..DetailLine::default() });
        DetailBlock { title: self.own("self-repair-tool"), lines: vec![line] }
    }

    /// What came of the last try, then what stops the next. That nothing is left is said by the empty list.
    fn lines(&self, at: &Repairing, bench: &Bench) -> Vec<String> {
        let mut lines = Vec::new();
        match &at.note {
            Some(RepairEvent::Refused(Refusal::Fighting)) => lines.push(self.games("sInventoryMessage2", "self-repair-refuse-combat")),
            Some(RepairEvent::Refused(Refusal::Impossible)) => lines.push(self.own("self-repair-impossible")),
            // What stops it is said below; a piece that is gone is gone from the list.
            Some(RepairEvent::Refused(Refusal::NoTool | Refusal::NothingToMend)) | None => {}
            Some(RepairEvent::Tried { item, points, tool_gone, .. }) => {
                let l = self.l.map(|l| &l.0);
                lines.push(match points {
                    Some(points) => say(l, "self-repair-mended", &[
                        ("item", self.name(item).into()),
                        ("result", self.games("sRepairSuccess", "self-repair-success").into()),
                        ("points", (*points).into()),
                    ]),
                    None => say(l, "self-repair-missed", &[("item", self.name(item).into()), ("result", self.games("sRepairFailed", "self-repair-failed").into())]),
                });
                if let Some(tool) = tool_gone {
                    let name = self.name(tool);
                    lines.push(gmst_text(self.db, "sNotifyMessage51", &say(l, "self-repair-used-up", &[("tool", name.clone().into())])).replace("%s", &name));
                }
            }
        }
        if !bench.rows.is_empty() && bench.tool.is_none() {
            lines.push(self.own("self-repair-no-tool"));
        }
        lines
    }
}
