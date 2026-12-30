//! Deterministic faults in the exact production Darwin control-flow bodies.
//!
//! These tests do not add production hooks. As with the heap-release tests,
//! a temporary runtime home exposes a private test entry through a reserved
//! Bytes.withCapacity value. The test entry compiles the production function
//! bodies verbatim, changing only function/dependency names and removing the
//! Darwin target annotation. Scripted syscall/metadata responses make races
//! deterministic on Linux too. Live native tests separately verify the kernel
//! ABI, actual exception rights, process lifetime and signal delivery.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn function(source: &str, name: &str) -> String {
    let prefix = format!("fn {name}(");
    let start = source.find(&prefix).unwrap_or_else(|| panic!("missing {prefix}"));
    let text = &source[start..];
    let signature = text.find(":\n").expect("runtime function signature ends");
    let mut end = signature + 2;
    for line in text[end..].split_inclusive('\n') {
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        end += line.len();
    }
    text[..end].to_string()
}

/// Names are the only substitutions in extracted bodies. Each old call
/// must still exist, so changes in production cannot silently orphan a stub.
fn renamed(mut text: String, names: &[(&str, &str)]) -> String {
    for (from, to) in names {
        assert!(text.contains(from), "production body no longer names {from:?}");
        text = text.replace(from, to);
    }
    text
}

fn harness() -> String {
    let darwin = include_str!("../runtime/darwin.lsc");
    let processes = include_str!("../runtime/processes.lsc");
    let mut source = STUBS.to_string();
    source.push_str(&renamed(
        function(darwin, "containSignal"),
        &[
            ("containSignal(", "sc1ContainSignal("),
            ("containZero(", "sc1Zero("),
            ("systemProcInfo(", "sc1Signal("),
            ("containUnique(", "sc1SignalUnique("),
            ("containStateRead(", "sc1SignalState("),
        ],
    ));
    for name in ["macContainAdopted", "macContainLiveOutsider"] {
        source.push_str(&function(processes, name));
    }
    source.push_str(&renamed(
        function(processes, "macContainDiscover"),
        &[
            ("macContainDiscover(", "sc1Discover("),
            ("macContainSnapshot(", "sc1Snapshot("),
            ("macContainClosure(", "sc1Closure("),
            ("macContainUniq(", "sc1DiscoverUnique("),
            ("macContainEnvHasScratch(", "sc1Env("),
            ("macContainEnvScratchRelease(", "sc1ScratchRelease("),
            ("macContainRemember(", "sc1Remember("),
        ],
    ));
    source.push_str(&renamed(
        function(processes, "macContainProbe"),
        &[
            ("macContainProbe(", "sc1Probe("),
            ("lsc.io.mac_contain_probe", "lsc.sc1.probe"),
            ("macProbeLock(", "sc1Lock("),
            ("macProbeUnlock(", "sc1Lock("),
            ("macContainVisibilityProbe(", "sc1Visibility("),
            ("fillSignals(", "sc1Lock("),
            ("kernelSignalMask(", "sc1SignalMask("),
            ("setMaskHow()", "0"),
            ("spawnStepBegin()", "sc1Nothing()"),
            ("spawnStepEnd()", "sc1Nothing()"),
            ("macSpawnLock(", "sc1SpawnLock("),
            ("macSpawnUnlock(", "sc1SpawnLock("),
            ("processFork()", "sc1Fork()"),
            ("macContainAbiCheck()", "0"),
            ("systemExit(", "sc1Exit("),
            ("systemWait(", "sc1Wait("),
            ("interrupted()", "-4"),
        ],
    ));
    source.push_str(&renamed(
        function(include_str!("../runtime/io.lsc"), "clear"),
        &[("clear(", "sc1SlotsClear(")],
    ));
    source.push_str(&renamed(
        function(processes, "ptyError"),
        &[
            ("ptyError(", "sc1SlotsError("),
            ("outOfMemoryText()", "sc1SlotsOomText()"),
            ("fail(", "sc1SlotsFail("),
            ("clear(", "sc1SlotsClear("),
        ],
    ));
    source.push_str(&renamed(
        function(processes, "procContainSlots"),
        &[
            ("procContainSlots(", "sc1SlotsQuery("),
            ("clear(", "sc1SlotsClear("),
            ("macContainProbe(", "sc1SlotsProbe("),
            ("macSpawnLock(", "sc1SlotsLock("),
            ("macSpawnUnlock(", "sc1SlotsUnlock("),
            ("macExceptionGet(", "sc1SlotsGet("),
            ("macPortDropSend(", "sc1SlotsDrop("),
            ("ptyError(", "sc1SlotsError("),
        ],
    ));
    source.push_str(&renamed(
        function(processes, "macContainAnomaly"),
        &[("macContainAnomaly(", "sc1Anomaly("), ("stdioWriteNow(", "sc1Write(")],
    ));
    source.push_str(&function(processes, "macContainStableRows"));
    source.push_str(&renamed(
        function(processes, "macContainVerifySettledLocked"),
        &[
            ("macContainVerifySettledLocked(", "sc1Verify("),
            ("macContainDiscover(", "sc1VerifyDiscovery("),
            ("macContainAnomaly(", "sc1Anomaly("),
            ("macContainWatchMembers(", "sc1Watch("),
        ],
    ));
    source.push_str(&renamed(
        function(processes, "macTreeSignal"),
        &[
            ("macTreeSignal(", "sc1TreeSignal("),
            ("macContainDrain(", "sc1Lock("),
            ("macContainMutexLock(", "sc1Lock("),
            ("macContainMutexUnlock(", "sc1Lock("),
            ("macContainVerifySettledLocked(", "sc1Verify("),
            ("macContainDiscover(", "sc1VerifyDiscovery("),
            ("macContainKnown(", "sc1Known("),
            ("macContainSignal(", "sc1ShouldNotSignal("),
        ],
    ));
    // The cached verification must be the one both public paths use,
    // rather than a detached test-only helper.
    for caller in ["macTreeSignal", "macTreeWaitCheck"] {
        let body = function(processes, caller);
        assert!(
            body.contains("macContainVerifySettledLocked(data)"),
            "{caller} bypasses shared final verification"
        );
    }
    source.push_str(&renamed(
        function(processes, "stopDueLocked"),
        &[
            ("stopDueLocked(", "sc1StopDue("),
            ("taskHeldStopping(", "sc1HeldStopping("),
            ("taskHeldRequest(", "sc1HeldRequest("),
        ],
    ));
    let late_drop = processes.find("@target(\"macos-arm64\")\nfn containRelease(").unwrap();
    source.push_str(&renamed(
        function(&processes[late_drop..], "containRelease"),
        &[
            ("containRelease(", "sc1Release("),
            ("unlock(guard())", "sc1Nothing()"),
            ("lock(guard())", "sc1Nothing()"),
            ("stopDueLocked(", "sc1StopDue("),
            ("macTreeSignal(", "sc1KillOrder("),
            ("graceSignal(", "sc1DirectOrder("),
            ("macContainRelease(", "sc1PortOrder("),
        ],
    ));
    source.push_str(RUN_CASES);
    source
}

const STUBS: &str = r#"
fn sc1State() -> Addr:
  rt.global(int, 16, "lsc.sc1.state")

fn sc1Zero(p: Addr, n: int):
  let at = 0
  while at < n:
    p.offset(at).store(uint8, 0)
    now at = at.add(1, wrap)

fn sc1Reset(mode: int):
  sc1Zero(sc1State(), 128)
  sc1State().store(int, mode)

// State: mode0, signal-calls8, unique-reads16, expected-version24,
// env-result32, env-reads40, scratch-releases48, closure-calls56,
// snapshots64, remembered72, anomaly-notes80, wait-status88,
// wait-count96, discovery-mode104, watched112, bad-ABI120.
fn sc1Signal(call: int, pid: int, sig: int, arg: int, token: Addr, size: int) -> int:
  state = sc1State()
  calls = state.offset(8).load(int)
  state.offset(8).store(int, calls.add(1, wrap))
  if call != 17 or pid != 0 or sig != 9 or arg != 0 or size != 32:
    state.offset(120).store(int, 1)
  if token.offset(20).load(uint32) != 123:
    state.offset(120).store(int, 1)
  if token.offset(28).load(uint32) != uint32(7).add(calls.to(uint32, wrap), wrap):
    state.offset(120).store(int, 1)
  if state.load(int) == 1 and calls == 3: return 0
  -3

fn sc1SignalUnique(pid: int, into: Addr) -> int:
  state = sc1State()
  reads = state.offset(16).load(int).add(1, wrap)
  state.offset(16).store(int, reads)
  mode = state.load(int)
  if mode == 2: return -3
  if mode == 3: return -13
  into.store(uint64, if mode == 4: 1001 else: 1000)
  into.offset(16).store(uint32, if mode == 5: 7 else: uint32(7).add(reads.to(uint32, wrap), wrap))
  0

fn sc1SignalState(pid: int, into: Addr, parent: Addr, flags: Addr) -> int:
  mode = sc1State().load(int)
  into.store(int32, if mode == 6: 5 else: 2)
  into.offset(4).store(uint32, 501)
  if not flags.isNull():
    flags.store(uint32, if mode == 7: 8192 else: 0)
  0

fn sc1Snapshot(data: Addr, out: Addr) -> int:
  rows = rt.tryAlloc(48, rt.null())
  sc1Zero(rt.data(rows), 48)
  row = rt.data(rows)
  row.store(int32, 123)
  row.offset(4).store(int32, 2)
  row.offset(8).store(uint32, 501)
  row.offset(12).store(uint32, 7)
  row.offset(16).store(uint64, 1001)
  row.offset(24).store(uint64, 1000)
  row.offset(40).store(uint32, 99)
  row.offset(44).store(int32, 1)
  out.store(Addr, rows)
  out.offset(8).store(int, 1)
  out.offset(16).store(int, 0)
  sc1State().offset(64).store(int, sc1State().offset(64).load(int).add(1, wrap))
  0

fn sc1Closure(data: Addr, rows: Addr, count: int) -> int:
  sc1State().offset(56).store(int, sc1State().offset(56).load(int).add(1, wrap))
  0

fn sc1DiscoverUnique(pid: int, into: Addr) -> int:
  into.store(uint64, if pid == 1: 1 else: 1001)
  into.offset(16).store(uint32, if pid == 1: 17 else: 7)
  0

fn sc1Env(pid: int, token: Addr, scratch: Addr) -> int:
  sc1State().offset(40).store(int, sc1State().offset(40).load(int).add(1, wrap))
  sc1State().offset(32).load(int)

fn sc1ScratchRelease(scratch: Addr):
  sc1State().offset(48).store(int, sc1State().offset(48).load(int).add(1, wrap))

fn sc1Remember(data: Addr, unique: uint64) -> Addr:
  sc1State().offset(72).store(int, sc1State().offset(72).load(int).add(1, wrap))
  sc1State()

fn sc1Lock(p: Addr):
  pass

fn sc1SignalMask(how: int, set: Addr, old: Addr):
  pass

fn sc1SpawnLock(write: bool):
  pass

fn sc1Nothing():
  pass

fn sc1Visibility() -> int:
  0

fn sc1Fork() -> int:
  600

fn sc1Exit(code: int32):
  sc1State().offset(120).store(int, 1)

fn sc1Wait(pid: int32, status: Addr, flags: int32) -> int:
  calls = sc1State().offset(96).load(int)
  sc1State().offset(96).store(int, calls.add(1, wrap))
  if calls == 0: return -4
  status.store(int32, sc1State().offset(88).load(int).to(int32, wrap))
  600

fn sc1Write(fd: int, message: Addr, count: int, unused: int) -> int:
  if fd != 2 or count != 110: sc1State().offset(120).store(int, 1)
  sc1State().offset(80).store(int, sc1State().offset(80).load(int).add(1, wrap))
  count

fn sc1VerifyDiscovery(data: Addr, out: Addr) -> int:
  mode = sc1State().offset(104).load(int)
  calls = sc1State().offset(64).load(int).add(1, wrap)
  sc1State().offset(64).store(int, calls)
  rows = rt.tryAlloc(48, rt.null())
  sc1Zero(rt.data(rows), 48)
  row = rt.data(rows)
  row.store(int32, 123)
  row.offset(4).store(int32, if mode == 1 or mode == 4: 2 else: 5)
  row.offset(16).store(uint64, if mode == 2: calls.to(uint64, wrap) else: 1000)
  row.offset(32).store(int32, 1)
  if mode == 4: row.offset(36).store(uint32, 8192)
  out.store(Addr, rows)
  out.offset(8).store(int, 1)
  out.offset(16).store(int, 0)
  if mode == 3: -13 else: 0

fn sc1Known(data: Addr, unique: uint64) -> Addr:
  rt.tryAlloc(24, rt.null())

fn sc1ShouldNotSignal(pid: int, unique: uint64, version: uint32, signal: int) -> int:
  sc1State().offset(8).store(int, sc1State().offset(8).load(int).add(1, wrap))
  0

fn sc1Watch(data: Addr, rows: Addr, count: int) -> int:
  sc1State().offset(112).store(int, sc1State().offset(112).load(int).add(1, wrap))
  0

fn sc1HeldStopping(handle: Addr) -> int:
  sc1State().offset(120).store(int, sc1State().offset(120).load(int).add(1, wrap))
  1

fn sc1HeldRequest(handle: Addr) -> uint64:
  77

fn sc1KillOrder(handle: Addr, signal: int32, force: bool) -> int:
  sc1State().offset(24).store(int, sc1State().offset(24).load(int).mul(10, wrap).add(1, wrap))
  0

fn sc1DirectOrder(child: Addr, signal: int32):
  sc1State().offset(24).store(int, sc1State().offset(24).load(int).mul(10, wrap).add(2, wrap))

fn sc1PortOrder(handle: Addr):
  sc1State().offset(24).store(int, sc1State().offset(24).load(int).mul(10, wrap).add(3, wrap))

fn sc1SlotsProbe() -> int:
  sc1State().offset(32).store(int, sc1State().offset(32).load(int).add(1, wrap))
  mode = sc1State().load(int)
  if mode < 0: mode else: 0

fn sc1SlotsLock(write: bool):
  if write: sc1State().offset(120).store(int, 1)
  sc1State().offset(16).store(int, sc1State().offset(16).load(int).add(1, wrap))

fn sc1SlotsUnlock(write: bool):
  if write: sc1State().offset(120).store(int, 1)
  sc1State().offset(24).store(int, sc1State().offset(24).load(int).add(1, wrap))

fn sc1SlotsGet(mask: int, tuple: Addr) -> int:
  calls = sc1State().offset(40).load(int)
  sc1State().offset(40).store(int, calls.add(1, wrap))
  if mask != (if calls == 0: 512 else: 16): sc1State().offset(120).store(int, 1)
  if sc1State().load(int) == 1 or calls == 1: return 5
  tuple.offset(4).store(uint32, 123)
  0

fn sc1SlotsDrop(port: int) -> int:
  if port != 123: sc1State().offset(120).store(int, 1)
  sc1State().offset(8).store(int, sc1State().offset(8).load(int).add(1, wrap))
  0

fn sc1SlotsOomText() -> Addr:
  rt.null()

fn sc1SlotsFail(out: Addr, message: Addr):
  sc1SlotsClear(out)
  sc1State().offset(120).store(int, 1)

// Return the production error buffer to the public Bytes API, so Rust
// checks every diagnostic byte rather than a test stub's formatting.
// Also check the error kind, read lock balance and acquired-send cleanup.
fn sc1SlotsRun(mode: int) -> Span:
  sc1Reset(mode)
  out = rt.frame(uint64, 5)
  sc1SlotsQuery(out)
  buffer = out.offset(24).load(Addr)
  probe_failed = mode < 0
  valid = (
    out.load(uint64) == 1
    and out.offset(16).load(int) == (if probe_failed: 10 else: 0)
    and sc1State().offset(32).load(int) == 1
    and sc1State().offset(16).load(int) == (if probe_failed: 0 else: 1)
    and sc1State().offset(24).load(int) == (if probe_failed: 0 else: 1)
    and sc1State().offset(40).load(int) == (if probe_failed: 0 elif mode == 1: 1 else: 2)
    and sc1State().offset(8).load(int) == (if mode == 2: 1 else: 0)
    and sc1State().offset(120).load(int) == 0
  )
  if not valid:
    rt.release(buffer)
    return Span(data: rt.null(), length: 0)
  Span(data: buffer, length: out.offset(32).load(int))

"#;

const RUN_CASES: &str = r#"
fn sc1Run() -> int:
  // Four failed sends = initial attempt plus exactly three refreshed exec
  // versions. The same still-live uniqueid is an I/O error, never success.
  sc1Reset(0)
  if sc1ContainSignal(123, 1000, 7, 9) != -5: return 1
  if sc1State().offset(8).load(int) != 4: return 2
  if sc1State().offset(16).load(int) != 4: return 3
  if sc1State().offset(120).load(int) != 0: return 4
  sc1Reset(1)
  if sc1ContainSignal(123, 1000, 7, 9) != 0: return 5
  if sc1State().offset(8).load(int) != 4: return 6
  if sc1State().offset(120).load(int) != 0: return 7
  sc1Reset(2)
  if sc1ContainSignal(123, 1000, 7, 9) != 0: return 8
  sc1Reset(3)
  if sc1ContainSignal(123, 1000, 7, 9) != -13: return 9
  sc1Reset(4)
  if sc1ContainSignal(123, 1000, 7, 9) != 0: return 10
  if sc1State().offset(8).load(int) != 1: return 11
  sc1Reset(5)
  if sc1ContainSignal(123, 1000, 7, 9) != -5: return 12
  if sc1State().offset(8).load(int) != 1: return 13
  sc1Reset(6)
  if sc1ContainSignal(123, 1000, 7, 9) != 0: return 14
  // P_WEXIT (0x2000) with live p_stat (SRUN) has entered kernel exit
  // teardown: proc_signal_with_audittoken's ESRCH is settled, not EIO.
  sc1Reset(7)
  if sc1ContainSignal(123, 1000, 7, 9) != 0: return 15
  if sc1State().offset(8).load(int) != 1: return 16
  // Each tolerated per-PID env-read errno is independent; true I/O
  // errors remain failures, scratch always releases and only a positive
  // match reruns the creator closure after enrollment.
  data = rt.frame(uint64, 16)
  snapshot = rt.frame(uint64, 3)
  let i = 0
  while i < 7:
    sc1Reset(0)
    sc1Zero(data, 128)
    data.offset(16).store(uint64, 1000)
    data.offset(48).store(uint32, 501)
    result = if i == 0:
      -3
    elif i == 1:
      -22
    elif i == 2:
      -1
    elif i == 3:
      -13
    elif i == 4:
      -5
    elif i == 5:
      0
    else:
      1
    sc1State().offset(32).store(int, result)
    found = sc1Discover(data, snapshot)
    rt.release(snapshot.load(Addr))
    if found != (if i == 4: -5 else: 0): return 20.add(i, wrap)
    if sc1State().offset(40).load(int) != 1: return 30.add(i, wrap)
    if sc1State().offset(48).load(int) != 1: return 40.add(i, wrap)
    if sc1State().offset(56).load(int) != (if i == 6: 2 else: 1): return 50.add(i, wrap)
    if sc1State().offset(72).load(int) != (if i == 6: 1 else: 0): return 60.add(i, wrap)
    now i = i.add(1, wrap)
  // The scratch-child's real parent-side status mapping, including an
  // interrupted wait, SIGKILL and an ordinary nonzero child exit. This
  // injects wait status, not a real kernel signal or the child ABI itself.
  now i = 0
  while i < 5:
    sc1Reset(0)
    probe = rt.global(int32, 2, "lsc.sc1.probe")
    sc1Zero(probe, 8)
    word = if i == 0: 9 elif i == 1: 1792 elif i == 2: 256 elif i == 3: 512 else: 0
    expected = if i == 0: -137 elif i == 1: -107 elif i == 2: -118 elif i == 3: -9 else: 0
    sc1State().offset(88).store(int, word)
    if sc1Probe() != expected: return 70.add(i, wrap)
    if sc1State().offset(96).load(int) != 2: return 75.add(i, wrap)
    cached = int(probe.offset(4).load(int32))
    if cached != (if expected == 0: 1 elif expected == -9: 0 else: expected): return 80.add(i, wrap)
    now i = i.add(1, wrap)
  // A direct member in P_WEXIT (0x2000) after NO_SENDERS is already
  // exiting and must not emit an anomaly note; a still-live non-P_WEXIT
  // direct member emits exactly one bounded anomaly note across repeats.
  sc1Reset(0)
  sc1Zero(data, 128)
  data.offset(16).store(uint64, 1000)
  row = rt.frame(uint64, 6)
  sc1Zero(row, 48)
  row.offset(4).store(int32, 2)
  row.offset(16).store(uint64, 1000)
  row.offset(36).store(uint32, 8192)
  sc1Anomaly(data, row, 1)
  if sc1State().offset(80).load(int) != 0: return 89
  row.offset(36).store(uint32, 0)
  sc1Anomaly(data, row, 1)
  sc1Anomaly(data, row, 1)
  if sc1State().offset(80).load(int) != 1: return 90
  if sc1State().offset(120).load(int) != 0: return 91
  // NO_SENDERS alone does not cache success. The final paired-snapshot
  // pass executes exactly twice, once, then later kill/wait callers reuse
  // its settled flag. Live/unstable/error snapshots never set that flag.
  sc1Reset(0)
  sc1Zero(data, 128)
  data.offset(12).store(int32, 1)
  data.offset(16).store(uint64, 1000)
  if sc1Verify(data) != 1 or sc1State().offset(64).load(int) != 0: return 92
  data.offset(52).store(int32, 1)
  if sc1Verify(data) != 0 or sc1State().offset(64).load(int) != 2: return 93
  if sc1Verify(data) != 0 or sc1State().offset(64).load(int) != 2: return 94
  now i = 1
  while i < 4:
    sc1Reset(0)
    sc1Zero(data, 128)
    data.offset(12).store(int32, 1)
    data.offset(16).store(uint64, 1000)
    data.offset(52).store(int32, 1)
    sc1State().offset(104).store(int, i)
    value = sc1Verify(data)
    if value != (if i == 1: 1 elif i == 2: 2 else: -13): return 95.add(i, wrap)
    if data.offset(52).load(int32).bitAnd(8) != 0: return 99.add(i, wrap)
    if i == 1 and sc1State().offset(112).load(int) != 1: return 103
    now i = i.add(1, wrap)
  // Execute the production kill entry, not just the extracted verifier:
  // NO_SENDERS + final paired verification must do no extra kill walk.
  // A following wait verification and repeated kill reuse that result.
  sc1Reset(0)
  clean = rt.tryAlloc(128, rt.null())
  clean_data = rt.data(clean)
  sc1Zero(clean_data, 128)
  clean_data.offset(12).store(int32, 1)
  clean_data.offset(16).store(uint64, 1000)
  clean_data.offset(52).store(int32, 1)
  if sc1TreeSignal(clean, 9, true) != 0: return 104
  if sc1State().offset(64).load(int) != 2: return 105
  if sc1State().offset(8).load(int) != 0: return 106
  if sc1Verify(clean_data) != 0: return 107
  if sc1TreeSignal(clean, 9, true) != 0: return 108
  if sc1State().offset(64).load(int) != 2: return 109
  // A member in P_WEXIT (0x2000) with live p_stat (SRUN) must be skipped by
  // macTreeSignal without signaling (one discovery pass, zero signal calls),
  // while macContainVerifySettledLocked still treats it as unsettled so
  // waitTree arms a watch and waits for SZOMB (5).
  sc1Reset(0)
  sc1Zero(clean_data, 128)
  clean_data.offset(12).store(int32, 1)
  clean_data.offset(16).store(uint64, 1000)
  sc1State().offset(104).store(int, 4)
  if sc1TreeSignal(clean, 9, true) != 0: return 115
  if sc1State().offset(8).load(int) != 0: return 116
  if sc1State().offset(64).load(int) != 1: return 117
  sc1Reset(0)
  sc1Zero(clean_data, 128)
  clean_data.offset(12).store(int32, 1)
  clean_data.offset(16).store(uint64, 1000)
  clean_data.offset(52).store(int32, 1)
  sc1State().offset(104).store(int, 4)
  if sc1Verify(clean_data) != 1: return 118
  if sc1State().offset(112).load(int) != 1: return 119
  if clean_data.offset(52).load(int32).bitAnd(8) != 0: return 120
  rt.release(clean)
  // A pending pre-readiness stop kills tree, then direct child, then
  // destroys the containment. After shutdown's settleGraces + reaper drain,
  // state1 must only destroy the port without inspecting its released task
  // handle or killing a deliberately uncontained-lifetime child again.
  child = rt.frame(uint64, 20)
  now i = 0
  while i < 3:
    sc1Reset(0)
    sc1Zero(child, 160)
    child.offset(56).store(int32, if i == 1: 1 else: 0)
    child.offset(48).store(Addr, sc1State())
    child.offset(104).store(uint64, if i == 2: 88 else: 77)
    child.offset(144).store(Addr, sc1State())
    sc1Release(child)
    if sc1State().offset(24).load(int) != (if i == 0: 123 else: 3): return 110.add(i, wrap)
    if i == 1 and sc1State().offset(120).load(int) != 0: return 113
    if not child.offset(144).load(Addr).isNull(): return 114
    now i = i.add(1, wrap)
  0

"#;

#[test]
fn scripted_darwin_faults_execute_production_loops_and_final_verification() {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("proc-contain-faults")
        .join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let code = harness();
    let compiler = patched_runtime::runtime_home(&dir.join("home"), |runtime| {
        let path = runtime.join("bytes.lsc");
        let bytes = std::fs::read_to_string(&path).unwrap();
        let anchor = "fn withCapacity(capacity: int) -> Span:\n";
        assert_eq!(
            bytes.matches(anchor).count(),
            1,
            "the test must reach the patched bytes entry exactly once"
        );
        let bytes = bytes.replace(
            anchor,
            &format!(
                "{anchor}{}",
                concat!(
                    "  if capacity == -18000: return Span(data: rt.null(), length: sc1Run())\n",
                    "  if capacity == -18010: return sc1SlotsRun(-13)\n",
                    "  if capacity == -18011: return sc1SlotsRun(1)\n",
                    "  if capacity == -18012: return sc1SlotsRun(2)\n",
                    "  if capacity == -18013: return sc1SlotsRun(-137)\n",
                )
            ),
        );
        std::fs::write(path, format!("{bytes}\n{code}")).unwrap();
    });
    let source = dir.join("main.lsc");
    let executable = dir.join("faults");
    std::fs::write(
        &source,
        concat!(
            "fn main[log]() -> null | Utf8Error:\n",
            "  result = Bytes.withCapacity(-18000)\n",
            "  log(result.length())\n",
            "  log(Bytes.withCapacity(-18010).text()!)\n",
            "  log(Bytes.withCapacity(-18011).text()!)\n",
            "  log(Bytes.withCapacity(-18012).text()!)\n",
            "  log(Bytes.withCapacity(-18013).text()!)\n",
        ),
    )
    .unwrap();
    let mut build = Command::new(compiler);
    build
        .arg("build")
        .arg("--dev")
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .current_dir(&dir)
        .env("LSC_BUILD_CACHE", "off");
    let made = shared_lsc::cpu_limit::run(&mut build, Duration::from_secs(600)).unwrap();
    assert!(made.status.success(), "fault-injection build: {}", String::from_utf8_lossy(&made.stderr));
    let mut command = Command::new(executable);
    let ran = shared_lsc::cpu_limit::run(&mut command, Duration::from_secs(30)).unwrap();
    assert!(
        ran.status.success(),
        "fault matrix status {}: {}",
        ran.status,
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        concat!(
            "0\n",
            "proc.containSlots: macOS process visibility or Mach ABI capability probe failed\n",
            "proc.containSlots: could not read the current macOS task's dormant Mach exception slots\n",
            "proc.containSlots: could not read the current macOS task's dormant Mach exception slots\n",
            "proc.containSlots: macOS process visibility or Mach ABI capability probe failed\n",
        ),
        "production fault case or exact containment-slot diagnostic failed"
    );
    assert!(
        ran.stderr.is_empty(),
        "unexpected fault-matrix stderr: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
