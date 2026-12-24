//! The Display page on the real window (menus.md §6; the rules are `sf_ui::display`).
//!
//! - [`DisplaySettingsPlugin`] adds the page's rows to the registry and the store. Before the first window is created it
//!   gives the primary [`Window`] the saved mode, size and vsync, so the game never opens in one mode to jump to another.
//! - Each frame the player's choice (an apply, a revert, a console write: any value in the store) becomes at most one
//!   step of window changes ([`sf_ui::display::DisplayPlan`]): the mode first, the size a frame later. Changed together,
//!   `bevy_winit` 0.20.1 `system.rs` asks for both in one go, while leaving fullscreen makes the system restore the old window
//!   (winit 0.30.13 `SetWindowPlacement`; other platforms answer later).
//! - The monitors, and the sizes of the one the window is on, are offered once monitors exist (after the start), and again
//!   when one comes or goes or the window is on another one.
//! - A saved monitor gets the window in the first frame, not at its creation: `bevy_winit` 0.20.1 `state.rs` creates the
//!   window in `resumed` and lists the monitors in `about_to_wait` after it, so no [`MonitorSelection`] finds one before.
//!
//! No exclusive fullscreen: winit 0.30.13 (`platform_impl/windows/window.rs`) asserts that the mode change worked, so a mode
//! the driver refuses ends the program instead of going back.

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_window::{
    Monitor, MonitorSelection, OnMonitor, PresentMode, PrimaryMonitor, PrimaryWindow, Window,
    WindowMode, WindowPosition,
};
use sf_ui::display::{
    ConnectedMonitor, DisplayChoice, DisplayMode, DisplayPlan, MONITOR_OPTIONS, MULTI_MONITOR,
    Monitors, PixelSize, PresentWindow, RESOLUTION_OPTIONS, WindowChange, WindowSize, WindowSizes,
    size_options,
};
use sf_ui::{SettingOption, UiRegistry};

use crate::{UiRegistryRes, UiSettingsStore, settings};

/// Adds the Display page and applies it to the primary window. Add it after [`UiRegistryRes`] and the primary window exist.
pub struct DisplaySettingsPlugin {
    /// The page's rows and window sizes (`sf_ui::display::read_display`).
    pub rows: UiRegistry,
    pub sizes: WindowSizes,
    /// Open the window as saved. Off for a run that has a window of its own (a given resolution, a benchmark, a
    /// screenshot): it keeps that window until the player changes a row.
    pub apply_saved: bool,
}

/// The plan and what the store was last offered for.
#[derive(Resource)]
struct Display {
    sizes: WindowSizes,
    plan: DisplayPlan,
    monitor: Option<u64>,
    /// The monitor, its size and the size in force the sizes were offered for.
    sizes_for: Option<(u64, PixelSize, WindowSize)>,
    /// The monitors offered and the one in force then.
    monitors_for: Option<(Monitors, Option<String>)>,
}

impl Plugin for DisplaySettingsPlugin {
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        if let Some(mut ui) = world.get_resource_mut::<UiRegistryRes>() {
            ui.0.extend_settings(&self.rows);
        }
        world.insert_resource(Display {
            sizes: self.sizes.clone(),
            plan: DisplayPlan::default(),
            monitor: None,
            sizes_for: None,
            monitors_for: None,
        });
        app.add_systems(PreUpdate, apply_display.run_if(display_moved).after(settings::tick_setting_trial));
    }

    /// Every plugin is built: the machine file is read, the window's entity is there, the OS window not yet.
    fn cleanup(&self, app: &mut App) {
        let world = app.world_mut();
        let Some(mut store) = world.get_resource_mut::<UiSettingsStore>() else {
            return;
        };
        // A store made before the rows were registered.
        for issue in store.0.add_settings(&self.rows) {
            log::warn!("display settings: {issue}");
        }
        let Some(choice) = DisplayChoice::from_store(&store.0) else {
            return;
        };
        if !self.apply_saved {
            world.resource_mut::<Display>().plan = DisplayPlan::following(choice);
            return;
        }
        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        let Ok(mut window) = windows.single_mut(world) else {
            return;
        };
        window.present_mode = present_mode(choice.vsync);
        if choice.mode == DisplayMode::Windowed {
            let (w, h) = self.sizes.at_start(choice.size);
            window.mode = WindowMode::Windowed;
            window.resolution.set_physical_resolution(w, h);
            window.position = WindowPosition::Centered(MonitorSelection::Primary);
        }
    }
}

/// On: `Fifo`, which every platform has. Off: the best the platform has without waiting.
fn present_mode(vsync: bool) -> PresentMode {
    if vsync {
        PresentMode::Fifo
    } else {
        PresentMode::AutoNoVsync
    }
}

fn present(window: &Window) -> PresentWindow {
    let size = window.physical_size();
    PresentWindow {
        mode: match window.mode {
            WindowMode::Windowed => DisplayMode::Windowed,
            _ => DisplayMode::Borderless,
        },
        size: (size.x, size.y),
        vsync: matches!(
            window.present_mode,
            PresentMode::Fifo | PresentMode::FifoRelaxed | PresentMode::AutoVsync
        ),
    }
}

/// The window came, or is on another monitor; a monitor came or changed.
type NewWindow = (With<PrimaryWindow>, Or<(Added<Window>, Added<PrimaryWindow>, Changed<OnMonitor>)>);
type NewMonitor = Or<(Changed<Monitor>, Added<PrimaryMonitor>)>;

/// Run condition of [`apply_display`]: the player's choice or what it depends on changed, or the plan has steps left.
fn display_moved(
    display: Res<Display>,
    store: Option<Res<UiSettingsStore>>,
    windows: Query<(), NewWindow>,
    monitors: Query<(), NewMonitor>,
    mut gone: RemovedComponents<Monitor>,
    mut left: RemovedComponents<OnMonitor>,
) -> bool {
    // All of them are read: no `||`.
    (gone.read().count() > 0)
        | (left.read().count() > 0)
        | display.plan.has_steps()
        | store.is_some_and(|s| s.is_changed())
        | !windows.is_empty()
        | !monitors.is_empty()
}

/// Makes the plan's next change and offers the monitors and the sizes of the window's own.
fn apply_display(
    mut display: ResMut<Display>,
    store: Option<ResMut<UiSettingsStore>>,
    monitors: Query<(Entity, &Monitor, Has<PrimaryMonitor>)>,
    mut windows: Query<(&mut Window, Option<&OnMonitor>), With<PrimaryWindow>>,
) {
    let (Some(mut store), Ok((mut window, on))) = (store, windows.single_mut()) else {
        return;
    };
    let Some(choice) = DisplayChoice::from_store(&store.0) else {
        return;
    };
    let display = &mut *display;
    let known = Monitors::new(
        monitors
            .iter()
            .map(|(entity, m, primary)| ConnectedMonitor {
                key: entity.to_bits(),
                name: m.name.clone(),
                position: m.physical_position.into(),
                size: m.physical_size().into(),
                primary,
            }),
    );
    let there = |key: u64| {
        let entity = Entity::try_from_bits(key)?;
        monitors.get(entity).ok()
    };
    if display.monitor.is_some_and(|m| there(m).is_none()) {
        display.monitor = None;
        display.plan.monitor_lost();
    }
    let on = on.map(|on| on.0.to_bits());
    let now = present(&window);
    let change = display.plan.step(&choice, now, &known, on, &display.sizes);
    if change != WindowChange::default() {
        log::info!("display: {change:?} (window {now:?}, monitors {known:?}, on {on:?})");
        make(&mut window, change);
    }
    let Some(own) = display.plan.monitor(&known, on) else {
        return;
    };
    let (key, pixels) = (own.monitor.key, own.monitor.size);
    display.monitor = Some(key);
    let sizes_for = Some((key, pixels, choice.size));
    if display.sizes_for != sizes_for
        && let Some((_, monitor, _)) = there(key)
    {
        display.sizes_for = sizes_for;
        let modes = monitor.video_modes.iter().map(|m| m.physical_size.into());
        let list = display.sizes.offered(pixels, modes, choice.size);
        offer(&mut store, RESOLUTION_OPTIONS, size_options(&list));
    }
    let monitors_for = Some((known, choice.monitor));
    if display.monitors_for != monitors_for
        && let Some((known, chosen)) = &monitors_for
    {
        store.0.set_trait(MULTI_MONITOR, known.several());
        let list = known.options(chosen.as_deref());
        offer(&mut store, MONITOR_OPTIONS, list);
        display.monitors_for = monitors_for;
    }
}

fn offer(store: &mut UiSettingsStore, provider: &str, options: Vec<SettingOption>) {
    for issue in store.0.offer_options(provider, options) {
        log::warn!("display settings: {issue}");
    }
}

fn make(window: &mut Window, change: WindowChange) {
    if let Some(vsync) = change.vsync {
        window.present_mode = present_mode(vsync);
    }
    let to = change.monitor.and_then(Entity::try_from_bits);
    let on = to.map_or(MonitorSelection::Current, MonitorSelection::Entity);
    let windowed = match change.mode {
        Some(mode) => mode == DisplayMode::Windowed,
        None => window.mode == WindowMode::Windowed,
    };
    if windowed {
        window.mode = WindowMode::Windowed;
    } else if change.mode.is_some() || to.is_some() {
        window.mode = WindowMode::BorderlessFullscreen(on);
    }
    if let Some((w, h)) = change.size {
        window.resolution.set_physical_resolution(w, h);
    }
    if windowed && (change.size.is_some() || to.is_some()) {
        window.position = WindowPosition::Centered(on);
    }
}
