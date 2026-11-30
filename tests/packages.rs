//! P1a: `package.lsc` manifests, declared capabilities and grants.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("packages").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// `lsc pkg lock app`, which a build with dependencies needs first (P1b).
fn lock(dir: &Path) {
    let output = lsc(dir, &["pkg", "lock", "app"]);
    assert!(output.status.success(), "lsc pkg lock: {}", stderr(&output));
}

fn fails(name: &str, files: &[(&str, &str)], args: &[&str], message: &str) {
    let dir = workspace(name, files);
    let output = lsc(&dir, args);
    assert!(!output.status.success(), "{name}: expected an error, got:\n{}", stdout(&output));
    let err = stderr(&output);
    assert!(err.contains(message), "{name}: expected `{message}` in:\n{err}");
}

const APP_MANIFEST: &str = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, clock]
  deps: [
    Dep(name: \"greet\", path: \"../greet\", grant: [clock])
  ]
)
";

const APP: &str = "import greet

fn main[log, clock]():
  print(greet.twice(4))
  print(greet.stamp() >= 0)
";

const GREET_MANIFEST: &str = "Package(
  name: \"pacific/greet\"
  version: \"0.2.0\"
  capabilities: [clock]
)
";

const GREET: &str = "pub fn twice(n: int in 0..100) -> int: n * 2

pub fn stamp[clock]() -> int: clock.nowMs()
";

fn app(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = vec![
        ("app/package.lsc".into(), APP_MANIFEST.into()),
        ("app/main.lsc".into(), APP.into()),
        ("greet/package.lsc".into(), GREET_MANIFEST.into()),
        ("greet/greet.lsc".into(), GREET.into()),
    ];
    for (path, text) in files {
        all.retain(|(p, _)| p != path);
        all.push((path.to_string(), text.to_string()));
    }
    all
}

fn as_refs(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect()
}

#[test]
fn a_program_of_two_packages() {
    let files = app(&[]);
    let dir = workspace("two", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
}

/// `pub` between modules in a path
/// dependency: one of its modules using another's item that is not `pub`
/// is refused, and since `lsc fix` on the program writes none of the
/// dependency's files, the help names the dependency's own checkout.
#[test]
fn a_path_dependencys_use_of_its_own_unmarked_item_names_its_own_checkout() {
    let greet = format!("import count\n\n{GREET}\npub fn four() -> int: count.doubled(count.Count(n: 2))\n");
    let files = app(&[
        ("greet/greet.lsc", &greet),
        (
            "greet/count/count.lsc",
            "pub struct Count:\n  n: int in 0..100\n\nfn doubled(c: Count) -> int:\n  c.n * 2\n",
        ),
    ]);
    let dir = workspace("dependency-unmarked", &as_refs(&files));
    // The lock links the program, so it is the first to refuse.
    let output = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(!output.status.success(), "expected an error");
    let err = stderr(&output);
    assert!(err.contains("`doubled` in module `"), "{err}");
    assert!(err.contains("is not `pub`: another module can use only its `pub` items"), "{err}");
    assert!(err.contains("own checkout, and `lsc fix` there adds `pub(package)`"), "{err}");
    // `lsc fix` on the program leaves the dependency's file as it was.
    let _ = lsc(&dir, &["fix", "app"]);
    assert_eq!(
        std::fs::read_to_string(dir.join("greet/count/count.lsc")).unwrap(),
        "pub struct Count:\n  n: int in 0..100\n\nfn doubled(c: Count) -> int:\n  c.n * 2\n"
    );
}

/// A dependency's service field calls a function of another module of its
/// own package by method syntax. Since that function is not `pub`, it is
/// refused (`pub` between modules); the dependency is a
/// manifest path dependency, which `lsc fix` on the program does not
/// write, so the help names its own checkout and the file stays.
#[test]
fn a_service_field_uses_its_own_package() {
    let greet = format!(
        "import count

{GREET}
pub service Tally:
  let start: int = count.Count(n: 2).doubled()

  fn get() -> int:
    start
"
    );
    let files = app(&[
        ("greet/greet.lsc", &greet),
        ("greet/count/count.lsc", COUNT),
        ("app/package.lsc", &APP_MANIFEST.replace("[log, clock]", "[log, clock, task]")),
        (
            "app/main.lsc",
            &format!(
                "{}  t = greet.Tally()\n  n <= t.get()\n  print(n)\n",
                APP.replace("[log, clock]", "[log, clock, task]")
            ),
        ),
    ]);
    let dir = workspace("service-field", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(!output.status.success(), "expected an error");
    let err = stderr(&output);
    assert!(err.contains("`doubled` for `"), "{err}");
    assert!(err.contains("is not `pub`: another module can use only its `pub` items"), "{err}");
    assert!(err.contains("own checkout, and `lsc fix` there adds `pub(package)`"), "{err}");
    let _ = lsc(&dir, &["fix", "app"]);
    assert_eq!(std::fs::read_to_string(dir.join("greet/count/count.lsc")).unwrap(), COUNT);
    // Once the dependency's own fix declares it `pub`, the program runs.
    std::fs::write(dir.join("greet/count/count.lsc"), COUNT.replace("\nfn doubled", "\npub fn doubled"))
        .unwrap();
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n4\n");
}

/// A dependency module whose `doubled` is not `pub`, which another module
/// of its package uses.
const COUNT: &str = "pub struct Count:\n  n: int in 0..100\n\nfn doubled(c: Count) -> int:\n  c.n * 2\n";

#[test]
fn main_needs_the_capabilities_of_the_root_package() {
    // `main` asks for `clock`; a root manifest without it fails.
    let files = app(&[("app/package.lsc", &APP_MANIFEST.replace("[log, clock]", "[log]"))]);
    fails(
        "root-caps-missing",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "`pacific/app` uses `clock` in `main`, which its package.lsc does not declare: add `clock` to capabilities in app/package.lsc",
    );
}

#[test]
fn a_dependency_declares_exactly_what_its_functions_use() {
    let undeclared = app(&[
        ("app/package.lsc", APP_MANIFEST),
        ("greet/package.lsc", &GREET_MANIFEST.replace("[clock]", "[]")),
    ]);
    fails(
        "undeclared",
        &as_refs(&undeclared),
        &["check", "--dev", "app"],
        "greet/greet.lsc:3:5: error: `pacific/greet` uses `clock` in `stamp`, which its package.lsc does not declare: add `clock` to capabilities in greet/package.lsc",
    );
    let unused = app(&[
        ("app/package.lsc", &APP_MANIFEST.to_string().replace("grant: [clock]", "grant: [clock, net]")),
        ("greet/package.lsc", &GREET_MANIFEST.replace("[clock]", "[clock, net]")),
    ]);
    fails(
        "unused",
        &as_refs(&unused),
        &["check", "--dev", "app"],
        "`pacific/greet` declares `net`, which no function uses: remove `net` from capabilities in package.lsc, or use it",
    );
}

/// A private type's method can still be reached through a public function
/// that returns the value, so every function of a package counts.
#[test]
fn a_private_function_counts_too() {
    let files = app(&[(
        "greet/greet.lsc",
        &format!(
            "{GREET}\nstruct Hidden:\n  n: int\n\n  fn run[proc](self) -> int: 1\n\npub fn make() -> Hidden: Hidden(n: 1)\n"
        ),
    )]);
    fails(
        "private-escape",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "`pacific/greet` uses `proc` in `Hidden.run`, which its package.lsc does not declare: add `proc` to capabilities in greet/package.lsc",
    );
}

#[test]
fn a_grant_bounds_a_dependency() {
    let files = app(&[("app/package.lsc", &APP_MANIFEST.to_string().replace(", grant: [clock]", ""))]);
    fails(
        "no-grant",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "app/package.lsc: error: the dependency `greet` declares `clock`, which its grant does not allow: add `clock` to its grant in package.lsc, or remove the dependency",
    );
    // A package can grant only what it declares itself.
    let files = app(&[(
        "app/package.lsc",
        &APP_MANIFEST.to_string().replace("grant: [clock]", "grant: [fs, clock]"),
    )]);
    fails(
        "grant-beyond-own",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "app/package.lsc: error: the grant to `greet` allows `fs`, which `pacific/app` does not declare: remove `fs` from the grant, or declare it in capabilities",
    );
}

/// An `impl` method (M22) counts toward its package like any method.
#[test]
fn an_impl_method_counts_too() {
    let files = app(&[(
        "greet/greet.lsc",
        &format!(
            "{GREET}\npub interface Ticking:\n  fn tick[clock](self) -> int\n\nstruct Hidden impl Ticking:\n  n: int\n\n  fn tick[clock](self) -> int: clock.nowMs()\n\n  fn spawn[proc](self) -> int: 1\n\npub fn make() -> Ticking: Hidden(n: 1) as Ticking\n"
        ),
    )]);
    fails(
        "impl-method",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "`pacific/greet` uses `proc` in `Hidden.spawn`, which its package.lsc does not declare",
    );
}

// A carried package, `import lsc/<pkg>` with no `Dep`, has no manifest in
// the build (docs/reference.md, capabilities item 7.10): its own
// lib/<pkg>/package.lsc and any grant do nothing, and it holds only what
// its caller passes, which the program's package.lsc bounds, or in a
// script, `main`'s own list.

/// `main` of a program that calls the carried `lsc/testing.listenFree`.
fn listen_free_main(caps: &str) -> String {
    format!(
        "import lsc/testing

fn main[{caps}]() -> null | IoError:
  got <= testing.listenFree()
  (l, port) = got!
  let server = l
  now server.close()
  _ <= log.out(f'listening ${{port.number > 0}}')
  null
"
    )
}

/// A package.lsc with `capabilities: [{caps}]` and no deps.
fn bare_manifest(caps: &str) -> String {
    format!("Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [{caps}]\n)\n")
}

#[test]
fn a_carried_package_holds_only_what_the_program_holds() {
    // The program's package.lsc leaves out `listen`: the carried
    // lsc/testing can't get it, though its own package.lsc lists
    // `listen?` and nothing withholds it.
    let main = listen_free_main("log, listen, random");
    fails(
        "carried-undeclared",
        &[("app/package.lsc", &bare_manifest("log, random")), ("app/main.lsc", &main)],
        &["check", "--dev", "app"],
        "`pacific/app` uses `listen` in `main`, which its package.lsc does not declare: add `listen` to capabilities in app/package.lsc",
    );
    // A script, with no package.lsc: `main`'s own list is the bound.
    fails(
        "carried-script",
        &[("main.lsc", &listen_free_main("log, random"))],
        &["check", "--dev", "main.lsc"],
        "needs `listen`; `main` does not hold it",
    );
    // Declared, it runs, with no grant to lsc/testing anywhere.
    let dir = workspace(
        "carried-declared",
        &[("app/package.lsc", &bare_manifest("log, listen, random")), ("app/main.lsc", &main)],
    );
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "listening true\n");
}

/// An optional capability in carried code is held where its caller holds
/// it: no manifest withholds it (packages.lsc, `undeclaredOptional`, reads
/// only the build's manifests). lsc/svc's `start[proc?, clock?]` says
/// which of the two it lacks, `proc` first.
#[test]
fn a_carried_packages_optional_capability_is_what_its_caller_passes() {
    let main = |caps: &str| {
        format!(
            "import lsc/svc

fn main[{caps}]():
  r <= svc.start(svc.forUser(\"/nonexistent\", 1000), \"lsc.carried.test\", 1000)
  if r is OtherIoError: _ <= log.out(r.message) else: _ <= log.out(\"other\")
"
        )
    };
    let runs = |name: &str, caps: &str, said: &str| {
        let manifest = bare_manifest(caps);
        let program = main(caps);
        let want = format!("svc.start of lsc.carried.test: this program holds no {said}\n");
        let dir = workspace(name, &[("app/package.lsc", &manifest), ("app/main.lsc", &program)]);
        lock(&dir);
        let output = lsc(&dir, &["run", "--dev", "app"]);
        assert!(output.status.success(), "{name}: {}", stderr(&output));
        assert_eq!(stdout(&output), want, "{name}");
        // The same program as a script, with no package.lsc.
        let dir = workspace(&format!("{name}-script"), &[("main.lsc", &program)]);
        let output = lsc(&dir, &["run", "--dev", "main.lsc"]);
        assert!(output.status.success(), "{name} script: {}", stderr(&output));
        assert_eq!(stdout(&output), want, "{name} script");
    };
    // `proc` passed: it is held, so the missing one named is `clock`.
    runs("carried-optional-proc", "log, proc", "clock");
    // Neither passed: `proc` is the first missing.
    runs("carried-optional-none", "log", "proc");
}

/// Empty roots and lock origins.
#[test]
fn review_notes_on_empty_roots_and_lock_origins() {
    // A dependency whose root directory holds no code.
    let files = app(&[("app/main.lsc", "fn main[log, clock](): print(1)\n")]);
    let mut files: Vec<(String, String)> =
        files.into_iter().filter(|(p, _)| p != "greet/greet.lsc").collect();
    files.push(("greet/sub/s.lsc".into(), GREET.into()));
    fails(
        "empty-root",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "`pacific/greet` declares capabilities, but none of its code is in the build",
    );
    // The lock's directory for a package must match the manifest's.
    let files = app(&[]);
    let dir = workspace("origin", &as_refs(&files));
    lock(&dir);
    std::fs::rename(dir.join("greet"), dir.join("greet2")).unwrap();
    std::fs::write(dir.join("app/package.lsc"), APP_MANIFEST.replace("../greet", "../greet2")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(
        stderr(&output)
            .contains("`pacific/greet` is now in `../greet2`, but app/package.lock records `../greet`"),
        "{}",
        stderr(&output)
    );
    // A hand-edited lock with an unknown capability name.
    lock(&dir);
    let text = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    std::fs::write(dir.join("app/package.lock"), text.replace("caps   clock", "caps   clock rootkit"))
        .unwrap();
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(stderr(&output).contains("unknown capability `rootkit`"), "{}", stderr(&output));
}

/// package.lock preserves a dependency's manifest spelling only when, resolved under the root
/// package's real directory, it reaches the directory the loader read; otherwise it uses the
/// real-path fallback (a sweep, Nov 16). Scratch packages named `../../main/lib/wasm`, where `main`
/// was a link to `lightscript`; the lock said `../../lightscript/lib/wasm`, so every copy to a
/// build host, where `main` is a folder, failed with "`lsc/wasm` is now in `../../main/lib/wasm`,
/// but package.lock records `../../lightscript/lib/wasm`" until it was locked again there.
#[cfg(unix)]
#[test]
fn the_lock_records_a_path_through_a_link_as_written() {
    let files = app(&[("app/package.lsc", &APP_MANIFEST.replace("../greet", "../main/greet"))]);
    let files: Vec<(String, String)> =
        files.into_iter().map(|(p, t)| (p.replace("greet/", "checkout/greet/"), t)).collect();
    let dir = workspace("lock-through-link", &as_refs(&files));
    std::os::unix::fs::symlink("checkout", dir.join("main")).unwrap();
    lock(&dir);
    let text = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    assert!(text.contains("pacific/greet path ../main/greet\n"), "{text}");
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // A lock an older lsc wrote, through the link, fails once and names
    // the fix.
    std::fs::write(dir.join("app/package.lock"), text.replace("../main/greet", "../checkout/greet")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(
        stderr(&output).contains(
            "`pacific/greet` is now in `../main/greet`, but app/package.lock records `../checkout/greet`: run `lsc pkg lock app` and review the diff"
        ),
        "{}",
        stderr(&output)
    );
    lock(&dir);
    // The same packages where `main` is a folder, as rsync copies them.
    std::fs::remove_file(dir.join("main")).unwrap();
    std::fs::rename(dir.join("checkout"), dir.join("main")).unwrap();
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

/// The candidate spelling is independent of the working folder; the
/// recorded origin can differ when a root-path link changes the dependency
/// that is loaded (`a_link_to_the_root_never_lets_one_lock_name_two_folders`).
/// Here, with no such link, a dependency path that leaves a folder and
/// comes back into it by name gives one lock:
/// `proj/app` names `../../proj/greet`, locked from `proj` and checked from
/// above it, then the other way round.
#[test]
fn the_lock_is_the_same_from_any_working_folder() {
    let files = app(&[("app/package.lsc", &APP_MANIFEST.replace("../greet", "../../proj/greet"))]);
    let files: Vec<(String, String)> = files.into_iter().map(|(p, t)| (format!("proj/{p}"), t)).collect();
    let dir = workspace("lock-any-folder", &as_refs(&files));
    let proj = dir.join("proj");
    lock(&proj);
    let text = std::fs::read_to_string(proj.join("app/package.lock")).unwrap();
    assert!(text.contains("pacific/greet path ../../proj/greet\n"), "{text}");
    let output = lsc(&dir, &["check", "--dev", "proj/app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let output = lsc(&dir, &["pkg", "lock", "proj/app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(std::fs::read_to_string(proj.join("app/package.lock")).unwrap(), text);
    let output = lsc(&proj, &["check", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
}

/// A link in the root package's own path never lets one lock spelling name
/// two dependency folders. `app` is a link to
/// `checkout/app`, whose manifest names `../greet`; from `checkout/app` that
/// is `checkout/greet`, but read from above the link it is the top `greet`,
/// a package of the same name and capabilities with other code. Each lock
/// holds only where it was written, and fails, naming the fix, elsewhere.
#[cfg(unix)]
#[test]
fn a_link_to_the_root_never_lets_one_lock_name_two_folders() {
    let other = GREET.replace("n * 2", "n * 3");
    let files: Vec<(String, String)> = app(&[])
        .into_iter()
        .map(|(p, t)| (format!("checkout/{p}"), t))
        .chain([
            ("greet/package.lsc".to_string(), GREET_MANIFEST.to_string()),
            ("greet/greet.lsc".to_string(), other),
        ])
        .collect();
    let dir = workspace("lock-root-link", &as_refs(&files));
    std::os::unix::fs::symlink("checkout/app", dir.join("app")).unwrap();
    let real_app = dir.join("checkout/app");
    // Locked where `app` is a folder: `../greet` is `checkout/greet`.
    let output = lsc(&real_app, &["pkg", "lock", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = std::fs::read_to_string(real_app.join("package.lock")).unwrap();
    assert!(text.contains("pacific/greet path ../greet\n"), "{text}");
    let output = lsc(&real_app, &["run", "--dev", "."]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
    // From above the link, the loader reads the top `greet`: the lock fails.
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stderr(&output).contains("`pacific/greet` is now in `../../greet`, but app/package.lock records `../greet`: run `lsc pkg lock app`"),
        "{}",
        stderr(&output)
    );
    // Locked from above the link, it records the real path, and fails from
    // `checkout/app`.
    lock(&dir);
    let text = std::fs::read_to_string(real_app.join("package.lock")).unwrap();
    assert!(text.contains("pacific/greet path ../../greet\n"), "{text}");
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "12\ntrue\n");
    let output = lsc(&real_app, &["run", "--dev", "."]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(stderr(&output).contains("`pacific/greet` is now in `../greet`, but "), "{}", stderr(&output));
}

/// Where the spelling's check reaches a real path with bytes that are not
/// UTF-8 (U+FFFD to lsc2), the lock, its check and the build all stand
/// aside, and the lock already there stays. The
/// folders the loader reads are clean: only `checkout/greet`, which the
/// spelling `../greet` names from `app`'s real folder, leads to one.
#[cfg(target_os = "linux")]
#[test]
fn an_unclear_path_in_the_spelling_check_stands_aside_everywhere() {
    use std::os::unix::ffi::OsStrExt;
    let files: Vec<(String, String)> = app(&[])
        .into_iter()
        .map(|(p, t)| if p.starts_with("app/") { (format!("checkout/{p}"), t) } else { (p, t) })
        .collect();
    let dir = workspace("lock-unclear-probe", &as_refs(&files));
    std::os::unix::fs::symlink("checkout/app", dir.join("app")).unwrap();
    // No `checkout/greet` yet: the spelling reaches nothing, so the lock
    // takes the real path.
    lock(&dir);
    let lock_file = dir.join("checkout/app/package.lock");
    let text = std::fs::read_to_string(&lock_file).unwrap();
    assert!(text.contains("pacific/greet path ../../greet\n"), "{text}");
    let unclear = dir.join(std::ffi::OsStr::from_bytes(b"other-\xff"));
    std::fs::create_dir_all(&unclear).unwrap();
    std::os::unix::fs::symlink(&unclear, dir.join("checkout/greet")).unwrap();
    let aside = |output: &Output| {
        assert!(!output.status.success(), "{}", stdout(output));
        let all = format!("{}{}", stdout(output), stderr(output));
        assert!(all.contains("a file name with U+FFFD"), "{all}");
    };
    aside(&lsc(&dir, &["pkg", "lock", "app"]));
    assert_eq!(std::fs::read_to_string(&lock_file).unwrap(), text);
    aside(&lsc(&dir, &["pkg", "lock", "--check", "app"]));
    aside(&lsc(&dir, &["run", "--dev", "app"]));
    assert_eq!(std::fs::read_to_string(&lock_file).unwrap(), text);
}

/// package.lock cannot round-trip a path containing a space or newline or ending in a carriage return;
/// internal carriage returns are preserved. A spelling like that is never recorded: the real path stands in
/// where the lock can hold it. When the real path cannot round-trip, locking fails and preserves the
/// existing lock; a path containing only an internal carriage return remains supported.
#[cfg(unix)]
#[test]
fn a_path_the_lock_cannot_hold_is_never_written() {
    // `greet` is in `checkout/greet`; the app names it `../<name>`, first a
    // link to that folder, then the folder itself, renamed.
    for (round, name, escaped, holds) in [
        ("space", "my greet", "my greet", false),
        ("newline", "my\ngreet", "my\\ngreet", false),
        ("trailing-cr", "greet\r", "greet\\r", false),
        ("inner-cr", "my\rgreet", "my\\rgreet", true),
    ] {
        let manifest = APP_MANIFEST.replace("../greet", &format!("../{escaped}"));
        let files = app(&[("app/package.lsc", &manifest)]);
        let files: Vec<(String, String)> =
            files.into_iter().map(|(p, t)| (p.replace("greet/", "checkout/greet/"), t)).collect();
        let dir = workspace(&format!("lock-unholdable-{round}"), &as_refs(&files));
        std::os::unix::fs::symlink("checkout/greet", dir.join(name)).unwrap();
        lock(&dir);
        let text = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
        let recorded = if holds { format!("../{name}") } else { "../checkout/greet".to_string() };
        assert!(text.contains(&format!("pacific/greet path {recorded}\n")), "{round}: {text:?}");
        let runs = |dir: &Path| {
            let output = lsc(dir, &["pkg", "lock", "--check", "app"]);
            assert!(output.status.success(), "{round}: {}", stderr(&output));
            let output = lsc(dir, &["run", "--dev", "app"]);
            assert!(output.status.success(), "{round}: {}", stderr(&output));
            assert_eq!(stdout(&output), "8\ntrue\n", "{round}");
        };
        runs(&dir);
        // A folder of that name.
        std::fs::remove_file(dir.join(name)).unwrap();
        std::fs::rename(dir.join("checkout/greet"), dir.join(name)).unwrap();
        let output = lsc(&dir, &["pkg", "lock", "app"]);
        if holds {
            assert!(output.status.success(), "{round}: {}", stderr(&output));
            assert_eq!(std::fs::read_to_string(dir.join("app/package.lock")).unwrap(), text, "{round}");
            runs(&dir);
        } else {
            assert!(!output.status.success(), "{round}: {}", stdout(&output));
            assert!(
                stderr(&output).contains("package.lock cannot record `pacific/greet` in `../"),
                "{round}: {}",
                stderr(&output)
            );
            assert_eq!(std::fs::read_to_string(dir.join("app/package.lock")).unwrap(), text, "{round}");
        }
    }
    // Re-entering by name through such a folder: the real path holds.
    for (round, folder, escaped) in [("space", "my deps", "my deps"), ("newline", "my\ndeps", "my\\ndeps")] {
        let files =
            app(&[("app/package.lsc", &APP_MANIFEST.replace("../greet", &format!("../../{escaped}/greet")))]);
        let files: Vec<(String, String)> =
            files.into_iter().map(|(p, t)| (format!("{folder}/{p}"), t)).collect();
        let dir = workspace(&format!("lock-unholdable-reentry-{round}"), &as_refs(&files));
        let proj = dir.join(folder);
        lock(&proj);
        let text = std::fs::read_to_string(proj.join("app/package.lock")).unwrap();
        assert!(text.contains("pacific/greet path ../greet\n"), "{round}: {text}");
        let output = lsc(&proj, &["run", "--dev", "app"]);
        assert!(output.status.success(), "{round}: {}", stderr(&output));
    }
}

/// A kept executable serves a program of path packages only while the
/// lock's check passes again: a link that changes the computed origin, or
/// makes the spelling check stand aside, reaches a warm build as it does a
/// cold one. `app` is a link to `checkout/app`, and
/// there is no `checkout/greet` at first, so the lock records `../../greet`.
#[cfg(target_os = "linux")]
#[test]
fn a_warm_build_checks_the_path_origin_again() {
    use std::os::unix::ffi::OsStrExt;
    for probe in ["moved", "unclear"] {
        let files: Vec<(String, String)> = app(&[])
            .into_iter()
            .map(|(p, t)| if p.starts_with("app/") { (format!("checkout/{p}"), t) } else { (p, t) })
            .collect();
        let dir = workspace(&format!("lock-warm-{probe}"), &as_refs(&files));
        std::os::unix::fs::symlink("checkout/app", dir.join("app")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        lock(&dir);
        let text = std::fs::read_to_string(dir.join("checkout/app/package.lock")).unwrap();
        assert!(text.contains("pacific/greet path ../../greet\n"), "{probe}: {text}");
        let built = cached(&dir, &["build", "--dev", "app", "-o", "out/app"]);
        assert!(built.status.success(), "{probe}: {}", stderr(&built));
        let again = cached(&dir, &["build", "--dev", "app", "-o", "out/app"]);
        assert!(stderr(&again).contains("lsc build: cache hit\n"), "{probe}: no hit:\n{}", stderr(&again));
        if probe == "moved" {
            // `../greet` from `checkout/app` now reaches the folder read.
            std::os::unix::fs::symlink("../greet", dir.join("checkout/greet")).unwrap();
        } else {
            let unclear = dir.join(std::ffi::OsStr::from_bytes(b"other-\xff"));
            std::fs::create_dir_all(&unclear).unwrap();
            std::os::unix::fs::symlink(&unclear, dir.join("checkout/greet")).unwrap();
        }
        let want = if probe == "moved" {
            "`pacific/greet` is now in `../greet`, but app/package.lock records `../../greet`"
        } else {
            "a file name with U+FFFD"
        };
        for (how, output) in [
            ("warm", cached(&dir, &["build", "--dev", "app", "-o", "out/app"])),
            ("cold", lsc(&dir, &["build", "--dev", "app", "-o", "out/app"])),
        ] {
            assert!(!output.status.success(), "{probe} {how}: {}", stderr(&output));
            let all = format!("{}{}", stdout(&output), stderr(&output));
            assert!(all.contains(want), "{probe} {how}: {all}");
        }
    }
}

/// A package's tests in its own `tests/` folder, with `path: ".."`, lock and
/// run from the package's root. Before, `tests/..` became the
/// empty path, and lsc found no module `greet`: "`import greet` names no module".
#[test]
fn a_tests_package_depends_on_the_package_around_it() {
    let dir = workspace(
        "tests-of-root",
        &[
            ("package.lsc", "Package(name: \"pacific/greet\", version: \"0.2.0\")\n"),
            ("greet.lsc", "pub fn twice(n: int in 0..100) -> int: n * 2\n"),
            (
                "tests/package.lsc",
                "Package(name: \"pacific/greettests\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"greet\", path: \"..\")])\n",
            ),
            ("tests/main.lsc", "import greet\n\nfn main[log]():\n  print(greet.twice(4))\n"),
        ],
    );
    for (from, arg) in [
        (dir.clone(), "tests"),
        (dir.join("tests"), "."),
        (dir.parent().unwrap().to_path_buf(), "tests-of-root/tests"),
    ] {
        let output = lsc(&from, &["pkg", "lock", arg]);
        assert!(output.status.success(), "lock {arg}: {}", stderr(&output));
        let lock = std::fs::read_to_string(dir.join("tests/package.lock")).unwrap();
        assert!(lock.contains("pacific/greet path ..\n"), "lock {arg}: {lock}");
        let output = lsc(&from, &["run", "--dev", arg]);
        assert!(output.status.success(), "run {arg}: {}", stderr(&output));
        assert_eq!(stdout(&output), "8\n", "run {arg}");
        let output = lsc(&from, &["pkg", "lock", "--check", arg]);
        assert!(output.status.success(), "lock --check {arg}: {}", stderr(&output));
    }
}

/// The probes of Sep 28 2026.
#[test]
fn a_pure_package_cannot_grant_what_it_lacks() {
    // Probe e/: the root grants bb nothing; bb declares nothing and grants cc `fs`.
    let files = [
        (
            "a/package.lsc",
            "Package(name: \"pacific/aa\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"b\", path: \"../b\")])\n",
        ),
        ("a/main.lsc", "import b\n\nfn main[log](): print(b.go())\n"),
        (
            "b/package.lsc",
            "Package(name: \"pacific/bb\", version: \"0.1.0\", deps: [Dep(name: \"c\", path: \"../c\", grant: [fs])])\n",
        ),
        ("b/b.lsc", "pub fn go() -> int: 7\n"),
        ("c/package.lsc", "Package(name: \"pacific/cc\", version: \"0.1.0\", capabilities: [fs])\n"),
        ("c/c.lsc", "pub fn peek[fs]() -> int: 1\n"),
    ];
    fails(
        "pure-chain",
        &files,
        &["check", "--dev", "a"],
        "b/package.lsc: error: the grant to `c` allows `fs`, which `pacific/bb` does not declare",
    );
}

#[test]
fn two_directories_cannot_share_a_package_name() {
    // Probe f/: two sibling dependencies both named pacific/one.
    let files = [
        (
            "app/package.lsc",
            "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"one\", path: \"../one\"), Dep(name: \"two\", path: \"../two\")])\n",
        ),
        ("app/main.lsc", "import one\nimport two\n\nfn main[log]():\n  print(one.n())\n  print(two.n())\n"),
        ("one/package.lsc", "Package(name: \"pacific/one\", version: \"0.1.0\")\n"),
        ("one/o.lsc", "pub fn n() -> int: 1\n"),
        ("two/package.lsc", "Package(name: \"pacific/one\", version: \"0.1.0\")\n"),
        ("two/t.lsc", "pub fn n() -> int: 2\n"),
    ];
    fails(
        "same-name",
        &files,
        &["check", "--dev", "app"],
        "two packages are named `pacific/one`, in `one` and `two`: rename one in its package.lsc",
    );
}

#[test]
fn packages_cannot_depend_on_each_other_in_a_cycle() {
    let files = [
        (
            "a/package.lsc",
            "Package(name: \"pacific/aa\", version: \"0.1.0\", capabilities: [log], deps: [Dep(name: \"b\", path: \"../b\")])\n",
        ),
        ("a/main.lsc", "import b\n\nfn main[log](): print(b.go())\n"),
        (
            "b/package.lsc",
            "Package(name: \"pacific/bb\", version: \"0.1.0\", deps: [Dep(name: \"c\", path: \"../c\")])\n",
        ),
        ("b/b.lsc", "pub fn go() -> int: 7\n"),
        (
            "c/package.lsc",
            "Package(name: \"pacific/cc\", version: \"0.1.0\", deps: [Dep(name: \"b\", path: \"../b\")])\n",
        ),
        ("c/c.lsc", "pub fn one() -> int: 1\n"),
    ];
    fails(
        "cycle",
        &files,
        &["check", "--dev", "a"],
        "packages depend on each other in a cycle, `pacific/bb` -> `pacific/cc` -> `pacific/bb`",
    );
}

#[test]
fn a_dependency_of_a_dependency_is_its_own() {
    // `greet` depends on `util`; `app` does not, so `app` cannot import it.
    let files = app(&[
        ("app/package.lsc", APP_MANIFEST),
        ("app/main.lsc", "import greet\nimport util\n\nfn main[log](): print(util.one())\n"),
        (
            "greet/package.lsc",
            "Package(name: \"pacific/greet\", version: \"0.2.0\", capabilities: [clock], deps: [Dep(name: \"util\", path: \"../util\")])\n",
        ),
        ("util/package.lsc", "Package(name: \"pacific/util\", version: \"1.0.0\")\n"),
        ("util/u.lsc", "pub fn one() -> int: 1\n"),
    ]);
    fails(
        "dep-of-dep",
        &as_refs(&files),
        &["check", "--dev", "app"],
        "`import util` names no module: add the directory, or a dependency named `util`",
    );
    // Through `greet`, it works.
    let files = app(&[
        ("app/package.lsc", APP_MANIFEST),
        (
            "greet/package.lsc",
            "Package(name: \"pacific/greet\", version: \"0.2.0\", capabilities: [clock], deps: [Dep(name: \"util\", path: \"../util\")])\n",
        ),
        ("greet/greet.lsc", &format!("import util\n\n{}", GREET.replace("n * 2", "n * 2 + util.one() - 1"))),
        ("util/package.lsc", "Package(name: \"pacific/util\", version: \"1.0.0\")\n"),
        ("util/u.lsc", "pub fn one() -> int in 1..1: 1\n"),
    ]);
    let dir = workspace("dep-of-dep-ok", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
}

#[test]
fn messages_name_items_by_their_import_path() {
    let files = app(&[
        ("app/package.lsc", APP_MANIFEST),
        ("app/main.lsc", "import greet\n\nfn main[log, clock]():\n  x: bool = greet.box()\n  print(1)\n"),
        (
            "greet/greet.lsc",
            &format!("{GREET}\npub struct Box:\n  n: int\n\npub fn box() -> Box: Box(n: 1)\n"),
        ),
    ]);
    let dir = workspace("shown", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["check", "--dev", "app"]);
    let err = stderr(&output);
    assert!(err.contains("greet.Box"), "{err}");
    assert!(!err.contains("pacific/greet::"), "{err}");
}

#[test]
fn manifest_errors() {
    fails(
        "narrowing",
        &as_refs(&app(&[(
            "app/package.lsc",
            &APP_MANIFEST.replace("grant: [clock]", "grant: [fs.under(\"./cache\")]"),
        )])),
        &["check", "--dev", "app"],
        "`fs.under(...)` narrows a value, which a manifest cannot check yet",
    );
    fails(
        "no-dep-manifest",
        &as_refs(
            &app(&[("greet/package.lsc", "")])
                .into_iter()
                .filter(|(p, _)| p != "greet/package.lsc")
                .collect::<Vec<_>>(),
        ),
        &["check", "--dev", "app"],
        "`../greet` has no package.lsc: a path dependency is a package, with its own manifest",
    );
    fails(
        "dep-flag",
        &as_refs(&app(&[])),
        &["check", "--dev", "app", "--dep", "greet=greet"],
        "`--dep` and package.lsc do not mix: list the dependency in package.lsc",
    );
    fails(
        "bad-field",
        &as_refs(&app(&[(
            "app/package.lsc",
            "Package(name: \"pacific/app\", version: \"0.1.0\", colour: \"red\")\n",
        )])),
        &["check", "--dev", "app"],
        "app/package.lsc:1:48: error: `colour` is not a field of `Package`",
    );
    fails(
        "self-cycle",
        &as_refs(&app(&[(
            "greet/package.lsc",
            "Package(name: \"pacific/greet\", version: \"0.2.0\", capabilities: [clock], deps: [Dep(name: \"app\", path: \"../app\")])\n",
        )])),
        &["check", "--dev", "app"],
        "`pacific/app` would depend on itself through this dependency: remove the cycle",
    );
}

/// P1b: `package.lock` records each dependency and its capabilities, and a
/// build fails when they change until the lock is written again.
#[test]
fn the_lock_file_gates_a_change_of_capabilities() {
    let files = app(&[]);
    let dir = workspace("lock", &as_refs(&files));
    // No lock yet.
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(
        stderr(&output).contains(
            "app/package.lock does not exist: run `lsc pkg lock app` and review the diff, then commit it"
        ),
        "{}",
        stderr(&output)
    );
    lock(&dir);
    let text = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    assert!(
        text.starts_with(
            "# package.lock: written by lsc pkg; do not edit\n\npacific/greet path ../greet\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n"
        ),
        "{text}"
    );
    assert!(text.ends_with("\n  caps   clock\n"), "{text}");
    assert!(lsc(&dir, &["run", "--dev", "app"]).status.success());
    assert!(lsc(&dir, &["pkg", "lock", "--check", "app"]).status.success());
    // `greet` widens: the grant allows it, but the lock stops the build.
    std::fs::write(
        dir.join("app/package.lsc"),
        APP_MANIFEST
            .replace("grant: [clock]", "grant: [clock, random]")
            .replace("[log, clock]", "[log, clock, random]"),
    )
    .unwrap();
    std::fs::write(
        dir.join("app/main.lsc"),
        APP.replace("[log, clock]", "[log, clock, random]") + "  r <= greet.roll()\n  print(r is int)\n",
    )
    .unwrap();
    std::fs::write(dir.join("greet/package.lsc"), GREET_MANIFEST.replace("[clock]", "[clock, random]"))
        .unwrap();
    let roll =
        |hi: u32| format!("{GREET}\npub fn roll[random]() -> int | IoError: random.int(1, {hi}).await\n");
    std::fs::write(dir.join("greet/greet.lsc"), roll(6)).unwrap();
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(
        stderr(&output).contains(
            "`pacific/greet` declares clock random, but app/package.lock records clock: run `lsc pkg lock app` and review the diff"
        ),
        "{}",
        stderr(&output)
    );
    // An edit that changes no capability leaves the lock as it is: a path
    // dependency's tree is recorded as zeros, so
    // `--check` walks its files (for a link or a skipped folder) but
    // compares no hash of them, and a build never did.
    lock(&dir);
    let locked = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    std::fs::write(dir.join("greet/greet.lsc"), roll(5)).unwrap();
    assert!(lsc(&dir, &["check", "--dev", "app"]).status.success());
    let output = lsc(&dir, &["pkg", "lock", "--check", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    lock(&dir);
    assert_eq!(std::fs::read_to_string(dir.join("app/package.lock")).unwrap(), locked);
}

/// A folder with its own package.lsc is another package, which a path
/// dependency's lock entry doesn't cover (and since the lock stopped hashing path dependencies no
/// lock compares a path dependency's files at all), so the loader refuses
/// that folder as one of its modules.
#[test]
fn a_path_dependency_module_cannot_be_a_nested_package() {
    let greet = "import fmt\n\npub fn twice(n: int in 0..100) -> int: fmt.double(n)\n\npub fn stamp[clock]() -> int: clock.nowMs()\n";
    let fmt = "pub fn double(n: int in 0..100) -> int: n * 2\n";
    let files = app(&[("greet/greet.lsc", greet), ("greet/fmt/fmt.lsc", fmt)]);
    let dir = workspace("nested-module", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
    std::fs::write(dir.join("greet/fmt/package.lsc"), "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n")
        .unwrap();
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(
        stderr(&output).contains("has its own package.lsc, so it is a separate package"),
        "{}",
        stderr(&output)
    );
    // The message names the remedy that
    // a_nested_package_declared_as_a_dependency_is_imported runs.
    assert!(
        stderr(&output).contains("move it under `deps/` and make it a dependency in package.lsc"),
        "{}",
        stderr(&output)
    );
    // The root package is not hashed into any lock: its own folders may
    // hold a manifest, as lib/ does for `--dep lsc=lib`.
    let root = workspace(
        "nested-module-root",
        &[
            ("app/package.lsc", "Package(name: \"pacific/app\", version: \"0.1.0\", capabilities: [log])\n"),
            ("app/main.lsc", "import fmt\n\nfn main[log]():\n  print(fmt.double(4))\n"),
            ("app/fmt/fmt.lsc", fmt),
            ("app/fmt/package.lsc", "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n"),
        ],
    );
    lock(&root);
    let output = lsc(&root, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\n");
}

/// A linked `.lsc` file in a path dependency is refused at `check` and `run` time, after the lock:
/// the lock's tree is not read again, so only the loader stops it.
#[test]
fn a_linked_source_in_a_path_dependency_is_refused() {
    let files = app(&[("far/x.lsc", "pub fn g() -> int: 2\n")]);
    let dir = workspace("linked-dependency-source", &as_refs(&files));
    lock(&dir);
    std::os::unix::fs::symlink("../far/x.lsc", dir.join("greet/x.lsc")).unwrap();
    for command in ["check", "run"] {
        let output = lsc(&dir, &[command, "--dev", "app"]);
        assert!(!output.status.success(), "{command}: {}", stdout(&output));
        let err = stderr(&output);
        assert!(
            err.contains(
                "`greet/x.lsc` is a symbolic link to `../far/x.lsc`, and lsc reads only a package's own files: put the file itself in the package"
            ),
            "{command}: {err}"
        );
    }
}

/// The loader does not follow a linked folder in a path dependency: the
/// lock's tree walk refuses a link, so the loader refuses one on a module's
/// path too, with or without a package.lsc behind it.
#[test]
fn a_path_dependency_module_through_a_linked_folder_is_refused() {
    let greet = "import fmt\n\npub fn twice(n: int in 0..100) -> int: fmt.double(n)\n\npub fn stamp[clock]() -> int: clock.nowMs()\n";
    let fmt = "pub fn double(n: int in 0..100) -> int: n * 2\n";
    let files = app(&[("greet/greet.lsc", greet), ("greet/fmt/fmt.lsc", fmt)]);
    let dir = workspace("linked-module", &as_refs(&files));
    lock(&dir);
    std::fs::rename(dir.join("greet/fmt"), dir.join("fmt")).unwrap();
    std::os::unix::fs::symlink("../fmt", dir.join("greet/fmt")).unwrap();
    for manifest in [false, true] {
        if manifest {
            std::fs::write(
                dir.join("fmt/package.lsc"),
                "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n",
            )
            .unwrap();
        }
        let output = lsc(&dir, &["run", "--dev", "app"]);
        assert!(!output.status.success(), "manifest {manifest}: {}", stdout(&output));
        let err = stderr(&output);
        assert!(err.contains("greet/fmt` is a symbolic link"), "manifest {manifest}: {err}");
        let output = lsc(&dir, &["pkg", "lock", "--check", "app"]);
        assert!(stderr(&output).contains("is a symbolic link"), "manifest {manifest}: {}", stderr(&output));
    }
}

/// Many imports of modules in one path dependency's folders load as one
/// import does: the per-folder check result is reused, not re-read.
#[test]
fn a_path_dependency_with_many_modules_in_one_folder_loads() {
    let greet = "import fmt/a\nimport fmt/b\nimport fmt/c\n\npub fn twice(n: int in 0..100) -> int: a.one(n) + b.one(n) + c.one(n) - n\n\npub fn stamp[clock]() -> int: clock.nowMs()\n";
    let one = "import fmt\n\npub fn one(n: int in 0..100) -> int in 0..100: fmt.same(n)\n";
    let files = app(&[
        ("greet/greet.lsc", greet),
        ("greet/fmt/fmt.lsc", "pub fn same(n: int in 0..100) -> int in 0..100: n\n"),
        ("greet/fmt/a/a.lsc", one),
        ("greet/fmt/b/b.lsc", one),
        ("greet/fmt/c/c.lsc", one),
    ]);
    let dir = workspace("many-modules", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
    // A package.lsc added later is still refused, on every route to it.
    std::fs::write(dir.join("greet/fmt/package.lsc"), "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n")
        .unwrap();
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(stderr(&output).contains("greet/fmt` has its own package.lsc"), "{}", stderr(&output));
}

/// The refusal's remedy works: a path dependency moves its nested package
/// under deps/ and declares it. Declaring it in place is refused earlier:
/// a dependency may not sit in its package's folder under its own name.
#[test]
fn a_nested_package_declared_as_a_dependency_is_imported() {
    let greet_manifest = "Package(
  name: \"pacific/greet\"
  version: \"0.2.0\"
  capabilities: [clock]
  deps: [Dep(name: \"fmt\", path: \"deps/fmt\")]
)
";
    let greet = "import fmt\n\npub fn twice(n: int in 0..100) -> int: fmt.double(n)\n\npub fn stamp[clock]() -> int: clock.nowMs()\n";
    let files = app(&[
        ("greet/package.lsc", greet_manifest),
        ("greet/greet.lsc", greet),
        ("greet/deps/fmt/package.lsc", "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n"),
        ("greet/deps/fmt/fmt.lsc", "pub fn double(n: int in 0..100) -> int: n * 2\n"),
    ]);
    let dir = workspace("nested-module-declared", &as_refs(&files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\ntrue\n");
    let output = lsc(&dir, &["pkg", "lock", "--check", "app"]);
    assert!(output.status.success(), "{}", stderr(&output));
    // In place, under its own name, the lock refuses it and says where to
    // move it.
    std::fs::rename(dir.join("greet/deps/fmt"), dir.join("greet/fmt")).unwrap();
    std::fs::write(dir.join("greet/package.lsc"), greet_manifest.replace("deps/fmt", "fmt")).unwrap();
    let output = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(!output.status.success(), "{}", stdout(&output));
    assert!(stderr(&output).contains("move it under `deps/`"), "{}", stderr(&output));
}

/// The refusal covers a module below a nested package too: `fmt/deep` in a
/// path dependency whose `fmt/` has a package.lsc is left out of the lock
/// hash with all of `fmt/`.
#[test]
fn a_path_dependency_module_below_a_nested_package_is_refused() {
    let greet = "import fmt/deep\n\npub fn twice(n: int in 0..100) -> int: deep.double(n)\n\npub fn stamp[clock]() -> int: clock.nowMs()\n";
    let files = app(&[
        ("greet/greet.lsc", greet),
        ("greet/fmt/package.lsc", "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n"),
        ("greet/fmt/deep/deep.lsc", "pub fn double(n: int in 0..100) -> int: n * 2\n"),
    ]);
    let dir = workspace("nested-module-parent", &as_refs(&files));
    // The lock reads the program, so it refuses first.
    let output = lsc(&dir, &["pkg", "lock", "app"]);
    assert!(!output.status.success(), "{}", stdout(&output));
    let err = stderr(&output);
    assert!(err.contains("greet/fmt` has its own package.lsc"), "{err}");
}

/// A `--dep` package is not in any lock, so its folders may hold a
/// manifest, as `--dep lsc=lib` with `import lsc/jsonpath` needs.
#[test]
fn a_dep_flag_package_may_hold_a_nested_package() {
    let dir = workspace(
        "nested-module-dep-flag",
        &[
            ("main.lsc", "import tools/fmt\n\nfn main[log]():\n  print(fmt.double(4))\n"),
            ("deps/tools/fmt/package.lsc", "Package(name: \"pacific/fmt\", version: \"0.1.0\")\n"),
            ("deps/tools/fmt/fmt.lsc", "pub fn double(n: int in 0..100) -> int: n * 2\n"),
        ],
    );
    let output = lsc(&dir, &["run", "--dev", "main.lsc", "--dep", "tools=deps/tools"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "8\n");
}

// Optional capabilities in package.lsc: a declared `fs?` is withheld from the package
// when any importer's grant gives neither `fs` nor `fs?`, and then the
// package's own code sees `fs` absent on every route into it.

const CACHE_MANIFEST: &str = "Package(
  name: \"pacific/cache\"
  version: \"0.1.0\"
  capabilities: [fs?]
)
";

const CACHE: &str = "pub fn load[fs?](path: str) -> str:
  if fs != null:
    return readIt(path).await
  \"absent\"

fn readIt[fs](path: str) -> str:
  found <= fs.exists(path)
  if found catch false: return \"present\"
  \"missing\"

pub fn direct[fs](path: str) -> str:
  readIt(path).await

pub fn twice(n: int in 0..100) -> int: n * 2

pub struct Box:
  n: int

  fn save[fs?](self) -> str:
    if fs != null: return \"present\"
    \"absent\"

  fn keep[fs](self) -> str:
    found <= fs.exists(\"/\")
    if found catch false: return \"kept\"
    \"missing\"

pub fn make() -> Box: Box(n: 1)

// A generic function: its instance has a name of its own, which no
// package lists, so its checks must be the ones its body was typed with.
pub fn tagged<T>[fs?](x: T) -> str:
  if fs != null: return \"present\"
  \"absent\"

// An absence check is true and a `?.` gives null where `fs` is withheld.
pub fn early[fs?]() -> str:
  if fs is null: return \"absent\"
  \"present\"

pub fn maybe[fs?](path: str) -> str:
  found <= fs?.exists(path)
  if found is null: return \"absent\"
  \"present\"

// A closure checks under its function's facts.
pub fn closed[fs?]() -> str:
  got = [\"x\"].map(s => if fs != null: \"present\" else: \"absent\")
  got.get(0) ?: \"none\"

// The package's own interface, called from its own code.
pub interface Keeps:
  fn save[fs?](self) -> str

pub fn viaOwn[fs?]() -> str:
  k = make() as Keeps
  r <= k.save()
  r
";

/// The app's package.lsc, declaring `caps` and giving `cache` `grant`
/// (`None` for no `grant:` at all).
fn optional_manifest(caps: &str, grant: Option<&str>) -> String {
    let grant = grant.map(|g| format!(", grant: [{g}]")).unwrap_or_default();
    format!(
        "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [{caps}]
  deps: [
    Dep(name: \"cache\", path: \"../cache\"{grant})
  ]
)
"
    )
}

const LOAD_MAIN: &str = "import cache

fn main[log, fs]():
  a <= cache.load(\"/\")
  _ <= log.out(a)
";

fn cache_app(manifest: &str, main: &str) -> Vec<(String, String)> {
    vec![
        ("app/package.lsc".into(), manifest.into()),
        ("app/main.lsc".into(), main.into()),
        ("cache/package.lsc".into(), CACHE_MANIFEST.into()),
        ("cache/cache.lsc".into(), CACHE.into()),
    ]
}

/// Locks `files` and runs the app, which must succeed; its standard output
/// and standard error.
fn runs(name: &str, files: &[(String, String)]) -> (String, String) {
    let dir = workspace(name, &as_refs(files));
    lock(&dir);
    let output = lsc(&dir, &["run", "--dev", "app"]);
    assert!(output.status.success(), "{name}: {}", stderr(&output));
    (stdout(&output), stderr(&output))
}

/// Locks `files` and checks the app, which must fail with `message`.
fn refuses(name: &str, files: &[(String, String)], message: &str) {
    let dir = workspace(name, &as_refs(files));
    let _ = lsc(&dir, &["pkg", "lock", "app"]);
    let output = lsc(&dir, &["check", "--dev", "app"]);
    assert!(!output.status.success(), "{name}: expected an error, got:\n{}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains(message), "{name}: expected `{message}` in:\n{err}");
}

#[test]
fn an_importer_may_leave_an_optional_capability_out() {
    let files = cache_app(&optional_manifest("log, fs", None), LOAD_MAIN);
    let (out, err) = runs("optional-left-out", &files);
    // `main` holds `fs`, but `cache` was granted none, so it gets none.
    assert_eq!(out, "absent\n");
    assert!(!err.contains("warning"), "{err}");
    let dir = workspace("optional-left-out-lock", &as_refs(&files));
    lock(&dir);
    let locked = std::fs::read_to_string(dir.join("app/package.lock")).unwrap();
    assert!(locked.contains("caps   fs?\n"), "{locked}");
}

#[test]
fn a_grant_of_fs_or_fs_optional_passes_what_the_caller_holds() {
    for (name, grant) in [("optional-grant-optional", "fs?"), ("optional-grant-required", "fs")] {
        let files = cache_app(&optional_manifest("log, fs", Some(grant)), LOAD_MAIN);
        let (out, _) = runs(name, &files);
        assert_eq!(out, "present\n", "{name}");
    }
}

/// An importer that granted only `fs?` and checked `fs` may
/// call the package's required-`fs` function inside the check.
#[test]
fn a_required_function_is_called_inside_a_check() {
    let main = "import cache

fn main[log, fs?]():
  if fs != null:
    a <= cache.direct(\"/\")
    _ <= log.out(a)
";
    let files = cache_app(&optional_manifest("log, fs?", Some("fs?")), main);
    let (out, _) = runs("optional-required-in-check", &files);
    assert_eq!(out, "present\n");
}

#[test]
fn a_withheld_required_function_cannot_be_called() {
    let main = "import cache

fn main[log, fs]():
  a <= cache.direct(\"/\")
  _ <= log.out(a)
";
    let files = cache_app(&optional_manifest("log, fs", None), main);
    refuses(
        "optional-withheld-required",
        &files,
        "needs `fs`; `pacific/cache` does not hold it: `pacific/app`'s grant to `cache` leaves it out (app/package.lsc:6:5)",
    );
    // A method of the package is no way around it.
    let main = "import cache

fn main[log, fs]():
  a <= cache.make().keep()
  _ <= log.out(a)
";
    let files = cache_app(&optional_manifest("log, fs", None), main);
    refuses(
        "optional-withheld-method",
        &files,
        "needs `fs`; `pacific/cache` does not hold it: `pacific/app`'s grant to `cache` leaves it out",
    );
}

#[test]
fn a_grant_never_exceeds_the_importers_declaration() {
    let files = cache_app(
        &optional_manifest("log", Some("fs?")),
        "import cache\n\nfn main[log]():\n  _ <= log.out(cache.twice(2))\n",
    );
    refuses(
        "optional-grant-undeclared",
        &files,
        "app/package.lsc: error: the grant to `cache` allows `fs?`, which `pacific/app` does not declare: remove `fs?` from the grant, or declare it in capabilities",
    );
    let main = "import cache

fn main[log, fs?]():
  a <= cache.load(\"/\")
  _ <= log.out(a)
";
    let files = cache_app(&optional_manifest("log, fs?", Some("fs")), main);
    refuses(
        "optional-grant-required-of-optional",
        &files,
        "app/package.lsc: error: the grant to `cache` gives `fs`, which `pacific/app` declares only as `fs?`: grant `fs?`",
    );
}

#[test]
fn a_partial_grant_of_an_optional_capability_is_an_error() {
    let files = cache_app(&optional_manifest("log, fs", Some("fs.read")), LOAD_MAIN);
    refuses(
        "optional-partial-grant",
        &files,
        "app/package.lsc: error: the grant to `cache` gives `fs.read`, part of the `fs?` that `pacific/cache` declares: grant `fs`, `fs?` or nothing",
    );
}

/// U4's probe: an interface value and a type bound reach a method of a
/// withheld package with the caller's `fs`, and the method still sees
/// none; a method that requires `fs` fits neither.
#[test]
fn interfaces_and_bounds_do_not_carry_a_withheld_capability() {
    let main = "import cache

interface Saver:
  fn save[fs?](self) -> str

fn viaIface[fs](s: Saver) -> str:
  r <= s.save()
  r

fn viaBound<T fits Saver>[fs](s: T) -> str:
  r <= s.save()
  r

fn main[log, fs]():
  b = cache.make()
  x <= viaIface(b as Saver)
  y <= viaBound(b)
  z <= b.save()
  g <= cache.tagged(7)
  e <= cache.early()
  m <= cache.maybe(\"/\")
  c <= cache.closed()
  o <= cache.viaOwn()
  _ <= log.out(f'${x} ${y} ${z} ${g} ${e} ${m} ${c} ${o}')
";
    let (out, _) = runs("optional-interfaces", &cache_app(&optional_manifest("log, fs", None), main));
    assert_eq!(out, ["absent"; 8].join(" ") + "\n");
    let (out, _) =
        runs("optional-interfaces-granted", &cache_app(&optional_manifest("log, fs", Some("fs?")), main));
    assert_eq!(out, ["present"; 8].join(" ") + "\n");
    let keeper = "import cache

interface Keeper:
  fn keep[fs](self) -> str

fn main[log, fs]():
  k = cache.make() as Keeper
  r <= k.keep()
  _ <= log.out(r)
";
    refuses(
        "optional-interface-required",
        &cache_app(&optional_manifest("log, fs", None), keeper),
        "requires capability `fs`, which `pacific/cache` does not hold: `pacific/app`'s grant to `cache` leaves it out (app/package.lsc:6:5); list it as `fs?` and check it",
    );
    let bound = "import cache

interface Keeper:
  fn keep[fs](self) -> str

fn viaKeeper<T fits Keeper>[fs](s: T) -> str:
  r <= s.keep()
  r

fn main[log, fs]():
  r <= viaKeeper(cache.make())
  _ <= log.out(r)
";
    refuses(
        "optional-bound-required",
        &cache_app(&optional_manifest("log, fs", None), bound),
        "requires capability `fs`, which `pacific/cache` does not hold",
    );
}

/// A third package, which never imports `cache`, calls its method through
/// an interface of its own while holding `fs`.
#[test]
fn a_third_package_cannot_pass_a_withheld_capability() {
    let manifest = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"cache\", path: \"../cache\")
    Dep(name: \"relay\", path: \"../relay\", grant: [fs])
  ]
)
";
    let main = "import cache
import relay

fn main[log, fs]():
  x <= relay.run(cache.make() as relay.Saver)
  _ <= log.out(x)
";
    let mut files = cache_app(manifest, main);
    files.push((
        "relay/package.lsc".into(),
        "Package(name: \"pacific/relay\", version: \"0.1.0\", capabilities: [fs])\n".into(),
    ));
    files.push((
        "relay/relay.lsc".into(),
        "pub interface Saver:\n  fn save[fs?](self) -> str\n\npub fn run[fs](s: Saver) -> str:\n  r <= s.save()\n  r\n".into(),
    ));
    let (out, _) = runs("optional-third-package", &files);
    assert_eq!(out, "absent\n");
}

/// When one importer grants `fs` or `fs?` and another leaves `fs` out, the package never gets `fs`,
/// and every grant that gives it says why.
#[test]
fn importers_that_disagree_warn_and_withhold() {
    for grant in ["fs?", "fs"] {
        let manifest = format!(
            "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"cache\", path: \"../cache\", grant: [{grant}])
    Dep(name: \"util\", path: \"../util\")
  ]
)
"
        );
        let main = "import cache
import util

fn main[log, fs]():
  a <= cache.load(\"/\")
  _ <= log.out(a)
  _ <= log.out(util.go())
";
        let mut files = cache_app(&manifest, main);
        files.push((
            "util/package.lsc".into(),
            "Package(\n  name: \"pacific/util\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"cache\", path: \"../cache\")]\n)\n".into(),
        ));
        files.push(("util/util.lsc".into(), "import cache\n\npub fn go() -> int: cache.twice(2)\n".into()));
        let name = format!("optional-disagree-{}", grant.replace('?', "-optional"));
        let (out, _) = runs(&name, &files);
        assert_eq!(out, "absent\n4\n", "{grant}");
        let dir = workspace(&format!("{name}-check"), &as_refs(&files));
        lock(&dir);
        let output = lsc(&dir, &["check", "--dev", "app"]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            stderr(&output).contains(
                "app/package.lsc:6:5: warning: `cache` never gets `fs`: `pacific/util`'s grant leaves it out (util/package.lsc:4:10)"
            ),
            "{grant}: {}",
            stderr(&output)
        );
    }
}

/// A withheld package that forwards its `fs?` to code that is granted it, here the app's own type through
/// the package's interface, forwards it absent, though the app called it holding `fs`.
#[test]
fn a_withheld_package_forwards_absent() {
    let wrap_manifest = "Package(name: \"pacific/wrap\", version: \"0.1.0\", capabilities: [fs?])\n";
    let wrap = "pub interface Sink:\n  fn put[fs?](self) -> str\n\npub fn hand[fs?](s: Sink) -> str:\n  r <= s.put()\n  r\n";
    let main = "import wrap

struct Here:
  n: int

  fn put[fs?](self) -> str:
    if fs != null: return \"present\"
    \"absent\"

fn main[log, fs]():
  r <= wrap.hand(Here(n: 1) as wrap.Sink)
  _ <= log.out(r)
";
    for (name, grant, want) in [
        ("optional-forward-withheld", "", "absent\n"),
        ("optional-forward-granted", ", grant: [fs?]", "present\n"),
    ] {
        let manifest = format!(
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, fs]\n  deps: [Dep(name: \"wrap\", path: \"../wrap\"{grant})]\n)\n"
        );
        let files: Vec<(String, String)> = vec![
            ("app/package.lsc".into(), manifest),
            ("app/main.lsc".into(), main.into()),
            ("wrap/package.lsc".into(), wrap_manifest.into()),
            ("wrap/wrap.lsc".into(), wrap.into()),
        ];
        let (out, _) = runs(name, &files);
        assert_eq!(out, want, "{name}");
    }
}

/// Only a non-root importer's grant changes, so the root's own grants (`Program.granted`) stay the same,
/// and the check cache's key must still miss: through check, run and build with every cache warm.
#[test]
fn a_non_root_grant_change_reaches_every_cache() {
    let manifest = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"cache\", path: \"../cache\", grant: [fs?])
    Dep(name: \"util\", path: \"../util\", grant: [fs?])
  ]
)
";
    let main = "import cache
import util

fn main[log, fs]():
  a <= cache.load(\"/\")
  _ <= log.out(a)
  u <= util.go()
  _ <= log.out(u)
";
    let util_manifest = |grant: &str| {
        format!(
            "Package(\n  name: \"pacific/util\"\n  version: \"0.1.0\"\n  capabilities: [fs?]\n  deps: [Dep(name: \"cache\", path: \"../cache\"{grant})]\n)\n"
        )
    };
    let util = "import cache\n\npub fn go[fs?]() -> int:\n  if fs != null: return cache.twice(1)\n  cache.twice(2)\n";
    let mut files = cache_app(manifest, main);
    files.push(("util/package.lsc".into(), util_manifest(", grant: [fs?]")));
    files.push(("util/util.lsc".into(), util.into()));
    let dir = workspace("optional-cache-non-root", &as_refs(&files));
    std::fs::create_dir_all(dir.join("out")).unwrap();
    for (round, grant, want) in
        [(1, ", grant: [fs?]", "present\n2\n"), (2, "", "absent\n2\n"), (3, ", grant: [fs?]", "present\n2\n")]
    {
        std::fs::write(dir.join("util/package.lsc"), util_manifest(grant)).unwrap();
        lock(&dir);
        let checked = cached(&dir, &["check", "app"]);
        assert!(checked.status.success(), "round {round}: check: {}", stderr(&checked));
        let ran = cached(&dir, &["run", "app"]);
        assert!(ran.status.success(), "round {round}: run: {}", stderr(&ran));
        assert_eq!(stdout(&ran), want, "round {round}: lsc run");
        let built = cached(&dir, &["build", "app", "-o", "out/app"]);
        assert!(built.status.success(), "round {round}: build: {}", stderr(&built));
        let program = Command::new(dir.join("out/app")).output().unwrap();
        assert_eq!(stdout(&program), want, "round {round}: the built program");
    }
}

/// `lsc fix` checks a package program with what
/// each dependency never holds, as `lsc check` does: a call of a withheld
/// required function is an error it leaves, not a program it passes.
#[test]
fn lsc_fix_checks_with_the_withheld_set() {
    let main = "import cache

fn main[log, fs]():
  a <= cache.direct(\"/\")
  _ <= log.out(a)
";
    let files = cache_app(&optional_manifest("log, fs", None), main);
    let dir = workspace("optional-fix", &as_refs(&files));
    lock(&dir);
    let fixed = lsc(&dir, &["fix", "app"]);
    assert!(!fixed.status.success(), "lsc fix passed a withheld call:\n{}", stderr(&fixed));
    assert!(stderr(&fixed).contains("`pacific/cache` does not hold it"), "{}", stderr(&fixed));
}

#[test]
fn optional_manifest_errors() {
    let main = "import cache\n\nfn main[log]():\n  _ <= log.out(cache.twice(2))\n";
    for (name, caps, message) in [
        ("optional-twice", "[fs?, fs]", "capability `fs` is listed twice"),
        (
            "optional-overlap",
            "[fs?, fs.read]",
            "list `fs` once: `fs?` and `fs.read` name it both as optional and otherwise",
        ),
    ] {
        let mut files = cache_app(&optional_manifest("log", None), main);
        files.retain(|(p, _)| p != "cache/package.lsc");
        files.push(("cache/package.lsc".into(), CACHE_MANIFEST.replace("[fs?]", caps)));
        refuses(name, &files, message);
    }
}

/// `lsc` in `dir` with every cache on and warm, kept in the workspace
/// (`XDG_CACHE_HOME`), and the build cache's log on.
fn cached(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_CHECK_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_UNIT_CACHE")
        .args(args)
        .output()
        .unwrap()
}

/// `cache`'s answer through `lsc check`, `lsc run` and `lsc build` with
/// warm caches, after the app's grant became `grant`; each must agree.
fn cached_answer(dir: &Path, grant: Option<&str>, want: &str, round: &str) {
    std::fs::write(dir.join("app/package.lsc"), optional_manifest("log, fs", grant)).unwrap();
    lock(dir);
    let checked = cached(dir, &["check", "app"]);
    assert!(checked.status.success(), "{round}: check: {}", stderr(&checked));
    let ran = cached(dir, &["run", "app"]);
    assert!(ran.status.success(), "{round}: run: {}", stderr(&ran));
    assert_eq!(stdout(&ran), format!("{want}\n"), "{round}: lsc run");
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let built = cached(dir, &["build", "app", "-o", "out/app"]);
    assert!(built.status.success(), "{round}: build: {}", stderr(&built));
    let program = Command::new(dir.join("out/app")).output().unwrap();
    assert_eq!(stdout(&program), format!("{want}\n"), "{round}: the built program");
}

/// A withheld capability is a fact of the package set, so no cache may
/// keep a check, a lowering, a build or a run across a change of a grant
/// alone: each round edits only the app's package.lsc, with every cache
/// warm from the round before.
#[test]
fn a_grant_change_alone_reaches_every_cache() {
    for (name, first, second) in [
        ("optional-cache-grant-first", Some("fs?"), None),
        ("optional-cache-withheld-first", None, Some("fs?")),
    ] {
        let dir = workspace(name, &as_refs(&cache_app(&optional_manifest("log, fs", first), LOAD_MAIN)));
        let answer = |grant: Option<&str>| if grant.is_some() { "present" } else { "absent" };
        cached_answer(&dir, first, answer(first), &format!("{name} 1"));
        // The caches are on: the same build again is the build cache's hit.
        let again = cached(&dir, &["build", "app", "-o", "out/app"]);
        assert!(stderr(&again).contains("lsc build: cache hit\n"), "{name}: no hit:\n{}", stderr(&again));
        cached_answer(&dir, second, answer(second), &format!("{name} 2"));
        cached_answer(&dir, first, answer(first), &format!("{name} 3"));
    }
}

/// Withholding follows the graph. The app grants
/// `mid` no `fs`, and `mid` grants `fs?` to `cache`: `mid` never holds
/// `fs`, so neither does `cache`, whether `cache` declares `fs?` or `fs`,
/// on every route the app has into it.
#[test]
fn withholding_follows_the_chain_of_grants() {
    let manifest = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"mid\", path: \"../mid\")
  ]
)
";
    let mid_manifest = "Package(
  name: \"pacific/mid\"
  version: \"0.1.0\"
  capabilities: [fs?]
  deps: [
    Dep(name: \"cache\", path: \"../cache\", grant: [fs?])
  ]
)
";
    let mid = "import cache

pub fn make() -> cache.Box: cache.make()

pub fn peek[fs?]() -> str:
  if fs != null: return \"mid-present\"
  \"mid-absent\"
";
    let main = "import mid

interface Saver:
  fn save[fs?](self) -> str

fn viaIface[fs](s: Saver) -> str:
  r <= s.save()
  r

fn viaBound<T fits Saver>[fs](s: T) -> str:
  r <= s.save()
  r

fn main[log, fs]():
  b = mid.make()
  x <= viaIface(b as Saver)
  y <= viaBound(b)
  z <= b.save()
  w <= mid.peek()
  _ <= log.out(f'${x} ${y} ${z} ${w}')
";
    for (name, declared) in [("optional-chain", "[fs?]"), ("optional-chain-required", "[fs]")] {
        let mut files = cache_app(manifest, main);
        files.retain(|(p, _)| p != "cache/package.lsc");
        files.push(("cache/package.lsc".into(), CACHE_MANIFEST.replace("[fs?]", declared)));
        files.push(("mid/package.lsc".into(), mid_manifest.into()));
        files.push(("mid/mid.lsc".into(), mid.into()));
        let (out, _) = runs(name, &files);
        assert_eq!(out, "absent absent absent mid-absent\n", "{name}");
        let dir = workspace(&format!("{name}-check"), &as_refs(&files));
        lock(&dir);
        let checked = lsc(&dir, &["check", "--dev", "app"]);
        assert!(checked.status.success(), "{name}: {}", stderr(&checked));
        assert!(
            stderr(&checked).contains(
                "mid/package.lsc:6:5: warning: `cache` never gets `fs`: `pacific/app`'s grant leaves it out (app/package.lsc:6:5)"
            ),
            "{name}: {}",
            stderr(&checked)
        );
        let keep = main.replace("  w <= mid.peek()\n", "  w <= b.keep()\n");
        let mut kept = files.clone();
        kept.retain(|(p, _)| p != "app/main.lsc");
        kept.push(("app/main.lsc".into(), keep));
        refuses(
            &format!("{name}-required"),
            &kept,
            "needs `fs`; `pacific/cache` does not hold it: `pacific/app`'s grant to `mid` leaves it out (app/package.lsc:6:5)",
        );
    }
}

/// A page build links its libraries with no package set of its own, so it takes what each package
/// never holds from the page's set, on `js` and `node` alike.
#[test]
fn a_page_build_withholds_as_a_lone_build_does() {
    let lib_manifest = |grant: &str| {
        format!(
            "Package(\n  name: \"pacific/lib\"\n  version: \"0.1.0\"\n  capabilities: [clock]\n  deps: [Dep(name: \"ticks\", path: \"../ticks\"{grant})]\n)\n"
        )
    };
    let files = |grant: &str| -> Vec<(String, String)> {
        vec![
            ("lib/package.lsc".into(), lib_manifest(grant)),
            ("lib/lib.lsc".into(), "import ticks\n\npub fn stamped[clock]() -> int: ticks.stamp()\n".into()),
            (
                "ticks/package.lsc".into(),
                "Package(name: \"pacific/ticks\", version: \"0.1.0\", capabilities: [clock?])\n".into(),
            ),
            ("ticks/ticks.lsc".into(), "pub fn stamp[clock]() -> int: clock.nowMs()\n".into()),
        ]
    };
    for target in ["js", "node"] {
        let withheld = workspace(&format!("optional-page-{target}"), &as_refs(&files("")));
        let locked = lsc(&withheld, &["pkg", "lock", "lib"]);
        assert!(locked.status.success(), "{}", stderr(&locked));
        let built = lsc(&withheld, &["build", "--target", target, "--page", "out", "lib"]);
        assert!(!built.status.success(), "{target}: a withheld `clock` built:\n{}", stderr(&built));
        assert!(
            stderr(&built).contains("needs `clock`; `pacific/ticks` does not hold it: `pacific/lib`'s grant to `ticks` leaves it out"),
            "{target}: {}",
            stderr(&built)
        );
        let granted =
            workspace(&format!("optional-page-granted-{target}"), &as_refs(&files(", grant: [clock?]")));
        let locked = lsc(&granted, &["pkg", "lock", "lib"]);
        assert!(locked.status.success(), "{}", stderr(&locked));
        let built = lsc(&granted, &["build", "--target", target, "--page", "out", "lib"]);
        assert!(built.status.success(), "{target}: {}", stderr(&built));
    }
}

/// `lsc check --lib` of a library that declares `fs?` checks it as an importer that leaves `fs` out would
/// see it, so a method that requires `fs` and fits an interface fails there, before an importer meets it.
#[test]
fn a_library_is_checked_as_a_withholding_importer_sees_it() {
    let store = |save: &str| {
        format!(
            "pub interface Store:\n  fn save[{save}](self) -> str\n\npub struct Disk impl Store:\n  n: int\n\n  fn save[{save}](self) -> str:\n    if fs != null: return \"saved\"\n    \"skipped\"\n\npub fn make() -> Store: Disk(n: 1) as Store\n"
        )
    };
    let manifest = "Package(name: \"pacific/store\", version: \"0.1.0\", capabilities: [fs?])\n";
    let required = store("fs").replace(
        "    if fs != null: return \"saved\"\n    \"skipped\"\n",
        "    r <= fs.exists(\"/\")\n    if r catch false: return \"saved\"\n    \"skipped\"\n",
    );
    let dir =
        workspace("optional-self-check", &[("store/package.lsc", manifest), ("store/store.lsc", &required)]);
    lock_dir(&dir, "store");
    let checked = lsc(&dir, &["check", "--lib", "store"]);
    assert!(!checked.status.success(), "a required method fitted while withheld:\n{}", stderr(&checked));
    // Worded for a library, which can grant itself nothing, with its one piece of advice.
    let want = "store/store.lsc:4:5: error: method `Disk.save` requires capability `fs`, which `pacific/store` does not hold: an importer that leaves `fs` out of its grant to `pacific/store` would see this (store/package.lsc); list it as `fs?` and check it\n";
    assert!(stderr(&checked).contains(want), "expected `{want}` in:\n{}", stderr(&checked));
    assert!(!stderr(&checked).contains("help:"), "{}", stderr(&checked));
    let dir = workspace(
        "optional-self-check-ok",
        &[("store/package.lsc", manifest), ("store/store.lsc", &store("fs?"))],
    );
    lock_dir(&dir, "store");
    let checked = lsc(&dir, &["check", "--lib", "store"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
}

/// `lsc pkg lock <folder>`, which must succeed.
fn lock_dir(dir: &Path, folder: &str) {
    let output = lsc(dir, &["pkg", "lock", folder]);
    assert!(output.status.success(), "lsc pkg lock {folder}: {}", stderr(&output));
}

/// `lsc run`'s cache keeps a build's warnings, so an edit that only moves the app's `Dep` or
/// renames the app must miss. The app leaves `fs` out of its grant to `cache` and `util` grants it,
/// so the warning at `util`'s grant names the app and its `Dep`'s place. The root's key is `""`
/// whatever its name, so only the name in the key catches the rename.
#[test]
fn a_warning_place_reaches_the_run_cache() {
    let manifest = |gap: &str, name: &str| {
        format!(
            "Package(\n  name: \"{name}\"\n  version: \"0.1.0\"\n  capabilities: [log, fs]\n  deps: [\n{gap}    Dep(name: \"cache\", path: \"../cache\")\n    Dep(name: \"util\", path: \"../util\", grant: [fs?])\n  ]\n)\n"
        )
    };
    let main = "import cache
import util

fn main[log, fs]():
  a <= cache.load(\"/\")
  _ <= log.out(a)
  u <= util.go()
  _ <= log.out(u)
";
    let mut files = cache_app(&manifest("", "pacific/app"), main);
    files.push((
        "util/package.lsc".into(),
        "Package(\n  name: \"pacific/util\"\n  version: \"0.1.0\"\n  capabilities: [fs?]\n  deps: [Dep(name: \"cache\", path: \"../cache\", grant: [fs?])]\n)\n".into(),
    ));
    files.push(("util/util.lsc".into(), "import cache\n\npub fn go[fs?]() -> int: cache.twice(2)\n".into()));
    let dir = workspace("optional-warning-place", &as_refs(&files));
    // A line moved, a column moved (on the same line), and the root
    // renamed: each is in the key.
    for (gap, name, place) in [
        ("", "pacific/app", "app/package.lsc:6:5"),
        ("\n", "pacific/app", "app/package.lsc:7:5"),
        ("\n  ", "pacific/app", "app/package.lsc:7:7"),
        ("\n  ", "pacific/apps", "app/package.lsc:7:7"),
    ] {
        std::fs::write(dir.join("app/package.lsc"), manifest(gap, name)).unwrap();
        lock(&dir);
        let ran = cached(&dir, &["run", "app"]);
        assert!(ran.status.success(), "{place}: {}", stderr(&ran));
        let want = format!(
            "util/package.lsc:5:10: warning: `cache` never gets `fs`: `{name}`'s grant leaves it out ({place})"
        );
        assert!(stderr(&ran).contains(&want), "expected `{want}` in:\n{}", stderr(&ran));
    }
}

/// A package that declares `fs` required is withheld when any importer that never holds `fs` grants it,
/// even where another importer grants `fs` directly, so the app's own call of its required function is the
/// error.
#[test]
fn a_required_capability_is_withheld_when_any_grant_conveys_nothing() {
    let manifest = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"cache\", path: \"../cache\", grant: [fs])
    Dep(name: \"mid\", path: \"../mid\")
  ]
)
";
    let mid_manifest = "Package(\n  name: \"pacific/mid\"\n  version: \"0.1.0\"\n  capabilities: [fs?]\n  deps: [Dep(name: \"cache\", path: \"../cache\", grant: [fs?])]\n)\n";
    let mid = "import cache\n\npub fn peek[fs?]() -> str:\n  if fs != null: return cache.twice(1).text()\n  \"mid-absent\"\n";
    let main = "import cache\nimport mid\n\nfn main[log, fs]():\n  a <= cache.direct(\"/\")\n  _ <= log.out(a)\n  w <= mid.peek()\n  _ <= log.out(w)\n";
    let mut files = cache_app(manifest, main);
    files.retain(|(p, _)| p != "cache/package.lsc");
    files.push(("cache/package.lsc".into(), CACHE_MANIFEST.replace("[fs?]", "[fs]")));
    files.push(("mid/package.lsc".into(), mid_manifest.into()));
    files.push(("mid/mid.lsc".into(), mid.into()));
    refuses(
        "optional-required-two-importers",
        &files,
        "needs `fs`; `pacific/cache` does not hold it: `pacific/app`'s grant to `mid` leaves it out",
    );
}

/// Withholding needs more than one pass where a package is withheld by an importer whose grants come after
/// its own. The loader takes the package queued last first (pkg_sources.lsc, `pkgManifestTree`), so with
/// `c` listed before `b` the manifests come as the app, `reader`, `b`, `cache`, `c`: `b`'s grant to `cache`
/// is read before `c`, which never holds `fs`, withholds it from `b`. And an importer that never holds `fs`
/// gives nothing of it, `fs.read?` included.
#[test]
fn withholding_reaches_its_fixed_point() {
    let manifest = "Package(
  name: \"pacific/app\"
  version: \"0.1.0\"
  capabilities: [log, fs]
  deps: [
    Dep(name: \"c\", path: \"../c\")
    Dep(name: \"b\", path: \"../b\", grant: [fs?])
    Dep(name: \"reader\", path: \"../reader\", grant: [fs.read?])
  ]
)
";
    let pkg = |name: &str, deps: &str| {
        format!(
            "Package(\n  name: \"pacific/{name}\"\n  version: \"0.1.0\"\n  capabilities: [fs?]\n  deps: [{deps}]\n)\n"
        )
    };
    let b = "import cache\n\npub fn make() -> cache.Box: cache.make()\n\npub fn here[fs?]() -> str:\n  if fs != null: return \"b-present\"\n  \"b-absent\"\n";
    let c =
        "import b\n\npub fn here[fs?]() -> str:\n  if fs != null: return b.here().await\n  \"c-absent\"\n";
    let reader = "pub fn peek[fs.read?]() -> str:\n  if fs.read != null: return \"present\"\n  \"absent\"\n";
    let main = "import b\nimport reader\n\nfn main[log, fs]():\n  x = b.make()\n  s <= x.save()\n  r <= reader.peek()\n  _ <= log.out(f'${s} ${r}')\n";
    let mut files = cache_app(manifest, main);
    files.push((
        "b/package.lsc".into(),
        pkg("beta", "Dep(name: \"cache\", path: \"../cache\", grant: [fs?])"),
    ));
    files.push(("b/b.lsc".into(), b.into()));
    files.push((
        "c/package.lsc".into(),
        pkg(
            "gamma",
            "Dep(name: \"b\", path: \"../b\", grant: [fs?]), Dep(name: \"reader\", path: \"../reader\", grant: [fs.read?])",
        ),
    ));
    files.push(("c/c.lsc".into(), c.into()));
    files.push((
        "reader/package.lsc".into(),
        "Package(name: \"pacific/reader\", version: \"0.1.0\", capabilities: [fs.read?])\n".into(),
    ));
    files.push(("reader/reader.lsc".into(), reader.into()));
    let (out, _) = runs("optional-fixed-point", &files);
    assert_eq!(out, "absent absent\n");
}

/// Changed on Nov 25 2026: `lsc check --lib` of a library that
/// declares `fs?` sees what a withholding importer sees down the chain. Its
/// call of a dependency's required function inside its own `fs` check is
/// no error there: the check reads absent, so the call is never taken, and
/// where an importer grants `fs` it holds it. The same call outside a
/// check is still refused, by the usual rule.
#[test]
fn a_library_check_follows_the_chain() {
    let mid_manifest = "Package(\n  name: \"pacific/mid\"\n  version: \"0.1.0\"\n  capabilities: [fs?]\n  deps: [Dep(name: \"cache\", path: \"../cache\", grant: [fs?])]\n)\n";
    let guarded = "import cache\n\npub fn read[fs?](path: str) -> str:\n  if fs != null:\n    return cache.direct(path).await\n  \"absent\"\n";
    let unguarded = "import cache\n\npub fn read[fs?](path: str) -> str:\n  cache.direct(path).await\n";
    for (name, mid, passes) in
        [("optional-lib-chain", guarded, true), ("optional-lib-chain-unguarded", unguarded, false)]
    {
        let dir = workspace(
            name,
            &[
                ("mid/package.lsc", mid_manifest),
                ("mid/mid.lsc", mid),
                ("cache/package.lsc", CACHE_MANIFEST),
                ("cache/cache.lsc", CACHE),
            ],
        );
        lock_dir(&dir, "mid");
        let checked = lsc(&dir, &["check", "--lib", "mid"]);
        assert_eq!(checked.status.success(), passes, "{name}:\n{}", stderr(&checked));
        if !passes {
            assert!(stderr(&checked).contains("needs `fs`"), "{name}:\n{}", stderr(&checked));
        }
    }
}

/// A manifest that lists a wide capability required and a kind of it
/// optional (`[fs, fs.read?]`) is refused at the manifest, before any
/// check: a library cannot get a withheld entry for the kind (`lsc check
/// --lib`'s seed) that is copied down to a dependency granted the whole.
#[test]
fn a_manifest_lists_a_capability_once_whatever_its_kinds() {
    for (name, declared) in [("optional-wide-required", "fs"), ("optional-wide-optional", "fs?")] {
        let mid_manifest = "Package(\n  name: \"pacific/mid\"\n  version: \"0.1.0\"\n  capabilities: [fs, fs.read?]\n  deps: [Dep(name: \"dep\", path: \"../dep\", grant: [fs])]\n)\n".to_string();
        let mid = "import dep\n\npub fn peek[fs.read?]() -> str:\n  if fs.read != null: return \"present\"\n  \"absent\"\n\npub fn put[fs.write]() -> str:\n  dep.save().await\n";
        let dep_manifest =
            format!("Package(name: \"pacific/dep\", version: \"0.1.0\", capabilities: [{declared}])\n");
        let dep = "pub fn save[fs.write]() -> str: \"saved\"\n";
        let dir = workspace(
            name,
            &[
                ("mid/package.lsc", &mid_manifest),
                ("mid/mid.lsc", mid),
                ("dep/package.lsc", &dep_manifest),
                ("dep/dep.lsc", dep),
            ],
        );
        for args in [["pkg", "lock", "mid"], ["check", "--lib", "mid"]] {
            let out = lsc(&dir, &args);
            assert!(!out.status.success(), "{name} {args:?}: accepted");
            let want = "list `fs` once: `fs.read?` and `fs` name it both as optional and otherwise";
            assert!(stderr(&out).contains(want), "{name} {args:?}:\n{}", stderr(&out));
        }
    }
}

/// An importer that never holds a narrower kind does not decide the wider one. `pp` lists `fs.read?` and
/// the app grants it nothing, so `pp` never holds `fs.read`; `pp` imports `dd`, which lists `fs?`, with no
/// grant, and `qq` grants `dd` `fs`. The warning at `qq`'s grant names `pp`'s grant to `dd`, which leaves
/// `fs` out, whichever order the app lists them in, not the app's grant to `pp`, which left out only
/// `fs.read`.
#[test]
fn a_narrower_withheld_kind_does_not_name_the_wider_one() {
    let manifest = |name: &str, caps: &str, deps: &str| {
        format!(
            "Package(\n  name: \"pacific/{name}\"\n  version: \"0.1.0\"\n  capabilities: [{caps}]\n  deps: [{deps}]\n)\n"
        )
    };
    let dep =
        |name: &str, grant: &str| format!("Dep(name: \"{name}\", path: \"../{name}\", grant: [{grant}])");
    for (order, deps) in [("pp-first", [("pp", ""), ("qq", "fs")]), ("qq-first", [("qq", "fs"), ("pp", "")])]
    {
        let app_deps = deps.iter().map(|(n, g)| dep(n, g)).collect::<Vec<_>>().join(", ");
        let files: Vec<(&str, String)> = vec![
            ("app/package.lsc", manifest("app", "log, fs", &app_deps)),
            (
                "app/main.lsc",
                "import pp\nimport qq\n\nfn main[log, fs]():\n  a <= pp.peek()\n  b <= qq.one()\n  _ <= log.out(a + b)\n".into(),
            ),
            ("pp/package.lsc", manifest("pp", "fs.read?", &dep("dd", ""))),
            (
                "pp/pp.lsc",
                "import dd\n\npub fn peek[fs.read?]() -> str:\n  if fs.read != null: return \"present\"\n  \"absent\" + dd.one()\n".into(),
            ),
            ("qq/package.lsc", manifest("qq", "fs", &dep("dd", "fs"))),
            ("qq/qq.lsc", "import dd\n\npub fn one[fs]() -> str: dd.load().await\n".into()),
            ("dd/package.lsc", manifest("dd", "fs?", "")),
            (
                "dd/dd.lsc",
                "pub fn load[fs?]() -> str:\n  if fs != null: return \"present\"\n  \"absent\"\n\npub fn one() -> str: \"1\"\n".into(),
            ),
        ];
        let dir = workspace(
            &format!("optional-narrow-withheld-{order}"),
            &files.iter().map(|(p, t)| (*p, t.as_str())).collect::<Vec<_>>(),
        );
        lock(&dir);
        let output = lsc(&dir, &["check", "--dev", "app"]);
        assert!(output.status.success(), "{order}: {}", stderr(&output));
        let want = "qq/package.lsc:5:10: warning: `dd` never gets `fs`: `pacific/pp`'s grant leaves it out (pp/package.lsc:5:10)";
        assert!(stderr(&output).contains(want), "{order}: {}", stderr(&output));
        assert!(
            !stderr(&output).contains("`pacific/app`'s grant leaves it out"),
            "{order}: {}",
            stderr(&output)
        );
    }
}

/// A page build prints the disagreement warning from the page's own package set.
#[test]
fn a_page_build_warns_as_a_lone_build_does() {
    let files: Vec<(String, String)> = vec![
        (
            "lib/package.lsc".into(),
            "Package(\n  name: \"pacific/lib\"\n  version: \"0.1.0\"\n  capabilities: [clock]\n  deps: [\n    Dep(name: \"ticks\", path: \"../ticks\", grant: [clock?])\n    Dep(name: \"util\", path: \"../util\")\n  ]\n)\n".into(),
        ),
        ("lib/lib.lsc".into(), "import util\n\npub fn stamped[clock]() -> int: clock.nowMs() * 0 + util.one()\n".into()),
        (
            "ticks/package.lsc".into(),
            "Package(name: \"pacific/ticks\", version: \"0.1.0\", capabilities: [clock?])\n".into(),
        ),
        ("ticks/ticks.lsc".into(), "pub fn stamp[clock]() -> int: clock.nowMs()\n".into()),
        (
            "util/package.lsc".into(),
            "Package(\n  name: \"pacific/util\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"ticks\", path: \"../ticks\")]\n)\n".into(),
        ),
        ("util/util.lsc".into(), "pub fn one() -> int: 1\n".into()),
    ];
    let dir = workspace("optional-page-warning", &as_refs(&files));
    lock_dir(&dir, "lib");
    let built = lsc(&dir, &["build", "--target", "js", "--page", "out", "lib"]);
    assert!(built.status.success(), "{}", stderr(&built));
    assert!(
        stderr(&built).contains(
            "lib/package.lsc:6:5: warning: `ticks` never gets `clock`: `pacific/util`'s grant leaves it out"
        ),
        "{}",
        stderr(&built)
    );
}

/// A task started inside a withheld package carries its function's facts: `fs` stays absent there.
#[test]
fn a_task_in_a_withheld_package_sees_none() {
    let worker = "pub fn check[fs?]() -> str:\n  if fs != null: return \"present\"\n  \"absent\"\n\npub fn run[fs?, task]() -> str:\n  got <= [1].map(i => task check())\n  got.get(0) ?: \"none\"\n";
    let main = "import worker\n\nfn main[log, fs, task]():\n  r <= worker.run()\n  _ <= log.out(r)\n";
    for (name, grant, want) in
        [("optional-task-withheld", "task", "absent\n"), ("optional-task-granted", "task, fs?", "present\n")]
    {
        let files: Vec<(String, String)> = vec![
            (
                "app/package.lsc".into(),
                format!(
                    "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, fs, task]\n  deps: [Dep(name: \"worker\", path: \"../worker\", grant: [{grant}])]\n)\n"
                ),
            ),
            ("app/main.lsc".into(), main.into()),
            (
                "worker/package.lsc".into(),
                "Package(name: \"pacific/worker\", version: \"0.1.0\", capabilities: [fs?, task])\n".into(),
            ),
            ("worker/worker.lsc".into(), worker.into()),
        ];
        let (out, _) = runs(name, &files);
        assert_eq!(out, want, "{name}");
    }
}

/// `lsc fix`'s bare-name trial (fix_sources.lsc, `fxBareTrial`). The module holds `MyWatch`, an
/// item `lsc fix` may have renamed from `Watch`, in one file, and a bare `Watch(...)` in another,
/// in a function that also calls a withheld package's required function. The trial writes `MyWatch`
/// there only where that repairs the function; under the withheld set the call still fails, so it
/// does not, and the link's error stays for the file's writer. Without the set the trial sees a
/// repair: an lsc whose `fxBareTrial` got no withheld set failed this test.
#[test]
fn lsc_fix_weighs_a_bare_name_under_the_withheld_set() {
    let main = "import cache

fn main[log, fs]():
  w = Watch(n: 1)
  a <= cache.direct(\"/\")
  _ <= log.out(a + w.n.text())
";
    let mut files = cache_app(&optional_manifest("log, fs", None), main);
    files.push(("app/types.lsc".into(), "struct MyWatch:\n  n: int\n".into()));
    let dir = workspace("optional-fix-bare", &as_refs(&files));
    let fixed = lsc(&dir, &["fix", "app"]);
    assert!(!fixed.status.success(), "lsc fix passed:\n{}", stderr(&fixed));
    let err = stderr(&fixed);
    assert!(
        err.contains("app/main.lsc:4:7: error: `Watch` is a built-in name, and this module's `MyWatch` in app/types.lsc may be your item"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
}

/// A library whose interface impl needs `proc`, behind code the
/// importer never reaches. A grant of `proc` to a dependency that declares
/// it is a use of `proc` by the importer (compiler/lsc2/packages.lsc,
/// `grantedToDeclarers`), so granting it checks. Before, leaving it out of
/// the grant failed the library's check and granting it failed the
/// importer's unused-capability check: neither built.
#[test]
fn a_grant_to_a_dependency_that_declares_it_is_a_use() {
    let capl_manifest =
        "Package(\n  name: \"repro/capl\"\n  version: \"0.1.0\"\n  capabilities: [proc?, log?]\n)\n";
    let capl = "pub interface Runner:\n  fn run[proc](self) -> int\n\npub struct Shell impl Runner:\n  prog: str\n\n  fn run[proc](self) -> int:\n    out <= proc.output(self.prog, args: [], timeout_ms: 1000)\n    if out is IoError: return 1\n    0\n\npub fn hello[log]():\n  _ <= log.out(\"hello\")\n";
    let main = "import capl\n\nfn main[log]() -> int in 0..255:\n  await capl.hello()\n  0\n";
    let manifest = |caps: &str, grant: &str| {
        format!(
            "Package(\n  name: \"repro/capapp\"\n  version: \"0.1.0\"\n  capabilities: [{caps}]\n  deps: [Dep(name: \"capl\", path: \"../capl\", grant: [{grant}])]\n)\n"
        )
    };
    let files = |caps: &str, grant: &str| {
        vec![
            ("capl/package.lsc".to_string(), capl_manifest.to_string()),
            ("capl/capl.lsc".to_string(), capl.to_string()),
            ("capapp/main.lsc".to_string(), main.to_string()),
            ("capapp/package.lsc".to_string(), manifest(caps, grant)),
        ]
    };
    for (name, caps, grant) in
        [("granted", "log, proc", "log, proc"), ("granted-optional", "log, proc?", "log, proc?")]
    {
        let owned = files(caps, grant);
        let borrowed: Vec<(&str, &str)> = owned.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let dir = workspace(&format!("grant-use-{name}"), &borrowed);
        let locked = lsc(&dir, &["pkg", "lock", "capapp"]);
        assert!(locked.status.success(), "{name}: lsc pkg lock: {}", stderr(&locked));
        let output = lsc(&dir, &["check", "--dev", "capapp"]);
        assert!(output.status.success(), "{name}: {}", stderr(&output));
    }
    for (name, caps, grant, message) in [
        ("left-out", "log", "log", "leaves it out"),
        (
            "undeclared",
            "log",
            "log, proc?",
            "the grant to `capl` allows `proc?`, which `repro/capapp` does not declare",
        ),
        ("not-granted", "log, proc", "log", "`repro/capapp` declares `proc`, which no function uses"),
    ] {
        let owned = files(caps, grant);
        let borrowed: Vec<(&str, &str)> = owned.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let dir = workspace(&format!("grant-use-{name}"), &borrowed);
        // The lock may refuse the manifest itself; the check then says why.
        let _ = lsc(&dir, &["pkg", "lock", "capapp"]);
        let output = lsc(&dir, &["check", "--dev", "capapp"]);
        assert!(!output.status.success(), "{name}: expected an error, got:\n{}", stdout(&output));
        let err = stderr(&output);
        assert!(err.contains(message), "{name}: expected `{message}` in:\n{err}");
    }
    // A grant of `proc` to a dependency that declares nothing of it passes
    // nothing its code can use: not a use, so capapp's `proc` is still
    // unused.
    let logl_manifest = "Package(\n  name: \"repro/logl\"\n  version: \"0.1.0\"\n  capabilities: [log?]\n)\n";
    let logl = "pub fn hello[log]():\n  _ <= log.out(\"hello\")\n";
    let over_main = "import logl\n\nfn main[log]() -> int in 0..255:\n  await logl.hello()\n  0\n";
    let over_manifest = "Package(\n  name: \"repro/capapp\"\n  version: \"0.1.0\"\n  capabilities: [log, proc]\n  deps: [Dep(name: \"logl\", path: \"../logl\", grant: [log, proc])]\n)\n";
    let over = [
        ("logl/package.lsc", logl_manifest),
        ("logl/logl.lsc", logl),
        ("capapp/main.lsc", over_main),
        ("capapp/package.lsc", over_manifest),
    ];
    let dir = workspace("grant-use-over-grant", &over);
    let _ = lsc(&dir, &["pkg", "lock", "capapp"]);
    let output = lsc(&dir, &["check", "--dev", "capapp"]);
    assert!(!output.status.success(), "over-grant: expected an error, got:\n{}", stdout(&output));
    let err = stderr(&output);
    assert!(err.contains("`repro/capapp` declares `proc`, which no function uses"), "over-grant: {err}");
}

/// A grant to a dependency that declares the capability is the
/// importer's use of it, so it keeps no function's hold. Here
/// capapp grants `proc` to capl, which declares `proc?`, and capapp's own
/// `spare` holds `proc` and never uses it: `lsc check` warns at that hold,
/// as at any unused one, and `lsc fix` removes it. Before, the grant kept
/// the hold (typer_sites.lsc, `keepGranted`, from packages.lsc's
/// `manifestGranted`), with no warning.
#[test]
fn a_hold_kept_only_for_a_grant_to_a_declaring_dependency_is_unused() {
    let capl_manifest =
        "Package(\n  name: \"repro/capl\"\n  version: \"0.1.0\"\n  capabilities: [proc?, log?]\n)\n";
    let capl = "pub interface Runner:\n  fn run[proc](self) -> int\n\npub struct Shell impl Runner:\n  prog: str\n\n  fn run[proc](self) -> int:\n    out <= proc.output(self.prog, args: [], timeout_ms: 1000)\n    if out is IoError: return 1\n    0\n\npub fn hello[log]():\n  _ <= log.out(\"hello\")\n";
    let main = "import capl\n\nfn main[log]() -> int in 0..255:\n  await capl.hello()\n  0\n\nfn spare[proc]() -> int:\n  1\n";
    let manifest = "Package(\n  name: \"repro/capapp\"\n  version: \"0.1.0\"\n  capabilities: [log, proc]\n  deps: [Dep(name: \"capl\", path: \"../capl\", grant: [log, proc])]\n)\n";
    let files = [
        ("capl/package.lsc", capl_manifest),
        ("capl/capl.lsc", capl),
        ("capapp/main.lsc", main),
        ("capapp/package.lsc", manifest),
    ];
    let dir = workspace("grant-use-spare-hold", &files);
    let locked = lsc(&dir, &["pkg", "lock", "capapp"]);
    assert!(locked.status.success(), "lsc pkg lock: {}", stderr(&locked));
    let checked = lsc(&dir, &["check", "--dev", "capapp"]);
    let err = stderr(&checked);
    assert!(err.contains("`spare` holds `proc` and never uses it"), "no warning at the spare hold:\n{err}");
    let fixed = lsc(&dir, &["fix", "capapp"]);
    assert!(fixed.status.success(), "lsc fix: {}", stderr(&fixed));
    let after = std::fs::read_to_string(dir.join("capapp/main.lsc")).unwrap();
    assert!(after.contains("fn spare() -> int:"), "lsc fix left the hold:\n{after}");
    let manifest_after = std::fs::read_to_string(dir.join("capapp/package.lsc")).unwrap();
    assert!(
        manifest_after.contains("capabilities: [log, proc]"),
        "lsc fix took `proc` out of package.lsc, which the grant needs:\n{manifest_after}"
    );
    let again = lsc(&dir, &["check", "--dev", "capapp"]);
    assert!(again.status.success(), "after the fix: {}", stderr(&again));
    assert!(!stderr(&again).contains("never uses it"), "after the fix: {}", stderr(&again));
}

/// The other half of the decision: a grant to a dependency that
/// declares nothing of the capability is no use of it, so the package
/// needs a function to hold it, and that hold stays with no warning. Here
/// capapp grants `proc` to logl, which declares only `log?`, and `spare`
/// holds `proc` and never uses it. A grant of `fs` to a dependency that
/// declares `fs.read?`, which `fs` covers, is a use (packages.lsc,
/// `grantDeclared`, both directions), so `spare`'s `fs` there is unused.
#[test]
fn a_hold_for_a_grant_to_a_dependency_that_does_not_declare_it_stays() {
    let logl_manifest = "Package(\n  name: \"repro/logl\"\n  version: \"0.1.0\"\n  capabilities: [log?]\n)\n";
    let logl = "pub fn hello[log]():\n  _ <= log.out(\"hello\")\n";
    let main = "import logl\n\nfn main[log]() -> int in 0..255:\n  await logl.hello()\n  0\n\nfn spare[proc]() -> int:\n  1\n";
    let manifest = "Package(\n  name: \"repro/capapp\"\n  version: \"0.1.0\"\n  capabilities: [log, proc]\n  deps: [Dep(name: \"logl\", path: \"../logl\", grant: [log, proc])]\n)\n";
    let files = [
        ("logl/package.lsc", logl_manifest),
        ("logl/logl.lsc", logl),
        ("capapp/main.lsc", main),
        ("capapp/package.lsc", manifest),
    ];
    let dir = workspace("grant-use-spare-kept", &files);
    let locked = lsc(&dir, &["pkg", "lock", "capapp"]);
    assert!(locked.status.success(), "lsc pkg lock: {}", stderr(&locked));
    let checked = lsc(&dir, &["check", "--dev", "capapp"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(
        !stderr(&checked).contains("never uses it"),
        "a warning at a hold the grant needs:\n{}",
        stderr(&checked)
    );
    let fixed = lsc(&dir, &["fix", "capapp"]);
    assert!(fixed.status.success(), "lsc fix: {}", stderr(&fixed));
    assert_eq!(
        std::fs::read_to_string(dir.join("capapp/main.lsc")).unwrap(),
        main,
        "lsc fix changed the hold"
    );
    let again = lsc(&dir, &["check", "--dev", "capapp"]);
    assert!(again.status.success(), "after the fix: {}", stderr(&again));

    // `fs` granted to a dependency that declares `fs.read?`.
    let fsl_manifest =
        "Package(\n  name: \"repro/fsl\"\n  version: \"0.1.0\"\n  capabilities: [fs.read?, log?]\n)\n";
    let fsl = "pub fn hello[log]():\n  _ <= log.out(\"hello\")\n\npub fn size[fs.read](path: str) -> int:\n  text <= fs.readTextStrict(path)\n  if text is IoError: return 0\n  text.length()\n";
    let fs_main = "import fsl\n\nfn main[log]() -> int in 0..255:\n  await fsl.hello()\n  0\n\nfn spare[fs]() -> int:\n  1\n";
    let fs_manifest = "Package(\n  name: \"repro/capapp\"\n  version: \"0.1.0\"\n  capabilities: [log, fs]\n  deps: [Dep(name: \"fsl\", path: \"../fsl\", grant: [log, fs])]\n)\n";
    let fs_files = [
        ("fsl/package.lsc", fsl_manifest),
        ("fsl/fsl.lsc", fsl),
        ("capapp/main.lsc", fs_main),
        ("capapp/package.lsc", fs_manifest),
    ];
    let dir = workspace("grant-use-spare-covered", &fs_files);
    let locked = lsc(&dir, &["pkg", "lock", "capapp"]);
    assert!(locked.status.success(), "lsc pkg lock: {}", stderr(&locked));
    let checked = lsc(&dir, &["check", "--dev", "capapp"]);
    assert!(
        stderr(&checked).contains("`spare` holds `fs` and never uses it"),
        "no warning at the spare `fs`:\n{}",
        stderr(&checked)
    );
}

/// Part 2 of the Nov 25 2026 change: a package that takes
/// `net?` and `task?` and grants them to a dependency that requires `net`
/// and `task` (as lsc/push does lsc/https) builds whatever its importer
/// grants. Its call into the dependency compiles only inside a check that
/// covers every capability the function needs: where the app grants
/// nothing, the check reads absent and the call is never taken; where it
/// grants both, the call runs; a check of `net` alone is refused. With
/// `https`, `req` is that folder (lib/https), and no `req/` is written.
fn forwarding_files(app_grant: &str, push_body: &str, https: Option<&str>) -> Vec<(String, String)> {
    let req_dep = match https {
        Some(path) => format!(
            "Dep(name: \"req\", path: \"{path}\", grant: [net?, clock?, random?, fs.read?, env?, task?])"
        ),
        None => "Dep(name: \"req\", path: \"../req\", grant: [net?, task?])".to_string(),
    };
    let push_caps =
        if https.is_some() { "net?, clock?, random?, fs.read?, env?, task?" } else { "net?, task?" };
    let app_caps = if app_grant.is_empty() { "log".to_string() } else { format!("log, {app_grant}") };
    let mut files: Vec<(String, String)> = vec![
        (
            "app/package.lsc".into(),
            format!(
                "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [{app_caps}]\n  deps: [Dep(name: \"push\", path: \"../push\", grant: [{app_grant}])]\n)\n"
            ),
        ),
        (
            "app/main.lsc".into(),
            format!("import push\n\nfn main[{app_caps}]():\n  said <= push.ping()\n  _ <= log.out(said)\n"),
        ),
        (
            "push/package.lsc".into(),
            format!(
                "Package(\n  name: \"pacific/push\"\n  version: \"0.1.0\"\n  capabilities: [{push_caps}]\n  deps: [{req_dep}]\n)\n"
            ),
        ),
        ("push/push.lsc".into(), push_body.into()),
    ];
    if https.is_none() {
        files.push((
            "req/package.lsc".into(),
            "Package(name: \"pacific/req\", version: \"0.1.0\", capabilities: [net, task])\n".into(),
        ));
        files.push(("req/req.lsc".into(), "pub fn ping[net, task]() -> str:\n  \"pong\"\n".into()));
    }
    files
}

const FORWARDED: &str = "import req

pub fn ping[net?, task?]() -> str:
  if net != null and task != null:
    return req.ping()
  \"cannot\"
";

#[test]
fn an_optional_package_forwards_into_one_that_requires() {
    let (none, _) = runs("forward-none", &forwarding_files("", FORWARDED, None));
    assert_eq!(none, "cannot\n");
    let (all, _) = runs("forward-all", &forwarding_files("net, task", FORWARDED, None));
    assert_eq!(all, "pong\n");
    let half = "import req

pub fn ping[net?, task?]() -> str:
  if net != null:
    return req.ping()
  \"cannot\"
";
    refuses("forward-half-check", &forwarding_files("net, task", half, None), "needs `task`");
    // With nothing granted too: the exemption leaves the usual rule, so a
    // check that covers only part of what the call needs is still refused.
    refuses("forward-half-check-none", &forwarding_files("", half, None), "needs `task`");
    // A function of the forwarding package that requires `net` and `task`
    // calls into req with no check: no error there, since push never holds
    // them either. The refusal that keeps it from running is the outer
    // caller's: an app that holds `net` and `task` but grants push nothing
    // can't call it.
    let direct = format!("{FORWARDED}\npub fn direct[net, task]() -> str:\n  req.ping()\n");
    let mut calls_direct = forwarding_files("", &direct, None);
    for (path, text) in calls_direct.iter_mut() {
        if path == "app/package.lsc" {
            *text = text.replace("capabilities: [log]", "capabilities: [log, net, task]");
        }
        if path == "app/main.lsc" {
            *text =
                "import push\n\nfn main[log, net, task]():\n  said <= push.direct()\n  _ <= log.out(said)\n"
                    .into();
        }
    }
    refuses("forward-direct-outer", &calls_direct, "`pacific/push` does not hold it");
    // The same push, with an app that never calls `direct`, builds.
    let (unused, _) = runs("forward-direct-unused", &forwarding_files("", &direct, None));
    assert_eq!(unused, "cannot\n");
    // The real case: lsc/https under such a package, with nothing granted.
    let https = Path::new(env!("CARGO_MANIFEST_DIR")).join("lib/https");
    let https = https.to_str().unwrap().to_string();
    let real = "import req

pub fn ping[net?, clock?, random?, fs.read?, env?, task?]() -> str:
  if net != null and task != null and clock != null and random != null and fs.read != null and env != null:
    got <= req.fetch(req.get(\"https://example.invalid/\"))
    return if got is req.FetchResponse: \"fetched\" else: \"failed\"
  \"cannot\"
";
    let (real_out, _) = runs("forward-https-none", &forwarding_files("", real, Some(&https)));
    assert_eq!(real_out, "cannot\n");
}

/// A function that takes `env?` in a package whose package.lsc does not
/// declare `env` (Nov 27 2026): `env` reads null there,
/// called or not, rather than the "does not declare" error.
const UNDECLARED_HELPERS: &str = "pub fn probe[env?]() -> str:
  if env == null: return \"absent\"
  \"present\"

pub fn other() -> str: \"other\"
";

/// The app's package.lsc, declaring only `log`.
const LOG_ONLY: &str = "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n)\n";

#[test]
fn an_undeclared_optional_capability_reads_null_in_the_root_package() {
    let manifest = LOG_ONLY;
    for (name, main, want) in [
        (
            "undeclared-optional-called",
            "import helpers\n\nfn main[log]():\n  _ <= log.out(helpers.probe())\n",
            "absent\n",
        ),
        (
            "undeclared-optional-uncalled",
            "import helpers\n\nfn main[log]():\n  _ <= log.out(helpers.other())\n",
            "other\n",
        ),
    ] {
        let dir = workspace(
            name,
            &[
                ("app/package.lsc", manifest),
                ("app/main.lsc", main),
                ("app/helpers/helpers.lsc", UNDECLARED_HELPERS),
            ],
        );
        let checked = lsc(&dir, &["check", "app"]);
        assert!(checked.status.success(), "{name}: {}", stderr(&checked));
        let ran = lsc(&dir, &["run", "--dev", "app"]);
        assert!(ran.status.success(), "{name}: {}", stderr(&ran));
        assert_eq!(stdout(&ran), want, "{name}");
    }
}

/// A dependency that takes `env?` without declaring it never holds `env`,
/// even when its importer does: it reads null, and no grant reaches it.
#[test]
fn an_undeclared_optional_capability_is_withheld_from_a_dependency() {
    let files: Vec<(String, String)> = vec![
        (
            "app/package.lsc".into(),
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, env]\n  deps: [\n    Dep(name: \"cache\", path: \"../cache\")\n  ]\n)\n"
                .into(),
        ),
        (
            "app/main.lsc".into(),
            "import cache\n\nfn main[log, env]():\n  _ <= log.out(cache.probe())\n".into(),
        ),
        (
            "cache/package.lsc".into(),
            "Package(\n  name: \"pacific/cache\"\n  version: \"0.1.0\"\n  capabilities: []\n)\n".into(),
        ),
        ("cache/cache.lsc".into(), UNDECLARED_HELPERS.into()),
    ];
    let (out, _) = runs("undeclared-optional-dependency", &files);
    assert_eq!(out, "absent\n");
}

/// A required `env` the package does not declare is still refused.
#[test]
fn an_undeclared_required_capability_is_still_an_error() {
    let dir = workspace(
        "undeclared-required",
        &[
            ("app/package.lsc", LOG_ONLY),
            ("app/main.lsc", "import helpers\n\nfn main[log]():\n  _ <= log.out(\"x\")\n"),
            ("app/helpers/helpers.lsc", "pub fn need[env]() -> str: \"need\"\n"),
        ],
    );
    let checked = lsc(&dir, &["check", "app"]);
    assert!(!checked.status.success(), "expected an error");
    let err = stderr(&checked);
    assert!(err.contains("uses `env` in `need`, which its package.lsc does not declare"), "{err}");
}

/// An optional use that a narrower declared kind
/// overlaps (`fs?` beside a declared `fs.read`) stays the "does not
/// declare" error, so nothing withholds the `fs.read` the package declares.
#[test]
fn an_optional_use_a_declared_kind_overlaps_is_still_an_error() {
    let manifest =
        "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, fs.read]\n)\n";
    let helpers = "pub fn probe[fs?]() -> str:\n  if fs == null: return \"absent\"\n  \"present\"\n";
    let dir = workspace(
        "undeclared-optional-partial-kind",
        &[
            ("app/package.lsc", manifest),
            ("app/main.lsc", "import helpers\n\nfn main[log, fs.read]():\n  _ <= log.out(helpers.probe())\n"),
            ("app/helpers/helpers.lsc", helpers),
        ],
    );
    let checked = lsc(&dir, &["check", "app"]);
    assert!(!checked.status.success(), "`fs?` beside a declared `fs.read` checked:\n{}", stderr(&checked));
    let err = stderr(&checked);
    assert!(err.contains("in `probe`, which its package.lsc does not declare"), "{err}");
}

/// An importer that declares `env` and grants it to a dependency whose package.lsc leaves `env?` out is
/// told so, and what to change.
#[test]
fn a_grant_to_a_package_that_does_not_declare_it_warns() {
    let files: Vec<(String, String)> = vec![
        (
            "app/package.lsc".into(),
            "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: [log, env]\n  deps: [\n    Dep(name: \"cache\", path: \"../cache\", grant: [env])\n  ]\n)\n"
                .into(),
        ),
        (
            "app/main.lsc".into(),
            "import cache\n\nfn main[log, env]():\n  _ <= log.out(cache.probe())\n".into(),
        ),
        (
            "cache/package.lsc".into(),
            "Package(\n  name: \"pacific/cache\"\n  version: \"0.1.0\"\n  capabilities: []\n)\n".into(),
        ),
        ("cache/cache.lsc".into(), UNDECLARED_HELPERS.into()),
    ];
    let (out, err) = runs("undeclared-optional-grant-warning", &files);
    assert_eq!(out, "absent\n");
    let want =
        "app/package.lsc:6:5: warning: `cache` never gets `env`: its package.lsc does not declare `env?` (";
    assert!(err.contains(want), "expected `{want}` in:\n{err}");
    assert!(err.contains("): declare it there for this grant to reach it"), "{err}");
    assert!(!err.contains("``"), "{err}");
}

/// `lsc check --lib` of a library with no `main`
/// that declares an optional capability (the `asWithheld` path) and has an
/// undeclared `env?` helper checks, and `lsc fix` of the repro package
/// checks too and changes nothing.
#[test]
fn a_library_and_lsc_fix_accept_an_undeclared_optional_use() {
    let manifest = "Package(name: \"pacific/store\", version: \"0.1.0\", capabilities: [fs?])\n";
    let store = "pub fn save[fs?]() -> str:\n  if fs != null: return \"saved\"\n  \"skipped\"\n";
    let dir = workspace(
        "undeclared-optional-lib",
        &[
            ("store/package.lsc", manifest),
            ("store/store.lsc", store),
            ("store/helpers.lsc", UNDECLARED_HELPERS),
        ],
    );
    lock_dir(&dir, "store");
    let checked = lsc(&dir, &["check", "--lib", "store"]);
    assert!(checked.status.success(), "lsc check --lib: {}", stderr(&checked));
    let main = "import helpers\n\nfn main[log]():\n  _ <= log.out(helpers.probe())\n";
    let dir = workspace(
        "undeclared-optional-fix",
        &[
            ("app/package.lsc", LOG_ONLY),
            ("app/main.lsc", main),
            ("app/helpers/helpers.lsc", UNDECLARED_HELPERS),
        ],
    );
    let fixed = lsc(&dir, &["fix", "app"]);
    assert!(fixed.status.success(), "lsc fix: {}", stderr(&fixed));
    assert_eq!(std::fs::read_to_string(dir.join("app/main.lsc")).unwrap(), main);
    assert_eq!(std::fs::read_to_string(dir.join("app/helpers/helpers.lsc")).unwrap(), UNDECLARED_HELPERS);
    assert_eq!(std::fs::read_to_string(dir.join("app/package.lsc")).unwrap(), LOG_ONLY);
}
