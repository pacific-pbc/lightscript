//! M18: a task must be waited on every path (the must-use check), and a task
//! cannot be stored where no wait can reach it. Each program is checked by the
//! lsc under test, `lsc check --dev`, which reports the first error's message
//! and line. Until the Rust lsc was removed, these called its checker in this
//! process.

mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::sync::atomic::{AtomicUsize, Ordering};

const UNUSED: &str = "the task is never waited: wait for it with `<=`, or start it inside a `tasks.all:` or `tasks.settle:` block";

/// How much CPU time one `lsc check` may take, unless a test says less.
const CHECK_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The first error that `lsc check --dev` reports for `source`, written
/// as `main.lsc` in a folder of its own: its message and its line. Null
/// where the check passes. The check runs under `limit` of CPU time
/// (tests/cpu_limit/), so a regression fails rather than hangs.
fn diagnostic_within(source: String, limit: std::time::Duration) -> Option<(String, usize)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m18-checks")
        .join(format!("{}-{n}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("main.lsc"), &source).unwrap();
    let mut command = std::process::Command::new(lsc_test_compiler::path());
    command.current_dir(&directory).args(["check", "--dev", "main.lsc"]).stdin(std::process::Stdio::null());
    let output = cpu_limit::run(&mut command, limit).unwrap_or_else(|error| panic!("{error}\n{source}"));
    if output.status.success() {
        return None;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr
        .lines()
        .find(|line| line.starts_with("main.lsc:") && line.contains(": error: "))
        .unwrap_or_else(|| panic!("`lsc check` failed with no error line:\n{stderr}\n{source}"));
    let (place, message) = line.split_once(": error: ").unwrap();
    let number = place.split(':').nth(1).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{line}"));
    Some((message.to_string(), number))
}

/// The first error that `lsc check --dev` reports for `source`.
fn first_error(source: &str) -> Option<(String, usize)> {
    diagnostic_within(source.to_string(), CHECK_LIMIT)
}

fn rejects_unused(source: &str) {
    let (message, _) = first_error(source).unwrap_or_else(|| panic!("a path drops a task:\n{source}"));
    assert_eq!(message, UNUSED, "{source}");
}

fn accepts(source: &str) {
    if let Some((message, _)) = first_error(source) {
        panic!("{message}\n{source}");
    }
}

#[test]
fn review_probes_are_rejected() {
    let mut failures = Vec::new();
    for name in ["push", "break", "map", "capture", "length", "field", "generic"] {
        let path = format!("tests/errors/m18-review-{name}.lsc");
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = comments::directive(source.lines().next().unwrap(), " error: ").unwrap();
        match first_error(&source) {
            Some((message, _)) if message == expected => {}
            result => failures.push(format!("{path}: expected {expected:?}, got {result:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn task_list_discharges_fixture() {
    accepts(include_str!("programs/m18-task-lists.lsc"));
}

fn rejects(source: &str, expected: &str) {
    let (message, _) = first_error(source).unwrap_or_else(|| panic!("unexpectedly accepted:\n{source}"));
    assert_eq!(message, expected, "{source}");
}

#[test]
fn task_storage_restrictions_follow_types_and_aliases() {
    for declaration in [
        "struct Holder:\n  handle: Task<int>",
        "struct Holder:\n  handles: List<Task<int>>",
        "type Pending = Task<int>\nstruct Holder:\n  handle: Pending | null",
    ] {
        rejects(&format!("{declaration}\nfn main(): pass\n"), "a task cannot be stored in a struct field");
    }
    rejects(
        "fn ignore(xs: Map<str, List<Task<int>>>): pass\nfn main(): pass\n",
        "a task cannot be stored in a map",
    );
    rejects(
        "fn main():\n  ch = Channel<Task<int>>(capacity: 1)\n",
        "a task cannot be passed as a generic `T`",
    );
}

#[test]
fn generic_helpers_cannot_hide_task_lists() {
    for param in ["T", "List<T>"] {
        rejects(
            &format!(
                "fn one() -> int: 1\nfn ignore<T>(xs: {param}): pass\nfn main[task]():\n  ignore([task one()])\n"
            ),
            "a task cannot be passed as a generic `T`",
        );
    }
    rejects(
        "struct Box<T>:\n  value: T\nfn one() -> int: 1\nfn main[task]():\n  box = Box(value: task one())\n",
        "a task cannot be stored in a struct field",
    );
}

#[test]
fn task_list_reads_cannot_discharge_the_list() {
    for read in ["handles.length()", "handles.map(h => h.await)"] {
        rejects_unused(&format!(
            "fn one() -> int: 1\nfn main[task]():\n  handles = [task one()]\n  result = {read}\n"
        ));
    }
    for read in ["handles[0]", "handles.get(0)"] {
        rejects(
            &format!(
                "fn one() -> int: 1\nfn main[task]():\n  mut handles = [task one()]\n  if handles.length() > 0:\n    h = {read}\n  <= handles\n"
            ),
            "a task cannot be copied out of a list",
        );
    }
    rejects(
        "fn one() -> int: 1\nfn main[task]():\n  if [h] := [task one()]:\n    <= h\n",
        "a task cannot be copied out of a list",
    );
}

#[test]
fn popping_a_task_keeps_both_obligations() {
    let prefix = "fn one() -> int: 1\nfn main[task]():\n  mut handles = [task one(), task one()]\n  popped = now handles.pop()\n";
    rejects_unused(&format!("{prefix}  if popped is Task<int>: <= popped\n"));
    rejects_unused(&format!("{prefix}  <= handles\n"));
    accepts(&format!("{prefix}  if popped is Task<int>: <= popped\n  <= handles\n"));
}

#[test]
fn task_list_loops_cannot_return_or_bubble() {
    rejects(
        "fn one() -> int: 1\nfn main[task]():\n  tasks.all:\n    handles = [task one()]\n    for h in handles:\n      break\n",
        "a loop over tasks cannot stop early: every task must be waited",
    );
    for exit in ["return 0", "if true: return 0", "bad()!"] {
        rejects(
            &format!(
                "error struct Bad {{}}\nfn bad() -> int | Bad: Bad()\nfn one() -> int: 1\nfn test[task]() -> int | Bad:\n  handles = [task one(), task one()]\n  for h in handles:\n    <= h\n    {exit}\n  0\nfn main[task](): _ <= test()\n"
            ),
            "a loop over tasks cannot stop early: every task must be waited",
        );
    }
    rejects_unused(
        "fn one() -> int: 1\nfn main[task]():\n  handles = [task one()]\n  for h in handles:\n    continue\n",
    );
    accepts(
        "fn one() -> int: 1\nfn main[task]():\n  handles = [task one()]\n  for h in handles:\n    while true: break\n    <= h\n    continue\n",
    );
}

#[test]
fn closures_cannot_capture_task_types_even_after_a_wait() {
    for prepare in ["<= h", "pass"] {
        rejects(
            &format!(
                "fn one() -> int: 1\nfn main[task]():\n  h = task one()\n  {prepare}\n  f = () => h.await\n  f()\n"
            ),
            "a closure cannot capture a task",
        );
    }
    rejects(
        "fn one() -> int: 1\nfn main[task]():\n  h = task one()\n  other = task one()\n  result = other.then.map(x => h.await)\n  <= result\n",
        "a closure cannot capture a task",
    );
    accepts(
        "fn one() -> int: 1\nfn take(x: int, h: Task<int>) -> int: h.await\nfn main[task]():\n  h = task one()\n  result = (task one()).then.take(h)\n  <= result\n",
    );
}

#[test]
fn pushed_handles_belong_to_the_updated_list() {
    accepts(
        "fn one() -> int: 1\nfn main[task]():\n  mut handles: List<Task<int>> = []\n  for n in [1, 2]:\n    now handles.push(task one())\n  <= handles\n",
    );
    rejects_unused(
        "fn one() -> int: 1\nfn main[task]():\n  mut handles = [task one()]\n  old = handles\n  now handles.push(task one())\n  <= old\n",
    );
    rejects_unused("fn one() -> int: 1\nfn main[task]():\n  h = task one()\n  handles = [h]\n  <= h\n");
}

#[test]
fn must_use_fixtures() {
    for name in
        ["statement", "binding", "reassign", "branch", "return", "bubble", "list", "struct", "alias", "loop"]
    {
        let path = format!("tests/errors/m18-unused-{name}.lsc");
        let source = std::fs::read_to_string(&path).unwrap();
        let (message, _) = first_error(&source).unwrap_or_else(|| panic!("{path} unexpectedly accepted"));
        let expected = comments::directive(source.lines().next().unwrap(), " error: ").unwrap();
        assert_eq!(message, expected, "{path}");
    }
}

#[test]
fn must_use_positive_fixture() {
    accepts(include_str!("programs/m18-task-uses.lsc"));
}

#[test]
fn choosing_one_of_two_handles_leaves_the_other_unused() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn choose[task](yes: bool):
  h = task one()
  g = task one()
  selected = if yes: h else: g
  <= selected
fn main[task](): await choose(true)
"#,
    );
}

#[test]
fn swapped_aliases_preserve_their_branch_relationship() {
    accepts(
        r#"
fn one() -> int: 1
fn choose[task](yes: bool):
  h = task one()
  g = task one()
  let first = h
  let second = g
  if yes:
    now first = g
    now second = h
  <= first
  <= second
fn main[task](): await choose(true)
"#,
    );
}

#[test]
fn early_return_cannot_skip_a_wait_on_the_other_path() {
    // The error is at the `return` that leaves the task.
    rejects(
        r#"
fn one() -> int: 1
fn choose[task](yes: bool) -> int:
  h = task one()
  if yes: return 0
  h.await
fn main[task](): await choose(true)
"#,
        "this `return` can leave before the task `h` is waited",
    );
    accepts(
        r#"
fn one() -> int: 1
fn choose[task](yes: bool) -> Task<int>:
  h = task one()
  if yes: return h
  h
fn main[task](): <= choose(false)
"#,
    );
}

#[test]
fn a_loop_may_execute_zero_times() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn consume[task](yes: bool):
  h = task one()
  while yes:
    <= h
    break
fn main[task](): await consume(false)
"#,
    );
}

#[test]
fn a_loop_break_cannot_skip_a_wait() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn consume[task](yes: bool):
  while yes:
    h = task one()
    if yes: break
    <= h
fn main[task](): await consume(true)
"#,
    );
}

/// The condition calls `one()`, so that the loop, which `continue` alone
/// never leaves, is not refused as a loop that never ends.
#[test]
fn a_loop_continue_cannot_skip_a_wait() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn consume[task](yes: bool):
  while yes and one() == 1:
    h = task one()
    if yes: continue
    <= h
fn main[task](): await consume(false)
"#,
    );
}

/// The condition calls `one()`, so that the `continue` loop is not refused
/// as a loop that never ends.
#[test]
fn tasks_waited_before_loop_exits_are_used() {
    for exit in ["break", "continue"] {
        accepts(&format!(
            "fn one() -> int: 1\nfn consume[task](yes: bool):\n  while yes and one() == 1:\n    h = task one()\n    <= h\n    {exit}\nfn main[task](): await consume(false)\n"
        ));
    }
}

#[test]
fn short_circuit_operators_do_not_guarantee_a_wait() {
    for operator in ["and", "or"] {
        rejects_unused(&format!(
            "fn one() -> int: 1\nfn consume[task](yes: bool):\n  h = task one()\n  value = yes {operator} (h.await == 1)\nfn main[task](): await consume(false)\n"
        ));
        accepts(&format!(
            "fn one() -> int: 1\nfn consume[task](yes: bool):\n  h = task one()\n  value = (h.await == 1) {operator} yes\nfn main[task](): await consume(false)\n"
        ));
    }
}

#[test]
fn error_bubbles_must_not_leave_an_unwaited_handle() {
    // The error is at the `!` that leaves the task.
    rejects(
        r#"
error struct Bad {}
fn one() -> int: 1
fn maybe(yes: bool) -> int | Bad: if yes: Bad() else: 1
fn consume[task](yes: bool) -> int | Bad:
  h = task one()
  value = maybe(yes)!
  <= h
  value
fn main[task](): _ <= consume(false)
"#,
        "this `!` can return before the task `h` is waited",
    );
    accepts(
        r#"
error struct Bad {}
fn one() -> int: 1
fn maybe(yes: bool) -> int | Bad: if yes: Bad() else: 1
fn consume[task](yes: bool) -> int | Bad:
  h = task one()
  <= h
  maybe(yes)!
fn main[task](): _ <= consume(false)
"#,
    );
}

#[test]
fn task_parameters_are_checked_in_the_receiving_function() {
    rejects_unused("fn discard(handle: Task<int>): pass\nfn main(): pass\n");
    rejects_unused("fn consume(handle: Task<int>, yes: bool):\n  if yes: <= handle\nfn main(): pass\n");
    accepts("fn consume(handle: Task<int>) -> int: handle.await\nfn main(): pass\n");
    accepts("fn transfer(handle: Task<int>) -> Task<int>: handle\nfn main(): pass\n");
}

#[test]
fn reassignment_can_preserve_the_old_handle_through_an_alias() {
    accepts(
        r#"
fn one() -> int: 1
fn main[task]():
  let handle = task one()
  old = handle
  now handle = task one()
  <= old
  <= handle
"#,
    );
}

#[test]
fn waiting_for_an_outer_task_does_not_use_its_task_result() {
    for wait in ["<= outer", "inner <= outer"] {
        rejects_unused(&format!(
            "fn one() -> int: 1\nfn start[task]() -> Task<int>: task one()\nfn main[task]():\n  outer = task start()\n  {wait}\n"
        ));
    }
    accepts(
        "fn one() -> int: 1\nfn start[task]() -> Task<int>: task one()\nfn main[task]():\n  outer = task start()\n  inner <= outer\n  <= inner\n",
    );
}

#[test]
fn a_closure_does_not_inherit_its_definitions_await_scope() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn main[task]():
  tasks.all:
    run = () => if true:
      task one()
      0
    else: 0
    run()
"#,
    );
    accepts(
        r#"
fn one() -> int: 1
fn main[task]():
  tasks.all:
    run = () => if true:
      tasks.all:
        task one()
      0
    else: 0
    run()
"#,
    );
}

#[test]
fn capability_arguments_can_wait_for_tasks() {
    accepts(
        r#"
fn path() -> str: "/tmp"
fn use[fs](): pass
fn main[fs, task]():
  h = task path()
  <= use[fs.under(h.await)]()
"#,
    );
    accepts(
        r#"
fn port() -> Port: Port(80)
fn use[net](): pass
fn main[net, task]():
  h = task port()
  <= use[net.only("localhost", h.await)]()
"#,
    );
}

#[test]
fn capability_arguments_cannot_drop_tasks() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn use[fs](): pass
fn main[fs, task]():
  <= use[fs.under(if true:
    task one()
    "/tmp"
  else: "/tmp")]()
"#,
    );
}

#[test]
fn walrus_null_paths_have_no_task_to_wait() {
    for head in ["if", "while"] {
        accepts(&format!(
            "fn one() -> int: 1\nfn start[task](yes: bool) -> Task<int> | null:\n  if yes: task one() else: null\nfn main[task]():\n  {head} h := start(false):\n    <= h\n"
        ));
    }
}

#[test]
fn optional_method_arguments_only_transfer_on_the_non_null_path() {
    rejects_unused(
        r#"
struct Sink:
  fn take(self, handle: Task<int>) -> int: handle.await
fn one() -> int: 1
fn consume[task](sink: Sink | null):
  h = task one()
  value <= sink?.take(h)
fn main[task](): await consume(null)
"#,
    );
    accepts(
        r#"
struct Sink:
  fn take(self, handle: Task<int>) -> int: handle.await
fn one() -> int: 1
fn consume[task](sink: Sink | null):
  value <= sink?.take(task one())
fn main[task](): await consume(null)
"#,
    );
}

#[test]
fn optional_method_capability_arguments_can_skip_a_wait() {
    rejects_unused(
        r#"
struct Sink:
  fn use[fs](self): pass
fn path() -> str: "/tmp"
fn consume[fs, task](sink: Sink | null):
  h = task path()
  <= sink?.use[fs.under(h.await)]()
fn main[fs, task](): <= consume(null)
"#,
    );
}

#[test]
fn replacing_a_list_task_before_any_read_cannot_hide_it() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn main[task]():
  mut handles = [task one()]
  if handles.length() > 0:
    now handles[0] = task one()
    now handles[0] = task one()
    for h in handles:
      <= h
"#,
    );
}

#[test]
fn an_optional_receiver_is_transferred_after_its_arguments() {
    rejects(
        r#"
error struct Bad {}
fn one() -> int: 1
fn bad() -> int | Bad: Bad()
fn consume(handle: Task<int>, ignored: int) -> int: handle.await
fn example[task]() -> int | Bad:
  handle: Task<int> | null = task one()
  result <= handle?.consume(bad()!)
  if result is int: result else: 0
fn main[task](): _ <= example()
"#,
        "this `!` can return before the task `handle` is waited",
    );
}

#[test]
fn list_destructuring_can_fail_without_entering_the_body() {
    rejects_unused(
        r#"
fn one() -> int: 1
fn example[task](values: List<int>):
  handle = task one()
  if [item] := values:
    <= handle
fn main[task](): await example([])
"#,
    );
}

#[test]
fn dropping_a_task_statement_is_an_error_even_before_a_diverging_loop() {
    rejects_unused("fn one() -> int: 1\nfn main[task]():\n  task one()\n  while true: pass\n");
}

// Must-use keeps each path apart, so after a join each path keeps its own
// narrowing, and the checker's union reaches the call.
#[test]
fn must_use_follows_each_path_through_a_narrowing_join() {
    let prefix = "fn one() -> int: 1\nfn pick[task, log](x: Task<int> | Task<str> | null) -> int:\n  if x:\n    \
                  | is Task<int>: print(\"a\")\n    | is Task<str>: print(\"b\")\n    | is null: return 0\n";
    let main = "fn main[task, log]():\n  print(pick(task one()).await.text())\n";
    let take = "fn take[task](x: Task<int> | Task<str>) -> int:\n  if x:\n    | is Task<int>: y <= x\n    \
                | is Task<str>: z <= x\n  0\n";
    accepts(&format!("{take}{prefix}  take(x).await\n{main}"));
    accepts(&format!("{prefix}  if x is Task<int>:\n    y <= x\n  else:\n    z <= x\n  0\n{main}"));
    // The `Task<String>` path is never waited.
    rejects_unused(&format!("{prefix}  if x is Task<int>:\n    y <= x\n    return y\n  0\n{main}"));
}

// Must-use narrows by name. A new value for the name ends the narrowing, or a
// test of the new value discharges it as if it were the old one.
#[test]
fn a_new_value_ends_the_must_use_narrowing() {
    rejects_unused(
        "fn one() -> int: 1\nfn main[task, log]():\n  mut handles = [task one()]\n  let x = now handles.pop()\n  \
         <= handles\n  if x == null:\n    now x ?= task one()\n    if x != null: print(\"dropped\")\n  else:\n    \
         y <= x\n    print(y.text())\n",
    );
    accepts(
        "fn one() -> int: 1\nfn main[task, log]():\n  mut handles = [task one()]\n  let x = now handles.pop()\n  \
         <= handles\n  if x == null:\n    now x ?= task one()\n    if x != null:\n      z <= x\n  else:\n    \
         y <= x\n    print(y.text())\n",
    );
}

// A loop that writes struct fields on some paths. Before the fix, each set
// of written fields was a distinct must-use state, so 24 fields meant 2^24
// states: `apps/replay`'s parseConfig loop (14 fields) took over 44 minutes.
// The check now visits one state per obligation set and finishes at once.
fn field_writes_in_a_loop(fields: usize, before: &str, after: &str) -> String {
    let names: Vec<String> = (0..fields).map(|i| format!("f{i}")).collect();
    let mut source = String::from("fn one() -> int: 1\nstruct Big:\n");
    for name in &names {
        source.push_str(&format!("  {name}: int\n"));
    }
    source.push_str("fn main[task, log]():\n");
    source.push_str(before);
    let init: Vec<String> = names.iter().map(|name| format!("{name}: 0")).collect();
    source.push_str(&format!("  mut big = Big({})\n  let i = 0\n  while i < {fields}:\n", init.join(", ")));
    for (index, name) in names.iter().enumerate() {
        source.push_str(&format!("    if i == {index}: now big.{name} = i\n"));
    }
    source.push_str("    now i = i + 1\n");
    source.push_str(after);
    source.push_str("  print(big.f0.text())\n");
    source
}

fn check_within(source: String, limit: std::time::Duration) -> Result<(), String> {
    match diagnostic_within(source, limit) {
        Some((message, _)) => Err(message),
        None => Ok(()),
    }
}

#[test]
fn field_writes_in_a_loop_do_not_multiply_must_use_states() {
    // The limit only bounds a regression; the fixed check takes milliseconds.
    let limit = std::time::Duration::from_secs(60);
    assert_eq!(check_within(field_writes_in_a_loop(24, "", ""), limit), Ok(()));
    // The same loop still tracks a task: unwaited is an error, waited is not.
    assert_eq!(
        check_within(field_writes_in_a_loop(24, "  handle = task one()\n", ""), limit),
        Err(UNUSED.to_string())
    );
    assert_eq!(
        check_within(
            field_writes_in_a_loop(24, "  handle = task one()\n", "  done <= handle\n  print(done.text())\n"),
            limit
        ),
        Ok(())
    );
}

// The same loop writing list slots. Each set of written indexes was a
// distinct must-use state until a fix: with a task held, 10 indexes
// took 4.5 s to check and 12 over 2 minutes.
fn index_writes_in_a_loop(slots: usize, before: &str, after: &str) -> String {
    let mut source = String::from("fn one() -> int: 1\nfn main[task, log]():\n");
    source.push_str(before);
    let zeros = vec!["0"; slots].join(", ");
    source.push_str(&format!("  mut xs = [{zeros}]\n  let i = 0\n  while i < {slots}:\n"));
    for index in 0..slots {
        source.push_str(&format!("    if i == {index}: now xs[{index}] = i\n"));
    }
    source.push_str("    now i = i + 1\n");
    source.push_str(after);
    source.push_str("  print(xs[0].text())\n");
    source
}

#[test]
fn index_writes_in_a_loop_do_not_multiply_must_use_states() {
    // The limit only bounds a regression; the fixed check takes milliseconds.
    let limit = std::time::Duration::from_secs(60);
    assert_eq!(check_within(index_writes_in_a_loop(24, "", ""), limit), Ok(()));
    assert_eq!(
        check_within(index_writes_in_a_loop(24, "  handle = task one()\n", ""), limit),
        Err(UNUSED.to_string())
    );
    assert_eq!(
        check_within(
            index_writes_in_a_loop(24, "  handle = task one()\n", "  done <= handle\n  print(done.text())\n"),
            limit
        ),
        Ok(())
    );
}

// Where the elements may hold a task, an index write still records its slot,
// so the task belongs to the list and the loop's wait discharges it. A check
// that skipped the record rejected this program.
#[test]
fn a_task_written_by_index_is_waited_with_the_list() {
    accepts(
        r#"
fn one() -> int: 1
fn main[task, log]():
  mut hs: List<Task<int> | int> = [0, 0]
  now hs[0] = task one()
  print(hs.length().text())
  for h in hs:
    if h is Task<int>: <= h
"#,
    );
}

// An `if`/`elif` chain whose conditions use `and`. A false `a and b` is
// reached two ways, `a` false or `a` true and `b` false, and both left the
// must-use check with the same state. Each `elif` took both copies into the
// next condition, so 24 branches meant 2^24 identical states: lsc-sqlite-2's
// tclx walker (30 branches) took a build from 6 s to 137 s, and 24 branches
// took 90 s to check. The paths out of `and` and `or` are now deduplicated.
fn elif_chain_with_and(branches: usize, before: &str, after: &str) -> String {
    let mut source = String::from("fn one() -> int: 1\nfn go[task, log](xs: List<str>) -> int:\n");
    source.push_str(before);
    source.push_str("  let n = 0\n  for x in xs:\n    if x == \"a0\":\n      now n = n.add(1, saturate)\n");
    for i in 1..=branches {
        source.push_str(&format!(
            "    elif x == \"a{i}\" and x.length() > {i}:\n      now n = n.add(1, saturate)\n"
        ));
    }
    source.push_str("    else:\n      now n = n.add(1, saturate)\n");
    source.push_str(after);
    // `go` waits only when `after` waits for its task (rule S9).
    let wait = if after.contains("<=") { ".await" } else { "" };
    source.push_str(&format!("  n\nfn main[task, log]():\n  print(go([\"a1\", \"b\"]){wait}.text())\n"));
    source
}

#[test]
fn an_elif_chain_with_and_does_not_multiply_must_use_states() {
    // The limit only bounds a regression; the fixed check takes milliseconds.
    let limit = std::time::Duration::from_secs(60);
    assert_eq!(check_within(elif_chain_with_and(40, "", ""), limit), Ok(()));
    // The same chain still tracks a task: unwaited is an error, waited is not.
    assert_eq!(
        check_within(elif_chain_with_and(40, "  handle = task one()\n", ""), limit),
        Err(UNUSED.to_string())
    );
    assert_eq!(
        check_within(
            elif_chain_with_and(40, "  handle = task one()\n", "  done <= handle\n  print(done.text())\n"),
            limit
        ),
        Ok(())
    );
}

// A struct constructor with many fallback fields, as in a reported case: 46 fields, 27
// of them `values.get(key) ?: ""`, took 31 s and 19.8 GB to check. Both sides
// of a `?:` with no task in it leave the same must-use state, and the check
// kept both copies. Each field doubled them: 2^27 copies of one state. Call
// arguments, a grouped wait's values, fields of `a and b`, and pipe cases
// multiplied the copies the same way: with 25 to 30 of each, a check reached
// 9 to 16 GB before a 30 s timeout stopped it. The paths out of each
// expression are now deduplicated.
//
// `fallback_constructor` gives `fallbacks` such fields, a `number(...)!`
// field after every fourth, and a field `x: {x}` first. With `prebound`, each
// field is bound to a local first, in the same order (the workaround in
// that case), and the constructor reads the locals. Each field is on the same line
// in both forms, so a diagnostic outside the fields has the same position.
fn fallback_constructor(fallbacks: usize, prebound: bool, before: &str, x: &str, after: &str) -> String {
    let mut fields = vec![("x".to_string(), "str", x.to_string())];
    for i in 0..fallbacks {
        fields.push((format!("f{i}"), "str", format!("values.get(\"--f{i}\") ?: \"\"")));
        if i % 4 == 3 {
            fields.push((format!("n{i}"), "int", format!("number(values, \"--n{i}\")!")));
        }
    }
    let mut source = String::from(
        "error struct Problem:\n  message: str\n\
         fn number(values: Map<str, str>, key: str) -> int | Problem:\n  \
         text = values.get(key) ?: return 0\n  if text.length() > 9: return Problem(message: key)\n  \
         text.length()\nfn one() -> int: 1\nstruct Big:\n",
    );
    for (name, ty, _) in &fields {
        source.push_str(&format!("  {name}: {ty}\n"));
    }
    source.push_str("fn make[task](values: Map<str, str>) -> Big | Problem:\n");
    source.push_str(before);
    if prebound {
        source.push_str("  // Each field is bound first, in order.\n");
        for (name, _, value) in &fields {
            source.push_str(&format!("  {name} = {value}\n"));
        }
        let args: Vec<String> = fields.iter().map(|(name, _, _)| format!("{name}: {name}")).collect();
        source.push_str(&format!("  big = Big({})\n", args.join(", ")));
    } else {
        source.push_str("  big = Big(\n");
        for (name, _, value) in &fields {
            source.push_str(&format!("    {name}: {value}\n"));
        }
        source.push_str("  )\n");
    }
    source.push_str(after);
    // `make` waits only when it waits for its task (rule S9).
    let bind = if [before, x, after].iter().any(|code| code.contains("<=") || code.contains(".await")) {
        "<="
    } else {
        "="
    };
    source.push_str(&format!(
        "  big\nfn main[task, log]():\n  result {bind} make(Map<str, str>())\n  \
         if result is Big: _ <= log.out(result.x)\n",
    ));
    source
}

/// One program for each shape that multiplied the copies, each with `n` of
/// its parts, named for the shape.
#[cfg(target_os = "linux")]
fn many_fallbacks(n: usize) -> Vec<(&'static str, String)> {
    let main = "fn main[task, log]():\n  values = Map<str, str>()\n";
    let fallbacks: Vec<String> = (0..n).map(|i| format!("values.get(\"--{i}\") ?: \"\"")).collect();
    let both: Vec<String> =
        (0..n).map(|i| format!("values.has(\"--a{i}\") and values.has(\"--b{i}\")")).collect();
    let params: Vec<String> = (0..n).map(|i| format!("a{i}: str")).collect();
    let names: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
    let works: Vec<String> = fallbacks.iter().map(|fallback| format!("work({fallback})")).collect();
    let flags: String = (0..n).map(|i| format!("  a{i}: bool\n")).collect();
    let set: Vec<String> = both.iter().enumerate().map(|(i, both)| format!("a{i}: {both}")).collect();
    let cases: String =
        both.iter().enumerate().map(|(i, both)| format!("    | == ({both}): {i}\n")).collect();
    vec![
        ("constructor", fallback_constructor(n, false, "", "values.get(\"--x\") ?: \"x\"", "")),
        (
            "arguments",
            format!(
                "fn join({}) -> str: a0\n{main}  _ <= log.out(join({}))\n",
                params.join(", "),
                fallbacks.join(", ")
            ),
        ),
        (
            "grouped-wait",
            format!(
                "fn work(text: str) -> str: text\n{main}  [{}] <= [{}]\n  _ <= log.out(a0)\n",
                names.join(", "),
                works.join(", ")
            ),
        ),
        (
            "and-fields",
            format!(
                "struct Flags:\n{flags}fn flags(values: Map<str, str>) -> Flags: Flags({})\n{main}  \
                 if flags(values).a0: _ <= log.out(\"yes\")\n",
                set.join(", ")
            ),
        ),
        (
            "pipe-cases",
            format!(
                "fn pick(flag: bool, values: Map<str, str>) -> int:\n  if flag:\n{cases}    | else: -1\n\
                 {main}  _ <= log.out(pick(true, values).text())\n"
            ),
        ),
    ]
}

// `lsc check` runs each shape in a child, under limits on its CPU time and
// its address space, so a regression fails fast and does not fill the box.
// Before the fix, each of the five checks ran out of the 1 GiB limit, and
// the test failed in 13 s. With the fix, a check takes about 0.01 s and
// 11 MB.
//
// The lsc under test gets 2 GiB, lsc2's floor plus room (the
// Rust lsc, until it went, got 1 GiB). lsc2 as tests/support/lsc2.rs builds it
// (`--stack 1_gib`) reserves its 1 GiB stack arena at start, so it needs
// about 1.1 GiB of address space before it reads a source; under 1 GiB it
// refuses, with `lsc: cannot reserve the stack budget's address space`.
// lsc2 as releases ship it, with growable stacks, checks under 1 GiB:
// about 130 MiB with one CPU worker and 350 MiB with 32 (a CI host,
// Nov 9), where the Rust lsc needs under 64 MiB. A blowup still fails.
#[cfg(target_os = "linux")]
#[test]
fn fallbacks_in_one_expression_do_not_multiply_must_use_states() {
    let address_space: u64 = 2 << 30;
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(20);
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m18-many-fallbacks");
    std::fs::create_dir_all(&directory).unwrap();
    let mut failures = Vec::new();
    for (shape, source) in many_fallbacks(40) {
        let file = directory.join(format!("{shape}.lsc"));
        std::fs::write(&file, &source).unwrap();
        let mut command = std::process::Command::new(lsc_test_compiler::path());
        command.arg("check").arg(&file).stdin(std::process::Stdio::null());
        cpu_limit::limit_address_space(&mut command, address_space);
        match cpu_limit::run(&mut command, LIMIT) {
            Ok(output) if output.status.success() => {}
            Ok(output) => failures.push(format!(
                "{shape}: {}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            )),
            Err(error) => failures.push(format!("{shape}: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// A `--stack` arena that fits under RLIMIT_AS on its own, but not
// beside the program's own mappings, is refused with a line and status 1,
// as an arena over the limit is (`lsc: stack budget exceeds RLIMIT_AS`),
// where its refused map was a SIGKILL with nothing on stderr.
#[cfg(target_os = "linux")]
#[test]
fn a_stack_arena_the_address_space_cannot_hold_is_refused_with_a_line() {
    let directory = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m18-stack-arena");
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("main.lsc");
    std::fs::write(&file, "fn main[log]():\n  _ <= log.out(\"ran\")\n").unwrap();
    let executable = directory.join("main");
    let built = std::process::Command::new(lsc_test_compiler::path())
        .args(["build", "--stack", "1_gib"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let mut command = std::process::Command::new(&executable);
    command.stdin(std::process::Stdio::null());
    cpu_limit::limit_address_space(&mut command, 1 << 30);
    let output = cpu_limit::run(&mut command, std::time::Duration::from_secs(20)).unwrap();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "lsc: cannot reserve the stack budget's address space\n"
    );
}

/// The fallback fields in the constructor of the task cases. With 12, the
/// check before the fix finished too, and gave the same results. These tests
/// run in the test process, with no memory limit, so they stay small; the
/// 40-wide blowup is held by
/// `fallbacks_in_one_expression_do_not_multiply_must_use_states`.
const TASK_FALLBACKS: usize = 12;

/// The error at the first `number(...)!` field that can return before the
/// task is waited.
const EARLY_BANG: &str = "this `!` can return before the task `h` is waited";

/// Task cases for `fallback_constructor`: the code before the constructor,
/// its field `x`, the code after it, and the error expected.
const CONSTRUCTOR_TASKS: [(&str, &str, &str, Option<&str>); 6] = [
    // No task.
    ("", "values.get(\"--x\") ?: \"x\"", "", None),
    // A task that is never waited, which a `number(...)!` field can leave.
    ("  h = task one()\n", "values.get(\"--x\") ?: \"x\"", "", Some(EARLY_BANG)),
    // Waited in the first field, before a `number(...)!` field can return.
    ("  h = task one()\n", "h.await.text()", "", None),
    // Waited only when `--x` is missing.
    ("  h = task one()\n", "values.get(\"--x\") ?: h.await.text()", "", Some(EARLY_BANG)),
    // Waited after the constructor, but a `number(...)!` field can return
    // first.
    ("  h = task one()\n", "values.get(\"--x\") ?: \"x\"", "  done <= h\n", Some(EARLY_BANG)),
    // Waited in a fallback, and again after the constructor.
    (
        "  h = task one()\n",
        "values.get(\"--x\") ?: h.await.text()",
        "  done <= h\n",
        Some("the task `h` is already waited"),
    ),
];

#[test]
fn tasks_in_a_constructor_with_fallbacks_report_as_before() {
    // The limit only bounds a regression; the fixed check takes milliseconds.
    let limit = std::time::Duration::from_secs(60);
    for (before, x, after, expected) in CONSTRUCTOR_TASKS {
        let source = fallback_constructor(TASK_FALLBACKS, false, before, x, after);
        let task = source.lines().position(|line| line == "  h = task one()").map(|index| index + 1);
        let found = diagnostic_within(source.clone(), limit);
        assert_eq!(found.as_ref().map(|(message, _)| message.as_str()), expected, "x: {x}\n{after}");
        // An unwaited task is reported where it starts, and one that a `!`
        // can leave at the first such `!`.
        if expected == Some(UNUSED) {
            assert_eq!(found.map(|(_, line)| line), task, "x: {x}\n{after}");
        } else if expected == Some(EARLY_BANG) {
            let first_bang = source.lines().position(|line| line.contains("number(values, ")).map(|i| i + 1);
            assert_eq!(found.map(|(_, line)| line), first_bang, "x: {x}\n{after}");
        }
    }
}

#[test]
fn a_constructor_with_fallbacks_and_its_prebound_fields_give_the_same_diagnostics() {
    // The limit only bounds a regression; the fixed check takes milliseconds.
    let limit = std::time::Duration::from_secs(60);
    // Each field is on the same line in both forms, but a `!` is not in the
    // same column, and the check reports the error at that `!`: compare the
    // messages and lines.
    for (before, x, after, _) in CONSTRUCTOR_TASKS {
        let constructor =
            diagnostic_within(fallback_constructor(TASK_FALLBACKS, false, before, x, after), limit);
        let prebound = diagnostic_within(fallback_constructor(TASK_FALLBACKS, true, before, x, after), limit);
        assert_eq!(constructor, prebound, "x: {x}\n{after}");
    }
}

#[test]
fn paths_that_differ_only_in_their_value_stay_apart() {
    // Both arms of the `if` leave the same flow; only the value differs, `h1`
    // or `h2`. The arm that holds the task waited after it is the one with the
    // error, so a dedupe that kept one arm by its flow alone hides it.
    for (yes, no) in [("h1", "h2"), ("h2", "h1")] {
        for after in [yes, no] {
            let unwaited = if after == "h1" { "h2" } else { "h1" };
            for line in [
                format!("  x = if flag(): {yes} else: {no}\n  <= x\n"),
                format!("  n <= take(if flag(): {yes} else: {no})\n"),
            ] {
                let source = format!(
                    "fn one() -> int: 1\nfn flag() -> bool: true\nfn take[task](t: Task<int>) -> int:\n  r <= t\n  r\n\
                     fn main[task]():\n  h1 = task one()\n  h2 = task one()\n{line}  <= {after}\n"
                );
                let (message, at) =
                    first_error(&source).unwrap_or_else(|| panic!("a path drops a task:\n{source}"));
                assert_eq!(message, UNUSED, "{source}");
                // The task is reported where it starts.
                assert_eq!(at, if unwaited == "h1" { 7 } else { 8 }, "{source}");
            }
        }
    }
}
