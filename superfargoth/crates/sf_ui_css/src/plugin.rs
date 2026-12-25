//! Bevy side: asset sources, the composed root sheet on every screen root, root classes and the
//! `input` attribute, per-sheet error attribution, recomposition and hot reload.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use bevy_app::{App, Plugin, PostUpdate, Startup, Update};
use bevy_asset::io::memory::{Dir, MemoryAssetReader};
use bevy_asset::io::{AssetSourceBuilder, AssetSourceId};
use bevy_asset::{
    AssetApp, AssetEvent, AssetLoadFailedEvent, AssetServer, Assets, Handle, LoadedFolder,
};
use bevy_ecs::prelude::*;
use bevy_flair::FlairPlugin;
use bevy_flair::parser::{CssStyleLoaderErrorMode, CssStyleLoaderSetting};
use bevy_flair::style::components::{AttributeList, ClassList, Styled};
use bevy_flair::style::{FlairStylePlugin, StyleSheet, StyleSystems};
use bevy_log::warn;
use bevy_picking::hover::Hovered;
use bevy_ui_widgets::Button;
use sf_ui::records::FRAMES_IN_PATH;
use sf_ui_bevy::{
    Device, FallbackFontPlugin, FallbackFonts, HudPlaceSystems, InputMode, ReaderTailSystems, UiRegistryRes, UiScreenRoot, UiSettings,
    UiStyleRoot, UiTextSizeSystems,
};

use crate::compose::{ComposedSheet, Composition, LayerKind, asset_url};
use crate::rest;

/// Asset source of the generated root sheet (in memory).
pub const ROOT_SOURCE: &str = "sf_ui";
/// Path of the generated root sheet in [`ROOT_SOURCE`].
pub const ROOT_SHEET: &str = "root.css";
/// Named asset source the root sheet imports content from: the app registers its content
/// (normally the VFS) under this name too, because a path can't name Bevy's default source.
pub const CONTENT_SOURCE: &str = "sf_ui_content";
/// Theme variant imported after the theme sheet while [`UiSettings::high_contrast`] is on.
pub const HIGH_CONTRAST_VARIANT: &str = "high_contrast";

/// Folder of the fonts asked for signs a theme's font lacks, in [`CONTENT_SOURCE`]: every font file in it, in order of
/// name. The framework ships one that covers most alphabets; a mod or a game adds another by adding a file. Fonts only:
/// Bevy gives up a folder that holds a file no loader reads (`bevy_asset` 0.20 `load_folder_internal`), so licences sit one up.
pub const FALLBACK_FONT_DIR: &str = "framework/ui/fonts/fallback";

/// Registers the two asset sources. Add it **before** `AssetPlugin` (`DefaultPlugins`), with
/// the same kind of source the app uses for content (`sf_vfs::bevy::shared_asset_source` in a
/// game, `AssetSourceBuilder::platform_default("assets", None)` in an example).
pub struct UiCssSourcePlugin {
    content: Mutex<Option<AssetSourceBuilder>>,
}

impl UiCssSourcePlugin {
    pub fn new(content: AssetSourceBuilder) -> Self {
        Self {
            content: Mutex::new(Some(content)),
        }
    }
}

/// The in-memory directory holding the generated root sheet.
#[derive(Resource, Clone)]
pub struct UiCssRootDir(pub Dir);

impl Plugin for UiCssSourcePlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.world().contains_resource::<AssetServer>(),
            "UiCssSourcePlugin must be added before AssetPlugin (DefaultPlugins)"
        );
        let Some(content) = self
            .content
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        let dir = Dir::new(Path::new("").to_path_buf());
        let reader_dir = dir.clone();
        app.register_asset_source(CONTENT_SOURCE, content)
            .register_asset_source(
                AssetSourceId::from(ROOT_SOURCE),
                AssetSourceBuilder::new(move || {
                    Box::new(MemoryAssetReader {
                        root: reader_dir.clone(),
                    })
                }),
            )
            .insert_resource(UiCssRootDir(dir));
    }
}

/// Styling for `sf_ui_bevy` screens (after `DefaultPlugins` and `SfUiPlugin`; needs
/// [`UiCssSourcePlugin`] first). Adds `bevy_flair`'s `FlairPlugin` unless present.
pub struct UiCssPlugin;

impl Plugin for UiCssPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            app.world().contains_resource::<UiCssRootDir>(),
            "UiCssPlugin needs UiCssSourcePlugin, added before DefaultPlugins"
        );
        if !app.is_plugin_added::<FlairStylePlugin>() {
            app.add_plugins(FlairPlugin);
        }
        // flair's `:hover` reads picking's `Hovered`, which picking only tracks on entities that
        // have one: every button gets it, so themes can style `:hover` (`:active` reads the
        // widget's `Pressed`, `:focus` / `:focus-visible` the input focus). Err: already required.
        let _ = app.try_register_required_components::<Button, Hovered>();
        if !app.is_plugin_added::<FallbackFontPlugin>() {
            app.add_plugins(FallbackFontPlugin);
        }
        app.add_systems(Startup, load_fallback_fonts)
            .add_systems(Update, take_fallback_fonts.run_if(resource_exists::<FallbackFontFolder>));
        rest::rest_flair(app);
        // A part the player moved keeps its place whatever a sheet writes, and the unseen words of a page stay unseen.
        app.configure_sets(PostUpdate, (HudPlaceSystems, UiTextSizeSystems, ReaderTailSystems).after(StyleSystems::ApplyComputedProperties));
        app.init_resource::<UiCssSheets>()
            .init_resource::<UiCssReport>()
            .init_resource::<UiCssState>()
            .init_resource::<InputMode>()
            .init_resource::<UiSettings>()
            .init_resource::<UiRegistryRes>()
            .add_systems(
                Update,
                (
                    (compose_root, attribute_errors).chain().run_if(rest::sheets_moved),
                    (style_roots, apply_classes).run_if(rest::nodes_moved),
                )
                    .chain()
                    .in_set(UiCssSystems),
            );
    }
}

/// The styling systems (`Update`).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiCssSystems;

/// Sheets beside the active theme and preset (those come from [`UiSettings`] and the registry).
/// Paths are VFS paths in [`CONTENT_SOURCE`].
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct UiCssSheets {
    /// Framework base sheets (layer `sf`).
    pub framework: Vec<String>,
    /// `(mod id, path)` in load order: `sf_mods::LoadedProfile::stylesheets()` (see [`mods_from_profile`]).
    pub mods: Vec<(String, String)>,
    /// The player's overrides (layer `user`).
    pub user: Vec<String>,
}

/// `LoadedProfile::stylesheets()` as [`UiCssSheets::mods`].
pub fn mods_from_profile(profile: &sf_mods::LoadedProfile) -> Vec<(String, String)> {
    profile
        .stylesheets()
        .into_iter()
        .map(|(id, path)| (id.as_str().to_owned(), path.as_str().to_owned()))
        .collect()
}

/// A CSS problem in one sheet, attributed to whoever ships it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssIssue {
    pub kind: LayerKind,
    /// The owning mod (`None` for framework and user sheets).
    pub mod_id: Option<String>,
    pub path: String,
    /// flair's report (rule positions and messages), or the load error.
    pub message: String,
}

/// Current CSS issues, one entry per failing sheet; a sheet's entry goes when it loads clean.
/// For the mod manager and `sf_diag`.
#[derive(Resource, Clone, Debug, Default)]
pub struct UiCssReport {
    pub issues: Vec<CssIssue>,
    /// Bumped on every change.
    pub version: u64,
}

impl UiCssReport {
    pub fn for_mod<'a>(&'a self, mod_id: &'a str) -> impl Iterator<Item = &'a CssIssue> + 'a {
        self.issues
            .iter()
            .filter(move |i| i.mod_id.as_deref() == Some(mod_id))
    }
}

/// Class every `bevy_ui_widgets::Button` gets on top of its own `UiClass`, so a theme styles all
/// buttons with one rule set (`.sf-button`, `:hover`, `:active`, `:focus-visible`) and a screen's
/// part class only for what differs.
pub const BUTTON_CLASS: &str = "sf-button";

/// Classes for a styled node (`.class` selectors), space separated. `sf_ui_css` owns flair's
/// class list; screen roots also get the managed root classes.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct UiClass(pub String);

impl UiClass {
    pub fn new(classes: impl Into<String>) -> Self {
        Self(classes.into())
    }
}

/// Composer state: the current composition, the root handle and one probe handle per sheet.
#[derive(Resource, Default)]
pub struct UiCssState {
    composed: Option<ComposedSheet>,
    root: Option<Handle<StyleSheet>>,
    /// Each source sheet loaded on its own with `ReturnError`, so a broken sheet fails with its
    /// own path (the root imports it leniently and keeps its valid rules).
    probes: Vec<(String, Handle<StyleSheet>)>,
    root_classes: Vec<String>,
    /// Root classes changed since `apply_classes` last ran.
    roots_dirty: bool,
    /// Root classes changed with the sheet: they go on once it is reloaded. A rule that stops matching before that leaves its
    /// values on the nodes (flair resets them on a reload, from what still matches).
    roots_wait: bool,
    input: &'static str,
}

impl UiCssState {
    /// The root sheet handle (after the first update).
    pub fn root(&self) -> Option<&Handle<StyleSheet>> {
        self.root.as_ref()
    }

    pub fn composed(&self) -> Option<&ComposedSheet> {
        self.composed.as_ref()
    }

    /// The roots lack the classes or the `input` attribute they should have.
    pub(crate) fn roots_stale(&self, mode: InputMode) -> bool {
        self.roots_dirty || self.input != input_value(mode)
    }

    /// Classes every screen root carries: preset, theme, accessibility flags.
    pub fn root_classes(&self) -> &[String] {
        &self.root_classes
    }
}

fn composition(
    sheets: &UiCssSheets,
    settings: &UiSettings,
    registry: &UiRegistryRes,
) -> (Composition, Vec<String>) {
    let mut c = Composition::new();
    let mut classes = Vec::new();
    for path in &sheets.framework {
        c.framework(path.clone());
    }
    if let Some(preset) = registry.0.preset(settings.preset.as_str()) {
        if let Some(path) = &preset.def.stylesheet {
            c.preset(Some(preset.owner.as_str()), path.clone());
        }
        classes.push(preset.def.root_class.clone());
    } else {
        classes.push(format!("preset-{}", settings.preset.as_str()));
    }
    // The themes it is based on first, then itself; the high contrast sheets after all of them.
    let chain = registry.0.theme_chain(settings.theme.as_str());
    for theme in &chain {
        c.theme(Some(theme.owner.as_str()), theme.def.stylesheet.clone());
        for path in &theme.def.sheets {
            if !path.contains(FRAMES_IN_PATH) {
                c.theme(Some(theme.owner.as_str()), path.clone());
            } else if !settings.frames.is_empty() {
                c.theme(Some(theme.owner.as_str()), path.replace(FRAMES_IN_PATH, &settings.frames));
            }
        }
    }
    if settings.high_contrast {
        for theme in &chain {
            if let Some(path) = theme.def.variants.get(HIGH_CONTRAST_VARIANT) {
                c.theme(Some(theme.owner.as_str()), path.clone());
            }
        }
    }
    classes.push(format!("theme-{}", settings.theme.as_str()));
    if settings.high_contrast {
        classes.push("high-contrast".into());
    }
    if settings.reduce_motion {
        classes.push("reduce-motion".into());
    }
    for (id, path) in &sheets.mods {
        c.mod_sheet(id.clone(), path.clone());
    }
    for path in &sheets.user {
        c.user(path.clone());
    }
    (c, classes)
}

fn load_strict(server: &AssetServer, path: &str) -> Handle<StyleSheet> {
    server
        .load_builder()
        .with_settings(|s: &mut CssStyleLoaderSetting| {
            s.error_mode = CssStyleLoaderErrorMode::ReturnError;
        })
        .load(asset_url(CONTENT_SOURCE, path))
}

/// Rebuilds the root sheet when its inputs change; the asset server reloads it and flair
/// restyles every subtree that uses it (live theme, preset and mod-set swaps).
pub(crate) fn compose_root(
    sheets: Res<UiCssSheets>,
    settings: Res<UiSettings>,
    registry: Res<UiRegistryRes>,
    dir: Res<UiCssRootDir>,
    server: Res<AssetServer>,
    mut state: ResMut<UiCssState>,
    mut report: ResMut<UiCssReport>,
) {
    let first = state.root.is_none();
    if !first && !sheets.is_changed() && !settings.is_changed() && !registry.is_changed() {
        return;
    }
    let (composition, classes) = composition(&sheets, &settings, &registry);
    let composed = composition.compose(CONTENT_SOURCE);
    let same = state.composed.as_ref().is_some_and(|c| c.css == composed.css);
    if state.root_classes != classes {
        state.root_classes = classes;
        if first || same && !state.roots_wait {
            state.roots_dirty = true;
        } else {
            state.roots_wait = true;
        }
    }
    if same {
        return;
    }
    dir.0
        .insert_asset_text(Path::new(ROOT_SHEET), &composed.css);
    let root_path = asset_url(ROOT_SOURCE, ROOT_SHEET);
    if first {
        state.root = Some(server.load(root_path));
    } else {
        server.reload(root_path);
    }
    // Probes for the new sheet set; issues of sheets that left the composition go.
    let keep: Vec<(String, Handle<StyleSheet>)> = std::mem::take(&mut state.probes);
    state.probes = composed
        .sheets
        .iter()
        .map(|s| {
            let handle = keep
                .iter()
                .find(|(p, _)| *p == s.path)
                .map_or_else(|| load_strict(&server, &s.path), |(_, h)| h.clone());
            (s.path.clone(), handle)
        })
        .collect();
    let before = report.issues.len();
    report.issues.retain(|i| composed.sheet(&i.path).is_some());
    if report.issues.len() != before {
        report.version += 1;
    }
    state.composed = Some(composed);
}

/// The folder being loaded ([`FALLBACK_FONT_DIR`]).
#[derive(Resource)]
pub(crate) struct FallbackFontFolder(Handle<LoadedFolder>);

fn load_fallback_fonts(mut commands: Commands, server: Res<AssetServer>) {
    let folder = server.load_folder(asset_url(CONTENT_SOURCE, FALLBACK_FONT_DIR));
    commands.insert_resource(FallbackFontFolder(folder));
}

/// The folder's fonts become the [`FallbackFonts`], after those the game set itself. A folder that failed is not asked again.
pub(crate) fn take_fallback_fonts(
    folder: Res<FallbackFontFolder>,
    folders: Res<Assets<LoadedFolder>>,
    server: Res<AssetServer>,
    mut fonts: ResMut<FallbackFonts>,
    mut commands: Commands,
) {
    let Some(loaded) = folders.get(&folder.0) else {
        if server.load_state(&folder.0).is_failed() {
            commands.remove_resource::<FallbackFontFolder>();
        }
        return;
    };
    let mut found: Vec<_> = loaded
        .handles
        .iter()
        .filter_map(|h| h.clone().try_typed().ok())
        .collect();
    found.sort_by_key(|h| server.get_path(h.id()).map(|p| p.to_string()));
    fonts.0.extend(found);
    commands.remove_resource::<FallbackFontFolder>();
}

/// Load failures of probe sheets become [`CssIssue`]s for their owners; a clean (re)load clears them.
pub(crate) fn attribute_errors(
    mut failed: MessageReader<AssetLoadFailedEvent<StyleSheet>>,
    mut events: MessageReader<AssetEvent<StyleSheet>>,
    mut state: ResMut<UiCssState>,
    mut report: ResMut<UiCssReport>,
) {
    let state = &mut *state;
    let Some(composed) = &state.composed else {
        failed.clear();
        events.clear();
        return;
    };
    for event in events.read() {
        let (AssetEvent::Added { id }
        | AssetEvent::Modified { id }
        | AssetEvent::LoadedWithDependencies { id }) = event
        else {
            continue;
        };
        // Not `LoadedWithDependencies`: flair resets the nodes on `Modified` alone, and the former may still come from the reload
        // before this one, which would swap the classes too early and leave the old theme's values.
        let applied = matches!(event, AssetEvent::Added { .. } | AssetEvent::Modified { .. });
        if applied && state.roots_wait && state.root.as_ref().is_some_and(|h| h.id() == *id) {
            state.roots_wait = false;
            state.roots_dirty = true;
        }
        if let Some((path, _)) = state.probes.iter().find(|(_, h)| h.id() == *id) {
            let before = report.issues.len();
            report.issues.retain(|i| i.path != *path);
            if report.issues.len() != before {
                report.version += 1;
            }
        }
    }
    for event in failed.read() {
        if event.path.source().as_str() != Some(CONTENT_SOURCE) {
            continue;
        }
        let path = event.path.path().to_string_lossy().replace('\\', "/");
        let Some(sheet) = composed.sheet(&path) else {
            continue;
        };
        let message = event.error.to_string();
        warn!(
            "CSS errors in {} ({path}, layer {}):\n{message}",
            sheet.mod_id.as_deref().map_or_else(
                || format!("{:?} sheet", sheet.kind),
                |m| format!("mod `{m}`")
            ),
            sheet.layer
        );
        report.issues.retain(|i| i.path != path);
        report.issues.push(CssIssue {
            kind: sheet.kind,
            mod_id: sheet.mod_id.clone(),
            path,
            message,
        });
        report.version += 1;
    }
}

/// Every screen root gets the composed root sheet; its subtree inherits it. An overlay root
/// ([`UiStyleRoot`]) may exist before the sheet does (spawned at startup): it gets the sheet
/// whenever it lacks the current one.
#[allow(clippy::type_complexity)]
pub(crate) fn style_roots(
    state: Res<UiCssState>,
    mut roots: Query<&mut Styled, Added<UiScreenRoot>>,
    mut overlays: Query<&mut Styled, (With<UiStyleRoot>, Without<UiScreenRoot>)>,
) {
    let Some(root) = &state.root else { return };
    for mut styled in &mut roots {
        *styled = Styled::new(root.clone());
    }
    for mut styled in &mut overlays {
        if !matches!(&*styled, Styled::StyleSheet(h) if h == root) {
            *styled = Styled::new(root.clone());
        }
    }
}

fn input_value(mode: InputMode) -> &'static str {
    match mode.0 {
        Device::Kbm => "kbm",
        Device::Gamepad => "gamepad",
    }
}

/// `UiClass` → flair's `ClassList`; screen roots also get the root classes and `input=kbm|gamepad`
/// (focus visuals per device are CSS: `[input=gamepad] button:focus { .. }`).
#[allow(clippy::type_complexity)]
pub(crate) fn apply_classes(
    mut commands: Commands,
    mode: Res<InputMode>,
    mut state: ResMut<UiCssState>,
    changed: Query<
        (Entity, Option<&UiClass>, Has<UiScreenRoot>, Has<Button>),
        Or<(Changed<UiClass>, Added<UiScreenRoot>, Added<Button>)>,
    >,
    roots: Query<(Entity, Option<&UiClass>), With<UiScreenRoot>>,
) {
    let input = input_value(*mode);
    let roots_changed = state.roots_stale(*mode);
    if roots_changed {
        state.roots_dirty = false;
        state.input = input;
    }
    let class_list = |class: Option<&UiClass>, root: bool, button: bool| {
        let mut list = ClassList::new(class.map_or("", |c| c.0.as_str()));
        if button {
            list.add(BUTTON_CLASS);
        }
        if root {
            for c in &state.root_classes {
                list.add(c.clone());
            }
        }
        list
    };
    let mut apply = |entity: Entity, class: Option<&UiClass>, root: bool, button: bool| {
        let mut e = commands.entity(entity);
        e.insert(class_list(class, root, button));
        if root {
            let mut attributes = AttributeList::new();
            attributes.set_attribute("input", input);
            e.insert(attributes);
        }
    };
    if roots_changed {
        for (entity, class) in &roots {
            apply(entity, class, true, false);
        }
    }
    for (entity, class, root, button) in &changed {
        if !(root && roots_changed) {
            apply(entity, class, root, button);
        }
    }
}
