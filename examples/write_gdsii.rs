//! Write the GDSII files that `tests/check_gdstk.py` reads back.
//!
//! Usage: cargo run --example write_gdsii -- DIR

use guard2mask::{generate_gdsii_file, Assignment, TernaryWeight};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: write_gdsii DIR");
        std::process::exit(2);
    };

    let weights = [TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos];
    for (file, count) in [("three.gds", 3), ("grid.gds", 14)] {
        let mut assignment = Assignment::new();
        for i in 0..count {
            assignment.values.insert(format!("v{i:02}"), weights[i % 3]);
        }
        let path = dir.join(file);
        let path = path.to_str().expect("path is not UTF-8");
        generate_gdsii_file(&assignment, path)?;
    }
    Ok(())
}
