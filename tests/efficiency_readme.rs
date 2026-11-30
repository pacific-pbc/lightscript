//! Every program in bench/efficiency/ has a row in the README's Programs
//! table (four programs were once added
//! with no row). A `*.lsc` file directly in that folder must be the first
//! cell of a row, as `| `name.lsc` | ...` or in a row that lists several files
//! (`| `a.lsc`, `b.lsc` | ...`). Subfolders are not checked.

use std::fs;
use std::path::PathBuf;

/// Files in bench/efficiency/ that need no row: testrunner_affected.lsc reads
/// a private tree and is not in the public copy, so the README leaves it out.
const NOT_PROGRAMS: &[&str] = &["testrunner_affected.lsc"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The file names in backticks in the first cell of each table row.
fn first_cell_names(readme: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_programs = false;
    for line in readme.lines() {
        if line.starts_with("| Program |") {
            in_programs = true;
            continue;
        }
        if !in_programs {
            continue;
        }
        if !line.starts_with('|') {
            break;
        }
        let cell = line.trim_start_matches('|').split('|').next().unwrap_or("");
        for (i, part) in cell.split('`').enumerate() {
            if i % 2 == 1 {
                names.push(part.to_string());
            }
        }
    }
    names
}

#[test]
fn every_efficiency_program_has_a_readme_row() {
    let dir = root().join("bench/efficiency");
    let readme = fs::read_to_string(dir.join("README.md")).expect("read README.md");
    let rows = first_cell_names(&readme);
    assert!(!rows.is_empty(), "no Programs table found in bench/efficiency/README.md");

    let mut missing = Vec::new();
    for entry in fs::read_dir(&dir).expect("read bench/efficiency") {
        let entry = entry.expect("dir entry");
        if !entry.file_type().expect("file type").is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".lsc") || NOT_PROGRAMS.contains(&name.as_str()) {
            continue;
        }
        if !rows.contains(&name) {
            missing.push(name);
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "bench/efficiency/README.md's Programs table has no row for: {}",
        missing.join(", ")
    );
}
