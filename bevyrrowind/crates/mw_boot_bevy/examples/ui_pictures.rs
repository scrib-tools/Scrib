//! A picture of every stock screen under the game's sheets, in each state a player meets, without a window, a graphics card or an install
//! (Mesa's llvmpipe will do: `apt-get install mesa-vulkan-drivers`).
//!
//! `cargo run -p mw_boot_bevy --example ui_pictures -- <folder> [--theme quiet] [--screen <part of a name>] [--state <name>] [--jobs 4] [--list]`
//!
//! Writes `<folder>/<theme>/<screen>/<state>.png` and `<folder>/<theme>/<screen>/findings.tsv`: what a program can say of them (a text cut, a text over
//! another, a list that stands still with half a line at its edge, a part that changes its place or size under the mouse). Whether a screen is beautiful it does not say.
//!
//! The screens and their made-up content are `sf_ui_screens::demo::sizes`; a screen added there is in the pictures too. The original's art is not
//! here: frames, book pages and item icons are drawn stand-ins.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{NormalizedRenderTarget, RenderTarget};
use bevy::input::ButtonState;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::log::LogPlugin;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::text::{FontSource, TextLayoutInfo};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::ComputedStackIndex;
use bevy::ui_widgets::{Button, ScrollArea};
use bevy::window::{ExitCondition, PrimaryWindow};
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use mw_bake::textures::Rgba8;
use mw_bake::ui_frames::{PIECE_SUFFIXES, encode_png};
use mw_boot_bevy::{ui_frames, ui_theme};
use sf_records::RecordDb;
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
use sf_ui_bevy::{RichImages, SfUiPlugin, UiRegistryRes, UiScreenRoot, UiSettings, UiTextPlugin};
use sf_ui_screens::demo::DemoWorld;
use sf_ui_screens::demo::clip::{ClipKind, clip_faults, drawn_lines, places, shown_texts};
use sf_ui_screens::demo::sizes::amounts::AMOUNTS;
use sf_ui_screens::demo::sizes::{self, MENUS, SMALL, SizeCase, VIEWS, WINDOWS};
use sf_ui_screens::{JournalUiPlugin, LegendShown, QuestLinePlugin, SfScreensPlugin};
use sf_vfs::{DirSource, MemSource, Vfs};

const FULL_HD: UVec2 = UVec2::new(1920, 1080);

/// What the player does before the picture.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    Nothing,
    /// The mouse rests on something one can press.
    Points,
    /// ... and clicks it.
    Clicks,
    Keys,
    Pad,
}

struct State {
    name: &'static str,
    screen: UVec2,
    text: f32,
    long: bool,
    does: Does,
}

const fn state(name: &'static str, does: Does) -> State {
    State { name, screen: FULL_HD, text: 1.0, long: false, does }
}

/// In the order they are taken: one app per kind of words, what the player does last, so that nothing of it is in the pictures before.
const STATES: &[State] = &[
    state("rest", Does::Nothing),
    State { screen: UVec2::new(1280, 720), ..state("1280x720", Does::Nothing) },
    State { screen: UVec2::new(2560, 1440), ..state("2560x1440", Does::Nothing) },
    State { text: 0.75, ..state("text-75", Does::Nothing) },
    State { text: 1.5, ..state("text-150", Does::Nothing) },
    state("keys", Does::Keys),
    state("pad", Does::Pad),
    state("hover", Does::Points),
    state("click", Does::Clicks),
    State { long: true, ..state("long", Does::Nothing) },
];

/// The states an amount is worth a picture in: what the mouse and the keys do is seen on the screen's own row.
const AMOUNT_STATES: [&str; 3] = ["rest", "1280x720", "text-150"];

fn states(case: &SizeCase) -> impl Iterator<Item = &'static State> {
    let amount = AMOUNTS.iter().any(|a| a.name == case.name);
    STATES.iter().filter(move |s| !amount || AMOUNT_STATES.contains(&s.name))
}

static RECORDS: LazyLock<RecordDb> = LazyLock::new(mw_mods::base_record_db);

fn cases() -> impl Iterator<Item = &'static SizeCase> {
    [WINDOWS, VIEWS, MENUS, SMALL, AMOUNTS].into_iter().flatten()
}

// ---------------------------------------------------------------- stand-ins for the original's art

fn drawn(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let rgba = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| color(x, y)).collect();
    encode_png(&Rgba8 { width, height, rgba }).expect("a small picture is written")
}

/// The game's own files as the game mounts them, over them the stand-ins.
static FILES: LazyLock<Arc<Vfs>> = LazyLock::new(|| {
    let bronze = |x: u32, y: u32| if (x + y).is_multiple_of(4) { [150, 122, 78, 255] } else { [104, 84, 52, 255] };
    let mut art = MemSource::new("stand-ins");
    for (prefix, side) in [("menu_thick_border", 4), ("menu_thin_border", 2), ("menu_button_frame", 4), ("menu_head_block", 2)] {
        for suffix in &PIECE_SUFFIXES {
            // Long sides as the original's: a middle of a few pixels smears its rim over the whole box.
            let (width, height) = match *suffix {
                "_top" | "_bottom" => (64, side),
                "_left" | "_right" => (side, 64),
                _ => (side, side),
            };
            art.insert(&format!("textures/{prefix}{suffix}.png"), drawn(width, height, bronze)).expect("a plain path");
        }
    }
    art.insert("textures/menu_head_block_middle.png", drawn(64, 64, |_, _| [40, 34, 24, 255])).expect("a plain path");
    let paper = |x: u32, y: u32| if x.min(y) < 6 || (250..262).contains(&x) { [150, 128, 92, 255] } else { [214, 196, 156, 255] };
    art.insert("textures/tx_menubook.png", drawn(512, 256, paper)).expect("a plain path");
    art.insert("textures/scroll.png", drawn(512, 256, |_, _| [214, 196, 156, 255])).expect("a plain path");
    art.insert("textures/menu_icon_equip.png", drawn(44, 44, |x, y| if x.min(y) < 3 || x.max(y) > 40 { [190, 160, 96, 255] } else { [0; 4] })).expect("a plain path");
    let folder = |name: &str, base: &sf_base::BaseFolder| DirSource::scan(name, base.dir().expect("a base folder")).expect("the base folder is read");
    let files = ui_frames::mount(Vfs::builder().mount(folder("framework", &sf_base::FRAMEWORK)).mount(ui_theme::source(None)).mount(folder("game", &mw_base::GAME)).mount(art).build(), &ui_frames::sets(&RECORDS));
    // This build of Bevy reads no .dds.
    let sheet = files.read(&sf_vfs::VfsPath::new(ui_theme::STYLESHEET).expect("a plain path")).expect("the sheet");
    let sheet = String::from_utf8_lossy(&sheet).replace(".dds\"", ".png\"");
    Arc::new(files.with_top_layer(Arc::new(MemSource::new("sheet").with(ui_theme::STYLESHEET, sheet))))
});

/// Whether a pixel, from the middle, is in the shape.
type Inside = fn(i32, i32) -> bool;

/// Item icons one can tell apart by shape and colour.
fn icons(world: &mut World) {
    let inside: [(&str, [u8; 3], Inside); 6] = [
        ("weapon", [196, 202, 214], |x, y| (x + y).abs() < 7 || ((x - y).abs() < 4 && (x + y - 26).abs() < 16)),
        ("armor", [172, 140, 96], |x, y| x * x + y * y < 700 && y < 14),
        ("food", [204, 158, 92], |x, y| x * x / 2 + y * y < 300),
        ("misc", [132, 170, 150], |x, y| x.abs() + y.abs() < 24),
        ("all", [220, 220, 220], |x, y| x.abs().max(y.abs()) < 20),
        ("gear", [220, 220, 220], |x, y| (200..620).contains(&(x * x + y * y))),
    ];
    for (name, [r, g, b], inside) in inside {
        let bytes = (0..64 * 64).flat_map(|i| if inside(i % 64 - 32, i / 64 - 32) { [r, g, b, 255] } else { [0; 4] }).collect();
        let size = Extent3d { width: 64, height: 64, depth_or_array_layers: 1 };
        let image = Image::new(size, TextureDimension::D2, bytes, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::all());
        let image = world.resource_mut::<Assets<Image>>().add(image);
        world.resource_mut::<RichImages>().insert(format!("demo/{name}.png"), image);
    }
}

// ---------------------------------------------------------------- one screen

struct Stage {
    app: App,
    camera: Entity,
    window: Entity,
    pad: Option<Entity>,
    target: Handle<Image>,
    screen: UVec2,
}

impl Stage {
    fn new(theme: &str, screen: UVec2) -> Self {
        static FIRST: std::sync::Once = std::sync::Once::new();
        let mut log = false;
        FIRST.call_once(|| log = true);
        let mut app = App::new();
        ui_theme::add_source(&mut app, FILES.clone());
        let mut plugins = DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .set(LogPlugin { filter: "warn,wgpu=error,wgpu_hal=off,bevy_render=error,bevy_winit=off".into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>()
            .disable::<PipelinedRenderingPlugin>();
        if !log {
            plugins = plugins.disable::<LogPlugin>();
        }
        app.add_plugins(plugins)
            .add_plugins(ScheduleRunnerPlugin::default())
            .add_plugins((EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin))
            .add_plugins((JournalUiPlugin::<DemoWorld>::default(), QuestLinePlugin))
            .insert_resource(UiRegistryRes(sizes::registry()))
            .insert_resource(LegendShown(true))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
        ui_theme::add(&mut app, &RECORDS);
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.theme.active").expect("the theme's tunable");
        tunables.set_noted(id, Value::Str(theme.into()), SetBy::Mod, None).expect("a theme's name");
        let window = app.world_mut().spawn((Window { resolution: screen.into(), ..default() }, PrimaryWindow)).id();
        let camera = app.world_mut().spawn((Camera2d, IsDefaultUiCamera, Msaa::Off)).id();
        // Something bright and dark behind, as the world is behind a window one can see through.
        let sky = [(0.0, [143, 163, 181]), (55.0, [183, 168, 140]), (56.0, [92, 86, 71]), (100.0, [59, 56, 47])];
        let stops = sky.map(|(at, [r, g, b])| ColorStop::percent(Color::srgb_u8(r, g, b), at)).to_vec();
        app.world_mut().spawn((
            Name::new("the world behind"),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
            BackgroundGradient::from(LinearGradient::to_bottom(stops)),
            GlobalZIndex(i32::MIN),
            Pickable::IGNORE,
        ));
        app.finish();
        app.cleanup();
        let mut stage = Self { app, camera, window, pad: None, target: Handle::default(), screen };
        stage.resize(screen);
        stage.wait_for_the_sheet(theme);
        stage
    }

    fn resize(&mut self, screen: UVec2) {
        let mut image = Image::new_target_texture(screen.x, screen.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let world = self.app.world_mut();
        self.target = world.resource_mut::<Assets<Image>>().add(image);
        world.entity_mut(self.camera).insert(RenderTarget::Image(self.target.clone().into()));
        world.get_mut::<Window>(self.window).expect("the window").resolution.set_physical_resolution(screen.x, screen.y);
        self.screen = screen;
    }

    /// The sheet's font is read when the same words are not as wide in it as in the engine's.
    fn wait_for_the_sheet(&mut self, theme: &str) {
        let words = || Text::new("The hive stands where the morning sun finds it");
        let place = || Node { position_type: PositionType::Absolute, ..default() };
        let world = self.app.world_mut();
        let probe = world.spawn((UiScreenRoot("probe".into()), place(), children![words()])).id();
        let plain = world.spawn((words(), TextFont::from_font_size(20.0), place())).id();
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            self.app.update();
            let world = self.app.world();
            let text = world.get::<Children>(probe).expect("the probe's text")[0];
            let width = |e| world.get::<ComputedNode>(e).map_or(0.0, |n| n.size().x);
            let read = world.get::<TextFont>(text).is_some_and(|f| f.font != FontSource::default());
            if read && width(text) > 0.0 && (width(text) - width(plain)).abs() > 1.0 {
                break;
            }
            assert!(Instant::now() < until, "the sheet of {theme} was never read");
            std::thread::sleep(Duration::from_millis(1));
        }
        self.app.world_mut().despawn(probe);
        self.app.world_mut().despawn(plain);
    }

    fn run(&mut self, frames: usize) {
        (0..frames).for_each(|_| self.app.update());
    }

    /// Until what the screen loads is there and what moves has come to rest.
    fn settle(&mut self) {
        self.draw(false);
        for _ in 0..6 {
            self.run(4);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.draw(true);
    }

    /// Frames nobody looks at are laid out, not drawn.
    fn draw(&mut self, on: bool) {
        self.app.world_mut().get_mut::<Camera>(self.camera).expect("the camera").is_active = on;
    }

    fn point(&mut self, at: Vec2, action: PointerAction) {
        let target = NormalizedRenderTarget::Image(self.target.clone().into());
        self.app.world_mut().write_message(PointerInput::new(PointerId::Mouse, Location { target, position: at }, action));
        self.run(2);
    }

    /// Moves the mouse onto something one can press that is wholly on the screen and under nothing else, the first in reading order last: it often has
    /// the focus already. Gives its middle.
    fn point_at_something(&mut self) -> Option<Vec2> {
        let screen = Rect::from_corners(Vec2::ZERO, self.screen.as_vec2());
        let world = self.app.world_mut();
        let mut buttons = world.query_filtered::<(Entity, &UiGlobalTransform, &ComputedNode, &InheritedVisibility), With<Button>>();
        let mut seen: Vec<(Entity, Rect)> = buttons
            .iter(world)
            .filter(|(_, _, node, shown)| shown.get() && !node.is_empty())
            .map(|(e, at, node, _)| (e, Rect::from_center_size(at.translation, node.size())))
            .filter(|(_, r)| screen.contains(r.min) && screen.contains(r.max))
            .collect();
        seen.sort_by(|(_, a), (_, b)| a.min.y.total_cmp(&b.min.y).then(a.min.x.total_cmp(&b.min.x)));
        if seen.len() > 1 {
            seen.rotate_left(1);
        }
        for (button, rect) in seen.into_iter().take(12) {
            let at = rect.center();
            self.point(at - 3.0, PointerAction::Move { delta: Vec2::ONE });
            self.point(at, PointerAction::Move { delta: Vec2::splat(3.0) });
            let world = self.app.world();
            let hit = world.resource::<HoverMap>().get(&PointerId::Mouse).is_some_and(|under| {
                under.keys().any(|e| std::iter::successors(Some(*e), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)).any(|e| e == button))
            });
            if hit {
                return Some(at);
            }
        }
        None
    }

    fn key(&mut self, key_code: KeyCode, logical_key: Key) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let input = KeyboardInput { key_code, logical_key: logical_key.clone(), state, text: None, repeat: false, window: self.window };
            self.app.world_mut().write_message(input);
            self.run(3);
        }
    }

    fn pad(&mut self, button: GamepadButton) {
        let pad = self.pad.expect("a pad");
        for down in [true, false] {
            let mut pad = self.app.world_mut().get_mut::<Gamepad>(pad).expect("the pad");
            if down {
                pad.digital_mut().press(button);
            } else {
                pad.digital_mut().release(button);
            }
            pad.analog_mut().set(button, f32::from(u8::from(down)));
            self.run(3);
        }
    }

    fn does(&mut self, does: Does) -> bool {
        match does {
            Does::Nothing => {}
            Does::Points | Does::Clicks => {
                let Some(at) = self.point_at_something() else { return false };
                if does == Does::Clicks {
                    self.point(at, PointerAction::Press(PointerButton::Primary));
                    self.point(at, PointerAction::Release(PointerButton::Primary));
                }
            }
            Does::Keys => (0..2).for_each(|_| self.key(KeyCode::ArrowDown, Key::ArrowDown)),
            Does::Pad => {
                self.pad = Some(self.app.world_mut().spawn(Gamepad::default()).id());
                self.run(2);
                (0..2).for_each(|_| self.pad(GamepadButton::DPadDown));
            }
        }
        true
    }

    fn picture(&mut self) -> Image {
        let (send, taken): (_, Receiver<Image>) = channel();
        let target = self.target.clone();
        self.app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
            let _ = send.send(shot.image.clone());
        });
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            self.app.update();
            if let Ok(image) = taken.try_recv() {
                return image;
            }
            assert!(Instant::now() < until, "no picture came back");
        }
    }

    /// Texts whose letters lie over another's, with nothing solid between them: a tooltip on its own ground is meant to cover.
    fn texts_over_texts(&mut self) -> Vec<String> {
        let world = self.app.world_mut();
        let boxes: Vec<(Entity, Rect, String)> = shown_texts(world)
            .into_iter()
            .filter_map(|e| {
                let (at, node, layout) = (world.get::<UiGlobalTransform>(e)?, world.get::<ComputedNode>(e)?, world.get::<TextLayoutInfo>(e)?);
                let mut rect = Rect::from_center_size(at.translation, node.size().min(layout.size));
                // What a list has scrolled away lies over nothing.
                for up in std::iter::successors(world.get::<ChildOf>(e).map(ChildOf::parent), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)) {
                    let (Some(style), Some(at), Some(node)) = (world.get::<Node>(up), world.get::<UiGlobalTransform>(up), world.get::<ComputedNode>(up)) else { break };
                    if style.overflow != Overflow::visible() {
                        rect = rect.intersect(Rect::from_center_size(at.translation, node.size()));
                    }
                }
                let words = &world.get::<Text>(e)?.0;
                (!words.trim().is_empty()).then(|| (e, rect, words.chars().take(40).collect()))
            })
            .collect();
        let mut over = Vec::new();
        for (i, (one, a, first)) in boxes.iter().enumerate() {
            for (other, b, second) in &boxes[i + 1..] {
                let shared = a.intersect(*b);
                if shared.width() > 4.0 && shared.height() > 6.0 && !is_covered(world, *one, *other, shared) {
                    over.push(format!("{first:?} and {second:?} by {:.0}x{:.0}", shared.width(), shared.height()));
                }
            }
        }
        over
    }
}

/// Boxes that hide their overflow and move their rows by themselves, with a bar beside them: what is above or below is one turn of the wheel away.
const SCROLLS_ITSELF: [&str; 1] = ["sf-carry-grid"];

/// A word up to this long has room in any box made for words; a longer one may break.
const WHOLE_WORD: usize = 20;

/// Texts with an everyday word that goes on in the next line without a hyphen: a box too narrow by mistake.
fn broken_words(world: &mut World) -> Vec<String> {
    let mut broken = Vec::new();
    for e in shown_texts(world) {
        let (Some(text), lines) = (world.get::<Text>(e), drawn_lines(world, e)) else { continue };
        let inside = |c: &char| c.is_alphanumeric();
        let found = lines.iter().skip(1).filter_map(|line| text.0.split_at_checked(line.range.start)).find_map(|(before, after)| {
            let head: Vec<char> = before.chars().rev().take_while(inside).collect();
            let tail: String = after.chars().take_while(inside).collect();
            let whole: String = head.iter().rev().copied().chain(tail.chars()).collect();
            (!head.is_empty() && !tail.is_empty() && whole.chars().count() <= WHOLE_WORD).then_some(whole)
        });
        if let Some(whole) = found {
            broken.push(format!("{whole:?} in {:?}, {} lines", text.0.chars().take(40).collect::<String>(), lines.len()));
        }
    }
    broken
}

/// Lists that stand still with half a line at an edge. A line of more than half the list (a long text) may be cut.
fn cut_lines(world: &mut World) -> Vec<String> {
    let mut lines: Vec<Entity> = shown_texts(world);
    let mut buttons = world.query_filtered::<(Entity, &InheritedVisibility), With<Button>>();
    lines.extend(buttons.iter(world).filter(|(_, shown)| shown.get()).map(|(e, _)| e));
    let ends = |e: Entity| {
        let (at, node) = (world.get::<UiGlobalTransform>(e)?, world.get::<ComputedNode>(e)?);
        (!node.is_empty()).then(|| Rect::from_center_size(at.translation, node.size()))
    };
    let mut cut: BTreeMap<(Entity, &str), String> = BTreeMap::new();
    for line in lines {
        let list = std::iter::successors(Some(line), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)).skip(1).find(|e| world.get::<ScrollArea>(*e).is_some());
        let Some((list, (part, room))) = list.and_then(|list| Some((list, (ends(line)?, ends(list)?)))) else { continue };
        let over = |edge: f32| (part.max.y - edge).min(edge - part.min.y) > 2.0;
        for (edge, name) in [(room.min.y, "upper"), (room.max.y, "lower")] {
            if part.height() <= room.height() / 2.0 && over(edge) {
                let words = world.get::<Text>(line).map_or("a row", |text| text.0.as_str());
                cut.entry((list, name)).or_insert_with(|| format!("{words:?} at the {name} edge of its list, {:.0} of {:.0} px in sight", part.intersect(room).height(), part.height()));
            }
        }
    }
    cut.into_values().collect()
}

/// Whether the upper of two texts stands on a solid ground of its own that hides the lower one in `shared`.
fn is_covered(world: &World, one: Entity, other: Entity, shared: Rect) -> bool {
    let depth = |e| world.get::<ComputedStackIndex>(e).map_or(0, |i| i.0);
    let (lower, upper) = if depth(one) < depth(other) { (one, other) } else { (other, one) };
    std::iter::successors(Some(upper), |e| world.get::<ChildOf>(*e).map(ChildOf::parent)).take_while(|e| depth(*e) > depth(lower)).any(|e| {
        let (Some(ground), Some(at), Some(node)) = (world.get::<BackgroundColor>(e), world.get::<UiGlobalTransform>(e), world.get::<ComputedNode>(e)) else { return false };
        let rect = Rect::from_center_size(at.translation, node.size());
        ground.0.alpha() >= 0.85 && rect.contains(shared.min) && rect.contains(shared.max)
    })
}

/// What changed its place or size between two lists of [`places`], as the first of its lines.
fn moved(before: &str, after: &str) -> Option<String> {
    // The mark of the focus and the tooltip go with the mouse.
    let follows = |line: &&str| !["focus", "tooltip", "marker"].iter().any(|n| line.contains(n));
    let (old, new): (Vec<_>, Vec<_>) = (before.lines().filter(follows).collect(), after.lines().filter(follows).collect());
    if old.len() != new.len() {
        // Something came (a tooltip): what was there before must still be there as it was.
        let gone = old.iter().find(|l| !new.contains(l))?;
        return Some(format!("{} is not where it was", gone.trim()));
    }
    old.iter().zip(&new).find(|(a, b)| a != b).map(|(a, b)| format!("{} became {}", a.trim(), b.trim()))
}

/// Every picture of `case` under `theme` into `folder`.
fn pictures(folder: &Path, theme: &str, case: &SizeCase, only: Option<&str>) {
    let folder = folder.join(theme).join(case.name.replace(' ', "-"));
    std::fs::create_dir_all(&folder).expect("the folder is made");
    let mut findings = String::new();
    let mut stages: BTreeMap<bool, Stage> = BTreeMap::new();
    for state in states(case).filter(|s| only.is_none_or(|o| o == s.name)) {
        let opened = |screen| {
            let mut stage = Stage::new(theme, screen);
            (case.open)(stage.app.world_mut(), state.long);
            icons(stage.app.world_mut());
            stage.settle();
            stage
        };
        let stage = stages.entry(state.long).or_insert_with(|| opened(state.screen));
        if stage.screen != state.screen {
            stage.resize(state.screen);
        }
        stage.app.world_mut().resource_mut::<UiSettings>().text_scale = state.text;
        stage.settle();
        let before = places(stage.app.world_mut());
        if !stage.does(state.does) {
            let _ = writeln!(findings, "{}\tnothing to press", state.name);
            continue;
        }
        stage.settle();
        if state.does == Does::Points && let Some(what) = moved(&before, &places(stage.app.world_mut())) {
            let _ = writeln!(findings, "{}\tmoves on hover\t{what}", state.name);
        }
        for f in clip_faults(stage.app.world_mut(), state.screen.as_vec2()) {
            if f.kind == ClipKind::Clipped && f.over.x == 0.0 && SCROLLS_ITSELF.contains(&f.node.as_str()) | SCROLLS_ITSELF.contains(&f.inside.as_str()) {
                continue;
            }
            let _ = writeln!(findings, "{}\ttext {:?}\t{} by {:.0}x{:.0} in {}: {:?}", state.name, f.kind, f.node, f.over.x, f.over.y, f.inside, f.words);
        }
        for broken in broken_words(stage.app.world_mut()) {
            let _ = writeln!(findings, "{}\tword broken\t{broken}", state.name);
        }
        for cut in cut_lines(stage.app.world_mut()) {
            let _ = writeln!(findings, "{}\tlist ends in a line\t{cut}", state.name);
        }
        for over in stage.texts_over_texts() {
            let _ = writeln!(findings, "{}\ttext over text\t{over}", state.name);
        }
        let image = stage.picture().try_into_dynamic().expect("a plain picture").to_rgb8();
        image.save(folder.join(format!("{}.png", state.name))).expect("the picture is written");
    }
    if only.is_none() {
        std::fs::write(folder.join("findings.tsv"), findings).expect("the findings are written");
    } else {
        print!("{findings}");
    }
}

fn main() -> ExitCode {
    let mut folder = None;
    let (mut themes, mut screen, mut state, mut jobs, mut part) = (Vec::new(), None, None, 4, None::<usize>);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a word after it"));
        match arg.as_str() {
            "--theme" => themes.push(value()),
            "--screen" => screen = Some(value()),
            "--state" => state = Some(value()),
            "--jobs" => jobs = value().parse().expect("--jobs: a number"),
            "--part" => part = Some(value().parse().expect("--part: a number")),
            "--list" => {
                println!("screens: {}\nstates: {}", cases().map(|c| c.name).collect::<Vec<_>>().join(", "), STATES.iter().map(|s| s.name).collect::<Vec<_>>().join(", "));
                return ExitCode::SUCCESS;
            }
            _ => folder = Some(PathBuf::from(arg)),
        }
    }
    let Some(folder) = folder else {
        eprintln!("ui_pictures <folder> [--theme quiet] [--screen <part of a name>] [--state <name>] [--jobs 4] [--list]");
        return ExitCode::FAILURE;
    };
    if themes.is_empty() {
        themes = vec!["golden".into(), "quiet".into(), "morrowind".into()];
    }
    let work: Vec<_> = themes.iter().flat_map(|t| cases().map(move |c| (t, c))).filter(|(_, c)| screen.as_ref().is_none_or(|s| c.name.contains(s.as_str()))).collect();
    if let Some(part) = part {
        for (theme, case) in work.into_iter().skip(part).step_by(jobs) {
            pictures(&folder, theme, case, state.as_deref());
        }
        return ExitCode::SUCCESS;
    }
    // Processes, not threads: each has its own log and its own device, drawn by one core.
    let started = Instant::now();
    let me = std::env::current_exe().expect("this program's path");
    let jobs = jobs.min(work.len()).max(1);
    let children: Vec<_> = (0..jobs)
        .map(|i| {
            let mut child = std::process::Command::new(&me);
            child.args(std::env::args().skip(1)).args(["--jobs", &jobs.to_string(), "--part", &i.to_string()]).env("LP_NUM_THREADS", "1");
            child.spawn().expect("a second process starts")
        })
        .collect();
    let failed = children.into_iter().filter_map(|mut c| c.wait().ok()).filter(|s| !s.success()).count();
    println!("{} screens in {:.0?}, {failed} of {jobs} processes failed: {}", work.len(), started.elapsed(), folder.display());
    if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
