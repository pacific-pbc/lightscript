//! M21 naming: functions are camelCase and constants snake_case, each a warning with the spelling to write,
//! which `lsc check` prints. Until the Rust lsc went, these read its checker's warnings in this process.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::sync::atomic::{AtomicUsize, Ordering};

/// `lsc` with `args` on `source`, written as `main.lsc` in a folder of its
/// own.
fn lsc_on(source: &str, args: &[&str]) -> std::process::Output {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m21-naming-sources")
        .join(format!("{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    std::process::Command::new(lsc_test_compiler::path()).current_dir(&dir).args(args).output().unwrap()
}

/// The messages of the warnings that `lsc check --dev` prints for
/// `source`, which it must pass, in order.
fn warnings(source: &str) -> Vec<String> {
    let output = lsc_on(source, &["check", "--dev", "main.lsc"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}\n{source}");
    stderr
        .lines()
        .filter_map(|line| line.split_once(": warning: "))
        .map(|(_, message)| message.to_string())
        .collect()
}

#[test]
fn functions_methods_and_callable_values_warn_with_camel_case_spelling() {
    let source = r#"
struct Counter:
  value: int
  fn read_value(self) -> int: self.value
fn parse_command() -> int: 3
fn main():
  on_done = => parse_command()
  also_done = on_done
  value = also_done()
  counter = Counter(value: value)
  result = counter.read_value()
"#;
    assert_eq!(
        warnings(source),
        [
            "function names are camelCase: write `readValue`",
            "function names are camelCase: write `parseCommand`",
            "function names are camelCase: write `onDone`",
            "function names are camelCase: write `alsoDone`",
        ]
    );
}

#[test]
fn variables_parameters_fields_and_constants_warn_with_snake_case_spelling() {
    let source = r#"
struct Record:
  retryCount: int
  HTTPStatus: int
fn add(retryCount: int) -> int: retryCount
fn main():
  RETRY_LIMIT = 3
  retryCount = add(RETRY_LIMIT)
  record = Record(retryCount: retryCount, HTTPStatus: 200)
"#;
    assert_eq!(
        warnings(source),
        [
            "field names are snake_case: write `retry_count`",
            "field names are snake_case: write `http_status`",
            "parameter names are snake_case: write `retry_count`",
            "variable names are snake_case: write `retry_limit`",
            "variable names are snake_case: write `retry_count`",
        ]
    );
}

#[test]
fn nested_binding_forms_and_closure_parameters_warn_once_at_definition() {
    let source = r#"
fn main():
  (firstValue, secondValue) = (1, 2)
  for itemValue in [firstValue]:
    nextValue = itemValue
  values = [for listValue in [secondValue]: listValue]
  mapped = values.map(inputValue => inputValue)
  if presentValue := mapped.get(0):
    copyValue = presentValue
"#;
    assert_eq!(
        warnings(source),
        [
            "variable names are snake_case: write `first_value`",
            "variable names are snake_case: write `second_value`",
            "variable names are snake_case: write `item_value`",
            "variable names are snake_case: write `next_value`",
            "variable names are snake_case: write `list_value`",
            "parameter names are snake_case: write `input_value`",
            "variable names are snake_case: write `present_value`",
            "variable names are snake_case: write `copy_value`",
        ]
    );
}

#[test]
fn correct_names_and_type_names_do_not_warn() {
    assert!(
        warnings(
            "struct HTTPRecord: retry_count: int\nfn parseCommand(retry_count: int) -> int: retry_count\nfn main():\n  onDone = => parseCommand(3)\n  retry_count = onDone()\n  record = HTTPRecord(retry_count: retry_count)\n"
        )
        .is_empty()
    );
}

#[test]
fn warnings_do_not_prevent_compilation() {
    let output = lsc_on(
        "fn get_value() -> int: 1\nfn main[log](): print(get_value())\n",
        &["build", "--dev", "main.lsc", "-o", "main"],
    );
    assert!(
        output.status.success(),
        "a naming warning must not be an error: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn camel_case_suggestions_normalize_initialisms_and_extra_underscores() {
    assert_eq!(
        warnings("fn MAX_DATA() -> int: 1\nfn _read__HTTP_text_() -> int: 2\nfn main(): pass\n"),
        [
            "function names are camelCase: write `maxData`",
            "function names are camelCase: write `readHttpText`",
        ]
    );
}

#[test]
fn all_underscore_function_names_suggest_a_valid_identifier() {
    assert_eq!(
        warnings("fn ___(): pass\nfn main(): pass\n"),
        ["function names are camelCase: write `function`"]
    );
}

#[test]
fn camel_case_suggestions_avoid_keywords_and_digit_leading_names() {
    assert_eq!(
        warnings("fn _if(): pass\nfn _1(): pass\nfn main(): pass\n"),
        [
            "function names are camelCase: write `functionIf`",
            "function names are camelCase: write `function1`",
        ]
    );
    for name in ["_if", "_1", "_return", "_18446744073709551616", "read_text"] {
        let suggested = warnings(&format!("fn {name}(): pass\nfn main(): pass\n"));
        let fixed = suggested
            .first()
            .and_then(|message| message.strip_prefix("function names are camelCase: write `"))
            .and_then(|rest| rest.strip_suffix('`'))
            .unwrap_or_else(|| panic!("no suggestion for `{name}`: {suggested:?}"));
        let checked = format!("fn {fixed}(): pass\nfn main(): pass\n");
        let output = lsc_on(&checked, &["check", "--dev", "main.lsc"]);
        assert!(
            output.status.success(),
            "invalid suggestion `{fixed}` for `{name}`: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn snake_case_suggestions_avoid_keywords() {
    assert_eq!(
        warnings("fn main():\n  IF = 1\n  Null = 2\n"),
        [
            "variable names are snake_case: write `value_if`",
            "variable names are snake_case: write `value_null`",
        ]
    );
    assert!(warnings("fn main():\n  value_if = 1\n  value_null = 2\n").is_empty());
}

/// A constant follows the variable rule: the
/// log's second repro, `const DAY_MS = 86400000`, compiles with a warning.
#[test]
fn constants_warn_with_snake_case_spelling() {
    let source = "const DAY_MS = 86400000\nconst hour_ms = 3600000\nfn main():\n  print(DAY_MS + hour_ms)\n";
    assert_eq!(warnings(source), ["constant names are snake_case: write `day_ms`"]);
}

/// `x is S` on an interface value was always false before the 2026-11
/// release and now looks inside the value. No
/// warning names the change, as AGENTS.md has no warning phase: the
/// upgrade guide lists it (docs/upgrading/next/interface-downcasts.md).
/// So a direct test, a negated one, one in a generic function that a call
/// gives an interface type, through any number of calls, and a test for a
/// type parameter all compile with no warning.
#[test]
fn a_struct_test_on_an_interface_value_compiles_with_no_warning() {
    let direct = r#"
interface Named:
  name: str
struct Dog impl Named:
  name: str
struct Wrap:
  inner: Named
  fn dog(self) -> bool: self.inner is Dog
fn isDog<T>(x: T) -> bool: x is Dog
fn passOn<U>(x: U) -> bool: isDog(x)
fn main():
  n = Dog(name: "rex") as Named
  if n is Dog: print(n.name)
  print(passOn(n))
  print(isDog(3))
  w = Wrap(inner: Dog(name: "a") as Named)
  print(w.dog())
  if w.inner is not Dog: print("no")
"#;
    assert!(warnings(direct).is_empty(), "{:?}", warnings(direct));
    let generic_target = r#"
interface Shape:
  fn area(self) -> int
struct Box<T> impl Shape:
  value: T
  fn area(self) -> int: 1
fn isBoxOf<T>(s: Shape, witness: T) -> bool: s is Box<T>
fn main():
  s = Box(value: "text") as Shape
  print(isBoxOf(s, 1))
  print(isBoxOf(s, "x"))
"#;
    assert!(warnings(generic_target).is_empty(), "{:?}", warnings(generic_target));
    let mut chain = String::from("interface Named:\n  name: str\nstruct Dog impl Named:\n  name: str\n");
    chain.push_str("fn f12<T>(x: T) -> bool: x is Dog\n");
    for depth in (1..12).rev() {
        chain.push_str(&format!("fn f{depth}<T>(x: T) -> bool: f{}(x)\n", depth + 1));
    }
    chain.push_str("fn main():\n  print(f1(Dog(name: \"rex\") as Named))\n");
    assert!(warnings(&chain).is_empty(), "{:?}", warnings(&chain));
}

/// `lsc check` of a test that looks inside another
/// module's interface value passes with nothing on stderr, and names no
/// type by its linked name (`shapes::Sq`) anywhere.
#[test]
fn lsc_check_of_a_struct_test_on_another_modules_interface_passes_quietly() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m21-naming")
        .join(format!("{}-check-shown", std::process::id()));
    std::fs::create_dir_all(dir.join("shapes")).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "import shapes\n\nfn main[log]():\n  x = shapes.make()\n  if x is shapes.Sq: log(x.n)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("shapes/shapes.lsc"),
        "pub interface Named:\n  name: str\n\npub struct Sq impl Named:\n  name: str\n  n: int\n\npub fn make() -> Named: Sq(name: \"a\", n: 4) as Named\n",
    )
    .unwrap();
    let output = std::process::Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["check", "main.lsc"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
    assert!(!stderr.contains("::"), "{stderr}");
}

/// `s is Pipe<int>`, where `Pipe` holds a `Channel<T>`, is false for a `Pipe<int in 0..5>` inside
/// the interface value, so `s.ch.send(100)` never puts 100 on a `Channel<int in 0..5>`: the
/// marker keeps the range of an argument the struct holds exactly (`Env.downcastMarker`, the exact
/// downcast markers design), where the test was a compile error before. Both targets build it and
/// print the same output. A struct whose channel holds no type argument, and a test with no
/// channel, still build and run, on native and on node, with the same output.
#[test]
fn a_downcast_that_would_widen_a_channel_is_false_on_both_targets() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("m21-naming")
        .join(format!("{}-shared-channel", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lsc = |args: &[&str]| {
        std::process::Command::new(lsc_test_compiler::path()).current_dir(&dir).args(args).output().unwrap()
    };
    let stderr = |o: &std::process::Output| String::from_utf8_lossy(&o.stderr).into_owned();
    let has_node =
        std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    let shared = r#"interface Shape:
  fn area(self) -> int

struct Pipe<T> impl Shape:
  ch: Channel<T>
  fn area(self) -> int: 1

fn feed[task](s: Shape) -> int:
  if s is Pipe<int>:
    _ <= s.ch.send(100)
    return 1
  0

fn main[log, task]():
  small = Channel<int in 0..5>(capacity: 4)
  p: Pipe<int in 0..5> = Pipe(ch: small)
  sent <= feed(p as Shape)
  log(sent)
  wide = Channel<int>(capacity: 4)
  q: Pipe<int> = Pipe(ch: wide)
  took <= feed(q as Shape)
  log(took)
  if got <:= wide.receive():
    log(got)
"#;
    std::fs::write(dir.join("b7b.lsc"), shared).unwrap();
    let native = lsc(&["run", "--dev", "b7b.lsc"]);
    assert!(native.status.success(), "{}", stderr(&native));
    assert_eq!(String::from_utf8_lossy(&native.stdout), "0\n1\n100\n");
    let build = lsc(&["build", "--dev", "--target", "node", "--main", "b7b.lsc", "-o", "b7b.mjs"]);
    assert!(build.status.success(), "{}", stderr(&build));
    if has_node {
        let node = std::process::Command::new("node").current_dir(&dir).arg("b7b.mjs").output().unwrap();
        assert!(node.status.success(), "{}", stderr(&node));
        assert_eq!(String::from_utf8_lossy(&node.stdout), "0\n1\n100\n");
    }

    let fine = r#"interface Shape:
  fn area(self) -> int

struct IntPipe impl Shape:
  ch: Channel<int in 0..5>
  fn area(self) -> int: 1

struct Box<T> impl Shape:
  value: T
  fn area(self) -> int: 2

fn feed[task](s: Shape) -> int:
  if s is IntPipe:
    _ <= s.ch.send(4)
    return 1
  if s is Box<int>:
    return s.value
  0

fn main[log, task]():
  ch = Channel<int in 0..5>(capacity: 4)
  sent <= feed(IntPipe(ch: ch) as Shape)
  log(sent)
  b: Box<int in 0..200> = Box(value: 100)
  held <= feed(b as Shape)
  log(held)
  if got <:= ch.receive():
    log(got)
"#;
    std::fs::write(dir.join("fine.lsc"), fine).unwrap();
    let run = lsc(&["run", "--dev", "fine.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n100\n4\n");
    let build = lsc(&["build", "--dev", "--target", "node", "--main", "fine.lsc", "-o", "fine.mjs"]);
    assert!(build.status.success(), "{}", stderr(&build));
    if has_node {
        let node = std::process::Command::new("node").current_dir(&dir).arg("fine.mjs").output().unwrap();
        assert!(node.status.success(), "{}", stderr(&node));
        assert_eq!(String::from_utf8_lossy(&node.stdout), "1\n100\n4\n");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
