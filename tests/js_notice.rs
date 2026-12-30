//! A node build keeps the licence of each package it links
//! (compiler/lsc/js_notice.lsc): the root's `LICENSE`, a path dependency's, a
//! registry dependency's from its checked snapshot, and a `--dep lsc=<folder>`
//! stand-in's, each once, as a `/*!` comment after the code and before the
//! source map's comment. lsc/icons's carried licence is tests/lib_icons.rs's.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn write(path: PathBuf, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

/// A root package, `acme/app`, built from its folder as `.`, with a path
/// dependency, `acme/dep`; each with a LICENSE of its own.
#[test]
fn a_node_build_keeps_the_root_s_and_a_path_dependency_s_licence() {
    let top = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("js-notice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let app = top.join("app");
    write(
        app.join("package.lsc"),
        "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"dep\", path: \"../dep\")]\n)\n",
    );
    write(app.join("LICENSE"), "App licence\n\nCopyright (c) app's authors\n");
    write(app.join("main.lsc"), "import dep\n\nfn main[log]():\n  log(f'${dep.two()}')\n");
    let dep = top.join("dep");
    write(
        dep.join("package.lsc"),
        "Package(\n  name: \"acme/dep\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
    );
    write(dep.join("LICENSE"), "MIT License */ in the text\n");
    write(dep.join("dep.lsc"), "pub fn two() -> int: 2\n");
    let locked = lsc(&app, &["pkg", "lock", "."]);
    assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
    let built = lsc(&app, &["build", "--target", "node", "--main", ".", "-o", "out.mjs"]);
    assert!(built.status.success(), "build: {}{}", text(&built.stdout), text(&built.stderr));
    let js = std::fs::read_to_string(app.join("out.mjs")).unwrap();
    let root = "/*!\n * App licence\n *\n * Copyright (c) app's authors\n */\n";
    let theirs = "/*!\n * MIT License * / in the text\n */\n";
    assert_eq!(js.matches(root).count(), 1, "the root's licence, once:\n{js}");
    assert_eq!(js.matches(theirs).count(), 1, "the dependency's licence, once:\n{js}");
    let map = js.rfind("//# sourceMappingURL=").expect("the module names its source map");
    assert!(
        js.find(root).unwrap() < map && js.find(theirs).unwrap() < map,
        "a licence after the map's comment"
    );
    std::fs::remove_dir_all(&top).unwrap();
}

/// A registry dependency's licence is the `LICENSE` its checked snapshot
/// holds; a `--dep lsc=<folder>` stand-in's is the folder's own, not the
/// carried lib/<name>/LICENSE.
#[test]
fn a_node_build_keeps_a_registry_and_a_stand_in_dependency_s_licence() {
    let top =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("js-notice-more-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    write(
        top.join("reg/acme/util/1.0.0/package.lsc"),
        "Package(name: \"acme/util\", version: \"1.0.0\", capabilities: [], deps: [])\n",
    );
    write(top.join("reg/acme/util/1.0.0/u.lsc"), "pub fn two() -> int: 2\n");
    write(top.join("reg/acme/util/1.0.0/LICENSE"), "Util licence\n");
    write(
        top.join("app/package.lsc"),
        "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [Dep(name: \"util\", pkg: \"acme/util\", version: \"1.0\")])\n",
    );
    write(top.join("app/main.lsc"), "import util\n\nfn main[log]():\n  log(f'${util.two()}')\n");
    let run = |dir: &Path, args: &[&str]| {
        Command::new(lsc_test_compiler::path())
            .current_dir(dir)
            .env("LSC_CACHE", top.join("packages"))
            .args(args)
            .output()
            .unwrap()
    };
    let app = top.join("app");
    let locked = run(&app, &["pkg", "lock", "."]);
    assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
    let built = run(&app, &["build", "--target", "node", "--main", ".", "-o", "out.mjs"]);
    assert!(built.status.success(), "build: {}{}", text(&built.stdout), text(&built.stderr));
    let js = std::fs::read_to_string(app.join("out.mjs")).unwrap();
    assert_eq!(
        js.matches("/*!\n * Util licence\n */\n").count(),
        1,
        "the registry package's licence, once:\n{js}"
    );

    let stand = top.join("stand");
    write(stand.join("deps/lsc/greet/greet.lsc"), "pub fn hi() -> str: \"hi\"\n");
    write(stand.join("deps/lsc/LICENSE"), "Stand-in licence\n");
    write(stand.join("main.lsc"), "import lsc/greet\n\nfn main[log]():\n  log(greet.hi())\n");
    let built = run(
        &stand,
        &["build", "--target", "node", "--dep", "lsc=deps/lsc", "--main", "main.lsc", "-o", "out.mjs"],
    );
    assert!(built.status.success(), "build: {}{}", text(&built.stdout), text(&built.stderr));
    let js = std::fs::read_to_string(stand.join("out.mjs")).unwrap();
    assert_eq!(
        js.matches("/*!\n * Stand-in licence\n */\n").count(),
        1,
        "the stand-in's licence, once:\n{js}"
    );
    std::fs::remove_dir_all(&top).unwrap();
}

/// A path dependency whose LICENSE is not UTF-8 builds for node too, its
/// notice with U+FFFD for each invalid UTF-8 sequence, as a registry package's does.
/// Before, the build stopped: "cannot read
/// ../dep/LICENSE, the licence a JS build keeps".
#[test]
fn a_path_dependency_licence_that_is_not_utf8_ships_with_replacement_characters() {
    let top = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("js-notice-path-bytes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let app = top.join("app");
    write(
        app.join("package.lsc"),
        "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"dep\", path: \"../dep\")]\n)\n",
    );
    write(app.join("main.lsc"), "import dep\n\nfn main[log]():\n  log(f'${dep.two()}')\n");
    let dep = top.join("dep");
    write(
        dep.join("package.lsc"),
        "Package(\n  name: \"acme/dep\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
    );
    std::fs::write(dep.join("LICENSE"), b"Dep licence \xff\n").unwrap();
    write(dep.join("dep.lsc"), "pub fn two() -> int: 2\n");
    let locked = lsc(&app, &["pkg", "lock", "."]);
    assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
    let built = lsc(&app, &["build", "--target", "node", "--main", ".", "-o", "out.mjs"]);
    assert!(built.status.success(), "build: {}{}", text(&built.stdout), text(&built.stderr));
    let js = std::fs::read_to_string(app.join("out.mjs")).unwrap();
    assert_eq!(js.matches("/*!\n * Dep licence \u{FFFD}\n */\n").count(), 1, "the notice, once:\n{js}");
    std::fs::remove_dir_all(&top).unwrap();
}

/// A registry package whose LICENSE is not UTF-8 still builds, natively
/// and on node, and its notice still ships, with U+FFFD for each invalid UTF-8 sequence,
/// rather than stop every read of the program.
#[test]
fn a_registry_licence_that_is_not_utf8_ships_with_replacement_characters() {
    let top =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("js-notice-bytes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    write(
        top.join("reg/acme/util/1.0.0/package.lsc"),
        "Package(name: \"acme/util\", version: \"1.0.0\", capabilities: [], deps: [])\n",
    );
    write(top.join("reg/acme/util/1.0.0/u.lsc"), "pub fn two() -> int: 2\n");
    std::fs::write(top.join("reg/acme/util/1.0.0/LICENSE"), b"Licence \xff\n").unwrap();
    write(
        top.join("app/package.lsc"),
        "Package(name: \"acme/app\", version: \"0.1.0\", capabilities: [log], registry: \"../reg\", deps: [Dep(name: \"util\", pkg: \"acme/util\", version: \"1.0\")])\n",
    );
    write(top.join("app/main.lsc"), "import util\n\nfn main[log]():\n  log(f'${util.two()}')\n");
    let run = |dir: &Path, args: &[&str]| {
        Command::new(lsc_test_compiler::path())
            .current_dir(dir)
            .env("LSC_CACHE", top.join("packages"))
            .args(args)
            .output()
            .unwrap()
    };
    let app = top.join("app");
    let locked = run(&app, &["pkg", "lock", "."]);
    assert!(locked.status.success(), "lsc pkg lock: {}", text(&locked.stderr));
    let native = run(&app, &["build", ".", "-o", "app"]);
    assert!(native.status.success(), "native build: {}", text(&native.stderr));
    let built = run(&app, &["build", "--target", "node", "--main", ".", "-o", "out.mjs"]);
    assert!(built.status.success(), "node build: {}{}", text(&built.stdout), text(&built.stderr));
    let js = std::fs::read_to_string(app.join("out.mjs")).unwrap();
    assert_eq!(js.matches("/*!\n * Licence \u{FFFD}\n */\n").count(), 1, "the notice, once:\n{js}");
    std::fs::remove_dir_all(&top).unwrap();
}
