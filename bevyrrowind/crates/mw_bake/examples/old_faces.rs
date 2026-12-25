//! Finds the ready-made human's face for every head of the installed game (superfargoth `docs/specs/human-faces.md`):
//!
//! `cargo run --release -p mw_bake --example old_faces -- target/human/gnm_body.sfhuman [part of a head's id]`
//!
//! Writes into `faces/` beside the model: `<head>.face.ron`, `page.html` with old and new side by side, and for a detector or for marking by
//! hand `<head>.<view>.png`. A `<head>.points.ron` found there (`sf_human::faces::Marks`) is used, and so is a
//! `<head>.fitted.obj`, the same head as Google's own fitter found it (`superfargoth/tools/fit_heads.py`): then the shape is its, and only size and
//! colours come from the old head. Without a model: an error, nothing is made up.

use std::path::Path;
use std::sync::Arc;
use std::{env, fs, thread};

use image::{ImageFormat, RgbImage};
use mw_actors::MwActors;
use mw_bake::textures::{TEXTURE_ALTERNATES, decode_rgba};
use mw_install::MorrowindInstall;
use sf_anim::Skeleton;
use sf_character::{CharacterSource, CharacterState, DecodedPart, PartKind, PartLookup, SkinSurface};
use sf_human::HumanModel;
use sf_human::faces::{FittedHead, Fitter, Likeness, Marks, OldHead, PageRow, Picture, Shot, apply_face_records, page, register_face_kinds, rule_of, view};
use sf_human::measures::{Book, apply_default_records, register_kinds};
use sf_model::{CookSettings, Cooked, CookedSkinned, ModelImporter};
use sf_records::{RecordDb, RecordId};
use sf_vfs::{Vfs, VfsPath};
use tes3::esp::{Bodypart, BodypartId, BodypartType};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// How strong the features are in the page's columns, and how large its pictures.
const COLUMNS: [f32; 2] = [1.0, 1.4];
const PIXELS: u32 = 220;

fn main() -> Result<(), Error> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("name the human model: target/human/gnm_body.sfhuman")?;
    let only = args.next().unwrap_or_default().to_ascii_lowercase();
    let model = HumanModel::from_bytes(&fs::read(&path).map_err(|e| format!("{path}: {e}"))?)?;
    let mut records = RecordDb::new();
    register_kinds(&mut records)?;
    register_face_kinds(&mut records)?;
    let source = records.add_source("framework", &[]);
    for done in [apply_default_records(&mut records, source), apply_face_records(&mut records, source)] {
        done.map_err(|e| e.to_string())?.errors.iter().for_each(|e| println!("RECORD {e}"));
    }
    let book = Book::from_records(&records);
    let rule = rule_of(&records).ok_or("no sf.human.face_fit record")?;
    let fitter = Fitter::new(&model, &book, &rule)?;

    let (install, _) = MorrowindInstall::detect(None)?;
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder())?.vfs);
    let content = mw_records::load(&vfs, &install.game_files())?;
    let mut heads: Vec<RecordId> = content
        .db
        .iter::<Bodypart>()
        .filter(|(id, b)| b.data.part == BodypartId::Head && b.data.bodypart_type == BodypartType::Skin && id.as_str().contains(&only))
        .map(|(id, _)| id.clone())
        .collect();
    heads.sort();
    let actors = MwActors::new(Arc::new(content.db), Arc::clone(&vfs));
    // Any person's skeleton says how a head sits and where it looks.
    let state = CharacterState { worn: Some(Vec::new()), held: None, person: None };
    let recipe = actors.recipe("NPC_", &RecordId::new("fargoth"), &state)?;
    let skeleton = mw_anim::rig::skeleton(&mw_nif::load(&vfs.read(&recipe.skeleton)?)?)?;

    let out = Path::new(&path).with_file_name("faces");
    fs::create_dir_all(&out)?;
    let one = |id: &RecordId| -> Result<(String, OldHead, Likeness), Error> {
        let old = old_head(&actors, &vfs, &skeleton, id)?;
        // An id may hold what no file name may.
        let name: String = id.as_str().chars().map(|c| if c.is_alphanumeric() || " _-".contains(c) { c } else { '_' }).collect();
        for v in &rule.views {
            fs::write(out.join(format!("{name}.{}.png", v.name)), png(&view(&old, v, rule.pixels)))?;
        }
        let points = out.join(format!("{name}.points.ron"));
        let marks = if points.exists() { Marks::from_text(&fs::read_to_string(&points)?)? } else { Marks::default() };
        let by_google = out.join(format!("{name}.fitted.obj"));
        let found = if by_google.exists() {
            let head = FittedHead::from_obj(&fs::read_to_string(&by_google)?).map_err(|e| format!("{}: {e}", by_google.display()))?;
            fitter.follow_head(&old, &marks, &head)?
        } else {
            fitter.fit(&old, &marks)?
        };
        fs::write(out.join(format!("{name}.face.ron")), found.to_text()?)?;
        Ok((name, old, found))
    };
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let results: Vec<_> = thread::scope(|s| {
        let one = &one;
        let work: Vec<_> = heads.chunks(heads.len().div_ceil(workers).max(1)).map(|part| s.spawn(move || part.iter().map(|h| (h, one(h))).collect::<Vec<_>>())).collect();
        work.into_iter().flat_map(|w| w.join().expect("a worker ends")).collect()
    });
    let mut found = Vec::new();
    for (id, result) in results {
        match result {
            Ok(r) => {
                let how = r.2.gap.map_or_else(|| "OWN FIT".to_owned(), |g| format!("fitted head, gap {:.1} mm", g * 1000.0));
                println!("{:32} known {:.2}  off {:.1} mm  worst {:.1} mm  {how}  {}", r.0, r.2.sure, r.2.error.0 * 1000.0, r.2.error.1 * 1000.0, if r.2.fits { "" } else { "NO FIT" });
                found.push(r);
            }
            Err(e) => println!("{:32} ERROR {e}", id.as_str()),
        }
    }
    let rows: Vec<PageRow> = found.iter().map(|(name, old, found)| PageRow { name, old, found }).collect();
    fs::write(out.join("page.html"), page(&fitter, &rows, &COLUMNS, PIXELS, png))?;
    println!("{} of {} heads. Page: {}", found.len(), heads.len(), out.join("page.html").display());
    Ok(())
}

/// A head as it sits on the skeleton at rest: Y up, facing +Z.
fn old_head(actors: &MwActors, vfs: &Vfs, skeleton: &Skeleton, id: &RecordId) -> Result<OldHead, Error> {
    let part = actors.part(id).ok_or("no such body part")?;
    let model = mw_bake::NifImporter.import(part.model.as_str(), &vfs.read(&part.model)?)?;
    // One level, untouched: the old corners are what we measure.
    let cooked = sf_model::cook(&model, &CookSettings { max_lods: 1, ..CookSettings::default() })?;
    let skinned = match (&part.kind, cooked) {
        (PartKind::Rigid { joint, offset }, c) => CookedSkinned::rigid(&c, joint, *offset)?,
        (PartKind::Skinned, Cooked::Skinned(s)) => Some(s),
        _ => None,
    }
    .ok_or("the part has no surface")?;
    let joint = |n: &str| skeleton.find(n).and_then(|j| u16::try_from(j).ok());
    let surface = SkinSurface::from_cooked(&skinned, 0, Some(part), joint, &skeleton.rest_model())?;
    let decoded = DecodedPart::decode(&skinned, 0, Some(part))?;
    let uvs = decoded.submeshes.iter().flat_map(|s| s.vertices.iter().map(|v| v.uv)).collect();
    let texture = skinned.model.materials.iter().find_map(|m| m.base_color_texture.as_deref());
    let picture = texture.and_then(|t| vfs.resolve_preferring(&VfsPath::new(t).ok()?, TEXTURE_ALTERNATES)).map(|(path, _)| -> Result<Picture, Error> {
        let image = decode_rgba(path.as_str(), &vfs.read(&path)?)?;
        Ok(Picture { width: image.width, height: image.height, rgba: image.rgba })
    });
    Ok(OldHead { positions: surface.positions.iter().map(glam::Vec3::to_array).collect(), uvs, triangles: surface.triangles, picture: picture.transpose()? })
}

fn png(shot: &Shot) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let image = RgbImage::from_raw(shot.width, shot.height, shot.rgb.clone()).expect("a picture has all its rows");
    image.write_to(&mut out, ImageFormat::Png).expect("memory takes every picture");
    out.into_inner()
}
