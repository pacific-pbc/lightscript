//! `mut` written in a declared name's type, as `fn deposit(account: mut
//! Account, n: int)`: a replay of lsc's fixes found 42
//! open-model programs stopped there, in a parameter or a struct field,
//! told that `mut` was a keyword used as a name, which no rule repairs.
//! The parser now says where `mut` goes (parser.lsc, `mutBeforeName`), and
//! `lsc fix`'s `mut-before-name` rule (compiler/lsc2/fix_mut_types.lsc)
//! moves it there. A return type's `mut` and `for mut x in xs:` have no
//! one right rewrite: each gets its own error, and `lsc fix` leaves them.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("mut-before-name-fix")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// `lsc check` on `source` fails with `message` on the error line.
fn refuses(name: &str, source: &str, message: &str) {
    let dir = workspace(name, source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(!check.status.success(), "{name}: {said}");
    assert!(said.contains(&format!("error: {message}")), "{name}: {said}");
    assert!(!said.contains("is a keyword, not a name"), "{name}: {said}");
}

/// `lsc fix` on `before` succeeds, reports `mut-before-name` at `places`
/// places and never `keyword-names`, writes `after`, and the program then
/// prints `printed`.
fn fixes(name: &str, before: &str, places: usize, after: &str, printed: &str) {
    let dir = workspace(name, before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{name}: {said}");
    let at = if places == 1 { "1 place".to_string() } else { format!("{places} places") };
    assert!(said.contains(&format!("mut-before-name at {at}")), "{name}: {said}");
    assert!(!said.contains("keyword-names"), "{name}: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
    let exe = dir.join("main");
    let build = lsc(&dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "{name}: build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert_eq!(text(&out.stdout), printed, "{name}: run: {}", text(&out.stderr));
}

/// `lsc fix` on `source` fails, names no rule of these, and leaves the
/// file as it was.
fn leaves(name: &str, source: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{name}: {said}");
    assert!(!said.contains("mut-before-name at"), "{name}: {said}");
    assert!(!said.contains("keyword-names"), "{name}: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
}

const DEPOSIT: &str = "struct Account:\n  balance: int\n\nfn deposit(account: mut Account, n: int in 0..1000):\n  now account.balance = account.balance.add(n, saturate)\n\nfn main[log]():\n  mut a = Account(balance: 1)\n  deposit(mut a, 5)\n  _ <= log.out(a.balance)\n";

#[test]
fn a_mut_in_a_parameters_type_says_where_mut_goes() {
    refuses("param-error", DEPOSIT, "`mut` goes before the parameter's name: write `mut account: Account`");
    refuses(
        "generic-error",
        "fn grow(xs: mut List<int>):\n  now xs.push(1)\n\nfn main():\n  mut xs: List<int> = []\n  grow(mut xs)\n",
        "`mut` goes before the parameter's name: write `mut xs: List<int>`",
    );
    refuses(
        "field-error",
        "struct Cart:\n  items: mut List<int>\n\nfn main():\n  pass\n",
        "`mut` goes before the field's name: write `mut items: List<int>`",
    );
}

#[test]
fn lsc_fix_moves_a_parameters_mut_before_its_name() {
    fixes(
        "param",
        DEPOSIT,
        1,
        "struct Account:\n  balance: int\n\nfn deposit(mut account: Account, n: int in 0..1000):\n  now account.balance = account.balance.add(n, saturate)\n\nfn main[log]():\n  mut a = Account(balance: 1)\n  deposit(mut a, 5)\n  _ <= log.out(a.balance)\n",
        "6\n",
    );
}

#[test]
fn lsc_fix_moves_each_of_two_parameters_mut() {
    fixes(
        "two-params",
        "struct Account:\n  balance: int\n\nfn transfer(src: mut Account, dst: mut Account, n: int in 0..1000):\n  now src.balance = src.balance.sub(n, saturate)\n  now dst.balance = dst.balance.add(n, saturate)\n\nfn main[log]():\n  mut a = Account(balance: 10)\n  mut b = Account(balance: 0)\n  transfer(mut a, mut b, 3)\n  _ <= log.out(a.balance)\n  _ <= log.out(b.balance)\n",
        2,
        "struct Account:\n  balance: int\n\nfn transfer(mut src: Account, mut dst: Account, n: int in 0..1000):\n  now src.balance = src.balance.sub(n, saturate)\n  now dst.balance = dst.balance.add(n, saturate)\n\nfn main[log]():\n  mut a = Account(balance: 10)\n  mut b = Account(balance: 0)\n  transfer(mut a, mut b, 3)\n  _ <= log.out(a.balance)\n  _ <= log.out(b.balance)\n",
        "7\n3\n",
    );
}

#[test]
fn lsc_fix_moves_a_generic_parameters_mut() {
    fixes(
        "generic",
        "fn grow(xs: mut List<int>):\n  now xs.push(1)\n\nfn main[log]():\n  mut xs: List<int> = []\n  grow(mut xs)\n  _ <= log.out(xs.length())\n",
        1,
        "fn grow(mut xs: List<int>):\n  now xs.push(1)\n\nfn main[log]():\n  mut xs: List<int> = []\n  grow(mut xs)\n  _ <= log.out(xs.length())\n",
        "1\n",
    );
}

#[test]
fn lsc_fix_moves_a_fields_and_a_locals_mut() {
    fixes(
        "field",
        "struct Cart:\n  items: mut List<int>\n\nfn main[log]():\n  c = Cart(items: [])\n  now c.items.push(4)\n  _ <= log.out(c.items.length())\n",
        1,
        "struct Cart:\n  mut items: List<int>\n\nfn main[log]():\n  c = Cart(items: [])\n  now c.items.push(4)\n  _ <= log.out(c.items.length())\n",
        "1\n",
    );
    // `let` keeps its place: `let xs: mut T` is `let mut xs: T`; a `mut`
    // written twice loses the one in the type.
    fixes(
        "locals",
        "fn main[log]():\n  let xs: mut List<int> = [1]\n  now xs.push(2)\n  now xs = [3]\n  mut ys: mut List<int> = []\n  now ys.push(1)\n  _ <= log.out(xs.length() + ys.length())\n",
        2,
        "fn main[log]():\n  let mut xs: List<int> = [1]\n  now xs.push(2)\n  now xs = [3]\n  mut ys: List<int> = []\n  now ys.push(1)\n  _ <= log.out(xs.length() + ys.length())\n",
        "2\n",
    );
}

/// A field named by a keyword, and a type on the line after its name: the
/// help promises `lsc fix`'s edit, so the rule makes it.
#[test]
fn lsc_fix_moves_a_keyword_fields_mut_and_one_on_the_next_line() {
    fixes(
        "keyword-field",
        "struct Job:\n  type: mut List<int>\n\nfn main[log]():\n  j = Job(type: [])\n  now j.type.push(1)\n  _ <= log.out(j.type.length())\n",
        1,
        "struct Job:\n  mut type: List<int>\n\nfn main[log]():\n  j = Job(type: [])\n  now j.type.push(1)\n  _ <= log.out(j.type.length())\n",
        "1\n",
    );
    fixes(
        "next-line",
        "fn grow(\n  xs:\n    mut List<int>\n):\n  now xs.push(1)\n\nfn main[log]():\n  mut xs: List<int> = []\n  grow(mut xs)\n  _ <= log.out(xs.length())\n",
        1,
        "fn grow(\n  mut xs:\n    List<int>\n):\n  now xs.push(1)\n\nfn main[log]():\n  mut xs: List<int> = []\n  grow(mut xs)\n  _ <= log.out(xs.length())\n",
        "1\n",
    );
}

#[test]
fn a_return_types_mut_and_a_for_variables_mut_keep_their_own_errors() {
    let returned = "fn fresh() -> mut List<int>:\n  [1]\n\nfn main[log]():\n  mut xs = fresh()\n  now xs.push(2)\n  _ <= log.out(xs.length())\n";
    refuses("return-error", returned, "a return type takes no `mut`: drop it");
    leaves("return", returned);
    let looped = "fn main[log]():\n  rows = [[1], [2, 3]]\n  for mut row in rows:\n    now row.push(0)\n    _ <= log.out(row.length())\n";
    refuses("for-error", looped, "a `for` variable takes no `mut`: write `for row in ...:`");
    leaves("for", looped);
}
