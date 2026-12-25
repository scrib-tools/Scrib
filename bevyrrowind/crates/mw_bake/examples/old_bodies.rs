//! Finds the ready-made human's build and skin tones for every race of the installed game (superfargoth `docs/specs/human-races.md`):
//!
//! `cargo run --release -p mw_bake --example old_bodies -- target/human/gnm_body.sfhuman [part of a race's id]`
//!
//! Writes into `races/` beside the model: `human_races.ron` (records, ready for `bevyrrowind/base/records/`) and `page.html` with old and new side
//! by side. Uses `<model>.sliders.ron` when it is this model's, else fits it (seconds) and writes it. How the bodies are read:
//! `bevyrrowind/base/bake/old_bodies.ron`. Without a model: an error, nothing is made up.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::{env, fs, thread};

use glam::Vec3;
use image::{ImageFormat, RgbImage};
use mw_actors::{Look, MwActors, looks};
use mw_bake::textures::{TEXTURE_ALTERNATES, decode_rgba};
use mw_install::MorrowindInstall;
use sf_anim::Skeleton;
use sf_character::{CharacterSource, CharacterState, DecodedPart, PartKind, PartLookup, Person, RigMap, ShapeWeights, SkinSurface};
use sf_human::faces::{Picture, Shot};
use sf_human::measures::{Book, Sliders, apply_default_records, fit, register_kinds};
use sf_human::races::{
    Built, OldBody, OldJoint, OldPart, Race, RaceFitter, RaceRow, RaceRule, RaceWish, ReadTones, apply_race_records, page, race_rule_of, read_tones,
    register_race_kinds, tone_spread,
};
use sf_human::{HumanModel, JointMap};
use sf_model::{CookSettings, Cooked, CookedSkinned, ModelImporter};
use sf_records::{RecordDb, RecordId, glob};
use sf_vfs::{Vfs, VfsPath};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// How large the page's pictures are.
const PIXELS: u32 = 420;

/// `old_bodies.ron`.
#[derive(serde::Deserialize)]
struct Reading {
    builds: Vec<Build>,
    races: Vec<Group>,
}

#[derive(serde::Deserialize)]
struct Build {
    name: String,
    female: bool,
    lean: BTreeMap<String, f32>,
}

#[derive(serde::Deserialize)]
struct Group {
    races: Vec<String>,
    skip: Vec<String>,
    /// Slots whose picture shows something other than skin.
    cloth: Vec<String>,
    /// Slots that are no part of a human.
    without: Vec<String>,
}

/// The installed game.
struct Game {
    actors: MwActors,
    vfs: Arc<Vfs>,
    maps: Vec<(VfsPath, RigMap)>,
    reading: Reading,
}

fn main() -> Result<(), Error> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("name the human model: target/human/gnm_body.sfhuman")?;
    let only = args.next().unwrap_or_default().to_ascii_lowercase();
    let human = HumanModel::from_bytes(&fs::read(&path).map_err(|e| format!("{path}: {e}"))?)?;
    let mut records = RecordDb::new();
    register_kinds(&mut records)?;
    register_race_kinds(&mut records)?;
    let source = records.add_source("framework", &[]);
    for done in [apply_default_records(&mut records, source), apply_race_records(&mut records, source)] {
        done.map_err(|e| e.to_string())?.errors.iter().for_each(|e| println!("RECORD {e}"));
    }
    let book = Book::from_records(&records);
    let rule = race_rule_of(&records).ok_or("no sf.human.race_fit record")?;
    let map: JointMap = ron::from_str(&sf_base::FRAMEWORK.read("framework/human/gnm_joints.ron")?)?;
    let sliders = sliders(Path::new(&path), &human, &book)?;
    sliders.left_out.iter().for_each(|l| println!("LEFT OUT {l}"));
    let fitter = RaceFitter::new(&human, &book, &sliders, &rule)?;

    let (install, _) = MorrowindInstall::detect(None)?;
    let vfs = Arc::new(mw_vfs::mount_install(&install, Vfs::builder())?.vfs);
    let content = mw_records::load(&vfs, &install.game_files())?;
    let mut races: Vec<RecordId> = content.db.iter::<tes3::esp::Race>().map(|(id, _)| id.clone()).filter(|id| id.as_str().contains(&only)).collect();
    races.sort();
    let actors = MwActors::new(Arc::new(content.db), Arc::clone(&vfs));
    let maps = actors.rig_maps();
    let game = Game { actors, vfs, maps, reading: ron::from_str(&mw_base::GAME.read("bake/old_bodies.ron")?)? };

    let work: Vec<(&RecordId, &Build)> = races.iter().flat_map(|r| game.reading.builds.iter().map(move |b| (r, b))).collect();
    let one = |&(race, build): &(&RecordId, &Build)| -> Result<(String, OldBody, Built, ReadTones), Error> {
        let group = game.reading.races.iter().find(|g| g.races.iter().any(|p| glob(p, race.as_str()))).ok_or("old_bodies.ron has no line for it")?;
        let (old, heads) = game.old_body(race, build, group, &human, &map, &rule)?;
        let built = fitter.fit(&old, &map, &RaceWish { lean: build.lean.clone(), skip: group.skip.clone() })?;
        let mut tones = read_tones(&old, &human, &map, &rule);
        if let Some(skin) = &mut tones.skin {
            skin.spread = tone_spread(&heads);
        }
        Ok((format!("{}.{}", race.as_str(), build.name), old, built, tones))
    };
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let results: Vec<_> = thread::scope(|s| {
        let one = &one;
        let parts: Vec<_> = work.chunks(work.len().div_ceil(workers).max(1)).map(|part| s.spawn(move || part.iter().map(|w| (w, one(w))).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|p| p.join().expect("a worker ends")).collect()
    });

    let mut found = Vec::new();
    let mut text = String::from("// The peoples' build and skin, read off the game's own bodies by `mw_bake`, example `old_bodies` (superfargoth `docs/specs/human-races.md`).\n[\n");
    for ((race, build), result) in results {
        match result {
            Ok((id, old, built, tones)) => {
                let said = built.said(&book);
                println!("{id}\n  {}", said.join("\n  "));
                let shape = built.shape.iter().map(|(n, w)| (n.clone(), round(*w))).collect();
                let mut skin = tones.skin.clone();
                if let Some(s) = &mut skin {
                    s.tone = s.tone.map(round);
                    s.spread = round(s.spread);
                    s.regions.values_mut().for_each(|c| *c = c.map(round));
                }
                text.push_str(&Race { shape, spread: rule.spread.clone(), skin }.to_record(&id, &said)?);
                found.push((id, old, built, tones));
            }
            Err(e) => println!("{}.{} ERROR {e}", race.as_str(), build.name),
        }
    }
    let _ = writeln!(text, "]");
    let out = Path::new(&path).with_file_name("races");
    fs::create_dir_all(&out)?;
    fs::write(out.join("human_races.ron"), text)?;
    let rows: Vec<RaceRow<'_>> = found.iter().map(|(name, old, built, tones)| RaceRow { name, old, built, tones }).collect();
    fs::write(out.join("page.html"), page(&fitter, &rows, PIXELS, png))?;
    println!("{} of {} peoples. Page: {}", found.len(), work.len(), out.join("page.html").display());
    Ok(())
}

/// Three digits: more is not known, and a person reads the file.
fn round(n: f32) -> f32 {
    (n * 1000.0).round() / 1000.0
}

fn sliders(model: &Path, human: &HumanModel, book: &Book) -> Result<Sliders, Error> {
    let path = model.with_extension("sliders.ron");
    if let Some(ready) = fs::read_to_string(&path).ok().and_then(|t| Sliders::from_text(&t).ok()).filter(|s| s.is_for(human, book)) {
        return Ok(ready);
    }
    println!("Fitting the sliders to {} ...", model.display());
    let made = fit(human, book);
    fs::write(path, made.to_text()?)?;
    Ok(made)
}

impl Game {
    /// A naked person of the race as the game shows them, and the skin tone of each head of their race and sex.
    fn old_body(&self, race: &RecordId, build: &Build, group: &Group, human: &HumanModel, map: &JointMap, rule: &RaceRule) -> Result<(OldBody, Vec<[f32; 3]>), Error> {
        let heads = looks(self.actors.db(), race, build.female, Look::Head);
        let person = Person { race: race.clone(), female: build.female, head: heads.first().cloned(), hair: None, shape: ShapeWeights::default() };
        let state = CharacterState { worn: Some(Vec::new()), held: None, person: Some(person) };
        let recipe = self.actors.recipe("NPC_", &RecordId::new("fargoth"), &state)?;
        let skeleton = mw_anim::rig::skeleton(&mw_nif::load(&self.vfs.read(&recipe.skeleton)?)?)?;
        let bones = &self.maps.iter().find(|(p, _)| *p == recipe.skeleton).ok_or("its skeleton has no map of bones")?.1.bones;
        let rest = skeleton.rest_model();
        let joints: Vec<OldJoint> = (0..skeleton.len())
            .map(|j| OldJoint {
                parent: skeleton.parent(j).and_then(|p| u16::try_from(p).ok()),
                bone: bones.iter().find(|(n, _)| n == skeleton.name(j)).map(|(_, b)| *b),
                position: (Vec3::from(rest[j].translation) * recipe.scale).to_array(),
            })
            .collect();
        let part = |id: &RecordId| self.old_part(&skeleton, id, recipe.scale, &group.cloth);
        // The face's tone is read off every head; the one in the middle is measured and shown.
        let mut of_heads = Vec::new();
        for id in &heads {
            let body = OldBody { joints: joints.clone(), parts: vec![part(id)?] };
            body.check()?;
            let tone = read_tones(&body, human, map, rule).skin.map(|s| s.tone);
            of_heads.push((tone, body));
        }
        let light = |t: &Option<[f32; 3]>| t.map_or(0.0, |t| t.iter().sum::<f32>());
        of_heads.sort_by(|a, b| light(&a.0).total_cmp(&light(&b.0)));
        let tones = of_heads.iter().filter_map(|h| h.0).collect();
        if of_heads.is_empty() {
            return Err("it has no head".into());
        }
        let mut body = of_heads.swap_remove(of_heads.len() / 2).1;
        for id in &recipe.base {
            let slot = self.actors.part(id).and_then(|p| self.actors.slots().name(p.slot)).unwrap_or_default();
            if !group.without.iter().any(|p| glob(p, slot)) {
                body.parts.push(part(id)?);
            }
        }
        Ok((body, tones))
    }

    /// A body part as it sits on the skeleton at rest, scaled as the race is.
    fn old_part(&self, skeleton: &Skeleton, id: &RecordId, scale: Vec3, cloth: &[String]) -> Result<OldPart, Error> {
        let part = self.actors.part(id).ok_or_else(|| format!("no body part {id}"))?;
        let model = mw_bake::NifImporter.import(part.model.as_str(), &self.vfs.read(&part.model)?)?;
        // One level, untouched: the old corners are what we measure.
        let cooked = sf_model::cook(&model, &CookSettings { max_lods: 1, ..CookSettings::default() })?;
        let skinned = match (&part.kind, cooked) {
            (PartKind::Rigid { joint, offset }, c) => CookedSkinned::rigid(&c, joint, *offset)?,
            (PartKind::Skinned, Cooked::Skinned(s)) => Some(s),
            _ => None,
        }
        .ok_or_else(|| format!("{id} has no surface"))?;
        let joint = |n: &str| skeleton.find(n).and_then(|j| u16::try_from(j).ok());
        let surface = SkinSurface::from_cooked(&skinned, 0, Some(part), joint, &skeleton.rest_model())?;
        let decoded = DecodedPart::decode(&skinned, 0, Some(part))?;
        let texture = skinned.model.materials.iter().find_map(|m| m.base_color_texture.as_deref());
        let picture = texture.and_then(|t| self.vfs.resolve_preferring(&VfsPath::new(t).ok()?, TEXTURE_ALTERNATES)).map(|(path, _)| -> Result<Arc<Picture>, Error> {
            let image = decode_rgba(path.as_str(), &self.vfs.read(&path)?)?;
            Ok(Arc::new(Picture { width: image.width, height: image.height, rgba: image.rgba }))
        });
        let slot = self.actors.slots().name(part.slot).unwrap_or_default();
        Ok(OldPart {
            positions: surface.positions.iter().map(|p| (*p * scale).to_array()).collect(),
            uvs: decoded.submeshes.iter().flat_map(|s| s.vertices.iter().map(|v| v.uv)).collect(),
            skin: surface.skin,
            triangles: surface.triangles,
            picture: picture.transpose()?,
            cloth: cloth.iter().any(|p| glob(p, slot)),
        })
    }
}

fn png(shot: &Shot) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let image = RgbImage::from_raw(shot.width, shot.height, shot.rgb.clone()).expect("a picture has all its rows");
    image.write_to(&mut out, ImageFormat::Png).expect("memory takes every picture");
    out.into_inner()
}
