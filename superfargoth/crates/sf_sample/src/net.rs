//! Playing together (feature `net`; net.md "First build"): the command line or the menus (`net/screens.rs`) open the game or knock at
//! one, the engine's `sf_net_bevy` does the rest. Here are what both sides must have the same, the bodies of the others and the words.
//!
//! A visit is never saved: it would be the newest save, and Continue would lead into it instead of the player's own game.
//!
//! Only the people are shared so far. Nobody swings in a session: a blow would count on one machine only.

use std::hash::{BuildHasher, RandomState};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::ops::DerefMut;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use sf_action::{ActionState, CharacterId, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_app_bevy::AppPhase;
use sf_camera_bevy::PlayerCamera;
use sf_combat_bevy::{CombatData, CombatSystems, Combatant};
use sf_controller_bevy::Locomotion;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_menu_bevy::leave::ToFrontEnd;
use sf_mods::LoadedProfile;
use sf_net::{Difference, Hello, MAX_PLAYERS, Module, Place, PlayerId, PlayerKey, Refusal, Stage, StageName};
use sf_net_bevy::{Arrival, Happened, HostConfig, NearConfig, NetPlugin, OwnBody, Person, Session, Shown};
use sf_save_bevy::{LoadDone, SaveGate};
use sf_ui::{FluentArgs, Localizer};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_ui_screens::{NameTag, NameTagsPlugin};

use crate::fight::{self, Cast};
use crate::{Content, Feel, Gait, Other, Player, player};

mod screens;

/// The port a game is open on unless the command line says another.
pub const PORT: u16 = 24_650; // tunables: const (an address)
/// How games of the sample find each other on one network: up to four open ones on a computer.
#[must_use]
pub fn near() -> NearConfig {
    NearConfig { game: env!("CARGO_PKG_NAME").into(), ports: PORT - 4..=PORT - 1 }
}

/// The folders whose files decide how the game goes. Words, looks and keys may differ.
const DECIDES: [&str; 4] = ["records/", "combat/", "tactics/", "animation/"]; // content: code (the sample's own folders)
/// The guests' bodies: apart from the player's 1 and the level's 2 and up.
const GUESTS: u64 = 1 << 32; // tunables: const (a range of ids)

/// Why a guest cannot save.
const VISIT: &str = "this is somebody else's game";
/// Where the hosts one was at are kept, and how many.
const BEFORE: &str = "hosts.txt"; // content: code (the program's own file)
const BEFORE_MOST: usize = 5; // tunables: const (a list's length)

/// What a player wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meeting {
    /// Open this game, on this port.
    Host(u16),
    /// Go to the one at `<address>[:port]`.
    Join(String),
}

/// A game with others in it. Beside [`crate::SamplePlugin`]; without it the sample is as it is without the feature.
#[derive(Resource, Clone)]
pub struct Together {
    /// Done once, as soon as there is a game.
    next: Option<Meeting>,
    who: Hello,
    starts: Vec<Place>,
    folder: Option<PathBuf>,
    /// The hosts one was at, newest first.
    before: Vec<String>,
    /// Where one knocked last, as it was typed.
    address: String,
    /// The window "Join a game" sent the player there: it has them back if nothing comes of it.
    from_menu: bool,
    /// What that window is to say then.
    note: Option<String>,
    /// Where the open game is reached.
    at: Option<Ipv4Addr>,
    port: u16,
}

impl Together {
    /// `meeting`: what happens as soon as a game runs; with `None` the player finds both ways in the menus.
    /// `key` tells this player from the others, and finds them again: [`key`].
    ///
    /// # Errors
    /// `content` is a generated world: only levels can be played together so far.
    pub fn new(content: &Content, meeting: impl Into<Option<Meeting>>, name: impl Into<String>, key: PlayerKey) -> Result<Self, String> {
        let stage = content.stage.clone().ok_or("--host and --join need a level: a generated world cannot be played together yet")?;
        let places = (1..=MAX_PLAYERS).map(|n| player::start_of(&content.level, n)).map_while(Result::ok);
        let starts = places.map(|(feet, yaw)| Place { feet, yaw }).collect();
        let who = Hello { stage, name: name.into(), key };
        Ok(Self { next: meeting.into(), who, starts, folder: None, before: Vec::new(), address: String::new(), from_menu: false, note: None, at: None, port: PORT })
    }

    /// Remembers in `folder` where the player was.
    #[must_use]
    pub fn keeping_in(self, folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let before = std::fs::read_to_string(folder.join(BEFORE)).unwrap_or_default();
        let before = before.lines().map(str::trim).filter(|l| !l.is_empty()).take(BEFORE_MOST).map(str::to_owned).collect();
        Self { folder: Some(folder), before, ..self }
    }

    fn was_there(&mut self) {
        let address = self.address.clone();
        self.before.retain(|b| *b != address);
        self.before.insert(0, address);
        self.before.truncate(BEFORE_MOST);
        if let Some(folder) = &self.folder
            && let Err(e) = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(folder.join(BEFORE), self.before.join("\n") + "\n"))
        {
            warn!("{BEFORE} is not kept: {e}");
        }
    }
}

/// The key of the player called `name` on this computer, kept in `folder`: the host knows who comes back by it.
#[must_use]
pub fn key(folder: &Path, name: &str) -> PlayerKey {
    let file = folder.join("players").join(format!("{:016x}.txt", hash(name.as_bytes())));
    if let Some(key) = std::fs::read_to_string(&file).ok().and_then(|text| u64::from_str_radix(text.trim(), 16).ok()) {
        return PlayerKey(key.into());
    }
    let new = RandomState::new().hash_one(std::time::SystemTime::now());
    let kept = std::fs::create_dir_all(folder.join("players")).and_then(|()| std::fs::write(&file, format!("{new:016x}\n")));
    if let Err(e) = kept {
        eprintln!("{}: {e}; the host will not know you again next time", file.display());
    }
    PlayerKey(new.into())
}

fn hash(bytes: &[u8]) -> u64 {
    let hash = blake3::hash(bytes);
    u64::from_le_bytes(*hash.as_bytes().first_chunk().expect("a hash has 32 bytes"))
}

/// Without `\r`: a Windows checkout ends its lines otherwise, and plays the same.
fn same_ends(bytes: Vec<u8>) -> Vec<u8> {
    bytes.into_iter().filter(|b| *b != b'\r').collect()
}

/// What both sides must have the same: this program, the mods with their deciding files, the level.
pub(crate) fn stage(loaded: &LoadedProfile, level: &Level, words: &str) -> std::io::Result<Stage> {
    let mut content = Vec::new();
    for module in &loaded.mods {
        let files = module.files(&loaded.vfs);
        let mut paths: Vec<_> = loaded.vfs.paths().filter(|p| DECIDES.iter().any(|d| p.as_str().starts_with(d)) && files.contains(p)).collect();
        paths.sort();
        let mut all = Vec::new();
        for path in paths {
            let bytes = same_ends(files.read(path)?);
            all.extend_from_slice(&hash(path.as_str().as_bytes()).to_le_bytes());
            all.extend_from_slice(&hash(&bytes).to_le_bytes());
        }
        content.push(Module { name: module.manifest.id.to_string(), version: module.manifest.version.to_string(), hash: hash(&all) });
    }
    let level = StageName { name: level.name.clone(), hash: hash(&same_ends(words.as_bytes().to_vec())) };
    Ok(Stage { build: env!("CARGO_PKG_VERSION").into(), content, level })
}

impl Plugin for Together {
    fn build(&self, app: &mut App) {
        app.add_plugins((NetPlugin, NameTagsPlugin::<PlayerCamera>::default()))
            .insert_resource(self.clone())
            .register_required_components::<Player, OwnBody>()
            .register_required_components::<Person, Visibility>()
            .register_required_components::<Shown, Gait>()
            .add_observer(embody)
            .add_observer(look)
            // The transport ends a line that is silent for seconds, as a loading screen is.
            .add_systems(OnEnter(AppPhase::InGame), begin)
            .add_systems(OnExit(AppPhase::InGame), (sf_net_bevy::leave, |gate: Option<ResMut<SaveGate>>| visit(gate, false)))
            .add_systems(FixedUpdate, no_swings.after(ActionSystems::Command).after(fight::let_go).before(CombatSystems::Gate))
            .add_message::<LoadDone>()
            .add_systems(Update, (tell, walk, loaded.run_if(on_message::<LoadDone>)));
        screens::add(app);
    }
}

fn begin(world: &mut World) {
    match world.resource_mut::<Together>().next.take() {
        None => {}
        Some(Meeting::Host(port)) => open(world, &[port], "net-closed"),
        Some(Meeting::Join(address)) => {
            let who = world.resource::<Together>().who.clone();
            let told = match address_of(&address).map(|at| sf_net_bevy::join(world, at, who)) {
                Some(Ok(())) => {
                    visit(world.get_resource_mut(), true);
                    "net-joining"
                }
                Some(Err(e)) => {
                    warn!("{address}: {e}");
                    "net-no-answer"
                }
                None => "net-no-address",
            };
            say_now(world, told, &[("address", &address)]);
            world.resource_mut::<Together>().address = address;
        }
    }
}

/// Lets others in, on the first of `ports` that is free; `closed`: the words for none.
fn open(world: &mut World, ports: &[u16], closed: &str) {
    let Together { who, starts, .. } = world.resource::<Together>().clone();
    for port in ports {
        let config = HostConfig { port: *port, name: who.name.clone(), key: who.key, stage: who.stage.clone(), starts: starts.clone(), near: Some(near()) };
        match sf_net_bevy::host(world, config) {
            Ok(port) => {
                let mut together = world.resource_mut::<Together>();
                (together.port, together.at) = (port, sf_net_bevy::own_address());
                say_now(world, "net-open", &[("port", &port.to_string())]);
                return;
            }
            Err(e) => warn!("port {port}: {e}"),
        }
    }
    let port = ports.first().map(ToString::to_string).unwrap_or_default();
    say_now(world, closed, &[("port", &port)]);
}

/// `<address>[:port]`: the first of the kind a host listens on.
fn address_of(address: &str) -> Option<SocketAddr> {
    let found = address.to_socket_addrs().or_else(|_| (address, PORT).to_socket_addrs());
    found.ok()?.find(SocketAddr::is_ipv4)
}

fn visit(gate: Option<impl DerefMut<Target = SaveGate>>, on: bool) {
    if let Some(mut gate) = gate {
        if on { gate.refuse(VISIT) } else { gate.allow(VISIT) }
    }
}

/// A save of one's own was loaded during or after a visit: it is one's own game again.
fn loaded(mut done: MessageReader<LoadDone>, session: Res<Session>, gate: Option<ResMut<SaveGate>>, mut commands: Commands) {
    if done.read().any(|d| d.0.is_ok()) {
        if matches!(*session, Session::Joining | Session::Joined(_)) {
            commands.queue(sf_net_bevy::leave);
        }
        visit(gate, false);
    }
}

fn say_in(strings: &Localizer, key: &str, told: &[(&'static str, &str)]) -> String {
    let mut args = FluentArgs::new();
    for (name, value) in told {
        args.set(*name, (*value).to_owned());
    }
    strings.format(key, Some(&args)).into_owned()
}

fn say_now(world: &mut World, key: &str, told: &[(&'static str, &str)]) {
    let words = say_in(&world.resource::<UiLocalizer>().0, key, told);
    say(world.get_resource_mut::<Toasts>(), words);
}

fn say(toasts: Option<Mut<Toasts>>, words: String) {
    info!("{words}");
    if let Some(mut toasts) = toasts {
        toasts.push(words);
    }
}

/// A guest's body on the host, as the player's own, without the keys.
fn embody(new: On<Add<Arrival>>, arrivals: Query<(&Person, &Arrival)>, feel: Res<Feel>, cast: Res<Cast>, data: Res<CombatData>, mut commands: Commands) {
    let Ok((person, Arrival(at))) = arrivals.get(new.entity) else { return };
    let id = CharacterId(GUESTS + u64::from(person.player.index()));
    let (params, mover) = feel.params();
    let mut state = ActionState::new(RuleKey::of("loco")); // content: code (the framework's base move)
    let armed = fight::arm(&cast, &data, id, &mut state, (feel.radius, feel.height));
    let place = Transform::from_translation(WorldPos::ORIGIN.delta_f32(at.feet)).with_rotation(Quat::from_rotation_y(at.yaw));
    let mut body = commands.entity(new.entity);
    body.insert((ActionCharacter::new(id, state, params), ActionBody::new(Locomotion::new(at.feet, at.yaw), mover, WorldPos::ORIGIN), place));
    // Its breath: without it a guest would sprint on where its own machine has it tired.
    if let Some((combatant, _)) = armed {
        body.insert(combatant);
    }
}

/// What another player looks like (`bodies.rs`, `view.rs`).
fn look(new: On<Add<Person>>, people: Query<&Person>, feel: Res<Feel>, mut commands: Commands) {
    if let Ok(person) = people.get(new.entity) {
        let name = NameTag { text: person.name.clone(), height: feel.height };
        commands.entity(new.entity).insert((Other { nth: person.player.index(), colour: color(person.player) }, name));
    }
}

/// On a guest the host's poses move the others' legs.
fn walk(mut shown: Query<(&Shown, &mut Gait)>) {
    for (Shown(seen), mut gait) in &mut shown {
        // A pose does not say who swims: in deep water they fall (BG-586).
        gait.set_if_neq(Gait { velocity: seen.velocity, yaw: seen.yaw, air: !seen.grounded, swims: false });
    }
}

fn no_swings(session: Res<Session>, mut all: Query<&mut Combatant>) {
    if session.shared() {
        for mut one in &mut all {
            one.withheld = fight::SWINGS;
        }
    }
}

fn tell(
    mut news: MessageReader<Happened>,
    mut together: ResMut<Together>,
    strings: Res<UiLocalizer>,
    mut toasts: Option<ResMut<Toasts>>,
    mut gate: Option<ResMut<SaveGate>>,
    mut front: ToFrontEnd,
) {
    for happened in news.read() {
        let words = words(happened, &together.address, &strings.0);
        match happened {
            Happened::Joined => {
                together.from_menu = false;
                together.was_there();
            }
            Happened::Refused(_) | Happened::NoAnswer => {
                // No visit came of it.
                visit(gate.as_deref_mut(), false);
                if std::mem::take(&mut together.from_menu) {
                    info!("{words}");
                    together.note = Some(words);
                    front.go();
                    continue;
                }
            }
            _ => {}
        }
        say(toasts.as_mut().map(|t| t.reborrow()), words);
    }
}

fn words(happened: &Happened, address: &str, strings: &Localizer) -> String {
    let with = |key: &str, told: &[(&'static str, &str)]| say_in(strings, key, told);
    match happened {
        Happened::Joined => with("net-joined", &[]),
        Happened::Came { name } => with("net-came", &[("name", name)]),
        Happened::Left { name } => with("net-left", &[("name", name)]),
        Happened::NoAnswer => with("net-no-answer", &[("address", address)]),
        Happened::Ended => with("net-ended", &[]),
        Happened::Lost => with("net-lost", &[]),
        Happened::Refused(why) => match why {
            Refusal::Protocol { .. } | Refusal::Garbled => with("net-protocol", &[]),
            Refusal::Build { host, guest } => with("net-build", &[("host", host), ("guest", guest)]),
            Refusal::Level { host, changed } => with(if *changed { "net-level-changed" } else { "net-level" }, &[("level", host)]),
            Refusal::Full => with("net-full", &[]),
            Refusal::AlreadyHere => with("net-already-here", &[]),
            Refusal::Content(differences) => {
                let list = differences.iter().map(|d| match d {
                    Difference::Missing(name) => with("net-mod-missing", &[("name", name)]),
                    Difference::Extra(name) => with("net-mod-extra", &[("name", name)]),
                    Difference::Version { name, host, guest } => with("net-mod-version", &[("name", name), ("host", host), ("guest", guest)]),
                    Difference::Files(name) => with("net-mod-files", &[("name", name)]),
                    Difference::Order => with("net-mod-order", &[]),
                });
                with("net-content", &[("list", &list.collect::<Vec<_>>().join(", "))])
            }
        },
    }
}

/// Another colour for each player, the same on every machine.
fn color(player: PlayerId) -> [f32; 3] {
    const TURN: f32 = 137.5; // tunables: const (the golden angle: neighbours differ most)
    let c = Color::hsl(200.0 + TURN * f32::from(player.index()), 0.6, 0.5).to_srgba();
    [c.red, c.green, c.blue]
}
