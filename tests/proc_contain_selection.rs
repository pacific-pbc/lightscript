//! Execute the production Darwin Path B candidate predicate over a numeric
//! guard matrix. The fixture takes the exact scalar function source from
//! runtime/processes.lsc: it does not reimplement the predicate in Rust or
//! expose a production test hook. Only its Darwin target annotation is
//! omitted so this OS-independent logic also executes on Linux PR hosts.
//! Public Darwin containment tests separately exercise metadata collection,
//! token matching, creator closure, actual orphan exec and signaling.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

fn production_predicate() -> &'static str {
    let runtime = include_str!("../runtime/processes.lsc");
    let start = runtime.find("fn macContainAdopted(\n").expect("the production Path B predicate");
    assert!(
        runtime[..start].ends_with("@target(\"macos-arm64\")\n"),
        "only the target annotation may be left out of the extracted function"
    );
    assert!(
        runtime.contains("path_b = macContainAdopted(\n"),
        "the matrix must exercise the predicate used by production discovery"
    );
    let function = &runtime[start..];
    let signature_end = function.find(") -> bool:\n").expect("the complete scalar predicate signature")
        + ") -> bool:\n".len();
    let mut end = signature_end;
    for line in function[signature_end..].split_inclusive('\n') {
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        end += line.len();
    }
    assert!(end > signature_end, "the production predicate has no body");
    &function[..end]
}

#[derive(Clone, Copy)]
struct Candidate {
    own: u64,
    root: u64,
    state: i32,
    effective_uid: u32,
    caller_uid: u32,
    parent: i32,
    creator: u64,
    init_unique: u64,
    original_version: u32,
    init_version: u32,
}

fn cases() -> Vec<(&'static str, Candidate, bool)> {
    // PID 1's unique identity is deliberately not 1. It is supplied by a
    // live query, not a constant or an ordering comparison with the root.
    let base = Candidate {
        own: 1002,
        root: 1000,
        state: 2,
        effective_uid: 501,
        caller_uid: 501,
        parent: 1,
        creator: 777,
        init_unique: 777,
        original_version: 2048,
        init_version: 17,
    };
    vec![
        ("adopted exec orphan", base, true),
        ("inclusive own-identity boundary", Candidate { own: 1000, ..base }, true),
        ("pre-existing sibling", Candidate { own: 999, ..base }, false),
        ("zombie", Candidate { state: 5, ..base }, false),
        ("runnable member", Candidate { state: 1, ..base }, true),
        ("sleeping member", Candidate { state: 3, ..base }, true),
        ("stopped member", Candidate { state: 4, ..base }, true),
        ("different effective UID", Candidate { effective_uid: 502, ..base }, false),
        ("different caller effective UID", Candidate { caller_uid: 502, ..base }, false),
        ("same root effective UID", Candidate { effective_uid: 0, caller_uid: 0, ..base }, true),
        ("not adopted", Candidate { parent: 2000, ..base }, false),
        ("parent zero", Candidate { parent: 0, ..base }, false),
        ("negative parent", Candidate { parent: -1, ..base }, false),
        ("older live foreign parent", Candidate { parent: 2000, creator: 900, ..base }, false),
        ("newer live foreign parent", Candidate { parent: 2000, creator: 2001, ..base }, false),
        ("reported creator is not live init", Candidate { creator: 778, ..base }, false),
        ("different live init identity", Candidate { init_unique: 778, ..base }, false),
        ("zero live init identity", Candidate { creator: 0, init_unique: 0, ..base }, false),
        ("wrapped zero live init version", Candidate { init_version: 0, ..base }, true),
        (
            "zero original version with zero live init version",
            Candidate { original_version: 0, init_version: 0, ..base },
            false,
        ),
        ("missing original parent version", Candidate { original_version: 0, ..base }, false),
        ("original parent is the current init version", Candidate { original_version: 17, ..base }, false),
        ("different original parent version", Candidate { original_version: 18, ..base }, true),
        (
            "original parent version is an opaque unsigned identity",
            Candidate { original_version: u32::MAX, ..base },
            true,
        ),
        ("high-bit init version", Candidate { init_version: u32::MAX, ..base }, true),
        (
            "equal high-bit original and init versions",
            Candidate { original_version: u32::MAX, init_version: u32::MAX, ..base },
            false,
        ),
        ("wide own identity", Candidate { own: u64::MAX, ..base }, true),
        ("wide inclusive own-identity boundary", Candidate { own: u64::MAX, root: u64::MAX, ..base }, true),
        ("wide pre-existing identity", Candidate { own: u64::MAX - 1, root: u64::MAX, ..base }, false),
    ]
}

#[test]
fn production_adopted_orphan_predicate_checks_every_guard() {
    let cases = cases();
    let mut source = production_predicate().to_owned();
    source.push_str("\nfn main() -> int in 0..255:\n");
    for (index, (_, candidate, expected)) in cases.iter().enumerate() {
        // Keep the extracted production types and body unchanged; only
        // arguments and an exit-code assertion are generated by Rust.
        source.push_str(&format!(
            "  if macContainAdopted({}, {}, {}, {}, {}, {}, {}, {}, {}, {}) != {}: return {}\n",
            candidate.own,
            candidate.root,
            candidate.state,
            candidate.effective_uid,
            candidate.caller_uid,
            candidate.parent,
            candidate.creator,
            candidate.init_unique,
            candidate.original_version,
            candidate.init_version,
            expected,
            index + 1
        ));
    }
    source.push_str("  0\n");
    let names: Vec<_> = cases.iter().map(|(name, _, _)| *name).collect();
    run_runtime_scalar_matrix("adopted-orphan", source, &names);
}

#[test]
fn containment_swap_error_mapping_preserves_seatbelt_stage_failures() {
    let runtime = include_str!("../runtime/processes.lsc");
    let assignment = "now contain_code = (if spawn_error == 32769: -9 else: -11)";
    let at = runtime.find(assignment).expect("the production containment swap-error assignment");
    let line_start = runtime[..at].rfind('\n').unwrap() + 1;
    // Preserve the production guard verbatim whether fmt puts its body
    // on the same line or the next one.
    let guard_start = if runtime[line_start..at].trim().is_empty() {
        runtime[..line_start - 1].rfind('\n').unwrap() + 1
    } else {
        line_start
    };
    let mapping = &runtime[guard_start..at + assignment.len()];
    assert!(
        mapping.trim_start().starts_with("if spawn_error"),
        "extract the production condition, not a copied test predicate"
    );
    let mut source = format!(
        "fn classify(spawn_error: int32) -> int:\n  let contain_code = 777\n{mapping}\n  contain_code\n\nfn main() -> int in 0..255:\n"
    );
    // Seatbelt's failed-stage results encode the wait status above
    // 1048576. They must retain the existing containment result so the
    // normal Seatbelt classification below the swap guard handles them.
    let cases = [
        ("no spawn failure", 0, 777),
        ("ordinary exec failure", 13, 777),
        ("ETXTBSY", 26, 777),
        ("below swap protocol", 32768, 777),
        ("both dormant slots occupied", 32769, -9),
        ("Mach swap failure", 32770, -11),
        ("above swap protocol", 32771, 777),
        ("Seatbelt missing stage", 1048576, 777),
        ("Seatbelt signaled before stage", 1048576 + 9, 777),
        ("Seatbelt nonzero exit before stage", 1048576 + 256, 777),
        ("Seatbelt EX_OSERR", 1048576 + 71 * 256, 777),
        ("largest encoded failure", i32::MAX, 777),
    ];
    for (index, (_, error, expected)) in cases.iter().enumerate() {
        source.push_str(&format!("  if classify({error}) != {expected}: return {}\n", index + 1));
    }
    source.push_str("  0\n");
    let names: Vec<_> = cases.iter().map(|(name, _, _)| *name).collect();
    run_runtime_scalar_matrix("swap-error", source, &names);
}

fn run_runtime_scalar_matrix(fixture: &str, source: String, cases: &[&str]) {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("proc_contain_selection")
        .join(fixture)
        .join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("main.lsc");
    let binary = dir.join("selection");
    std::fs::write(&input, source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg("--dev")
        .arg(&input)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "building the exact production scalar matrix: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&binary).output().unwrap();
    let failed = run
        .status
        .code()
        .and_then(|code| usize::try_from(code).ok())
        .and_then(|code| code.checked_sub(1))
        .and_then(|index| cases.get(index))
        .copied()
        .unwrap_or("unknown exit or signal");
    assert!(
        run.status.success(),
        "production scalar case failed ({failed}), status {}: {}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(run.stdout.is_empty(), "the scalar matrix should not write stdout");
    assert!(run.stderr.is_empty(), "the scalar matrix should not write stderr");
}
