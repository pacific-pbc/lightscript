//! lsc2 as the `lsc` command line (compiler/lsc/driver.lsc): `lsc2 build`, `--version` and
//! `--help` take lsc's words and flags, so lsc2 can ship as `lsc`.
//!
//! 1. `lsc build` refuses each bad command line, with exit status 1.
//! 2. It makes a prod build unless `--dev`: a prod build refuses `print`.
//! 3. Several sources form one root module, as in lsc, and a single file
//!    builds to its own name without `-o`; on x86_64 Linux the programs
//!    print what they should.
//! 4. `lsc check` takes several sources too.
//! 5. It refuses what lsc refuses at build time: a program that uses
//!    `camera`, and a folder named like a `--dep` dependency. It
//!    takes `--unstable-macos-camera` as lsc does, for arm64 macOS alone
//!    (the macOS camera opt-in).
//! 6. Where lsc2 differs on purpose it says so: `--opt-level` is gone
//!    (docs/upgrading/2026-11.md, N43), and `lsc msl` says to use lsc's
//!    last Rust release.
//! 7. The parity gaps: the output's name counts imported files, a
//!    budget over physical memory is refused, mixed absolute and relative
//!    sources share lsc's root, a build that passes prints its warnings, a
//!    node build takes `--dep`, and no build writes over a file it read.
//! 8. `lsc2 build` takes lsc2's `--regalloc on|off`, which lsc has no flag
//!    for, so `lsc build --regalloc off` can build a program without the
//!    register allocator once lsc2 ships as `lsc`.
//! 9. Both build forms, `build -o` and lsc's own `<source> -o`, write a new
//!    file and rename it over the output, so a build over a running program
//!    works.
//! 10. A macOS program's ad-hoc signature is named for its output file, as
//!     Apple's ld64 names it (`-o build/app` gives `Identifier=app`), in
//!     both build forms and from the build cache, which keeps no name.
//! 11. `LSC_ALLOC_REPORT=<function>` prints that function's allocation
//!     report (compiler/lsc/alloc_report.lsc) on a build whose executable
//!     the build cache holds: it skips only the executable's lookup, and
//!     the executable is the same bytes.
//!
//! Its comparisons with the Rust lsc, byte for byte, went with the Rust
//! lsc's sources; each test keeps its own checks of
//! lsc2.

#[path = "support/sha256.rs"]
mod sha256;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-driver")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Every refusal these builds take runs the old scans too and fails where
/// they differ from the fast ones (`LSC_REFUSAL_SCANS=verify`).
fn lsc_in(directory: &Path, args: &[&str]) -> Output {
    let got = Command::new(lsc_bound())
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_REFUSAL_SCANS", "verify")
        .args(args)
        .checked_output();
    // A refusal where the fast and the old scans differ is also a refusal
    // with a status of 1, so no case's exit status shows it.
    let stderr = text(&got.stderr);
    assert!(!stderr.contains("LSC_REFUSAL_SCANS=verify"), "{args:?}: {stderr}");
    got
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Whether the programs lsc builds run here: lsc builds for this host,
/// and the tests run its programs on x86_64 Linux.
fn runs_here() -> bool {
    cfg!(all(target_os = "linux", target_arch = "x86_64"))
}

/// `--version` prints lsc's version, and `--help` starts with lsc's guide
/// line.
#[test]
fn version_and_help() {
    let directory = scratch("version");
    let version = lsc_in(&directory, &["--version"]);
    assert!(version.status.success());
    assert_eq!(text(&version.stdout), "lsc 0.1.0\n");
    assert!(version.stderr.is_empty());
    let help = lsc_in(&directory, &["--help"]);
    assert!(text(&help.stdout).starts_with("New to LightScript? `lsc doc guide`"), "{}", text(&help.stdout));
}

/// Each bad `build` command line: lsc refuses it and exits 1.
#[test]
fn build_refuses_bad_command_lines_as_lsc_does() {
    let directory = scratch("refusals");
    std::fs::write(directory.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    std::fs::write(directory.join("b.lsc"), "fn helper() -> int:\n  1\n").unwrap();
    std::fs::create_dir_all(directory.join("dep")).unwrap();
    std::fs::create_dir_all(directory.join("d")).unwrap();
    std::fs::write(directory.join("d/a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    let cases: &[&[&str]] = &[
        &["build", "a.lsc", "--memory"],
        &["build", "a.lsc", "--memory", "0"],
        &["build", "a.lsc", "--memory=12tb"],
        &["build", "a.lsc", "--stack", "1.5mb"],
        &["build", "a.lsc", "-o"],
        &["build", "a.lsc", "b.lsc"],
        &["build", "--main", "a.lsc"],
        &["build", "--target", "node", "--main", "--main", "a.lsc"],
        &["build", "--lib", "a.lsc"],
        &["build", "--dev", "--dev", "a.lsc"],
        &["build", "--timings", "--timings", "a.lsc"],
        &["build", "--target", "node", "--memory", "1mb", "a.lsc"],
        &["build", "--target"],
        &["build", "--target", "node", "--target", "node", "a.lsc"],
        &["build", "--dep", "x", "a.lsc"],
        &["build", "--dep", "Bad=dep", "a.lsc"],
        &["build", "--dep", "d=nowhere", "a.lsc"],
        &["build", "--dep", "d=dep", "--dep=d=dep", "a.lsc"],
        &["build", "a.lsc", "-o", "a.lsc"],
        &["build", "d/a.lsc", "-o", "d/./a.lsc"],
        &["build", "d/a.lsc", "-o", "d//a.lsc"],
        // A word lsc does not take prints lsc's usage.
        &["build", "a.lsc", "--nosuch"],
        &["build"],
        // A budget over the build machine's physical memory, before any
        // source is read: the memory's first.
        &["build", "a.lsc", "--memory", "1_000_000_gib"],
        &["build", "a.lsc", "--stack=1_000_000_gib"],
        &["build", "--stack", "1_000_000_gib", "--memory", "1_000_000_gib", "nowhere.lsc"],
    ];
    for args in cases {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
    }
    // A budget within it builds.
    let got =
        lsc_in(&directory, &["build", "a.lsc", "--memory", "64_mib", "--stack", "16_mib", "-o", "budgeted"]);
    assert!(got.status.success(), "{}", text(&got.stderr));
}

/// Without `-o`, a build names its output after its one file, as lsc
/// does, counting the files its imports bring, a carried library's too:
/// a program of several files needs `-o`.
#[test]
fn build_names_its_output_after_its_one_file() {
    let directory = scratch("default-out");
    let main = "import util\n\nfn main[log]():\n  log(f'${util.one()}')\n";
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/u.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    std::fs::create_dir_all(directory.join("app/util")).unwrap();
    std::fs::write(directory.join("app/main.lsc"), main).unwrap();
    std::fs::write(directory.join("app/util/u.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    std::fs::write(
        directory.join("carried.lsc"),
        "import lsc/path\n\nfn main[log]():\n  log(path.clean(\"a//b\"))\n",
    )
    .unwrap();
    // An import that names nothing brings no file: the build goes on to
    // its error.
    std::fs::write(directory.join("nothing.lsc"), "import nowhere\n\nfn main[log]():\n  log(\"x\")\n")
        .unwrap();
    std::fs::write(directory.join("bad.lsc"), "fn main[log]():\n  log(1 + \"x\")\n").unwrap();
    for args in [
        &["build", "main.lsc"][..],
        &["build", "app"][..],
        &["build", "carried.lsc"][..],
        &["build", "--target", "node", "main.lsc"][..],
        &["build", "bad.lsc"][..],
        &["build", "missing.lsc"][..],
        &["build", "main.lsc", "missing.lsc"][..],
    ] {
        let got = lsc_in(&directory, args);
        assert!(!got.status.success(), "lsc {args:?} built it");
    }
    let got = lsc_in(&directory, &["build", "nothing.lsc"]);
    assert_eq!(got.status.code(), Some(1), "{}", text(&got.stderr));
    for name in ["main", "app/main", "carried", "nothing", "bad", "missing", "main.mjs"] {
        assert!(!directory.join(name).exists(), "a build wrote {name}");
    }
    std::fs::write(directory.join("alone.lsc"), "fn main[log]():\n  log(\"alone\")\n").unwrap();
    let got = lsc_in(&directory, &["build", "alone.lsc"]);
    assert!(got.status.success(), "{}", text(&got.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("alone")).checked_output();
        assert_eq!(text(&ran.stdout), "alone\n");
    }
}

/// A build of several files without `-o` gives lsc's catalog error before
/// it asks for `-o`, as lsc checks the read overrides once the program
/// links, before it names its output: an override the list does not
/// list, with no list and with an empty one; an entry whose effects
/// differ; an entry with no override; and a list that does not parse.
/// Where the list matches, the build asks for `-o`, as lsc's does.
#[test]
fn build_checks_the_catalog_before_it_asks_for_out() {
    let shop = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/catalog/shop");
    let entry = |op: &str, effects: &str| {
        format!("[[override]]\nop = \"{op}\"\neffects = \"{effects}\"\nreview = \"#1\"\n")
    };
    let lists = [
        ("none", None),
        ("empty", Some(String::new())),
        ("effects", Some(entry("orders.rate", "sensitive"))),
        ("stale", Some(format!("{}{}", entry("orders.rate", "read"), entry("orders.gone", "read")))),
        ("parse", Some("[[override]]\nop = orders.rate\n".to_string())),
        ("listed", Some(entry("orders.rate", "read"))),
    ];
    for (name, list) in lists {
        let directory = scratch(&format!("catalog-{name}"));
        std::fs::create_dir_all(directory.join("orders")).unwrap();
        std::fs::copy(shop.join("main.lsc"), directory.join("main.lsc")).unwrap();
        std::fs::copy(shop.join("orders/orders.lsc"), directory.join("orders/orders.lsc")).unwrap();
        if let Some(text) = list {
            std::fs::write(directory.join("catalog-read-overrides.toml"), text).unwrap();
        }
        for args in [&["build", "main.lsc"][..], &["build", "--target", "node", "main.lsc"][..]] {
            let got = lsc_in(&directory, args);
            assert_eq!(got.status.code(), Some(1), "{name} {args:?}");
            let said = text(&got.stderr);
            assert_eq!(said.contains("needs `-o <out>`"), name == "listed", "{name} {args:?}: {said}");
        }
        for out in ["main", "main.mjs"] {
            assert!(!directory.join(out).exists(), "{name}: a build wrote {out}");
        }
    }
}

/// Sources that mix a relative and an absolute path share lsc's root, the
/// folder that holds them as the file system names it (src/sources.rs,
/// `package_root`), so an import resolves
/// from there, not from the working directory.
#[test]
fn mixed_sources_share_lscs_root() {
    let directory = scratch("mixed-root");
    std::fs::create_dir_all(directory.join("src/util")).unwrap();
    std::fs::write(
        directory.join("src/a.lsc"),
        "import util\n\nfn main[log]():\n  log(f'${util.one()} ${two()}')\n",
    )
    .unwrap();
    std::fs::write(directory.join("src/b.lsc"), "fn two() -> int:\n  2\n").unwrap();
    std::fs::write(directory.join("src/util/u.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    let absolute = directory.join("src/b.lsc");
    let absolute = absolute.to_str().unwrap();
    let got = lsc_in(&directory, &["build", "src/a.lsc", absolute, "-o", "lsc-mixed"]);
    assert!(got.status.success(), "lsc: {}", text(&got.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("lsc-mixed")).checked_output();
        assert_eq!(text(&ran.stdout), "1 2\n");
    }
}

/// An unused `task?` is warned of, as an unused `fs?` is.
#[test]
fn an_unused_optional_task_is_warned_of() {
    let directory = scratch("unused-task-optional");
    std::fs::write(
        directory.join("u.lsc"),
        "fn g[task?, log]():\n  log(\"x\")\n\nfn main[log, task]():\n  g()\n",
    )
    .unwrap();
    let got = lsc_in(&directory, &["check", "u.lsc"]);
    assert!(got.status.success(), "{}", text(&got.stderr));
    assert!(
        text(&got.stderr).contains("warning: `g` holds `task?` and never uses it: write `fn g[log](...)`"),
        "{}",
        text(&got.stderr)
    );
}

/// An entry named with its module's files, where the module's folder holds
/// a test file, as a shell glob names them (`lsc check main.lsc shapes/*.lsc`):
/// the test file is the module's, which `lsc test shapes` runs, so the check
/// leaves it out with the module's files, not keeping it as a root source
/// that names functions only the module holds. With
/// `--tests` it stays a root source, as on main, so the check fails loudly
/// rather than skipping a file the user named; and a test file named with
/// nothing folded from its folder is still read, as on main.
#[test]
fn a_modules_test_file_named_with_its_files_is_the_modules() {
    let directory = scratch("folded-test-file");
    std::fs::create_dir_all(directory.join("shapes")).unwrap();
    std::fs::write(directory.join("main.lsc"), "import shapes\n\nfn main[log]():\n  log(shapes.label())\n")
        .unwrap();
    std::fs::write(directory.join("shapes/label.lsc"), "pub fn label() -> str:\n  \"l\"\n").unwrap();
    std::fs::write(directory.join("shapes/point.lsc"), "pub fn point() -> int:\n  1\n").unwrap();
    std::fs::write(
        directory.join("shapes/label.test.lsc"),
        "describe \"label\":\n  it \"is l\":\n    if label() != \"l\": return null\n",
    )
    .unwrap();
    let got = lsc_in(
        &directory,
        &["check", "main.lsc", "shapes/label.lsc", "shapes/label.test.lsc", "shapes/point.lsc"],
    );
    assert!(got.status.success(), "lsc check with the test file: {}", text(&got.stderr));
    let built = lsc_in(
        &directory,
        &[
            "build",
            "main.lsc",
            "shapes/label.lsc",
            "shapes/label.test.lsc",
            "shapes/point.lsc",
            "-o",
            "folded",
        ],
    );
    assert!(built.status.success(), "lsc build with the test file: {}", text(&built.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("folded")).checked_output();
        assert_eq!(text(&ran.stdout), "l\n");
    }
    let unfolded = [
        (
            vec![
                "check",
                "--tests",
                "main.lsc",
                "shapes/label.lsc",
                "shapes/label.test.lsc",
                "shapes/point.lsc",
            ],
            "with --tests",
        ),
        (vec!["check", "main.lsc", "shapes/label.test.lsc"], "with no module file named"),
    ];
    for (words, why) in unfolded {
        let kept = lsc_in(&directory, &words);
        let said = text(&kept.stderr);
        assert!(!kept.status.success(), "{why}: the test file is read and fails: {said}");
        assert!(said.contains("shapes/label.test.lsc"), "{why}: names the test file: {said}");
    }
}

/// A build that passes prints its warnings on standard error: a file's, a
/// program of modules' at each file, and a node build's.
#[test]
fn build_prints_its_warnings_as_lsc_does() {
    let directory = scratch("warnings");
    std::fs::write(
        directory.join("w.lsc"),
        "fn read_value() -> int:\n  someValue = 3.bitAnd(1)\n  someValue\n\nfn tick[clock, log]():\n  log(\"t\")\n\nfn main[log]():\n  log(f'${read_value()}')\n",
    )
    .unwrap();
    std::fs::create_dir_all(directory.join("app")).unwrap();
    std::fs::create_dir_all(directory.join("dep/data_mod")).unwrap();
    std::fs::write(
        directory.join("app/main.lsc"),
        "import dep_pkg/data_mod as data\n\nfn main[log]():\n  log(f'${data.read_value()}')\n",
    )
    .unwrap();
    std::fs::write(directory.join("dep/data_mod/a.lsc"), "pub fn alreadyCamel() -> int: 1\n").unwrap();
    std::fs::write(
        directory.join("dep/data_mod/b.lsc"),
        "pub fn read_value() -> int:\n  someValue = 3.bitAnd(1)\n  someValue\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("lib.lsc"),
        "pub fn read_value() -> int:\n  1\n\nfn tick[clock, log]():\n  log(\"t\")\n",
    )
    .unwrap();
    for (args, out) in [
        (&["build", "w.lsc", "-o"][..], "w"),
        (&["build", "app", "--dep", "dep_pkg=dep", "-o"][..], "app"),
        (&["build", "--target", "node", "lib.lsc", "-o"][..], "lib"),
        (&["build", "--target", "node", "--main", "--dep", "dep_pkg=dep", "app", "-o"][..], "node-app"),
    ] {
        let lsc_out = format!("lsc-{out}");
        let got = lsc_in(&directory, &[args, &[lsc_out.as_str()][..]].concat());
        assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
        assert!(text(&got.stderr).contains(": warning: "), "{args:?}: {}", text(&got.stderr));
        // The native build's file and the node build's library each hold
        // `tick[clock, log]`, which never uses `clock`.
        if out == "w" || out == "lib" {
            let unused = "`tick` holds `clock` and never uses it";
            assert!(text(&got.stderr).contains(unused), "{args:?}: {}", text(&got.stderr));
        }
        assert!(got.stdout.is_empty(), "{args:?}: {}", text(&got.stdout));
    }
}

/// A node build of a library, which has no `main`, without `--main` builds
/// it.
#[test]
fn build_of_a_library_says_how_to_build_one() {
    let directory = scratch("no-main");
    std::fs::write(directory.join("lib.lsc"), "pub fn one() -> int:\n  1\n").unwrap();
    let got = lsc_in(&directory, &["build", "--target", "node", "lib.lsc", "-o", "lib-out"]);
    assert!(got.status.success(), "{}", text(&got.stderr));
    assert!(directory.join("lib-out.mjs").exists());
}

/// A node build takes `--dep`, as lsc's does, and writes a module, its map
/// and, for a library, its declarations: a program, and a
/// library whose root exports a function that calls the dependency. A file
/// that imports nothing meets lsc's `--dep` refusals too, with or without
/// `-o`.
#[test]
fn node_build_takes_dependencies() {
    let directory = scratch("node-dep");
    std::fs::create_dir_all(directory.join("app")).unwrap();
    std::fs::create_dir_all(directory.join("lib")).unwrap();
    std::fs::create_dir_all(directory.join("dep/data_mod")).unwrap();
    std::fs::write(
        directory.join("app/main.lsc"),
        "import dep_pkg/data_mod as data\n\nfn main[log]():\n  log(f'${data.readValue()}')\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("lib/main.lsc"),
        "import dep_pkg/data_mod as data\n\npub fn current() -> int:\n  data.readValue()\n",
    )
    .unwrap();
    std::fs::write(directory.join("dep/data_mod/a.lsc"), "pub fn readValue() -> int: 7\n").unwrap();
    for (root, main, name) in [("app", true, "app-main"), ("app", false, "app"), ("lib", false, "lib")] {
        let args = |out: &str| {
            let mut args = vec!["build".to_string(), "--target".to_string(), "node".to_string()];
            if main {
                args.push("--main".to_string());
            }
            args.extend(["--dep=dep_pkg=dep", root, "-o", out].map(String::from));
            args
        };
        let out = format!("lsc-{name}");
        let got = lsc_in(&directory, &args(&out).iter().map(String::as_str).collect::<Vec<_>>());
        assert!(got.status.success(), "lsc {name}: {}", text(&got.stderr));
        for extension in ["mjs", "mjs.map", "d.mts", "d.ts"] {
            // Every build writes its map, every library its `.d.mts`, a
            // program none; none a `.d.ts`.
            let written = extension == "mjs" || extension == "mjs.map" || (extension == "d.mts" && !main);
            assert_eq!(
                directory.join(format!("{out}.{extension}")).exists(),
                written,
                "{name}: .{extension}"
            );
        }
    }
    assert!(directory.join("lsc-lib.d.mts").exists(), "lsc wrote no declarations");
    std::fs::write(directory.join("alone.lsc"), "fn main():\n  pass\n").unwrap();
    for args in [
        &["build", "--target", "node", "--dep=dep=dep", "alone.lsc", "-o", "alone-out"][..],
        &["build", "--target", "node", "--dep=dep=dep", "alone.lsc"][..],
        &["build", "--dep=dep=dep", "alone.lsc", "-o", "alone-out"][..],
    ] {
        let got = lsc_in(&directory, args);
        assert!(!got.status.success(), "{args:?}: lsc built it");
    }
    for name in ["alone-out", "alone-out.mjs", "alone", "alone.mjs"] {
        assert!(!directory.join(name).exists(), "a build wrote {name}");
    }
}

/// No build writes over a file it read, by any name: not another
/// spelling of a source's path, a symbolic or a hard link to it, a file
/// inside a directory source, nor an imported module's file; nor its
/// `.ll`, nor a node build's `.mjs` or `.d.mts`. lsc refuses each, and
/// every file is as it was.
#[test]
fn build_never_writes_over_a_source() {
    let directory = scratch("over");
    let source = "fn main[log]():\n  log(\"a\")\n";
    std::fs::write(directory.join("a.lsc"), source).unwrap();
    std::os::unix::fs::symlink("a.lsc", directory.join("link.lsc")).unwrap();
    std::fs::hard_link(directory.join("a.lsc"), directory.join("hard")).unwrap();
    let main = "import util\n\nfn main[log]():\n  log(f'${util.one()}')\n";
    let util = "pub fn one() -> int:\n  1\n";
    std::fs::create_dir_all(directory.join("app/util")).unwrap();
    std::fs::write(directory.join("app/main.lsc"), main).unwrap();
    std::fs::write(directory.join("app/util/u.lsc"), util).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    std::fs::write(directory.join("util/u.lsc"), util).unwrap();
    std::fs::write(directory.join("extra.lsc"), "fn helper() -> int:\n  1\n").unwrap();
    // A source with a warning: lsc prints it, then refuses.
    let warned = "fn read_value() -> int:\n  1\n\nfn main[log]():\n  log(f'${read_value()}')\n";
    std::fs::write(directory.join("w.lsc"), warned).unwrap();
    std::fs::hard_link(directory.join("w.lsc"), directory.join("w-out.ll")).unwrap();
    // A node build writes `<out>.mjs`, and a library's `<out>.d.mts`.
    std::fs::hard_link(directory.join("a.lsc"), directory.join("hard.mjs")).unwrap();
    std::os::unix::fs::symlink("a.lsc", directory.join("link.mjs")).unwrap();
    std::fs::write(directory.join("lib.lsc"), util).unwrap();
    std::fs::hard_link(directory.join("lib.lsc"), directory.join("lib-out.d.mts")).unwrap();
    // A package's manifest and a folder's deps.lsc are files the build
    // reads too.
    let manifest = "Package(name: \"pacific/over\", version: \"0.1.0\", capabilities: [log])\n";
    std::fs::create_dir_all(directory.join("pkg")).unwrap();
    std::fs::write(directory.join("pkg/package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("pkg/main.lsc"), source).unwrap();
    std::fs::write(directory.join("pkg/b.lsc"), "fn helper() -> int:\n  1\n").unwrap();
    std::fs::create_dir_all(directory.join("listed")).unwrap();
    std::fs::write(directory.join("listed/deps.lsc"), "[]\n").unwrap();
    std::fs::write(directory.join("listed/main.lsc"), source).unwrap();
    for args in [
        &["build", "a.lsc", "-o", "./a.lsc"][..],
        &["build", "a.lsc", "-o", "link.lsc"][..],
        &["build", "a.lsc", "-o", "hard"][..],
        &["build", "app", "-o", "app/main.lsc"][..],
        &["build", "app", "-o", "app/util/u.lsc"][..],
        &["build", "main.lsc", "-o", "util/u.lsc"][..],
        &["build", "main.lsc", "extra.lsc", "-o", "util/u.lsc"][..],
        &["build", "w.lsc", "-o", "./w.lsc"][..],
        &["build", "w.lsc", "-o", "w-out"][..],
        &["build", "--target", "node", "a.lsc", "-o", "hard"][..],
        &["build", "--target", "node", "a.lsc", "-o", "link"][..],
        &["build", "--target", "node", "lib.lsc", "-o", "lib-out"][..],
        &["build", "pkg", "-o", "pkg/package.lsc"][..],
        &["build", "pkg/main.lsc", "-o", "pkg/package.lsc"][..],
        &["build", "pkg/main.lsc", "pkg/b.lsc", "-o", "pkg/package.lsc"][..],
        &["build", "listed", "-o", "listed/deps.lsc"][..],
    ] {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "{args:?}");
        assert!(
            text(&got.stderr).ends_with(" would overwrite it; pass `-o <out>`\n"),
            "{args:?}: {}",
            text(&got.stderr)
        );
    }
    for (file, kept) in [
        ("a.lsc", source),
        ("hard", source),
        ("hard.mjs", source),
        ("app/main.lsc", main),
        ("app/util/u.lsc", util),
        ("main.lsc", main),
        ("util/u.lsc", util),
        ("w.lsc", warned),
        ("lib.lsc", util),
        ("pkg/package.lsc", manifest),
        ("listed/deps.lsc", "[]\n"),
    ] {
        assert_eq!(std::fs::read_to_string(directory.join(file)).unwrap(), kept, "{file}");
    }
    assert!(!directory.join("lib-out.mjs").exists(), "a refused build wrote lib-out.mjs");
    // Where no output is a file the build read, it builds.
    let built = lsc_in(&directory, &["build", "a.lsc", "-o", "a-out"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert!(directory.join("a-out").exists());
}

/// Both build forms, `build <source> -o <out>` and lsc's own `<source> -o
/// <out>`, put the program in a new file beside `<out>` and rename it over
/// (driver.lsc, `writeProgram`), never into `<out>` in place. So a program
/// still running from `<out>` keeps running, and its next start runs the
/// new build. Linux refuses to open a running program for writing
/// (ETXTBSY), and on Linux 6.17 and later a
/// program that has just ended can stay so for a few ms. On macOS, a signed
/// program changed in place is killed at its next start. Until a fix,
/// lsc's own form wrote in place and failed here with `OtherIoError: I/O
/// failed` at main.lsc:610. The program is held running, not run and waited
/// for, so the test is the same on each kernel that refuses to write a
/// running program, as both CI kernels (6.8 and 7.0) do: no sleep and no
/// retry.
#[test]
fn a_build_over_a_running_program_replaces_it() {
    /// The program the test holds running: killed and waited for when the
    /// test stops early, so a failed assertion leaves no child behind.
    struct Held(std::process::Child);
    impl Drop for Held {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    if !runs_here() {
        return;
    }
    let directory = scratch("running");
    // It says it runs, then waits for its standard input to end.
    let held = "fn main[stdio, log]():\n  log(\"running\")\n  while chunk <:= stdio.input.read(max: 65536):\n    if chunk is IoError: return\n";
    std::fs::write(directory.join("held.lsc"), held).unwrap();
    std::fs::write(directory.join("next.lsc"), "fn main[log]():\n  log(\"next\")\n").unwrap();
    for (out, args) in
        [("own", &["next.lsc", "-o", "own"][..]), ("built", &["build", "next.lsc", "-o", "built"][..])]
    {
        let first = lsc_in(&directory, &["build", "held.lsc", "-o", out]);
        assert!(first.status.success(), "{out}: {}", text(&first.stderr));
        let mut running = Held(
            Command::new(directory.join(out)).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap(),
        );
        // The read and the wait each have a deadline, as nextest sets none:
        // a program that never says it runs, or never
        // ends, fails the test, and `Held` stops it.
        let deadline = std::time::Duration::from_secs(30);
        let stdout = running.0.stdout.take().unwrap();
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut said = String::new();
            let read = BufReader::new(stdout).read_line(&mut said).map(|_| said);
            let _ = sent.send(read);
        });
        let said = got.recv_timeout(deadline).unwrap_or_else(|_| panic!("{out}: no line in 30 s")).unwrap();
        assert_eq!(said, "running\n", "{out}");
        let over = lsc_in(&directory, args);
        drop(running.0.stdin.take());
        let waited = std::time::Instant::now();
        let ended = loop {
            if let Some(ended) = running.0.try_wait().unwrap() {
                break ended;
            }
            assert!(waited.elapsed() < deadline, "{out}: the program that ran on had not ended in 30 s");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(over.status.success(), "{args:?} over a running {out}: {}", text(&over.stderr));
        assert!(ended.success(), "{out}: the program that ran on ended with {ended}");
        let ran = Command::new(directory.join(out)).checked_output();
        assert_eq!(text(&ran.stdout), "next\n", "{out}");
    }
}

/// lsc's own form, `<source> -o <out>`, writes its output as `build -o`
/// does (driver.lsc, `writeProgram`): through a link at
/// `<out>`, which stays a link; never into a folder that `-o dir/` names;
/// with no `.<out>.lsc-<pid>` left beside `<out>`; and a build that fails
/// leaves `<out>` whole.
#[test]
fn the_own_form_writes_its_output_as_build_does() {
    if !runs_here() {
        return;
    }
    let directory = scratch("own-output");
    std::fs::write(directory.join("next.lsc"), "fn main[log]():\n  log(\"next\")\n").unwrap();
    std::fs::write(directory.join("broken.lsc"), "fn main[log]():\n  log(missing)\n").unwrap();
    let names = |dir: &Path| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    // Through a link: the file it leads to gets the program.
    std::fs::create_dir(directory.join("bin")).unwrap();
    std::os::unix::fs::symlink("bin/real", directory.join("link-out")).unwrap();
    let built = lsc_in(&directory, &["next.lsc", "-o", "link-out"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let link = std::fs::symlink_metadata(directory.join("link-out")).unwrap();
    assert!(link.file_type().is_symlink(), "the link was replaced");
    assert_eq!(text(&Command::new(directory.join("bin/real")).checked_output().stdout), "next\n");
    assert_eq!(names(&directory.join("bin")), ["real"], "a file was left beside the output");
    // No temporary file is left beside a plain output.
    let built = lsc_in(&directory, &["next.lsc", "-o", "own"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let left: Vec<String> = names(&directory).into_iter().filter(|n| n.starts_with(".own.lsc-")).collect();
    assert_eq!(left, Vec::<String>::new());
    // `-o dir/` asks for a folder, where the program is a file: refused,
    // and nothing is written in it or beside it.
    std::fs::create_dir(directory.join("folder")).unwrap();
    let refused = lsc_in(&directory, &["next.lsc", "-o", "folder/"]);
    assert!(!refused.status.success(), "`-o folder/` built");
    assert!(
        text(&refused.stderr).contains("cannot write folder/: is a directory"),
        "{}",
        text(&refused.stderr)
    );
    assert_eq!(names(&directory.join("folder")), Vec::<String>::new());
    assert!(!names(&directory).iter().any(|n| n.starts_with(".folder.lsc-")));
    // A build that fails leaves the output it would have replaced whole.
    let before = std::fs::read(directory.join("own")).unwrap();
    let failed = lsc_in(&directory, &["broken.lsc", "-o", "own"]);
    assert!(!failed.status.success(), "broken.lsc built");
    assert!(std::fs::read(directory.join("own")).unwrap() == before, "a failed build changed `own`");
    assert_eq!(text(&Command::new(directory.join("own")).checked_output().stdout), "next\n");
}

/// The own form's `writeProgram` (driver.lsc) creates its
/// temporary `.<out>.lsc-<pid>` new. So a hard link already at that name
/// is not written through, as main's truncate-and-reuse wrote through it,
/// and nothing already there is removed after: the build takes the next
/// name, `.<out>.lsc-<pid>-1`, and leaves none of its own behind. It also
/// refuses an `<out>` that is there and is no regular file (a FIFO, a
/// folder named without a trailing `/`), which the rename would replace.
/// The clash is made by a shell that then becomes lsc with `exec`, so
/// `$$` is lsc's pid.
#[test]
fn the_own_form_creates_its_temporary_new_and_refuses_a_non_regular_output() {
    if !runs_here() {
        return;
    }
    let directory = scratch("own-temporary");
    std::fs::write(directory.join("next.lsc"), "fn main[log]():\n  log(\"next\")\n").unwrap();
    std::fs::write(directory.join("victim"), "keep\n").unwrap();
    let clashed = Command::new("sh")
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(["-c", "ln victim \".clash.lsc-$$\" && exec \"$0\" \"$@\""])
        .arg(lsc_bound())
        .args(["next.lsc", "-o", "clash"])
        .checked_output();
    assert!(clashed.status.success(), "{}", text(&clashed.stderr));
    assert_eq!(text(&Command::new(directory.join("clash")).checked_output().stdout), "next\n");
    assert_eq!(
        std::fs::read_to_string(directory.join("victim")).unwrap(),
        "keep\n",
        "the hard link at the temporary name was written through"
    );
    let left: Vec<String> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".clash.lsc-"))
        .collect();
    assert_eq!(left.len(), 1, "the hard link was removed, or a temporary was left: {left:?}");
    assert_eq!(std::fs::read_to_string(directory.join(&left[0])).unwrap(), "keep\n");
    // All 16 names taken: refused, naming the first, with each of them
    // left as it was and no `clash2` written.
    let taken = "i=1; while [ $i -le 15 ]; do printf 'taken %s\\n' $i > \".clash2.lsc-$$-$i\"; i=$((i+1)); done; printf 'first\\n' > \".clash2.lsc-$$\"; exec \"$0\" \"$@\"";
    let full = Command::new("sh")
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .args(["-c", taken])
        .arg(lsc_bound())
        .args(["next.lsc", "-o", "clash2"])
        .checked_output();
    assert!(!full.status.success(), "a build with every temporary name taken built");
    assert!(text(&full.stderr).contains("and the 15 names after it are taken"), "{}", text(&full.stderr));
    assert!(!directory.join("clash2").exists(), "`clash2` was written");
    let mut kept: Vec<(String, String)> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".clash2.lsc-"))
        .map(|name| {
            let bytes = std::fs::read_to_string(directory.join(&name)).unwrap();
            (name, bytes)
        })
        .collect();
    kept.sort();
    assert_eq!(kept.len(), 16, "{kept:?}");
    for (name, bytes) in &kept {
        let want = match name.matches('-').count() {
            1 => "first\n".to_string(),
            _ => format!("taken {}\n", name.rsplit('-').next().unwrap()),
        };
        assert_eq!(bytes, &want, "{name} was changed");
    }
    // A FIFO at `<out>`: refused, and still a FIFO.
    let made = Command::new("mkfifo").arg(directory.join("pipe")).checked_output();
    assert!(made.status.success(), "mkfifo: {}", text(&made.stderr));
    let refused = lsc_in(&directory, &["next.lsc", "-o", "pipe"]);
    assert!(!refused.status.success(), "`-o pipe` built");
    assert!(
        text(&refused.stderr).contains("cannot write pipe: not a regular file"),
        "{}",
        text(&refused.stderr)
    );
    use std::os::unix::fs::FileTypeExt;
    assert!(
        std::fs::symlink_metadata(directory.join("pipe")).unwrap().file_type().is_fifo(),
        "the FIFO was replaced"
    );
    // A folder named without a trailing `/`: refused, and left as it was.
    std::fs::create_dir(directory.join("folder")).unwrap();
    let refused = lsc_in(&directory, &["next.lsc", "-o", "folder"]);
    assert!(!refused.status.success(), "`-o folder` built");
    assert!(
        text(&refused.stderr).contains("cannot write folder: is a directory"),
        "{}",
        text(&refused.stderr)
    );
    assert!(directory.join("folder").is_dir());
    assert!(!std::fs::read_dir(&directory).unwrap().any(|e| {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        name.starts_with(".pipe.lsc-") || name.starts_with(".folder.lsc-")
    }));
}

/// `lsc build --target js` writes a library module, its map and its
/// `.d.mts`, and no `.d.ts`; and lsc2 makes lsc's refusals, with nothing
/// written: `--main` with `js`, an older lsc's `<out>.d.ts` beside a
/// library, and a library's `<out>.d.mts` beside a program.
#[test]
fn js_build_and_its_refusals_match_lsc() {
    let directory = scratch("js-target");
    std::fs::write(directory.join("lib.lsc"), "pub fn greet(name: str) -> str:\n  \"hi \" + name\n").unwrap();
    std::fs::write(directory.join("app.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    let got = lsc_in(&directory, &["build", "--target", "js", "lib.lsc", "-o", "lsc-js"]);
    assert!(got.status.success(), "lsc: {}", text(&got.stderr));
    for extension in ["mjs", "mjs.map", "d.mts"] {
        assert!(directory.join(format!("lsc-js.{extension}")).exists(), "lsc wrote no .{extension}");
    }
    assert!(!directory.join("lsc-js.d.ts").exists(), "lsc wrote a .d.ts");
    std::fs::write(directory.join("old.d.ts"), "export {};\n").unwrap();
    std::fs::write(directory.join("prog.d.mts"), "export {};\n").unwrap();
    for args in [
        &["build", "--target", "js", "--main", "app.lsc", "-o", "app-out"][..],
        &["build", "--target", "js", "lib.lsc", "-o", "old"][..],
        &["build", "--target", "node", "lib.lsc", "-o", "old"][..],
        &["build", "--target", "node", "--main", "app.lsc", "-o", "prog"][..],
        // `--tests` builds a node program (src/main.rs, `JS_TESTS`), once at most.
        &["build", "--target", "js", "--tests", "lib.lsc", "-o", "tests-out"][..],
        &["build", "--target", "js", "--tests", "--tests", "lib.lsc", "-o", "tests-out"][..],
    ] {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "{args:?}");
    }
    for name in ["app-out.mjs", "old.mjs", "old.d.mts", "prog.mjs", "tests-out.mjs"] {
        assert!(!directory.join(name).exists(), "a refused build wrote {name}");
    }
    // A dangling `<out>.d.ts` or `<out>.d.mts` link is no file: lsc's
    // `Path::exists` follows links, so both build.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("no-such-file", directory.join("dangling.d.ts")).unwrap();
        std::os::unix::fs::symlink("no-such-file", directory.join("dangles.d.mts")).unwrap();
        for args in [
            &["build", "--target", "js", "lib.lsc", "-o", "dangling"][..],
            &["build", "--target", "node", "--main", "app.lsc", "-o", "dangles"][..],
        ] {
            let got = lsc_in(&directory, args);
            assert_eq!(got.status.code(), Some(0), "{args:?}: {}", text(&got.stderr));
        }
        assert!(directory.join("dangling.mjs").exists() && directory.join("dangles.mjs").exists());
    }
}

/// A program that calls `fs.listInfo` on a local `fs` links the hidden
/// `fs` module (`callsFsListing` ignores locals) and is refused after: a
/// prod build at its `print`, a dev build at the local `fs`'s call
/// (typer_receivers.lsc, `methodCall`). Each writes no file.
#[test]
fn build_refuses_what_it_cannot_do_yet() {
    let directory = scratch("not-yet");
    std::fs::write(
        directory.join("p.lsc"),
        "fn listInfo(a: int, b: int) -> int:\n  a.add(b, saturate)\n\nfn main():\n  fs = 1\n  print(fs.listInfo(2))\n",
    )
    .unwrap();
    for (args, refusal) in [
        (&["build", "p.lsc", "-o", "lsc-p"][..], "p.lsc:6:3: error: `print` is for dev builds"),
        (
            &["build", "--dev", "p.lsc", "-o", "lsc-p"][..],
            "p.lsc:6:9: error: `fs.listInfo(...)` is the `fs` capability's call, but `fs` here is a local `int`",
        ),
    ] {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "{args:?}: lsc built it: {}", text(&got.stdout));
        assert!(text(&got.stderr).contains(refusal), "{args:?}: {}", text(&got.stderr));
        assert!(!directory.join("lsc-p").exists(), "{args:?}");
    }
}

/// `--opt-level` set clang's level, and lsc runs no clang: it is an error
/// that says to remove it (docs/upgrading/2026-11.md, N43).
#[test]
fn build_refuses_opt_level() {
    let directory = scratch("opt-level");
    std::fs::write(directory.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    for args in [&["build", "--opt-level", "0", "a.lsc"][..], &["build", "--opt-level=2", "a.lsc"][..]] {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "{args:?}");
        assert!(
            text(&got.stderr)
                .starts_with("error: `--opt-level` is gone: lsc builds with its own code generator"),
            "{args:?}: {}",
            text(&got.stderr)
        );
        assert!(!directory.join("a").exists(), "{args:?} wrote a");
    }
}

/// `lsc msl` waits for the GPU work, so R-day drops it
/// (docs/upgrading/next/lsc-msl-is-dropped.md): whatever follows it, lsc2
/// prints one line on standard error that says to use lsc's last Rust
/// release, nothing on standard output, and exits 2.
#[test]
fn msl_says_to_use_the_last_rust_release() {
    let directory = scratch("msl");
    std::fs::write(directory.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    let cases: [&[&str]; 5] = [
        &["msl"],
        &["msl", "a.lsc"],
        &["msl", "a.lsc", "a.lsc"],
        &["msl", "missing.lsc"],
        &["msl", "--help"],
    ];
    for args in cases {
        let got = lsc_in(&directory, args);
        assert_eq!(
            text(&got.stderr),
            "`lsc msl` is not in this lsc yet: Metal shader text for `gpu fn` kernels needs lsc's last Rust release for now\n",
            "{args:?}"
        );
        assert!(got.stdout.is_empty(), "{args:?}: {}", text(&got.stdout));
        assert_eq!(got.status.code(), Some(2), "{args:?}");
    }
}

/// A prod build refuses `print`, as lsc's does; `--dev` builds it.
#[test]
fn build_is_prod_unless_dev() {
    let directory = scratch("prod");
    std::fs::write(directory.join("p.lsc"), "fn main():\n  print(42)\n").unwrap();
    let got = lsc_in(&directory, &["build", "p.lsc", "-o", "lsc-p"]);
    assert_eq!(got.status.code(), Some(1), "lsc: {}", text(&got.stderr));
    assert!(!directory.join("lsc-p").exists());
    let dev = lsc_in(&directory, &["build", "--dev", "p.lsc", "-o", "lsc-p"]);
    assert!(dev.status.success(), "lsc build --dev: {}", text(&dev.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("lsc-p")).checked_output();
        assert_eq!(text(&ran.stdout), "42\n");
    }
}

/// Several sources form one root module; a single source builds to its
/// name without its extension; a directory's files are its sources.
#[test]
fn build_takes_several_sources() {
    let directory = scratch("several");
    std::fs::write(directory.join("main.lsc"), "fn main[log]():\n  log(f'${twice(21)}')\n").unwrap();
    std::fs::write(directory.join("twice.lsc"), "fn twice(n: int) -> int:\n  n.mul(2, saturate)\n").unwrap();
    std::fs::create_dir_all(directory.join("app")).unwrap();
    std::fs::copy(directory.join("main.lsc"), directory.join("app/main.lsc")).unwrap();
    std::fs::copy(directory.join("twice.lsc"), directory.join("app/twice.lsc")).unwrap();
    std::fs::create_dir_all(directory.join("one")).unwrap();
    std::fs::write(directory.join("one/hello.lsc"), "fn main[log]():\n  log(\"hello\")\n").unwrap();
    let builds: &[(&[&str], &str, &str)] = &[
        (&["build", "main.lsc", "twice.lsc", "-o", "several"], "several", "42\n"),
        (&["build", "app", "-o", "from-dir"], "from-dir", "42\n"),
        (&["build", "--memory=64_mib", "app", "-o", "budgeted"], "budgeted", "42\n"),
        (&["build", "one"], "one/hello", "hello\n"),
        (&["build", "one/hello.lsc", "--timings"], "one/hello", "hello\n"),
    ];
    for (args, out, printed) in builds {
        let _ = std::fs::remove_file(directory.join(out));
        let got = lsc_in(&directory, args);
        assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
        assert!(directory.join(out).exists(), "lsc {args:?} wrote no {out}");
        if args.contains(&"--timings") {
            // Each phase's line as it ends, then the whole build's.
            let lines = text(&got.stderr);
            // `--timings` ends with the summary line
            // (compiler/lsc/timings.lsc, `buildSummaryWanted`).
            let summary = lines.lines().last().unwrap_or_default();
            assert!(summary.starts_with(&format!("built {out}")), "{lines}");
            let phases: Vec<&str> = lines
                .lines()
                // The sections of a phase (`lsc lower times:`, `lsc link
                // times:`) come before its line: read the rows by prefix.
                .filter(|line| {
                    !line.starts_with("built ")
                        && ["lsc lower times: ", "lsc link times: "].iter().all(|p| !line.starts_with(p))
                })
                .map(|line| {
                    let phase = line.strip_prefix("lsc timing: ").and_then(|rest| rest.strip_suffix(" ms"));
                    let (name, ms) =
                        phase.and_then(|p| p.split_once(' ')).unwrap_or_else(|| panic!("{lines}"));
                    assert!(ms.parse::<u64>().is_ok(), "{lines}");
                    name
                })
                .collect();
            // The build cache is off under cargo test unless XDG_CACHE_HOME is
            // set (cache.lsc, `cacheHomeDir`). With it, a miss adds `cache`
            // and `store`, and a hit, as on a rerun that shares the cache,
            // is `cache` alone.
            let compile =
                ["parse", "typecheck", "prepare", "instantiate", "bind", "units", "lower", "encode", "link"];
            let mut want = vec!["load"];
            if phases.contains(&"cache") {
                want.push("cache");
                if phases.contains(&"parse") {
                    want.extend(compile);
                    want.push("store");
                }
            } else {
                want.extend(compile);
            }
            want.push("build");
            assert_eq!(phases, want, "{lines}");
        } else {
            assert!(got.stderr.is_empty(), "lsc {args:?}: {}", text(&got.stderr));
        }
        if runs_here() {
            let ran = Command::new(directory.join(out)).checked_output();
            assert!(ran.status.success(), "{out}: {}", text(&ran.stderr));
            assert_eq!(text(&ran.stdout), *printed, "{args:?}");
        }
    }
    // An error in the second source names that file.
    std::fs::write(directory.join("bad.lsc"), "fn twice(n: int) -> int:\n  n + \"x\"\n").unwrap();
    let args = ["build", "main.lsc", "bad.lsc", "-o", "bad"];
    let got = lsc_in(&directory, &args);
    assert_eq!(got.status.code(), Some(1), "lsc: {}", text(&got.stderr));
    assert!(text(&got.stderr).contains("bad.lsc"), "lsc: {}", text(&got.stderr));
}

/// `lsc2 check` of several sources checks them as one program, as lsc does:
/// it passes the program, and fails it where the second source's function
/// does not type.
#[test]
fn check_takes_several_sources() {
    let directory = scratch("check-several");
    std::fs::write(directory.join("main.lsc"), "fn main[log]():\n  log(f'${twice(21)}')\n").unwrap();
    std::fs::write(directory.join("twice.lsc"), "fn twice(n: int) -> int:\n  n.mul(2, saturate)\n").unwrap();
    std::fs::write(directory.join("bad.lsc"), "fn twice(n: int) -> int:\n  n + \"x\"\n").unwrap();
    for (args, code) in
        [(&["check", "main.lsc", "twice.lsc"][..], 0), (&["check", "main.lsc", "bad.lsc"][..], 1)]
    {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(code), "{args:?}: {}", text(&got.stderr));
    }
}

/// `env.platform` and `env.machine` are the target's OS and CPU, as lsc
/// gives them for the host it builds for: lsc2 builds for this
/// host by default.
#[test]
fn env_platform_and_machine_name_the_target() {
    let directory = scratch("env-platform");
    std::fs::write(
        directory.join("p.lsc"),
        "fn main[log]():\n  log(env.platform)\n  log(env.machine)\n  log(f'${env.platform == \"linux\"}')\n",
    )
    .unwrap();
    let got = lsc_in(&directory, &["build", "p.lsc", "-o", "lsc-p"]);
    assert!(got.status.success(), "lsc: {}", text(&got.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("lsc-p")).checked_output();
        assert_eq!(text(&ran.stdout), "linux\nx86_64\ntrue\n");
    }
}

/// `lsc2 build` logs to the diagnostics log as `lsc build` does
/// (compiler/lsc/diag_log.lsc): nothing for a build that passes, and a
/// record for one that fails, with the error where it names a `.lsc`
/// position.
#[test]
fn build_is_logged_as_lsc_logs_it() {
    let directory = scratch("logged");
    std::fs::write(directory.join("a.lsc"), "fn main[log]():\n  log(\"a\")\n").unwrap();
    std::fs::write(directory.join("bad.lsc"), "fn main[log]():\n  log(1 + \"x\")\n").unwrap();
    // The log's directory must be private (0700), which the log makes.
    let log = directory.join("lsc-log/d.jsonl");
    for args in [&["build", "a.lsc", "-o", "a"][..], &["build", "bad.lsc", "-o", "bad"][..]] {
        let got = Command::new(lsc_bound())
            .current_dir(&directory)
            .env("LSC_DIAGNOSTICS_LOG", &log)
            .args(args)
            .checked_output();
        assert!(got.status.code().is_some(), "{args:?}");
    }
    let got = std::fs::read_to_string(&log).unwrap_or_default();
    assert_eq!(got.lines().count(), 1, "{got}");
    assert!(got.contains("\"build\""), "{got}");
    assert!(got.contains("bad.lsc"), "{got}");
}

/// A use of `camera` of each kind the camera rule names, each a program lsc
/// refuses to build: a function that lists it, `main`'s list alone,
/// a handle in a signature, a struct
/// that holds one, and an instance that holds one.
const CAMERA_USES: [(&str, &str); 8] = [
    ("listed", "fn main[camera, log]():\n  print(1)\n"),
    ("declared", "fn main[camera](): pass\n"),
    ("handle", "fn keep(cam: Camera): pass\n\nfn main(): pass\n"),
    ("field", "struct Rig:\n  cam: Camera\n\nfn main(): pass\n"),
    ("instance", "struct Box<T>:\n  v: T\n\nfn main():\n  b: Box<Camera> | null = null\n  pass\n"),
    // The refusing struct is not the first: the scan reads the instances of
    // each struct in turn, from the types as they stand at that struct
    // (`CAMERA_AT` has where it refuses).
    ("later", "struct Plain:\n  n: int\n\nstruct Rig:\n  cam: Camera\n\nfn main(): pass\n"),
    (
        "later-instance",
        "struct Plain:\n  n: int\n\nstruct Box<T>:\n  v: T\n\nfn main():\n  b: Box<Camera> | null = null\n  pass\n",
    ),
    // A generic struct with an instance that holds none before one that does.
    (
        "second-instance",
        "struct Box<T>:\n  v: T\n\nfn main():\n  a: Box<int> | null = null\n  b: Box<Camera> | null = null\n  pass\n",
    ),
];

/// Where lsc refuses a struct case of `CAMERA_USES` (`name.lsc:line:col`): at
/// the struct whose instance holds the handle, the first one that does.
const CAMERA_AT: [(&str, &str); 5] = [
    ("field", "1:1"),
    ("instance", "1:1"),
    ("later", "4:1"),
    ("later-instance", "4:1"),
    ("second-instance", "1:1"),
];

/// lsc's refusal in a build for arm64 macOS without `--unstable-macos-camera`
/// (docs/c1-camera.md, "Where it builds", item 5.1).
const MACOS_CAMERA_OFF: &str = "the camera on macOS is unstable and off by default: pass `--unstable-macos-camera` to `lsc build` or `lsc run`";

/// The same build with the flag (item 5.2).
const MACOS_CAMERA_NOT_BUILT: &str = "`--unstable-macos-camera` has nothing to switch on yet: the macOS camera route is not built, so no build can use the camera until it lands";

/// No target has a camera backend yet, macOS included, so
/// `lsc build` refuses a program that lists `camera`, holds a `Camera`
/// handle in a signature, or has a struct with an instance that holds one,
/// natively and for node. Plain camera data and a local that is
/// only ever `null` are no use, so they build.
#[test]
fn build_refuses_camera_as_lsc_does() {
    let directory = scratch("camera");
    let refused = CAMERA_USES;
    let built = [
        ("data", "fn width(f: CameraFormat) -> int:\n  f.width\n\nfn main(): pass\n"),
        ("none", "fn main():\n  c: Camera | null = null\n  pass\n"),
    ];
    for (name, source) in refused.iter().chain(&built) {
        let file = format!("{name}.lsc");
        std::fs::write(directory.join(&file), source).unwrap();
        for node in [false, true] {
            let target: &[&str] = if node { &["--target", "node"] } else { &[] };
            let lsc_out = format!("lsc-{name}");
            let mut args: Vec<&str> = vec!["build", "--dev"];
            args.extend_from_slice(target);
            args.extend([file.as_str(), "-o", lsc_out.as_str()]);
            let got = lsc_in(&directory, &args);
            let refuses = refused.iter().any(|(r, _)| r == name);
            assert_eq!(
                got.status.code(),
                Some(if refuses { 1 } else { 0 }),
                "lsc {name} (node: {node}): {}",
                text(&got.stderr)
            );
            if let Some((_, at)) = CAMERA_AT.iter().find(|(case, _)| case == name) {
                let want = format!("{file}:{at}:");
                assert!(
                    text(&got.stderr).contains(&want),
                    "lsc {name} (node: {node}): want {want}: {}",
                    text(&got.stderr)
                );
            }
        }
    }
}

/// A program whose only call that needs the scheduler is a secret
/// read, `stdio.readSecret` with no `signals` held, builds for arm64 macOS,
/// where lsc schedules every program (`schedulesEveryProgram`), so it
/// links the heap unit, whose
/// `lsc.terminal_hook` the read's cleanup before a fatal stop sets, and it
/// reads on an I/O thread, as lsc's does (compiler/lsc/units.lsc,
/// `isScheduled`). Before, lsc found no label for that export.
/// The Mach-O's own run is a macOS check: tests/stdio_terminal.rs.
#[test]
fn build_takes_a_lone_secret_read_for_arm64_macos() {
    let directory = scratch("secret-macos");
    std::fs::write(
        directory.join("secret.lsc"),
        "fn main[log, stdio]():\n  s <= stdio.readSecret(\"Password: \")\n  if s is str: log(s.length().text())\n  if s is IoError: log(s.message)\n",
    )
    .unwrap();
    let built = lsc_in(&directory, &["build", "--target", "arm64-macos", "secret.lsc", "-o", "secret"]);
    assert!(built.status.success(), "lsc build: {:?}\n{}", built.status, text(&built.stderr));
    let bytes = std::fs::read(directory.join("secret")).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0xfeed_facf, "not a 64-bit Mach-O file");
    assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 0x0100_000c, "not arm64");
}

/// No native build runs the GPU's host side yet, so `lsc build` refuses a
/// `GpuBuffer` handle in a signature, in a service method's body and in a
/// service field's initializer that nothing uses. lsc's visitor took the
/// initializers after every function and method, and lsc2 used to leave
/// them out (compiler/lsc/refusals.lsc, `gpuHostRefusal`), so a
/// function's handle is the one refused even where a service field before
/// it holds one too. A kernel called directly builds.
#[test]
fn build_refuses_gpu_host_as_lsc_does() {
    let directory = scratch("gpu-host");
    let refused = [
        ("signature", "fn keep(b: GpuBuffer<float32>): pass\n\nfn main(): pass\n"),
        (
            "method",
            "service Pool:\n  let n = 0\n\n  fn size(self) -> int:\n    held: List<GpuBuffer<float32>> = []\n    held.length()\n\nfn main(): pass\n",
        ),
        ("initializer", "service Pool:\n  let buffers: List<GpuBuffer<float32>> = []\n\nfn main(): pass\n"),
        (
            "initializers",
            "service Pool:\n  let n = 0\n  let later: List<GpuBuffer<float32>> = []\n\nservice Other:\n  let first: List<GpuBuffer<uint32>> = []\n\nfn main(): pass\n",
        ),
        (
            "field-then-function",
            "service Pool:\n  let buffers: List<GpuBuffer<float32>> = []\n\nfn count() -> int:\n  held: List<GpuBuffer<uint32>> = []\n  held.length()\n\nfn main(): pass\n",
        ),
        // A struct that holds a handle, an instance of a generic one that
        // does, and each of those after a struct that holds none: the scan
        // reads the instances of each struct in turn.
        ("struct-field", "struct Held:\n  b: GpuBuffer<float32>\n\nfn main(): pass\n"),
        (
            "generic-instance",
            "struct Box<T>:\n  v: T\n\nfn main():\n  b: Box<GpuBuffer<float32>> | null = null\n  pass\n",
        ),
        (
            "later-struct",
            "struct Plain:\n  n: int\n\nstruct Held:\n  b: GpuBuffer<float32>\n\nfn main(): pass\n",
        ),
        (
            "later-instance",
            "struct Plain:\n  n: int\n\nstruct Box<T>:\n  v: T\n\nfn main():\n  b: Box<GpuBuffer<float32>> | null = null\n  pass\n",
        ),
        (
            "second-instance",
            "struct Box<T>:\n  v: T\n\nfn main():\n  a: Box<int> | null = null\n  b: Box<GpuBuffer<float32>> | null = null\n  pass\n",
        ),
    ];
    // Where lsc refuses each of those: at the struct whose instance holds
    // the handle (`name.lsc:line:col`).
    let at = [
        ("struct-field", "1:1"),
        ("generic-instance", "1:1"),
        ("later-struct", "4:1"),
        ("later-instance", "4:1"),
        ("second-instance", "1:1"),
    ];
    let built = [(
        "direct",
        "gpu fn fill(i: uint32, mut output: GpuBuffer<uint32>):\n  now output.set(i, i)\n\nfn main[gpu]():\n  mut xs: List<uint32> = [0, 0]\n  r = fill(uint32(1), mut xs)\n  pass\n",
    )];
    for (name, source) in refused.iter().chain(&built) {
        let file = format!("{name}.lsc");
        std::fs::write(directory.join(&file), source).unwrap();
        let lsc_out = format!("lsc-{name}");
        let got = lsc_in(&directory, &["build", "--dev", file.as_str(), "-o", lsc_out.as_str()]);
        let refuses = refused.iter().any(|(r, _)| r == name);
        assert_eq!(got.status.code(), Some(if refuses { 1 } else { 0 }), "lsc {name}: {}", text(&got.stderr));
        if refuses {
            assert!(!directory.join(&lsc_out).exists(), "lsc wrote {lsc_out}");
        }
        if let Some((_, place)) = at.iter().find(|(case, _)| case == name) {
            let want = format!("{file}:{place}:");
            assert!(text(&got.stderr).contains(&want), "lsc {name}: want {want}: {}", text(&got.stderr));
        }
    }
}

/// The macOS camera opt-in (docs/c1-camera.md, "Where it
/// builds", item 5): lsc2 takes `--unstable-macos-camera` as lsc does.
/// 1. On a host whose native build is not for arm64 macOS, `lsc build`
///    and `lsc run` refuse the flag, naming it, for a camera program and a
///    plain one, natively, with `--target node`, and given twice. lsc2's
///    `--target arm64-linux`, which lsc lacks, names arm64 Linux.
/// 2. For `--target arm64-macos`, `lsc build` refuses each camera use
///    with the macOS text: without the flag, the text that names it; with
///    it, the text that says the route is not built. lsc's own build
///    form, which `lsc run` passes the flag on to, refuses with the same
///    text. Nothing is written.
/// 3. A program that uses no camera builds for arm64 macOS with the flag
///    to the same bytes as without it, the build cache off.
#[test]
fn macos_camera_flag_as_lsc_takes_it() {
    let directory = scratch("macos-camera-flag");
    let flag = "--unstable-macos-camera";
    std::fs::write(directory.join("plain.lsc"), "fn main[log]():\n  log(\"plain\")\n").unwrap();
    for (name, source) in CAMERA_USES {
        std::fs::write(directory.join(format!("{name}.lsc")), source).unwrap();
    }
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        for file in ["plain.lsc", "listed.lsc", "declared.lsc"] {
            let lines: [&[&str]; 7] = [
                &["build", "--dev", flag, file, "-o", "out"],
                &["build", flag, "--dev", file],
                &["build", "--dev", "--target", "node", flag, file, "-o", "out"],
                &["build", "--dev", flag, flag, file, "-o", "out"],
                &["run", "--dev", flag, file],
                &["run", flag, "--target", "node", file],
                &["run", flag, flag, file],
            ];
            for args in lines {
                let got = lsc_in(&directory, args);
                assert_eq!(got.status.code(), Some(1), "{args:?}");
                assert!(text(&got.stderr).contains(flag), "{args:?}: {}", text(&got.stderr));
            }
        }
        assert!(!directory.join("out").exists() && !directory.join("out.mjs").exists());
        let arm64 = lsc_in(&directory, &["build", "--dev", "--target", "arm64-linux", flag, "plain.lsc"]);
        assert_eq!(arm64.status.code(), Some(1));
        assert!(
            text(&arm64.stderr).contains(
                "`--unstable-macos-camera` works only in a build for arm64 macOS, and this one is for arm64 Linux: drop the flag"
            ),
            "{}",
            text(&arm64.stderr)
        );
    }
    for (name, _) in CAMERA_USES {
        let file = format!("{name}.lsc");
        for (flags, macos) in [(&[][..], MACOS_CAMERA_OFF), (&[flag][..], MACOS_CAMERA_NOT_BUILT)] {
            let mut args = vec!["build", "--dev", "--target", "arm64-macos"];
            args.extend_from_slice(flags);
            args.extend([file.as_str(), "-o", "lsc-out"]);
            let got = lsc_in(&directory, &args);
            assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
            assert!(text(&got.stderr).contains(macos), "lsc {args:?}: {}", text(&got.stderr));
            let own_args =
                [&["--dev"][..], flags, &["--target", "arm64-macos", file.as_str(), "-o", "own-out"][..]]
                    .concat();
            let own = lsc_in(&directory, &own_args);
            if flags.is_empty() {
                assert!(
                    text(&own.stderr).contains(MACOS_CAMERA_OFF),
                    "own form {name}: {}",
                    text(&own.stderr)
                );
            } else {
                assert!(
                    text(&own.stderr).contains(MACOS_CAMERA_NOT_BUILT),
                    "own form {name}: {}",
                    text(&own.stderr)
                );
            }
            assert!(!own.status.success(), "own form {name} {flags:?}");
        }
        for out in ["lsc-out", "own-out"] {
            assert!(!directory.join(out).exists(), "{name}: wrote {out}");
        }
    }
    let mut built = Vec::new();
    for flags in [&[][..], &[flag][..]] {
        let mut args = vec!["build", "--dev", "--target", "arm64-macos"];
        args.extend_from_slice(flags);
        args.extend(["plain.lsc", "-o", "plain-mac"]);
        let out = Command::new(lsc_bound())
            .current_dir(&directory)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_BUILD_CACHE", "off")
            .args(&args)
            .checked_output();
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        built.push(std::fs::read(directory.join("plain-mac")).unwrap());
        std::fs::remove_file(directory.join("plain-mac")).unwrap();
    }
    assert!(built[0] == built[1], "the flag changed the bytes of a program that uses no camera");
}

/// lsc reads the packages of every check and build, so a file that imports
/// nothing meets the `--dep` refusals too: a folder beside it that is the
/// dependency, or another folder of the dependency's name.
#[test]
fn a_folder_named_like_a_dependency_is_refused_as_lsc_does() {
    let directory = scratch("dep-folder");
    std::fs::write(directory.join("main.lsc"), "fn main(): pass\n").unwrap();
    std::fs::create_dir_all(directory.join("http")).unwrap();
    std::fs::write(directory.join("http/lib.lsc"), "fn stub() -> int: 1\n").unwrap();
    std::fs::create_dir_all(directory.join("deps/http")).unwrap();
    std::fs::write(directory.join("deps/http/lib.lsc"), "fn stub() -> int: 1\n").unwrap();
    for dep in ["http=http", "http=deps/http"] {
        for command in ["check", "build"] {
            let args = [command, "--dev", "main.lsc", "--dep", dep];
            let got = lsc_in(&directory, &args);
            assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
        }
    }
}

/// `--regalloc on|off` on `lsc build`: off,
/// the build is `lsc --regalloc off <source> -o <out>`'s, byte for byte,
/// and without the register allocator; `on` or `=on` is the default
/// build, lsc's own form's. Each form may come anywhere among the words,
/// and each program prints what it should. A second `--regalloc`, a value
/// but `on` or `off`, and the flag in a node or JS build are refused, with
/// exit status 1 and nothing written. A folder's build and one of several
/// named sources differ with `--regalloc off` as one file's does.
#[test]
fn build_takes_regalloc() {
    let directory = scratch("regalloc");
    std::fs::write(
        directory.join("p.lsc"),
        concat!(
            "fn squares(n: int) -> int:\n",
            "  let total = 0\n",
            "  let i = 0\n",
            "  while i < n:\n",
            "    now total = total.add(i.mul(i, saturate), saturate)\n",
            "    now i = i.add(1, saturate)\n",
            "  total\n",
            "\n",
            "fn main[log]():\n",
            "  log(f'${squares(10)}')\n",
        ),
    )
    .unwrap();
    let built = |args: &[&str], out: &str| -> Vec<u8> {
        let got = lsc_in(&directory, args);
        assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
        assert!(got.stderr.is_empty(), "lsc {args:?}: {}", text(&got.stderr));
        let bytes = std::fs::read(directory.join(out)).unwrap();
        if runs_here() {
            let ran = Command::new(directory.join(out)).checked_output();
            assert_eq!(text(&ran.stdout), "285\n", "{args:?}");
        }
        bytes
    };
    let on = built(&["build", "--dev", "p.lsc", "-o", "on"], "on");
    let off = built(&["build", "--dev", "--regalloc", "off", "p.lsc", "-o", "off"], "off");
    let on_flag = built(&["build", "--dev", "--regalloc", "on", "p.lsc", "-o", "on-flag"], "on-flag");
    let on_equals = built(&["build", "p.lsc", "--dev", "-o", "on-equals", "--regalloc=on"], "on-equals");
    let off_equals = built(&["build", "--dev", "p.lsc", "--regalloc=off", "-o", "off-equals"], "off-equals");
    // The bytes, where the allocator runs (x86_64) and an executable does
    // not hold its own name (Linux): the raw form is lsc's own, a prod
    // build for x86_64 Linux without `--dev`; `p.lsc` does not print, so it
    // writes the bytes of the dev `build`s above.
    if runs_here() {
        let raw = |args: &[&str], out: &str| -> Vec<u8> {
            let got = lsc_in(&directory, args);
            assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
            std::fs::read(directory.join(out)).unwrap()
        };
        assert!(on != off, "--regalloc off built the allocator's bytes");
        assert!(on_flag == on && on_equals == on, "--regalloc on differs from the default build");
        assert!(off_equals == off, "--regalloc=off differs from --regalloc off");
        let raw_off = raw(&["--regalloc", "off", "p.lsc", "-o", "raw-off"], "raw-off");
        assert!(raw_off == off, "lsc build --regalloc off differs from lsc --regalloc off");
        assert!(raw(&["p.lsc", "-o", "raw-on"], "raw-on") == on, "lsc build differs from lsc");
    }
    // A folder and several named sources (`buildLoaded`, and `build`'s
    // directory branch) take `--regalloc off` too, not only one file.
    std::fs::create_dir_all(directory.join("multi")).unwrap();
    let source = std::fs::read_to_string(directory.join("p.lsc")).unwrap();
    let (squares, main) = source.split_at(source.find("fn main").unwrap());
    std::fs::write(directory.join("multi/squares.lsc"), squares.trim_end().to_string() + "\n").unwrap();
    std::fs::write(directory.join("multi/main.lsc"), main).unwrap();
    for (form, sources) in
        [("folder", &["multi"][..]), ("several", &["multi/main.lsc", "multi/squares.lsc"][..])]
    {
        let (on_out, off_out) = (format!("{form}-on"), format!("{form}-off"));
        let mut on_args = vec!["build", "--dev"];
        on_args.extend_from_slice(sources);
        on_args.extend_from_slice(&["-o", &on_out]);
        let mut off_args = vec!["build", "--dev", "--regalloc", "off"];
        off_args.extend_from_slice(sources);
        off_args.extend_from_slice(&["-o", &off_out]);
        let several_on = built(&on_args, &on_out);
        let several_off = built(&off_args, &off_out);
        if runs_here() {
            assert!(several_on != several_off, "{form}: --regalloc off built the allocator's bytes");
        }
    }
    let refusals: &[(&[&str], &str)] = &[
        (
            &["build", "--regalloc", "off", "p.lsc", "--regalloc", "on", "-o", "twice"],
            "`--regalloc` is given twice\n",
        ),
        (
            &["build", "--regalloc=off", "--regalloc=off", "p.lsc", "-o", "twice"],
            "`--regalloc` is given twice\n",
        ),
        (&["build", "--regalloc", "maybe", "p.lsc", "-o", "maybe"], "`--regalloc` takes `on` or `off`\n"),
        (&["build", "p.lsc", "-o", "bare", "--regalloc"], "`--regalloc` takes `on` or `off`\n"),
        (
            &["build", "--target", "node", "--regalloc", "off", "p.lsc", "-o", "node"],
            "`--regalloc` is a native build's: `--target node` writes JavaScript, which has no registers to allocate\n",
        ),
        (
            &["build", "--target", "js", "--regalloc=on", "p.lsc", "-o", "js"],
            "`--regalloc` is a native build's: `--target js` writes JavaScript, which has no registers to allocate\n",
        ),
    ];
    for (args, message) in refusals {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
        assert_eq!(text(&got.stderr), format!("error: {message}"), "{args:?}");
        assert!(got.stdout.is_empty(), "{args:?}: {}", text(&got.stdout));
        for out in ["twice", "maybe", "bare", "node", "node.mjs", "js", "js.mjs"] {
            assert!(!directory.join(out).exists(), "{args:?} wrote {out}");
        }
    }
}

/// `--frame-region on|off` (heap.lsc,
/// `Budgets.frame_region`) on `lsc build`, as `build_takes_regalloc`
/// checks `--regalloc`: off builds every frame at its function's entry, so
/// its bytes differ from the default build's (the runtime's `release` alone
/// has a region), and the program prints the same. `on` and `--frame-region=on`
/// build the default's bytes, `=off` the spaced form's, and lsc's own form
/// the `build` form's. In one build cache, a default build and then an off
/// build give the off build's bytes, so a key that left the flag out would
/// fail here. A second `--frame-region`, a value but `on` or `off`, and the
/// flag in a node, JS or wasm32 build are refused with exit status 1 and
/// nothing written.
#[test]
fn build_takes_frame_region() {
    let directory = scratch("frame-region");
    std::fs::write(
        directory.join("p.lsc"),
        concat!(
            "fn squares(n: int) -> int:\n",
            "  let total = 0\n",
            "  let i = 0\n",
            "  while i < n:\n",
            "    now total = total.add(i.mul(i, saturate), saturate)\n",
            "    now i = i.add(1, saturate)\n",
            "  total\n",
            "\n",
            "fn main[log]():\n",
            "  log(f'${squares(10)}')\n",
        ),
    )
    .unwrap();
    let built = |args: &[&str], out: &str| -> Vec<u8> {
        let got = lsc_in(&directory, args);
        assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
        assert!(got.stderr.is_empty(), "lsc {args:?}: {}", text(&got.stderr));
        let bytes = std::fs::read(directory.join(out)).unwrap();
        if runs_here() {
            let ran = Command::new(directory.join(out)).checked_output();
            assert_eq!(text(&ran.stdout), "285\n", "{args:?}");
        }
        bytes
    };
    let on = built(&["build", "--dev", "p.lsc", "-o", "on"], "on");
    let off = built(&["build", "--dev", "--frame-region", "off", "p.lsc", "-o", "off"], "off");
    let on_flag = built(&["build", "--dev", "--frame-region", "on", "p.lsc", "-o", "on-flag"], "on-flag");
    let on_equals = built(&["build", "p.lsc", "--dev", "-o", "on-equals", "--frame-region=on"], "on-equals");
    let off_equals =
        built(&["build", "--dev", "p.lsc", "--frame-region=off", "-o", "off-equals"], "off-equals");
    if runs_here() {
        let raw = |args: &[&str], out: &str| -> Vec<u8> {
            let got = lsc_in(&directory, args);
            assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
            std::fs::read(directory.join(out)).unwrap()
        };
        assert!(on != off, "--frame-region off built the default build's bytes");
        assert!(on_flag == on && on_equals == on, "--frame-region on differs from the default build");
        assert!(off_equals == off, "--frame-region=off differs from --frame-region off");
        let raw_off = raw(&["--frame-region", "off", "p.lsc", "-o", "raw-off"], "raw-off");
        assert!(raw_off == off, "lsc build --frame-region off differs from lsc --frame-region off");
        assert!(raw(&["p.lsc", "-o", "raw-on"], "raw-on") == on, "lsc build differs from lsc");
        // One build cache: the default build, then the off build, which
        // must not be given the default's entry (build_cache.lsc keys
        // "no frame region").
        let cache = directory.join("cache");
        let cached = |args: &[&str], out: &str| -> Vec<u8> {
            let got = Command::new(lsc_bound())
                .current_dir(&directory)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("XDG_CACHE_HOME", &cache)
                .args(args)
                .checked_output();
            assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
            std::fs::read(directory.join(out)).unwrap()
        };
        let cached_on = cached(&["build", "--dev", "p.lsc", "-o", "cached-on"], "cached-on");
        let cached_off =
            cached(&["build", "--dev", "--frame-region", "off", "p.lsc", "-o", "cached-off"], "cached-off");
        assert!(cached_on == on, "a cached default build differs from the default build");
        assert!(
            cached_off == off,
            "an off build after a default build in one cache got other bytes than an off build"
        );
    }
    // On the arm64 targets, which have no frame regions, `--frame-region
    // off` builds the default build's bytes: an off build in a fresh cache
    // of its own (a miss, so built afresh) is byte for byte the default
    // build, under the same output name. So it may share the default's
    // build-cache entry (build_cache.lsc keys "no frame region" for
    // x86_64-linux only): an off build after a default build in one cache
    // is a hit.
    for target in ["arm64-linux", "arm64-macos"] {
        let out = format!("{target}-out");
        let arm = |cache: &str, off: bool| -> (String, Vec<u8>) {
            let mut args = vec!["build", "--dev", "--target", target];
            if off {
                args.extend(["--frame-region", "off"]);
            }
            args.extend(["p.lsc", "-o", out.as_str()]);
            let got = Command::new(lsc_bound())
                .current_dir(&directory)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_RUN_CACHE_LOG", "1")
                .env("XDG_CACHE_HOME", directory.join(format!("{target}-{cache}")))
                .args(&args)
                .checked_output();
            assert!(got.status.success(), "lsc {args:?}: {}", text(&got.stderr));
            (text(&got.stderr), std::fs::read(directory.join(&out)).unwrap())
        };
        let (on_log, on) = arm("shared", false);
        assert!(on_log.lines().any(|line| line == "lsc build: cache miss"), "{target}: {on_log}");
        let (fresh_log, fresh_off) = arm("fresh", true);
        assert!(
            fresh_log.lines().any(|line| line == "lsc build: cache miss"),
            "{target}: an off build in a fresh cache was not built afresh: {fresh_log}"
        );
        assert!(fresh_off == on, "{target}: --frame-region off built other bytes than the default build");
        let (off_log, _) = arm("shared", true);
        assert!(
            off_log.lines().any(|line| line == "lsc build: cache hit"),
            "{target}: an off build after a default build missed the default's entry: {off_log}"
        );
    }
    let refusals: &[(&[&str], &str)] = &[
        (
            &["build", "--frame-region", "off", "p.lsc", "--frame-region", "on", "-o", "twice"],
            "`--frame-region` is given twice\n",
        ),
        (
            &["build", "--frame-region=off", "--frame-region=off", "p.lsc", "-o", "twice"],
            "`--frame-region` is given twice\n",
        ),
        (
            &["build", "--frame-region", "maybe", "p.lsc", "-o", "maybe"],
            "`--frame-region` takes `on` or `off`\n",
        ),
        (&["build", "p.lsc", "-o", "bare", "--frame-region"], "`--frame-region` takes `on` or `off`\n"),
        (
            &["build", "--target", "node", "--frame-region", "off", "p.lsc", "-o", "node"],
            "`--frame-region` is a native build's: `--target node` writes JavaScript, which has no frames to build\n",
        ),
        (
            &["build", "--target", "js", "--frame-region=on", "p.lsc", "-o", "js"],
            "`--frame-region` is a native build's: `--target js` writes JavaScript, which has no frames to build\n",
        ),
        (
            &["build", "--target", "wasm32", "--frame-region", "off", "p.lsc", "-o", "wasm"],
            "`--frame-region` is a native build's: `--target wasm32` writes a WebAssembly module, which has no frames to build\n",
        ),
    ];
    for (args, message) in refusals {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
        assert_eq!(text(&got.stderr), format!("error: {message}"), "{args:?}");
        assert!(got.stdout.is_empty(), "{args:?}: {}", text(&got.stdout));
        for out in ["twice", "maybe", "bare", "node", "node.mjs", "js", "js.mjs", "wasm", "wasm.wasm"] {
            assert!(!directory.join(out).exists(), "{args:?} wrote {out}");
        }
    }
}

/// A native build of a function that takes `[arch]` is refused, and
/// writes nothing.
#[test]
fn a_native_build_of_an_arch_function_is_refused() {
    let directory = scratch("arch");
    std::fs::create_dir_all(directory.join("arch")).unwrap();
    std::fs::write(
        directory.join("arch/top.lsc"),
        "fn boom[arch](n: int) -> int:\n  arch.panicRegs(\"n {}\", n)\n\nfn main(): pass\n",
    )
    .unwrap();
    let got = lsc_in(&directory, &["build", "arch/top.lsc", "-o", "arch/top"]);
    assert!(!got.status.success(), "lsc built it: {}", text(&got.stderr));
    assert!(!directory.join("arch/top").exists(), "lsc built a program that holds `arch`");
}

/// The identifier of the Mach-O `bytes`' ad-hoc signature, as `codesign
/// -dvvv` prints it, once each part of the signature is checked as macOS
/// reads it: LC_CODE_SIGNATURE names the SuperBlob that ends the file and
/// __LINKEDIT; its one CodeDirectory holds the identifier and a NUL at 88,
/// then NULs to the hashes, on 16 bytes in the SuperBlob as `ld64` puts
/// them; every length counts the identifier's bytes; and each 4 KiB page
/// before the signature has its SHA-256.
fn signed_identifier(bytes: &[u8]) -> String {
    let le = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let le64 = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()) as usize;
    let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(le(0), 0xfeed_facf, "not a 64-bit Mach-O file");
    let mut signature = None;
    let mut linkedit = None;
    let mut at = 32;
    for _ in 0..le(16) {
        if le(at) == 0x1d {
            signature = Some((le(at + 8), le(at + 12)));
        }
        // A segment_command_64: its vmsize at 32, fileoff at 40, filesize at 48.
        if le(at) == 0x19 && &bytes[at + 8..at + 19] == b"__LINKEDIT\0" {
            linkedit = Some((le64(at + 32), le64(at + 40), le64(at + 48)));
        }
        at += le(at + 4);
    }
    let (sig_at, sig_size) = signature.expect("no LC_CODE_SIGNATURE");
    let (link_vm, link_at, link_size) = linkedit.expect("no __LINKEDIT");
    assert_eq!(sig_at + sig_size, bytes.len(), "the signature ends the file");
    assert_eq!(link_at + link_size, bytes.len(), "__LINKEDIT's file size ends with the signature");
    assert_eq!(link_vm, link_size.div_ceil(16384) * 16384, "__LINKEDIT's size in memory");
    assert_eq!(
        [be(sig_at), be(sig_at + 4), be(sig_at + 8), be(sig_at + 12), be(sig_at + 16)],
        [0xfade_0cc0, sig_size, 1, 0, 24],
        "SuperBlob: magic, length, count, CSSLOT_CODEDIRECTORY at 24"
    );
    let directory = sig_at + 24;
    let start = directory + 88;
    let end = start + bytes[start..].iter().position(|&b| b == 0).expect("the identifier has no NUL");
    let identifier = String::from_utf8(bytes[start..end].to_vec()).expect("the identifier is not UTF-8");
    let hash_offset = (24 + 88 + identifier.len() + 1).div_ceil(16) * 16 - 24;
    let pages = sig_at.div_ceil(4096);
    assert_eq!(
        [
            be(directory),
            be(directory + 4),
            be(directory + 16),
            be(directory + 20),
            be(directory + 28),
            be(directory + 32)
        ],
        [0xfade_0c02, hash_offset + 32 * pages, hash_offset, 88, pages, sig_at],
        "CodeDirectory of {identifier}: magic, length, hashOffset, identOffset, nCodeSlots, codeLimit"
    );
    assert_eq!(sig_size, 24 + hash_offset + 32 * pages, "the signature's size, for {identifier}");
    assert!(bytes[end..directory + hash_offset].iter().all(|&b| b == 0), "NULs after {identifier}");
    for page in 0..pages {
        let from = page * 4096;
        let hash = directory + hash_offset + 32 * page;
        let found = &bytes[hash..hash + 32];
        assert_eq!(found, sha256::digest(&bytes[from..(from + 4096).min(sig_at)]), "the hash of page {page}");
    }
    identifier
}

/// A macOS program's ad-hoc signature is named for its output file, as
/// Apple's ld64 and `ld64.lld` name it: the part of `-o` after its last
/// `/`, so `-o build/app` gives `Identifier=app`. That holds for `lsc
/// build` and lsc's own form, for a name that moves the hashes (16 bytes
/// or more: the CodeDirectory's header, the name and its NUL fill more than
/// 128 bytes), and for a build-cache hit under another name than the miss
/// that stored it: the cache keeps the executable before it is named, so a
/// hit is signed under its own name, byte for byte as a fresh build of that
/// name. The same name gives the same bytes. On an Apple Silicon Mac,
/// `codesign --verify --strict` takes each, `codesign -dvvv` names it, and
/// it runs.
#[test]
fn a_macos_program_is_signed_under_its_file_name() {
    let directory = scratch("signed-name");
    std::fs::write(directory.join("hello.lsc"), "fn main[log]():\n  log(\"hi\")\n").unwrap();
    std::fs::create_dir_all(directory.join("out")).unwrap();
    std::fs::create_dir_all(directory.join("fresh")).unwrap();
    let cache = directory.join("cache");
    let build = |args: &[&str], cached: bool| -> Output {
        let mut command = Command::new(lsc_bound());
        command.current_dir(&directory).env("LSC_DIAGNOSTICS_LOG", "off").env("LSC_RUN_CACHE_LOG", "1");
        if cached {
            command.env("XDG_CACHE_HOME", &cache);
        } else {
            command.env("LSC_BUILD_CACHE", "off");
        }
        let output = command.args(args).checked_output();
        assert!(output.status.success(), "lsc {args:?}: {}", text(&output.stderr));
        output
    };
    let read = |file: &str| std::fs::read(directory.join(file)).unwrap();
    let long = "hello-from-a-longer-name";
    let fresh_long = format!("fresh/{long}");
    let named: [(&[&str], &str, &str); 4] = [
        (&["build", "--target", "arm64-macos", "hello.lsc", "-o", "hello"], "hello", "hello"),
        (&["build", "--target", "arm64-macos", "hello.lsc", "-o", "out/hello"], "out/hello", "hello"),
        (&["build", "--target", "arm64-macos", "hello.lsc", "-o", long], long, long),
        (&["--target", "arm64-macos", "hello.lsc", "-o", "own-form"], "own-form", "own-form"),
    ];
    for (args, file, name) in named {
        build(args, false);
        assert_eq!(signed_identifier(&read(file)), name, "lsc {args:?}");
    }
    assert!(read("hello") == read("out/hello"), "-o hello and -o out/hello gave other bytes");
    // A miss stores the executable; a hit under another name signs it so.
    let miss = build(&["build", "--target", "arm64-macos", "hello.lsc", "-o", "cached"], true);
    assert!(text(&miss.stderr).lines().any(|line| line == "lsc build: cache miss"), "{}", text(&miss.stderr));
    let hit = build(&["build", "--target", "arm64-macos", "hello.lsc", "-o", long], true);
    assert!(text(&hit.stderr).lines().any(|line| line == "lsc build: cache hit"), "{}", text(&hit.stderr));
    assert_eq!(signed_identifier(&read("cached")), "cached");
    assert_eq!(signed_identifier(&read(long)), long);
    build(&["build", "--target", "arm64-macos", "hello.lsc", "-o", "fresh/cached"], false);
    assert!(read("cached") == read("fresh/cached"), "a cache miss is not a fresh build of its name");
    build(&["build", "--target", "arm64-macos", "hello.lsc", "-o", &fresh_long], false);
    assert!(read(long) == read(&fresh_long), "a cache hit is not a fresh build of its name");
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        for (file, name) in [("hello", "hello"), (long, long), ("own-form", "own-form"), ("cached", "cached")]
        {
            let path = directory.join(file);
            let verified =
                Command::new("codesign").args(["--verify", "--strict"]).arg(&path).checked_output();
            assert!(
                verified.status.success(),
                "codesign --verify --strict {file}: {}",
                text(&verified.stderr)
            );
            let shown = Command::new("codesign").arg("-dvvv").arg(&path).checked_output();
            let said = text(&shown.stderr);
            assert!(
                said.lines().any(|line| line == format!("Identifier={name}")),
                "codesign -dvvv {file}: {said}"
            );
            let ran = Command::new(&path).checked_output();
            assert_eq!(text(&ran.stdout), "hi\n", "{file}");
        }
    }
}

/// A program built from two checkouts at paths of different lengths, to the
/// same output file name, has the same bytes, for each target lsc ships
/// (x86_64 and arm64 Linux, arm64 macOS): no source path, and no time or
/// random value that differs between two builds, reaches the executable. On arm64 macOS the ad-hoc signature names
/// the output file (`a_macos_program_is_signed_under_its_file_name`), so
/// two builds compare only under one name: on Nov 25 2026 two builds of
/// a large program to `-o` names of different lengths differed in about 109k bytes
/// of signature and were taken for an unreproducible compiler.
#[test]
fn a_program_has_the_same_bytes_from_any_folder_under_one_name() {
    let directory = scratch("same-bytes");
    let program = "import util\n\nfn main[log]():\n  log(util.greeting())\n";
    let module = "pub fn greeting() -> str:\n  \"hi\\n\"\n";
    let near = directory.join("a");
    let far = directory.join("a-checkout-at-a-much-longer-path").join("deeper");
    for root in [&near, &far] {
        std::fs::create_dir_all(root.join("util")).unwrap();
        std::fs::write(root.join("p.lsc"), program).unwrap();
        std::fs::write(root.join("util").join("util.lsc"), module).unwrap();
    }
    for target in ["x86_64-linux", "arm64-linux", "arm64-macos"] {
        let mut built: Vec<Vec<u8>> = Vec::new();
        for (root, out) in [(&near, "one"), (&far, "two")] {
            std::fs::create_dir_all(directory.join(out)).unwrap();
            let file = directory.join(out).join("prog");
            let output = Command::new(lsc_bound())
                .current_dir(root)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_BUILD_CACHE", "off")
                .args(["build", "--target", target, "p.lsc", "-o"])
                .arg(&file)
                .checked_output();
            assert!(output.status.success(), "{target} from {root:?}: {}", text(&output.stderr));
            built.push(std::fs::read(&file).unwrap());
        }
        assert!(!built[0].is_empty(), "{target}: an empty build");
        assert!(
            built[0] == built[1],
            "{target}: two checkouts gave other bytes under one name ({} and {} bytes)",
            built[0].len(),
            built[1].len()
        );
    }
}

/// `--reached-only` and `--all-functions` are each taken once and never
/// together, and a JS or wasm32 build, which lowers every function its own
/// way, refuses either and writes nothing.
#[test]
fn reached_only_is_given_once_and_only_to_a_native_build() {
    let directory = scratch("reached-only");
    std::fs::write(directory.join("p.lsc"), "fn main[log]():\n  log(\"ok\")\n").unwrap();
    let refusals: &[(&[&str], &str)] = &[
        (
            &["build", "--reached-only", "p.lsc", "--reached-only", "-o", "twice"],
            "`--reached-only` is given twice\n",
        ),
        (
            &["build", "--target", "node", "--reached-only", "p.lsc", "-o", "node"],
            "`--reached-only` cuts a native build to the functions it reaches: `--target node` lowers every function\n",
        ),
        (
            &["build", "--target", "js", "--reached-only", "p.lsc", "-o", "js"],
            "`--reached-only` cuts a native build to the functions it reaches: `--target js` lowers every function\n",
        ),
        (
            &["build", "--target", "wasm32", "--reached-only", "p.lsc", "-o", "wasm"],
            "`--reached-only` cuts a native build to the functions it reaches: `--target wasm32` lowers every function\n",
        ),
        (
            &["build", "--all-functions", "p.lsc", "--all-functions", "-o", "twice"],
            "`--all-functions` is given twice\n",
        ),
        (
            &["build", "--all-functions", "--reached-only", "p.lsc", "-o", "twice"],
            "`--all-functions` builds every function and `--reached-only` only those the build reaches: give one\n",
        ),
        (
            &["build", "--target", "node", "--all-functions", "p.lsc", "-o", "node"],
            "`--all-functions` turns off a native build's cut to the functions it reaches: `--target node` has no such cut to turn off\n",
        ),
        (
            &["build", "--target", "js", "--all-functions", "p.lsc", "-o", "js"],
            "`--all-functions` turns off a native build's cut to the functions it reaches: `--target js` has no such cut to turn off\n",
        ),
        (
            &["build", "--target", "wasm32", "--all-functions", "p.lsc", "-o", "wasm"],
            "`--all-functions` turns off a native build's cut to the functions it reaches: `--target wasm32` has no such cut to turn off\n",
        ),
    ];
    for (args, message) in refusals {
        let got = lsc_in(&directory, args);
        assert_eq!(got.status.code(), Some(1), "lsc {args:?}: {}", text(&got.stderr));
        assert_eq!(text(&got.stderr), format!("error: {message}"), "{args:?}");
        for out in ["twice", "node", "node.mjs", "js", "js.mjs", "wasm"] {
            assert!(!directory.join(out).exists(), "{args:?} wrote {out}");
        }
    }
    let built = lsc_in(&directory, &["build", "--reached-only", "p.lsc", "-o", "cut"]);
    assert!(built.status.success(), "lsc build --reached-only: {}", text(&built.stderr));
    if runs_here() {
        let ran = Command::new(directory.join("cut")).checked_output();
        assert_eq!(text(&ran.stdout), "ok\n");
    }
}

/// `lsc` in `directory` with `directory/cache` as its cache home, the
/// build cache's log on and `env` set, and none of the cut's switches but
/// those `env` sets.
fn lsc_cached(directory: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_OUTPUT_LINK", "off");
    for name in [
        "LSC_BUILD_REACHED",
        "LSC_REACHED_ONLY",
        "LSC_REACHED_CHECK",
        "LSC_REACHED_SERVICES",
        "LSC_RUN_CACHE",
    ] {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    command.args(args).checked_output()
}

/// `lsc build` of `source` to `out` in `directory` (`lsc_cached`), which
/// must pass: its bytes, and what it said on standard error.
fn built_bytes(
    directory: &Path,
    extra: &[&str],
    env: &[(&str, &str)],
    source: &str,
    out: &str,
) -> (Vec<u8>, String) {
    let mut args = vec!["build"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&[source, "-o", out]);
    let got = lsc_cached(directory, &args, env);
    assert!(got.status.success(), "lsc {args:?} {env:?}: {}", text(&got.stderr));
    (std::fs::read(directory.join(out)).unwrap(), text(&got.stderr))
}

/// A large module, `big`, that a program imports for one helper: `helper`,
/// and 200 functions nothing but each other reaches.
fn big_module() -> String {
    let mut out = String::from("pub fn helper() -> int:\n  3\n");
    for i in 0..200 {
        out.push_str(&format!(
            "\npub fn part{i}(xs: List<str>) -> str:\n  let out = \"\"\n  for x in xs:\n    now out = out + f'{i}:${{x}}:${{x.length()}};'\n  if out.length() > {i}: return out.trim()\n  out + \"{i}\"\n"
        ));
    }
    out
}

/// A plain `lsc build`
/// cuts to what the program reaches, so its size follows calls, not
/// imports. A program that imports `big` for its one helper builds within
/// a few KiB of the same program with the helper of its own, where a whole
/// build (`--all-functions`) carries all of `big`. And one form: a plain
/// build, `--reached-only` and `--reached-only` with the plain form's two
/// switches spelled out are the same bytes under one cache key (the second
/// and third are hits of the first), the test form's switches key apart
/// (a miss), `--reached-only` under `LSC_BUILD_REACHED=off` is main's form
/// again (a hit of the test form's entry), and `--all-functions`, `LSC_BUILD_REACHED=off` and
/// `LSC_REACHED_ONLY=off` are the whole build's bytes under its key.
#[test]
fn a_plain_build_carries_only_what_it_reaches_in_one_form() {
    let directory = scratch("plain-cut");
    std::fs::create_dir_all(directory.join("big")).unwrap();
    std::fs::write(directory.join("big/big.lsc"), big_module()).unwrap();
    std::fs::write(directory.join("main.lsc"), "import big\n\nfn main[log]():\n  log(big.helper())\n")
        .unwrap();
    std::fs::write(
        directory.join("own.lsc"),
        "fn helper() -> int:\n  3\n\nfn main[log]():\n  log(helper())\n",
    )
    .unwrap();
    let (plain, said) = built_bytes(&directory, &[], &[], "main.lsc", "plain");
    assert_eq!(said, "lsc build: cache miss\n");
    let (own, _) = built_bytes(&directory, &[], &[], "own.lsc", "own");
    let (whole, said) = built_bytes(&directory, &["--all-functions"], &[], "main.lsc", "whole");
    assert_eq!(said, "lsc build: cache miss\n", "--all-functions took the cut build's entry");
    let (own_whole, _) = built_bytes(&directory, &["--all-functions"], &[], "own.lsc", "own-whole");
    let sizes =
        format!("plain {} (own {}), whole {} (own {})", plain.len(), own.len(), whole.len(), own_whole.len());
    assert!(plain.len() <= own.len() + 16 * 1024, "the import grew the plain build: {sizes}");
    assert!(
        whole.len() >= own_whole.len() + 64 * 1024,
        "the whole build carries less of big than expected: {sizes}"
    );
    assert!(plain.len() < whole.len(), "{sizes}");
    let plain_form = [("LSC_REACHED_CHECK", "full"), ("LSC_REACHED_SERVICES", "off")];
    for (extra, env, what) in [
        (&["--reached-only"][..], &[][..], "--reached-only"),
        (&["--reached-only"][..], &plain_form[..], "--reached-only in the plain form spelled out"),
    ] {
        let (bytes, said) = built_bytes(&directory, extra, env, "main.lsc", "same");
        assert_eq!(said, "lsc build: cache hit\n", "{what}");
        assert!(bytes == plain, "{what} gave other bytes than a plain build");
    }
    let test_form = [("LSC_REACHED_CHECK", "auto"), ("LSC_REACHED_SERVICES", "on")];
    let (tested, said) = built_bytes(&directory, &["--reached-only"], &test_form, "main.lsc", "test-form");
    assert_eq!(said, "lsc build: cache miss\n", "the test form took the plain form's entry");
    // The kill switch gives an explicit `--reached-only` main's form back
    // (the `auto` check and the services cut): the test form's entry.
    let (killed, said) =
        built_bytes(&directory, &["--reached-only"], &[("LSC_BUILD_REACHED", "off")], "main.lsc", "killed");
    assert_eq!(said, "lsc build: cache hit\n", "--reached-only under LSC_BUILD_REACHED=off");
    assert!(killed == tested, "--reached-only under LSC_BUILD_REACHED=off gave other bytes than main's form");
    for (env, what) in [
        (&[("LSC_BUILD_REACHED", "off")][..], "LSC_BUILD_REACHED=off"),
        (&[("LSC_REACHED_ONLY", "off")][..], "LSC_REACHED_ONLY=off"),
    ] {
        let (bytes, said) = built_bytes(&directory, &[], env, "main.lsc", "off");
        assert_eq!(said, "lsc build: cache hit\n", "{what}");
        assert!(bytes == whole, "{what} gave other bytes than --all-functions");
    }
    if runs_here() {
        for out in ["plain", "whole"] {
            let ran = Command::new(directory.join(out)).checked_output();
            assert_eq!(text(&ran.stdout), "3\n", "{out}");
        }
    }
}

/// A plain `lsc build`
/// cuts after the full check, so a type error in an imported module's
/// function nothing reaches still fails it, naming the line. The same
/// cut with the reached check (`LSC_REACHED_CHECK=reached`), which skips
/// that body, builds: so the cut ran, and the full check is what reports.
/// Under `LSC_BUILD_REACHED=off`, `--reached-only` takes main's `auto`
/// check and builds, as on main.
#[test]
fn a_plain_build_still_reports_a_type_error_nothing_reaches() {
    let directory = scratch("plain-cut-check");
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(
        directory.join("util/util.lsc"),
        "pub fn used() -> int:\n  7\n\npub fn broken() -> int:\n  \"not an int\"\n",
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.used())\n")
        .unwrap();
    for (extra, what) in
        [(&[][..], "a plain lsc build"), (&["--all-functions"][..], "lsc build --all-functions")]
    {
        let mut args = vec!["build"];
        args.extend_from_slice(extra);
        args.extend_from_slice(&["main.lsc", "-o", "out"]);
        let got = lsc_cached(&directory, &args, &[]);
        assert!(!got.status.success(), "{what} built: {}", text(&got.stderr));
        assert!(text(&got.stderr).contains("util/util.lsc:5"), "{what}: {}", text(&got.stderr));
        assert!(!directory.join("out").exists(), "{what} wrote out");
    }
    let (_, said) = built_bytes(&directory, &[], &[("LSC_REACHED_CHECK", "reached")], "main.lsc", "reached");
    assert!(said.contains("cache miss"), "{said}");
    // Under the kill switch an explicit `--reached-only` takes main's `auto`
    // check, which leaves the unreached body unreported, as on main.
    let (_, said) =
        built_bytes(&directory, &["--reached-only"], &[("LSC_BUILD_REACHED", "off")], "main.lsc", "killed");
    assert!(said.contains("cache miss"), "{said}");
}

/// `--reached-only`'s check (compiler/lsc/reach_check.lsc) of a
/// linked build whose only skipped bodies are a hidden module's: `hash`'s,
/// which `hash.sha256` links. The library module `shapes` is all reached,
/// so it skips none of its own. Every interface value unconditionally carries
/// the marker that `s is Sq` reads (lower_interfaces.lsc, `markerEntry` /
/// `entryCount`), with no whole-program `looks_inside` flag. Both forms of
/// `describe` must run as the whole build runs them and produce 0 differences
/// and 0 reported items under `LSC_REACHED_ONLY=verify`.
#[test]
fn a_reached_check_that_skips_only_a_hidden_modules_bodies_keeps_interface_tests() {
    if !runs_here() {
        return;
    }
    let shapes = "pub interface Shape:\n  fn area(self) -> int\n\n\
        pub struct Sq impl Shape:\n  side: int\n\n  fn area(self) -> int:\n    self.side.mul(self.side, saturate)\n\n\
        pub struct Rect impl Shape:\n  w: int\n  h: int\n\n  fn area(self) -> int:\n    self.w.mul(self.h, saturate)\n\n";
    let main = concat!(
        "import shapes\n\nfn main[log]():\n",
        "  log(shapes.describe(shapes.Sq(side: 3) as shapes.Shape))\n",
        "  log(shapes.describe(shapes.Rect(w: 2, h: 3) as shapes.Shape))\n",
        "  log(hash.sha256(\"abc\".bytes()).finish().hex())\n",
    );
    let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let cases = [
        (
            "looks",
            "pub fn describe(s: Shape) -> str:\n  if s is Sq: return f'square ${s.side}'\n  f'other ${s.area()}'\n",
            format!("square 3\nother 6\n{sha}\n"),
            0,
        ),
        (
            "plain",
            "pub fn describe(s: Shape) -> str:\n  f'other ${s.area()}'\n",
            format!("other 9\nother 6\n{sha}\n"),
            0,
        ),
    ];
    for (name, describe, expected, reported) in cases {
        let directory = scratch(&format!("reached-looks-inside-{name}"));
        std::fs::create_dir_all(directory.join("shapes")).unwrap();
        std::fs::write(directory.join("shapes/shapes.lsc"), format!("{shapes}{describe}")).unwrap();
        std::fs::write(directory.join("main.lsc"), main).unwrap();
        let build = |args: &[&str], verify: bool| {
            let mut command = Command::new(lsc_bound());
            command
                .current_dir(&directory)
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("XDG_CACHE_HOME", directory.join("cache"))
                .env("LSC_BUILD_CACHE", "off");
            if verify {
                // The reached check's form, as `lsc test` hands its child:
                // a plain `--reached-only` build takes the full check and
                // compares none (reach.lsc, `reachedVerifyOf`).
                command.env("LSC_REACHED_ONLY", "verify").env("LSC_REACHED_CHECK", "auto");
            }
            let got = command.args(args).checked_output();
            assert!(got.status.success(), "{name}: lsc {args:?}: {}", text(&got.stderr));
            got
        };
        build(&["build", "main.lsc", "-o", "whole"], false);
        build(&["build", "--reached-only", "main.lsc", "-o", "cut"], false);
        let verified = text(&build(&["build", "--reached-only", "main.lsc", "-o", "verified"], true).stderr);
        // Some library bodies skipped (hash's), no difference and no
        // conservative flag report from the full check.
        let line = verified
            .lines()
            .find(|line| line.contains(" library bodies checked"))
            .unwrap_or_else(|| panic!("{name}: no verify line: {verified}"));
        let counts: Vec<usize> = line.split(' ').filter_map(|word| word.parse().ok()).collect();
        assert!(counts.len() >= 2 && counts[0] < counts[1], "{name}: the check skipped no body: {line}");
        assert!(line.contains(" 0 differences,"), "{name}: {line}");
        assert!(line.contains(&format!(" {reported} reported,")), "{name}: {line}");
        for built in ["whole", "cut"] {
            let ran = Command::new(directory.join(built)).checked_output();
            assert!(ran.status.success(), "{name}: {built}: {}", text(&ran.stderr));
            assert_eq!(text(&ran.stdout), expected, "{name}: {built}");
        }
    }
}

/// `LSC_REACHED_ONLY=off` beats `--reached-only`: a build given the flag
/// under the kill switch builds every function, so a lowering gap in a
/// function `main` never calls stops it, as the hints that name the switch
/// say (reach.lsc, `reachedOnlyCut`).
#[test]
fn reached_only_off_beats_the_flag() {
    let directory = scratch("reached-only-off");
    std::fs::write(
        directory.join("gap.lsc"),
        "fn unreached() -> float64:\n  0.to(int128, wrap).to(float64)\n\nfn main[log]():\n  log(\"reached\")\n",
    )
    .unwrap();
    let cut = Command::new(lsc_bound())
        .current_dir(&directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_REACHED_ONLY")
        .args(["build", "--reached-only", "gap.lsc", "-o", "cut"])
        .checked_output();
    assert!(cut.status.success(), "lsc build --reached-only: {}", text(&cut.stderr));
    // `lsc build`'s path (driver.lsc) and lsc2's raw form (main.lsc), which a
    // build child runs.
    for (args, out) in [
        (&["build", "--reached-only", "gap.lsc", "-o", "whole"][..], "whole"),
        (&["--reached-only", "gap.lsc", "-o", "raw"][..], "raw"),
    ] {
        let whole = Command::new(lsc_bound())
            .current_dir(&directory)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_REACHED_ONLY", "off")
            .args(args)
            .checked_output();
        let said = text(&whole.stderr);
        assert!(!whole.status.success(), "LSC_REACHED_ONLY=off with {args:?} built: {said}");
        assert!(said.contains("lsc has no `int128` to a float yet"), "LSC_REACHED_ONLY=off {args:?}: {said}");
        assert!(!directory.join(out).exists(), "LSC_REACHED_ONLY=off {args:?} wrote an executable");
    }
}

/// `LSC_ALLOC_REPORT` on a second `--symbols` build, whose executable the
/// build cache already holds, still prints the report: the build skips
/// only the executable's lookup (build_cache.lsc, `cachedBuildWith`), keeps
/// its other caches, and writes the same bytes; a third build without it
/// takes the kept executable again.
#[test]
fn alloc_report_prints_on_a_build_the_cache_holds() {
    if !runs_here() {
        return;
    }
    let directory = scratch("alloc-report");
    std::fs::write(
        directory.join("spin.lsc"),
        // `spin` calls itself, so it is no leaf, which the inliner would
        // copy into `main` (codegen/inline.lsc, `isLeaf`).
        "fn spin(n: int in 0..1000) -> int:\n  let i = 0\n  let total = 0\n  while i < n:\n    now total = total.add(i, saturate)\n    now i = i.add(1, saturate)\n  if n > 500: return spin(n - 500)\n  total\n\nfn main[log]():\n  log(spin(40))\n",
    )
    .unwrap();
    let cache = directory.join("cache");
    let build = |out: &str, report: bool| -> String {
        let mut command = Command::new(lsc_bound());
        command
            .current_dir(&directory)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_BUILD_CACHE_LOG", "1")
            .env("XDG_CACHE_HOME", &cache)
            .env_remove("LSC_ALLOC_REPORT");
        if report {
            command.env("LSC_ALLOC_REPORT", "spin");
        }
        let output = command.args(["build", "--symbols", "spin.lsc", "-o", out]).checked_output();
        assert!(output.status.success(), "lsc build {out}: {}", text(&output.stderr));
        text(&output.stderr)
    };
    let first = build("first", false);
    assert!(!first.contains("lsc allocation report"), "{first}");
    let second = build("second", true);
    // The report's own head (codegen/alloc_report.lsc,
    // `x86AllocationReport`), not one of the lines that say why there is
    // none, which start the same way.
    assert!(
        second.lines().any(|line| line.starts_with("lsc allocation report: ")
            && line.contains("spin (x86_64): ")
            && line.contains(" ops, ")
            && line.contains(" webs of ")),
        "no report: {second}"
    );
    assert!(
        second.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_ALLOC_REPORT"),
        "{second}"
    );
    assert!(
        !second.lines().any(|line| line == "lsc build: cache off" || line == "lsc build: cache hit"),
        "{second}"
    );
    assert!(
        std::fs::read(directory.join("first")).unwrap() == std::fs::read(directory.join("second")).unwrap(),
        "the report changed the executable"
    );
    let third = build("third", false);
    assert!(
        third.lines().any(|line| line == "lsc build: cache hit") && !third.contains("lsc allocation report"),
        "{third}"
    );
    let ran = Command::new(directory.join("second")).checked_output();
    assert_eq!(text(&ran.stdout), "780\n");
}
