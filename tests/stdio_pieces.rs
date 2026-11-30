//! The capability pieces `stdio.output` and `stdio.error` at run time: a
//! `main` that lists only the pieces writes its streams, through `write`,
//! a Writer and `writeSecret`, natively and on node alike (the node
//! runtime grants each piece its own stream, `$grantStdio`). The checker's
//! side is compiler/lsc2/stdio_pieces.test.lsc.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one run, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("stdio_pieces")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own and no fix of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap()
}

/// `source` run with `lsc run`, natively or with `--target node`: its
/// stdout and stderr, after checking that it ended 0.
fn ran(name: &str, source: &str, node: bool) -> (String, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let args: &[&str] = if node { &["run", "--target", "node", "main.lsc"] } else { &["run", "main.lsc"] };
    let run = lsc(&dir, args);
    assert!(run.status.success(), "{name}: {}{}", text(&run.stdout), text(&run.stderr));
    (text(&run.stdout), text(&run.stderr))
}

/// `main` holds only the pieces: no `stdio`, no `log`.
const PIECES: &str = r#"
fn main[stdio.output, stdio.error]() -> null | IoError:
  await stdio.output.write("out\n".bytes())!
  w = stdio.error.writer()
  await w.writeLine("err")!
  await w.flush()!
  await stdio.output.writeSecret(Secret("secret\n".bytes()))!
  null
"#;

#[test]
fn a_main_with_only_the_pieces_writes_its_streams() {
    let expected = ("out\nsecret\n".to_string(), "err\n".to_string());
    assert_eq!(ran("native", PIECES, false), expected);
    assert_eq!(ran("node", PIECES, true), expected);
}
