//! The keys that use things: tap, hold for the list of verbs, a second key for the second verb (`interaction-actions.md`
//! "Bindings", "Input as commands"). From the keymap to one [`GestureInput`] per fixed tick:
//!
//! - [`add_interact_controls`] turns the bound inputs into [`InteractButtons`] each frame. The game names its two keymap
//!   actions ([`InteractKeys`]), registers [`ListControl::ALL`]'s and spawns the contexts ([`spawn_interact_controls`]) at the
//!   start and on a rebind ([`RebindInteract`]).
//! - The game writes [`InteractListOpen`] from its player's focus: the list's keys live only while the list is open.
//! - [`InteractLatch`]: [`InteractLatch::gather`] each frame before the fixed loop, [`InteractLatch::take`] each fixed tick.

use bevy_app::{App, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::*;
use sf_interaction::{Button, CommitMode, GestureInput, GestureModes, InteractParams, ListMode};
use sf_ui::{ActionDef, ActionRef, Keymap, PressMode};
use sf_ui_bevy::{UiKeymap, bind_inputs, keymap_bindings};

/// One button's state this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonEdges {
    /// Held (or its press landed) this frame.
    pub down: bool,
    /// Went down this frame.
    pub pressed: bool,
    /// Came up this frame.
    pub released: bool,
}

/// The interact buttons this frame (`interaction-actions.md` "Bindings", `IN47c`), written in `PreUpdate` once the input
/// contexts have updated; [`InteractLatch`] carries the edges into the fixed tick (`IN47c2`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct InteractButtons {
    /// The use key: tap = primary, hold = list.
    pub use_btn: ButtonEdges,
    /// The secondary key: the secondary verb, hold-to-commit.
    pub secondary: ButtonEdges,
    /// List rows moved this frame (next positive, previous negative); only while the list is open.
    pub scroll: i8,
    /// The list's Back pressed this frame; only while the list is open.
    pub back: bool,
    /// The list's pointer: mouse travel this frame, px, down positive; only while the list is open (`IN47h`).
    pub point_mouse_px: f32,
    /// The list's pointer stick tilt now, -1 to 1, down positive (dead zone applied); only while the list is open.
    pub point_stick: f32,
    /// The player's Hold/Toggle cell of Use is Toggle: a press opens the list, a press confirms.
    pub list_toggle: bool,
    /// The player's Hold/Toggle cell of Use Secondary is Toggle: one press commits (no ring).
    pub commit_press: bool,
}

/// The contextual-action list is open (written by the interaction host, `IN47c2`): the list's own
/// input context (next, previous, back) is live only while it is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractListOpen(pub bool);

/// The keymap actions that feed the prompt's two keys.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct InteractKeys {
    /// Tap = the primary verb, hold = the list; its Hold / Toggle cell is the list's mode.
    pub use_key: ActionRef,
    /// The secondary verb; its Hold / Toggle cell is the commit's mode.
    pub secondary: ActionRef,
}

/// The contextual-action list's keymap context (and profile table): live only while the list is
/// open (interaction-actions.md "Bindings").
pub const LIST_CONTEXT: &str = "interact_list";

/// The list's actions, in their own context: it outranks the HUD's (Escape closes the list, not
/// the menu) and consumes its inputs, so zoom (wheel), first/third person (d-pad up), dodge (East)
/// and the menu key pause while the list is open. Its scope is linked to nothing: those shared
/// defaults are the point, not conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListControl {
    /// The mouse wheel: down = next row, up = previous.
    Scroll,
    Next,
    Previous,
    /// Closes the list without a choice.
    Back,
    /// The pointer: the mouse and the right stick move a cursor over the rows (`IN47h`; the look
    /// inputs, so the camera holds still while the list is open).
    Point,
}

impl ListControl {
    pub const ALL: [ListControl; 5] =
        [ListControl::Scroll, ListControl::Next, ListControl::Previous, ListControl::Back, ListControl::Point];

    /// The action's keymap name (profile key, label `keybind-interact_list-<name>`).
    pub fn name(self) -> &'static str {
        match self {
            ListControl::Scroll => "scroll",
            ListControl::Next => "next",
            ListControl::Previous => "previous",
            ListControl::Back => "back",
            ListControl::Point => "point",
        }
    }

    pub fn id(self) -> ActionRef {
        ActionRef::new(LIST_CONTEXT, self.name())
    }

    /// The definition with its defaults (interaction-actions.md "Bindings", Ra: never `E` or `Q`):
    /// the wheel, as Star Citizen's secondary options (research `interaction-prompts-2026-11-29.md`
    /// section 1), and the arrow keys; the d-pad on a pad; Escape / East back; the pointer on the
    /// look inputs (Star Citizen's interaction-mode cursor, same section).
    pub fn def(self) -> ActionDef {
        let button = |defaults: &[&str]| ActionDef::button(LIST_CONTEXT, self.name(), defaults.iter().copied());
        match self {
            ListControl::Scroll => button(&["mouse_wheel"]).slots(1, 0),
            ListControl::Next => button(&["key:ArrowDown", "pad:DPadDown"]),
            ListControl::Previous => button(&["key:ArrowUp", "pad:DPadUp"]),
            ListControl::Back => button(&["key:Escape", "pad:East"]),
            ListControl::Point => ActionDef::stick(LIST_CONTEXT, self.name(), ["mouse_motion", "stick:Right"]).slots(1, 1),
        }
    }
}

/// Context of the use action (lives without a player body: free-camera activation).
#[derive(Component, Debug, Default)]
pub struct UseControls;

/// Activate what the focus ray picks.
#[derive(InputAction)]
#[action_output(bool)]
pub struct UseAction;

/// The prompt's secondary verb (on the use context).
#[derive(InputAction)]
#[action_output(bool)]
pub struct UseSecondaryAction;

/// Context of the contextual-action list: active only while [`InteractListOpen`] says so.
#[derive(Component, Debug, Default)]
pub struct InteractListControls;

/// Evaluation priority of the list context: above the UI's (`sf_ui_bevy::UI_CONTEXT_PRIORITY`,
/// where the HUD's menu key sits), so the list's Back closes the list, not the menu, and above the
/// game's own keys (`sf_ui_bevy::GameKeys`), so a key the list needs opens no window meanwhile.
// tunables: const (an evaluation order relative to the UI contexts, not a feel or cost value)
pub const LIST_CONTEXT_PRIORITY: usize = sf_ui_bevy::UI_CONTEXT_PRIORITY + 2;

/// The list's wheel (a notch is 1, up positive).
#[derive(InputAction)]
#[action_output(f32)]
pub struct ListScrollAction;

/// Next list row.
#[derive(InputAction)]
#[action_output(bool)]
pub struct ListNextAction;

/// Previous list row.
#[derive(InputAction)]
#[action_output(bool)]
pub struct ListPreviousAction;

/// Close the list.
#[derive(InputAction)]
#[action_output(bool)]
pub struct ListBackAction;

/// The list pointer's mouse bindings: this frame's vertical travel, px, down positive.
#[derive(InputAction)]
#[action_output(f32)]
pub struct ListPointMouseAction;

/// The list pointer's stick bindings: the vertical tilt now (dead zone applied, down positive).
#[derive(InputAction)]
#[action_output(f32)]
pub struct ListPointStickAction;

/// What an interact action entity feeds in [`InteractButtons`] (one query reads them all).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum InteractTag {
    Use,
    Secondary,
    List(ListControl),
    /// [`ListControl::Point`]'s stick bindings (the `List(Point)` action holds its mouse ones).
    PointStick,
}

/// The contexts, [`InteractButtons`] from them each frame, and the list context live while [`InteractListOpen`].
pub fn add_interact_controls(app: &mut App, keys: InteractKeys) {
    app.add_input_context::<UseControls>()
        .add_input_context::<InteractListControls>()
        .insert_resource(keys)
        .init_resource::<InteractButtons>()
        .init_resource::<InteractListOpen>()
        // Before `Prepare`, which reads what a closed list still holds down: later, play hears that button for one frame.
        .add_systems(PreUpdate, sync_list_context.before(EnhancedInputSystems::Prepare))
        .add_systems(PreUpdate, publish_interact.after(EnhancedInputSystems::Update));
}

/// One button's edges from its action's events this frame.
fn edges(events: ActionEvents) -> ButtonEdges {
    ButtonEdges {
        down: events.intersects(ActionEvents::FIRE | ActionEvents::ONGOING),
        pressed: events.contains(ActionEvents::START),
        released: events.intersects(ActionEvents::COMPLETE | ActionEvents::CANCEL),
    }
}

/// [`InteractButtons`] for this frame: the two buttons, the list's rows and back (zero while its
/// context is inactive), and the two Hold/Toggle cells.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn publish_interact(
    keymap: Res<UiKeymap>,
    keys: Res<InteractKeys>,
    actions: Query<(&InteractTag, &ActionValue, &ActionEvents)>,
    mut out: ResMut<InteractButtons>,
) {
    let toggle = |key: &ActionRef| keymap.0.press_mode(key) == Some(PressMode::Toggle);
    let mut next = InteractButtons {
        list_toggle: toggle(&keys.use_key),
        commit_press: toggle(&keys.secondary),
        ..InteractButtons::default()
    };
    let mut rows = 0i32;
    for (tag, value, events) in &actions {
        let started = events.contains(ActionEvents::START);
        match tag {
            InteractTag::Use => next.use_btn = edges(*events),
            InteractTag::Secondary => next.secondary = edges(*events),
            // A frame's wheel moves one row whatever its size (a notch, or a touchpad's pixels).
            InteractTag::List(ListControl::Scroll) => {
                let wheel = value.as_axis1d();
                rows += i32::from(wheel < 0.0) - i32::from(wheel > 0.0);
            }
            InteractTag::List(ListControl::Next) => rows += i32::from(started),
            InteractTag::List(ListControl::Previous) => rows -= i32::from(started),
            InteractTag::List(ListControl::Back) => next.back |= started,
            InteractTag::List(ListControl::Point) => next.point_mouse_px += value.as_axis1d(),
            InteractTag::PointStick => next.point_stick += value.as_axis1d(),
        }
    }
    next.scroll = i8::try_from(rows.clamp(-1, 1)).unwrap_or_default();
    out.set_if_neq(next);
}

/// The list context is active exactly while the list is open (set before the contexts update,
/// so a frame's input sees the state the interaction host left).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync_list_context(
    mut commands: Commands,
    open: Res<InteractListOpen>,
    contexts: Query<(Entity, &ContextActivity<InteractListControls>)>,
) {
    for (entity, active) in &contexts {
        if **active != open.0 {
            commands.entity(entity).insert(ContextActivity::<InteractListControls>::new(open.0));
        }
    }
}

/// Spawns both contexts with their bindings; the use context, for the game's own actions on it.
pub fn spawn_interact_controls(commands: &mut Commands, keymap: &Keymap, keys: &InteractKeys) -> Entity {
    let context = commands.spawn((Name::new("use controls"), UseControls)).id();
    let action =
        commands.spawn((ActionOf::<UseControls>::new(context), Action::<UseAction>::new(), InteractTag::Use)).id();
    // Without the hold / toggle condition, both: the interaction gesture reads their mode ([`InteractButtons`]).
    bind_inputs(commands, keymap, &keys.use_key, action, |_, _| {});
    let secondary = commands
        .spawn((ActionOf::<UseControls>::new(context), Action::<UseSecondaryAction>::new(), InteractTag::Secondary))
        .id();
    bind_inputs(commands, keymap, &keys.secondary, secondary, |_, _| {});
    spawn_list(commands, keymap);
    context
}

/// The list context, inactive until [`sync_list_context`] sees the list open; its actions consume
/// their inputs and ignore a key already held when it opens.
fn spawn_list(commands: &mut Commands, keymap: &Keymap) {
    let context = commands
        .spawn((
            Name::new("interact list controls"),
            InteractListControls,
            ContextPriority::<InteractListControls>::new(LIST_CONTEXT_PRIORITY),
            ContextActivity::<InteractListControls>::INACTIVE,
        ))
        .id();
    let settings = ActionSettings { require_reset: true, consume_input: true, ..Default::default() };
    for control in ListControl::ALL {
        if control == ListControl::Point {
            spawn_point(commands, keymap, context, settings);
            continue;
        }
        let mut entity = commands.spawn((ActionOf::<InteractListControls>::new(context), InteractTag::List(control), settings));
        match control {
            ListControl::Scroll => entity.insert(Action::<ListScrollAction>::new()),
            ListControl::Next => entity.insert(Action::<ListNextAction>::new()),
            ListControl::Previous => entity.insert(Action::<ListPreviousAction>::new()),
            ListControl::Back => entity.insert(Action::<ListBackAction>::new()),
            ListControl::Point => unreachable!("spawned by spawn_point"),
        };
        let action = entity.id();
        // The wheel's vertical axis feeds the scroll (as the camera's zoom).
        bind_inputs(commands, keymap, &control.id(), action, |_, e| {
            if control == ListControl::Scroll {
                e.insert(SwizzleAxis::YXZ);
            }
        });
    }
}

/// The list pointer: one keymap entry ([`ListControl::Point`]) whose bindings split by kind, so
/// the host can scale each by its own tunable (`interact.focus.point_*`): mouse travel in px on
/// the `List(Point)` action, sticks (dead zone) on [`InteractTag::PointStick`]'s. Both read the
/// vertical axis as the wheel does (a 1D action takes x: a 2D input swizzles y there), down
/// positive (the mouse's already is; a stick's up is negated).
fn spawn_point(commands: &mut Commands, keymap: &Keymap, context: Entity, settings: ActionSettings) {
    let mouse = commands
        .spawn((
            ActionOf::<InteractListControls>::new(context),
            InteractTag::List(ListControl::Point),
            settings,
            Action::<ListPointMouseAction>::new(),
        ))
        .id();
    let stick = commands
        .spawn((ActionOf::<InteractListControls>::new(context), InteractTag::PointStick, settings, Action::<ListPointStickAction>::new()))
        .id();
    for binding in keymap_bindings(keymap, &ListControl::Point.id()) {
        if matches!(binding, Binding::MouseMotion { .. }) {
            commands.spawn((BindingOf(mouse), binding, SwizzleAxis::YXZ));
        } else {
            // A one-axis binding already reads into x; a whole stick swizzles its y there.
            let vertical = sf_ui_bevy::is_vertical_axis(&binding);
            let mut entity = commands.spawn((BindingOf(stick), binding, DeadZone::default(), Negate::all()));
            if !vertical {
                entity.insert(SwizzleAxis::YXZ);
            }
        }
    }
}

/// Respawns the use and list contexts when the keymap changed: for a system of the host.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)] // a query
pub struct RebindInteract<'w, 's> {
    commands: Commands<'w, 's>,
    keymap: Res<'w, UiKeymap>,
    seen: Local<'s, Option<u64>>,
    contexts: Query<'w, 's, Entity, Or<(With<UseControls>, With<InteractListControls>)>>,
    lists: Query<'w, 's, (&'static ContextActivity<InteractListControls>, &'static Actions<InteractListControls>)>,
}

impl RebindInteract<'_, '_> {
    /// Call it every frame. `spawn`: what spawned them at the start, the game's own actions on the use context included.
    pub fn on_change(&mut self, spawn: impl FnOnce(&mut Commands, &Keymap)) {
        let version = self.keymap.0.version();
        if self.seen.replace(version).is_none_or(|v| v == version) {
            return;
        }
        // An action that asks for a reset leaves its inputs dead until they rest. A closed list held none: without this the
        // mouse would not turn the view until it lies still.
        for action in self.lists.iter().filter(|(open, _)| !***open).flat_map(|(_, actions)| actions) {
            self.commands.entity(action).insert(ActionSettings::default());
        }
        for context in &self.contexts {
            self.commands.entity(context).despawn();
        }
        spawn(&mut self.commands, &self.keymap.0);
    }
}

/// The interact keys since the last fixed tick: edges add up until a tick takes them, so a tap inside one frame and a frame
/// with no tick lose nothing; `down` is the latest.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractLatch(pub GestureInput);

fn merge(into: &mut Button, edges: ButtonEdges) {
    into.down = edges.down;
    into.pressed |= edges.pressed;
    into.released |= edges.released;
}

impl InteractLatch {
    /// This frame's `buttons`, `dt` seconds long, before the fixed loop. While the player's body `hears` nothing: no key,
    /// and Back, which closes the list. The list pointer's mouse travel and stick tilt add up as cursor travel
    /// ([`InteractParams::focus_point`], `IN47h`).
    pub fn gather(&mut self, buttons: &InteractButtons, hears: bool, params: &InteractParams, dt: f32) {
        let l = &mut self.0;
        l.modes = GestureModes {
            list: if buttons.list_toggle { ListMode::Toggle } else { ListMode::Hold },
            commit: if buttons.commit_press { CommitMode::Press } else { CommitMode::Hold },
        };
        if !hears {
            *l = GestureInput { back: true, modes: l.modes, ..GestureInput::default() };
            return;
        }
        merge(&mut l.use_btn, buttons.use_btn);
        merge(&mut l.secondary_btn, buttons.secondary);
        l.scroll = l.scroll.saturating_add(buttons.scroll);
        l.point = l.point.saturating_add(params.focus_point(buttons.point_mouse_px, buttons.point_stick, dt));
        l.back |= buttons.back;
    }

    /// What this fixed tick hears; a second tick of the same frame hears only what is still down.
    pub fn take(&mut self) -> GestureInput {
        let held = |b: Button| Button { down: b.down, ..Button::IDLE };
        let input = self.0;
        self.0 = GestureInput { use_btn: held(input.use_btn), secondary_btn: held(input.secondary_btn), modes: input.modes, ..GestureInput::default() };
        input
    }
}
