//! A linked program's spelling keeps one part per module, never merged
//! (compiler/lsc2/parser.lsc, `Spelling` and `spellingPartOf`).
//! Each part keeps its module's own ids, so a reader that takes a part's
//! maps directly reads the wrong entry for any module but the first, with no
//! error. `Spelling` has no `lines`, `calls` or `statements` field, so the
//! old reads fail to compile; this test refuses the text `spelling.parts` or
//! `SpellingPart(` in compiler/lsc2's .lsc files other than the makers
//! below; a read through another name is not caught. A new reader goes
//! through parser.lsc's lookups (`spellingLine`, `spellingCallSpan`,
//! `spellingStatement`, ...).

use std::path::Path;

/// The files that may name a spelling's `parts`: parser.lsc, which holds the
/// lookups and the makers the join and the link patch call
/// (`spellingPartOf`, `spellingReplaced`), and the checked codec written
/// from the struct.
const MAKERS: [&str; 2] = ["parser.lsc", "checked_codec.lsc"];

#[test]
fn only_the_spelling_makers_read_its_parts() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc2");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".lsc") || MAKERS.contains(&name.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("spelling.parts") || code.contains("SpellingPart(") {
                found.push(format!("compiler/lsc2/{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "these read a spelling's parts directly; use parser.lsc's lookups (spellingLine, spellingCallSpan, spellingStatement, spellingLines):\n{}",
        found.join("\n")
    );
}
