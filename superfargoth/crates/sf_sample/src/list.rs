//! The list of what one has: the engine's window of rows (`sf_ui_screens::SheetScreen`), one per stack. Choosing a row takes
//! that item in the hand or puts it away. While a screen that waits is open, the game stands still and hears no keys.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_action_bevy::PlayerControls;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{State, state_changed};
use sf_death_bevy::DeathSystems;
use sf_rpg::StackId;
use sf_ui_bevy::{ScreenStackRes, UiCommands, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView};

use crate::death::alive;
use crate::dev::{OpenTools, PanelHolds};
use crate::items::{Belongings, Items};
use crate::options::{GameKeys, Spare};
use crate::{Player, controls};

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
        .add_systems(Update, (choose, toggle.run_if(alive), fill).chain().after(DeathSystems).before(ScreenSystems::Spawn))
        .add_systems(Update, wait.after(ScreenSystems::Sync).run_if(resource_changed::<ScreenStackRes>.or_else(state_changed::<AppPhase>).or_else(resource_exists_and_changed::<PanelHolds>)));
}

/// The key that opened the list closes it, unless the list itself needs it; another window has it for itself.
fn bind(mut keys: GameKeys<ScreenKeys>) {
    keys.bind(|window| (window == LIST).then_some(Spare::OfItsNeeds), |commands, context| {
        [(commands.spawn((ActionOf::<ScreenKeys>::new(context), Action::<OpenItems>::new())).id(), controls::ITEMS)]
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

fn fill(has: Res<Belongings>, items: Res<Items>, strings: Res<UiLocalizer>, mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>) {
    let words = |key: &str| strings.0.text(key).unwrap_or_else(|| key.to_owned());
    for (_, mut screen) in screens.iter_mut().filter(|(root, screen)| root.0.as_str() == LIST && (screen.is_added() || has.is_changed())) {
        let held = has.held().map(|s| s.id);
        let rows: Vec<SheetRow> = has.0.loadout.inventory().stacks().iter().map(|s| SheetRow {
            name: items.0.get(&s.item).map_or_else(|| s.item.to_string(), |i| words(&i.name)),
            value: s.count.to_string(),
            key: s.id.0.to_string(),
            chosen: held == Some(s.id),
            ..SheetRow::default()
        }).collect();
        let about = words(if rows.is_empty() { "items-none" } else { "items-about" });
        screen.model = SheetScreenModel { heading: words("items-title"), about, columns: vec![vec![SheetSectionView { title: String::new(), rows }]] };
    }
}

/// The screens' records say whether the game waits for them (`pause`); without a game, all of it does. A developer panel holds the keys only.
fn wait(mut commands: Commands, stack: Res<ScreenStackRes>, phase: Res<State<AppPhase>>, tools: OpenTools, mut time: ResMut<Time<Virtual>>, players: Query<Entity, With<Player>>, mut held: Local<bool>) {
    let waits = stack.0.pauses_game() || *phase.get() != AppPhase::InGame;
    if waits != time.is_paused() {
        if waits { time.pause() } else { time.unpause() }
    }
    let holds = waits || tools.hold_keys();
    if holds == *held {
        return;
    }
    *held = holds;
    for player in &players {
        commands.entity(player).insert(ContextActivity::<PlayerControls>::new(!holds));
    }
}
