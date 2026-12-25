//! The screen for repairing one's own gear (`docs/specs/crafting-adapter.md` "Repair by the player", slice RP3):
//! `sf_ui_screens::sheet_screen` over the session of `crate::self_repair`. The world waits while it is open
//! (`records/screens.ron`).
//!
//! - **Opens** with a session, **closes** with it; leaving the screen by any way (Back, Close, the stack cleared) ends the
//!   session.
//! - **Left** the damaged weapons and armour, each with its condition as a number and a line; choosing one is one try.
//!   **Right** the tool in use with its uses and quality, and Close, for the mouse.
//! - **The lines at the bottom** say what came of the last try, in the game's own words where its data has them, then what
//!   stops the next: nothing left to mend, or no tool. They are the same on every row, so the mouse never hides them.
//! - **The focus** stays on the piece that was tried. One that is whole leaves the list: the next takes its place, the one
//!   before it at the end of the list, Close when none is left ([`settle`]).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use sf_records::{RecordDb, RecordId};
use sf_rpg::StackId;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView};

use crate::dialogue::{Rpg, gmst_text};
use crate::inventory::ItemRecords;
use crate::inventory_ui::item_info;
use crate::magic_window::say;
use crate::self_repair::{Bench, Refusal, RepairEvent, RepairOpen, RepairRequest, RepairSession, Repairing, apply_requests, bench, open_session};
use crate::window_work::WindowWork;

/// The screen's id.
pub const SELF_REPAIR: &str = "self_repair";

/// The Close row's key; a piece's is its stack's number.
pub(crate) const CLOSE: &str = "close";

/// The column of the damaged pieces.
const PIECES: usize = 0; // tunables: const (layout, a column's index)

/// After `self_repair::add`.
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.add_message::<SheetRowChosen>();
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
fn forward(mut chosen: MessageReader<SheetRowChosen>, mut out: MessageWriter<RepairRequest>) {
    for row in chosen.read().filter(|c| c.screen.as_str() == SELF_REPAIR) {
        if row.key == CLOSE {
            out.write(RepairRequest::Close);
        } else if let Ok(stack) = row.key.parse() {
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
            Ok(_) => _ = commands.spawn((UiScreenRoot(SELF_REPAIR.into()), SheetScreen::default())),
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
fn refresh(read: Read, mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>) {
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
fn settle(screen: &mut SheetScreen, model: SheetScreenModel, tried: Option<String>) {
    let (at, was) = (screen.focus(), screen.focused().map(|r| r.key.clone()));
    screen.model = model;
    if at.column != PIECES {
        return;
    }
    let keys: Vec<&str> = screen.model.columns[PIECES].iter().flat_map(|s| &s.rows).map(|r| r.key.as_str()).collect();
    let kept = [was, tried].into_iter().flatten().find(|key| keys.contains(&key.as_str()));
    let key = kept.or_else(|| keys.get(at.row).or(keys.last()).map(|k| (*k).to_owned()));
    screen.focus_key(key.as_deref().unwrap_or(CLOSE));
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

    #[allow(clippy::cast_precision_loss, reason = "condition points")]
    fn model(&self, at: &Repairing, bench: &Bench) -> SheetScreenModel {
        let l = self.l.map(|l| &l.0);
        let detail = self.lines(at, bench);
        let row = |name, value| SheetRow { name, value, detail: detail.clone(), ..SheetRow::default() };
        let pieces = bench.rows.iter().map(|d| SheetRow {
            progress: Some((d.condition as f32 / d.max as f32).clamp(0.0, 1.0)),
            key: d.stack.0.to_string(),
            muted: bench.tool.is_none(),
            ..row(self.name(d.item), say(l, "self-repair-condition", &[("condition", d.condition.into()), ("best", d.max.into())]))
        });
        let tool = bench.tool.map(|(_, item, tool)| {
            let quality = (f64::from(tool.quality) * 100.0).round() / 100.0;
            let value = say(l, "self-repair-tool-state", &[
                ("uses-word", self.games("sUses", "self-repair-uses").into()),
                ("uses", tool.uses.into()),
                ("quality-word", self.games("sQuality", "self-repair-quality").into()),
                ("quality", quality.into()),
            ]);
            row(self.name(item), value)
        });
        let tool = tool.unwrap_or_else(|| SheetRow { muted: true, ..row(self.own("self-repair-tool-none"), String::new()) });
        let close = SheetRow { key: CLOSE.to_owned(), ..row(self.own("self-repair-close"), String::new()) };
        let section = |title, rows| SheetSectionView { title, rows };
        SheetScreenModel {
            heading: self.games("sRepair", "self-repair-title"),
            about: self.own("self-repair-about"),
            columns: vec![
                vec![section(self.own("self-repair-pieces"), pieces.collect())],
                vec![section(self.own("self-repair-tool"), vec![tool]), section(String::new(), vec![close])],
            ],
        }
    }

    /// The lines at the bottom (module docs).
    fn lines(&self, at: &Repairing, bench: &Bench) -> String {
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
        if bench.rows.is_empty() {
            lines.push(self.own("self-repair-nothing-left"));
        } else if bench.tool.is_none() {
            lines.push(self.own("self-repair-no-tool"));
        }
        lines.join("\n")
    }
}
