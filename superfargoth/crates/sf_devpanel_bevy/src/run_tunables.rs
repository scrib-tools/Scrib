//! What a run was told to change ([`RunTunables`]): `--set` and tunables files are applied once every plugin registered
//! its tunables. A refused name or value ends the run before the first frame: a typo must not silently measure the
//! default. A benchmark records every value that is not at its default ([`TUNABLES_META`]), so its line can be repeated.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{error, info, warn};
use sf_diag_bevy::DiagSettings;
use sf_tunables_bevy::catalog::non_default_label;
use sf_tunables_bevy::overrides::OverrideSet;
use sf_tunables_bevy::{Catalog, CommandLineOverrides, OverrideRefusals, Tunables};

/// Report metadata key: every tunable not at its default, `name=value (layer: note)`, `; `-separated
/// (`none` when all are defaults), so a ledger line can be reproduced.
pub const TUNABLES_META: &str = "tunables";

/// The run's overrides, the refusal check, the catalog check and (benchmarks) the report section.
pub struct RunTunables {
    /// Weakest first (`sf_tunables_bevy::catalog::run_overrides`).
    pub sets: Vec<OverrideSet>,
    /// A benchmark: its report says what was not at its default.
    pub bench: bool,
    /// The game's list; a tunable registered by the run and missing from it is a warning.
    pub catalog: Catalog,
    /// Where that list is written down, for the warning.
    pub listed_in: &'static str,
    /// The command that shows the names, for whoever mistyped one.
    pub names_from: &'static str,
}

impl Plugin for RunTunables {
    fn build(&self, app: &mut App) {
        // Plugin order is `finish` order: apply, then check.
        app.add_plugins((
            CommandLineOverrides(self.sets.clone()),
            FailOnRefusals { catalog: self.catalog.clone(), listed_in: self.listed_in, names_from: self.names_from },
        ));
        if self.bench {
            app.add_systems(Update, record_tunables);
        }
    }
}

/// Fails the run when an override was refused (`--set`, a tunables file, an env alias): logs every
/// refusal and exits with code 2 before the first frame.
struct FailOnRefusals {
    catalog: Catalog,
    listed_in: &'static str,
    names_from: &'static str,
}

impl Plugin for FailOnRefusals {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        let world = app.world();
        if let Some(tunables) = world.get_resource::<Tunables>() {
            for name in self.catalog.uncatalogued(tunables) {
                warn!("tunable {name} is declared but not in {}: {} won't list it", self.listed_in, self.names_from);
            }
        }
        let Some(refused) = world.get_resource::<OverrideRefusals>().filter(|r| !r.0.is_empty()) else { return };
        for r in &refused.0 {
            error!("tunable override refused: {r}");
            eprintln!("error: tunable override refused: {r}");
        }
        eprintln!("error: {} tunable override(s) refused; fix the name or value ({} lists them)", refused.0.len(), self.names_from);
        sf_diag_bevy::sf_diag::crash::exit(2);
    }
}

/// Keeps the report's [`TUNABLES_META`] current (it is written at the end of the run).
fn record_tunables(tunables: Option<Res<Tunables>>, settings: Option<ResMut<DiagSettings>>, mut seen: Local<Option<u64>>) {
    let (Some(tunables), Some(mut settings)) = (tunables, settings) else { return };
    if *seen == Some(tunables.revision()) {
        return;
    }
    *seen = Some(tunables.revision());
    let label = non_default_label(&tunables);
    if *seen == Some(0) || settings.meta.get(TUNABLES_META) != Some(&label) {
        info!("tunables not at default: {label}");
    }
    settings.meta.insert(TUNABLES_META.to_owned(), label);
}
