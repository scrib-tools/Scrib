//! Spells made in play, through a real save file.

use mw_rpg_bevy::cast::readied::{PickSpell, Readied};
use mw_rpg_bevy::created::{SPELL, get_or_create};
use mw_rpg_bevy::effects::test_records::HEAL_SPELL;
use sf_effects_bevy::SourceTableRes;
use tes3::esp::{AttributeId2, Effect, EffectId2, EffectRange, SkillId2, Spell, SpellData};

use super::commands::{ask, book, game, game_in, learn, ticks};
use super::*;

/// Makes a spell called `name` that heals `magnitude`, and learns it.
fn make(app: &mut App, name: &str, magnitude: u32) -> RecordId {
    let effect = Effect {
        magic_effect: EffectId2::RestoreHealth,
        skill: SkillId2::None,
        attribute: AttributeId2::None,
        range: EffectRange::OnSelf,
        area: 0,
        duration: 1,
        min_magnitude: magnitude,
        max_magnitude: magnitude,
    };
    let spell = Spell { name: name.into(), effects: vec![effect], data: SpellData { cost: 3, ..SpellData::default() }, ..Spell::default() };
    let id = get_or_create(app.world_mut(), SPELL, "spell", &spell).unwrap();
    ask(app, vec![learn(id.as_str())]);
    ticks(app);
    id
}

fn knows(app: &mut App, spell: &RecordId) -> bool {
    book(app).0.iter().any(|s| s == spell.as_str())
}

/// The magnitude of the spell as it would be cast; `None`: no such source.
fn strength(app: &App, spell: &RecordId) -> Option<f32> {
    app.world().resource::<SourceTableRes>().0.get(spell).map(|s| s.effects[0].magnitude.1)
}

#[test]
fn a_made_spell_is_still_known_after_save_and_load() {
    let (mut app, root) = game("made-spell");
    let (one, two) = (make(&mut app, "Small Mercy", 4), make(&mut app, "Great Mercy", 40));
    assert!(knows(&mut app, &one) && knows(&mut app, &two), "learned as any other");
    let mut file = save_file(&mut app);
    // Twice: what a load brings is saved again.
    for _ in 0..2 {
        let mut app = game_in(root.clone());
        assert_eq!(strength(&app, &one), None);
        load_file(&mut app, file);
        ticks(&mut app);
        assert!(knows(&mut app, &one) && knows(&mut app, &two), "{:?}", book(&mut app));
        assert_eq!((strength(&app, &one), strength(&app, &two)), (Some(4.0), Some(40.0)));
        file = save_file(&mut app);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_readied_made_spell_stays_readied() {
    let (mut app, root) = game("made-readied");
    ask(&mut app, vec![learn(HEAL_SPELL)]);
    let made = make(&mut app, "Small Mercy", 4);
    let readied = |app: &App| app.world().resource::<Readied>().source.clone();
    assert_ne!(readied(&app).as_ref(), Some(&made));
    app.world_mut().write_message(PickSpell(made.clone()));
    ticks(&mut app);
    assert_eq!(readied(&app).as_ref(), Some(&made));
    let file = save_file(&mut app);
    let mut app = game_in(root.clone());
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!((book(&mut app).1.as_deref(), readied(&app).as_ref()), (Some(made.as_str()), Some(&made)));
    let _ = std::fs::remove_dir_all(&root);
}

/// Loaded from before it was made (a new game is such a load): nobody knows it, nothing casts it, and the next spell made
/// may have its id.
#[test]
fn a_load_from_before_a_spell_was_made_forgets_it() {
    let (mut app, root) = game("made-later");
    let file = save_file(&mut app);
    let before = book(&mut app);
    let made = make(&mut app, "Small Mercy", 4);
    app.world_mut().write_message(PickSpell(made.clone()));
    ticks(&mut app);
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(book(&mut app), before);
    assert_eq!(strength(&app, &made), None);
    assert_ne!(app.world().resource::<Readied>().source.as_ref(), Some(&made));
    assert_eq!(make(&mut app, "Great Mercy", 40), made);
    assert_eq!(strength(&app, &made), Some(40.0));
    let _ = std::fs::remove_dir_all(&root);
}

/// Loaded while one is being made: the screen goes, and what was chosen with it; nothing is opened again.
#[test]
fn a_load_with_the_spellmaking_screen_open_closes_it() {
    use mw_rpg_bevy::dialogue::spellmaking_screen::SPELLMAKING;
    use mw_rpg_bevy::dialogue::{ServiceEventMessage, spellmaking};
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
    let (mut app, root) = game("making");
    app.init_resource::<ScreenStackRes>().add_message::<ServiceEventMessage>();
    app.insert_resource(UiRegistryRes(sf_ui::UiRegistry::build(&sf_records::RecordDb::new()).0));
    spellmaking::add(&mut app);
    ticks(&mut app);
    let file = save_file(&mut app);
    let both = |app: &App| (app.world().resource::<ScreenStackRes>().0.is_open(SPELLMAKING), app.world().resource::<Rpg>().making().is_some());
    app.world_mut().resource_mut::<Rpg>().make_a_spell(PlayerId::HOST, ActorKey(1));
    ticks(&mut app);
    assert_eq!(both(&app), (true, true));
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(both(&app), (false, false));
    let _ = std::fs::remove_dir_all(&root);
}
