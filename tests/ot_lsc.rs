//! The LightScript OT package, lib/ot, run against the vectors in
//! lib/ot/tests/ (docs/ot.md, "Vector files"). tests/ot_vectors.rs checks
//! the same vectors against the Rust reference; this test checks that the
//! package gives the same results, and that its property test gives the
//! reference's outputs on the reference's random pairs.
//!
//! The vectors program, its node build and the benchmark run in parts, one
//! per test, so that no test runs the whole of a program
//! (tests/ot_lsc_common/mod.rs). This file holds one part of each, under
//! the names the whole-program tests had; tests/ot_lsc_vectors.rs,
//! tests/ot_lsc_node.rs and tests/ot_lsc_bench.rs hold the other parts.
#[allow(dead_code)]
mod ot;
mod ot_lsc_common;

use ot_lsc_common::*;
use std::process::Command;

/// Every scenario, error, limit, canonical-bytes and server-fork vector,
/// run through lib/ot natively, one part of the vectors program per test.
/// Each scenario must end quiet, match its `expected` exactly (compared as
/// JCS text), pass the per-step client checks, and verify by a replay of
/// its signed bodies. The program also runs the tampered-log check, the
/// unit, mark, Markdown and transform cases, the attack cases, the
/// transform budget, a TP1 property test on the reference's 5,000 random
/// pairs whose outputs must be the reference's, and the client's
/// revision-expired and server-fork paths. This test runs the error
/// vectors, and checks that the parts are `runAll`'s, in its order, and
/// that together they print every line `runAll` must print.
#[test]
fn every_vector_passes_through_lib_ot() {
    assert_eq!(run_all_parts(), PARTS, "runAll's parts are not the ones the tests run");
    let lines: Vec<String> = PARTS.iter().flat_map(|part| part_lines(part)).collect();
    assert_eq!(with_tally(lines), expected_lines(), "the parts do not print every line runAll must");
    run_native_part("errorPart");
}

/// The worst case at the limits: two ops of 4,096 text components on one
/// block, every component of one against every component of the other,
/// 16.8 million pairs, and the attack cases (docs/ot.md, What the
/// oracle checks), a server logging 1,000 ops and a replay of
/// them. The assertions on work, which no machine changes: each
/// transform's result has the reference's component count, the results
/// satisfy TP1, and every attack is refused at its cap. This test runs the
/// benchmark's `worst` group, and checks that the groups print every metric
/// of the whole benchmark; tests/ot_lsc_bench.rs runs the attacks on a
/// message's work, each bounded by the calibration's time.
#[test]
fn the_worst_ops_at_the_limits_do_the_references_work() {
    assert_benchmark_groups_cover_every_metric();
    run_benchmark_group("worst");
}

/// The test doubles for signatures live in the tests package: no module of
/// lib/ot defines a verifier or signer that accepts a fixed string.
#[test]
fn lib_ot_holds_no_model_signer_or_verifier() {
    for entry in std::fs::read_dir(root().join("lib/ot")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "lsc") {
            let source = std::fs::read_to_string(&path).unwrap();
            for name in ["ModelVerifier", "ModelSigner", "ModelServer"] {
                assert!(!source.contains(name), "{} defines {name}", path.display());
            }
        }
    }
}

/// The node target: the vectors program, with the vector files as literals,
/// must either build for node and print exactly what it prints natively, or
/// fail cleanly with "not yet on the node target". The blocker is printed,
/// not asserted: J1 is still growing (docs/j1-js-backend.md). The list of
/// the flattened package's own blockers, which asked the Rust lsc's
/// library, went with its sources. This test runs the
/// error vectors; tests/ot_lsc_node.rs runs the other parts.
#[test]
fn the_vectors_run_on_node_or_name_their_blockers() {
    let NodeRun::Blocked(stderr) = run_node_part("errorPart") else {
        return;
    };
    eprintln!("lib/ot on node: the vectors program stops at {}", stderr.trim_end());
}

/// A browser host: `lsc build --target node` without `--main` builds lib/ot
/// and the scenario vectors as a library (`library_scenarios_source`),
/// which imports no `node:` module. Headless Chrome loads it from a
/// `file://` page, where there is no `process`, and its `vectors()` export
/// must return, byte for byte, what the same subset prints as a native
/// program (`native_scenarios_source`). The native program builds and runs
/// on a second thread meanwhile. Only the scenario vectors run here, for CI
/// time: `the_vectors_run_on_node_or_name_their_blockers` and the tests of
/// tests/ot_lsc_node.rs run the full set on the same runtime text.
#[test]
fn the_scenario_vectors_library_runs_in_headless_chrome_as_natively() {
    use std::time::Instant;
    let Some(chrome) = chrome() else {
        eprintln!("LSC_SKIP_CHROME=1: the browser vectors test is skipped");
        return;
    };
    let native = std::thread::spawn(|| {
        let directory = workspace(
            "scenarios-native",
            &include_str!("../lib/ot/tests/package.lsc").replace("[args, fs, log]", "[log]"),
            &native_scenarios_source(),
            &[("..", "lib/ot"), ("../../json", "lib/json")],
        );
        succeeded(invoke(&directory, &["build", "--dev", ".", "-o", "scenarios", "--memory", "512_mib"]));
        let output = Command::new(directory.join("scenarios")).current_dir(&directory).output().unwrap();
        assert!(output.status.success(), "the native scenario program failed: {output:?}");
        output.stdout
    });
    let directory = workspace(
        "scenarios-browser",
        &include_str!("../lib/ot/tests/package.lsc").replace("[args, fs, log]", "[]"),
        &library_scenarios_source(),
        &[("..", "lib/ot"), ("../../json", "lib/json")],
    );
    succeeded(invoke(&directory, &["build", "--dev", ".", "--target", "node", "-o", "vectors"]));
    let module = std::fs::read_to_string(directory.join("vectors.mjs")).unwrap();
    // A library may name `node:crypto` in a string, for
    // `process.getBuiltinModule`; it must not import a `node:` module.
    assert!(
        !["from \"node:", "import \"node:", "import(\"node:"].iter().any(|form| module.contains(form)),
        "the library imports a node module"
    );
    assert!(module.contains("export {") && module.contains("vectors"), "the library exports no `vectors`");
    std::fs::write(directory.join("vectors.html"), VECTORS_PAGE).unwrap();
    let started = Instant::now();
    let mut run = chrome_dump(&chrome, &directory, true);
    // A Linux runner whose kernel refuses Chrome's sandbox: the page is
    // this test's own file, with no network, so run it once without.
    if String::from_utf8_lossy(&run.stderr).contains("No usable sandbox") {
        run = chrome_dump(&chrome, &directory, false);
    }
    let seconds = started.elapsed().as_secs_f64();
    let dom = String::from_utf8_lossy(&run.stdout);
    let browser = page_output(&dom).unwrap_or_else(|e| {
        panic!(
            "Chrome ({:?}) gave no output: {e}\nstderr:\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        )
    });
    let native = native.join().unwrap();
    assert!(
        browser == native,
        "the browser output differs from native's\nbrowser:\n{}\nnative:\n{}",
        String::from_utf8_lossy(&browser),
        String::from_utf8_lossy(&native)
    );
    let text = String::from_utf8(browser).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    // Not the expectation (that is native's output above), only a guard
    // that the subset ran every scenario file and nothing else.
    let mut wanted = vector_set("scenario vectors", "", stems("vectors")).lines;
    wanted.push(format!("passed={} failed=0", wanted.len()));
    assert_eq!(lines, wanted, "the scenario subset did not run every scenario vector once");
    eprintln!(
        "lib/ot scenario vectors in headless Chrome: {} lines, {} bytes, the same as native, in {seconds:.1} s",
        lines.len(),
        text.len()
    );
}
