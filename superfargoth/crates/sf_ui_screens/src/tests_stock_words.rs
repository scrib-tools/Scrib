//! The stock words follow the game's strings (`stock_words.rs`).

use sf_ui::{L10nSource, LanguageIdentifier, Localizer};
use sf_ui_bevy::UiLocalizer;

use super::*;

/// A language with a line for each of `words`: its mark, the id, then the English with what the screens fill in.
fn language<'a>(mark: &str, words: impl Iterator<Item = (&'static str, &'a str)>) -> UiLocalizer {
    let text = words.map(|(id, english)| format!("{id} = {mark} {id} {}\n", english.replace('{', "{ $").replace('}', " }")));
    let locale: LanguageIdentifier = "en".parse().unwrap();
    let source = L10nSource { mod_id: "made-up".into(), locale: locale.clone(), path: String::new(), text: text.collect() };
    let (strings, issues) = Localizer::build(&[locale], &[source], false);
    assert!(issues.is_empty(), "{issues:?}");
    UiLocalizer(strings)
}

#[test]
fn a_made_up_language_reaches_every_label() {
    let mut ui = Ui::new();
    let (screens, services, legend, setup, start) = (ScreenLabels::default(), ServiceLabels::default(), LegendLabels::default(), SetupLabels::default(), StartLabels::default());
    let stock = || screens.words().into_iter().chain(services.words()).chain(legend.words()).chain(setup.words()).chain(start.words());
    ui.world_mut().insert_resource(language("zo", stock()));
    ui.frames(1);
    let (now_screens, now_services) = (ui.world().resource::<ScreenLabels>().clone(), ui.world().resource::<ServiceLabels>().clone());
    let now_legend = ui.world().resource::<LegendLabels>().clone();
    let now_setup = ui.world().resource::<SetupLabels>().clone();
    let now_start = ui.world().resource::<StartLabels>().clone();
    for ((id, now), (_, english)) in now_screens.words().into_iter().chain(now_services.words()).chain(now_legend.words()).chain(now_setup.words()).chain(now_start.words()).zip(stock()) {
        assert!(now.starts_with(&format!("zo {id}")), "{id}: {now}");
        for filled in english.split('{').skip(1).map(|rest| rest.split_once('}').unwrap().0) {
            assert!(now.contains(&format!("{{{filled}}}")), "{id} lost {filled}: {now}");
        }
    }
    assert_eq!(now_screens.tracked, "zo journal-tracked {quest} (tracked)");
}

/// The strings change while a menu asks: the question follows. A word the new strings lack stays.
#[test]
fn a_language_change_reaches_an_open_question() {
    let (mut ui, root) = open_pause(PauseMenuModel::default());
    let quit = pause_parts(&ui, root).entry(PauseChoice::Quit).unwrap();
    ui.world_mut().trigger(Activate { entity: quit });
    ui.frames(2);
    let shown = |ui: &Ui| ui.text_of(root);
    let english = ScreenLabels::default();
    assert!(shown(&ui).contains(&english.confirm_quit), "{}", shown(&ui));
    let only = |ids: &'static [&str]| ids.iter().map(|id| (*id, ""));
    ui.world_mut().insert_resource(language("zo", only(&["pause-confirm-quit", "pause-no"])));
    ui.frames(2);
    assert!(shown(&ui).contains("zo pause-confirm-quit"), "{}", shown(&ui));
    let labels = ui.world().resource::<ScreenLabels>();
    assert_eq!((labels.no.as_str(), &labels.yes), ("zo pause-no", &english.yes));
}
