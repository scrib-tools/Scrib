//! Fits the sliders of the framework's records to a converted model and says what each does:
//!
//! `cargo run -p sf_human --release --example human_sliders -- target/human/gnm_body.sfhuman`
//!
//! Writes `<model>.sliders.ron` beside it. Without a model: the made-up human, to see that it runs.

use std::path::PathBuf;
use std::time::Instant;
use std::{env, fs};

use sf_human::measures::{Book, apply_default_records, fit, register_kinds};
use sf_human::{HumanModel, sample};
use sf_records::RecordDb;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args().nth(1).map(PathBuf::from);
    let mut model = match &path {
        Some(p) => {
            HumanModel::from_bytes(&fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)?
        }
        None => sample::made_up(),
    };
    let mut db = RecordDb::new();
    register_kinds(&mut db)?;
    let source = db.add_source("framework", &[]);
    let done = apply_default_records(&mut db, source).map_err(|e| e.to_string())?;
    done.errors.iter().for_each(|e| println!("RECORD {e}"));
    let book = Book::from_records(&db);

    let start = Instant::now();
    let sliders = fit(&model, &book);
    println!(
        "{} sliders in {:.1} s",
        sliders.sliders.len(),
        start.elapsed().as_secs_f32()
    );
    println!("\nThe average person:");
    sliders
        .measures
        .iter()
        .for_each(|m| println!("  {:20} {:8.3}  spread {:.4}", m.name, m.average, m.spread));
    println!(
        "\nEach slider at 1, in spreads (wanted, found), and what it should have held but moved most:"
    );
    sliders.add_to(&mut model)?;
    for p in sliders.prove(&model, &book) {
        let changes: Vec<String> = p
            .changes
            .iter()
            .map(|(m, want, found)| format!("{m} {want:.2} {found:.2}"))
            .collect();
        let leak = p
            .leak
            .map_or(String::new(), |(m, by)| format!("   HELD {m} {by:.2}"));
        println!("  {:14} {}{leak}", p.slider, changes.join(", "));
    }
    println!("\nThe ready people, after the limits (share kept of their first slider):");
    for (name, preset) in &book.presets {
        let person = preset.person();
        let kept = sliders
            .limit(&person)
            .0
            .first()
            .zip(person.0.first())
            .map_or(1.0, |(a, b)| a.1 / b.1);
        println!("  {name:14} {kept:.2}");
    }
    println!("\nLeft out: {}", sliders.left_out.len());
    sliders.left_out.iter().for_each(|l| println!("  {l}"));
    if let Some(p) = path {
        let out = p.with_extension("sliders.ron");
        fs::write(&out, sliders.to_text()?)?;
        println!("\nWritten: {}", out.display());
    }
    Ok(())
}
