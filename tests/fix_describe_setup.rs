//! `lsc fix` handles `describe` blocks whose shared setup lines are copied
//! into two or more `it` tests:
//!
//! - A `.test.lsc` file with a `describe` setup block does not stand aside or
//!   block `lsc fix --errors-only --root-only` from repairing sibling `.lsc`
//!   files in the same folder.
//! - Rewrites on copied setup lines (renamed built-ins, unlabeled deadlines,
//!   unreached submodules, binding keywords) are applied once cleanly without
//!   duplicating edits or notes.
//! - Per-copy soundness is preserved across sibling `it` tests: `--prod` and
//!   `--prod-prints` check every copy's type before rewriting `print` to `log`,
//!   `deadline-labels` checks every copy's resolved method before inserting
//!   `timeout_ms:`, `null-string-default` checks every copy for `null` tests,
//!   and `empty-list-type` does not infer a shared setup list's element type
//!   from only one `it` test.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .output()
        .unwrap()
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_describe_setup")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    for (path, text) in files {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    dir
}

fn said(out: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Reproducer: a folder has an ordinary `.lsc` file needing a `let` -> `now`
/// reassignment fix alongside a `.test.lsc` file whose `describe` block has a
/// shared setup line copied into multiple `it` tests. `lsc fix --errors-only
/// --root-only` fixes the `.lsc` file cleanly instead of exiting 1 on the
/// `describe` block.
#[test]
fn errors_only_root_only_fixes_sibling_file_beside_describe_setup() {
    let catalog =
        "fn catalog(flag: bool) -> str:\n  let fields = \"a\"\n  if flag:\n    fields = \"b\"\n  fields\n";
    let test = "import lsc/testing\n\ndescribe \"follow material wire\":\n  base = catalog(true)\n  it \"first\":\n    testing.expect(base == \"b\", \"first\")!\n  it \"second\":\n    testing.expect(base.length() == 1, \"second\")!\n";
    let dir = workspace(
        "errors-only-sibling",
        &[("wordsourcesio/speechcatalog.lsc", catalog), ("wordsourcesio/followmaterialwire.test.lsc", test)],
    );
    let out = lsc(&dir, &["fix", "--errors-only", "--root-only", "wordsourcesio/"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(!text.contains("stands aside"), "{text}");
    assert!(!text.contains("does not support"), "{text}");
    let fixed_catalog = std::fs::read_to_string(dir.join("wordsourcesio/speechcatalog.lsc")).unwrap();
    assert_eq!(
        fixed_catalog,
        "fn catalog(flag: bool) -> str:\n  let fields = \"a\"\n  if flag:\n    now fields = \"b\"\n  fields\n",
        "{text}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("wordsourcesio/followmaterialwire.test.lsc")).unwrap(),
        test,
        "{text}"
    );
    let checked = lsc(&dir, &["check", "--lib", "wordsourcesio/"]);
    assert_eq!(checked.status.code(), Some(0), "{}", said(&checked));
    let tested = lsc(&dir, &["test", "wordsourcesio/"]);
    assert_eq!(tested.status.code(), Some(0), "{}", said(&tested));
}

/// A renamed built-in on a `describe` setup line copied into two `it` tests is
/// rewritten once (with one note, not one per test copy).
#[test]
fn renamed_builtin_in_describe_setup_is_rewritten_once() {
    let before =
        "describe \"d\":\n  x = float64.parse(\"1\")\n  it \"a\":\n    pass\n  it \"b\":\n    pass\n";
    let after =
        "describe \"d\":\n  x = float64.fromText(\"1\")\n  it \"a\":\n    pass\n  it \"b\":\n    pass\n";
    let dir = workspace("renamed-builtin", &[("x.test.lsc", before)]);
    let check = lsc(&dir, &["fix", "--check", "x.test.lsc"]);
    let check_text = said(&check);
    assert_eq!(check.status.code(), Some(3), "{check_text}");
    assert!(!check_text.contains("stands aside"), "{check_text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), before);

    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), after, "{text}");
    assert_eq!(
        text.matches("x.test.lsc:2:14: warning:").count(),
        1,
        "expected one warning note for the copied line:\n{text}"
    );
    assert!(text.contains("float-from-text at 1 place"), "{text}");
}

/// An unreached module of a package whose test file has a `describe` setup
/// line copied into two `it` tests is fixed rather than standing aside.
#[test]
fn unreached_module_with_describe_setup_is_fixed() {
    let extra_test = "describe \"extra\":\n  base = 1.bit_or(0)\n  it \"counts\":\n    t = count().text() + base.text()\n  it \"again\":\n    t = base.text()\n";
    let dir = workspace(
        "unreached-describe",
        &[
            ("app/package.lsc", "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n"),
            ("app/main.lsc", "fn main[log](): log(\"x\")\n"),
            ("app/extra/extra.lsc", "pub fn count() -> int: 1\n"),
            ("app/extra/extra.test.lsc", extra_test),
        ],
    );
    let check = lsc(&dir, &["fix", "--check", "app"]);
    assert_eq!(check.status.code(), Some(3), "{}", said(&check));
    let out = lsc(&dir, &["fix", "app"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("app/extra/extra.test.lsc")).unwrap(),
        extra_test.replace("1.bit_or(0)", "1.bitOr(0)"),
        "{text}"
    );
}

/// `--prod` and `--prod-prints` inspect every copy of a `describe` setup
/// `print`: if any copy prints a non-loggable value, `--prod` refuses at the
/// first copy of the place the walk meets first, and `--prod-prints` leaves
/// `print` alone; when every copy prints a loggable value, `print` becomes
/// `log` once.
#[test]
fn prod_checks_every_copy_of_a_describe_setup_print() {
    let both_bad = "struct One:\n  value: int\n\nstruct Two:\n  value: bool\n\ndescribe \"d\" [log]:\n  show = value => print(value)\n  it \"one\":\n    show(One(value: 1))\n  it \"two\":\n    show(Two(value: true))\n";
    let dir_a = workspace("prod-both-bad", &[("x.test.lsc", both_bad)]);
    let out_a = lsc(&dir_a, &["fix", "--prod", "x.test.lsc"]);
    let text_a = said(&out_a);
    assert_eq!(out_a.status.code(), Some(1), "{text_a}");
    assert!(text_a.contains("cannot rewrite `print` of a `One` value"), "{text_a}");
    assert_eq!(std::fs::read_to_string(dir_a.join("x.test.lsc")).unwrap(), both_bad);

    let first_bad_second_ok = "struct One:\n  value: int\n\ndescribe \"d\" [log]:\n  show = value => print(value)\n  it \"one\":\n    show(One(value: 1))\n  it \"two\":\n    show(1)\n";
    let dir_b = workspace("prod-mixed", &[("x.test.lsc", first_bad_second_ok)]);
    let out_b = lsc(&dir_b, &["fix", "--prod", "x.test.lsc"]);
    let text_b = said(&out_b);
    assert_eq!(out_b.status.code(), Some(1), "{text_b}");
    assert!(text_b.contains("cannot rewrite `print` of a `One` value"), "{text_b}");
    assert_eq!(std::fs::read_to_string(dir_b.join("x.test.lsc")).unwrap(), first_bad_second_ok);

    let out_b_prints = lsc(&dir_b, &["fix", "--errors-only", "--prod-prints", "x.test.lsc"]);
    let text_b_prints = said(&out_b_prints);
    assert_eq!(
        std::fs::read_to_string(dir_b.join("x.test.lsc")).unwrap(),
        first_bad_second_ok,
        "`--prod-prints` must not rewrite `print` when another copy passes a non-loggable value:\n{text_b_prints}"
    );

    let both_ok = "describe \"d\" [log]:\n  show = value => print(value)\n  it \"one\":\n    show(1)\n  it \"two\":\n    show(2)\n";
    let dir_c = workspace("prod-both-ok", &[("x.test.lsc", both_ok)]);
    let out_c = lsc(&dir_c, &["fix", "--prod", "x.test.lsc"]);
    let text_c = said(&out_c);
    assert_eq!(out_c.status.code(), Some(0), "{text_c}");
    assert_eq!(
        std::fs::read_to_string(dir_c.join("x.test.lsc")).unwrap(),
        both_ok.replace("print(value)", "log(value)"),
        "{text_c}"
    );
    let checked = lsc(&dir_c, &["check", "x.test.lsc"]);
    assert_eq!(checked.status.code(), Some(0), "{}", said(&checked));
}

/// Soundness: a `describe` setup variable mutated in one `it` and only read in
/// another gets `mut` when missing, and keeps `mut` when already present.
#[test]
fn describe_setup_binding_mutated_in_one_it_and_read_in_another() {
    let missing_mut = "import lsc/testing\n\ndescribe \"shared list\":\n  xs = [1]\n  it \"mutates\":\n    now xs.push(2)\n    testing.expect(xs.length() == 2, \"pushed\")!\n  it \"reads\":\n    testing.expect(xs.length() == 1, \"fresh copy\")!\n";
    let with_mut = missing_mut.replace("  xs = [1]\n", "  mut xs = [1]\n");

    let dir = workspace("shared-mut", &[("x.test.lsc", missing_mut)]);
    let out = lsc(&dir, &["fix", "--errors-only", "x.test.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), with_mut, "{text}");
    let tested = lsc(&dir, &["test", "x.test.lsc"]);
    assert_eq!(tested.status.code(), Some(0), "{}", said(&tested));

    // A second full `lsc fix` run leaves `mut xs = [1]` intact.
    let again = lsc(&dir, &["fix", "x.test.lsc"]);
    let again_text = said(&again);
    assert_eq!(again.status.code(), Some(0), "{again_text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), with_mut, "{again_text}");
}

/// Soundness: `null-string-default` does not append `?: ""` to a `describe`
/// setup `slice` binding when a sibling `it` test checks `is null` on it.
#[test]
fn describe_setup_str_null_is_not_rewritten_when_sibling_it_tests_null() {
    let source = "import lsc/testing\n\ndescribe \"slice\":\n  part = \"abc\".slice(1)\n  it \"checks null\":\n    if part is null:\n      testing.expect(false, \"unexpected\")!\n  it \"uses\":\n    n = part.length()\n    testing.expect(n == 2, \"len\")!\n";
    let dir = workspace("str-null-sibling", &[("x.test.lsc", source)]);
    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert!(!text.contains("stands aside"), "{text}");
    assert!(!text.contains("does not support"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(),
        source,
        "`null-string-default` must not rewrite a setup binding tested against `null` in another `it`:\n{text}"
    );
}

/// Soundness: `empty-list-type` does not infer a `describe` setup `[]`
/// binding's element type from only one `it` test when another `it` test uses
/// a different element type.
#[test]
fn describe_setup_empty_list_is_not_inferred_from_one_it() {
    let source = "describe \"empty\":\n  mut xs = []\n  it \"ints\":\n    now xs.push(1)\n  it \"strs\":\n    now xs.push(\"a\")\n";
    let dir = workspace("empty-list-sibling", &[("x.test.lsc", source)]);
    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert!(!text.contains("stands aside"), "{text}");
    assert!(!text.contains("does not support"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(),
        source,
        "`empty-list-type` must not annotate a setup `[]` from only one `it` test:\n{text}"
    );
}

/// An unlabeled deadline in a `describe` setup line copied into two `it` tests
/// gets `timeout_ms: ` inserted once, never duplicated.
#[test]
fn describe_setup_deadline_label_is_inserted_once() {
    let before = "describe \"d\" [proc]:\n  p <= proc.start(\"/bin/cat\", args: [])\n  if p is Process:\n    code <= p.wait(5000)\n  it \"a\":\n    pass\n  it \"b\":\n    pass\n";
    let after = before.replace("p.wait(5000)", "p.wait(timeout_ms: 5000)");
    let dir = workspace("deadline-label", &[("x.test.lsc", before)]);
    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), after, "{text}");
    assert!(text.contains("deadline-labels at 1 place"), "{text}");
    let checked = lsc(&dir, &["check", "x.test.lsc"]);
    assert_eq!(checked.status.code(), Some(0), "{}", said(&checked));
}

/// Soundness: `deadline-labels` checks every copy of a `describe` setup
/// closure before inserting `timeout_ms:`. When one `it` test passes a
/// `Process` and another passes a user type with its own `.wait(...)` method,
/// `lsc fix` leaves the call unrewritten regardless of `it` order (even when
/// the user method's parameter is also named `timeout_ms`); when every `it`
/// test passes a `Process`, `timeout_ms:` is inserted once.
#[test]
fn describe_setup_deadline_checks_every_copy() {
    // Process first, user type (with `timeout_ms` param) second: without the
    // per-copy check, `fxLabelDeadlines` would see only the Process copy and
    // rewrite the shared closure, breaking soundness for the user-type call.
    let proc_then_user_same_param = "struct MyWaiter:\n  x: int\n\nfn wait[clock](w: MyWaiter, timeout_ms: int) -> int:\n  await clock.sleepMs(1)\n  timeout_ms\n\ndescribe \"d\" [proc, clock]:\n  go = target => target.wait(5000).await\n  it \"process\":\n    p <= proc.start(\"/bin/cat\", args: [])\n    if p is Process:\n      code = go(p)\n  it \"user\":\n    n = go(MyWaiter(x: 1))\n";
    let dir_a = workspace("deadline-proc-then-user-same", &[("x.test.lsc", proc_then_user_same_param)]);
    let out_a = lsc(&dir_a, &["fix", "x.test.lsc"]);
    let text_a = said(&out_a);
    assert_eq!(out_a.status.code(), Some(1), "{text_a}");
    assert!(text_a.contains("takes its deadline with the `timeout_ms:` label"), "{text_a}");
    assert_eq!(
        std::fs::read_to_string(dir_a.join("x.test.lsc")).unwrap(),
        proc_then_user_same_param,
        "must not label a setup closure when another copy calls a user method:\n{text_a}"
    );

    // User type first, Process second: same refusal and unchanged file.
    let user_then_proc_same_param = "struct MyWaiter:\n  x: int\n\nfn wait[clock](w: MyWaiter, timeout_ms: int) -> int:\n  await clock.sleepMs(1)\n  timeout_ms\n\ndescribe \"d\" [proc, clock]:\n  go = target => target.wait(5000).await\n  it \"user\":\n    n = go(MyWaiter(x: 1))\n  it \"process\":\n    p <= proc.start(\"/bin/cat\", args: [])\n    if p is Process:\n      code = go(p)\n";
    let dir_b = workspace("deadline-user-then-proc-same", &[("x.test.lsc", user_then_proc_same_param)]);
    let out_b = lsc(&dir_b, &["fix", "x.test.lsc"]);
    let text_b = said(&out_b);
    assert_eq!(out_b.status.code(), Some(1), "{text_b}");
    assert!(text_b.contains("takes its deadline with the `timeout_ms:` label"), "{text_b}");
    assert_eq!(
        std::fs::read_to_string(dir_b.join("x.test.lsc")).unwrap(),
        user_then_proc_same_param,
        "{text_b}"
    );

    // Process first, user type with parameter `n`: leaves the call unrewritten
    // and reports the unlabeled `Process.wait` deadline rather than inserting
    // `timeout_ms:` and failing on `MyWaiter.wait`.
    let proc_then_user_diff_param = "struct MyWaiter:\n  x: int\n\nfn wait[clock](w: MyWaiter, n: int) -> int:\n  await clock.sleepMs(1)\n  n\n\ndescribe \"d\" [proc, clock]:\n  go = target => target.wait(5000).await\n  it \"process\":\n    p <= proc.start(\"/bin/cat\", args: [])\n    if p is Process:\n      code = go(p)\n  it \"user\":\n    n = go(MyWaiter(x: 1))\n";
    let dir_c = workspace("deadline-proc-then-user-diff", &[("x.test.lsc", proc_then_user_diff_param)]);
    let out_c = lsc(&dir_c, &["fix", "x.test.lsc"]);
    let text_c = said(&out_c);
    assert_eq!(out_c.status.code(), Some(1), "{text_c}");
    assert!(text_c.contains("takes its deadline with the `timeout_ms:` label"), "{text_c}");
    assert_eq!(
        std::fs::read_to_string(dir_c.join("x.test.lsc")).unwrap(),
        proc_then_user_diff_param,
        "{text_c}"
    );

    // Both `it` tests pass `Process`: every copy resolves to `ProcessWait`, so
    // `timeout_ms:` is inserted once and the fixed file checks cleanly.
    let both_proc = "describe \"d\" [proc]:\n  go = target => target.wait(5000).await\n  it \"a\":\n    p <= proc.start(\"/bin/cat\", args: [])\n    if p is Process:\n      code = go(p)\n  it \"b\":\n    p <= proc.start(\"/bin/cat\", args: [])\n    if p is Process:\n      code = go(p)\n";
    let dir_d = workspace("deadline-both-proc", &[("x.test.lsc", both_proc)]);
    let out_d = lsc(&dir_d, &["fix", "x.test.lsc"]);
    let text_d = said(&out_d);
    assert_eq!(out_d.status.code(), Some(0), "{text_d}");
    assert_eq!(
        std::fs::read_to_string(dir_d.join("x.test.lsc")).unwrap(),
        both_proc.replace("target.wait(5000)", "target.wait(timeout_ms: 5000)"),
        "{text_d}"
    );
    assert!(text_d.contains("deadline-labels at 1 place"), "{text_d}");
    let checked = lsc(&dir_d, &["check", "x.test.lsc"]);
    assert_eq!(checked.status.code(), Some(0), "{}", said(&checked));

    // One `it` calls a zero-arg setup closure and a sibling `it` never calls
    // it: an untyped copy in the second `it` does not block labeling.
    let proc_and_uncalled = "describe \"d\" [proc]:\n  p <= proc.start(\"/bin/cat\", args: [])\n  go = => if p is Process: p.wait(5000).await else: 0\n  it \"calls\":\n    code = go()\n  it \"unused\":\n    pass\n";
    let dir_e = workspace("deadline-proc-and-uncalled", &[("x.test.lsc", proc_and_uncalled)]);
    let out_e = lsc(&dir_e, &["fix", "x.test.lsc"]);
    let text_e = said(&out_e);
    assert_eq!(out_e.status.code(), Some(0), "{text_e}");
    assert_eq!(
        std::fs::read_to_string(dir_e.join("x.test.lsc")).unwrap(),
        proc_and_uncalled.replace("p.wait(5000)", "p.wait(timeout_ms: 5000)"),
        "{text_e}"
    );
    assert!(text_e.contains("deadline-labels at 1 place"), "{text_e}");
    let checked_e = lsc(&dir_e, &["check", "x.test.lsc"]);
    assert_eq!(checked_e.status.code(), Some(0), "{}", said(&checked_e));
}

/// A removed-package call (`lsc/base64`) on a `describe` setup line copied
/// into two `it` tests is rewritten once without overlapping spans, its import
/// is removed, and the rule fires at 1 place.
#[test]
fn describe_setup_retired_base64_call_is_rewritten_once() {
    let before = "import lsc/base64\nimport lsc/testing\n\ndescribe \"d\":\n  encoded = base64.encode(\"hi\".bytes())\n  it \"a\":\n    testing.expect(encoded == \"aGk=\", \"a\")!\n  it \"b\":\n    testing.expect(encoded.length() == 4, \"b\")!\n";
    let after = "import lsc/testing\n\ndescribe \"d\":\n  encoded = \"hi\".bytes().base64()\n  it \"a\":\n    testing.expect(encoded == \"aGk=\", \"a\")!\n  it \"b\":\n    testing.expect(encoded.length() == 4, \"b\")!\n";
    let dir = workspace("retired-base64", &[("x.test.lsc", before)]);
    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), after, "{text}");
    assert!(text.contains("retired-base64 at 1 place"), "{text}");
    let tested = lsc(&dir, &["test", "x.test.lsc"]);
    assert_eq!(tested.status.code(), Some(0), "{}", said(&tested));
}

/// A `describe` setup call passing plain and computed unused capabilities
/// (`clock` and `fs.under(pick())`) is not linted by `fxDropPlan` because
/// `lintsCapabilities` (`compiler/lsc/typer_signatures.lsc`) skips test
/// functions (`isTestFunction`): `lsc fix` exits 0 without standing aside or
/// emitting capability-list warnings, and the file checks and tests cleanly.
#[test]
fn describe_setup_unused_capabilities_are_not_linted() {
    let source = "fn pick() -> str: \"/tmp\"\nfn show[log]():\n  log(1)\n\ndescribe \"d\" [fs, clock, log]:\n  show[log, fs.under(pick()), clock]()\n  it \"a\":\n    pass\n  it \"b\":\n    pass\n";
    let dir = workspace("unused-caps-describe", &[("x.test.lsc", source)]);
    let out = lsc(&dir, &["fix", "x.test.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(!text.contains("stands aside"), "{text}");
    assert!(!text.contains("does not support"), "{text}");
    assert!(!text.contains("in this capability list"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("x.test.lsc")).unwrap(), source, "{text}");
    let checked = lsc(&dir, &["check", "x.test.lsc"]);
    assert_eq!(checked.status.code(), Some(0), "{}", said(&checked));
    let tested = lsc(&dir, &["test", "x.test.lsc"]);
    assert_eq!(tested.status.code(), Some(0), "{}", said(&tested));
}
