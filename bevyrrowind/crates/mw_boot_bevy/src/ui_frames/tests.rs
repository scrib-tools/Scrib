use super::*;

use mw_bake::ui_frames::encode_png;

fn solid(width: u32, height: u32, shade: u8) -> Rgba8 {
    Rgba8 { width, height, rgba: [shade, 0, 0, 255].repeat(width as usize * height as usize) }
}

/// Fake pieces for `prefix` (as PNG, the way an HD pack ships them): corners `t`x`t`, edges
/// `len` long, sides 16 tall.
fn add_set(mem: &mut MemSource, prefix: &str, t: u32, len: u32) {
    let sizes = [(t, t), (len, t), (t, t), (t, 16), (t, 16), (t, t), (len, t), (t, t)];
    for (i, (suffix, (w, h))) in PIECE_SUFFIXES.iter().zip(sizes).enumerate() {
        let png = encode_png(&solid(w, h, u8::try_from(i + 1).unwrap())).unwrap();
        mem.insert(&format!("textures/{prefix}{suffix}.png"), png).unwrap();
    }
}

/// Every frame but the thin border (missing), the head block with its middle.
fn vfs() -> Vfs {
    Vfs::builder().mount(vfs_source()).build()
}

fn vfs_source() -> MemSource {
    let mut mem = MemSource::new("test");
    add_set(&mut mem, "menu_thick_border", 4, 512);
    add_set(&mut mem, "menu_button_frame", 4, 128);
    add_set(&mut mem, "menu_head_block", 2, 256);
    mem.insert("textures/menu_head_block_middle.png", encode_png(&solid(256, 16, 9)).unwrap()).unwrap();
    mem
}

fn read(vfs: &Vfs, path: &str) -> Vec<u8> {
    vfs.read(&VfsPath::new(path).unwrap()).unwrap()
}

#[test]
fn ui_frames_layer_serves_packed_images() {
    let vfs = mount(vfs(), &[]);
    for (name, w, h) in [("thick_border", 544, 96), ("button_frame", 288, 64), ("head_block", 272, 80)] {
        let path = format!("ui/themes/morrowind/frames/{name}.png");
        let img = decode_rgba(&path, &read(&vfs, &path)).unwrap();
        assert_eq!((img.width, img.height), (w, h), "{name}");
    }
    let head = decode_rgba("x.png", &read(&vfs, "ui/themes/morrowind/frames/head_block.png")).unwrap();
    let px = |x: u32, y: u32| head.rgba[((y * head.width + x) * 4) as usize];
    assert_eq!([px(0, 0), px(100, 0), px(271, 79), px(100, 40)], [1, 2, 8, 9], "corner, edge, corner, middle");
}

#[test]
fn ui_frames_css_has_one_class_per_frame() {
    let (_, report) = source(&vfs(), &[]);
    let packed: Vec<_> = report.packed.iter().map(|(n, i)| (*n, [i.top, i.right, i.bottom, i.left])).collect();
    assert_eq!(packed, [("thick_border", [16; 4]), ("button_frame", [16; 4]), ("head_block", [8; 4])]);
    let css = String::from_utf8(read(&mount(vfs(), &[]), FRAMES_CSS)).unwrap();
    assert!(css.contains(
        ".mw-frame-thick, .sf-window, #sf-message-box-panel {\n    background-image: url(\"sf_ui_content://ui/themes/morrowind/frames/thick_border.png\");\n    \
         -bevy-image-mode: sliced(16px 16px 16px 16px stretch tile(0.375) 0.375);\n    -bevy-image-visual-box: border-box;\n}\n"
    ));
    assert!(css.contains(".mw-frame-button, .sf-framed, #sf-message-box-button {\n    background-image: url(\"sf_ui_content://ui/themes/morrowind/frames/button_frame.png\");"));
    assert!(css.contains("-bevy-image-mode: sliced(16px 16px 16px 16px stretch tile(0.375) 0.375);"));
    assert!(css.contains(".mw-frame-head {\n    background-image: url(\"sf_ui_content://ui/themes/morrowind/frames/head_block.png\");"));
    assert!(css.contains("-bevy-image-mode: sliced(8px 8px 8px 8px tile(0.375) tile(0.375) 0.375);"));
    assert_eq!(css.matches(".mw-frame-").count(), 3);
    // The thin frame (and so `.sf-box`) is skipped in this VFS: no rule names it.
    assert!(!css.contains(".sf-box"));
}

#[test]
fn ui_frames_missing_set_is_skipped() {
    let (layer, report) = source(&vfs(), &[]);
    assert_eq!(report.skipped.iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["thin_border", "key_border"]);
    assert_eq!(report.skipped[0].1, "no textures/menu_thin_border_top_left_corner.dds");
    let vfs = Vfs::builder().mount(layer).build();
    assert!(!vfs.contains(&VfsPath::new("ui/themes/morrowind/frames/thin_border.png").unwrap()));
    assert!(!String::from_utf8(read(&vfs, FRAMES_CSS)).unwrap().contains("mw-frame-thin"));
}

/// A made-up menu pack at four times the size: the same frame on the screen, drawn from its own finer pixels.
#[test]
fn ui_frames_a_pack_of_four_times_the_size_draws_the_same_frame() {
    let mut mem = MemSource::new("pack");
    add_set(&mut mem, "menu_thick_border", 16, 2048);
    let (layer, report) = source(&Vfs::builder().mount(mem).build(), &[]);
    assert_eq!(report.packed[0].1.top, 16);
    let css = String::from_utf8(read(&Vfs::builder().mount(layer).build(), FRAMES_CSS)).unwrap();
    assert!(css.contains("sliced(16px 16px 16px 16px stretch tile(0.375) 0.375)"), "{css}");
}

/// Bevy draws a corner at `min(part / image, scale)` of its size: at full size on the smallest part of each frame.
#[test]
fn ui_frames_are_not_thinned_on_small_parts() {
    // The interface's pixels: a question's box, a tooltip of one line, a framed button, a key's cap.
    let smallest = [("thick_border", [240.0, 110.0]), ("thin_border", [102.0, 30.0]), ("button_frame", [136.0, 24.0]), ("key_border", [18.0, 18.0])];
    for (name, part) in smallest {
        let set = FRAME_SETS.iter().find(|s| s.name == name).unwrap();
        for (px, room) in set.longest.into_iter().zip(part) {
            let image = f64::from(px + 2 * set.thick);
            assert!(image * f64::from(ART_PX) <= room, "{name}: {image} px of art on {room}");
        }
    }
}

/// The golden sheet has a rule only for a frame that was packed, and there the thin line goes.
#[test]
fn ui_frames_golden_takes_the_line_only_where_a_frame_is() {
    let own = [Pieces { id: "own".into(), folder: "textures".into(), strip: false }];
    let sheet = |vfs: Vfs| String::from_utf8(read(&mount(vfs, &own), "ui/themes/golden/frames/own.css")).unwrap();
    let css = sheet(vfs());
    assert!(css.contains(".sf-window, #sf-message-box-panel {") && css.contains(".sf-framed, #sf-message-box-button {"), "{css}");
    assert_eq!(css.matches("outline-width: 0px;").count(), 2, "{css}");
    assert!(!css.contains(".sf-carry-key") && !css.contains(".sf-tip"), "no thin frame in the data: {css}");
    assert!(!sheet(Vfs::builder().build()).contains('{'));
}

/// A made-up set at four times the size, two pieces missing: they come from the game's own, as thick as the rest. A frame it has nothing of is the
/// game's, one the game lacks too is left out, and its strip has the ink that reads on it.
#[test]
fn ui_frames_a_set_borrows_what_it_lacks() {
    let mut mem = MemSource::new("a mod");
    for (i, (suffix, (w, h))) in PIECE_SUFFIXES.iter().zip([(16, 16), (256, 16), (16, 16), (16, 64), (16, 64), (16, 16), (256, 16), (16, 16)]).enumerate() {
        if !["_top", "_right"].contains(suffix) {
            mem.insert(&format!("driftwood/menu_thick_border{suffix}.png"), encode_png(&solid(w, h, u8::try_from(101 + i).unwrap())).unwrap()).unwrap();
        }
        let (w, h) = (w.min(64) / 8, h / 8);
        mem.insert(&format!("driftwood/menu_head_block{suffix}.png"), encode_png(&solid(w.max(2), h.max(2), 250)).unwrap()).unwrap();
    }
    let vfs = Vfs::builder().mount(vfs_source()).mount(mem).build();
    let set = |id: &str, strip| Pieces { id: id.into(), folder: "driftwood".into(), strip };
    let (layer, report) = source(&vfs, &[set("plain", false), set("striped", true)]);
    let vfs = Vfs::builder().mount(layer).build();
    let img = decode_rgba("x.png", &read(&vfs, "ui/themes/golden/frames/plain/thick_border.png")).unwrap();
    assert_eq!((img.width, img.height), (128 * 4 + 32, 64 * 4 + 32));
    let px = |x: u32, y: u32| img.rgba[((y * img.width + x) * 4) as usize];
    assert_eq!([px(0, 0), px(300, 15), px(0, 100), px(img.width - 1, 100), px(300, img.height - 1)], [101, 2, 104, 5, 107], "own corner, borrowed top, own left, borrowed right, own bottom");
    let css = |id: &str| String::from_utf8(read(&vfs, &format!("ui/themes/golden/frames/{id}.css"))).unwrap();
    assert!(css("plain").contains("frames/plain/thick_border.png") && css("plain").contains("frames/plain/button_frame.png"), "{}", css("plain"));
    assert!(!css("plain").contains("thin_border") && !css("plain").contains("head_block"), "{}", css("plain"));
    assert!(report.borrowed.iter().any(|(s, f, why)| s == "plain" && *f == "button_frame" && why == "none of its pieces"), "{:?}", report.borrowed);
    // The block's middle is the game's, black; the set's edges are bright and thin.
    assert!(css("striped").contains("--gold-strip-ink: var(--gold-over);") && css("striped").contains(STRIP_ON), "{}", css("striped"));
}

#[test]
fn ui_frames_the_ink_reads_on_the_strip() {
    let strip = |rgba: [u8; 4]| ink_on(&Rgba8 { width: 1, height: 1, rgba: rgba.to_vec() });
    assert_eq!([strip([202, 165, 96, 255]), strip([202, 165, 96, 40]), strip([20, 16, 10, 255])], ["--gold-ink", "--gold-over", "--gold-over"]);
}

#[test]
fn ui_frames_missing_centre_skips_the_frame() {
    let mut mem = MemSource::new("test");
    add_set(&mut mem, "menu_head_block", 2, 256);
    let (_, report) = source(&Vfs::builder().mount(mem).build(), &[]);
    assert!(report.packed.is_empty());
    assert_eq!(report.skipped.iter().find(|(n, _)| *n == "head_block").unwrap().1, "no textures/menu_head_block_middle.dds");
}

#[test]
fn ui_frames_empty_vfs_still_serves_the_sheet() {
    let vfs = mount(Vfs::builder().build(), &[]);
    let css = String::from_utf8(read(&vfs, FRAMES_CSS)).unwrap();
    assert!(!css.contains(".mw-frame-"));
}

#[test]
#[ignore = "measurement: ui.frames pack time on the real install"]
fn ui_frames_real_install_timing() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        println!("no Morrowind install: skipped");
        return;
    };
    let vfs = crate::mods::mount(&install, false).unwrap();
    let started = Instant::now();
    let (_, report) = source(&vfs, &sets(&mw_mods::base_record_db()));
    println!("ui.frames: {:?} skipped {:?} in {:.1?}", report.packed, report.skipped, started.elapsed());
}
