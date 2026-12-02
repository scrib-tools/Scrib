//! Delirium's task settings (`TaskParams`: the shot, flinch, balance, blast, fire sets its tasks read) for running
//! with no game: the no-game fork's stand-ins (`data/taskparams-own.txt`, copied from our fork's `no-game-0.9.3`
//! branch with its provenance header; worked out from Delirium's own source, not the game's file). The engine's own
//! fallbacks cover every set the file leaves out.

use std::sync::OnceLock;

use delirium_data::taskparams::TaskParams;

/// The stand-in settings, as text (GPL-3.0-only, from the fork).
pub const OWN: &str = include_str!("../data/taskparams-own.txt");

/// The parsed settings, read once.
pub fn params() -> &'static TaskParams {
    static P: OnceLock<TaskParams> = OnceLock::new();
    P.get_or_init(|| delirium_data::taskparams::read(OWN))
}

#[cfg(test)]
mod tests {
    /// The melee sets Delirium's melee response reads are there (`NMShot_Standing MELEE`: stiffness 10.5).
    #[test]
    fn the_melee_sets_are_read() {
        let tp = super::params();
        let v = tp.get("NMShot_Standing", "MELEE", "shotBodyStiffness", 0.0);
        assert!((v - 10.5).abs() < 1e-6, "{v}");
    }
}
