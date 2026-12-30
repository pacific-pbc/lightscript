//! Multi-module imports, cross-module aliases, warm cache invalidation,
//! relink-path, and exhaustive diagnostic tests for `T.values()` and
//! `T.parse(s)`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn target_tmpdir() -> PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = target_tmpdir().join("cases_enum_parse").join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, body) in files {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, body).unwrap();
    }
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc_with_cache(dir: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", cache)
        .args(args)
        .output()
        .unwrap()
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

/// Multi-module imports (`defs.Mode`, `import defs.{Mode}`), cross-module
/// plain aliases (`reexport.LocalMode.fast`, `.values()`, `.parse(s)` and
/// mixed-union `reexport.LocalShape.empty`), and zero `lsc/json` dependency —
/// verified identically on native and Node.
#[test]
fn cross_module_imports_and_aliases_native_and_node() {
    let dir = workspace(
        "cross_module",
        &[
            (
                "defs/defs.lsc",
                concat!(
                    "pub type Mode = .fast | .slow | .turbo\n",
                    "\n",
                    "pub struct Circle:\n",
                    "  r: int\n",
                    "\n",
                    "pub type Shape = Circle | .empty\n",
                ),
            ),
            (
                "reexport/reexport.lsc",
                concat!(
                    "import defs\n",
                    "\n",
                    "pub type LocalMode = defs.Mode\n",
                    "pub type LocalShape = defs.Shape\n",
                ),
            ),
            (
                "main.lsc",
                concat!(
                    "import defs\n",
                    "import defs.{Mode}\n",
                    "import reexport\n",
                    "import reexport.{LocalMode}\n",
                    "\n",
                    "fn main[log]():\n",
                    "  log(defs.Mode.values().map(.text()).join(\",\"))\n",
                    "  log((defs.Mode.parse(\"fast\") catch null) == defs.Mode.fast)\n",
                    "  log((Mode.parse(\"turbo\") catch null) == Mode.turbo)\n",
                    "  log(Mode.parse(\"nope\") is ParseError)\n",
                    "  err = defs.Mode.parse(\"SENTINEL_CROSS\")\n",
                    "  log(if err is ParseError: err.message + \"|\" + err.at.text() else: \"ok\")\n",
                    "  log(reexport.LocalMode.fast == defs.Mode.fast)\n",
                    "  log(reexport.LocalMode.values() == defs.Mode.values())\n",
                    "  log((reexport.LocalMode.parse(\"slow\") catch null) == reexport.LocalMode.slow)\n",
                    "  log(LocalMode.values().length())\n",
                    "  log((LocalMode.parse(\"turbo\") catch null) == LocalMode.turbo)\n",
                    "  log(reexport.LocalShape.empty == defs.Shape.empty)\n",
                    "  log(reexport.LocalShape.empty.text())\n",
                ),
            ),
        ],
    );
    let expected = "fast,slow,turbo\ntrue\ntrue\ntrue\ninvalid `defs.Mode` case|0\ntrue\ntrue\ntrue\n3\ntrue\ntrue\nempty\n";
    for target in [&[][..], &["--target", "node"][..]] {
        let mut args = vec!["run"];
        args.extend_from_slice(target);
        args.push("main.lsc");
        let out = lsc(&dir, &args);
        assert!(
            out.status.success(),
            "target {target:?} failed:\nstderr: {}\nstdout: {}",
            text(&out.stderr),
            text(&out.stdout)
        );
        assert_eq!(text(&out.stdout), expected, "target {target:?} stdout mismatch");
    }
}

/// Warm-cache invalidation sequence across `link`, `check`, `lower`, and
/// `encode` caches while mutating `defs/defs.lsc`:
/// 1. Add `.turbo` (2 -> 3 cases).
/// 2. Rename `.slow` to `.lazy` at constant count (2 cases, `uint8 in 0..1`).
/// 3. Reorder `.fast | .lazy` to `.lazy | .fast` at constant count and name set.
/// 4. Flip `type Mode` from case-only to mixed union `Circle | .fast` while
///    leaving `reexport.lsc`, `main.lsc`, and `alias_only.lsc` unchanged ->
///    warm `lsc check` fails loudly with the tailored mixed-union error both
///    on `main.lsc` and on `alias_only.lsc` (which only imports `reexport` and
///    calls `reexport.LocalMode.values()`).
/// 5. Replace `type Mode` with `pub struct Mode` (losing all cases) while
///    leaving `reexport.lsc`, `main.lsc`, and `alias_only.lsc` unchanged ->
///    warm cache invalidates `reexport`'s propagated case alias info:
///    `alias_only.lsc` (`reexport.LocalMode.values()`) fails with the tailored
///    `concrete closed case type` error naming `LocalMode`, and `main.lsc`
///    (which reads `reexport.LocalMode.fast` as a value) fails with
///    `has no item \`LocalMode\``.
#[test]
fn warm_cache_invalidation_sequence() {
    let dir = workspace(
        "warm_cache",
        &[
            ("defs/defs.lsc", "pub type Mode = .fast | .slow\n"),
            ("reexport/reexport.lsc", "import defs\n\npub type LocalMode = defs.Mode\n"),
            (
                "main.lsc",
                concat!(
                    "import defs\n",
                    "import reexport\n",
                    "\n",
                    "fn show(s: str) -> str:\n",
                    "  if m := defs.Mode.parse(s) catch null: return \"ok:\" + m.text()\n",
                    "  \"err\"\n",
                    "\n",
                    "fn main[log]():\n",
                    "  log(defs.Mode.values().map(.text()).join(\",\"))\n",
                    "  log(reexport.LocalMode.values().map(.text()).join(\",\"))\n",
                    "  log(show(\"fast\") + \" \" + show(\"slow\") + \" \" + show(\"turbo\") + \" \" + show(\"lazy\"))\n",
                    "  log((reexport.LocalMode.parse(\"fast\") catch null) == reexport.LocalMode.fast)\n",
                ),
            ),
            (
                "alias_only.lsc",
                concat!(
                    "import reexport\n",
                    "\n",
                    "fn main[log]():\n",
                    "  log(reexport.LocalMode.values().map(.text()).join(\",\"))\n",
                ),
            ),
        ],
    );
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();

    let run_file = |file: &str, label: &str| -> String {
        let out = lsc_with_cache(&dir, &cache, &["run", file]);
        assert!(
            out.status.success(),
            "{label} ({file}) failed:\nstderr: {}\nstdout: {}",
            text(&out.stderr),
            text(&out.stdout)
        );
        text(&out.stdout)
    };

    // Cold build + warm hit with original 2 cases (warming both `main.lsc`
    // and `alias_only.lsc` in the shared cache).
    let initial = "fast,slow\nfast,slow\nok:fast ok:slow err err\ntrue\n";
    assert_eq!(run_file("main.lsc", "cold"), initial);
    assert_eq!(run_file("main.lsc", "warm"), initial);
    assert_eq!(run_file("alias_only.lsc", "cold_alias_only"), "fast,slow\n");
    assert_eq!(run_file("alias_only.lsc", "warm_alias_only"), "fast,slow\n");

    // Step 1: Add `.turbo`.
    std::fs::write(dir.join("defs/defs.lsc"), "pub type Mode = .fast | .slow | .turbo\n").unwrap();
    assert_eq!(
        run_file("main.lsc", "step1_add_turbo"),
        "fast,slow,turbo\nfast,slow,turbo\nok:fast ok:slow ok:turbo err\ntrue\n"
    );
    assert_eq!(run_file("alias_only.lsc", "step1_alias_only"), "fast,slow,turbo\n");

    // Step 2: Rename `.slow` -> `.lazy` (constant count 2, `uint8 in 0..1`).
    std::fs::write(dir.join("defs/defs.lsc"), "pub type Mode = .fast | .lazy\n").unwrap();
    assert_eq!(
        run_file("main.lsc", "step2_rename_lazy"),
        "fast,lazy\nfast,lazy\nok:fast err err ok:lazy\ntrue\n"
    );
    assert_eq!(run_file("alias_only.lsc", "step2_alias_only"), "fast,lazy\n");

    // Step 3: Reorder `.fast | .lazy` -> `.lazy | .fast` (same count and name set).
    std::fs::write(dir.join("defs/defs.lsc"), "pub type Mode = .lazy | .fast\n").unwrap();
    assert_eq!(
        run_file("main.lsc", "step3_reorder"),
        "lazy,fast\nlazy,fast\nok:fast err err ok:lazy\ntrue\n"
    );
    assert_eq!(run_file("alias_only.lsc", "step3_alias_only"), "lazy,fast\n");

    // Step 4: Flip `Mode` from case-only to mixed union while keeping
    // `reexport.lsc`, `main.lsc`, and `alias_only.lsc` untouched.
    std::fs::write(
        dir.join("defs/defs.lsc"),
        "pub struct Circle:\n  r: int\n\npub type Mode = Circle | .fast\n",
    )
    .unwrap();
    let checked = lsc_with_cache(&dir, &cache, &["check", "main.lsc"]);
    assert!(
        !checked.status.success(),
        "step4_mixed_union unexpectedly succeeded:\nstdout: {}\nstderr: {}",
        text(&checked.stdout),
        text(&checked.stderr)
    );
    let stderr = text(&checked.stderr);
    assert!(
        stderr.contains("Circle") && stderr.contains("closed case-only type"),
        "step4_mixed_union expected tailored mixed-union error naming Circle, got:\n{stderr}"
    );
    assert!(
        !stderr.contains("$case_values:") && !stderr.contains("$case_parse:"),
        "step4_mixed_union leaked internal helper name:\n{stderr}"
    );

    let checked_alias = lsc_with_cache(&dir, &cache, &["check", "alias_only.lsc"]);
    assert!(
        !checked_alias.status.success(),
        "step4_alias_only unexpectedly succeeded:\nstdout: {}\nstderr: {}",
        text(&checked_alias.stdout),
        text(&checked_alias.stderr)
    );
    let stderr_alias = text(&checked_alias.stderr);
    assert!(
        stderr_alias.contains("LocalMode")
            && stderr_alias.contains("Circle")
            && stderr_alias.contains("closed case-only type"),
        "step4_alias_only expected tailored mixed-union error naming LocalMode and Circle, got:\n{stderr_alias}"
    );
    assert!(
        !stderr_alias.contains("$case_values:") && !stderr_alias.contains("$case_parse:"),
        "step4_alias_only leaked internal helper name:\n{stderr_alias}"
    );

    // Step 5: `defs.Mode` loses all its cases (becomes a plain struct) while
    // `reexport.lsc`, `main.lsc`, and `alias_only.lsc` stay unchanged -> warm
    // cache invalidates `reexport`'s propagated case alias info.
    std::fs::write(dir.join("defs/defs.lsc"), "pub struct Mode:\n  x: int\n").unwrap();
    let checked_alias_struct = lsc_with_cache(&dir, &cache, &["check", "alias_only.lsc"]);
    assert!(
        !checked_alias_struct.status.success(),
        "step5_alias_only unexpectedly succeeded:\nstdout: {}\nstderr: {}",
        text(&checked_alias_struct.stdout),
        text(&checked_alias_struct.stderr)
    );
    let stderr_alias_struct = text(&checked_alias_struct.stderr);
    assert!(
        stderr_alias_struct.contains("LocalMode")
            && stderr_alias_struct.contains("concrete closed case type"),
        "step5_alias_only expected tailored error naming LocalMode and concrete closed case type, got:\n{stderr_alias_struct}"
    );
    assert!(
        !stderr_alias_struct.contains("$case_values:") && !stderr_alias_struct.contains("$case_parse:"),
        "step5_alias_only leaked internal helper name:\n{stderr_alias_struct}"
    );

    let checked_struct = lsc_with_cache(&dir, &cache, &["check", "main.lsc"]);
    assert!(
        !checked_struct.status.success(),
        "step5_no_cases unexpectedly succeeded:\nstdout: {}\nstderr: {}",
        text(&checked_struct.stdout),
        text(&checked_struct.stderr)
    );
    let stderr_struct = text(&checked_struct.stderr);
    assert!(
        stderr_struct.contains("has no item `LocalMode`"),
        "step5_no_cases expected link refusal on value access reexport.LocalMode.fast, got:\n{stderr_struct}"
    );
    assert!(
        !stderr_struct.contains("$case_values:") && !stderr_struct.contains("$case_parse:"),
        "step5_no_cases leaked internal helper name:\n{stderr_struct}"
    );
}

/// Programs that trigger `unreachedLibrary` relink (e.g. a local named `hash`)
/// still synthesize case helpers on the relink path on both native and Node.
#[test]
fn unreached_library_relink_with_case_helpers() {
    let dir = workspace(
        "relink_case_helpers",
        &[(
            "main.lsc",
            concat!(
                "type Mode = .fast | .slow\n",
                "\n",
                "fn main[log]():\n",
                "  hash = \"abc\"\n",
                "  log(hash.upper())\n",
                "  log(Mode.values().map(.text()).join(\",\"))\n",
                "  log((Mode.parse(\"slow\") catch null) == .slow)\n",
            ),
        )],
    );
    let expected = "ABC\nfast,slow\ntrue\n";
    for target in [&[][..], &["--target", "node"][..]] {
        let mut args = vec!["run"];
        args.extend_from_slice(target);
        args.push("main.lsc");
        let out = lsc(&dir, &args);
        assert!(
            out.status.success(),
            "relink target {target:?} failed:\nstderr: {}\nstdout: {}",
            text(&out.stderr),
            text(&out.stdout)
        );
        assert_eq!(text(&out.stdout), expected, "relink target {target:?} stdout mismatch");
    }
}

/// Comprehensive negative diagnostics: every ineligible receiver and bad
/// arity/type/label/`now` call produces a loud, tailored error and never
/// leaks an internal `$case_values:` / `$case_parse:` helper name.
#[test]
fn error_diagnostics_all_variants() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "mixed_parse",
            "struct Circle:\n  r: int\ntype Shape = Circle | .empty\nfn main[log]():\n  log(Shape.parse(\"empty\") is ParseError)\n",
            &["Shape.parse", "Circle", "closed case-only type"],
        ),
        (
            "nullable_parse",
            "type Maybe = .yes | null\nfn main[log]():\n  log(Maybe.parse(\"yes\") is ParseError)\n",
            &["Maybe.parse", "null", "closed case-only type"],
        ),
        (
            "union_of_cases_parse",
            "type Effect = .read | .write\ntype Access = .read | .admin\ntype Either = Effect | Access\nfn main[log]():\n  log(Either.parse(\"read\") is ParseError)\n",
            &["Either", "declares no cases of its own", "Effect.parse", "Access.parse"],
        ),
        (
            "struct_parse",
            "struct Point:\n  x: int\nfn main[log]():\n  log(Point.parse(\"x\") is ParseError)\n",
            &["Point.parse", "concrete closed case type"],
        ),
        (
            "primitive_values",
            "fn main[log]():\n  log(str.values().length())\n",
            &["str.values", "concrete closed case type"],
        ),
        (
            "int_values",
            "fn main[log]():\n  log(int.values().length())\n",
            &["int.values", "concrete closed case type"],
        ),
        (
            "type_param_parse",
            "fn run<T>(x: T) -> bool:\n  T.parse(\"a\") is ParseError\nfn main[log]():\n  log(run(1))\n",
            &["T.parse", "type parameter"],
        ),
        (
            "values_arity",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.values(1).length())\n",
            &["Mode.values", "takes 0 arguments, found 1"],
        ),
        (
            "parse_zero_args",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.parse() is ParseError)\n",
            &["Mode.parse", "takes 1 argument, found 0"],
        ),
        (
            "parse_two_args",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.parse(\"a\", \"b\") is ParseError)\n",
            &["Mode.parse", "takes 1 argument, found 2"],
        ),
        (
            "parse_wrong_type",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.parse(42) is ParseError)\n",
            &["expected `str`, found `int`"],
        ),
        (
            "now_values",
            "type Mode = .fast | .slow\nfn main[log]():\n  log((now Mode.values()).length())\n",
            &["Mode.values", "remove `now`"],
        ),
        (
            "now_parse",
            "type Mode = .fast | .slow\nfn main[log]():\n  log((now Mode.parse(\"fast\")) is ParseError)\n",
            &["Mode.parse", "remove `now`"],
        ),
        (
            "parse_label",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.parse(text: \"fast\") is ParseError)\n",
            &["unexpected argument label `text`"],
        ),
        (
            "values_label",
            "type Mode = .fast | .slow\nfn main[log]():\n  log(Mode.values(a: 1).length())\n",
            &["unexpected argument label `a`"],
        ),
        (
            "values_spread",
            "type Mode = .fast | .slow\nfn main[log]():\n  xs: List<str> = []\n  log(Mode.values(...xs).length())\n",
            &["Mode.values", "does not take a spread argument"],
        ),
        (
            "parse_spread",
            "type Mode = .fast | .slow\nfn main[log]():\n  xs = [\"fast\"]\n  log(Mode.parse(...xs) is ParseError)\n",
            &["Mode.parse", "does not take a spread argument"],
        ),
        (
            "values_block",
            "type Mode = .fast | .slow\nfn main[log]():\n  Mode.values():\n    log(\"hi\")\n",
            &["Mode.values", "does not take a block"],
        ),
        (
            "parse_block",
            "type Mode = .fast | .slow\nfn main[log]():\n  Mode.parse(\"fast\"):\n    log(\"hi\")\n",
            &["Mode.parse", "does not take a block"],
        ),
    ];

    for (name, source, expected_substrings) in cases {
        let dir = workspace(&format!("err_{name}"), &[("main.lsc", source)]);
        let out = lsc(&dir, &["check", "main.lsc"]);
        assert!(
            !out.status.success(),
            "{name} unexpectedly compiled:\nstdout: {}\nstderr: {}",
            text(&out.stdout),
            text(&out.stderr)
        );
        let stderr = text(&out.stderr);
        for needle in *expected_substrings {
            assert!(stderr.contains(needle), "{name}: expected `{needle}` in stderr, got:\n{stderr}");
        }
        assert!(
            !stderr.contains("$case_values:") && !stderr.contains("$case_parse:"),
            "{name}: leaked internal helper name in stderr:\n{stderr}"
        );
    }

    // Cross-module union-of-cases receiver (`defs.Either.values()`) also produces
    // the tailored error instead of a missing-value link error.
    let cross_err = workspace(
        "err_cross_either",
        &[
            (
                "defs/defs.lsc",
                "pub type Effect = .read | .write\npub type Access = .read | .admin\npub type Either = Effect | Access\n",
            ),
            ("main.lsc", "import defs\n\nfn main[log]():\n  log(defs.Either.values().length())\n"),
        ],
    );
    let out = lsc(&cross_err, &["check", "main.lsc"]);
    assert!(!out.status.success(), "cross_either unexpectedly compiled");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("declares no cases of its own") && stderr.contains("Effect.values"),
        "cross_either expected tailored union-of-cases error, got:\n{stderr}"
    );
    assert!(
        !stderr.contains("$case_values:") && !stderr.contains("$case_parse:"),
        "cross_either leaked internal helper name:\n{stderr}"
    );
}
