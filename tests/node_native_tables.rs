//! Node's copies of native's error tables must not drift from them.
//! - jsgen-runtime.js `$ioKindTexts`, the kind of each message, against
//!   compiler/lsc2/io_kinds.lsc `ioMessageKinds`;
//! - jsgen-runtime-fs.js `$errnoWords`, the words of each errno, against
//!   compiler/lsc2/lower_io.lsc's `errno_` rows ("words (NAME)").
//!
//! Either backend names an error by these, so a respelling or a kind changed
//! on one side alone gives the two different text or a different member for
//! the same failure. The tables are read as text: each row is one line.

use std::collections::BTreeMap;

const IO_KINDS: &str = include_str!("../compiler/lsc2/io_kinds.lsc");
const LOWER_IO: &str = include_str!("../compiler/lsc2/lower_io.lsc");
const RUNTIME_JS: &str = include_str!("../compiler/lsc2/carried/jsgen-runtime.js");
const RUNTIME_FS_JS: &str = include_str!("../compiler/lsc2/carried/jsgen-runtime-fs.js");

/// The lines of `text` from the one that starts with `start` up to the
/// first after it that starts with `end`.
fn block<'a>(text: &'a str, start: &str, end: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|l| !l.starts_with(start));
    assert!(lines.next().is_some(), "no line starts with {start:?}");
    lines.take_while(|l| !l.starts_with(end)).collect()
}

/// The two quoted texts of a row line, `("a", "b")` or `["a", "b"]`.
fn pair(line: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = line.split('"').collect();
    (parts.len() >= 5).then(|| (parts[1].to_string(), parts[3].to_string()))
}

/// native `ioMessageKinds`: message → kind.
fn native_kinds() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in block(IO_KINDS, "fn ioMessageKinds()", "  ]") {
        if !line.trim_start().starts_with("(\"") {
            continue;
        }
        let (message, kind) = pair(line).unwrap_or_else(|| panic!("a row: {line}"));
        assert!(out.insert(message.clone(), kind).is_none(), "{message:?} twice in ioMessageKinds");
    }
    out
}

/// node `$ioKindTexts`: message → kind.
fn node_kinds() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in block(RUNTIME_JS, "const $ioKindTexts", "]);") {
        if !line.trim_start().starts_with("[\"") {
            continue;
        }
        let (message, kind) = pair(line).unwrap_or_else(|| panic!("a row: {line}"));
        assert!(out.insert(message.clone(), kind).is_none(), "{message:?} twice in $ioKindTexts");
    }
    out
}

/// Each row node has gives the kind native gives the same message, and
/// each row native has that node lacks is one of `NODE_LACKS`: a message
/// only native's runtime gives. A new row on one side alone fails here.
#[test]
fn node_gives_each_message_the_kind_native_does() {
    let native = native_kinds();
    let node = node_kinds();
    let mut wrong = Vec::new();
    for (message, kind) in &node {
        match native.get(message) {
            Some(theirs) if theirs == kind => {}
            Some(theirs) => wrong.push(format!("{message:?}: node {kind}, native {theirs}")),
            None => {
                wrong.push(format!("{message:?}: in node's $ioKindTexts ({kind}), not in ioMessageKinds"))
            }
        }
    }
    for (message, kind) in &native {
        if !node.contains_key(message) && !NODE_LACKS.contains(&message.as_str()) {
            wrong.push(format!("{message:?}: in ioMessageKinds ({kind}), not in node's $ioKindTexts"));
        }
    }
    for lacking in NODE_LACKS {
        if node.contains_key(*lacking) || !native.contains_key(*lacking) {
            wrong.push(format!("{lacking:?}: listed in NODE_LACKS, but node has it or native does not"));
        }
    }
    assert!(wrong.is_empty(), "the two kind tables differ:\n{}", wrong.join("\n"));
}

/// native's `errno_` rows ("words (NAME)") against node's `$errnoWords`
/// (NAME → words): the same names, with the same words.
#[test]
fn node_names_each_errno_with_natives_words() {
    let mut native = BTreeMap::new();
    for line in LOWER_IO.lines() {
        let Some((row, text)) = pair(line) else { continue };
        if !row.starts_with("errno_") || row == "errno_failed" || row == "errno_number" {
            continue;
        }
        let open = text.rfind(" (").unwrap_or_else(|| panic!("{row}: {text:?} is not \"words (NAME)\""));
        let name = text[open + 2..].trim_end_matches(')').to_string();
        let words = text[..open].to_string();
        if let Some(before) = native.insert(name.clone(), words.clone()) {
            assert_eq!(before, words, "{name} has two spellings in lower_io.lsc's errno_ rows");
        }
    }
    let mut node = BTreeMap::new();
    for line in block(RUNTIME_FS_JS, "const $errnoWords", "};") {
        let line = line.trim();
        let Some((name, rest)) = line.split_once(": \"") else { continue };
        node.insert(name.to_string(), rest.trim_end_matches("\",").to_string());
    }
    assert_eq!(node, native, "node's $errnoWords and native's errno_ rows differ");
}

/// Messages native's `ioMessageKinds` has and node's `$ioKindTexts` does
/// not. No carried node runtime gives any of these but the first, and the
/// first's kind is `other`, which is node's for any message its table lacks
/// (`$ioKindOf`), so it reads the same. A message node starts to give needs
/// its row in `$ioKindTexts`, and then this list fails until it is taken out.
const NODE_LACKS: &[&str] = &[
    // jsgen-runtime-fs.js gives it for an open under another process's
    // lease; kind `other` on both backends.
    "I/O failed: another process holds a lease (EWOULDBLOCK)",
    // Native's narrowed walk and DirHandle `openBeneath` (runtime/files.lsc).
    "a name on the path is a symbolic link",
    "not a path of names beneath the directory",
    "openBeneath needs openat2: Linux 5.6 or later, not macOS",
    "openat2 exhausted its EAGAIN retries",
    "openat2 is refused by this process's seccomp filter",
    "the path leaves the directory or crosses a mount point",
    // `fs.acl`, which node refuses with its own text ($msgAclNode).
    "fs.acl reads an ACL on macOS only",
    "getattrlist gave a malformed ACL",
    // A DirHandle's `makeDir` and `readLink` (runtime/files.lsc).
    "the directory was made, but could not be opened",
    "the directory was made, but opening it failed",
    "the link's text is not UTF-8",
    // A `FileLock` after its close (runtime/file-locks.lsc).
    "the file lock is closed",
];
