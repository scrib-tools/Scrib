//! The builtin strings have a line for every fixed word of the stock screens (`sf_ui_screens` `stock_words.rs`).

use sf_ui_screens::{LegendLabels, ScreenLabels, ServiceLabels, SetupLabels, StartLabels};

/// Checked: the line is there and has what the screen fills in. What it says is the file's.
#[test]
fn every_stock_word_has_its_line() {
    let strings = mw_controls_bevy::strings();
    let (screens, services, setup, legend, start) = (ScreenLabels::default(), ServiceLabels::default(), SetupLabels::default(), LegendLabels::default(), StartLabels::default());
    let (mut said_screens, mut said_services, mut said_setup, mut said_legend, mut said_start) = (screens.clone(), services.clone(), setup.clone(), legend.clone(), start.clone());
    said_screens.localize(&strings.0);
    said_services.localize(&strings.0);
    said_setup.localize(&strings.0);
    said_legend.localize(&strings.0);
    said_start.localize(&strings.0);
    let said = said_screens.words().into_iter().chain(said_services.words()).chain(said_setup.words()).chain(said_legend.words()).chain(said_start.words());
    for ((id, english), (_, said)) in screens.words().into_iter().chain(services.words()).chain(setup.words()).chain(legend.words()).chain(start.words()).zip(said) {
        assert!(strings.0.has(id), "bevyrrowind.ftl has no line `{id} = ...` (in English: {english})");
        for rest in english.split('{').skip(1) {
            let filled = rest.split_once('}').unwrap().0;
            assert!(said.contains(&format!("{{{filled}}}")), "bevyrrowind.ftl: `{id}` leaves out {{ ${filled} }}: {said}");
        }
    }
}
