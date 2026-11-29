//! `lsc fix`'s summary for the functions it sets aside names the repairs
//! it made in them all the same, which they keep ("but declared 1 binding
//! `let mut` there"; compiler/lsc2/fix_repairs.lsc, `fxLeft`). It left
//! out six: a needless wait taken off (`needless-wait`), a missing one
//! written (`missing-wait`), an `IoError`'s `kind` written as its error
//! type (`io-error-members`), and a method call written as the plain call
//! of the program's own function (`own-group-size`, `own-resize-pty`,
//! `own-range-methods`, `own-code-point-text`), so the summary said "it
//! rewrote no old spelling in it" of a function whose text it had changed
//! (later reviews added `own-group-size`, `own-resize-pty`,
//! `own-range-methods` and `own-code-point-text`). Two more
//! counted nowhere: a binding's keyword written (`binding-keyword`) and a
//! `str` repeat written `.repeat(n)` (`str-repeat`). Five more were recorded with no function, so no
//! set-aside function counted them: a `json.decode` error passed up
//! (`json-decode-error`), a port wrapped (`port-wrap`), a generator call's
//! `mut` taken off (`generator-mut-copy`), a revealed secret written with
//! `log.outSecret` (`reveal-out-secret`) and a JavaScript or Python method
//! name (`foreign-method-names`); each now counts for the function it is
//! in (`fxRepairFunction`). A `readLine()` loop head written as a `for`
//! over the Reader's lines (`reader-lines`) counts the same way, and so
//! does `main`'s declaration written as its error's help names it
//! (`main-signature`), a `!` written on a value whose error the
//! function passes up (`missing-bang`), a `now` written on a
//! reassignment of a `let` binding (`reassign-now`), and a `now` written
//! before a changing call's receiver (`now-receiver`). Each program here
//! holds one of them and a `while x <:= f():` loop, whose error `lsc fix`
//! leaves to `lsc migrate` and so sets the function aside.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix-left-counts")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn fix(directory: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .arg("fix")
        .args(args)
        .arg("main.lsc")
        .current_dir(directory)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

/// The loop that sets `main` aside, after the line each case changes.
const LOOP: &str = "  let count = 0\n  while chunk <:= child.stdout.read(max: 16384):\n    now count = count.add(1, saturate)\n  _ <= child.wait()\n  now child.close()\n  _ <= log.out(count)\n  null\n";

/// One case: its name, the program before the loop, the line `lsc fix`
/// writes in it, and what the summary says of it, under `lsc fix` and
/// under `--check`.
struct Case {
    name: &'static str,
    head: &'static str,
    from: &'static str,
    to: &'static str,
    says: &'static str,
    would: &'static str,
}

const CASES: &[Case] = &[
    // A dropped value that does nothing, two of them (the plural reads
    // "took out 2 dropped values with no effect").
    Case {
        name: "dropped-value",
        head: "fn main[proc, log]() -> null | IoError:\n  n = 1\n  3\n  n\n  _ <= log.out(n)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  3\n  n\n",
        to: "",
        says: "but took out 2 dropped values with no effect there",
        would: "but would take out 2 dropped values with no effect there",
    },
    Case {
        name: "needless-wait",
        head: "fn pure() -> int: 2\n\nfn main[proc, log]() -> null | IoError:\n  n <= pure()\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  n <= pure()\n",
        to: "  n = pure()\n",
        says: "but took the needless wait off 1 call there",
        would: "but would take the needless wait off 1 call there",
    },
    Case {
        name: "needless-bang",
        head: "fn two() -> int:\n  2\n\nfn main[proc, log]() -> null | IoError:\n  x = two()!\n  _ <= log.out(x)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  x = two()!\n",
        to: "  x = two()\n",
        says: "but took the needless `!` off 1 call there",
        would: "but would take the needless `!` off 1 call there",
    },
    // A `catch` on a value that is never
    // an error. (A dead `json.JsonError` test's error comes only once
    // nothing else in its function is wrong, so its repair never lands in a
    // function set aside; tests/fix_encode_bridge.rs holds that repair.)
    Case {
        name: "needless-catch",
        head: "fn two() -> int:\n  2\n\nfn main[proc, log]() -> null | IoError:\n  x = two() catch 0\n  _ <= log.out(x)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  x = two() catch 0\n",
        to: "  x = two()\n",
        says: "but took the needless `catch` and its fallback off 1 value there",
        would: "but would take the needless `catch` and its fallback off 1 value there",
    },
    Case {
        name: "missing-wait",
        head: "fn io[proc]() -> int:\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  if p is IoError: return 0\n  1\n\nfn main[proc, log]() -> null | IoError:\n  n = io()\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  n = io()\n",
        to: "  n <= io()\n",
        says: "but wrote the missing waits of calls that wait there",
        would: "but would write the missing waits of calls that wait there",
    },
    Case {
        name: "io-error-members",
        head: "fn main[proc, log]() -> null | IoError:\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  if p is IoError:\n    _ <= log.out(p.kind == \"notFound\")\n    return null\n  child = p\n",
        from: "p.kind == \"notFound\"",
        to: "p is NotFoundError",
        says: "but wrote 1 use of `IoError`'s `kind` as its error type there",
        would: "but would write 1 use of `IoError`'s `kind` as its error type there",
    },
    Case {
        name: "own-group-size",
        head: "fn groupSize(p: Process) -> int: 1\n\nfn main[proc, log]() -> null | IoError:\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n  n = child.groupSize()\n",
        from: "  n = child.groupSize()\n",
        to: "  n = groupSize(child)\n",
        says: "but wrote 1 method call as the plain call of your own function there",
        would: "but would write 1 method call as the plain call of your own function there",
    },
    Case {
        name: "own-range-methods",
        head: "fn indices(xs: List<int>) -> int: 1\n\nfn main[proc, log]() -> null | IoError:\n  xs = [1, 2]\n  n = xs.indices()\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  n = xs.indices()\n",
        to: "  n = indices(xs)\n",
        says: "but wrote 1 method call as the plain call of your own function there",
        would: "but would write 1 method call as the plain call of your own function there",
    },
    Case {
        name: "own-code-point-text",
        head: "fn codePointText(c: int) -> str: \"x\"\n\nfn main[proc, log]() -> null | IoError:\n  n = 65\n  s = n.codePointText()\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  s = n.codePointText()\n",
        to: "  s = codePointText(n)\n",
        says: "but wrote 1 method call as the plain call of your own function there",
        would: "but would write 1 method call as the plain call of your own function there",
    },
    Case {
        name: "binding-keyword",
        head: "fn main[proc, log]() -> null | IoError:\n  x = 3\n  now x = 4\n  _ <= log.out(x)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  x = 3\n",
        to: "  let x = 3\n",
        says: "but declared 1 binding with the keyword its error names there",
        would: "but would declare 1 binding with the keyword its error names there",
    },
    Case {
        name: "str-repeat",
        head: "fn main[proc, log]() -> null | IoError:\n  line = \"-\" * 3\n  _ <= log.out(line)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  line = \"-\" * 3\n",
        to: "  line = \"-\".repeat(3)\n",
        says: "but wrote 1 `str` repeat as `.repeat(n)` there",
        would: "but would write 1 `str` repeat as `.repeat(n)` there",
    },
    Case {
        name: "json-decode-error",
        head: "import lsc/json\n\nfn main[proc, log]() -> null | IoError | json.JsonError:\n  n = json.decode<int>(\"1\")!\n  _ <= log.out(n)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "fn main[proc, log]() -> null | IoError | json.JsonError:\n",
        to: "fn main[proc, log]() -> null | IoError | json.JsonError | json.DecodeError:\n",
        says: "but wrote 1 `json.decode` error as `json.DecodeError` there",
        would: "but would write 1 `json.decode` error as `json.DecodeError` there",
    },
    Case {
        name: "port-wrap",
        head: "fn main[proc, log, listen]() -> null | IoError:\n  l <= listen.tcp(8080)\n  if l is IoError: return l\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "listen.tcp(8080)",
        to: "listen.tcp(Port(8080))",
        says: "but wrapped 1 port in `Port(...)` there",
        would: "but would wrap 1 port in `Port(...)` there",
    },
    Case {
        name: "generator-mut-copy",
        head: "fn sizes(xs: List<int>) -> Seq<int>:\n  yield xs.length()\n\nfn main[proc, log]() -> null | IoError:\n  mut ys: List<int> = [1]\n  now ys.push(2)\n  for n in sizes(mut ys):\n    _ <= log.out(n)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "sizes(mut ys)",
        to: "sizes(ys)",
        says: "but took the `mut` or `now` off 1 generator call there",
        would: "but would take the `mut` or `now` off 1 generator call there",
    },
    Case {
        name: "reveal-out-secret",
        head: "fn main[proc, log]() -> null | IoError:\n  s = Secret(\"hunter2\")\n  _ <= log.out(s.reveal())\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "log.out(s.reveal())",
        to: "log.outSecret(s)",
        says: "but wrote 1 revealed secret as `log.outSecret` there",
        would: "but would write 1 revealed secret as `log.outSecret` there",
    },
    Case {
        name: "foreign-method-names",
        head: "fn main[proc, log]() -> null | IoError:\n  n = 5\n  _ <= log.out(n.toString())\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "n.toString()",
        to: "n.text()",
        says: "but wrote 1 JavaScript or Python method name as LightScript's there",
        would: "but would write 1 JavaScript or Python method name as LightScript's there",
    },
    Case {
        name: "reader-lines",
        head: "fn main[proc, log, stdio]() -> null | IoError:\n  r = stdio.input.reader()\n  while line <:= r.readLine():\n    _ <= log.out(line!)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  while line <:= r.readLine():\n",
        to: "  for line in r.lines():\n",
        says: "but wrote 1 `readLine()` loop as a `for` over the Reader's lines there",
        would: "but would write 1 `readLine()` loop as a `for` over the Reader's lines there",
    },
    Case {
        name: "main-signature",
        head: "fn main[proc, log]():\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "fn main[proc, log]():\n",
        to: "fn main[proc, log]() -> null | IoError:\n",
        says: "but wrote a function's declaration as its error's help names there",
        would: "but would write a function's declaration as its error's help names there",
    },
    Case {
        name: "missing-bang",
        head: "fn main[proc, log, stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    _ <= log.out(line.trim())\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "log.out(line.trim())",
        to: "log.out(line!.trim())",
        says: "but wrote `!` on 1 value whose error the function passes up there",
        would: "but would write `!` on 1 value whose error the function passes up there",
    },
    Case {
        name: "reassign-now",
        head: "fn main[proc, log]() -> null | IoError:\n  let n = 0\n  for v in [1, 2]:\n    n = v\n  _ <= log.out(n)\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "    n = v\n",
        to: "    now n = v\n",
        says: "but wrote `now` on 1 reassignment of a `let` binding there",
        would: "but would write `now` on 1 reassignment of a `let` binding there",
    },
    Case {
        name: "now-receiver",
        head: "fn main[proc, log]() -> null | IoError:\n  mut xs: List<int> = []\n  xs.push(1)\n  _ <= log.out(xs.length())\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  xs.push(1)\n",
        to: "  now xs.push(1)\n",
        says: "but wrote `now` before the receiver of 1 changing call there",
        would: "but would write `now` before the receiver of 1 changing call there",
    },
    Case {
        name: "now-receiver-two",
        head: "fn main[proc, log]() -> null | IoError:\n  mut xs: List<int> = []\n  xs.push(1)\n  xs.push(2)\n  _ <= log.out(xs.length())\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  xs.push(1)\n  xs.push(2)\n",
        to: "  now xs.push(1)\n  now xs.push(2)\n",
        says: "but wrote `now` before the receiver of 2 changing calls there",
        would: "but would write `now` before the receiver of 2 changing calls there",
    },
    Case {
        name: "position-null",
        head: "fn main[proc, log]() -> null | IoError:\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: _ <= log.out(\"none\")\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  if i == -1:",
        to: "  if i is null:",
        says: "but wrote the `null` test in place of 1 comparison of a position with -1 there",
        would: "but would write the `null` test in place of 1 comparison of a position with -1 there",
    },
    Case {
        name: "position-null-two",
        head: "fn main[proc, log]() -> null | IoError:\n  s = \"abc\"\n  i = s.indexOf(\":\")\n  if i == -1: _ <= log.out(\"none\")\n  if s.indexOf(\"b\") != -1: _ <= log.out(\"b\")\n  p <= proc.start(\"/bin/echo\", args: [\"hi\"])\n  child = p!\n",
        from: "  if i == -1: _ <= log.out(\"none\")\n  if s.indexOf(\"b\") != -1:",
        to: "  if i is null: _ <= log.out(\"none\")\n  if s.contains(\"b\"):",
        says: "but wrote the `null` test in place of 2 comparisons of a position with -1 there",
        would: "but would write the `null` test in place of 2 comparisons of a position with -1 there",
    },
];

/// Each case: `lsc fix --check` says what it would write, writes nothing
/// and fails; `lsc fix` writes the line, sets `main` aside with the
/// loop's error, says what it wrote there, and fails.
#[test]
fn lsc_fix_names_each_repair_it_keeps_in_a_function_it_sets_aside() {
    let mut failures = Vec::new();
    for case in CASES {
        let source = format!("{}{LOOP}", case.head);
        let directory = project(case.name, &source);
        let checked = fix(&directory, &["--check"]);
        let said = text(&checked);
        let unchanged = std::fs::read_to_string(directory.join("main.lsc")).unwrap() == source;
        if checked.status.success() || !said.contains(case.would) || !unchanged {
            failures.push(format!(
                "{} --check: exited {:?}, unchanged {unchanged}:\n{said}",
                case.name,
                checked.status.code()
            ));
        }
        let fixed = fix(&directory, &[]);
        let said = text(&fixed);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if fixed.status.success()
            || !said.contains(case.says)
            || !said.contains("this loop goes round again after an error")
            || written != source.replace(case.from, case.to)
        {
            failures.push(format!(
                "{}: exited {:?} and wrote\n{written}\n{said}",
                case.name,
                fixed.status.code()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
