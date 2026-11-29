//! compiler/lsc2/checked_codec.lsc, the codec of the runtime units' checked
//! form that lsc2's home carries, is what tools/checked-codec.lsc writes from
//! the declarations of the structs it encodes: a field added to any of them fails here
//! until `lsc run tools/checked-codec.lsc -- --write` writes the codec again,
//! so no field goes unwritten even where every runtime unit leaves it at its
//! default. The codec's round trip of every runtime unit is
//! compiler/lsc2/checked_codec.test.lsc's (tests/compiler_lsc2_unit.rs).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc2.rs"]
mod shared_lsc2;

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn the_checked_unit_codec_is_written_from_the_current_declarations() {
    let cache =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("checked-codec").join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&cache);
    std::fs::create_dir_all(&cache).unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(root())
        .env("HOME", &cache)
        .env("XDG_CACHE_HOME", cache.join(".cache"))
        .arg("run")
        .arg(root().join("tools/checked-codec.lsc"))
        .arg("--")
        .arg("--check")
        .arg(root())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&cache);
    assert_eq!(
        out.status.code(),
        Some(0),
        "compiler/lsc2/checked_codec.lsc is not what tools/checked-codec.lsc writes; run `lsc run tools/checked-codec.lsc -- --write`\n{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

/// The runtime units the `lsc` under test carries checked
/// (compiler/lsc2/embedded_units.lsc) are each what a fresh check of the
/// runtime units it carries gives, as values and as bytes. In CI that `lsc` is the run's stage 2,
/// bound to the home its stage 1 wrote (`LSC_TEST_COMPILER`); elsewhere it
/// is the harness's stage 2 (tests/support/lsc2_build.rs, `lsc2_stage_2`),
/// which is bound the same way. Either must carry them: an unbound one
/// exits 3, and fails here.
#[test]
fn the_embedded_runtime_units_match_a_fresh_check() {
    verifies(Path::new(lsc_test_compiler::path()));
}

/// The harness's stage 1 (tests/support/lsc2_build.rs, `lsc2()`), which
/// the suites that build programs directly run thousands of times a run,
/// carries the checked runtime units too, so its builds decode them rather
/// than checking them: if it went back to an unbound build, every suite
/// would stay green and only CI's time would grow.
#[test]
fn the_harness_lsc2_carries_the_checked_runtime_units() {
    verifies(shared_lsc2::lsc2());
}

/// `compiler --embedded-units-verify HOST_TARGET` exits 0.
fn verifies(compiler: &Path) {
    let out = Command::new(compiler)
        .current_dir(root())
        .env("LSC_COMPILER", "lsc2")
        .args(["--embedded-units-verify", lsc_test_compiler::HOST_TARGET])
        .output()
        .unwrap();
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{}: {said}", compiler.display());
}
