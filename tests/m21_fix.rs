//! M21 rewrites are token-aware, program-wide, and safe to run twice. Each
//! changes only the text it rewrites; tests/m21_fix_spans.rs has more.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

#[path = "support/fix_edit_heads.rs"]
mod fix_edit_heads;
use fix_edit_heads::edit_heads;

struct Source(PathBuf);

impl Source {
    /// A file in a folder that is a project of its own: its `.git` makes
    /// it the root `lsc fix` logs in, not the checkout that holds it.
    fn new(name: &str, text: &str) -> Self {
        // Each test owns its source directory, so unrelated fixes do not share a lock.
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m21-fix").join(name);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let path = dir.join(format!("{}-{name}.lsc", std::process::id()));
        std::fs::write(&path, text).unwrap();
        Self(path)
    }

    /// `lsc fix` with its log, which .cargo/config.toml turns off for the
    /// tests (`LSC_FIX_LOG`), in the project's root.
    fn run(&self, flags: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .env_remove("LSC_FIX_LOG")
            .arg("fix")
            .args(flags)
            .arg(&self.0)
            .output()
            .unwrap()
    }

    fn read(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap()
    }

    /// `lsc` with `args` and then the file: it succeeds.
    fn passes(&self, args: &[&str]) {
        let output = Command::new(lsc_test_compiler::path()).args(args).arg(&self.0).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "lsc {}: {stderr}", args.join(" "));
    }

    fn fix(&self) -> String {
        let output = self.run(&[]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        self.read()
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).unwrap();
    }
}

#[test]
fn builtins_and_user_calls_are_fixed_in_place() {
    let input = "fn get_text(value: str) -> str { value }\nfn main[log](){\n print(get_text(\"old\"))\n print(\"method\".get_text())\n print(\"bytes\".bytes().u32_be(0) ?: 0)\n}\n";
    let source = Source::new("names", input);
    let fixed = source.fix();
    assert_eq!(fixed, input.replace("get_text", "getText").replace(".u32_be(", ".u32Be("));
    assert_eq!(source.fix(), fixed);
}

/// `--fmt` also formats the file, as `lsc fix` did before RC3.
#[test]
fn builtins_and_user_calls_are_fixed_and_formatted_with_fmt() {
    let input = "fn get_text(value: str) -> str { value }\nfn main[log](){\n print(get_text(\"old\"))\n print(\"method\".get_text())\n print(\"bytes\".bytes().u32_be(0) ?: 0)\n}\n";
    let source = Source::new("names-fmt", input);
    let output = source.run(&["--fmt"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let fixed = source.read();
    assert!(fixed.contains("fn getText("));
    assert!(fixed.contains("getText(\"old\")"));
    assert!(fixed.contains(".getText()"));
    assert!(fixed.contains(".u32Be(0)"));
    source.passes(&["fmt", "--check"]);
    assert!(source.run(&["--fmt"]).status.success());
    assert_eq!(source.read(), fixed);
}

#[test]
fn closures_change_arrows_but_function_return_types_do_not() {
    let source = Source::new(
        "closures",
        "fn word() -> str: \"x\"\nfn main[log]():\n  join = (a, b) -> a + b\n  empty = () -> word()\n  print(join(empty(), \"y\"))\n  for item in [\"z\"].map(x -> x): print(item)\n",
    );
    let fixed = source.fix();
    assert!(fixed.contains("fn word() -> str"));
    assert!(fixed.contains("(a, b) => a + b"));
    // `() ->` became `() =>`, which is `=>`.
    assert!(fixed.contains("empty = => word()"));
    assert!(fixed.contains("x => x"));
}

#[test]
fn a_wait_and_bind_in_a_task_group_is_fixed() {
    let source = Source::new(
        "waits",
        "fn word() -> str | null: \"x\"\nfn main[task, log]():\n  tasks.all:\n    pending = task word()\n    if value := <= pending: print(value)\n",
    );
    let fixed = source.fix();
    assert!(fixed.contains("tasks.all:"));
    assert!(fixed.contains("value <:= pending"));
    assert!(!fixed.contains("tasks:"));
}

/// N40's first spelling, `with tasks.all:` or `with (tasks.all):` (the
/// release after 2026-11), loses its `with`, and a name spelt `with`
/// stays: `with` is not reserved (the trailing-blocks
/// design, section 3).
#[test]
fn n40_with_loses_its_with_and_a_name_spelt_with_stays() {
    let source = Source::new(
        "with",
        "fn slow[clock](ms: int in 0..9) -> int:\n  await clock.sleepMs(ms)\n  ms\n\nfn main[clock, task]():\n  with = 3\n  with tasks.settle:\n    task slow(with)\n  with (tasks.all):\n    task slow(with)\n  print(with)\n",
    );
    let fixed = source.fix();
    assert_eq!(
        fixed,
        "fn slow[clock](ms: int in 0..9) -> int:\n  await clock.sleepMs(ms)\n  ms\n\nfn main[clock, task]():\n  with = 3\n  tasks.settle:\n    task slow(with)\n  tasks.all:\n    task slow(with)\n  print(with)\n"
    );
    assert_eq!(source.fix(), fixed);
}

/// The empty statement's old spellings `...` and `…` become `pass` wherever
/// they stand; the same characters in a comment or a string stay.
#[test]
fn old_empty_statements_become_pass() {
    let source = Source::new(
        "pass",
        "// later: ... or …\nfn later(): ...\nfn main[log]():\n  …\n  if 1 < 2: ... else: …\n  units = [1].map(x => ...)\n  later()\n  print(\"... …\")\n",
    );
    let fixed = source.fix();
    assert_eq!(
        fixed,
        "// later: ... or …\nfn later(): pass\nfn main[log]():\n  pass\n  if 1 < 2: pass else: pass\n  units = [1].map(x => pass)\n  later()\n  print(\"... …\")\n"
    );
    let output =
        Command::new(lsc_test_compiler::path()).args(["run", "--dev"]).arg(&source.0).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "... …\n");
}

/// A Map's List of tuples written out in full is the old spelling of a
/// Map literal: each becomes pairs, in place and line for line, with a
/// bare name's parentheses kept, and a List that code builds stays.
#[test]
fn map_literals_become_pairs() {
    let source = Source::new(
        "map-pairs",
        "fn main[log]():\n  ana = \"ana\"\n  ages = Map([(\"ana\", 31), (ana, 32), (\"b\" + \"o\", 33)])\n  rows = Map([\n    (\"first\", Map([(1, true)])),  // one\n    (\"second\", Map<int, bool>()),\n  ])\n  built = Map([for k in [\"x\"]: (k, 1)])\n  print(\"Map([(1, 2)])\")\n  print(ages)\n  print(rows.length() + built.length())\n",
    );
    let fixed = source.fix();
    assert_eq!(
        fixed,
        "fn main[log]():\n  ana = \"ana\"\n  ages = Map(\"ana\": 31, (ana): 32, \"b\" + \"o\": 33)\n  rows = Map(\n    \"first\": Map(1: true),  // one\n    \"second\": Map<int, bool>(),\n  )\n  built = Map([for k in [\"x\"]: (k, 1)])\n  print(\"Map([(1, 2)])\")\n  print(ages)\n  print(rows.length() + built.length())\n"
    );
    assert_eq!(source.fix(), fixed);
    let output =
        Command::new(lsc_test_compiler::path()).args(["run", "--dev"]).arg(&source.0).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Map([(1, 2)])\n{\"ana\": 32, \"bo\": 33}\n3\n");
}

#[test]
fn shared_type_brackets_are_fixed_without_rewriting_indexing() {
    let source = Source::new(
        "shared",
        "struct Shared<T>: value: T\nfn read(value: Shared[Shared[int]]) -> int: value.value.value\nfn main[log]():\n  Shared = [4]\n  if Shared.length() > 0: print(Shared[0])\n  print(read(Shared(value: Shared(value: 3))))\n",
    );
    // Use a separate scope for the local that shadows the type constructor.
    let text = source.read().replace("  print(read(Shared(value: Shared(value: 3))))\n", "");
    std::fs::write(&source.0, text).unwrap();
    let fixed = source.fix();
    assert!(fixed.contains("Shared<Shared<int>>"));
    assert!(fixed.contains("Shared[0]"));
}

#[test]
fn comments_strings_unicode_and_crlf_are_preserved() {
    let source = Source::new(
        "trivia",
        "// get_text tasks: Shared[int] x -> x\r\nfn get_text() -> str: \"é tasks: x -> x\"\r\nfn main[log](): print(get_text()) // get_text\r\n",
    );
    let fixed = source.fix();
    assert!(fixed.contains("// get_text tasks: Shared[int] x -> x\r\n"));
    assert!(fixed.contains("\"é tasks: x -> x\""));
    assert!(fixed.contains("// get_text\r\n"));
    assert!(!fixed.replace("\r\n", "").contains('\n'));
}

#[test]
fn collisions_are_reported_without_renaming_the_function() {
    let input =
        "fn get_text() -> str: \"old\"\nfn getText() -> str: \"new\"\nfn main[log](): print(get_text())\n";
    let source = Source::new("collision", input);
    let output = source.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("collision") && stderr.contains("get_text") && stderr.contains("getText"),
        "{stderr}"
    );
    assert_eq!(source.read(), input);
}

/// The collision stops the fix with no rename, as before. Since a later change
/// the source-level rewrites still run past such a stop (fix_past_stop.lsc), so
/// `() => "local"` becomes `=> "local"` (`zero-param-arrows`); the names
/// that collide are left as they are.
#[test]
fn local_capture_collisions_are_reported() {
    let input =
        "fn get_text() -> str: \"old\"\nfn main[log]():\n  getText = () => \"local\"\n  print(get_text())\n";
    let source = Source::new("capture", input);
    let output = source.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("collision"));
    assert_eq!(source.read(), input.replace("() => ", "=> "));
}

#[test]
fn shadowed_calls_and_unrelated_fields_keep_their_spelling() {
    let source = Source::new(
        "shadow",
        "struct Item:\n  get_text: str\nfn get_text() -> str: \"function\"\nfn local[log]():\n  get_text = () => \"closure\"\n  print(get_text())\nfn main[log]():\n  print(get_text())\n  print(Item(get_text: \"field\").get_text)\n  local()\n",
    );
    let fixed = source.fix();
    assert!(fixed.contains("fn getText()"));
    assert!(fixed.contains("print(getText())"));
    assert!(fixed.contains("get_text = => \"closure\""));
    assert!(fixed.contains("print(get_text())"));
    assert!(fixed.contains("Item(get_text: \"field\").get_text"));
}

#[test]
fn check_lists_changes_does_not_write_and_accepts_clean_input() {
    let input = "fn main[log](){print( 1.bit_and(1) )}\n";
    let source = Source::new("check", input);
    let check = source.run(&["--check"]);
    assert_eq!(check.status.code(), Some(3));
    let listed = String::from_utf8_lossy(&check.stderr).into_owned();
    // Check-only reports every edit to the terminal without writing a log.
    let file = source.0.display();
    assert_eq!(
        listed,
        format!(
            "{file}: would fix\n\
             {file}:1: `fn main[log](){{print( 1.bit_and(1) )}}` -> `fn main[log](){{print( 1.bitAnd(1) )}}`  [camel-case-builtins]\n\
             lsc fix: camel-case-builtins at 1 place: the snake_case built-ins are camelCase: `fs.read_text` is `fs.readText`, `bit_xor` is `bitXor`\n\
             lsc fix: would make 1 edit in 1 file; check only, so no files or logs were written\n"
        )
    );
    assert_eq!(source.read(), input);
    // The fix leaves the layout, which `lsc fmt` would change, as it was.
    assert_eq!(source.fix(), "fn main[log](){print( 1.bitAnd(1) )}\n");
    let clean = source.run(&["--check"]);
    assert!(clean.status.success());
    assert!(clean.stdout.is_empty() && clean.stderr.is_empty());
    // `--fmt` checks the layout too, and formats it.
    let check = source.run(&["--check", "--fmt"]);
    assert_eq!(check.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&check.stderr).contains("would fix or format"));
    assert!(source.run(&["--fmt"]).status.success());
    let clean = source.run(&["--check", "--fmt"]);
    assert!(clean.status.success());
    assert!(clean.stdout.is_empty() && clean.stderr.is_empty());
}

#[test]
fn files_form_one_program_and_failures_do_not_partially_write() {
    let library = Source::new("library", "fn get_text() -> str: \"hello\"\n");
    let main = Source::new("main", "fn main[log](): print(get_text())\n");
    let output =
        Command::new(lsc_test_compiler::path()).arg("fix").arg(&library.0).arg(&main.0).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(library.read().contains("fn getText()"));
    assert!(main.read().contains("print(getText())"));
    std::fs::write(&library.0, "fn get_text() -> str: \"hello\"\n").unwrap();
    std::fs::write(&main.0, "fn main( {\n").unwrap();
    let before = library.read();
    let output =
        Command::new(lsc_test_compiler::path()).arg("fix").arg(&library.0).arg(&main.0).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(library.read(), before);
}

fn assert_program_output(source: &Source, expected: &str) {
    let output =
        Command::new(lsc_test_compiler::path()).args(["run", "--dev"]).arg(&source.0).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn regression_struct_optional_and_mutating_methods_preserve_behavior() {
    let input = "struct Item:\n  mut text: str\n  fn read_text(self) -> str: self.text\n  fn set_text(mut self, text: str): now self.text = text\nfn choose(present: bool) -> Item | null:\n  if present: Item(text: \"optional\") else: null\nfn main[log]():\n  mut item = Item(text: \"direct\")\n  print(item.read_text())\n  now item.set_text(\"changed\")\n  print(item.read_text())\n  print(choose(true)?.read_text() ?: \"absent\")\n  print(choose(false)?.read_text() ?: \"absent\")\n";
    let source = Source::new("struct-method-regression", input);
    let expected = "direct\nchanged\noptional\nabsent\n";
    assert_program_output(&source, expected);
    let fixed = source.fix();
    assert!(fixed.contains("fn readText(self)"));
    assert!(fixed.contains("fn setText(mut self,"));
    assert!(fixed.contains("now item.setText("));
    assert!(fixed.contains("choose(true)?.readText()"));
    assert!(!fixed.contains("read_text") && !fixed.contains("set_text"));
    assert_program_output(&source, expected);
}

#[test]
fn regression_service_methods_preserve_behavior() {
    let input = "service Store:\n  let text: str = \"before\"\n  fn read_text() -> str: text\n  fn set_text(value: str): now text = value\nfn main[task, log]():\n  store = Store()\n  first <= store.read_text()\n  print(first)\n  await store.set_text(\"after\")\n  second <= store.read_text()\n  print(second)\n";
    let source = Source::new("service-method-regression", input);
    let expected = "before\nafter\n";
    assert_program_output(&source, expected);
    let fixed = source.fix();
    assert!(fixed.contains("fn readText()"));
    assert!(fixed.contains("fn setText(value:"));
    assert!(fixed.contains("store.readText()"));
    assert!(fixed.contains("store.setText(\"after\")"));
    assert_program_output(&source, expected);
}

#[test]
fn regression_then_methods_preserve_behavior() {
    let input = "fn get_text() -> str: \"value\"\nfn decorate_text(value: str, suffix: str) -> str: value + suffix\nfn main[task, log]():\n  pending = task get_text()\n  decorated = pending.then.decorate_text(\"!\")\n  print(decorated.await)\n";
    let source = Source::new("then-method-regression", input);
    assert_program_output(&source, "value!\n");
    let fixed = source.fix();
    assert!(fixed.contains("task getText()"));
    assert!(fixed.contains("pending.then.decorateText(\"!\")"));
    assert_program_output(&source, "value!\n");
}

#[test]
fn regression_method_and_generated_target_collisions_preserve_sources() {
    for (name, input) in [
        (
            "method-collision-regression",
            "struct Item:\n  fn get_text(self) -> str: \"old\"\n  fn getText(self) -> str: \"new\"\nfn main[log](): print(Item().get_text())\n",
        ),
        (
            "generated-collision-regression",
            "fn get_text() -> str: \"old\"\nfn get__text() -> str: \"new\"\nfn main[log](): print(get_text())\n",
        ),
        (
            "field-collision-regression",
            "struct Item: getText: str\nfn get_text() -> str: \"old\"\nfn main[log](): print(get_text())\n",
        ),
    ] {
        let source = Source::new(name, input);
        source.passes(&["check", "--dev"]);
        let output = source.run(&[]);
        assert_eq!(output.status.code(), Some(1));
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        let (_, message) = diagnostic.split_once(": error: ").expect("a source diagnostic");
        assert!(message.contains("collision"), "{diagnostic}");
        assert!(message.contains("getText"), "{diagnostic}");
        assert_eq!(source.read(), input);
    }
}

#[test]
fn regression_builtin_precedence_collisions_preserve_sources() {
    let input = "fn bit__and(value: int, other: int) -> int: 99\nfn main[log]():\n  value = 5\n  print(value.bit__and(1))\n";
    let source = Source::new("builtin-collision-regression", input);
    source.passes(&["check", "--dev"]);
    let output = source.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    let (_, message) = diagnostic.split_once(": error: ").expect("a source diagnostic");
    // The rename to `bitAnd` would make the call `int`'s built-in method,
    // which `lsc fix` refuses, writing nothing.
    assert!(
        message.contains("collision")
            || message.contains("is `int`'s built-in method `bitAnd`, not your function `bitAnd`"),
        "{diagnostic}"
    );
    assert_eq!(source.read(), input);
}

/// A rename whose new name behaves differently prints a note at the call:
/// `lsc fix` rewrites `float64.parse` to `float64.fromText`, which reads
/// "42" as a number (docs/upgrading/2026-11.md, N8).
#[test]
fn a_behaviour_rename_prints_its_note_at_the_call() {
    let input = "fn main[log]():\n  x = float64.parse(\"0\")\n  if x is ParseError: log(\"missing\")\n";
    let source = Source::new("behaviour-rename", input);
    let output = source.run(&[]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(source.read(), input.replace("float64.parse(", "float64.fromText("));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let path = source.0.display();
    assert!(
        stderr.contains(&format!(
            "{path}:2:14: warning: `float64.parse` is now `float64.fromText`, which reads \"42\" and \"+1.5\" as numbers where `float64.parse` gave a `ParseError`: where this code counted on that error, test the text first"
        )),
        "{stderr}"
    );
}

/// The naming rulings of Nov 5,
/// R1: a Writer's `size:` is `buffer_bytes:`. The old form is a compile
/// error, and `lsc fix` (rule `writer-buffer-bytes`, a fix) writes the new
/// one in place, keeping every other byte and the label's value.
#[test]
fn a_writers_size_label_is_renamed() {
    let input = "fn main[stdio]() -> null | IoError:\n  w = stdio.output.writer(size: 16)  // keep\n  await w.writeLine(\"ok\")!\n  r <= w.flush()\n  r\n";
    let source = Source::new("writer-size", input);
    let output =
        Command::new(lsc_test_compiler::path()).args(["check", "--dev"]).arg(&source.0).output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("`writer` takes `buffer_bytes:` now, not `size:`"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let fixed = source.fix();
    assert_eq!(fixed, input.replace("writer(size: 16)", "writer(buffer_bytes: 16)"));
    assert_eq!(source.fix(), fixed);
    assert_program_output(&source, "ok\n");
}

/// R1's rewrite acts before the receiver's type is known, so it also
/// reaches a program's own `writer` method called with `size:`. The parser
/// drops that label either way, so the call does what it did.
#[test]
fn a_programs_own_writer_keeps_its_call_after_the_label_rename() {
    let input = "struct Box:\n  n: int\n  fn writer(self, size: int) -> int: self.n.add(size, saturate)\nfn main[log]():\n  b = Box(n: 4)\n  log(b.writer(size: 3).text())\n";
    let source = Source::new("own-writer", input);
    let fixed = source.fix();
    assert_eq!(fixed, input.replace("writer(size: 3)", "writer(buffer_bytes: 3)"));
    assert_program_output(&source, "7\n");
}

/// R4 needs exactly `-` and a nonzero integer literal: `-0`, `-(3)`, a
/// negated name and a difference keep the search rule (a negative `from:`
/// searches from 0), compile, and `lsc fix` leaves them as they are.
#[test]
fn a_computed_or_zero_from_keeps_the_search_rule() {
    let input = "fn main[log]():\n  s = \"a,b,a\"\n  n = 3\n  log((s.indexOf(\"a\", from: -0) ?: -1).text())\n  log((s.indexOf(\"a\", from: -(3)) ?: -1).text())\n  log((s.indexOf(\"a\", from: -n) ?: -1).text())\n  log((s.indexOf(\"a\", from: 1 - 4) ?: -1).text())\n";
    let source = Source::new("from-computed", input);
    assert_program_output(&source, "0\n0\n0\n0\n");
    assert_eq!(source.fix(), input);
}

/// A renamed service method's calls name `camel-case-functions`
/// (`tagAt`'s served-method loop, fix.lsc), and the capability the fix
/// drops names `unused-capability`.
#[test]
fn a_renamed_service_methods_calls_name_their_rule() {
    let input = "service Store:\n  let text: str = \"before\"\n  fn read_text() -> str: text\n  fn set_text(value: str): now text = value\nfn main[task, log]():\n  store = Store()\n  first <= store.read_text()\n  print(first)\n  await store.set_text(\"after\")\n  second <= store.read_text()\n  print(second)\n";
    let source = Source::new("service-method-log", input);
    let output = Command::new(lsc_test_compiler::path())
        .env("LSC_FIX_LOG", "off")
        .arg("fix")
        .arg(&source.0)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{said}");
    let file =
        said.lines().next().and_then(|l| l.strip_suffix(": fixed")).unwrap_or_else(|| panic!("{said}"));
    let heads: Vec<String> =
        edit_heads(&said, file).iter().map(|l| l.strip_prefix(file).unwrap().to_string()).collect();
    assert_eq!(
        heads,
        [
            ":3: `fn read_text() -> str: text` -> `fn readText() -> str: text`  [camel-case-functions]",
            ":4: `fn set_text(value: str): now text = value` -> `fn setText(value: str): now text = value`  [camel-case-functions]",
            ":5: `fn main[task, log]():` -> `fn main[log]():`  [unused-capability]",
            ":7: `first <= store.read_text()` -> `first <= store.readText()`  [camel-case-functions]",
            ":9: `await store.set_text(\"after\")` -> `await store.setText(\"after\")`  [camel-case-functions]",
            ":10: `second <= store.read_text()` -> `second <= store.readText()`  [camel-case-functions]",
        ],
        "{said}"
    );
}

/// A snake_case `@check` function that a typed JSON call's codec calls
/// keeps its name: a program that reads JSON imports lsc/json, so it is a
/// program of modules, whose own functions `lsc fix` asks to be renamed by
/// hand. So no fix moves the name a by-type codec hashes for the check
/// (`typedCheckFnH…`), and the program decodes and refuses as before.
#[test]
fn a_snake_case_check_function_a_codec_calls_keeps_its_name() {
    let input = "import lsc/json\n\nfn is_small(n: int) -> bool:\n  n < 100\n\nstruct Span:\n  @check(is_small, \"a number under 100\")\n  weight: int\n\nfn main[log]():\n  a = json.decode<Span>(\"{\\\"weight\\\": 3}\")\n  if a is Span: log(a.weight.text())\n  b = json.decode<Span>(\"{\\\"weight\\\": 300}\")\n  if b is not Span: log(\"refused\")\n";
    let source = Source::new("check-fn-codec", input);
    assert_program_output(&source, "3\nrefused\n");
    let output = source.run(&[]);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{said}");
    assert!(said.contains("is_small") && said.contains("manually"), "{said}");
    assert_eq!(source.read(), input, "{said}");
    assert_program_output(&source, "3\nrefused\n");
}

/// A struct of a built-in's name that a typed JSON call reads is renamed
/// (`MyWatch`), with the call's type argument. By type, its codecs' names
/// hash the type, so the rename renames them. The built-in rename runs on
/// its own link before the checked rewrite, so both sides of the fix's
/// before-and-after check already hold `MyWatch` and the same codec names,
/// and nothing moves between them. The fixed program decodes.
#[test]
fn a_struct_of_a_builtins_name_a_codec_reads_is_renamed() {
    let input = "import lsc/json\n\nstruct Watch:\n  name: str\n\nfn main[log]():\n  a = json.decode<Watch>(\"{\\\"name\\\": \\\"a\\\"}\")\n  if a is Watch: log(a.name)\n";
    let source = Source::new("builtin-struct-codec", input);
    let fixed = source.fix();
    assert_eq!(fixed, input.replace("Watch", "MyWatch"));
    assert_program_output(&source, "a\n");
}
