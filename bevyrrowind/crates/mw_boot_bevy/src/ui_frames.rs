//! Morrowind's 8-piece menu frames as one image each, mounted at start as a top VFS layer
//! (`bevyrrowind/docs/specs/ui-adapter.md` "Menu art for `mw_classic`").
//!
//! Bevy's 9-slice (`TextureSlicer`) takes one image; Morrowind ships each frame as eight pieces
//! (`menu_thick_border_top`, `..._top_left_corner`, ...), which `MyGUI` composes at runtime. The
//! pieces are tiny (a few KB), so this packs them after the VFS is built ([`mw_bake::ui_frames`])
//! instead of in the bake: an HD menu pack in the VFS is picked up on the next start and nothing
//! goes stale. The layer serves `ui/themes/morrowind/frames/<frame>.png` and
//! [`FRAMES_CSS`], one class per frame (`.mw-frame-thick`, ...: `background-image` plus
//! `-bevy-image-mode: sliced(..)` with the measured insets, edges tiled), which the theme sheet
//! imports ([`crate::ui_theme`]; the builtin mod serves an empty one underneath). The theme `golden` has a sheet for each frame set
//! (`ui.frames` records, [`Pieces`]) in [`GOLDEN_DIR`], over the thin lines of the theme it is based on
//! (`bevyrrowind/docs/specs/ui-golden.md`: size, sharpness, texture packs, frame sets).

use std::sync::Arc;
use std::time::Instant;

use mw_bake::textures::{Rgba8, decode_rgba};
use mw_bake::ui_frames::{self, FramePieces, Insets, PIECE_SUFFIXES, PackedFrame};
use sf_records::RecordDb;
use sf_ui::UiRegistry;
use sf_vfs::{MemSource, Vfs, VfsPath};

/// The generated stylesheet's VFS path (imported by the theme sheet).
pub const FRAMES_CSS: &str = "ui/themes/morrowind/frames.css";
/// The frames of the theme `golden`: `<set>.css`, its last sheet, and `<set>/<frame>.png`.
pub const GOLDEN_DIR: &str = "ui/themes/golden/frames";
/// Where the game's own pieces are.
const OWN: &str = "textures";
/// The strip of the theme `golden`, which a set may draw itself: the frame, and what it stands on, as the theme's sheet names it.
const STRIP: &str = "head_block";
pub(crate) const STRIP_ON: &str = ".sf-button:not(.sf-inventory-cell):not(.sf-carry-cell):not(.sf-wear-slot):focus-visible,
.sf-main-menu.modern .sf-main-menu-entry.focused,
.sf-main-menu.modern .sf-main-menu-entry.focused:hover,
.sf-hud-prompt .sf-hud-prompt-row.highlight,
.sf-hud-prompt-row.highlight";
/// The two inks of the strip's words and the ground under it, as the theme's sheet has them.
const INKS: [(&str, [u8; 3]); 2] = [("--gold-ink", GROUND), ("--gold-over", [243, 237, 221])];
const GROUND: [u8; 3] = [10, 7, 4];
/// The interface's pixels per pixel of the original's art: 2 of the screen's at 1440p, 3 at 4K, for the interface grows with the window.
const ART_PX: f32 = 1.5; // tunables: const (whole screen pixels at 1440p and 4K)
/// Texels per pixel of the original's art in a packed image, at least: more than are drawn, so the linear sampler does not smear them.
const TEXELS: u32 = 4; // tunables: const (sharp up to 4K)
/// Where the packed images go.
const FRAMES_DIR: &str = "ui/themes/morrowind/frames";
/// Extensions an HD menu pack may ship a piece as instead of `.dds` (what `decode_rgba` reads).
const PIECE_ALTERNATES: &[&str] = &["png", "tga", "bmp"];

/// One 8-piece frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameSet {
    /// Packed image name (`<FRAMES_DIR>/<name>.png`).
    pub name: &'static str,
    /// Piece prefix under `textures/` (pieces are `<prefix><suffix>.dds`).
    pub prefix: &'static str,
    /// CSS class drawing it.
    pub class: &'static str,
    /// Further selectors the frame draws on: the framework's role classes (ui.md "Role
    /// classes") by the `OpenMW` skin per role (`MW_Window`/`MW_Dialog` thick, `MW_Box` thin,
    /// `MW_Button`), and parts that carry no class (the message box, styled by `#name`).
    pub roles: &'static [&'static str],
    /// Selectors the frame draws on in the theme `golden` only.
    pub golden: &'static [&'static str],
    /// How thick the original's pieces are, in pixels; a texture pack's are a multiple of it.
    pub thick: u32,
    /// The longest the top and the side pieces get, in the original's pixels. Bevy thins a frame on a part smaller than its image, so
    /// with both corners and times [`ART_PX`] this is less than the smallest part the frame stands on.
    pub longest: [u32; 2],
    /// Centre piece, tiled like `MyGUI`'s `TileRect` fill; transparent without one.
    pub center: Option<&'static str>,
}

/// One frame set: where its pieces are.
#[derive(Clone, Debug)]
pub struct Pieces {
    /// Its record's id.
    pub id: String,
    /// Its folder. A piece that is not there is the game's own.
    pub folder: String,
    /// Whether it draws the strip.
    pub strip: bool,
}

/// The frame sets of `db`.
pub fn sets(db: &RecordDb) -> Vec<Pieces> {
    let (looks, _) = UiRegistry::build(db);
    let set = |d: &sf_ui::Def<String, sf_ui::records::FramesDef>| Pieces { id: d.id.clone(), folder: d.def.folder.trim_end_matches('/').to_owned(), strip: d.def.strip };
    looks.frame_sets().map(set).collect()
}

/// Morrowind's frames (`OpenMW` `openmw_box.skin.xml`, `openmw_button.skin.xml`, `openmw_windows.skin.xml`).
pub const FRAME_SETS: [FrameSet; 5] = [
    FrameSet {
        name: "thick_border",
        prefix: "menu_thick_border",
        class: "mw-frame-thick",
        roles: &[".sf-window", "#sf-message-box-panel"],
        golden: &[],
        thick: 4,
        longest: [128, 64],
        center: None,
    },
    FrameSet {
        name: "thin_border",
        prefix: "menu_thin_border",
        class: "mw-frame-thin",
        roles: &[".sf-box"],
        golden: &[".sf-tip", ".sf-inventory-split"],
        thick: 2,
        longest: [64, 16],
        center: None,
    },
    FrameSet {
        name: "button_frame",
        prefix: "menu_button_frame",
        class: "mw-frame-button",
        roles: &[".sf-framed", "#sf-message-box-button"],
        golden: &[],
        thick: 4,
        longest: [64, 8],
        center: None,
    },
    FrameSet {
        name: "head_block",
        prefix: "menu_head_block",
        class: "mw-frame-head",
        roles: &[],
        golden: &[],
        thick: 2,
        longest: [64, 16],
        center: Some("menu_head_block_middle"),
    },
    // The thin frame again, short enough for a key's cap.
    FrameSet {
        name: "key_border",
        prefix: "menu_thin_border",
        class: "mw-frame-key",
        roles: &[],
        golden: &[".sf-carry-key"],
        thick: 2,
        longest: [8, 8],
        center: None,
    },
];

/// What [`source`] packed.
#[derive(Debug, Default)]
pub struct Report {
    /// Packed frames of the game's own pieces, and their insets.
    pub packed: Vec<(&'static str, Insets)>,
    /// Skipped frames and why.
    pub skipped: Vec<(&'static str, String)>,
    /// What is not of a set's own pieces: the set, the frame, why.
    pub borrowed: Vec<(String, &'static str, String)>,
}

/// `vfs` with the packed frames of the game and of `sets` on top; prints one `ui.frames:` line (and one per skipped frame).
pub fn mount(vfs: Vfs, sets: &[Pieces]) -> Vfs {
    let started = Instant::now();
    let (layer, report) = source(&vfs, sets);
    for (name, why) in &report.skipped {
        println!("ui.frames: {name} skipped ({why})");
    }
    for (set, name, why) in &report.borrowed {
        println!("ui.frames: set {set}: {name}: {why}");
    }
    let names: Vec<&str> = report.packed.iter().map(|(n, _)| *n).collect();
    println!("ui.frames: {} packed ({}), {} sets in {:.1?}", names.len(), names.join(", "), sets.len(), started.elapsed());
    vfs.with_top_layer(Arc::new(layer))
}

/// The layer: one PNG per frame whose pieces are all there, [`FRAMES_CSS`] with their classes, and the same for each of `sets`.
pub fn source(vfs: &Vfs, sets: &[Pieces]) -> (MemSource, Report) {
    let mut layer = MemSource::new("generated:ui_frames");
    let mut report = Report::default();
    let mut css = String::from(HEAD);
    for set in FRAME_SETS {
        let packed = pack_set(vfs, &set, OWN).and_then(|p| {
            let path = format!("{FRAMES_DIR}/{}.png", set.name);
            layer.insert(&path, ui_frames::encode_png(&p.image)?).map_err(|e| e.to_string())?;
            Ok((path, p.insets))
        });
        match packed {
            Ok((path, insets)) => {
                css.push_str(&css_rule(&set, &path, insets));
                report.packed.push((set.name, insets));
            }
            Err(why) => report.skipped.push((set.name, why)),
        }
    }
    layer.insert(FRAMES_CSS, css).expect("constant path is valid");
    for pieces in sets {
        let sheet = golden_sheet(vfs, pieces, &mut layer, &mut report);
        if let Err(e) = layer.insert(&format!("{GOLDEN_DIR}/{}.css", pieces.id), sheet) {
            report.borrowed.push((pieces.id.clone(), "all", e.to_string()));
        }
    }
    (layer, report)
}

/// The first line of a sheet made here.
const HEAD: &str = "/* Generated at start from the menu frame pieces (mw_boot_bevy::ui_frames). */\n";

/// The sheet of the theme `golden` for one frame set, its pictures into `layer`. A frame the set's pieces do not make is the game's own.
fn golden_sheet(vfs: &Vfs, pieces: &Pieces, layer: &mut MemSource, report: &mut Report) -> String {
    let mut css = String::from(HEAD);
    for set in FRAME_SETS {
        let strip = pieces.strip && set.name == STRIP;
        if !strip && set.roles.is_empty() && set.golden.is_empty() {
            continue;
        }
        let packed = pack_set(vfs, &set, &pieces.folder).or_else(|why| {
            report.borrowed.push((pieces.id.clone(), set.name, why.clone()));
            // The game's own block is for a title, too dark for a strip: plain gold stays.
            if strip || pieces.folder == OWN { Err(why) } else { pack_set(vfs, &set, OWN) }
        });
        let Ok(PackedFrame { image, insets }) = packed else { continue };
        let path = format!("{GOLDEN_DIR}/{}/{}.png", pieces.id, set.name);
        let put = ui_frames::encode_png(&image).and_then(|png| layer.insert(&path, png).map_err(|e| e.to_string()));
        match put {
            Ok(()) if strip => css.push_str(&strip_rule(&set, &path, insets, &image)),
            Ok(()) => css.push_str(&golden_rule(&set, &path, insets)),
            Err(why) => report.borrowed.push((pieces.id.clone(), set.name, why)),
        }
    }
    css
}

/// The set's own strip in place of plain gold, and the ink that reads on it.
fn strip_rule(set: &FrameSet, path: &str, insets: Insets, image: &Rgba8) -> String {
    // Clear, over the plain strip and the marks of a chosen row; four stops as those have.
    let clear = "    -bevy-background-gradient: linear-gradient(to right, transparent 0px, transparent 3px, transparent 3px, transparent 100%);\n";
    format!(":root {{\n    --gold-strip-ink: var({});\n}}\n{}", ink_on(image), rule(set, &[STRIP_ON], path, insets, clear))
}

/// The one of [`INKS`] with the higher contrast (WCAG 2) to the mean colour of `image` over the ground.
fn ink_on(image: &Rgba8) -> &'static str {
    let light = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let luminance = |[r, g, b]: [u8; 3]| 0.2126 * light(r) + 0.7152 * light(g) + 0.0722 * light(b);
    let ground = luminance(GROUND);
    let (mut sum, mut count) = (0.0, 0.0);
    for [r, g, b, a] in image.rgba.as_chunks::<4>().0 {
        let alpha = f64::from(*a) / 255.0;
        sum += luminance([*r, *g, *b]) * alpha + ground * (1.0 - alpha);
        count += 1.0;
    }
    let strip = sum / f64::max(count, 1.0);
    let contrast = |ink: [u8; 3]| {
        let ink = luminance(ink);
        (ink.max(strip) + 0.05) / (ink.min(strip) + 0.05)
    };
    let [dark, pale] = INKS;
    if contrast(dark.1) >= contrast(pale.1) { dark.0 } else { pale.0 }
}

/// The rule for one packed frame (its class, then its role selectors): the image over the border box, 9-sliced at `insets`,
/// edges tiled, the centre tiled (or stretched when transparent), a pixel of the original's art [`ART_PX`] large.
pub fn css_rule(set: &FrameSet, path: &str, insets: Insets) -> String {
    let class = format!(".{}", set.class);
    let on: Vec<&str> = std::iter::once(class.as_str()).chain(set.roles.iter().copied()).collect();
    rule(set, &on, path, insets, "")
}

/// The same for the theme `golden`: also on its own parts, and the thin line the frame stands in for is gone. Empty for a frame on no part.
pub fn golden_rule(set: &FrameSet, path: &str, insets: Insets) -> String {
    let on: Vec<&str> = set.roles.iter().chain(set.golden).copied().collect();
    if on.is_empty() { String::new() } else { rule(set, &on, path, insets, "    outline-width: 0px;\n") }
}

fn rule(set: &FrameSet, on: &[&str], path: &str, insets: Insets, more: &str) -> String {
    let Insets { top, right, bottom, left } = insets;
    #[expect(clippy::cast_precision_loss, reason = "a frame is a few pixels thick")]
    let scale = ART_PX * set.thick as f32 / top as f32;
    let center = if set.center.is_some() { format!("tile({scale:?})") } else { "stretch".to_owned() };
    format!(
        "{} {{\n    background-image: url(\"sf_ui_content://{path}\");\n    \
         -bevy-image-mode: sliced({top}px {right}px {bottom}px {left}px {center} tile({scale:?}) {scale:?});\n    \
         -bevy-image-visual-box: border-box;\n{more}}}\n",
        on.join(", ")
    )
}

/// The frame from the pieces in `folder`; one that is missing there is the game's own, brought to the thickness of the others.
fn pack_set(vfs: &Vfs, set: &FrameSet, folder: &str) -> Result<PackedFrame, String> {
    let mut borrowed = 0;
    let mut piece = |name: &str| {
        let own = read_piece(vfs, folder, name);
        if own.is_ok() || folder == OWN {
            return own;
        }
        borrowed += 1;
        read_piece(vfs, OWN, name)
    };
    let mut pieces = Vec::with_capacity(8);
    for suffix in PIECE_SUFFIXES {
        pieces.push(piece(&format!("{}{suffix}", set.prefix))?);
    }
    let mut center = set.center.map(&mut piece).transpose()?;
    if borrowed == 8 + u32::from(set.center.is_some()) {
        return Err("none of its pieces".to_owned());
    }
    let mut pieces: [Rgba8; 8] = pieces.try_into().expect("eight suffixes");
    // How much finer than the original's the art is (a texture pack), from the top edge; of pieces from two places the finest counts.
    let mut finer = (pieces[1].height / set.thick).max(1);
    if borrowed > 0 {
        finer = pieces.iter().map(|p| p.width.min(p.height) / set.thick).max().unwrap_or(1).max(1);
        center = center.map(|c| alike_center(&c, &pieces, set, finer));
        for (piece, suffix) in pieces.iter_mut().zip(PIECE_SUFFIXES) {
            *piece = alike(piece, suffix, set, finer);
        }
    }
    let [width, height] = set.longest.map(|px| px * finer);
    let by = TEXELS.div_ceil(finer);
    for piece in pieces.iter_mut().chain(&mut center) {
        *piece = ui_frames::enlarged(&ui_frames::shortened(piece, width, height), by);
    }
    ui_frames::pack(&FramePieces::from_array(pieces, center))
}

/// `piece` at `finer` times the original's thickness; an edge also at the longest the frame takes.
fn alike(piece: &Rgba8, suffix: &str, set: &FrameSet, finer: u32) -> Rgba8 {
    let thick = set.thick * finer;
    let along = |length: u32, across: u32| (length * thick / across.max(1)).max(1);
    let [width, height] = set.longest.map(|px| px * finer);
    match suffix {
        "_top" | "_bottom" => lengthened(&ui_frames::stretched(piece, along(piece.width, piece.height), thick), width, thick),
        "_left" | "_right" => lengthened(&ui_frames::stretched(piece, thick, along(piece.height, piece.width)), thick, height),
        _ => ui_frames::stretched(piece, thick, thick),
    }
}

/// The fill as [`alike`]: a fill is as long as the top edge of its own folder's art, so of the original's it is as fine as its height says.
fn alike_center(center: &Rgba8, pieces: &[Rgba8; 8], set: &FrameSet, finer: u32) -> Rgba8 {
    let [width, height] = set.longest.map(|px| px * finer);
    // The edge whose length is the fill's height came with it; else the fill is taken as it is.
    let side = pieces[3..5].iter().find(|p| p.height == center.height);
    let own = side.map_or(finer, |p| (p.width / set.thick).max(1));
    let large = ui_frames::stretched(center, (center.width * finer / own).max(1), (center.height * finer / own).max(1));
    lengthened(&large, width, height)
}

/// `img` cut without a seam or repeated to exactly `width` x `height`.
fn lengthened(img: &Rgba8, width: u32, height: u32) -> Rgba8 {
    ui_frames::repeated(&ui_frames::shortened(img, width, height), width, height)
}

fn read_piece(vfs: &Vfs, folder: &str, name: &str) -> Result<Rgba8, String> {
    let dds = VfsPath::new(&format!("{folder}/{name}.dds")).map_err(|e| e.to_string())?;
    let (path, _) = vfs.resolve_preferring(&dds, PIECE_ALTERNATES).ok_or_else(|| format!("no {dds}"))?;
    let bytes = vfs.read(&path).map_err(|e| format!("{path}: {e}"))?;
    decode_rgba(path.as_str(), &bytes).map_err(|e| format!("{path}: {e}"))
}

#[cfg(test)]
mod tests;
