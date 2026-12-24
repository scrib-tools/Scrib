//! The keys of a game that are not its player's body's: opening a list, saving quickly. They work beside an open window, with
//! the keys it leaves them, and rest while a key is being chosen for an action ([`crate::UiRebinder`]).
//!
//! One context component per group of keys (`app.add_input_context::<C>()`), one system that calls [`GameKeys::bind`] every
//! frame in `PostUpdate`; what a key does reads its action's events, as with any action.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::*;
use sf_ui::{ActionDef, ActionRef, Keymap, Layer};

use crate::actions::UiKeymap;
use crate::keybinds::UiRebinder;
use crate::profile::{BINDINGS_CONTEXT, parse_inputs};
use crate::router::UI_CONTEXT_PRIORITY;
use crate::ScreenStackRes;

/// Which of its keys a [`GameKeys`] context has while a window is open: the window comes first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Spare {
    /// All but those no window can do without: choose, back, open, the arrows.
    OfItsNeeds,
    /// All but those of any window.
    OfItsKeys,
}

/// Which keys are bound now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    None,
    All,
    Only(Spare),
}

/// The keys of the game that are not the body's, in the context `C`. They come before an open window's own keys, so while
/// one is open they are only what is [`Spare`]; while a key is being chosen for an action there are none. Bound anew, a key
/// waits until it was let go.
#[derive(SystemParam)]
pub struct GameKeys<'w, 's, C: Component> {
    commands: Commands<'w, 's>,
    keymap: Res<'w, UiKeymap>,
    windows: Option<Res<'w, ScreenStackRes>>,
    capture: Option<Res<'w, UiRebinder>>,
    old: Query<'w, 's, Entity, With<C>>,
    /// The keymap's version, and which of its keys are bound.
    seen: Local<'s, Option<(u64, Bound)>>,
}

impl<C: Component + Default> GameKeys<'_, '_, C> {
    /// Call it every frame, after the screens. `spare` says what is left beside the open window of that name, `None`: nothing.
    /// `actions` spawns the actions of the context it is given, each with its name in the keymap.
    pub fn bind<const N: usize>(&mut self, spare: impl Fn(&str) -> Option<Spare>, actions: impl FnOnce(&mut Commands, Entity) -> [(Entity, ActionRef); N]) {
        let window = self.windows.as_ref().and_then(|w| w.0.input_target()).filter(|w| matches!(w.layer, Layer::Menu | Layer::Modal));
        let captures = self.capture.as_ref().is_some_and(|c| c.0.blocks_ui());
        let keys = if captures { Bound::None } else { window.map_or(Bound::All, |w| spare(w.id.as_str()).map_or(Bound::None, Bound::Only)) };
        let now = (self.keymap.0.version(), keys);
        if self.seen.replace(now) == Some(now) {
            return;
        }
        for old in &self.old {
            self.commands.entity(old).despawn();
        }
        if keys == Bound::None {
            return;
        }
        let taken = |input: &str| matches!(keys, Bound::Only(spare) if of_windows(&self.keymap.0, spare, input));
        let context = self.commands.spawn((C::default(), ContextPriority::<C>::new(UI_CONTEXT_PRIORITY + 1))).id();
        for (action, id) in actions(&mut self.commands, context) {
            self.commands.entity(action).insert(ActionSettings { require_reset: true, ..Default::default() });
            for input in self.keymap.0.bound_all(&id).filter(|i| !taken(i)) {
                for binding in parse_inputs(input).unwrap_or_default() {
                    self.commands.spawn((BindingOf(action), binding));
                }
            }
        }
    }
}

/// Whether an open window needs or uses `input`.
fn of_windows(keymap: &Keymap, spare: Spare, input: &str) -> bool {
    let theirs = |def: &&ActionDef| def.id.context == BINDINGS_CONTEXT && (def.required || spare == Spare::OfItsKeys);
    keymap.actions().filter(theirs).any(|def| keymap.bound_all(&def.id).any(|i| i == input))
}
