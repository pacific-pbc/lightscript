//! The tick's hand-off splits its room among the busy workers and rotates
//! where its walk starts (runtime/tasks.lsc, `preemptTick`). Its arithmetic is pure functions between the
//! "share-plan: begin" and "share-plan: end" lines of runtime/tasks.lsc;
//! this test copies them into a program with a driver that walks the busy
//! workers as `preemptTick` does and prints the plan one tick makes. Timing
//! cases in runtime/tests could not tell the split from the cap alone
//! (the first head, 3fdc8132, which gave the whole room to the workers
//! in `workers()` order), so this pins it directly.
//!
//! `SHARE_PLAN_SOURCE` names another file to copy the functions from, so
//! variants can be shown to fail (the PR's receipts): the cap alone, as at
//! 3fdc8132 (`shareEach` gives each worker all that is left and
//! `shareStart` always starts at the first worker), and one share for the
//! tick (`shareNextUnvisited` never counts a worker off, so each divides by
//! all the busy workers, as at 26fde03a).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

const DRIVER: &str = r#"
// The plan one tick makes: `waiting[i]` is the tasks waiting on the i-th
// worker of `workers()` that has run a whole tick, 0 for one that has not.
// Prints `next=<turn> moves=<i>:<n>,...` in the walk's order.
fn plan[log](room: int, shared: int, turn: int, waiting: List<int>):
  count = waiting.length().to(uint64, wrap)
  let busy = uint64(0)
  for w in waiting:
    if w > 0: now busy = busy.add(1, wrap)
  let left = shareFree(room.to(uint64, wrap), shared.to(uint64, wrap))
  let unvisited = busy
  start = shareStart(turn.to(uint64, wrap), count)
  let out = ""
  let k = uint64(0)
  while k < count:
    idx = start.add(k, wrap) % count
    w = (waiting.get(idx.to(int, wrap)) ?: 0).to(uint64, wrap)
    let moved = uint64(0)
    if w > 0:
      if left != 0:
        now moved = shareEach(left, unvisited)
        if moved > w: now moved = w
        now left = left.sub(moved, wrap)
      now unvisited = shareNextUnvisited(unvisited)
    now out = out + f'${idx.to(int, wrap)}:${moved.to(int, wrap)},'
    now k = k.add(1, wrap)
  _ <= log.out(f'next=${shareNextTurn(turn.to(uint64, wrap)).to(int, wrap)} moves=${out}')

// Each argument is one tick: `room shared turn w0,w1,...`.
fn main[log, args]():
  for a in args.list():
    parts = a.split(" ")
    room = int.parse(parts.get(0) ?: "") catch 0
    shared = int.parse(parts.get(1) ?: "") catch 0
    turn = int.parse(parts.get(2) ?: "") catch 0
    mut waiting: List<int> = []
    for w in (parts.get(3) ?: "").split(","):
      now waiting.push(int.parse(w) catch 0)
    await plan(room, shared, turn, waiting)
"#;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The text between the markers in runtime/tasks.lsc (or `SHARE_PLAN_SOURCE`).
fn plan_functions() -> String {
    let path = std::env::var("SHARE_PLAN_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("runtime/tasks.lsc"));
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let begin = source.find("// share-plan: begin").expect("no `// share-plan: begin` line");
    let end = source[begin..].find("// share-plan: end").expect("no `// share-plan: end` line") + begin;
    source[begin..end].to_string()
}

/// The built driver, once for the file.
fn program() -> &'static PathBuf {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let dir =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("share_plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("plan.lsc");
        std::fs::write(&src, format!("{}{}", plan_functions(), DRIVER)).unwrap();
        let exe = dir.join("plan");
        let built = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(built.status.success(), "build: {}{}", text(&built.stdout), text(&built.stderr));
        exe
    })
}

/// One tick's plan: the next turn, and how many tasks each worker (by its
/// place in `workers()`) moves.
struct Plan {
    next: u64,
    moves: BTreeMap<usize, u64>,
    first: usize,
}

/// The plan for `room` idle workers, `shared` tasks already in the shared
/// queue, the tick's `turn` and the tasks `waiting` on each worker.
fn plan(room: u64, shared: u64, turn: u64, waiting: &[u64]) -> Plan {
    let tick = format!(
        "{room} {shared} {turn} {}",
        waiting.iter().map(|w| w.to_string()).collect::<Vec<_>>().join(",")
    );
    let out = Command::new(program()).arg(&tick).output().unwrap();
    assert!(out.status.success(), "{tick}: {}", text(&out.stderr));
    let line = text(&out.stdout).trim().to_string();
    let next = line
        .split_whitespace()
        .find_map(|p| p.strip_prefix("next="))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{tick}: no next= in {line:?}"));
    let list = line.split_whitespace().find_map(|p| p.strip_prefix("moves=")).unwrap_or("");
    let mut moves = BTreeMap::new();
    let mut first = usize::MAX;
    for pair in list.split(',').filter(|p| !p.is_empty()) {
        let (i, n) = pair.split_once(':').unwrap_or_else(|| panic!("{tick}: {line:?}"));
        let i: usize = i.parse().unwrap();
        if first == usize::MAX {
            first = i;
        }
        moves.insert(i, n.parse().unwrap());
    }
    Plan { next, moves, first }
}

/// Two busy workers whose waiting tasks together outnumber the room each
/// move ceil(room / 2): 4 idle workers, 10 tasks on each, 2 apiece; 5 idle
/// workers, 3 and 2.
#[test]
fn two_busy_workers_split_the_room() {
    let p = plan(4, 0, 0, &[10, 10]);
    assert_eq!((p.moves[&0], p.moves[&1]), (2, 2), "room 4, queues 10 and 10");
    let p = plan(5, 0, 0, &[10, 10]);
    assert_eq!(p.moves[&0] + p.moves[&1], 5, "room 5: all of it used");
    assert!(p.moves[&0] <= 3 && p.moves[&1] <= 3, "room 5: neither over ceil(5 / 2) = 3: {:?}", p.moves);
}

/// A busy worker first in `workers()` with a long queue does not take the
/// whole room: the one after it still moves its share.
#[test]
fn a_long_queue_first_in_the_list_does_not_take_all_the_room() {
    let p = plan(4, 0, 0, &[100, 3]);
    assert_eq!(p.moves[&1], 2, "the second worker's share of 4 idle workers: {:?}", p.moves);
    assert_eq!(p.moves[&0], 2, "{:?}", p.moves);
}

/// The turn goes up by one at each tick, and the walk starts one worker
/// further on: with room for 3 and two workers of 5, the worker the walk
/// starts at moves 2 and the other 1, and the next tick the other way round.
#[test]
fn the_walk_starts_one_worker_further_on_each_tick() {
    let a = plan(3, 0, 0, &[5, 5]);
    let b = plan(3, 0, a.next, &[5, 5]);
    assert_eq!(a.next, 1);
    assert_eq!(b.next, 2);
    assert_eq!((a.first, b.first), (0, 1), "where the walk starts at turns 0 and 1");
    assert_eq!((a.moves[&0], a.moves[&1]), (2, 1), "turn 0: {:?}", a.moves);
    assert_eq!((b.moves[&0], b.moves[&1]), (1, 2), "turn 1: {:?}", b.moves);
}

/// The tasks already in the shared queue count against the room: 4 idle
/// workers with 3 shared tasks waiting for them leave room for 1 more, and
/// 4 or more leave none.
#[test]
fn the_shared_queue_counts_against_the_room() {
    let p = plan(4, 3, 0, &[10, 10]);
    assert_eq!(p.moves.values().sum::<u64>(), 1, "{:?}", p.moves);
    let p = plan(4, 4, 0, &[10, 10]);
    assert_eq!(p.moves.values().sum::<u64>(), 0, "{:?}", p.moves);
}

/// Room a busy worker leaves unused goes on to the next: 10 idle workers,
/// one worker with 1 task and one with 50, reached in that order, move 1
/// and 9. With one share for all fixed at ceil(10 / 2) the second moved 5
/// and 4 idle workers stayed idle.
#[test]
fn room_a_worker_leaves_goes_on_to_the_next() {
    let p = plan(10, 0, 0, &[1, 50]);
    assert_eq!((p.moves[&0], p.moves[&1]), (1, 9), "{:?}", p.moves);
    let p = plan(10, 0, 0, &[1, 0, 2, 50]);
    assert_eq!(p.moves.values().sum::<u64>(), 10, "{:?}", p.moves);
    assert_eq!((p.moves[&0], p.moves[&2], p.moves[&3]), (1, 2, 7), "{:?}", p.moves);
}

/// A worker that has not run a whole tick (0 waiting here) moves nothing and
/// takes no share: the room goes to the busy ones.
#[test]
fn only_busy_workers_share_the_room() {
    let p = plan(5, 0, 0, &[0, 7, 7]);
    assert_eq!(p.moves[&0], 0);
    assert_eq!(p.moves[&1] + p.moves[&2], 5, "{:?}", p.moves);
}
