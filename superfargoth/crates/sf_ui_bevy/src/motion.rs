//! Plays the motion verbs of [`sf_ui::motion`] on UI nodes (inventory.md "Feel"). A screen says what happened
//! ([`UiFeelEvent`]), the `ui.feel` rows say which motion and which cue answer it; the cue goes out as [`UiCue`] for the
//! game's audio. Motion is a [`UiTransform`] on top of the layout, in real time, so nothing waits for it and a paused world
//! doesn't stop it. A new motion on the same node takes over where the old one is.

use std::collections::HashMap;

use bevy_color::{Alpha, Color};
use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_picking::Pickable;
use bevy_time::{Real, Time};
use bevy_ui::prelude::*;
use bevy_ui::{ComputedNode, UiGlobalTransform};
use sf_ui::motion::{FeelTable, Motion, MotionStyle, Pose};

/// The feel rows, the seconds of the tunables they name and the verbs' strengths; the host fills it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct UiFeel {
    pub table: FeelTable,
    pub times: HashMap<String, f32>,
    pub style: MotionStyle,
}

/// Where a slide or a flight starts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FeelFrom {
    #[default]
    Here,
    /// This many logical pixels from the node's place.
    Offset(Vec2),
    Node(Entity),
}

/// Something the player did: plays the motion and the cue of `action`'s `ui.feel` row.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UiFeelEvent {
    pub action: &'static str,
    /// The kind of thing it was done to.
    pub variant: Option<String>,
    /// The node that moves (`None`: only the cue plays).
    pub on: Option<Entity>,
    pub from: FeelFrom,
}

impl UiFeelEvent {
    pub fn new(action: &'static str, on: Option<Entity>) -> Self {
        Self { action, variant: None, on, from: FeelFrom::Here }
    }
}

/// A sound cue of the interface, for the game's audio.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct UiCue {
    pub cue: sf_records::RecordId,
    pub volume: f32,
}

/// The systems that play and advance motions, in `Update`; screens send their events before it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiMotionSystems;

/// A node in motion. Removing it puts the node back at rest at once.
#[derive(Component, Clone, Debug)]
pub struct UiMotion {
    motion: Motion,
    from: Vec2,
    seconds: f32,
    elapsed: f32,
    /// Picture, fill and border colours at rest, and what the last fade wrote.
    colors: [Option<(Color, Color)>; 3],
}

impl UiMotion {
    fn pose(&self, style: &MotionStyle) -> Pose {
        let t = if self.seconds > 0.0 { self.elapsed / self.seconds } else { 1.0 };
        self.motion.pose(t, self.from.to_array(), style)
    }
}

/// A picture on its own (a flight, a fall): gone when its motion ends.
#[derive(Component)]
pub struct UiMotionCopy;

type Place<'w, 's> = Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>;

/// A laid-out node's centre and size, logical pixels.
fn place(places: &Place, node: Entity) -> Option<(Vec2, Vec2)> {
    let (n, at) = places.get(node).ok()?;
    let scale = n.inverse_scale_factor();
    Some((at.translation * scale, n.size() * scale))
}

#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn play_feel(
    mut commands: Commands,
    mut events: MessageReader<UiFeelEvent>,
    feel: Res<UiFeel>,
    time: Res<Time<Real>>,
    places: Place,
    images: Query<&ImageNode>,
    moving: Query<&UiMotion>,
    mut cues: MessageWriter<UiCue>,
    mut played: Local<HashMap<&'static str, usize>>,
) {
    let style = &feel.style;
    for event in events.read() {
        let row = feel.table.resolve(event.action, event.variant.as_deref());
        let turn = played.entry(event.action).or_insert(0);
        if let Some(cue) = row.cue(*turn).cloned() {
            *turn += 1;
            cues.write(UiCue { cue, volume: row.volume.unwrap_or(1.0) });
        }
        let (Some(motion), Some(on)) = (row.motion, event.on) else { continue };
        let seconds = row.time.as_ref().and_then(|t| feel.times.get(t)).copied().unwrap_or(0.0);
        if seconds <= 0.0 {
            continue;
        }
        // The first frame already shows some of the way.
        let start = |motion, from, seconds| UiMotion { motion, from, seconds, elapsed: time.delta_secs(), colors: [None; 3] };
        if motion == Motion::Fly || motion == Motion::Fall {
            // A copy moves, over everything; with reduced motion the node itself fades in, or the copy fades where it is.
            let origin = match event.from {
                FeelFrom::Node(n) => place(&places, n),
                _ => place(&places, on),
            };
            if motion == Motion::Fly && style.reduce {
                commands.entity(on).try_insert(start(Motion::Fade, Vec2::ZERO, style.reduced_fade_s));
                continue;
            }
            let (Some(origin), Some(end), Ok(image)) = (origin, place(&places, on), images.get(on)) else { continue };
            let from = origin.0 - end.0;
            let corner = end.0 - end.1 / 2.0;
            commands.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(corner.x),
                    top: Val::Px(corner.y),
                    width: Val::Px(end.1.x),
                    height: Val::Px(end.1.y),
                    ..Node::default()
                },
                image.clone(),
                GlobalZIndex(crate::MESSAGE_BOX_Z - 1),
                Pickable::IGNORE,
                UiMotionCopy,
                start(motion, from, if style.reduce { style.reduced_fade_s } else { seconds }),
            ));
            continue;
        }
        let mut next = if style.reduce {
            start(Motion::Fade, Vec2::ZERO, style.reduced_fade_s)
        } else {
            let from = match event.from {
                FeelFrom::Here => Vec2::ZERO,
                FeelFrom::Offset(o) => o,
                FeelFrom::Node(n) => place(&places, n).zip(place(&places, on)).map_or(Vec2::ZERO, |(a, b)| a.0 - b.0),
            };
            start(motion, from, seconds)
        };
        if let Ok(old) = moving.get(on) {
            if next.motion == Motion::Slide || next.motion == Motion::Glide {
                next.from += Vec2::from_array(old.pose(style).offset);
            }
            next.colors = old.colors;
        }
        commands.entity(on).try_insert(next);
    }
}

type Moving<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut UiMotion,
        &'static mut UiTransform,
        Has<UiMotionCopy>,
        Option<&'static mut ImageNode>,
        Option<&'static mut BackgroundColor>,
        Option<&'static mut BorderColor>,
    ),
>;

/// Fades `color`; one changed by somebody else meanwhile is the new colour at rest.
fn fade(slot: &mut Option<(Color, Color)>, color: &mut Color, alpha: f32) {
    let rest = match *slot {
        Some((rest, written)) if written == *color => rest,
        _ => *color,
    };
    let now = rest.with_alpha(rest.alpha() * alpha);
    *slot = Some((rest, now));
    *color = now;
}

pub(crate) fn advance_motion(mut commands: Commands, feel: Res<UiFeel>, time: Res<Time<Real>>, mut nodes: Moving) {
    for (entity, mut motion, mut transform, copy, image, fill, border) in &mut nodes {
        let pose = motion.pose(&feel.style);
        let offset = if feel.style.reduce { [0.0; 2] } else { pose.offset };
        transform.translation = Val2::px(offset[0], offset[1]);
        transform.scale = Vec2::splat(pose.scale);
        if pose.alpha < 1.0 || motion.colors.iter().any(Option::is_some) {
            let [picture, background, edge] = &mut motion.colors;
            if let Some(mut image) = image {
                fade(picture, &mut image.color, pose.alpha);
            }
            if let Some(mut fill) = fill {
                fade(background, &mut fill.0, pose.alpha);
            }
            if let Some(mut border) = border {
                let mut color = border.top;
                fade(edge, &mut color, pose.alpha);
                *border = BorderColor::all(color);
            }
        }
        if motion.elapsed >= motion.seconds {
            if copy {
                commands.entity(entity).try_despawn();
            } else {
                commands.entity(entity).try_remove::<UiMotion>();
            }
        }
        motion.elapsed += time.delta_secs();
    }
}

/// A motion taken off before its end (a pooled cell that shows another item now) leaves the node at rest.
pub(crate) fn rest_node(removed: On<Remove<UiMotion>>, mut nodes: Moving) {
    let Ok((_, motion, mut transform, _, image, fill, border)) = nodes.get_mut(removed.entity) else { return };
    *transform = UiTransform::IDENTITY;
    let rest = |slot: Option<(Color, Color)>, now: Color| slot.filter(|s| s.1 == now).map(|s| s.0);
    if let Some(mut image) = image
        && let Some(color) = rest(motion.colors[0], image.color)
    {
        image.color = color;
    }
    if let Some(mut fill) = fill
        && let Some(color) = rest(motion.colors[1], fill.0)
    {
        fill.0 = color;
    }
    if let Some(mut border) = border
        && let Some(color) = rest(motion.colors[2], border.top)
    {
        *border = BorderColor::all(color);
    }
}
