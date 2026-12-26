//! The engine's developer tools in this game ([`DevTools`]): frame times (F3), feature switches with their cost (Ctrl+F3), the
//! console (backquote or F1) with `ab`, `sweep` and
//! the `level.` commands that change the level one stands in, and what the command line changes (`--set`, `--tunables`). While a benchmark
//! measures there are no panels and no console, and its report says which values were not the game's own; what it compares
//! (`--ab`) is changed here.

use std::path::PathBuf;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputSystems;
use sf_camera_bevy::PlayerCamera;
use sf_console_bevy::overlay::{ConsoleInputSystems, ConsoleOverlayPlugin};
use sf_console_bevy::{ConsoleOpen, ConsolePlugin};
use sf_devpanel_bevy::console_ab::ConsoleAbPlugin;
use sf_devpanel_bevy::features_panel::FeaturesPanelPlugin;
use sf_devpanel_bevy::flip_ab::{self, FlipAbPlugin};
use sf_devpanel_bevy::keys::PanelKeysPlugin;
use sf_devpanel_bevy::perf_panel::PerfPanelPlugin;
use sf_devpanel_bevy::run_tunables::RunTunables;
use sf_devpanel_bevy::switch_probe::SwitchProbePlugin;
use sf_devpanel_bevy::{MeasuredCamera, RunPlace};
use sf_diag_bevy::{DiagScenario, DiagSettings};
use sf_level::Level;
use sf_level_edit_bevy::{LevelEditHost, LevelEditPlugin};
use sf_scenekit_bevy::ControlsPause;
use sf_tunables_bevy::catalog::{Catalog, TunableList, run_overrides};
use sf_tunables_bevy::overrides::OverrideSet;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::ActiveLevel;

/// Every list of tunables a run of the sample registers; the sky's only with a window, where the start warns of a missing one.
const TUNABLES: &[TunableList] = &[
    ("sf_sample", crate::TUNABLES),
    ("sf_ai_bevy::perception", sf_ai_bevy::perception::PERCEPTION_TUNABLES),
    ("sf_ai_bevy::concerns", sf_ai_bevy::concerns::CONCERN_TUNABLES),
    ("sf_ai_bevy::combat", sf_ai_bevy::combat::COMBAT_TUNABLES),
    ("sf_ai_bevy::fighter", sf_ai_bevy::fighter::FIGHTER_TUNABLES),
    ("sf_ai_bevy::memory", sf_ai_bevy::memory::MEMORY_TUNABLES),
    ("sf_controller::balance", sf_controller::balance::TUNABLES),
    ("sf_ai_bevy::cover", sf_ai_bevy::cover::COVER_TUNABLES),
    ("sf_controller::brush", sf_controller::brush::TUNABLES),
    ("sf_ai_bevy::flight", sf_ai_bevy::flight::FLIGHT_TUNABLES),
    ("sf_ai_bevy::callouts", sf_ai_bevy::callouts::CALLOUT_TUNABLES),
    ("sf_ai_bevy::discovery", sf_ai_bevy::discovery::DISCOVER_TUNABLES),
    ("sf_combat", sf_combat::ALL_TUNABLES),
    ("sf_death_bevy", sf_death_bevy::TUNABLES),
    ("sf_devpanel_bevy::console_ab", sf_devpanel_bevy::console_ab::TUNABLES),
    ("sf_devpanel_bevy::flip_ab", flip_ab::TUNABLES),
    ("sf_devpanel_bevy::perf_panel", sf_devpanel_bevy::perf_panel::TUNABLES),
    ("sf_devpanel_bevy::switch_probe", sf_devpanel_bevy::switch_probe::TUNABLES),
    ("sf_fx", sf_fx_bevy::sf_fx::TUNABLES),
    ("sf_interaction_bevy", sf_interaction_bevy::TUNABLES),
    #[cfg(feature = "net")]
    ("sf_net", sf_net::TUNABLES),
    #[cfg(feature = "net")]
    ("sf_ui_screens::name_tags", sf_ui_screens::name_tags::TUNABLES),
    ("sf_physics_bevy::body_block", sf_physics_bevy::body_block::TUNABLES),
    ("sf_physics_bevy::knockdown", sf_physics_bevy::KNOCKDOWN_TUNABLES),
    ("sf_physics_bevy::stream", sf_physics_bevy::stream::TUNABLES),
    ("sf_rpg", sf_rpg::TUNABLES),
    ("sf_rpg_ui", sf_rpg_ui::TUNABLES),
    ("sf_save_bevy", sf_save_bevy::TUNABLES),
    ("sf_sky::cascade_hold", sf_sky_bevy::sf_sky::cascade_hold::TUNABLES),
    ("sf_sky::exposure", sf_sky_bevy::sf_sky::exposure::TUNABLES),
    ("sf_sky::fill", sf_sky_bevy::sf_sky::fill::TUNABLES),
    ("sf_sky::lamp_cache", sf_sky_bevy::sf_sky::lamp_cache::TUNABLES),
    ("sf_sky::local_shadows", sf_sky_bevy::sf_sky::local_shadows::TUNABLES),
    ("sf_sky::shadow_atlas", sf_sky_bevy::sf_sky::shadow_atlas::TUNABLES),
    ("sf_sky::sun_gate", sf_sky_bevy::sf_sky::sun_gate::TUNABLES),
    ("sf_sky::sun_step", sf_sky_bevy::sf_sky::sun_step::TUNABLES),
    ("sf_sky_bevy::moon", sf_sky_bevy::MOON_TUNABLES),
    ("sf_sky_bevy::quality", sf_sky_bevy::quality::TUNABLES),
    ("sf_sky_bevy::shadow_budget", sf_sky_bevy::SHADOW_BUDGET_TUNABLES),
    ("sf_shore", sf_shore::TUNABLES),
    ("sf_ship_bevy", sf_ship_bevy::TUNABLES),
    ("sf_swim_bevy::speed", sf_swim_bevy::swim::SPEED_TUNABLES),
    ("sf_swim_bevy::stroke", sf_swim_bevy::swim::STROKE_TUNABLES),
    ("sf_ui::hud_layout", sf_ui::HUD_TUNABLES),
    ("sf_ui::page", sf_ui::page::PAGE_TUNABLES),
    ("sf_ui::sizes", sf_ui::SIZE_TUNABLES),
    ("sf_ui::typing", sf_ui::typing::TYPING_TUNABLES),
    ("sf_water", sf_water::TUNABLES),
    ("sf_water::breath", sf_water::breath::TUNABLES),
    ("sf_water::buoyancy", sf_water::buoyancy::TUNABLES),
    ("sf_water::caustics", sf_water::caustics::TUNABLES),
    ("sf_water::joins", sf_water::joins::TUNABLES),
    ("sf_water::lens", sf_water::lens::TUNABLES),
    ("sf_water::level_map", sf_water::level_map::TUNABLES),
    ("sf_water::shafts", sf_water::shafts::TUNABLES),
    ("sf_water::swim", sf_water::swim::TUNABLES),
    ("sf_water::waterline", sf_water::waterline::TUNABLES),
    ("sf_water_bevy", sf_water_bevy::TUNABLES),
    ("sf_water_bevy::caustics", sf_water_bevy::CAUSTICS_TUNABLES),
    ("sf_water_bevy::shafts", sf_water_bevy::SHAFTS_TUNABLES),
];

/// Adds the tools. After [`crate::SamplePlugin`]; a game that ships without them leaves this out.
pub struct DevTools {
    sets: Vec<OverrideSet>,
    levels: Option<PathBuf>,
}

impl DevTools {
    /// `set`: `name=value` each; `files`: TOML files of the same. A later one wins, `set` over the files.
    ///
    /// # Errors
    /// A file that cannot be read, or something that is no `name=value`. A name or value the game refuses ends its start.
    pub fn new(set: &[String], files: &[PathBuf]) -> Result<Self, String> {
        Ok(Self { sets: run_overrides(set, files, false, None)?, levels: None })
    }

    /// The console's `level.save` writes into `folder`; without one it saves nothing.
    #[must_use]
    pub fn saving_levels_in(self, folder: impl Into<PathBuf>) -> Self {
        Self { levels: Some(folder.into()), ..self }
    }

    /// Every tunable a run of the sample has, without starting one.
    #[must_use]
    pub fn catalog() -> Catalog {
        Catalog::new(TUNABLES)
    }
}

impl Plugin for DevTools {
    fn build(&self, app: &mut App) {
        let measured = app.world().contains_resource::<DiagScenario>();
        app.add_plugins(RunTunables {
            sets: self.sets.clone(),
            bench: measured,
            catalog: Self::catalog(),
            listed_in: "sf_sample/src/dev.rs `TUNABLES`",
            names_from: "`tunables` in the console",
        });
        if measured {
            // After the values of the command line: it checks the number against what they left.
            let ab = app.world().resource::<DiagSettings>().ab.clone();
            if !ab.is_empty() {
                app.add_plugins(FlipAbPlugin(ab));
            }
            return;
        }
        app.init_resource::<PanelHolds>()
            .insert_resource(ControlsPause {
                get: |w| w.get_resource::<PanelHolds>().map(|p| p.0),
                set: |w, on| w.insert_resource(PanelHolds(on)),
                // The menus hold the player on their own (`pause::wait`), so none is ever left over here.
                menu: |_| false,
            })
            .insert_resource(RunPlace { scene: |w| Some(format!("sample {}", w.get_resource::<ActiveLevel>()?.0.name)), upscaler: |_| None })
            .register_required_components::<PlayerCamera, MeasuredCamera>();
        // The open console takes the keys before the game's actions read them.
        app.configure_sets(PreUpdate, ConsoleInputSystems.before(EnhancedInputSystems::Prepare).before(EnhancedInputSystems::Update))
            .add_plugins((ConsolePlugin, ConsoleOverlayPlugin, PerfPanelPlugin, FeaturesPanelPlugin, SwitchProbePlugin, ConsoleAbPlugin, PanelKeysPlugin))
            .insert_resource(LevelEditHost { level: standing, folder: self.levels.clone(), built: |_, _, _| {} })
            .add_plugins(LevelEditPlugin);
    }
}

/// The level one plays, for the console's `level.` commands.
fn standing(world: &World) -> Option<(Level, WorldspaceId)> {
    let ws = world.get_resource::<ActiveWorldspace>()?.0.clone()?;
    Some((world.get_resource::<ActiveLevel>()?.0.clone(), ws))
}

/// An open panel has the mouse and the keys; the game goes on, so that what it shows is the game's.
#[derive(Resource, Default)]
pub(crate) struct PanelHolds(bool);

/// What of the tools is open; without [`DevTools`], nothing.
#[derive(SystemParam)]
pub(crate) struct OpenTools<'w> {
    panel: Option<Res<'w, PanelHolds>>,
    console: Option<Res<'w, ConsoleOpen>>,
}

impl OpenTools<'_> {
    /// The player's keys rest.
    pub(crate) fn hold_keys(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.0)
    }

    /// The mouse is free to click.
    pub(crate) fn free_cursor(&self) -> bool {
        self.hold_keys() || self.console.as_ref().is_some_and(|c| c.0)
    }
}
