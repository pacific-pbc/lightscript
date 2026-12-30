//! The help under "`import json` names no module" follows where imports
//! resolve: the packages lsc carries, the folders of an
//! explicit `--dep lsc=<dir>`, or a package.lsc; with none of those, the
//! folder lsc finds near the root folder. These tests compare the
//! selected help; cases with an explicit subsequent run also exercise the
//! indicated fix.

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

fn helps(output: &Output) -> Vec<String> {
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("`import json` names no module"), "{stderr}");
    stderr.lines().filter_map(|l| l.strip_prefix("  help: ")).map(str::to_string).collect()
}

fn workspace(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("import-help").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const MAIN: &str = "import json\n\nfn main():\n  print(json.one())\n";
const FIXED: &str = "import lsc/json\n\nfn main():\n  print(json.one())\n";
const ONE: &str = "pub fn one() -> int:\n  1\n";

#[test]
fn with_no_flag_the_help_names_the_package_lsc_carries() {
    let dir = workspace("carried");
    write(&dir.join("main.lsc"), MAIN);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "main.lsc"])),
        [
            "lsc carries the package `lsc/json`: write `import lsc/json`; `lsc fix <file>` makes this edit",
            "or make a folder the dependency `json`: `--dep json=<dir>` on the `lsc` command line",
        ]
    );
}

#[test]
fn with_dep_lsc_the_help_names_json_only_if_the_folder_holds_it() {
    let dir = workspace("dep-lsc");
    write(&dir.join("main.lsc"), MAIN);
    write(&dir.join("fixed.lsc"), FIXED);
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    write(&dir.join("full/json/json.lsc"), ONE);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "--dep", "lsc=empty", "main.lsc"])),
        [
            "a directory `json/` beside the sources is a module; `--dep json=<dir>` on the `lsc` command line, or `Dep(name: \"json\", path: \"<dir>\")` in a deps.lsc beside the sources, makes a folder the dependency `json`"
        ]
    );
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "--dep", "lsc=full", "main.lsc"])),
        [
            "`lsc/` holds `json`: write `import lsc/json`",
            "or make a folder the dependency `json`: `--dep json=<dir>` on the `lsc` command line",
        ]
    );
    let fixed = lsc(&dir, &["run", "--dev", "--dep", "lsc=full", "fixed.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn under_package_lsc_the_help_names_the_carried_package_then_the_dep_form() {
    let dir = workspace("manifest");
    write(&dir.join("app/main.lsc"), MAIN);
    write(&dir.join("app/package.lsc"), "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n)\n");
    // A package.lsc that names no `lsc/...` dependency sees the packages
    // lsc carries, so the help names `lsc/json`.
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "app/"])),
        ["lsc carries the package `lsc/json`: write `import lsc/json`"]
    );
    // With its own `lsc/` folder it sees none, and the help names the
    // dependency form.
    write(&dir.join("app/lsc/other/o.lsc"), ONE);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "app/"])),
        [
            "a directory `json/` beside the sources is a module; package.lsc makes a folder with its own package.lsc the dependency `json`: `deps: [Dep(name: \"json\", path: \"<dir>\")]`, then `lsc pkg lock`"
        ]
    );
    std::fs::remove_dir_all(dir.join("app/lsc")).unwrap();
    // The fix: a folder with its own package.lsc, listed as `Dep`, then lock.
    write(&dir.join("jlib/json.lsc"), ONE);
    write(&dir.join("jlib/package.lsc"), "Package(\n  name: \"me/jlib\"\n  version: \"0.1.0\"\n)\n");
    write(
        &dir.join("app/package.lsc"),
        "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n  deps: [Dep(name: \"json\", path: \"../jlib\")]\n)\n",
    );
    let lock = lsc(&dir, &["pkg", "lock", "app/"]);
    assert!(lock.status.success(), "{}", text(&lock.stderr));
    let run = lsc(&dir, &["run", "--dev", "app/"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1\n");
}

#[test]
fn with_the_roots_own_lsc_folder_the_help_names_its_folders() {
    let dir = workspace("root-lsc");
    write(&dir.join("app/main.lsc"), MAIN);
    write(&dir.join("app/lsc/json/json.lsc"), ONE);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "app/main.lsc"])),
        [
            "`lsc/` holds `json`: write `import lsc/json`",
            "or make a folder the dependency `json`: `--dep json=<dir>` on the `lsc` command line",
        ]
    );
    write(&dir.join("app/main.lsc"), FIXED);
    let fixed = lsc(&dir, &["run", "--dev", "app/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn a_dependencys_lsc_folder_names_only_the_dep_flag() {
    // A dependency's own `lsc/` turns off the packages lsc carries, and an
    // import from the root does not resolve in it: `import lsc/json` fails
    // there, so the help names only `--dep json=<dir>`, and that fix runs.
    let dir = workspace("dep-lsc-folder");
    write(&dir.join("app/main.lsc"), MAIN);
    write(&dir.join("app/fixed.lsc"), FIXED);
    write(&dir.join("vendor/lsc/json/json.lsc"), ONE);
    write(&dir.join("vendor/extra.lsc"), ONE);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "--dep", "extra=vendor", "app/main.lsc"])),
        [
            "a directory `json/` beside the sources is a module; `--dep json=<dir>` on the `lsc` command line, or `Dep(name: \"json\", path: \"<dir>\")` in a deps.lsc beside the sources, makes a folder the dependency `json`"
        ]
    );
    let carried = lsc(&dir, &["run", "--dev", "--dep", "extra=vendor", "app/fixed.lsc"]);
    assert!(!carried.status.success(), "`import lsc/json` resolved: the help should name it");
    let fixed = lsc(
        &dir,
        &["run", "--dev", "--dep", "extra=vendor", "--dep", "json=vendor/lsc/json", "app/main.lsc"],
    );
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

/// The stderr of a check that failed at an import that names no module.
fn no_module(output: &Output, import: &str) -> Vec<String> {
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains(&format!("`import {import}` names no module")), "{stderr}");
    stderr.lines().filter_map(|l| l.strip_prefix("  help: ")).map(str::to_string).collect()
}

const GUARD: &str = "import cicore\n\nfn main():\n  print(cicore.one())\n";

#[test]
fn a_readme_that_gives_the_dep_flag_names_the_deps_lsc_entry() {
    // The tooling sprint of Nov 16 2026: a tool's tests run with plain
    // `lsc test tools/<t>` lack the --dep its README lists. The help names
    // the README's flag and the deps.lsc line that makes it unneeded, and
    // each runs; given both ways, the flag and the list agree.
    let dir = workspace("readme-dep");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("tools/core/core.lsc"), ONE);
    write(&dir.join("tools/guard/main.lsc"), GUARD);
    write(
        &dir.join("tools/guard/README.md"),
        "# guard\n\n```sh\nlsc test --dep cicore=tools/core tools/guard\n```\n",
    );
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "tools/guard/main.lsc"]), "cicore"),
        [
            "`tools/guard/README.md` gives `--dep cicore=tools/core`: add `Dep(name: \"cicore\", path: \"../core\")` to `tools/guard/deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=tools/core` on the `lsc` command line",
        ]
    );
    let flag = lsc(&dir, &["run", "--dev", "--dep", "cicore=tools/core", "tools/guard/main.lsc"]);
    assert!(flag.status.success(), "{}", text(&flag.stderr));
    write(&dir.join("tools/guard/deps.lsc"), "[\n  Dep(name: \"cicore\", path: \"../core\")\n]\n");
    for args in [
        &["run", "--dev", "tools/guard/main.lsc"][..],
        &["run", "--dev", "--dep", "cicore=tools/core", "tools/guard/main.lsc"][..],
    ] {
        let fixed = lsc(&dir, args);
        assert!(fixed.status.success(), "{args:?}: {}", text(&fixed.stderr));
        assert_eq!(text(&fixed.stdout), "1\n");
    }
}

#[test]
fn a_directory_in_a_folder_above_names_that_folder() {
    // A check of one folder of a bigger program: `model/` is beside the
    // program's sources in `app`, not beside `app/live`'s.
    let dir = workspace("above-dir");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/model.lsc"), ONE);
    write(&dir.join("app/live/main.lsc"), "import model\n\nfn main():\n  print(model.one())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "app/live/main.lsc"]), "model"),
        [
            "`app/model/` is in `app`, above the root folder `app/live`, where imports resolve: if this file is part of a program in `app`, run the same command on that program, with `app/` in place of the file and the same flags; else add `Dep(name: \"model\", path: \"../model\")` to `app/live/deps.lsc`",
            "or give `--dep model=app/model` on the `lsc` command line",
        ]
    );
    // `lsc run` with its flags gets the same help: it names the folder
    // to give in place of the file, and keeps the command and the flags.
    assert_eq!(
        no_module(&lsc(&dir, &["run", "--dev", "app/live/main.lsc"]), "model"),
        no_module(&lsc(&dir, &["check", "--dev", "app/live/main.lsc"]), "model")
    );
    write(&dir.join("app/live/deps.lsc"), "[\n  Dep(name: \"model\", path: \"../model\")\n]\n");
    let fixed = lsc(&dir, &["run", "--dev", "app/live/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn with_nothing_near_the_help_is_the_general_one() {
    let dir = workspace("nothing-near");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/main.lsc"), GUARD);
    write(&dir.join("README.md"), "lsc run --dep cicore=nowhere app/main.lsc\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "app/main.lsc"]), "cicore"),
        [
            "a directory `cicore/` beside the sources is a module; `--dep cicore=<dir>` on the `lsc` command line, or `Dep(name: \"cicore\", path: \"<dir>\")` in a deps.lsc beside the sources, makes a folder the dependency `cicore`"
        ]
    );
}

#[test]
fn a_readme_flag_resolves_from_a_folder_above_without_git() {
    // A copy with no `.git` (a build host's upload): the README's path is
    // from the folder it is run in, found on the way up.
    let dir = workspace("readme-no-git");
    write(&dir.join("tools/core/core.lsc"), ONE);
    write(&dir.join("tools/guard/main.lsc"), GUARD);
    write(
        &dir.join("tools/guard/README.md"),
        "Run `lsc run --dep cicore=tools/core tools/guard/main.lsc`.\n",
    );
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "tools/guard/main.lsc"]), "cicore"),
        [
            "`tools/guard/README.md` gives `--dep cicore=tools/core`: add `Dep(name: \"cicore\", path: \"../core\")` to `tools/guard/deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=tools/core` on the `lsc` command line",
        ]
    );
}

/// The program in tools/po: its deps.lsc lists `pickhost`, and its module
/// `core` uses it, so `lsc check tools/po/` passes while a check of
/// tools/po/core/adopt.lsc alone finds no `pickhost`.
fn po_program(dir: &Path) {
    write(&dir.join("tools/pick/fleet/fleet.lsc"), ONE);
    write(&dir.join("tools/po/deps.lsc"), "[\n  Dep(name: \"pickhost\", path: \"../pick/fleet\")\n]\n");
    write(&dir.join("tools/po/main.lsc"), "import core\n\nfn main():\n  print(core.two())\n");
    write(
        &dir.join("tools/po/core/adopt.lsc"),
        "import pickhost\n\npub fn two() -> int:\n  pickhost.one().add(1, saturate)\n",
    );
}

const PO_HELP: [&str; 2] = [
    "`tools/po/core` is inside `tools/po`, whose deps.lsc lists `pickhost`, and a program's imports resolve from its own root folder: run the same command on that program, with `tools/po/` in place of the file and the same flags, not one file or folder of it alone",
    "or give `--dep pickhost=tools/pick/fleet` on the `lsc` command line",
];

#[test]
fn a_file_under_a_folder_whose_deps_lsc_lists_the_import_names_that_program() {
    // `lsc check --dev --lib tools/po/core/adopt.lsc`, whose `import
    // pickhost` tools/po/deps.lsc lists: the file is part of the program in
    // tools/po, so the help names that program, and the flag the entry
    // gives. No `.git`: a list is no guess.
    let dir = workspace("deps-above");
    po_program(&dir);
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "--lib", "tools/po/core/adopt.lsc"]), "pickhost"),
        PO_HELP
    );
    // The same help under `lsc run`, which the wording fits too.
    assert_eq!(no_module(&lsc(&dir, &["run", "--dev", "tools/po/core/adopt.lsc"]), "pickhost"), PO_HELP);
    // Both of its advices work: the same command, with the same flags, on
    // the program it names checks, and so does the file with the flag.
    let program = lsc(&dir, &["check", "--dev", "--lib", "tools/po/"]);
    assert!(program.status.success(), "{}", text(&program.stderr));
    let flagged = lsc(
        &dir,
        &["check", "--dev", "--lib", "--dep", "pickhost=tools/pick/fleet", "tools/po/core/adopt.lsc"],
    );
    assert!(flagged.status.success(), "{}", text(&flagged.stderr));
}

#[test]
fn a_deps_lsc_above_wins_over_a_readme_flag() {
    // A README in the root folder that gives a `--dep` for the same name:
    // the list above is evidence of the program the file is in, so its help
    // comes first.
    let dir = workspace("deps-above-readme");
    po_program(&dir);
    write(
        &dir.join("tools/po/core/README.md"),
        "Run `lsc check --dep pickhost=tools/pick/fleet tools/po/core`.\n",
    );
    assert_eq!(no_module(&lsc(&dir, &["check", "--lib", "tools/po/core/adopt.lsc"]), "pickhost"), PO_HELP);
}

#[test]
fn a_stale_deps_lsc_entry_gives_no_dep_flag() {
    // tools/po's deps.lsc lists `pickhost` at a folder that is not there:
    // the help still names the program, but gives no `--dep` naming the
    // missing folder, as the README rule checks its folder.
    let dir = workspace("deps-above-stale");
    po_program(&dir);
    std::fs::remove_dir_all(dir.join("tools/pick")).unwrap();
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "tools/po/core/adopt.lsc"]), "pickhost"),
        [PO_HELP[0]]
    );
}

#[test]
fn a_root_folder_with_its_own_deps_lsc_keeps_the_general_help() {
    // tools/po/core is a program of its own (its own deps.lsc, without
    // `pickhost`): the dependency goes in that list, so no program above is
    // named.
    let dir = workspace("deps-own");
    po_program(&dir);
    write(&dir.join("tools/po/core/deps.lsc"), "[]\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "tools/po/core/adopt.lsc"]), "pickhost"),
        [general("pickhost")]
    );
}

#[test]
fn a_nearer_deps_lsc_without_the_name_stops_the_walk() {
    // tools/po/probe is a nested program whose deps.lsc lists something
    // else; tools/po's list names `pickhost`, but tools/po is another
    // program, so the help is the general one, not "check tools/po".
    let dir = workspace("deps-nested");
    po_program(&dir);
    write(&dir.join("tools/other/other.lsc"), ONE);
    write(&dir.join("tools/po/probe/deps.lsc"), "[\n  Dep(name: \"other\", path: \"../../other\")\n]\n");
    write(&dir.join("tools/po/probe/sub/s.lsc"), "import pickhost\n\npub fn s() -> int:\n  pickhost.one()\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "tools/po/probe/sub/s.lsc"]), "pickhost"),
        [general("pickhost")]
    );
}

#[test]
fn one_file_of_a_module_named_alone_names_its_program() {
    // `lsc check app/model/a.lsc`, where a.lsc imports `model/b` as the
    // program in `app` does: the root folder is the module itself.
    let dir = workspace("module-alone");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/b/b.lsc"), ONE);
    write(&dir.join("app/model/a.lsc"), "import model/b\n\nfn main():\n  print(b.one())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "app/model/a.lsc"]), "model/b"),
        [
            "`app/model` is the module `model` of a program in `app`, whose imports resolve there: run the same command on that program, with `app/` in place of the file and the same flags, not one file of `model/` alone"
        ]
    );
}

/// The general help, which a check gives where lsc finds nothing near.
fn general(name: &str) -> String {
    format!(
        "a directory `{name}/` beside the sources is a module; `--dep {name}=<dir>` on the `lsc` command line, or `Dep(name: \"{name}\", path: \"<dir>\")` in a deps.lsc beside the sources, makes a folder the dependency `{name}`"
    )
}

#[test]
fn a_dependencys_file_keeps_the_dependency_help() {
    // `cal/` is one folder above the root folder `app`, but the import is in
    // the dependency `lib1`'s file: the help names the dependency's and root
    // folder's lists, as tests/toolchain_friction.rs's
    // `deps_lsc_is_a_list_wherever_it_is_named`.
    let dir = workspace("dependency-file");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("cal/cal.lsc"), ONE);
    write(&dir.join("lib1/l.lsc"), "import cal\n\npub fn n() -> int: cal.one()\n");
    write(&dir.join("app/main.lsc"), "import lib1\n\nfn main():\n  print(lib1.n())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "--dep", "lib1=lib1", "app/main.lsc"]), "cal"),
        [
            "`lib1/l.lsc` is a file of the dependency in `lib1`: add `Dep(name: \"cal\", path: \"<dir>\")` to `lib1/deps.lsc` (or to `app/deps.lsc`)",
            "or give `--dep cal=<dir>` on the `lsc` command line",
        ]
    );
    // When `lib1` has a `package.lsc`, adding `lib1/deps.lsc` would be refused
    // as a mixed manifest; the help must point only at `app/deps.lsc` and `--dep`.
    write(&dir.join("lib1/package.lsc"), "Package(\n  name: \"me/lib1\"\n  version: \"0.1.0\"\n)\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "--dep", "lib1=lib1", "app/main.lsc"]), "cal"),
        [
            "`lib1/l.lsc` is a file of the dependency in `lib1` (which has a package.lsc): add `Dep(name: \"cal\", path: \"<dir>\")` to `app/deps.lsc`",
            "or give `--dep cal=<dir>` on the `lsc` command line",
        ]
    );
}

#[test]
fn a_file_named_from_its_own_folder_gets_the_readme_help() {
    // `cd tools/guard && lsc check main.lsc`: the root folder is the working
    // directory, and the README's path is from the folder that holds `.git`.
    let dir = workspace("readme-here");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("tools/core/core.lsc"), ONE);
    write(&dir.join("tools/guard/main.lsc"), GUARD);
    write(&dir.join("tools/guard/README.md"), "lsc run --dep cicore=tools/core tools/guard/main.lsc\n");
    let here = dir.join("tools/guard");
    assert_eq!(
        no_module(&lsc(&here, &["check", "--dev", "main.lsc"]), "cicore"),
        [
            "`README.md` gives `--dep cicore=tools/core`: add `Dep(name: \"cicore\", path: \"../core\")` to `deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=../core` on the `lsc` command line",
        ]
    );
    write(&here.join("deps.lsc"), "[\n  Dep(name: \"cicore\", path: \"../core\")\n]\n");
    let fixed = lsc(&here, &["run", "--dev", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn a_folder_above_counts_only_inside_the_checkout_and_near() {
    // `cicore/` above the folder that holds `.git` is outside the checkout,
    // and `repo/cicore/` is 4 folders above `repo/a/b/c/d`, past the 3 the
    // help looks: neither is named, and the general help stays.
    let dir = workspace("above-far");
    std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
    write(&dir.join("cicore/core.lsc"), ONE);
    write(&dir.join("repo/cicore/core.lsc"), ONE);
    write(&dir.join("repo/a/b/c/d/main.lsc"), GUARD);
    write(&dir.join("repo/app/main.lsc"), GUARD);
    for source in ["repo/a/b/c/d/main.lsc", "repo/app/main.lsc"] {
        let want: Vec<String> = if source == "repo/app/main.lsc" {
            vec![
                "`repo/cicore/` is in `repo`, above the root folder `repo/app`, where imports resolve: if this file is part of a program in `repo`, run the same command on that program, with `repo/` in place of the file and the same flags; else add `Dep(name: \"cicore\", path: \"../cicore\")` to `repo/app/deps.lsc`".to_string(),
                "or give `--dep cicore=repo/cicore` on the `lsc` command line".to_string(),
            ]
        } else {
            vec![general("cicore")]
        };
        assert_eq!(no_module(&lsc(&dir, &["check", "--dev", source]), "cicore"), want, "{source}");
    }
    std::fs::remove_dir_all(dir.join("repo/cicore")).unwrap();
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "repo/app/main.lsc"]), "cicore"),
        [general("cicore")]
    );
}

#[test]
fn a_readme_is_read_at_most_8_folders_up() {
    // No `.git`: the README 8 folders above the root folder is read, and
    // the one 9 folders above is not.
    let dir = workspace("readme-cap");
    write(&dir.join("core/core.lsc"), ONE);
    write(&dir.join("README.md"), "lsc run --dep cicore=core x\n");
    write(&dir.join("a/b/c/d/e/f/g/h/main.lsc"), GUARD);
    write(&dir.join("a/b/c/d/e/f/g/h/i/main.lsc"), GUARD);
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "a/b/c/d/e/f/g/h/main.lsc"]), "cicore"),
        [
            "`README.md` gives `--dep cicore=core`: add `Dep(name: \"cicore\", path: \"../../../../../../../../core\")` to `a/b/c/d/e/f/g/h/deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=core` on the `lsc` command line",
        ]
    );
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "a/b/c/d/e/f/g/h/i/main.lsc"]), "cicore"),
        [general("cicore")]
    );
}

#[test]
fn a_readme_wins_and_its_path_is_from_the_checkout_first() {
    // The README names `core`, which is both `core/` beside `.git` and
    // `app/core/`: the checkout's is taken. The README wins over the
    // folder `cicore/` above.
    let dir = workspace("readme-order");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("core/core.lsc"), ONE);
    write(&dir.join("app/core/core.lsc"), ONE);
    write(&dir.join("cicore/core.lsc"), ONE);
    write(&dir.join("app/main.lsc"), GUARD);
    write(&dir.join("app/README.md"), "(`lsc run --dep=cicore=core)` from the top)\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "app/main.lsc"]), "cicore"),
        [
            "`app/README.md` gives `--dep cicore=core`: add `Dep(name: \"cicore\", path: \"../core\")` to `app/deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=core` on the `lsc` command line",
        ]
    );
}

#[test]
fn a_folder_above_counts_up_to_3_folders_and_needs_a_checkout() {
    // Inside a checkout, `cicore/` 3 folders above the root folder is named.
    let dir = workspace("above-three");
    std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
    write(&dir.join("repo/cicore/core.lsc"), ONE);
    write(&dir.join("repo/a/b/c/main.lsc"), GUARD);
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "repo/a/b/c/main.lsc"]), "cicore"),
        [
            "`repo/cicore/` is in `repo`, above the root folder `repo/a/b/c`, where imports resolve: if this file is part of a program in `repo`, run the same command on that program, with `repo/` in place of the file and the same flags; else add `Dep(name: \"cicore\", path: \"../../../cicore\")` to `repo/a/b/c/deps.lsc`",
            "or give `--dep cicore=repo/cicore` on the `lsc` command line",
        ]
    );
    // With no `.git` within reach (deep enough that the repo's own is
    // further up than the walk), the same folder is not named.
    let dir = workspace("above-no-git");
    write(&dir.join("a/b/c/d/e/f/g/x/cicore/core.lsc"), ONE);
    write(&dir.join("a/b/c/d/e/f/g/x/app/main.lsc"), GUARD);
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "a/b/c/d/e/f/g/x/app/main.lsc"]), "cicore"),
        [general("cicore")]
    );
}

#[test]
fn with_an_lsc_folder_in_play_lscs_own_help_stands() {
    // `--dep lsc=empty` ("folder"): a README's `--dep json=<dir>` is not
    // named, since the near help is for the carried packages' case.
    let dir = workspace("near-lsc-folder");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    write(&dir.join("vendor/json/json.lsc"), ONE);
    write(&dir.join("app/main.lsc"), MAIN);
    write(&dir.join("app/README.md"), "lsc run --dep json=vendor/json app/main.lsc\n");
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "--dep", "lsc=empty", "app/main.lsc"])),
        [general("json")]
    );
    // A dependency's own `lsc/` folder ("unresolved"): the same.
    write(&dir.join("dep/lsc/keep/k.lsc"), ONE);
    write(&dir.join("dep/extra.lsc"), ONE);
    assert_eq!(
        helps(&lsc(&dir, &["check", "--dev", "--dep", "extra=dep", "app/main.lsc"])),
        [general("json")]
    );
}

#[test]
fn through_a_linked_root_folder_the_paths_are_the_file_systems() {
    // `alias` links to `nested/app`, so the README's `lib` (from the folder
    // that holds `.git`) is `../../lib` from the folder the file system
    // finds, as deps.lsc reads it; an absolute README path is read as it is,
    // not from a base folder. A README path through the link, relative or
    // absolute, resolves through the file system: `alias/../lib` is
    // `nested/lib`, not `lib`.
    let dir = workspace("linked-root");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("lib/core.lsc"), ONE);
    write(&dir.join("nested/lib/core.lsc"), "pub fn one() -> int:\n  2\n");
    write(&dir.join("nested/app/main.lsc"), GUARD);
    write(&dir.join("nested/app/README.md"), "lsc run --dep cicore=lib nested/app/main.lsc\n");
    std::os::unix::fs::symlink("nested/app", dir.join("alias")).unwrap();
    let want = [
        "`nested/app/README.md` gives `--dep cicore=lib`: add `Dep(name: \"cicore\", path: \"../../lib\")` to `alias/deps.lsc`, so no command needs the flag",
        "or give `--dep cicore=lib` on the `lsc` command line",
    ];
    assert_eq!(no_module(&lsc(&dir, &["check", "--dev", "alias/main.lsc"]), "cicore"), want);
    write(&dir.join("nested/app/README.md"), "lsc run --dep cicore=alias/../lib x\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "alias/main.lsc"]), "cicore"),
        [
            "`nested/app/README.md` gives `--dep cicore=alias/../lib`: add `Dep(name: \"cicore\", path: \"../lib\")` to `alias/deps.lsc`, so no command needs the flag",
            "or give `--dep cicore=nested/lib` on the `lsc` command line",
        ]
    );
    // The README's grammar ends a path at a space or quote, so the absolute
    // forms run only where the checkout's path has none.
    let real = dir.canonicalize().unwrap();
    if readme_can_spell(&real) {
        write(&dir.join("nested/app/README.md"), &format!("lsc run --dep cicore={}/lib x\n", real.display()));
        let helps = no_module(&lsc(&dir, &["check", "--dev", "alias/main.lsc"]), "cicore");
        assert!(helps[0].contains("path: \"../../lib\")` to `alias/deps.lsc`"), "{helps:?}");
        assert_eq!(helps[1], want[1]);
        write(
            &dir.join("nested/app/README.md"),
            &format!("lsc run --dep cicore={}/alias/../lib x\n", real.display()),
        );
        let helps = no_module(&lsc(&dir, &["check", "--dev", "alias/main.lsc"]), "cicore");
        assert!(helps[0].contains("path: \"../lib\")` to `alias/deps.lsc`"), "{helps:?}");
        assert_eq!(helps[1], "or give `--dep cicore=nested/lib` on the `lsc` command line");
    }
    write(&dir.join("alias/deps.lsc"), "[\n  Dep(name: \"cicore\", path: \"../lib\")\n]\n");
    let fixed = lsc(&dir, &["run", "--dev", "alias/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "2\n");
}

/// Whether a README's `--dep name=<dir>` can spell `path`: its grammar
/// (`depFlagPath`) ends a path at a space, tab, quote, backtick or `)`.
fn readme_can_spell(path: &Path) -> bool {
    !path.display().to_string().contains([' ', '\t', '"', '\'', '`', ')'])
}

/// `word` as lsc's `runShellWord` gives it: as it is where it needs no
/// shell quoting, else in single quotes.
fn shell_word(word: &str) -> String {
    let plain = word.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-+@%,:=".contains(&c));
    if !word.is_empty() && plain { word.to_string() } else { format!("'{}'", word.replace('\'', "'\\''")) }
}

/// The `Dep(...)` entry a help line gives, as written there.
fn dep_entry(help: &str) -> String {
    let start = help.find("`Dep(").unwrap() + 1;
    let end = start + help[start..].find(")`").unwrap() + 1;
    help[start..end].to_string()
}

#[test]
fn a_linked_folder_above_is_a_dependency_not_a_module() {
    // `app/model` links to `vendor/model`: lsc refuses a linked module
    // folder, so the help names it as a dependency, not as part of a
    // program in `app`; the entry it gives runs.
    let dir = workspace("linked-above");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("vendor/model/m.lsc"), ONE);
    write(&dir.join("app/live/main.lsc"), "import model\n\nfn main():\n  print(model.one())\n");
    std::os::unix::fs::symlink("../vendor/model", dir.join("app/model")).unwrap();
    let helps = no_module(&lsc(&dir, &["check", "--dev", "app/live/main.lsc"]), "model");
    assert_eq!(
        helps,
        [
            "`app/model/` resolves to `vendor/model/`: add `Dep(name: \"model\", path: \"../../vendor/model\")` to `app/live/deps.lsc`",
            "or give `--dep model=vendor/model` on the `lsc` command line",
        ]
    );
    write(&dir.join("app/live/deps.lsc"), &format!("[\n  {}\n]\n", dep_entry(&helps[0])));
    let fixed = lsc(&dir, &["run", "--dev", "app/live/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn a_link_above_to_the_root_folder_leaves_the_general_help() {
    // `app/model` links to `live`, the root folder itself: it is no module
    // of a program in `app`, and no folder to depend on.
    let dir = workspace("linked-root-alias");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/live/main.lsc"), "import model\n\nfn main():\n  print(model.one())\n");
    std::os::unix::fs::symlink("live", dir.join("app/model")).unwrap();
    assert_eq!(no_module(&lsc(&dir, &["check", "--dev", "app/live/main.lsc"]), "model"), [general("model")]);
}

#[test]
fn a_dep_entry_spells_quotes_and_backslashes_as_lightscript() {
    // A link can resolve to a folder whose name holds `"` and `\`: the
    // entry is a LightScript string literal, and applied, it loads that
    // folder, from a README and from a folder above alike.
    let dir = workspace("quoted-entry");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("we\"ird\\x/core/core.lsc"), "pub fn one() -> int:\n  3\n");
    write(&dir.join("we\"ird\\x/model/m.lsc"), "pub fn one() -> int:\n  4\n");
    write(&dir.join("tools/guard/main.lsc"), "import core\n\nfn main():\n  print(core.one())\n");
    std::os::unix::fs::symlink("../we\"ird\\x/core", dir.join("tools/linkcore")).unwrap();
    write(&dir.join("tools/guard/README.md"), "lsc test --dep core=tools/linkcore tools/guard\n");
    let helps = no_module(&lsc(&dir, &["check", "--dev", "tools/guard/main.lsc"]), "core");
    assert!(helps[0].contains(r#"path: "../../we\"ird\\x/core")"#), "{helps:?}");
    write(&dir.join("tools/guard/deps.lsc"), &format!("[\n  {}\n]\n", dep_entry(&helps[0])));
    let fixed = lsc(&dir, &["run", "--dev", "tools/guard/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "3\n");

    write(&dir.join("app/live/main.lsc"), "import model\n\nfn main():\n  print(model.one())\n");
    std::os::unix::fs::symlink("../we\"ird\\x/model", dir.join("app/model")).unwrap();
    let helps = no_module(&lsc(&dir, &["check", "--dev", "app/live/main.lsc"]), "model");
    assert!(helps[0].contains(r#"path: "../../we\"ird\\x/model")"#), "{helps:?}");
    assert_eq!(helps[1], "or give `--dep 'model=we\"ird\\x/model'` on the `lsc` command line");
    write(&dir.join("app/live/deps.lsc"), &format!("[\n  {}\n]\n", dep_entry(&helps[0])));
    let fixed = lsc(&dir, &["run", "--dev", "app/live/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "4\n");
}

#[test]
fn a_module_checked_from_its_own_folder_names_its_program() {
    let dir = workspace("module-here");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/b/b.lsc"), ONE);
    write(&dir.join("app/model/a.lsc"), "import model/b\n\nfn main():\n  print(b.one())\n");
    assert_eq!(
        no_module(&lsc(&dir.join("app/model"), &["check", "--dev", "a.lsc"]), "model/b"),
        [
            "`.` is the module `model` of a program in `..`, whose imports resolve there: run the same command on that program, with `../` in place of the file and the same flags, not one file of `model/` alone"
        ]
    );
}

#[test]
fn a_flag_with_a_space_is_quoted_for_the_shell() {
    let dir = workspace("space-path");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("my app;x/core/core.lsc"), ONE);
    write(&dir.join("my app;x/live/main.lsc"), "import core\n\nfn main():\n  print(core.one())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "my app;x/live/main.lsc"]), "core"),
        [
            "`my app;x/core/` is in `my app;x`, above the root folder `my app;x/live`, where imports resolve: if this file is part of a program in `my app;x`, run the same command on that program, with `'my app;x/'` in place of the file and the same flags; else add `Dep(name: \"core\", path: \"../core\")` to `my app;x/live/deps.lsc`",
            "or give `--dep 'core=my app;x/core'` on the `lsc` command line",
        ]
    );
    let fixed = lsc(&dir, &["run", "--dev", "--dep", "core=my app;x/core", "my app;x/live/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn a_readme_flag_with_a_space_is_quoted_for_the_shell() {
    // The README's `core` is from `my app`, a folder above the root folder:
    // the flag the help gives is one shell word.
    let dir = workspace("space-readme");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("my app/core/core.lsc"), ONE);
    write(&dir.join("my app/live/main.lsc"), "import core\n\nfn main():\n  print(core.one())\n");
    write(&dir.join("my app/live/README.md"), "lsc run --dep core=core live/main.lsc\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "my app/live/main.lsc"]), "core"),
        [
            "`my app/live/README.md` gives `--dep core=core`: add `Dep(name: \"core\", path: \"../core\")` to `my app/live/deps.lsc`, so no command needs the flag",
            "or give `--dep 'core=my app/core'` on the `lsc` command line",
        ]
    );
    let fixed = lsc(&dir, &["run", "--dev", "--dep", "core=my app/core", "my app/live/main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

#[test]
fn a_dependencys_listed_path_with_a_space_resolves_transitively() {
    // A dependency's own deps.lsc listing `cal` at `../my cal` (with a
    // space) is read transitively from `lib1/`.
    let dir = workspace("space-dependency");
    write(&dir.join("my cal/cal.lsc"), ONE);
    write(&dir.join("lib1/l.lsc"), "import cal\n\npub fn n() -> int: cal.one()\n");
    write(&dir.join("lib1/deps.lsc"), "[\n  Dep(name: \"cal\", path: \"../my cal\")\n]\n");
    write(&dir.join("app/deps.lsc"), "[\n  Dep(name: \"lib1\", path: \"../lib1\")\n]\n");
    write(&dir.join("app/main.lsc"), "import lib1\n\nfn main():\n  print(lib1.n())\n");
    let check = lsc(&dir, &["check", "--dev", "app/main.lsc"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    let ran = lsc(&dir, &["run", "--dev", "app/main.lsc"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "1\n");
}

#[test]
fn a_dependencys_listed_path_with_quotes_resolves_transitively() {
    // A dependency's own deps.lsc listing `cal` at `../we"ird\x` is read
    // transitively from `lib1/`, and removing `lib1/deps.lsc` points the
    // help at `lib1/deps.lsc` (or `app/deps.lsc`).
    let dir = workspace("quoted-dependency");
    write(&dir.join("we\"ird\\x/cal.lsc"), ONE);
    write(&dir.join("lib1/l.lsc"), "import cal\n\npub fn n() -> int: cal.one()\n");
    write(&dir.join("lib1/deps.lsc"), "[\n  Dep(name: \"cal\", path: \"../we\\\"ird\\\\x\")\n]\n");
    let lib1 = "Dep(name: \"lib1\", path: \"../lib1\")";
    write(&dir.join("app/deps.lsc"), &format!("[\n  {lib1}\n]\n"));
    write(&dir.join("app/main.lsc"), "import lib1\n\nfn main():\n  print(lib1.n())\n");
    let ran = lsc(&dir, &["run", "--dev", "app/main.lsc"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "1\n");
    std::fs::remove_file(dir.join("lib1/deps.lsc")).unwrap();
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--dev", "app/main.lsc"]), "cal"),
        [
            "`lib1/l.lsc` is a file of the dependency in `lib1`: add `Dep(name: \"cal\", path: \"<dir>\")` to `lib1/deps.lsc` (or to `app/deps.lsc`)",
            "or give `--dep cal=<dir>` on the `lsc` command line",
        ]
    );
}

#[test]
fn a_root_folder_named_by_absolute_path_shows_real_paths() {
    // `lsc check /abs/tools/guard/main.lsc` from another folder: the README,
    // the flag and the deps.lsc are all shown by absolute path, as the
    // command named the root folder; deps.lsc's entry is from the root. The
    // workspace's name holds a space, so the flag is shell-quoted.
    let dir = workspace("absolute root");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
    write(&dir.join("tools/core/core.lsc"), ONE);
    write(&dir.join("tools/guard/main.lsc"), GUARD);
    write(&dir.join("tools/guard/README.md"), "lsc test --dep cicore=tools/core tools/guard\n");
    let real = dir.canonicalize().unwrap();
    let main = real.join("tools/guard/main.lsc");
    let r = real.display();
    assert_eq!(
        no_module(&lsc(&dir.join("elsewhere"), &["check", "--dev", main.to_str().unwrap()]), "cicore"),
        [
            format!(
                "`{r}/tools/guard/README.md` gives `--dep cicore=tools/core`: add `Dep(name: \"cicore\", path: \"../core\")` to `{r}/tools/guard/deps.lsc`, so no command needs the flag"
            ),
            format!(
                "or give `--dep {}` on the `lsc` command line",
                shell_word(&format!("cicore={r}/tools/core"))
            ),
        ]
    );
    let flag = format!("cicore={r}/tools/core");
    let fixed = lsc(&dir.join("elsewhere"), &["run", "--dev", "--dep", &flag, main.to_str().unwrap()]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(text(&fixed.stdout), "1\n");
}

/// A folder above that holds several programs, as an app's folder holds
/// 31 programs: `lsc check app/` would fail (a name defined
/// twice), so the help names the program there that imports the module
/// the file is in (compiler/lsc/modules.lsc, `nearProgram`;
/// the maintainers' tooling survey, Nov 23: an app host file's `import
/// model` was the commonest site).
#[test]
fn a_folder_of_programs_above_names_the_one_that_imports_the_module() {
    let dir = workspace("above-programs");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/model.lsc"), ONE);
    write(&dir.join("app/live/live.lsc"), "import model\n\npub fn two() -> int:\n  model.one() + 1\n");
    write(&dir.join("app/a_main.lsc"), "fn main():\n  print(1)\n");
    write(&dir.join("app/b_main.lsc"), "import live\n\nfn main():\n  print(live.two())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "app/live/live.lsc"]), "model"),
        [
            "`app/model/` is in `app`, above the root folder `app/live`, where imports resolve: if this file is part of a program in `app`, run the same command on that program, with `app/b_main.lsc`, a program in `app` that imports `live`, in place of the file and the same flags (`app` holds several programs, so not the folder); else add `Dep(name: \"model\", path: \"../model\")` to `app/live/deps.lsc`",
            "or give `--dep model=app/model` on the `lsc` command line",
        ]
    );
}

/// Where none of the folder's programs imports the module, the help says
/// to take one that does, not the folder.
#[test]
fn a_folder_of_programs_none_importing_the_module_says_to_take_one_that_does() {
    let dir = workspace("above-programs-none");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/model.lsc"), ONE);
    write(&dir.join("app/live/live.lsc"), "import model\n\npub fn two() -> int:\n  model.one() + 1\n");
    write(&dir.join("app/a_main.lsc"), "fn main():\n  print(1)\n");
    write(&dir.join("app/b_main.lsc"), "fn main():\n  print(2)\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "app/live/live.lsc"]), "model"),
        [
            "`app/model/` is in `app`, above the root folder `app/live`, where imports resolve: if this file is part of a program in `app`, run the same command on that program, with one of `app`'s programs that imports `live` in place of the file and the same flags (`app` holds several programs, so not the folder); else add `Dep(name: \"model\", path: \"../model\")` to `app/live/deps.lsc`",
            "or give `--dep model=app/model` on the `lsc` command line",
        ]
    );
}

/// The same for one file of a module named alone, in a folder of programs.
#[test]
fn one_file_of_a_module_in_a_folder_of_programs_names_the_program() {
    let dir = workspace("module-alone-programs");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/b/b.lsc"), ONE);
    write(&dir.join("app/model/a.lsc"), "import model/b\n\npub fn two() -> int:\n  b.one() + 1\n");
    write(&dir.join("app/a_main.lsc"), "import model\n\nfn main():\n  print(model.two())\n");
    write(&dir.join("app/b_main.lsc"), "fn main():\n  print(2)\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "app/model/a.lsc"]), "model/b"),
        [
            "`app/model` is the module `model` of a program in `app`, whose imports resolve there: run the same command on that program, with `app/a_main.lsc`, a program in `app` that imports `model`, in place of the file and the same flags (`app` holds several programs, so not the folder), not one file of `model/` alone"
        ]
    );
}

/// A program that imports the module in the `.{...}` form is found too: the
/// help reads the parsed imports, not the text's lines.
#[test]
fn a_folder_of_programs_finds_an_import_of_names_from_the_module() {
    let dir = workspace("above-programs-names");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(&dir.join("app/model/model.lsc"), ONE);
    write(&dir.join("app/live/live.lsc"), "import model\n\npub fn two() -> int:\n  model.one() + 1\n");
    write(&dir.join("app/a_main.lsc"), "fn main():\n  print(1)\n");
    write(&dir.join("app/b_main.lsc"), "import live.{two}\n\nfn main():\n  print(two())\n");
    assert_eq!(
        no_module(&lsc(&dir, &["check", "--lib", "app/live/live.lsc"]), "model")[0],
        "`app/model/` is in `app`, above the root folder `app/live`, where imports resolve: if this file is part of a program in `app`, run the same command on that program, with `app/b_main.lsc`, a program in `app` that imports `live`, in place of the file and the same flags (`app` holds several programs, so not the folder); else add `Dep(name: \"model\", path: \"../model\")` to `app/live/deps.lsc`"
    );
}

/// Under a package.lsc that sees the packages lsc carries, a misspelled
/// `import lsc/<x>` gets the guess, not the row to add; a far name keeps
/// the row, and an `as` line is not rewritten whole.
#[test]
fn under_package_lsc_a_misspelled_lsc_import_names_the_package_it_means() {
    let dir = workspace("manifest-typo");
    write(&dir.join("app/package.lsc"), "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n)\n");
    let cases = [
        (
            "import lsc/jsno\n\nfn main():\n  print(jsno.quote(\"a\"))\n",
            "lsc/jsno",
            "did you mean `lsc/json`? write `import lsc/json`",
        ),
        (
            "import lsc/jsno as j\n\nfn main():\n  print(j.quote(\"a\"))\n",
            "lsc/jsno",
            "did you mean `lsc/json`? change `lsc/jsno` to `lsc/json` in the import",
        ),
    ];
    for (source, import, help) in cases {
        write(&dir.join("app/main.lsc"), source);
        assert_eq!(no_module(&lsc(&dir, &["check", "--dev", "app/"]), import), [help]);
    }
    write(&dir.join("app/main.lsc"), "import lsc/zzzzzzzz\n\nfn main():\n  print(1)\n");
    let far = no_module(&lsc(&dir, &["check", "--dev", "app/"]), "lsc/zzzzzzzz");
    assert_eq!(far.len(), 1, "{far:?}");
    assert!(far[0].contains("add `Dep(name: \"zzzzzzzz\", pkg: \"lsc/zzzzzzzz\""), "{far:?}");
}
