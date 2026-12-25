//! The list of what one has: the engine's window of rows (`sf_ui_screens::SheetScreen`), one per stack. Choosing a row takes
//! that item in the hand or puts it away.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_death_bevy::DeathSystems;
use sf_rpg::StackId;
use sf_ui_bevy::{GameKeys, Spare, UiCommands, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView};

use crate::death::alive;
use crate::items::{Belongings, Items};
use crate::controls;
use crate::meters::Doings;

/// The list's screen record.
const LIST: &str = "items"; // content: code (the screen this module fills)

/// The keys that work whether a screen is open or not.
#[derive(Component, Default)]
struct ScreenKeys;

#[derive(InputAction)]
#[action_output(bool)]
struct OpenItems;

pub(crate) fn add(app: &mut App) {
    app.add_input_context::<ScreenKeys>()
        .add_systems(PostUpdate, bind)
        .add_systems(Update, (choose, toggle.run_if(alive), fill).chain().after(DeathSystems).before(ScreenSystems::Spawn));
}

/// The key that opened the list closes it, unless the list itself needs it; another window has it for itself.
fn bind(mut keys: GameKeys<ScreenKeys>) {
    keys.bind(|window| (window == LIST).then_some(Spare::OfItsNeeds), |commands, context| {
        [(commands.spawn((ActionOf::<ScreenKeys>::new(context), Action::<OpenItems>::new())).id(), controls::action(controls::ITEMS))]
    });
}

fn toggle(mut commands: Commands, keys: Query<&ActionEvents, With<Action<OpenItems>>>, time: Res<Time<Virtual>>, mut screens: UiCommands) {
    if !keys.iter().any(|e| e.contains(ActionEvents::START)) || screens.close(LIST) || time.is_paused() {
        return;
    }
    match screens.push(LIST) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(LIST.into()), SheetScreen::default())),
        Err(e) => error!("no list of items: {e}"),
    }
}

fn choose(mut chosen: MessageReader<SheetRowChosen>, mut has: ResMut<Belongings>) {
    for row in chosen.read().filter(|c| c.screen.as_str() == LIST) {
        if let Ok(stack) = row.key.parse() {
            has.hold(StackId(stack));
        }
    }
}

fn fill(has: Res<Belongings>, items: Res<Items>, doings: Res<Doings>, strings: Res<UiLocalizer>, mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>) {
    let words = |key: &str| strings.0.text(key).unwrap_or_else(|| key.to_owned());
    for (_, mut screen) in screens.iter_mut().filter(|(root, screen)| root.0.as_str() == LIST && (screen.is_added() || has.is_changed())) {
        let held = has.held().map(|s| s.id);
        let rows: Vec<SheetRow> = has.0.loadout.inventory().stacks().iter().map(|s| {
            let mut row = SheetRow {
            name: items.0.get(&s.item).map_or_else(|| s.item.to_string(), |i| words(&i.name)),
            value: s.count.to_string(),
            key: s.id.0.to_string(),
            chosen: held == Some(s.id),
            ..SheetRow::default()
            };
            doings.show(s, words, &mut row);
            row
        }).collect();
        let about = words(if rows.is_empty() { "items-none" } else { "items-about" });
        screen.model = SheetScreenModel { heading: words("items-title"), about, columns: vec![vec![SheetSectionView { title: String::new(), rows }]] };
    }
}
