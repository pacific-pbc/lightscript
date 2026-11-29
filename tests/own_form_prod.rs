//! lsc2's own build form, `lsc [flags] <file.lsc> -o <out>`, is a
//! prod build unless `--dev` or `--tests`, as `lsc build` is. Before, it
//! passed `prod: false` whatever its flags (compiler/lsc2/main.lsc), so
//! `--dev` meant one thing there and another in `lsc build`.
//!
//! The first test names the host's target (`HOST_TARGET`): the own form
//! defaults to `x86_64-linux` and `lsc build` to the host, so without it
//! the test could neither run the own form's program nor compare the two
//! off x86_64 Linux. There each form writes a file of the same name, in a
//! folder of its own, as a macOS build signs a program under its file's
//! name. The second test targets `arm64-macos` and `wasm32` from any host
//! and checks its refusals with one output path, which no build may write.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

// `HOST_TARGET` alone; lsc_test_compiler.rs loads its own copy.
#[path = "support/lsc2_build.rs"]
#[allow(unused_imports, clippy::duplicate_mod)]
mod lsc2_build;

use lsc2_build::HOST_TARGET;

use std::path::PathBuf;
use std::process::{Command, Output};

/// The `lsc` under test, run with `args`.
fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A new folder of this test's own under the target's temporary folder.
fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A program that calls `print`, and one that does not.
const PRINTS: &str = "fn main():\n  print(\"hi\")\n";
const QUIET: &str = "fn main[log]():\n  _ <= log.out(\"hi\")\n";

/// The own form and `lsc build` agree, without `--dev` and with it: both
/// refuse `print` the same way without it and write nothing; both build
/// and run it with `--dev`; and a program with no `print` builds to the
/// same bytes in both forms, and prod as dev.
#[test]
fn the_own_form_is_a_prod_build_unless_dev_as_lsc_build_is() {
    let dir = fresh("own-form-prod");
    let prints = dir.join("prints.lsc");
    std::fs::write(&prints, PRINTS).unwrap();
    let quiet = dir.join("quiet.lsc");
    std::fs::write(&quiet, QUIET).unwrap();
    let prints_arg = prints.to_str().unwrap();
    let quiet_arg = quiet.to_str().unwrap();
    std::fs::create_dir(dir.join("own")).unwrap();
    std::fs::create_dir(dir.join("built")).unwrap();
    let own = dir.join("own").join("program");
    let built = dir.join("built").join("program");
    let own_arg = own.to_str().unwrap();
    let built_arg = built.to_str().unwrap();
    let refusal = "`print` is for dev builds";

    // Without `--dev`: a prod build in both forms, which refuses `print`.
    let target = ["--target", HOST_TARGET];
    let own_prod = lsc(&[&target[..], &[prints_arg, "-o", own_arg]].concat());
    let build_prod = lsc(&[&["build"][..], &target, &[prints_arg, "-o", built_arg]].concat());
    for (form, out) in [("own form", &own_prod), ("lsc build", &build_prod)] {
        assert!(!out.status.success(), "{form} built `print` without --dev");
        assert!(text(&out.stderr).contains(refusal), "{form}: {}", text(&out.stderr));
    }
    assert!(!own.exists(), "the own form wrote a refused program");
    assert!(!built.exists(), "lsc build wrote a refused program");

    // With `--dev`: a dev build in both forms, which prints.
    for (words, exe) in [
        (vec!["--dev", "--target", HOST_TARGET, prints_arg, "-o", own_arg], &own),
        (vec!["build", "--dev", "--target", HOST_TARGET, prints_arg, "-o", built_arg], &built),
    ] {
        let out = lsc(&words);
        assert!(out.status.success(), "{words:?}: {}", text(&out.stderr));
        let ran = Command::new(exe).output().unwrap();
        assert_eq!(text(&ran.stdout), "hi\n", "{words:?}");
    }

    // A program with no `print`: the same program in both forms, and the
    // same prod and dev, so the own form builds it as it did before, when
    // it was always a dev build.
    let mut programs = Vec::new();
    for dev in [false, true] {
        let flag: &[&str] = if dev { &["--dev"] } else { &[] };
        let mut own_words = flag.to_vec();
        own_words.extend_from_slice(&target);
        own_words.extend_from_slice(&[quiet_arg, "-o", own_arg]);
        let mut build_words = vec!["build"];
        build_words.extend_from_slice(flag);
        build_words.extend_from_slice(&target);
        build_words.extend_from_slice(&[quiet_arg, "-o", built_arg]);
        for words in [&own_words, &build_words] {
            let out = lsc(words);
            assert!(out.status.success(), "{words:?}: {}", text(&out.stderr));
        }
        assert!(
            std::fs::read(&own).unwrap() == std::fs::read(&built).unwrap(),
            "dev {dev}: the own form and lsc build wrote different programs"
        );
        programs.push(std::fs::read(&own).unwrap());
    }
    assert!(programs[0] == programs[1], "the own form wrote different programs prod and dev");
}

/// A program with no `print` that lsc2's checker stands aside at
/// (compiler/lsc2/typer_receivers.lsc, `placeReceiver`; the source is
/// tests/compiler_lsc2_n9.rs's `FAMILY_NARROWED_GROW`): a changing method
/// on a field of a binding narrowed from a union holding an error family.
const STANDS_ASIDE: &str = "error interface Failure:\n  message: str\n\nerror struct Missing impl Failure:\n  message: str\n\nstruct In:\n  mut name: str\n\n  fn grow(mut self):\n    now self.name = self.name + \"+\"\n\nstruct H2:\n  mut inner: In\n  label: str\n\nfn makeH2(ok: bool) -> H2 | Failure:\n  if ok: return H2(inner: In(name: \"w1\" + \"w2\"), label: \"h\")\n  Missing(message: \"no\")\n\nfn main[log]():\n  x = makeH2(true)\n  if x is Failure: return\n  now x.inner.grow()\n  _ <= log.out(x.inner.name)\n";

/// N5's path goes on, where the checker stands aside, only in a dev build
/// that is not scheduled (compiler/lsc2/compile.lsc, `compile`): N5's
/// checker does not know prod, and N5 has no scheduler. Every native build
/// is scheduled now, arm64 macOS's too since then
/// (compiler/lsc2/units.lsc, `schedulesEveryProgram`). So for `--target
/// arm64-macos` the own form and `lsc build` fail at the checker's aside
/// with no N5 message, prod or dev, and write nothing; and `lsc build
/// --target wasm32`, whose `main` is never scheduled, takes N5's path in
/// a dev build, which refuses this program at its first form outside N5's
/// subset, and does not in a prod one. This runs on any host: lsc2 builds
/// for arm64 macOS and wasm32 from each.
#[test]
fn a_prod_own_form_build_takes_no_n5_path_where_the_checker_stands_aside() {
    let dir = fresh("own-form-aside");
    let source = dir.join("aside.lsc");
    std::fs::write(&source, STANDS_ASIDE).unwrap();
    let source_arg = source.to_str().unwrap();
    let out = dir.join("aside");
    let out_arg = out.to_str().unwrap();
    let mac = ["--target", "arm64-macos"];
    // The aside's form, which the own form says as `lsc2 stands aside: ...`
    // and `lsc build` as `lsc does not support ... yet`.
    let aside = "`now x.inner.grow(...)` on a field of `x`, which a test narrowed from `Failure | H2`";

    let wasm = ["build", "--target", "wasm32"];
    for words in [
        [&mac[..], &[source_arg, "-o", out_arg]].concat(),
        [&["build"][..], &mac, &[source_arg, "-o", out_arg]].concat(),
        [&["--dev"][..], &mac, &[source_arg, "-o", out_arg]].concat(),
        [&["build", "--dev"][..], &mac, &[source_arg, "-o", out_arg]].concat(),
        [&wasm[..], &[source_arg, "-o", out_arg]].concat(),
    ] {
        let built = lsc(&words);
        let stderr = text(&built.stderr);
        assert!(!built.status.success(), "{words:?} built it");
        assert!(stderr.contains(aside), "{words:?}: {stderr}");
        assert!(!stderr.contains("N5"), "{words:?}: N5's path ran: {stderr}");
        assert!(!out.exists(), "{words:?} wrote {}", out.display());
    }

    let dev = lsc(&[&["build", "--dev", "--target", "wasm32"][..], &[source_arg, "-o", out_arg]].concat());
    let stderr = text(&dev.stderr);
    assert!(!dev.status.success(), "wasm32 --dev: N5's path built it");
    assert!(stderr.contains("N5 does not support"), "wasm32 --dev: N5's path did not run: {stderr}");
    assert!(!out.exists(), "wasm32 --dev wrote {}", out.display());
}
