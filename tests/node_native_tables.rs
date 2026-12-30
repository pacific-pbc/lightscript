//! Single-source guard for native and Node I/O error metadata:
//! `compiler/lsc/io_kinds.lsc` is the sole authoritative source for I/O error
//! kinds (`ioKinds`), `IoError` members (`ioMembers`), message-to-kind rows
//! (`ioMessageKinds`), and errno words (`ioErrnoWords`).
//!
//! - `compiler/lsc/js.lsc` (`jsIoErrorTables`, `jsErrnoWordsTable`) and
//!   `compiler/lsc/node_build.lsc` emit `$ioMemberOfKind`, `$ioKindTexts`,
//!   `$ioKindByText`, and `$errnoWords` into generated JS from `io_kinds.lsc`;
//! - `compiler/lsc/lower_io.lsc` (`ioBytes`) builds the native `errno_*` rows
//!   from `ioErrnoWords()`;
//! - carried JS runtime files (`jsgen-runtime.js`, `jsgen-runtime-fs.js`) and
//!   `lower_io.lsc` must not re-introduce handwritten copies of those tables.
//!
//! Value-level invariants on `io_kinds.lsc` (alignment, uniqueness, the
//! `ioTextBytes()` limit, emitted JS tables, and tree-shaking) live in
//! `compiler/lsc/io_kinds.test.lsc` on the real values rather than a second
//! text parser here.

const LOWER_IO: &str = include_str!("../compiler/lsc/lower_io.lsc");
const JS_LSC: &str = include_str!("../compiler/lsc/js.lsc");
const NODE_BUILD_LSC: &str = include_str!("../compiler/lsc/node_build.lsc");
const RUNTIME_JS: &str = include_str!("../compiler/lsc/carried/jsgen-runtime.js");
const RUNTIME_FS_JS: &str = include_str!("../compiler/lsc/carried/jsgen-runtime-fs.js");

/// Carried JS runtimes and `lower_io.lsc` must not carry handwritten
/// duplicate I/O error tables now that `io_kinds.lsc` is the single source.
#[test]
fn carried_runtimes_have_no_handwritten_io_error_tables() {
    for forbidden in ["const $ioMemberOfKind", "const $ioKindTexts", "const $ioKindByText"] {
        assert!(
            !RUNTIME_JS.contains(forbidden),
            "jsgen-runtime.js must not carry a handwritten `{forbidden}` table; emit it from compiler/lsc/io_kinds.lsc via js.lsc"
        );
    }
    assert!(
        !RUNTIME_FS_JS.contains("const $errnoWords"),
        "jsgen-runtime-fs.js must not carry a handwritten `const $errnoWords` table; emit it from compiler/lsc/io_kinds.lsc via js.lsc"
    );
    // `lower_io.lsc` keeps only the two prefix/fallback rows (`errno_failed`
    // and `errno_number`); per-errno `errno_*` rows come from `ioErrnoWords()`.
    let handwritten_errnos: Vec<&str> = LOWER_IO
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("(\"errno_")
                && !trimmed.starts_with("(\"errno_failed\"")
                && !trimmed.starts_with("(\"errno_number\"")
        })
        .collect();
    assert!(
        handwritten_errnos.is_empty(),
        "lower_io.lsc must derive errno_* rows from ioErrnoWords(), not duplicate them:\n{}",
        handwritten_errnos.join("\n")
    );
    assert!(
        LOWER_IO.contains("ioErrnoWords()"),
        "lower_io.lsc must call ioErrnoWords() to populate native errno_* rows"
    );
    assert!(
        JS_LSC.contains("fn jsIoErrorTables()") && JS_LSC.contains("fn jsErrnoWordsTable()"),
        "js.lsc must define jsIoErrorTables() and jsErrnoWordsTable()"
    );
    assert!(
        NODE_BUILD_LSC.contains("jsIoErrorTables()") && NODE_BUILD_LSC.contains("jsErrnoWordsTable()"),
        "node_build.lsc must emit jsIoErrorTables() and jsErrnoWordsTable() into the JS runtime"
    );
}
