//! Where a test puts a Unix socket it binds: directly at
//! `<temp>/<name>` (`socket_path`), or at `<dir>/<socket>`, where `<dir>`
//! is a short link to the test's own folder or a fresh folder of its own
//! (`socket_link`, `short_link`). A socket address (`sun_path`) holds 108
//! bytes on Linux and 104 on macOS, with its NUL, and a test's own folders
//! can be longer. The socket, link or folder goes in the system's temporary
//! folder (`std::env::temp_dir()`: TMPDIR where it is set) when the
//! socket's path through it fits, else in /tmp, as before. The Mac runner's
//! sandbox refuses writes in /tmp and gives each run a short TMPDIR of its
//! own; the PR job runner's TMPDIR is at most 48 bytes
//! (the runner's `tmpDirMax`); a long TMPDIR elsewhere
//! keeps /tmp, where the bind fits.
//! tests/open_beneath.rs `the_socket_link_goes_where_its_bind_fits` checks
//! the choice.

// Each test file calls only some of these, some only on one platform.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The folder a socket path `<folder>/<rest>` goes in: `temp` when that
/// path fits macOS's 104-byte `sun_path` with its NUL (at most 103 bytes),
/// the shorter of the two systems'; else /tmp. The one chooser both forms
/// below use.
pub fn folder_for(temp: &Path, rest: &Path) -> PathBuf {
    if temp.join(rest).as_os_str().len() < 104 { temp.to_path_buf() } else { PathBuf::from("/tmp") }
}

/// The path for a short link or folder `name` that a socket
/// `<name>/<socket>` is bound in: `<temp>/<name>` when the socket's path
/// fits, else `/tmp/<name>`.
pub fn socket_link(temp: &Path, name: &str, socket: &str) -> PathBuf {
    folder_for(temp, &Path::new(name).join(socket)).join(name)
}

/// `socket_link` in the system's temporary folder.
pub fn short_link(name: &str, socket: &str) -> PathBuf {
    socket_link(&std::env::temp_dir(), name, socket)
}

/// A socket bound at `<temp>/<name>` itself, with no link, by the same
/// rule (`folder_for`).
pub fn socket_path_in(temp: &Path, name: &str) -> PathBuf {
    folder_for(temp, Path::new(name)).join(name)
}

/// Encode text as the contents of a LightScript string literal, escaping
/// literal syntax and characters forbidden in source (docs/reference.md,
/// "Values and bindings", item 2; "Program shape", item 8): each `\`, `"`,
/// `{`, `}`, newline, tab and carriage return as its escape, and every
/// other character source may not hold (a control character, U+0080 to
/// U+009F, U+2028, U+2029) as `\u{...}` in lowercase hex, as `lsc fmt`
/// writes it (compiler/lsc2/lexer.lsc, `refusedPoint`, `refusedEscape`).
/// A path from the system's temporary folder may hold any of them, so a
/// test puts a path into a program's source through this, and keeps the
/// path itself for its own file operations and expected output.
pub fn lsc_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)))
            }
            _ => out.push(c),
        }
    }
    out
}

/// `socket_path_in` the system's temporary folder, as text.
pub fn socket_path(name: &str) -> String {
    let path = socket_path_in(&std::env::temp_dir(), name);
    path.into_os_string().into_string().expect("a temporary folder's path is not UTF-8")
}
