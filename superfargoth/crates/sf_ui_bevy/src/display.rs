//! The Display page on the real window (menus.md §6; the rules are `sf_ui::display`).
//!
//! - [`DisplaySettingsPlugin`] adds the page's rows to the registry and the store. Before the first window is created it
//!   gives the primary [`Window`] the saved mode, size and vsync, so the game never opens in one mode to jump to another.
//! - Each frame the player's choice (an apply, a revert, a console write: any value in the store) becomes at most one
//!   step of window changes ([`sf_ui::display::DisplayPlan`]): the mode first, the size a frame later. Changed together,
//!   `bevy_winit` 0.20.1 `system.rs` asks for both in one go, while leaving fullscreen makes the system restore the old window
//!   (winit 0.30.13 `SetWindowPlacement`; other platforms answer later).
//! - The sizes of the monitor the window is on are offered once monitors exist (after the start), and again when the window is
//!   on another one.
//!
//! No exclusive fullscreen: winit 0.30.13 (`platform_impl/windows/window.rs`) asserts that the mode change worked, so a mode
//! the driver refuses ends the program instead of going back.

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_window::{
    Monitor, MonitorSelection, OnMonitor, PresentMode, PrimaryMonitor, PrimaryWindow, Window,
    WindowMode, WindowPosition,
};
use sf_ui::UiRegistry;
use sf_ui::display::{
    DisplayChoice, DisplayMode, DisplayPlan, PixelSize, PresentWindow, RESOLUTION_OPTIONS,
    WindowChange, WindowSize, WindowSizes, size_options,
};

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
    monitor: Option<Entity>,
    offered: Option<(PixelSize, WindowSize)>,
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
            offered: None,
        });
        app.add_systems(PreUpdate, apply_display.after(settings::tick_setting_trial));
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

/// Offers the monitor's sizes and makes the plan's next change.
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
    if display.monitor.is_some_and(|m| !monitors.contains(m)) {
        display.monitor = None;
        display.plan.monitor_lost();
    }
    let monitor = on
        .and_then(|on| monitors.get(on.0).ok())
        .or_else(|| monitors.iter().max_by_key(|(_, _, primary)| *primary));
    let mut size = None;
    if let Some((entity, monitor, _)) = monitor {
        let pixels = (monitor.physical_width, monitor.physical_height);
        size = Some(pixels);
        let offer = Some((pixels, choice.size));
        if display.monitor != Some(entity) || display.offered != offer {
            display.monitor = Some(entity);
            display.offered = offer;
            let modes = monitor.video_modes.iter().map(|m| m.physical_size.into());
            let list = display.sizes.offered(pixels, modes, choice.size);
            for issue in store
                .0
                .offer_options(RESOLUTION_OPTIONS, size_options(&list))
            {
                log::warn!("display settings: {issue}");
            }
        }
    }
    let now = present(&window);
    let change = display.plan.step(choice, now, size, &display.sizes);
    if change != WindowChange::default() {
        log::info!("display: {change:?} (window {now:?}, monitor {size:?})");
        make(&mut window, change);
    }
}

fn make(window: &mut Window, change: WindowChange) {
    if let Some(vsync) = change.vsync {
        window.present_mode = present_mode(vsync);
    }
    match change.mode {
        Some(DisplayMode::Borderless) => {
            window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
        }
        Some(DisplayMode::Windowed) => window.mode = WindowMode::Windowed,
        None => {}
    }
    if let Some((w, h)) = change.size {
        window.resolution.set_physical_resolution(w, h);
        window.position = WindowPosition::Centered(MonitorSelection::Current);
    }
}
