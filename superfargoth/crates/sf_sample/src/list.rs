//! The list of what one has: the engine's window of rows (`sf_ui_screens::SheetScreen`), one per stack, with what its powers
//! are. Choosing a row takes that item in the hand or puts it away; a page taken in the hand is read. While a screen that waits is
//! open, the game stands still and hears no keys.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_action_bevy::PlayerControls;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{State, state_changed};
use sf_death_bevy::DeathSystems;
use sf_rpg::{ItemStack, StackId};
use sf_ui::FluentArgs;
use sf_ui_bevy::{ScreenStackRes, Toasts, UI_CONTEXT_PRIORITY, UiCommands, UiKeymap, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{ScreenSystems, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetSectionView};

use crate::death::alive;
use crate::items::{Belongings, Items};
use crate::making::{self, Book, Tables, Words};
use crate::meters::Doings;
use crate::{Player, controls};

/// The list's screen record.
const LIST: &str = "items"; // content: code (the screen this module fills)

/// The keys that work whether a screen is open or not.
#[derive(Component)]
struct ScreenKeys;

#[derive(InputAction)]
#[action_output(bool)]
struct OpenItems;

pub(crate) fn add(app: &mut App) {
    app.add_input_context::<ScreenKeys>()
        .add_systems(Startup, bind)
        .add_systems(Update, (choose, toggle.run_if(alive), fill).chain().after(DeathSystems).before(ScreenSystems::Spawn))
        .add_systems(Update, wait.after(ScreenSystems::Sync).run_if(resource_changed::<ScreenStackRes>.or_else(state_changed::<AppPhase>)));
}

fn bind(mut commands: Commands, keys: Res<UiKeymap>) {
    // Before the open screen's own keys, which would take the press.
    let context = commands.spawn((ScreenKeys, ContextPriority::<ScreenKeys>::new(UI_CONTEXT_PRIORITY + 1))).id();
    let action = commands.spawn((ActionOf::<ScreenKeys>::new(context), Action::<OpenItems>::new())).id();
    for binding in controls::inputs(&keys, controls::ITEMS) {
        commands.spawn((BindingOf(action), binding));
    }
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

fn choose(
    mut chosen: MessageReader<SheetRowChosen>,
    mut has: ResMut<Belongings>,
    mut book: ResMut<Book>,
    items: Res<Items>,
    tables: Res<Tables>,
    strings: Res<UiLocalizer>,
    mut toasts: Option<ResMut<Toasts>>,
) {
    for row in chosen.read().filter(|c| c.screen.as_str() == LIST) {
        if let Ok(stack) = row.key.parse() {
            has.hold(StackId(stack));
            // Put away, nothing is in the hand and nothing is read.
            let told = has.held().and_then(|held| making::read(&held.item, &items, &tables, &mut book, &strings.0));
            if let Some(told) = told {
                info!("{told}");
                if let Some(toasts) = &mut toasts {
                    toasts.push(told);
                }
            }
        }
    }
}

fn fill(has: Res<Belongings>, items: Res<Items>, tables: Res<Tables>, doings: Res<Doings>, strings: Res<UiLocalizer>, mut screens: Query<(&UiScreenRoot, &mut SheetScreen)>) {
    let words = Words { strings: &strings.0, items: &items };
    // Two stacks of one thing may differ in what they can do.
    let name = |s: &ItemStack| {
        let (item, powers) = (words.item(&s.item), words.powers(&tables.making, &s.attrs));
        if powers.is_empty() {
            return item;
        }
        let mut told = FluentArgs::new();
        told.set("item", item);
        told.set("powers", powers);
        words.strings.format("items-powers", Some(&told)).into_owned()
    };
    for (_, mut screen) in screens.iter_mut().filter(|(root, screen)| root.0.as_str() == LIST && (screen.is_added() || has.is_changed())) {
        let held = has.held().map(|s| s.id);
        let rows: Vec<SheetRow> = has.0.loadout.inventory().stacks().iter().map(|s| {
            let mut row = SheetRow {
                name: name(s),
                value: s.count.to_string(),
                key: s.id.0.to_string(),
                chosen: held == Some(s.id),
                detail: if items.0.get(&s.item).is_some_and(|i| i.page.is_some()) { words.say("page-about") } else { String::new() },
                ..SheetRow::default()
            };
            doings.show(s, |key| words.say(key), &mut row);
            row
        }).collect();
        let about = words.say(if rows.is_empty() { "items-none" } else { "items-about" });
        screen.model = SheetScreenModel { heading: words.say("items-title"), about, columns: vec![vec![SheetSectionView { title: String::new(), rows }]] };
    }
}

/// The screens' records say whether the game waits for them (`pause`); without a game, all of it does.
fn wait(mut commands: Commands, stack: Res<ScreenStackRes>, phase: Res<State<AppPhase>>, mut time: ResMut<Time<Virtual>>, players: Query<Entity, With<Player>>) {
    let waits = stack.0.pauses_game() || *phase.get() != AppPhase::InGame;
    if waits == time.is_paused() {
        return;
    }
    if waits { time.pause() } else { time.unpause() }
    for player in &players {
        commands.entity(player).insert(ContextActivity::<PlayerControls>::new(!waits));
    }
}
