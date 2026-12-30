//! Verify that the CLI budget reaches the linked native runtime.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::process::Command;

/// `mb` is 10^6 bytes and `mib` 2^20.
/// The old spelling, `1mb`, which meant 1 MiB, is an error in `lsc build`
/// and `lsc run` that says what to write, and `lsc fix` rewrites it in a
/// script's `#!` line.
#[test]
fn an_old_size_says_what_to_write_and_lsc_fix_respells_a_header() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-old-size");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("script.lsc");
    std::fs::write(&script, "#!/usr/bin/env -S lsc run --memory 1mb --stack=64KB\nfn main(): pass\n")
        .unwrap();
    for (command, flag, size, want) in [
        ("build", "--memory", "1mb", "invalid memory size `1mb`: write `1_mib`, the size it meant"),
        ("run", "--memory", "1mb", "invalid memory size `1mb`: write `1_mib`, the size it meant"),
        ("run", "--stack", "64KB", "invalid stack size `64KB`: write `64_kib`, the size it meant"),
    ] {
        let output = Command::new(lsc_test_compiler::path())
            .args([command, flag, size])
            .arg(&script)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{command} {flag} {size}: {stderr}");
        assert!(stderr.contains(want), "{command} {flag} {size}: {stderr}");
    }
    let fixed = Command::new(lsc_test_compiler::path()).arg("fix").arg(&script).output().unwrap();
    assert!(fixed.status.success(), "{}", String::from_utf8_lossy(&fixed.stderr));
    assert_eq!(
        std::fs::read_to_string(&script).unwrap(),
        "#!/usr/bin/env -S lsc run --memory 1_mib --stack=64_kib\nfn main(): pass\n"
    );
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--memory", "1_mib", "--stack", "64_kib"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("script"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_budget_is_reported_before_reading_the_source() {
    let output = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", "18446744073709551615_gib", "missing.lsc"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid memory size"));
}

/// `lsc run` checks its budgets as `lsc build` does, before it
/// reads a source.
#[test]
fn run_budgets_are_checked_like_build_budgets() {
    for (args, expected) in [
        (&["--memory", "18446744073709551615_gib"][..], "invalid memory size"),
        (&["--stack", "0"][..], "invalid stack size"),
        (&["--memory", "9223372036854775807"][..], "exceeds physical memory"),
        (&["--target", "node", "--memory", "1_mib"][..], "`--memory` is a native budget"),
        (&["--target", "node", "--stack", "1_mib"][..], "`--stack` is a native budget"),
    ] {
        let output = Command::new(lsc_test_compiler::path())
            .arg("run")
            .args(args)
            .arg("missing.lsc")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
    }
}

#[test]
fn build_rejects_a_budget_larger_than_physical_memory() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-physical-memory");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("source.lsc");
    let exe = dir.join("program");
    std::fs::write(&source, "fn main[log](): print(1)\n").unwrap();
    let output = Command::new(lsc_test_compiler::path())
        .args(["build", "--dev", "--memory", "9223372036854775807"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("exceeds physical memory"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!exe.exists(), "an impossible budget must fail before linking");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The source of a function `name` whose own frame is at least 96,000
/// bytes: 12,000 values of 8 bytes each, past a 64 KiB `--stack`.
fn function_with_a_large_frame(name: &str) -> String {
    let mut source = format!("fn {name}(n: int) -> int:\n  let a0 = n\n");
    for i in 1..12_000 {
        source.push_str(&format!("  let a{i} = a{}.add({i}, wrap)\n", i - 1));
    }
    source.push_str("  a11999\n\n");
    source
}

/// A function whose frame is past the whole `--stack` budget but that
/// nothing in the program reaches is a warning that names it and its
/// frame in a whole build (`--all-functions`), and the build goes on, so a
/// library's importer is not stopped by a function it never calls. A plain
/// build, which cuts to what it reaches, leaves the function out: it
/// builds with no such warning.
#[test]
fn an_unreached_function_whose_frame_is_past_the_stack_budget_is_a_warning() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-frame-unreached");
    std::fs::create_dir_all(&dir).unwrap();
    let mut source = function_with_a_large_frame("big");
    source.push_str("fn main[log]():\n  log(\"hi\")\n");
    let script = dir.join("big.lsc");
    std::fs::write(&script, source).unwrap();
    let exe = dir.join("small");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--all-functions", "--stack", "64_kib"])
        .arg(&script)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(
        stderr.contains("big.lsc:1:")
            && stderr.contains(": warning: `big` needs a frame of ")
            && stderr.contains("past the whole stack budget (--stack 64 KiB), but nothing")
            && stderr.contains("nothing in this program reaches it, so it builds"),
        "{stderr}"
    );
    assert!(exe.exists(), "the build wrote no program");
    let plain = dir.join("plain");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--stack", "64_kib"])
        .arg(&script)
        .arg("-o")
        .arg(&plain)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "the plain build: {stderr}");
    assert!(!stderr.contains("needs a frame of"), "the plain build lowered `big`: {stderr}");
    assert!(plain.exists(), "the plain build wrote no program");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Where one function the program reaches and one it does not both have
/// frames past the whole `--stack` budget, the build is refused and names
/// the reached one.
#[test]
fn a_reached_function_past_the_stack_budget_stops_the_build_beside_an_unreached_one() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-frame-both");
    std::fs::create_dir_all(&dir).unwrap();
    let mut source = function_with_a_large_frame("unused");
    source.push_str(&function_with_a_large_frame("big"));
    source.push_str("fn main[log]():\n  log(f'${big(1)}')\n");
    let script = dir.join("both.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .args(["build", "--stack", "64_kib"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("small"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("`big` needs a frame of ")
            && stderr.contains("past the whole stack budget (--stack 64 KiB): it could never run"),
        "{stderr}"
    );
    assert!(!stderr.contains("`unused` needs a frame"), "{stderr}");
    assert!(!dir.join("small").exists(), "the refused build wrote its program");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A program of modules: lib/lib.lsc holds `hello`, at line 1, and `big`, a
/// function with a large frame, at line 4; main.lsc, under `head`, imports
/// it and calls `call` of it. Written in a new folder named `name`, which
/// it returns.
fn importer(name: &str, head: &str, call: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lib = format!("pub fn hello() -> int:\n  7\n\npub {}", function_with_a_large_frame("big"));
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("lib").join("lib.lsc"), lib).unwrap();
    let main = format!("{head}import lib\n\nfn main[log]():\n  log(f'${{lib.{call}}}')\n");
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    dir
}

/// The importer's case: a library's function whose frame is past
/// the whole `--stack` budget, which the program never calls, is a warning
/// at its place in the library in a whole build (`--all-functions`), and the
/// build goes on (the modules route, `buildLinked`, not a single file's
/// `compile`).
#[test]
fn an_imported_function_past_the_stack_budget_that_nothing_calls_is_a_warning() {
    let dir = importer("cli-frame-importer", "", "hello()");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--all-functions", "--stack", "64_kib", "main.lsc", "-o", "small"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(
        stderr.contains("lib.lsc:4:")
            && stderr.contains("big` needs a frame of ")
            && stderr.contains("nothing in this program reaches it, so it builds"),
        "{stderr}"
    );
    let ran = Command::new(dir.join("small")).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The same library function, called: the build is refused and names it.
#[test]
fn an_imported_function_past_the_stack_budget_that_main_calls_stops_the_build() {
    let dir = importer("cli-frame-importer-called", "", "big(1)");
    let refused = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--stack", "64_kib", "main.lsc", "-o", "small"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("big` needs a frame of ")
            && stderr.contains("past the whole stack budget (--stack 64 KiB): it could never run"),
        "{stderr}"
    );
    assert!(!stderr.contains("nothing in this program reaches it"), "{stderr}");
    assert!(!dir.join("small").exists(), "the refused build wrote its program");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A prod `lsc run` whose root module names node in `// targets:` takes
/// its warnings from a check child, since the build's may fall short of
/// the check's (build.lsc, `checkWarningsShort`); the lowering's warning
/// of an uncalled function past `--stack`, which no check computes, still
/// reaches its standard error (run.lsc, `lscPair`). A prod run cuts to what
/// it reaches by default and so lowers no uncalled function:
/// `LSC_BUILD_REACHED=off` makes it lower every one, as before.
#[test]
fn lsc_run_where_the_check_runs_still_warns_of_an_uncalled_function_past_the_stack_budget() {
    let dir = importer("cli-frame-importer-run", "// targets: native, node\n", "hello()");
    let ran = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "--stack", "64_kib", "main.lsc"])
        .env("LSC_BUILD_REACHED", "off")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n", "{stderr}");
    assert!(
        stderr.contains("big` needs a frame of ")
            && stderr.contains("nothing in this program reaches it, so it builds"),
        "{stderr}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A function whose own frame alone is past the whole `--stack` budget
/// could never run: the build refuses it and names it, where before it
/// built and the program stopped with "the stack budget (64 KiB) ran out" at its
/// first call. The same program builds and runs under a
/// budget that holds the frame.
#[test]
fn a_function_whose_frame_is_past_the_stack_budget_is_a_build_error() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-frame-past-stack");
    std::fs::create_dir_all(&dir).unwrap();
    let mut source = function_with_a_large_frame("big");
    source.push_str("fn main[log]():\n  log(f'${big(1)}')\n");
    let script = dir.join("big.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .args(["build", "--stack", "64_kib"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("small"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("`big` needs a frame of ")
            && stderr.contains("past the whole stack budget (--stack 64 KiB): it could never run"),
        "{stderr}"
    );
    assert!(!dir.join("small").exists(), "the refused build wrote its program");
    let built = Command::new(lsc_test_compiler::path())
        .args(["build", "--stack", "16_mib"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("large"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("large")).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "71994001\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A function so wide that the slow path its checked entry takes, whose
/// frame holds its arguments, would not fit in the reserve below the stack
/// limit is a build error that names it: 54 parameters on
/// every target. 53 builds and runs (tests/programs/tasks-wide-slow-path.lsc).
#[test]
fn a_function_too_wide_for_the_stack_reserve_is_a_build_error() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-too-wide");
    std::fs::create_dir_all(&dir).unwrap();
    let params: Vec<String> = (0..54).map(|i| format!("a{i}: int")).collect();
    let args: Vec<String> = (0..54).map(|i| i.to_string()).collect();
    // It calls itself, so it is no leaf and its entry is checked.
    let rest: Vec<String> = (1..54).map(|i| format!("a{i}")).collect();
    let source = format!(
        "fn wide({}) -> int:\n  if a0 <= 0: return a53\n  wide(a0.sub(1, saturate), {})\n\nfn main[log]():\n  log(f'${{wide({})}}')\n",
        params.join(", "),
        rest.join(", "),
        args.join(", ")
    );
    let script = dir.join("wide.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .args(["build"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("wide"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("`wide` takes 54 parameters, more than a function can take")
            && stderr.contains("pass some of them together in a struct"),
        "{stderr}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A result returned in memory is a parameter lsc adds too (lower.lsc's
/// `Enter` count, `sret`): a function of 53 written `int` parameters that
/// returns a String takes 54 and is refused, and the message counts it
/// among what lsc adds without blaming a capability it doesn't hold.
#[test]
fn a_function_returning_a_string_counts_its_result_address() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-too-wide-sret");
    std::fs::create_dir_all(&dir).unwrap();
    let params: Vec<String> = (0..53).map(|i| format!("a{i}: int")).collect();
    let rest: Vec<String> = (1..53).map(|i| format!("a{i}")).collect();
    let args: Vec<String> = (0..53).map(|i| i.to_string()).collect();
    let source = format!(
        "fn wide(\n  {}\n) -> str:\n  if a0 <= 0: return a52.text()\n  wide(a0.sub(1, saturate), {})\n\nfn main[log]():\n  log(wide({}))\n",
        params.join("\n  "),
        rest.join(", "),
        args.join(", ")
    );
    let script = dir.join("wide.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .args(["build"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("wide"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("`wide` takes 54 parameters (53 written, 1 that lsc adds: a result's address")
            && !stderr.contains("for its capabilities"),
        "{stderr}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// The count names the parameters lsc adds apart from those written,
/// here a capability's value: in a program that
/// narrows `fs` (`wide[fs.read.under(".")](...)`), a function of 53 written
/// parameters that holds `fs.read` takes its value as one more, and so is
/// over the limit only with it.
#[test]
fn a_too_wide_error_names_the_parameters_lsc_adds() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-too-wide-caps");
    std::fs::create_dir_all(&dir).unwrap();
    let params: Vec<String> = (0..53).map(|i| format!("a{i}: int")).collect();
    let rest: Vec<String> = (1..53).map(|i| format!("a{i}")).collect();
    let args: Vec<String> = (0..53).map(|i| i.to_string()).collect();
    let source = format!(
        "fn wide[fs.read](\n  {}\n) -> int:\n  if a0 <= 0:\n    got <= fs.info(\".\")\n    if got is IoError: return 0\n    return a52\n  r <= wide(a0.sub(1, saturate), {})\n  r\n\nfn main[fs, log]():\n  v <= wide[fs.read.under(\".\")]({})\n  log(f'${{v}}')\n",
        params.join("\n  "),
        rest.join(", "),
        args.join(", ")
    );
    let script = dir.join("wide.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .args(["build"])
        .arg(&script)
        .arg("-o")
        .arg(dir.join("wide"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("`wide` takes ")
            && stderr.contains("(53 written, ")
            && stderr.contains(" that lsc adds: a result's address, a gpu function's fault word, its capabilities' values or a service's state)"),
        "{stderr}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// `lsc check` of a test file whose function passes up an error type it
/// doesn't declare, from a module (`lsc/testing.NotEqual` into
/// `null | testing.TestFailure`), gives the error at once. Its help asks
/// whether `lsc fix` can spell the type by the file's imports, reading the
/// file's lines through its last node's line (typer_fix_names.lsc,
/// `rootLines`), and the test harness's own `main` stands 2^30 lines down
/// (test_blocks.lsc, `writtenLines`): that read about a billion lines, and
/// the check ran for minutes (a report of Nov 25 2026). The bound
/// is far above the second it takes and far below the hang.
#[test]
fn a_test_file_bubbling_a_module_error_its_function_lacks_checks_at_once() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-test-bubble-module-error");
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("half.test.lsc");
    std::fs::write(
        &script,
        "import lsc/testing\n\nfn half() -> null | testing.TestFailure:\n  testing.expectEqual(\"a\", \"x\")!\n  null\n\nit \"ok\":\n  pass\n",
    )
    .unwrap();
    // The compiler first: `path()` builds it on its first call.
    let lsc = lsc_test_compiler::path();
    let started = std::time::Instant::now();
    // In a process group of its own, so a timeout ends lsc and any child it
    // started, not lsc alone.
    let mut child = std::os::unix::process::CommandExt::process_group(
        Command::new(lsc).args(["check", "--no-fix"]).arg(&script),
        0,
    )
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .spawn()
    .unwrap();
    let bound = std::time::Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > bound {
            let group = format!("-{}", child.id());
            let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
            // lsc itself, in case `kill` failed: still unreaped, so its pid
            // is still lsc's.
            let _ = child.kill();
            let _ = child.wait();
            panic!("lsc check of a test file ran past {bound:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "the function cannot return `lsc/testing.NotEqual` from `testing.expectEqual(\"a\", \"x\")!`"
        ),
        "{said}"
    );
    // The help still promises the edit (`importsSpell` read the file's
    // `import` through `rootLines`), and `lsc fix` writes it.
    assert!(said.contains("`lsc fix` makes this edit"), "{said}");
    println!("checked in {:?}", started.elapsed());
    let fixed = Command::new(lsc).arg("fix").arg(&script).output().unwrap();
    let fix_said =
        format!("{}{}", String::from_utf8_lossy(&fixed.stdout), String::from_utf8_lossy(&fixed.stderr));
    assert_eq!(fixed.status.code(), Some(0), "{fix_said}");
    let written = std::fs::read_to_string(&script).unwrap();
    assert!(
        written.contains("fn half() -> null | testing.TestFailure | testing.NotEqual:\n"),
        "{fix_said}\n{written}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A library whose `wide` takes 54 parameters (the limit is
/// 53) and calls itself, so its entry is checked, beside `hello`; and
/// `main.lsc` calling `call`.
fn wide_importer(name: &str, call: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    let params: Vec<String> = (0..54).map(|i| format!("a{i}: int")).collect();
    let rest: Vec<String> = (1..54).map(|i| format!("a{i}")).collect();
    let lib = format!(
        "pub fn hello() -> int:\n  7\n\npub fn wide({}) -> int:\n  if a0 <= 0: return a53\n  wide(a0.sub(1, saturate), {})\n",
        params.join(", "),
        rest.join(", ")
    );
    std::fs::write(dir.join("lib").join("lib.lsc"), lib).unwrap();
    let main = format!("import lib\n\nfn main[log]():\n  log(f'${{lib.{call}}}')\n");
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    dir
}

/// The same rule for that limit too (the maintainers' call): a
/// library's function of 54 parameters that the program never calls is a
/// warning at its place in a whole build (`--all-functions`), on the same
/// reachability as a too-big frame (reach.lsc, `unreachedFunctions`), and
/// the build goes on. A plain build leaves it out, with no warning.
#[test]
fn an_imported_function_too_wide_that_nothing_calls_is_a_warning() {
    let dir = wide_importer("cli-wide-importer", "hello()");
    let plain = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "main.lsc", "-o", "plain"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&plain.stderr);
    assert!(plain.status.success(), "the plain build: {said}");
    assert!(!said.contains("takes 54 parameters"), "the plain build lowered `wide`: {said}");
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--all-functions", "main.lsc", "-o", "prog"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(
        stderr.contains("lib.lsc:4:")
            && stderr.contains("`lib.wide` takes 54 parameters, more than a function can take")
            && stderr.contains("nothing in this program reaches it, so it builds"),
        "{stderr}"
    );
    let ran = Command::new(dir.join("prog")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The same function, called: still refused, with no warning.
#[test]
fn an_imported_function_too_wide_that_main_calls_stops_the_build() {
    let args: Vec<String> = (0..54).map(|i| i.to_string()).collect();
    let dir = wide_importer("cli-wide-importer-called", &format!("wide({})", args.join(", ")));
    let refused = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "main.lsc", "-o", "prog"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("`lib::wide` takes 54 parameters, more than a function can take"), "{stderr}");
    assert!(!stderr.contains("nothing in this program reaches it"), "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A reached too-wide function beside an unreached one that comes first:
/// the build is still refused, naming the reached one, so every too-wide
/// function is weighed, not only the first (stacks.lsc, `too_wide`).
#[test]
fn a_reached_too_wide_function_stops_the_build_beside_an_unreached_one() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-wide-both");
    std::fs::create_dir_all(&dir).unwrap();
    let params: Vec<String> = (0..54).map(|i| format!("a{i}: int")).collect();
    let rest: Vec<String> = (1..54).map(|i| format!("a{i}")).collect();
    let args: Vec<String> = (0..54).map(|i| i.to_string()).collect();
    let mut source = String::new();
    for name in ["unused", "wide"] {
        source.push_str(&format!(
            "fn {name}({}) -> int:\n  if a0 <= 0: return a53\n  {name}(a0.sub(1, saturate), {})\n\n",
            params.join(", "),
            rest.join(", ")
        ));
    }
    source.push_str(&format!("fn main[log]():\n  log(f'${{wide({})}}')\n", args.join(", ")));
    let script = dir.join("both.lsc");
    std::fs::write(&script, source).unwrap();
    let refused = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg(&script)
        .arg("-o")
        .arg(dir.join("prog"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("error: `wide` takes 54 parameters"), "{stderr}");
    assert!(!stderr.contains("error: `unused` takes"), "{stderr}");
    assert!(!dir.join("prog").exists(), "the refused build wrote its program");
    std::fs::remove_dir_all(dir).unwrap();
}
