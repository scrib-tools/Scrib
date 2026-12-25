//! Turns Google's `gnm_body.npz` into the framework's `.sfhuman` and prints a page about it (`docs/specs/parametric-human.md`, "The converter"):
//!
//! `cargo run -p sf_human --release --features convert --bin human_convert -- target/human/gnm_body.npz target/human/gnm_body.sfhuman`

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use std::{env, fs};

use sf_human::convert::{ADDRESS, LICENSE, convert, pinned, sha256};
use sf_human::{HumanModel, HumanShape, ShapeKind, evaluate};

/// 13 times the known file, which has 79 MB.
const LARGEST_FILE: u64 = 1 << 30; // tunables: const (a guard against a wrong path)

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("\nNOT CONVERTED: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut paths = Vec::new();
    let mut wanted = pinned().map(str::to_owned);
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sha256" => wanted = Some(args.next().ok_or("--sha256 needs the 64 letters")?),
            a if a.starts_with('-') => return Err(format!("{a} is unknown. Use: human_convert [gnm_body.npz] [gnm_body.sfhuman] [--sha256 <64 letters>]").into()),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let input = paths.first().cloned().unwrap_or_else(|| "target/human/gnm_body.npz".into());
    let output = paths.get(1).cloned().unwrap_or_else(|| input.with_extension("sfhuman"));
    let bytes = read(&input)?;

    let hash = sha256(&bytes);
    println!("{}: {} bytes, SHA-256 {hash}", input.display(), bytes.len());
    match wanted {
        Some(w) if w.eq_ignore_ascii_case(&hash) => println!("the SHA-256 is the pinned one"),
        Some(w) => return Err(format!("the file is not the pinned one: SHA-256 {w} expected. Nothing of it was read.").into()),
        None => println!(
            "NOT PINNED YET: compare it with the page of the file, https://huggingface.co/google/gnm-v4/blob/main/v4_0/gnm_body.npz, and if it is the same \
             write it into superfargoth/crates/sf_human/src/convert/gnm_body.sha256"
        ),
    }

    let name = output.file_stem().and_then(|n| n.to_str()).ok_or("the output has no file name")?.to_owned();
    let start = Instant::now();
    let made = convert(&bytes, &name)?;
    let cooked = made.model.to_bytes()?;
    let took = start.elapsed();
    println!();
    made.page.iter().for_each(|l| println!("{l}"));

    let start = Instant::now();
    let model = HumanModel::from_bytes(&cooked)?;
    let load = start.elapsed();
    let all = HumanShape(model.shapes.iter().filter(|s| s.kind == ShapeKind::Identity).map(|s| (s.name.clone(), 0.1)).collect());
    let start = Instant::now();
    let person = evaluate(&model, &all);
    let sum = start.elapsed();

    if let Some(folder) = output.parent() {
        fs::create_dir_all(folder)?;
    }
    write(&output.with_extension("LICENSE.txt"), LICENSE.as_bytes())?;
    write(&output, &cooked)?;
    println!("\nsize: {:.1} MB from {:.1} MB", megabytes(cooked.len()), megabytes(bytes.len()));
    println!("time: convert {:.1} s, load and check {:.0} ms, one person with all {} identity shapes {:.1} ms", took.as_secs_f32(), load.as_secs_f32() * 1e3, all.0.len(), sum.as_secs_f32() * 1e3);
    if person.positions.iter().chain(&person.joints).flatten().any(|c| !c.is_finite()) {
        return Err("a person made from it has points that are no numbers".into());
    }
    if made.doubts.is_empty() {
        println!("NOTHING UNEXPECTED: the file is as its documents say");
    } else {
        println!("\nNOT AS THE DOCUMENTS SAY ({}):", made.doubts.len());
        made.doubts.iter().for_each(|d| println!("  - {d}"));
    }
    println!("\nWritten: {} and its licence beside it.", output.display());
    println!("\nNext:");
    println!("  1. bash bevyrrowind/tools/cargo_turn.sh run -p sf_human --release --example human_sliders -- {}", output.display());
    println!("  2. in bevyrrowind/base/levels/human.ron put \"{name}\" in place of \"made-up\" (do not commit it), then the scene level-human:");
    println!("     bash bevyrrowind/tools/owner_launch.sh scene level-human");
    println!("  3. pick the live expressions from the list above into superfargoth/base/framework/human/human.ron, `live`");
    println!("Send this whole page back.");
    Ok(())
}

fn read(input: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let size = fs::metadata(input).map_err(|e| {
        let folder = input.parent().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| ".".into(), |p| p.display().to_string());
        format!("{}: {e}\nDownload it (79 MB, no login), then run this again:\n  mkdir -p {folder} && curl -L --fail -o {} {ADDRESS}", input.display(), input.display())
    })?;
    if size.len() > LARGEST_FILE {
        return Err(format!("{} has {} bytes: this is not gnm_body.npz", input.display(), size.len()).into());
    }
    Ok(fs::read(input)?)
}

/// Whole or not at all: a scene may look for the file at any time.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
    fs::rename(part, path)
}

#[expect(clippy::cast_precision_loss, reason = "a size to read")]
fn megabytes(bytes: usize) -> f64 {
    bytes as f64 / 1e6
}
