//! `lsc fix` sets aside an `it` block that holds an error it does not
//! repair, as it sets aside a function (fix.lsc, `fxBodyAt`,
//! `fxWrittenIn`), and writes the program's other repairs. Before, an
//! unproven `+` in one `it` block of a folder's test file stopped the run:
//! it exited 1 and wrote none of the other repairs, here a dropped `null`
//! in another test file of the folder. A consumer's folder lost 24 such
//! repairs to one `seen + 1` in a test.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_it_aside")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("ops")).unwrap();
    dir
}

/// Both of the run's streams, as one text.
fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

const ASK: &str = "struct Ask:\n  a: int\n";
const DROP: &str = "import lsc/testing\n\ndescribe \"drop\":\n  it \"drops\":\n    testing.expect(1 == 1, \"one\")!\n    null\n";
const DROPPED: &str =
    "import lsc/testing\n\ndescribe \"drop\":\n  it \"drops\":\n    testing.expect(1 == 1, \"one\")!\n";

/// The folder of `count`, beside ask.lsc and drop.test.lsc, fixed whole:
/// its output, after which drop.test.lsc has lost its dropped `null` and
/// count.test.lsc is as written.
fn fixed_beside(name: &str, count: &str) -> (Output, String) {
    let dir = workspace(name);
    std::fs::write(dir.join("ops/ask.lsc"), ASK).unwrap();
    std::fs::write(dir.join("ops/drop.test.lsc"), DROP).unwrap();
    std::fs::write(dir.join("ops/count.test.lsc"), count).unwrap();
    let out = lsc(&dir, &["fix", "ops/"]);
    let text = said(&out);
    assert_eq!(
        std::fs::read_to_string(dir.join("ops/drop.test.lsc")).unwrap(),
        DROPPED,
        "the other file's dropped `null` goes:\n{text}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("ops/count.test.lsc")).unwrap(), count, "{text}");
    (out, text)
}

/// An unproven `+` in an `it` block: the block is set aside, named with its
/// file and line, and the run still removes the other file's `null`. It
/// exits 1, as with a function set aside, for the error it left.
#[test]
fn an_it_block_with_an_error_lsc_fix_leaves_is_set_aside() {
    let count = "import lsc/testing\n\ndescribe \"count\":\n  it \"counts\":\n    let seen = 0\n    for x in [1, 2, 3]:\n      now seen = seen + x\n    testing.expect(seen > 0, \"seen\")!\n";
    let (out, text) = fixed_beside("it-block", count);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ops/count.test.lsc:7:"), "{text}");
    assert!(text.contains("cannot prove that `+` does not overflow `int`"), "{text}");
    assert!(text.contains("1 function has an error that lsc fix does not repair"), "{text}");
    assert!(text.contains("dropped-value at 1 place"), "{text}");
}

/// The contrast: the same loop in a plain function was set aside already.
#[test]
fn a_function_with_an_error_lsc_fix_leaves_is_set_aside() {
    let count = "import lsc/testing\n\nfn total(xs: List<int>) -> int:\n  let seen = 0\n  for x in xs:\n    now seen = seen + x\n  seen\n\ndescribe \"count\":\n  it \"counts\":\n    testing.expect(total([1, 2]) > 0, \"seen\")!\n";
    let (out, text) = fixed_beside("fn", count);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ops/count.test.lsc:6:"), "{text}");
    assert!(text.contains("1 function has an error that lsc fix does not repair"), "{text}");
}

/// The error and the dropped `null` in two `it` blocks of one file: the
/// erring block is set aside and the other block's `null` goes.
#[test]
fn the_other_it_block_of_the_same_file_is_fixed() {
    let dir = workspace("same-file");
    std::fs::write(dir.join("ops/ask.lsc"), ASK).unwrap();
    let both = "import lsc/testing\n\ndescribe \"count\":\n  it \"counts\":\n    let seen = 0\n    for x in [1, 2, 3]:\n      now seen = seen + x\n    testing.expect(seen > 0, \"seen\")!\n  it \"drops\":\n    testing.expect(1 == 1, \"one\")!\n    null\n";
    std::fs::write(dir.join("ops/drop.test.lsc"), both).unwrap();
    let out = lsc(&dir, &["fix", "ops/"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ops/drop.test.lsc:7:"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("ops/drop.test.lsc")).unwrap(),
        both.replace("    null\n", ""),
        "{text}"
    );
}

/// An `it "x"`, then a nested `describe "y"` whose setup holds the error:
/// the error is in no body, so nothing is set aside as `x`; the run ends
/// with the error as lsc prints it, as for any error outside every body
/// (fix.lsc's top comment), and writes nothing.
#[test]
fn an_error_in_a_nested_describes_setup_sets_no_it_block_aside() {
    let dir = workspace("nested-setup");
    std::fs::write(dir.join("ops/ask.lsc"), ASK).unwrap();
    let count = "import lsc/testing\n\ndescribe \"outer\":\n  it \"x\":\n    testing.expect(1 == 1, \"one\")!\n  describe \"y\":\n    let seen = 0\n    for v in [1, 2, 3]:\n      now seen = seen + v\n    it \"z\":\n      testing.expect(seen > 0, \"seen\")!\n";
    std::fs::write(dir.join("ops/count.test.lsc"), count).unwrap();
    let out = lsc(&dir, &["fix", "ops/"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ops/count.test.lsc:9:"), "{text}");
    assert!(!text.contains("has an error that lsc fix does not repair"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("ops/count.test.lsc")).unwrap(), count);
}

/// A `fn`, then a `describe` whose setup holds the error: not blamed on the
/// `fn`, and the run ends with the error, as above.
#[test]
fn an_error_in_a_describes_setup_after_a_fn_sets_no_fn_aside() {
    let dir = workspace("setup-after-fn");
    std::fs::write(dir.join("ops/ask.lsc"), ASK).unwrap();
    let count = "import lsc/testing\n\nfn helper() -> int:\n  1\n\ndescribe \"count\":\n  let seen = 0\n  for v in [1, 2, 3]:\n    now seen = seen + v\n  it \"counts\":\n    testing.expect(seen > helper(), \"seen\")!\n";
    std::fs::write(dir.join("ops/count.test.lsc"), count).unwrap();
    let out = lsc(&dir, &["fix", "ops/"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ops/count.test.lsc:9:"), "{text}");
    assert!(!text.contains("has an error that lsc fix does not repair"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("ops/count.test.lsc")).unwrap(), count);
}
