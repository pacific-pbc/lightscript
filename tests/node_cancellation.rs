//! S1-13 on node: tests/cancellation.rs's programs give native's output, on
//! node and on node under `tests/golden_node.rs`'s poisoned prelude plus
//! its `PROC_GATES`. Four are native's alone: node has no `group:` yet
//! (`kill_group`, `kill_group_exited`), keeps a pipe or a listener open
//! until its `close()` or the end of the program, however its last
//! reference goes (`leaks`), and runs no task while another computes
//! (`unrun`).

#[path = "support/ci.rs"]
mod ci;
#[path = "cancellation/support.rs"]
mod support;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use ci::node_available;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::*;

/// A raw string constant from `tests/golden_node.rs`, so that this test
/// poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let gates = golden_const("PROC_GATES");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{gates}\n{after}")).unwrap();
    out
}

/// Builds tests/cancellation/`name`.lsc natively, for node, and for node
/// poisoned.
fn build_all(name: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (native, expected) = build(name);
    let (source, _) = program(name);
    let dir = fresh(&format!("{name}-node"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    (native, node, poisoned, expected)
}

fn node_command(script: &Path, args: &[&str]) -> Command {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node = std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into());
    let mut cmd = Command::new(node);
    cmd.arg(script).args(args);
    cmd
}

/// Runs the program natively, on node and on node poisoned, with `args`:
/// each gives `expected`, and node's runs match native's byte for byte,
/// standard error and status included.
fn same(name: &str, args: &[&str]) {
    let (native, node, poisoned, expected) = build_all(name);
    let mut cmd = Command::new(&native);
    cmd.args(args);
    let native_out = run(cmd, LIMIT);
    assert_eq!(text(&native_out.stdout), expected, "native (stderr: {})", text(&native_out.stderr));
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let out: Output = run(node_command(script, args), LIMIT);
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(out.stderr, native_out.stderr, "{label}: standard error");
        assert_eq!(out.status.code(), native_out.status.code(), "{label}: exit status");
    }
}

/// tests/cancellation.rs's `a_stopped_stream_call_gives_its_reader_or_writer_back`,
/// on node.
#[test]
fn a_stopped_stream_call_gives_its_reader_or_writer_back_on_node() {
    if !node_available() {
        return;
    }
    same("streams", &[]);
}

/// tests/cancellation.rs's `a_stopped_writer_write_keeps_the_bytes_it_did_not_write`,
/// on node and on node poisoned: a child's standard input is a socket there,
/// and standard output a descriptor.
#[test]
fn a_stopped_writer_write_keeps_the_bytes_it_did_not_write_on_node() {
    if !node_available() {
        return;
    }
    let (_, node, poisoned, expected) = build_all("writer_stop");
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let out = run(node_command(script, &[]), LIMIT);
        assert_eq!(text(&out.stdout), expected, "{label} (stderr: {})", text(&out.stderr));
        assert!(out.status.success(), "{label}: {:?}", out.status);
        expect_every_accepted_line(node_command(script, &[]), label, LIMIT);
    }
}

/// tests/cancellation.rs's `a_stopped_prompt_gives_its_turn_and_its_line_back`,
/// on node and on node poisoned.
#[test]
fn a_stopped_prompt_gives_its_turn_and_its_line_back_on_node() {
    if !node_available() {
        return;
    }
    let (_, node, poisoned, expected) = build_all("prompt");
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let out = run_fed(node_command(script, &[]), PROMPT_FIRST, PROMPT_LATER, LIMIT);
        assert_eq!(text(&out.stdout), expected, "{label} (stderr: {})", text(&out.stderr));
        assert_eq!(text(&out.stderr), PROMPT_QUESTIONS, "{label}");
        assert!(out.status.success(), "{label}: {:?}", out.status);
    }
}

/// tests/cancellation.rs's `a_task_stops_at_its_next_wait`, on node.
#[test]
fn a_task_stops_at_its_next_wait_on_node() {
    if !node_available() {
        return;
    }
    same("cancel", &[]);
}

/// tests/cancellation.rs's `within_bounds_a_call`, on node.
#[test]
fn within_bounds_a_call_on_node() {
    if !node_available() {
        return;
    }
    same("within", &[]);
}

/// tests/cancellation.rs's `a_service_method_that_stops_stops_its_caller`, on node: the service's runner
/// ended with its method, so every caller waited for ever.
#[test]
fn a_service_method_that_stops_stops_its_caller_on_node() {
    if !node_available() {
        return;
    }
    same("services", &[]);
}

/// tests/cancellation.rs's `a_parallel_map_worker_that_stops_stops_its_caller`, on node: the
/// caller's list had holes where no call ran.
#[test]
fn a_parallel_map_worker_that_stops_stops_its_caller_on_node() {
    if !node_available() {
        return;
    }
    same("parallel_map_stop", &[]);
}

/// tests/cancellation.rs's `a_parallel_map_whose_caller_stops_fills_its_list`, on node,
/// which runs a plain `parallelMap`'s closure in the caller.
#[test]
fn a_parallel_map_whose_caller_stops_fills_its_list_on_node() {
    if !node_available() {
        return;
    }
    same("parallel_map_unrun", &[]);
}

/// tests/cancellation.rs's `a_within_stopped_after_its_call_ended_leaves_no_timer`, on node: the
/// deadline's timer woke the ended task.
#[test]
fn a_within_stopped_after_its_call_ended_leaves_no_timer_on_node() {
    if !node_available() {
        return;
    }
    same("within_stopped", &[]);
}

/// tests/cancellation.rs's `own_within_cancel_and_stop_keep_their_calls`,
/// on node.
#[test]
fn own_within_cancel_and_stop_keep_their_calls_on_node() {
    if !node_available() {
        return;
    }
    same("own_names", &[]);
}

/// tests/cancellation.rs's `a_failure_stops_the_other_tasks`, on node.
#[test]
fn a_failure_stops_the_other_tasks_on_node() {
    if !node_available() {
        return;
    }
    same("grouped", &[]);
}

/// tests/cancellation.rs's `a_stop_reaches_the_tasks_a_block_end_waits_for`,
/// on node: `$joinWait` keeps the child it parks on owned, and a join that
/// is over resumes its frame with no hold, so a stopped task stops there.
#[test]
fn a_stop_reaches_the_tasks_a_block_end_waits_for_on_node() {
    if !node_available() {
        return;
    }
    same("joins", &[]);
}

/// tests/cancellation.rs's `a_stop_ends_a_list_methods_closure_calls`, on
/// node.
#[test]
fn a_stop_ends_a_list_methods_closure_calls_on_node() {
    if !node_available() {
        return;
    }
    same("closures", &[]);
}

/// tests/cancellation.rs's `main_stops_as_cancelled`, on node: the same
/// standard error and status.
#[test]
fn main_stops_as_cancelled_on_node() {
    if !node_available() {
        return;
    }
    same("main", &[]);
}

/// tests/cancellation.rs's `a_stopped_task_kills_its_child`, on node.
#[test]
fn a_stopped_task_kills_its_child_on_node() {
    if !node_available() {
        return;
    }
    same("kill", &[]);
}

/// tests/cancellation.rs's `a_generator_stops_with_its_task`, on node.
#[test]
fn a_generator_stops_with_its_task_on_node() {
    if !node_available() {
        return;
    }
    same("generators", &[]);
}

/// tests/cancellation.rs's `a_generator_stops_the_tasks_it_started`, on
/// node: the reader's frame throws `$CANCEL` into the generator at its wait
/// and drives it while its joins run (`$seqSlow`), and the generator's
/// catch stops and joins the tasks it started (the reader
/// ended with them still its own, and the program aborted).
#[test]
fn a_generator_stops_the_tasks_it_started_on_node() {
    if !node_available() {
        return;
    }
    same("generator_tasks", &[]);
}

/// tests/cancellation.rs's `a_stop_ends_a_wait_on_a_watch`, on node: the
/// stop ends the wait through its `onCancel` (`$watchCancel`).
#[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64")))]
#[test]
fn a_stop_ends_a_wait_on_a_watch_on_node() {
    if !node_available() {
        return;
    }
    let dir = fresh("watched-node");
    same("watch", &[dir.to_str().unwrap(), descriptor_dir()]);
}

/// tests/cancellation.rs's `a_stopped_or_met_deadline_holds_nothing`, on
/// node, timed: each 60 s deadline is stopped or met at once while a child
/// runs, so node's event loop has a host operation pending when the
/// scheduler idles with that deadline next, and arms a timeout for it. The
/// stop or the early end clears that timeout (`$timerCancel`), so each run,
/// native, node and node poisoned, ends well within the deadlines, with
/// native's output (node's process lived on until the
/// 60 s had passed, after `main` had returned).
#[test]
fn a_stopped_or_met_deadline_does_not_hold_the_process_on_node() {
    if !node_available() {
        return;
    }
    let (native, node, poisoned, expected) = build_all("deadlines");
    for (label, script) in [("native", &native), ("node", &node), ("poisoned", &poisoned)] {
        let cmd = if label == "native" { Command::new(script) } else { node_command(script, &[]) };
        let start = std::time::Instant::now();
        let out = run(cmd, std::time::Duration::from_secs(90));
        let took = start.elapsed();
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert!(out.stderr.is_empty(), "{label}: standard error: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{label}: exit status");
        assert!(
            took < std::time::Duration::from_secs(20),
            "{label}: the process ran {took:?}, past the end of `main` toward its 60 s deadlines"
        );
    }
}

/// tests/cancellation.rs's `a_stop_ends_a_connect`, on node: a stop ends
/// the connect, its name lookup included (`$netConnectCancel`).
#[test]
fn a_stop_ends_a_connect_on_node() {
    if !node_available() {
        return;
    }
    same("connect", &[]);
}
