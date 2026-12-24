//! The lockpicking screen's host (superfargoth `crime-locks.md` "The first two kinds", `LW11b`): the host's session on
//! one side (`sf_crime_bevy`), the drawn lock on the other (`sf_ui_screens::sweet_spot_screen`).
//!
//! - **Registered** ([`add`], only with the UI; [`offer`]): while `lock.by_hand` is on, the `sweet_spot` view, so the
//!   `lock.pick` slot runs that kind; off (the default until it was tried in the game) or without the UI, the roll.
//! - **Open** ([`open`]): a session of the player whose kind has this view opens the screen `lockpick` (Menu layer: the
//!   player stands still, the world runs on). The session's end closes it.
//! - **Input** ([`collect`], [`send`]): the pick's movement adds up between fixed ticks and goes out as one
//!   `ChallengeInput` a tick; what one tick cannot turn waits for the next.
//! - **Words**: the lock's rank, the tool by its name with its uses, how the hands work on the device in use. Trying by chance is
//!   not offered: nothing answers it yet (`LW11c`).
//! - **Leave**: Back, another menu over it, or a loss of health sends `ChallengeLeave`: nothing more is paid.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::inventory_ui::item_info;
use sf_crime::challenge::ChallengeInput;
use sf_crime::LockOutcome;
use sf_crime::sweet_spot::{SWEET_SPOT, SweetSpotSolver, TURN};
use sf_crime_bevy::{
    ChallengeInputSent, ChallengeKinds, ChallengeLeave, ChallengeSessions, ChallengeSettings, ChallengeViews, CrimeHostSystems,
    LockAttempted,
};
use sf_ids::PlayerId;
use sf_stats_bevy::{StatTableRes, Stats};
use sf_ui_bevy::{Device, InputMode, ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{ScreenSystems, SweetSpotEvent, SweetSpotFeel, SweetSpotModel, SweetSpotScreen};

use crate::rest::hands_awake;

/// The screen's id.
pub const LOCKPICK: &str = "lockpick";

/// Fluent keys of the five ranks, in order.
// content: code (`sf_crime::LockTier`'s ranks; the words are in l10n)
const TIERS: [&str; 5] = ["lock-novice", "lock-apprentice", "lock-adept", "lock-expert", "lock-master"];

/// The fixed step the solvers count in, per second.
const TICKS_PER_S: f32 = 60.0; // tunables: const (the fixed step, 60 Hz)

/// What the player did since the last fixed tick.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LockHands {
    aim_deg: f32,
    turn: bool,
}

/// The Fluent key of what the player reads after an attempt; none when the screen or the prompt already says it.
pub(crate) const fn outcome_key(outcome: LockOutcome) -> Option<&'static str> {
    Some(match outcome {
        LockOutcome::Unlocked => "lock-unlocked",
        LockOutcome::Failed => "lock-failed",
        LockOutcome::ToolBroken => "lock-tool-broken",
        LockOutcome::Impossible => "lock-impossible",
        LockOutcome::Disarmed => "lock-disarmed",
        LockOutcome::TrapSprung => "lock-trap-sprung",
        LockOutcome::Forced => "lock-forced",
        LockOutcome::Jammed | LockOutcome::Damaged { .. } | LockOutcome::Busy => return None,
    })
}

/// One line per attempt's outcome: the log's, and the player's own as a toast.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn tell_attempts(mut attempts: MessageReader<LockAttempted>, localizer: Option<Res<UiLocalizer>>, mut toasts: Option<ResMut<Toasts>>) {
    for a in attempts.read() {
        info!("crime: lock {:?} {:?} by {:?}", a.object, a.outcome, a.player);
        if a.player == PlayerId::HOST
            && let (Some(toasts), Some(key)) = (toasts.as_mut(), outcome_key(a.outcome))
        {
            toasts.push(text(localizer.as_deref(), key));
        }
    }
}

/// After the UI registry and `CrimeHostPlugin`; without the UI nothing (module docs).
pub(crate) fn add(app: &mut App) {
    if !app.world().contains_resource::<UiRegistryRes>() {
        return;
    }
    mw_boot_bevy::ui_screens::add(app);
    app.init_resource::<LockHands>()
        .add_message::<SweetSpotEvent>()
        .add_systems(Update, (offer, collect, open, leave_when_hurt).chain().after(ScreenSystems::Input).run_if(hands_awake))
        .add_systems(FixedUpdate, send.before(CrimeHostSystems::Apply).run_if(picks));
}

/// A session of the player, or a movement left over from one.
fn picks(sessions: Res<ChallengeSessions>, hands: Res<LockHands>) -> bool {
    sessions.of(PlayerId::HOST).is_some() || *hands != LockHands::default()
}

/// `lock.by_hand` → whether this client draws the kind; an open session keeps the kind it started with.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn offer(settings: Res<ChallengeSettings>, mut views: ResMut<ChallengeViews>) {
    if views.0.contains(SWEET_SPOT) == settings.by_hand {
        return;
    }
    if settings.by_hand {
        views.0.insert(SWEET_SPOT.to_owned());
    } else {
        views.0.remove(SWEET_SPOT);
    }
}

fn text(l: Option<&UiLocalizer>, key: &str) -> String {
    l.map_or_else(|| key.to_owned(), |l| l.0.format(key, None).into_owned())
}

/// "12 uses left".
fn uses_text(l: Option<&UiLocalizer>, uses: u32) -> String {
    let mut args = sf_ui::FluentArgs::new();
    args.set("uses", uses);
    l.map_or_else(|| uses.to_string(), |l| l.0.format("lock-uses", Some(&args)).into_owned())
}

/// The player's session whose kind is drawn by this view.
fn session<'a>(sessions: &'a ChallengeSessions, kinds: &ChallengeKinds) -> Option<&'a sf_crime_bevy::Session> {
    let (_, s) = sessions.of(PlayerId::HOST)?;
    (kinds.0.kind(&s.start.kind)?.view.as_deref() == Some(SWEET_SPOT)).then_some(s)
}

/// The session → the screen: opened, drawn, closed (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn open(
    mut commands: Commands,
    sessions: Res<ChallengeSessions>,
    kinds: Res<ChallengeKinds>,
    settings: Res<ChallengeSettings>,
    registry: Res<UiRegistryRes>,
    localizer: Option<Res<UiLocalizer>>,
    (items, mode): (Option<Res<ItemRecords>>, Option<Res<InputMode>>),
    mut stack: ResMut<ScreenStackRes>,
    mut screens: Query<&mut SweetSpotScreen>,
    mut leave: MessageWriter<ChallengeLeave>,
    mut shown: Local<Option<u64>>,
) {
    let Some(s) = session(&sessions, &kinds) else {
        if shown.take().is_some() {
            stack.0.close(LOCKPICK);
        }
        return;
    };
    let l = localizer.as_deref();
    let (state, params) = s.state();
    let view = SweetSpotSolver::view(state, params);
    let model = SweetSpotModel {
        title: text(l, TIERS[usize::from(s.start.rank).min(TIERS.len() - 1)]),
        aim_deg: view.aim_deg,
        turn01: view.turn01,
        strain01: view.strain01,
        done: view.done,
        of: view.of,
        strain: text(l, "lock-strain"),
        tool: items.as_ref().map_or_else(|| s.tool.item.to_string(), |r| item_info(&r.0, &s.tool.item).name),
        uses: uses_text(l, s.tool.uses),
        hint: text(l, if mode.is_some_and(|m| m.0 == Device::Gamepad) { "lock-hint-pad" } else { "lock-hint" }),
        auto: false,
    };
    let feel = SweetSpotFeel { mouse_deg_per_px: settings.mouse_deg_per_px, stick_deg_per_s: settings.stick_deg_per_s };
    if *shown == Some(s.id) {
        // Another menu took the stack (a talk, a load): the player left the lock.
        if !stack.0.is_open(LOCKPICK) {
            leave.write(ChallengeLeave { player: PlayerId::HOST });
        }
        for mut screen in &mut screens {
            if screen.model != model || screen.feel != feel {
                screen.model = model.clone();
                screen.feel = feel;
            }
        }
        return;
    }
    if shown.is_some() {
        stack.0.close(LOCKPICK);
    }
    *shown = Some(s.id);
    commands.spawn((UiScreenRoot(LOCKPICK.into()), SweetSpotScreen { model, feel }));
    if let Err(e) = stack.0.push(&registry.0, LOCKPICK) {
        warn!("lockpick screen: {e:?}");
        leave.write(ChallengeLeave { player: PlayerId::HOST });
    }
}

/// The screen's events → [`LockHands`], or a leave.
pub(crate) fn collect(mut events: MessageReader<SweetSpotEvent>, mut hands: ResMut<LockHands>, mut leave: MessageWriter<ChallengeLeave>) {
    for e in events.read() {
        match *e {
            SweetSpotEvent::Input { aim_deg, turn, .. } => {
                hands.aim_deg += aim_deg;
                hands.turn = turn;
            }
            SweetSpotEvent::Leave { .. } => {
                leave.write(ChallengeLeave { player: PlayerId::HOST });
            }
            // The attempt by chance comes with mastery (`LW11c`); until then it is not offered.
            SweetSpotEvent::Auto { .. } => {}
        }
    }
}

/// [`LockHands`] → the tick's input (module docs).
#[allow(clippy::needless_pass_by_value, clippy::cast_possible_truncation)] // system parameters; clamped to the axis
pub(crate) fn send(sessions: Res<ChallengeSessions>, kinds: Res<ChallengeKinds>, mut hands: ResMut<LockHands>, mut out: MessageWriter<ChallengeInputSent>) {
    let Some(s) = session(&sessions, &kinds) else {
        hands.set_if_neq(LockHands::default());
        return;
    };
    let per_tick = (s.state().1.get("aim_deg_s") / TICKS_PER_S).max(f32::EPSILON);
    let now = hands.aim_deg.clamp(-per_tick, per_tick);
    hands.aim_deg -= now;
    let axes = [(now / per_tick * f32::from(i16::MAX)) as i16, 0];
    let input = ChallengeInput { tick: s.tick(), axes, buttons: if hands.turn { TURN } else { 0 } };
    out.write(ChallengeInputSent { player: PlayerId::HOST, session: s.id, input });
}

/// Hurt while picking: the hands slip off the lock.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn leave_when_hurt(
    sessions: Res<ChallengeSessions>,
    table: Option<Res<StatTableRes>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut last: Local<Option<f32>>,
    mut leave: MessageWriter<ChallengeLeave>,
) {
    let picking = sessions.of(PlayerId::HOST).is_some();
    let health = picking.then_some(table).flatten().and_then(|t| {
        let sheet = sheets.iter().find(|(c, _)| c.key == HOST_KEY).map(|(_, s)| s)?;
        Some(sheet.view(&t.0).current(t.0.find("health")?))
    });
    if last.zip(health).is_some_and(|(was, now)| now < was) {
        leave.write(ChallengeLeave { player: PlayerId::HOST });
    }
    *last = health;
}
