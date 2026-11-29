//! `lsc2_name_characters_are_rusts` checks that lsc2's table of name
//! characters (compiler/lsc2/refactor_names.lsc) is Rust's, which decides
//! whether a file outside the program says the old name in `lsc refactor
//! rename`.
//!
//! The comparison of `lsc2 refactor rename` with the Rust lsc's, the lsc2
//! half of the refactor-tools work,
//! went with the Rust lsc's sources; tests/refactor_rename.rs
//! still renames in the same workspaces with the lsc under test.

use std::path::PathBuf;

/// The code points past ASCII that Rust's `char::is_alphanumeric` takes, as
/// ranges, first and last: what the Rust lsc's `names_word` counted as part
/// of a name, besides ASCII letters, digits and `_`.
fn name_ranges() -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for c in (128..=char::MAX as u32).filter_map(char::from_u32).filter(|c| c.is_alphanumeric()) {
        match ranges.last_mut() {
            Some((_, last)) if *last + 1 == c as u32 => *last = c as u32,
            _ => ranges.push((c as u32, c as u32)),
        }
    }
    ranges
}

/// compiler/lsc2/refactor_names.lsc lists Rust's ranges of name characters,
/// so lsc2's `rfNamesWord` finds a whole name where the Rust lsc's
/// `names_word` did. Where a new Rust's Unicode differs, this fails with the
/// list to write.
#[test]
fn lsc2_name_characters_are_rusts() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc2/refactor_names.lsc");
    let text = std::fs::read_to_string(&path).unwrap();
    let list = text.split("  [\n").nth(1).and_then(|rest| rest.split("\n  ]").next()).expect("the list");
    let listed: Vec<u32> = list
        .split([',', ' ', '\n'])
        .filter(|word| !word.is_empty())
        .map(|word| u32::from_str_radix(word.trim_start_matches("0x"), 16).expect("a hex number"))
        .collect();
    let want: Vec<u32> = name_ranges().into_iter().flat_map(|(first, last)| [first, last]).collect();
    let lines: Vec<String> = want
        .chunks(8)
        .map(|line| format!("    {}", line.iter().map(|v| format!("0x{v:x}")).collect::<Vec<_>>().join(", ")))
        .collect();
    assert!(
        listed == want,
        "compiler/lsc2/refactor_names.lsc does not list Rust's name characters; between `[` and `]` write\n{}",
        lines.join("\n")
    );
}
