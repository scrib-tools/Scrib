//! The Display page's rules (menus.md §6): what the player chose, which window sizes a monitor offers, and the
//! next change a window needs ([`DisplayPlan`]). `sf_ui_bevy`'s `DisplaySettingsPlugin` runs it on the real window.
//!
//! The rows and the list of sizes are records in [`DISPLAY_PATH`]; every size is in physical pixels.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordFormat};

use crate::{SettingOption, SettingValue, SettingsStore, UiRegistry, register_kinds};

/// The framework's file of the page's records.
pub const DISPLAY_PATH: &str = "framework/ui/display.ron";
/// Borderless on the monitor, or a window (`borderless`, `windowed`).
pub const WINDOW_MODE_KEY: &str = "sf.window_mode";
/// The window's size: `auto` or `<width>x<height>`.
pub const RESOLUTION_KEY: &str = "sf.resolution";
/// The monitor the window belongs on: `auto` or a [`NamedMonitor::id`].
pub const MONITOR_KEY: &str = "sf.monitor";
/// Whether a frame waits for the monitor.
pub const VSYNC_KEY: &str = "sf.vsync";
/// The list of [`SettingsStore::offer_options`] the sizes are given in.
pub const RESOLUTION_OPTIONS: &str = "display.resolutions";
/// The list the monitors are given in.
pub const MONITOR_OPTIONS: &str = "display.monitors";
/// The platform trait of a machine with more than one monitor ([`SettingsStore::set_trait`]).
pub const MULTI_MONITOR: &str = "multi_monitor";
/// Record kind of [`WindowSizes`].
pub const WINDOW_SIZES_KIND: &str = "ui.window_sizes";

/// Whether `key` is one of the page's settings.
pub fn is_display_key(key: &str) -> bool {
    [WINDOW_MODE_KEY, MONITOR_KEY, RESOLUTION_KEY, VSYNC_KEY].contains(&key)
}

/// Width and height in physical pixels.
pub type PixelSize = (u32, u32);

/// How the window covers the monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Borderless,
    Windowed,
}

/// The size a window was asked to have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowSize {
    /// A good size for the monitor ([`WindowSizes::resolve`]).
    #[default]
    Auto,
    Fixed(PixelSize),
}

/// The player's choice, as the store holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayChoice {
    pub mode: DisplayMode,
    /// The [`NamedMonitor::id`] of the chosen monitor; `None`: automatic.
    pub monitor: Option<String>,
    pub size: WindowSize,
    pub vsync: bool,
}

impl DisplayChoice {
    /// The values in force; `None` when the store has no Display page. A size that can't be read is `Auto`.
    pub fn from_store(store: &SettingsStore) -> Option<Self> {
        let text = |key: &str| match store.get(key) {
            Some(SettingValue::Text(v)) => Some(v.as_str()),
            _ => None,
        };
        Some(Self {
            mode: match text(WINDOW_MODE_KEY)? {
                "windowed" => DisplayMode::Windowed,
                _ => DisplayMode::Borderless,
            },
            monitor: text(MONITOR_KEY)
                .filter(|v| *v != "auto")
                .map(str::to_owned),
            size: parse_size(text(RESOLUTION_KEY)?).map_or(WindowSize::Auto, WindowSize::Fixed),
            vsync: store.get_bool(VSYNC_KEY)?,
        })
    }
}

/// A connected monitor, as the app sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedMonitor {
    /// The app's handle; a monitor plugged in again has another one.
    pub key: u64,
    /// The system's name for it: the output (`\\.\DISPLAY1`, `DP-1`) or the model.
    pub name: Option<String>,
    /// Its top left corner on the desktop.
    pub position: (i32, i32),
    pub size: PixelSize,
    pub primary: bool,
}

/// A connected monitor with what the settings file and the player call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedMonitor {
    /// The value stored: the name, with `#2` and so on for the next ones of the same name.
    pub id: String,
    pub monitor: ConnectedMonitor,
}

/// The connected monitors, from left to right on the desktop.
///
/// That order also tells monitors of one name apart: it stays over a restart, unlike the order the system lists them in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Monitors(Vec<NamedMonitor>);

impl Monitors {
    pub fn new(connected: impl IntoIterator<Item = ConnectedMonitor>) -> Self {
        let mut connected: Vec<_> = connected.into_iter().collect();
        connected.sort_by_key(|m| (m.position, m.key));
        let mut named: Vec<NamedMonitor> = Vec::new();
        for monitor in connected {
            let same = |m: &&NamedMonitor| m.monitor.name == monitor.name;
            let nth = named.iter().filter(same).count() + 1;
            let id = match (&monitor.name, nth) {
                (Some(name), 1) => name.clone(),
                (Some(name), _) => format!("{name} #{nth}"),
                (None, _) => format!("#{nth}"),
            };
            named.push(NamedMonitor { id, monitor });
        }
        Self(named)
    }

    /// More than one: there is something to choose.
    pub fn several(&self) -> bool {
        self.0.len() > 1
    }

    fn by_key(&self, key: u64) -> Option<&NamedMonitor> {
        self.0.iter().find(|m| m.monitor.key == key)
    }

    fn by_id(&self, id: &str) -> Option<&NamedMonitor> {
        self.0.iter().find(|m| m.id == id)
    }

    fn primary(&self) -> Option<&NamedMonitor> {
        self.0.iter().find(|m| m.monitor.primary)
    }

    /// The monitors for the store. The one in force is always among them, so a monitor that is away for a while doesn't
    /// cost the player their choice; without a size while it is away.
    pub fn options(&self, in_force: Option<&str>) -> Vec<SettingOption> {
        let here = self.0.iter().map(|m| {
            let (w, h) = m.monitor.size;
            SettingOption {
                id: m.id.clone(),
                label: format!("{} ({w} x {h})", shown(&m.id)),
            }
        });
        let away = in_force.filter(|id| self.by_id(id).is_none());
        let away = away.map(|id| SettingOption {
            id: id.to_owned(),
            label: shown(id).to_owned(),
        });
        here.chain(away).collect()
    }
}

/// A monitor's name without the prefix some systems put before a device.
fn shown(id: &str) -> &str {
    id.strip_prefix(r"\\.\").unwrap_or(id)
}

/// `1920x1080`.
fn parse_size(text: &str) -> Option<PixelSize> {
    let (w, h) = text.split_once('x')?;
    let size = (w.parse().ok()?, h.parse().ok()?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// A `ui.window_sizes` record: the sizes offered beside the monitor's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSizes {
    /// Nothing smaller is offered.
    pub smallest: PixelSize,
    /// The share of the monitor's width and height `auto` stays within.
    pub auto_share: f64,
    pub sizes: Vec<PixelSize>,
}

impl WindowSizes {
    /// A window of this size shows its frame on the monitor, so it can be moved and closed.
    fn fits(&self, size: PixelSize, monitor: PixelSize) -> bool {
        size.0 >= self.smallest.0
            && size.1 >= self.smallest.1
            && size.0 < monitor.0
            && size.1 < monitor.1
    }

    /// The sizes for a monitor, small to big: its video modes and [`Self::sizes`], those that fit. The size in force is
    /// always among them, so a monitor that is away for a while (a dock) doesn't cost the player their choice.
    pub fn offered(
        &self,
        monitor: PixelSize,
        modes: impl IntoIterator<Item = PixelSize>,
        in_force: WindowSize,
    ) -> Vec<PixelSize> {
        let all = modes.into_iter().chain(self.sizes.iter().copied());
        let mut sizes: Vec<_> = all.filter(|s| self.fits(*s, monitor)).collect();
        if let WindowSize::Fixed(size) = in_force {
            sizes.push(size);
        }
        sizes.sort_unstable();
        sizes.dedup();
        sizes
    }

    /// The size to give the window. A chosen size that doesn't fit this monitor is `Auto` for as long as it doesn't.
    pub fn resolve(&self, size: WindowSize, monitor: PixelSize) -> PixelSize {
        if let WindowSize::Fixed(size) = size
            && self.fits(size, monitor)
        {
            return size;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a pixel count"
        )]
        let share = |v: u32| (f64::from(v) * self.auto_share.clamp(0.0, 1.0)) as u32;
        let room = (share(monitor.0).max(1), share(monitor.1).max(1));
        let within = self.sizes.iter().filter(|s| s.0 <= room.0 && s.1 <= room.1);
        let biggest = within.max_by_key(|s| u64::from(s.0) * u64::from(s.1));
        let smallest = Some(self.smallest).filter(|s| self.fits(*s, monitor));
        biggest.copied().or(smallest).unwrap_or(room)
    }

    /// The window to open with, before any monitor is known.
    pub fn at_start(&self, size: WindowSize) -> PixelSize {
        match size {
            WindowSize::Fixed(size) => size,
            WindowSize::Auto => self.smallest,
        }
    }
}

/// The options of `sizes` for the store.
pub fn size_options(sizes: &[PixelSize]) -> Vec<SettingOption> {
    let option = |(w, h): &PixelSize| SettingOption {
        id: format!("{w}x{h}"),
        label: format!("{w} x {h}"),
    };
    sizes.iter().map(option).collect()
}

/// The page's settings (owned by the framework) and its window sizes from the text of [`DISPLAY_PATH`].
///
/// # Errors
/// What is wrong with the file, for the log.
pub fn read_display(text: &str) -> Result<(UiRegistry, WindowSizes), String> {
    let mut db = RecordDb::new();
    register_kinds(&mut db).map_err(|e| e.to_string())?;
    db.register_serde::<WindowSizes>(WINDOW_SIZES_KIND)
        .map_err(|e| e.to_string())?;
    let framework = db.add_source("sf", &[]);
    let outcome = sf_records::apply_record_file(&mut db, framework, text, RecordFormat::Ron)
        .map_err(|e| e.to_string())?;
    if !outcome.errors.is_empty() {
        return Err(format!("{:?}", outcome.errors));
    }
    let sizes = db.iter::<WindowSizes>().next().map(|(_, s)| s.clone());
    let sizes = sizes.ok_or_else(|| format!("no `{WINDOW_SIZES_KIND}` record"))?;
    let (registry, conflicts) = UiRegistry::build(&db);
    if !conflicts.is_empty() {
        return Err(format!("{conflicts:?}"));
    }
    Ok((registry, sizes))
}

/// The window as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresentWindow {
    pub mode: DisplayMode,
    pub size: PixelSize,
    pub vsync: bool,
}

/// What to change on the window now; empty: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowChange {
    pub mode: Option<DisplayMode>,
    /// The monitor to be on ([`ConnectedMonitor::key`]); `None`: the one it is on.
    pub monitor: Option<u64>,
    /// The new size, to be centred on that monitor.
    pub size: Option<PixelSize>,
    pub vsync: Option<bool>,
}

/// Turns the player's choice into window changes, one [`Self::step`] a frame.
///
/// It acts on a change of the choice only, so a window the player drags to another size stays. Leaving borderless takes two
/// steps: the system puts the window's old size back with the mode, on some platforms later, over a size asked for in the same go.
/// Another monitor is a step of its own for the same reason: one with another scale resizes the window that arrives.
///
/// A chosen monitor that is not connected is automatic for as long as it isn't, and gets the window when it is back.
/// Automatic leaves the window where the system opened it or the player put it.
#[derive(Clone, Debug, Default)]
pub struct DisplayPlan {
    seen: Option<DisplayChoice>,
    /// The window's size is to be set, once it is a window and its monitor is known.
    size_due: bool,
    /// The window's monitor went away: is it too big for the one it is on now?
    check_fit: bool,
    /// The window stays where it is, whatever monitor is chosen, until the player chooses another.
    held: bool,
    /// The chosen monitor the window was last sent to.
    aimed: Option<u64>,
    /// Where the window was before the player chose a monitor.
    left: Option<u64>,
    /// The monitor to go to in this step.
    move_due: Option<u64>,
    /// Where the window was sent, and the monitor the system said it was on then: it answers later.
    sent: Option<(u64, Option<u64>)>,
}

impl DisplayPlan {
    /// A plan that leaves the window alone until the player changes `choice`: a run with a window of its own.
    pub fn following(choice: DisplayChoice) -> Self {
        Self {
            seen: Some(choice),
            held: true,
            ..Self::default()
        }
    }

    /// The next [`Self::step`] may change the window although nothing else changed: a size or a move is due, or the system has
    /// not answered yet.
    pub fn has_steps(&self) -> bool {
        self.seen.is_none() || self.size_due || self.check_fit || self.move_due.is_some() || self.sent.is_some()
    }

    /// The monitor the window was on is gone.
    pub fn monitor_lost(&mut self) {
        self.check_fit = true;
    }

    /// The monitor the window is on, or on its way to. `on`: the one the system says. While neither is known, the primary one.
    pub fn monitor<'m>(&self, monitors: &'m Monitors, on: Option<u64>) -> Option<&'m NamedMonitor> {
        let known = |key: Option<u64>| monitors.by_key(key?);
        known(self.sent.map(|(to, _)| to))
            .or_else(|| known(on))
            .or_else(|| monitors.primary())
            .or_else(|| monitors.0.first())
    }

    /// Finds out whether the window has to go to another monitor.
    fn aim(
        &mut self,
        before: Option<&DisplayChoice>,
        choice: &DisplayChoice,
        monitors: &Monitors,
        on: Option<u64>,
    ) {
        if let Some((to, from)) = &mut self.sent {
            let settled = on.is_some_and(|on| *to == on || *from.get_or_insert(on) != on);
            if settled || monitors.by_key(*to).is_none() {
                self.sent = None;
            }
        }
        let picked = before.is_some_and(|b| b.monitor != choice.monitor);
        self.held &= !picked;
        let chosen = choice.monitor.as_deref().filter(|_| !self.held);
        let chosen = chosen
            .and_then(|id| monitors.by_id(id))
            .map(|m| m.monitor.key);
        if picked && self.aimed.is_none() {
            self.left = on;
        }
        if chosen.is_some() {
            if chosen != self.aimed {
                self.move_due = chosen;
            }
        } else if picked {
            let left = self.left.and_then(|key| monitors.by_key(key));
            self.move_due = left.or_else(|| monitors.primary()).map(|m| m.monitor.key);
        }
        self.aimed = chosen;
    }

    fn send(&mut self, on: Option<u64>) -> Option<u64> {
        let to = self.move_due.take()?;
        self.sent = Some((to, on));
        Some(to)
    }

    /// The changes to make this frame. `on`: the monitor the system says the window is on. `monitors` is empty and `on`
    /// `None` until they are known.
    pub fn step(
        &mut self,
        choice: &DisplayChoice,
        window: PresentWindow,
        monitors: &Monitors,
        on: Option<u64>,
        sizes: &WindowSizes,
    ) -> WindowChange {
        let mut change = WindowChange::default();
        let before = self.seen.replace(choice.clone());
        self.aim(before.as_ref(), choice, monitors, on);
        let before = before.as_ref();
        if before.is_none_or(|b| b.vsync != choice.vsync) && window.vsync != choice.vsync {
            change.vsync = Some(choice.vsync);
        }
        if before.is_none_or(|b| (b.mode, b.size) != (choice.mode, choice.size)) {
            self.size_due = true;
            if window.mode != choice.mode {
                change.mode = Some(choice.mode);
                // A window that leaves borderless is put back where it was before, maybe on another monitor.
                self.move_due = self.move_due.or(self.aimed);
                if choice.mode == DisplayMode::Borderless {
                    change.monitor = self.send(on);
                }
                return change;
            }
        }
        if let Some(to) = self.send(on) {
            change.monitor = Some(to);
            self.size_due = true;
            return change;
        }
        if window.mode != DisplayMode::Windowed {
            self.size_due = false;
            self.check_fit = false;
            return change;
        }
        let Some(monitor) = self.monitor(monitors, on).map(|m| m.monitor.size) else {
            return change;
        };
        let too_big = window.size.0 > monitor.0 || window.size.1 > monitor.1;
        let shrink = std::mem::take(&mut self.check_fit) && too_big;
        if std::mem::take(&mut self.size_due) || shrink {
            let size = sizes.resolve(choice.size, monitor);
            change.size = (size != window.size).then_some(size);
            change.monitor = change.size.and(self.sent).map(|(to, _)| to);
        }
        change
    }
}
