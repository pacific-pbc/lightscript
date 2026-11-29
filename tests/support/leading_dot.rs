//! Programs whose first error is or is not a leading-dot mistake
//! (docs/a2-diagnostics-log.md, "Codes"), for tests/a2_diagnostics_log.rs and
//! tests/compiler_lsc2_diag_log.rs. Each is a name, a program `main.lsc`
//! and the start of its first error's message.

/// The receiver-block types tests/errors/receiver-none.lsc uses.
const HTML: &str = "struct Node:\n  tag: str\n\nstruct Html:\n  depth: int\n\n  fn h1(self, text: str) -> Node:\n    Node(tag: text)\n\nfn div(body: (.Html) -> List<Node>) -> Node:\n  Node(tag: f'div ${body(Html(depth: 0)).length()}')\n\n";

/// A program of `HTML` with `main`.
fn html(main: &str) -> String {
    format!("{HTML}{main}")
}

/// The leading-dot mistakes: each logs `code: leading-dot`.
pub fn coded() -> Vec<(&'static str, String, &'static str)> {
    vec![
        (
            "item-no-receiver",
            html("fn main():\n  .h1(\"a\")\n"),
            "`.h1` needs a block whose function gives it a receiver",
        ),
        (
            "item-after-block",
            "struct Query:\n  city: str\n\n  fn collect(self, body: (str) -> str) -> List<str>:\n    [body(\"Ana\"), body(\"Cy\")]\n\nfn main():\n  q = Query(city: \"Paris\")\n  text = q.collect(): name => name.upper()\n  .join(\", \")\n  print(text)\n".to_string(),
            "`.join` needs a block whose function gives it a receiver",
        ),
        (
            "item-value",
            html("fn main():\n  n = div():\n    x = .h1(\"a\")\n    .h1(x.tag)\n  print(n.tag)\n"),
            "a `.` item is a statement of its block, never a value",
        ),
        (
            "item-value-group",
            "fn page(title: str) -> str:\n  title\n\nfn main[log]():\n  x = page~\n    .h1(\"x\")\n  print(x)\n".to_string(),
            "a `.` item is a statement of its block, never a value",
        ),
        (
            "item-value-call",
            "struct N:\n  v: int\n\n  fn take(self, x: int) -> int:\n    self.v.add(x, saturate)\n\nfn apply(body: () -> int) -> int:\n  x = .take(body())\n  1\n\nfn main[log]():\n  y = apply(): 2\n  _ <= log.out(y)\n".to_string(),
            "a `.` item is a statement of its block, never a value",
        ),
        (
            "no-such-case",
            "type Dependent = .destroy | .nullify\n\nfn main[log]():\n  d: Dependent = .destory\n  _ <= log.out(d.text())\n".to_string(),
            "`Dependent` has no case `.destory`",
        ),
        (
            "type-has-no-cases",
            "type Effect = .read | .write\n\nfn main[log]():\n  x: int = .read\n  _ <= log.out(x)\n".to_string(),
            "`.read` names a case, but `int` has no cases",
        ),
        (
            "no-type-with-cases",
            "type Effect = .read | .write\n\nfn main[log]():\n  e = .read\n  _ <= log.out(e.text())\n".to_string(),
            "`.read` names a case, but no type with cases is expected here",
        ),
        (
            "either-case",
            "type Effect = .read | .write\n\ntype Access = .read | .admin\n\ntype Either = Effect | Access\n\nfn main[log]():\n  a: Either = .read\n  _ <= log.out(a == Effect.read)\n".to_string(),
            "`.read` is a case of `Access` and `Effect`, so it could be either",
        ),
        (
            "case-or-accessor",
            "type Effect = .read | .write\n\nfn first<T>(a: T, b: T) -> T:\n  a\n\nfn main[log]():\n  e: Effect = .write\n  _ <= log.out(first(.read, e).text())\n".to_string(),
            "`.read` could be a case or an accessor here, and nothing says which",
        ),
        (
            "accessor-arity",
            "struct User:\n  age: int\n\nfn main[log]():\n  users = [User(age: 3), User(age: 1)]\n  _ <= log.out(users.sortedWith(.age).length())\n".to_string(),
            "`.age` is an accessor, a closure of one argument, but a closure of 2 is expected here",
        ),
        (
            "continued-case",
            "type Effect = .read | .write\n\nfn main[log]():\n  xs: List<Effect> = [\n    .read\n    .write\n  ]\n  _ <= log.out(xs.length())\n".to_string(),
            "`.write` reads a field of `.read`: a case has no fields",
        ),
        (
            "case-field",
            "type Effect = .read | .write\n\nfn main[log]():\n  xs: List<Effect> = [\n    Effect.read\n    .write\n  ]\n  _ <= log.out(xs.length())\n".to_string(),
            "`.write` reads a field of the case before it: a case has no fields",
        ),
        (
            "indented-dot",
            html("fn main():\n  n = div():\n    .h1(\"a\")\n      .h1(\"b\")\n  print(n.tag)\n"),
            "unexpected indent",
        ),
        (
            "dot-await",
            html("fn main():\n  n = div():\n    .await\n  print(n.tag)\n"),
            "`.await` needs a value before it, as in `f(x).await`",
        ),
        (
            "dot-then",
            html("fn main():\n  n = div():\n    .then\n  print(n.tag)\n"),
            "`.then` needs a value before it, as in `f(x).then`",
        ),
    ]
}

/// Errors that are no leading-dot mistake: each logs no code.
pub fn uncoded() -> Vec<(&'static str, String, &'static str)> {
    vec![
        (
            "unrelated",
            "fn main[log]():\n  s = \"abc\"\n  print(s.toUpperCase())\n  print(s)\n".to_string(),
            "unknown method `toUpperCase` for `str`",
        ),
        (
            "qualified-case",
            "type Effect = .read | .write\n\nfn main[log]():\n  _ <= log.out(Effect.reed.text())\n".to_string(),
            "`Effect` has no case `.reed`",
        ),
        (
            "indented-paren",
            "fn pair(n: int) -> (int, int):\n  x = n\n    (x, n)\n\nfn main[log]():\n  (a, b) = pair(1)\n  _ <= log.out(a.add(b, saturate))\n".to_string(),
            "unexpected indent",
        ),
    ]
}
