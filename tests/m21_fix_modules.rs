//! Module fixes discover legacy imports and verify every file before writing.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Workspace(PathBuf);

impl Workspace {
    /// A project of its own: its `.git` makes it the root `lsc fix` logs
    /// in (`.lightscript/fix.log`), not the checkout that holds it.
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("m21-fix-modules")
            .join(format!("{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    /// `args` in the workspace, with `lsc fix`'s log in it, which
    /// .cargo/config.toml turns off for the tests (`LSC_FIX_LOG`).
    fn run(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path())
            .current_dir(&self.0)
            .env_remove("LSC_FIX_LOG")
            .args(args)
            .output()
            .unwrap()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn assert_unchanged(&self, files: &[(&str, &str)]) {
        for (file, text) in files {
            assert_eq!(self.read(file), *text, "{file} changed");
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const LOCAL_FIX_MAIN: &str = "import util\nfn main[log](): print(util.twice(4))\n";
const LOCAL_FIX_DEP: &str =
    "fn within(n: int) -> int: n.add(n, saturate)\npub fn twice(n: int) -> int: within(n)\n";

#[test]
fn local_check_preserves_sources_existing_log_origin_and_notice() {
    let files = [
        ("app/main.lsc", LOCAL_FIX_MAIN),
        ("util/util.lsc", LOCAL_FIX_DEP),
        (".lightscript/fix.log", "original log\n"),
        ("util/.lightscript/fix-origin", "original origin\n"),
        (".lightscript/fix-notice", "original notice\n"),
    ];
    let workspace = Workspace::new("local-check-no-writes", &files);
    let check = workspace.run(&["fix", "--check", "app/main.lsc", "--dep", "util=util"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    workspace.assert_unchanged(&files);
    assert!(!workspace.0.join("app/.lightscript").exists());
    assert!(!workspace.0.join("util/.lightscript/local-fix.lock").exists());
}

#[test]
fn root_configuration_errors_never_salvage_a_repairable_named_source() {
    for (name, deps, args) in [
        ("malformed", "not a dependency declaration\n", vec!["fix", "app/main.lsc"]),
        (
            "conflict",
            "[Dep(name: \"util\", path: \"../other\")]\n",
            vec!["fix", "app/main.lsc", "--dep", "util=util"],
        ),
        ("missing-flag", "", vec!["fix", "app/main.lsc", "--dep", "util=missing"]),
    ] {
        let files = [
            ("app/main.lsc", "fn main[log](): print(7.bit_and(3))\n"),
            ("app/deps.lsc", deps),
            ("util/util.lsc", LOCAL_FIX_DEP),
            ("other/util.lsc", LOCAL_FIX_DEP),
        ];
        let workspace = Workspace::new(&format!("local-invalid-{name}"), &files);
        let output = workspace.run(&args);
        assert!(!output.status.success(), "{name}: {}", stderr(&output));
        workspace.assert_unchanged(&files);
        assert!(!workspace.0.join(".lightscript/fix.log").exists());
    }
}

#[test]
fn errors_only_uses_local_scope_without_enabling_optional_transforms() {
    let source = "pub fn twice(n: int) -> int: n.bit_and(7)\n";
    let workspace =
        Workspace::new("local-errors-only", &[("app/main.lsc", LOCAL_FIX_MAIN), ("util/util.lsc", source)]);
    let fixed = workspace.run(&["fix", "--errors-only", "app/main.lsc", "--dep", "util=util"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(workspace.read("util/util.lsc"), source.replace("bit_and", "bitAnd"));
    assert!(workspace.read("app/main.lsc").contains("print("));
}

#[test]
fn target_marked_local_sources_remain_byte_identical() {
    let marked = "pub fn never() -> int: 7.bit_and(3)\n";
    let workspace = Workspace::new(
        "local-target",
        &[
            ("app/main.lsc", LOCAL_FIX_MAIN),
            ("util/util.lsc", LOCAL_FIX_DEP),
            ("util/unused.node.lsc", marked),
        ],
    );
    let output = workspace.run(&["fix", "app/main.lsc", "--dep", "util=util"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(workspace.read("util/unused.node.lsc"), marked);
}

#[test]
fn ordinary_fix_repairs_declared_local_dependencies_in_the_root_context() {
    let files = [("app/main.lsc", LOCAL_FIX_MAIN), ("util/util.lsc", LOCAL_FIX_DEP)];
    let workspace = Workspace::new("local-default", &files);
    let args = ["app/main.lsc", "--dep", "util=util"];
    let check = workspace.run(&[vec!["fix", "--check"], args.to_vec()].concat());
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert!(stderr(&check).contains("util/util.lsc: would fix"), "{}", stderr(&check));
    workspace.assert_unchanged(&files);
    let fixed = workspace.run(&[vec!["fix"], args.to_vec()].concat());
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert!(workspace.read("util/util.lsc").contains("fn myWithin(n: int)"));
    assert!(!stderr(&fixed).contains("dependency; not written"), "{}", stderr(&fixed));
    let log = workspace.read(".lightscript/fix.log");
    assert!(log.contains("util/util.lsc") && log.contains("myWithin"), "{log}");
    assert!(!workspace.0.join("util/.lightscript/fix.log").exists());
    let clean = workspace.run(&[vec!["fix", "--check"], args.to_vec()].concat());
    assert!(clean.status.success(), "{}", stderr(&clean));
    assert!(!stderr(&clean).contains("would fix"));
    let run = workspace.run(&[vec!["run", "--dev", "--no-fix"], args.to_vec()].concat());
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "8\n");
}

#[test]
fn root_only_preserves_dependency_bytes_and_deps_flag_is_loudly_removed() {
    let files = [("app/main.lsc", LOCAL_FIX_MAIN), ("util/util.lsc", LOCAL_FIX_DEP)];
    let workspace = Workspace::new("local-root-only", &files);
    let fixed = workspace.run(&["fix", "--root-only", "app/main.lsc", "--dep", "util=util"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert!(stderr(&fixed).contains("dependency; not written"), "{}", stderr(&fixed));
    workspace.assert_unchanged(&files);
    let removed = workspace.run(&["fix", "--deps", "app/main.lsc", "--dep", "util=util"]);
    assert!(!removed.status.success());
    assert!(stderr(&removed).contains("--deps was removed"), "{}", stderr(&removed));
    workspace.assert_unchanged(&files);
}

#[test]
fn root_and_transitive_deps_files_select_local_sources_and_fail_on_missing() {
    // Transitive deps.lsc files are read by `lsc fix`, repairing loaded files
    // in transitive local dependencies while leaving unloaded files untouched.
    let files = [
        ("app/main.lsc", LOCAL_FIX_MAIN),
        ("app/deps.lsc", "[Dep(name: \"util\", path: \"inner\")]\n"),
        ("app/inner/deps.lsc", "[Dep(name: \"leaf\", path: \"../../leaf\")]\n"),
        ("app/inner/util.lsc", "import leaf\npub fn twice(n: int) -> int: leaf.twice(n)\n"),
        ("leaf/leaf.lsc", LOCAL_FIX_DEP),
        ("app/inner/unloaded/broken.lsc", "fn ((\n"),
    ];
    let workspace = Workspace::new("local-transitive-deps", &files);
    let fixed = workspace.run(&["fix", "app/main.lsc"]);
    assert!(
        fixed.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&fixed.stdout),
        stderr(&fixed)
    );
    assert!(workspace.read("leaf/leaf.lsc").contains("fn myWithin(n: int)"));
    workspace.assert_unchanged(&files[5..]);
    let run = workspace.run(&["run", "--dev", "--no-fix", "app/main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "8\n");

    // A broken transitive deps.lsc fails before writing any source.
    let broken_files = [
        ("app/main.lsc", LOCAL_FIX_MAIN),
        ("app/deps.lsc", "[Dep(name: \"util\", path: \"inner\")]\n"),
        ("app/inner/util.lsc", LOCAL_FIX_DEP),
        ("app/inner/deps.lsc", "[Dep(name: \"unreached\", path: \"missing\")]\n"),
    ];
    let broken_ws = Workspace::new("local-transitive-deps-broken", &broken_files);
    let broken = broken_ws.run(&["fix", "app/main.lsc"]);
    assert!(!broken.status.success(), "{}", stderr(&broken));
    assert!(stderr(&broken).contains("not a directory"), "{}", stderr(&broken));
    broken_ws.assert_unchanged(&broken_files);
}

#[test]
fn malformed_root_dependency_declarations_fail_before_source_writes() {
    let files = [
        ("app/main.lsc", "fn main(): n = 7.bit_and(3)\n"),
        ("app/deps.lsc", "[Dep(name: \"util\", path: \"missing\")]\n"),
    ];
    let workspace = Workspace::new("local-invalid-deps", &files);
    let fixed = workspace.run(&["fix", "app/main.lsc"]);
    assert!(!fixed.status.success(), "{}", stderr(&fixed));
    assert!(stderr(&fixed).contains("not a directory"), "{}", stderr(&fixed));
    workspace.assert_unchanged(&files);
}

#[test]
fn default_local_repairs_do_not_apply_optional_format_to_dependencies() {
    let dep = "pub fn twice(n:int)->int: n.bit_and(7)\n";
    let files = [("app/main.lsc", LOCAL_FIX_MAIN), ("vendor/util/util.lsc", dep)];
    let workspace = Workspace::new("local-fmt-scope", &files);
    let fixed = workspace.run(&["fix", "--fmt", "app/main.lsc", "--dep", "util=vendor/util"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(workspace.read("vendor/util/util.lsc"), dep.replace("bit_and", "bitAnd"));
}

#[test]
fn local_source_aliases_are_repaired_once() {
    // Flags and root deps.lsc may repeat a canonical-equivalent binding;
    // two flags with the same name remain a command-line usage error.
    let files = [
        ("app/main.lsc", LOCAL_FIX_MAIN),
        ("util/util.lsc", LOCAL_FIX_DEP),
        ("app/deps.lsc", "[Dep(name: \"util\", path: \"../util/../util\")]\n"),
    ];
    let workspace = Workspace::new("local-aliases", &files);
    let fixed = workspace.run(&["fix", "app/main.lsc", "--dep", "util=util"]);
    assert!(
        fixed.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&fixed.stdout),
        stderr(&fixed)
    );
    assert!(workspace.read("util/util.lsc").contains("myWithin"));
    assert!(stderr(&fixed).contains("in 1 file"), "{}", stderr(&fixed));
}

#[test]
fn different_names_for_one_source_retain_loader_refusal_without_writes() {
    let files = [
        ("app/main.lsc", "import a\nimport b\nfn main[log]():\n  print(a.twice(4))\n  print(b.twice(5))\n"),
        ("util/util.lsc", LOCAL_FIX_DEP),
    ];
    let workspace = Workspace::new("local-conflicting-aliases", &files);
    let fixed = workspace.run(&["fix", "app/main.lsc", "--dep", "a=util", "--dep", "b=util"]);
    assert!(
        !fixed.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&fixed.stdout),
        stderr(&fixed)
    );
    let diagnostic = format!("{}{}", String::from_utf8_lossy(&fixed.stdout), stderr(&fixed));
    assert!(diagnostic.contains("named twice"), "{diagnostic}");
    workspace.assert_unchanged(&files);
    assert!(!workspace.0.join(".lightscript/fix.log").exists());
}

#[cfg(unix)]
#[test]
fn explicit_dependency_root_symlink_is_followed_without_replacing_source_links() {
    let files = [("app/main.lsc", LOCAL_FIX_MAIN), ("util/util.lsc", LOCAL_FIX_DEP)];
    let workspace = Workspace::new("local-root-symlink", &files);
    std::os::unix::fs::symlink("util", workspace.0.join("alias")).unwrap();
    let fixed = workspace.run(&["fix", "app/main.lsc", "--dep", "util=alias"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert!(workspace.read("util/util.lsc").contains("myWithin"));
    assert_eq!(std::fs::read_link(workspace.0.join("alias")).unwrap(), PathBuf::from("util"));
}

#[test]
fn fixes_root_imports_but_only_reports_dependencies_after_legacy_syntax_discovery() {
    let files = [
        (
            "app/main.lsc",
            "import local\nimport ext\nfn main[log]():\n  print(local.get_value().bit_and(7))\n  print(ext.read_value())\n  for value in [3].map(n -> n): print(value)\n",
        ),
        (
            "app/local/value.lsc",
            "import util\npub fn get_value() -> int:\n  values = [1].map(n -> n)\n  util.result_value().bit_or(values.length())\n",
        ),
        ("app/util/value.lsc", "pub fn result_value() -> int: 6.bit_and(2)\n"),
        (
            "dep/value.lsc",
            "import nested\npub fn read_value() -> int:\n  values = [1].map(n -> n)\n  nested.result_value().bit_or(values.length())\n",
        ),
        ("dep/nested/value.lsc", "pub fn result_value() -> int: 6.bit_and(4)\n"),
        ("app/unused/broken.lsc", "fn ((\n"),
    ];
    let workspace = Workspace::new("legacy-dependencies", &files);
    let check = workspace.run(&["fix", "--root-only", "--check", "app", "--dep", "ext=dep"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    let diagnostic = stderr(&check);
    for (file, _) in &files[..5] {
        assert!(diagnostic.contains(&format!("{file}: would fix")), "{diagnostic}");
    }
    workspace.assert_unchanged(&files);

    let fixed = workspace.run(&["fix", "--root-only", "app", "--dep", "ext=dep"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    let diagnostic = stderr(&fixed);
    assert!(diagnostic.contains("rename `local::get_value` to `getValue` manually"), "{diagnostic}");
    assert!(diagnostic.contains("rename `ext::read_value` to `readValue` manually"), "{diagnostic}");
    // Each file changes only at its fixes.
    for (file, before) in &files[..3] {
        let text = workspace.read(file);
        let expected = before
            .replace(".bit_and(", ".bitAnd(")
            .replace(".bit_or(", ".bitOr(")
            .replace("n -> n", "n => n");
        assert_eq!(text, expected, "{file}");
    }
    assert!(workspace.read("app/main.lsc").contains("local.get_value()"));
    assert!(workspace.read("app/local/value.lsc").contains("pub fn get_value()"));
    assert!(workspace.read("dep/value.lsc").contains("pub fn read_value()"));
    assert_eq!(workspace.read("app/unused/broken.lsc"), "fn ((\n");
    workspace.assert_unchanged(&files[3..]);
    for (file, _) in &files[3..5] {
        assert!(diagnostic.contains(&format!("{file}: would fix (dependency; not written)")), "{diagnostic}");
    }

    // Dependency-only changes are still reported by --check, without writes.
    let check = workspace.run(&["fix", "--root-only", "--check", "app", "--dep", "ext=dep"]);
    assert_eq!(check.status.code(), Some(3), "{}", stderr(&check));
    assert!(!stderr(&check).contains("app/main.lsc: would fix"));
    assert!(stderr(&check).contains("dep/nested/value.lsc: would fix"));
    workspace.assert_unchanged(&files[3..]);

    // Model a dependency update by its owner, the fixes `lsc fix` made to
    // the root's files above, then verify the whole program.
    for (file, text) in &files[3..5] {
        let migrated =
            text.replace(".bit_and(", ".bitAnd(").replace(".bit_or(", ".bitOr(").replace("n -> n", "n => n");
        std::fs::write(workspace.0.join(file), migrated).unwrap();
    }

    let output = workspace.run(&["run", "--dev", "app", "--dep", "ext=dep"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "3\n5\n3\n");
    let clean = workspace.run(&["fix", "--root-only", "--check", "app", "--dep", "ext=dep"]);
    assert!(clean.status.success(), "{}", stderr(&clean));
    assert!(!stderr(&clean).contains("would fix"));
}

#[test]
fn dependencies_named_as_root_sources_are_never_written() {
    let files = [("dep/main.lsc", "fn main(): value = 7.bit_and(3)\n")];
    let workspace = Workspace::new("dependency-root", &files);
    for source in ["dep", "dep/../dep/main.lsc"] {
        let output = workspace.run(&["fix", "--root-only", source, "--dep", "ext=dep"]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stderr(&output).contains("dependency; not written"), "{}", stderr(&output));
        workspace.assert_unchanged(&files);
    }
}

/// A named source inside a dependency's folder, but not that folder itself,
/// is the program's own (a consumer's `evals/cli/main.lsc --dep
/// evals=evals`): `lsc fix` writes it and the module beside it that it
/// imports, and still writes no file of the dependency.
#[test]
fn a_named_source_below_a_dependency_folder_is_written() {
    let files = [
        ("evals/types.lsc", "pub fn size() -> int: 6.bit_and(2)\n"),
        ("evals/cli/local/value.lsc", "pub fn value() -> int: 6.bit_and(4)\n"),
        (
            "evals/cli/main.lsc",
            "import evals\nimport local\n\nfn main(): value = evals.size().bit_or(local.value())\n",
        ),
    ];
    let workspace = Workspace::new("dependency-below", &files);
    let output = workspace.run(&["fix", "--root-only", "evals/cli/main.lsc", "--dep", "evals=evals"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let said = stderr(&output);
    assert!(said.contains("evals/types.lsc: would fix (dependency; not written)"), "{said}");
    assert!(!said.contains("evals/cli/main.lsc: would fix (dependency"), "{said}");
    assert!(!said.contains("evals/cli/local/value.lsc: would fix (dependency"), "{said}");
    assert!(workspace.read("evals/cli/main.lsc").contains("evals.size().bitOr(local.value())"));
    assert_eq!(workspace.read("evals/cli/local/value.lsc"), "pub fn value() -> int: 6.bitAnd(4)\n");
    workspace.assert_unchanged(&files[..1]);
}

#[cfg(unix)]
#[test]
fn dependency_symlink_to_root_file_is_never_replaced() {
    let files = [("main.lsc", "fn main(): value = 7.bit_and(3)\n")];
    let workspace = Workspace::new("dependency-outward-symlink", &files);
    std::fs::create_dir(workspace.0.join("dep")).unwrap();
    let link = workspace.0.join("dep/main.lsc");
    std::os::unix::fs::symlink("../main.lsc", &link).unwrap();
    for flag in [vec!["fix", "--check"], vec!["fix"]] {
        let mut args = flag;
        args.extend(["dep/main.lsc", "--dep", "ext=dep"]);
        let output = workspace.run(&args);
        // `--check` would change a dependency's file: 3. `lsc fix` writes
        // none, so it changed nothing: 0.
        let status = if args.contains(&"--check") { 3 } else { 0 };
        assert_eq!(output.status.code(), Some(status), "{}", stderr(&output));
        assert!(stderr(&output).contains("dependency; not written"), "{}", stderr(&output));
        assert_eq!(std::fs::read_link(&link).unwrap(), PathBuf::from("../main.lsc"));
        workspace.assert_unchanged(&files);
    }
}

#[cfg(unix)]
#[test]
fn local_import_symlink_into_dependency_is_refused_and_never_written() {
    let files = [
        ("app/main.lsc", "import local\nfn main[log](): print(local.value().bit_and(3))\n"),
        ("dep/value.lsc", "fn value() -> int: 7.bit_or(1)\n"),
    ];
    let workspace = Workspace::new("dependency-symlink", &files);
    let target = workspace.0.join("dep");
    std::os::unix::fs::symlink(&target, workspace.0.join("app/local")).unwrap();
    for flag in [vec!["fix", "--check"], vec!["fix"]] {
        let mut args = flag;
        args.extend(["app", "--dep", "ext=dep"]);
        let output = workspace.run(&args);
        assert!(!output.status.success(), "{args:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains(&format!("`app/local` is a symbolic link to `{}`", target.display())),
            "{args:?}: {}",
            stderr(&output)
        );
        workspace.assert_unchanged(&files);
    }
}

#[test]
fn module_fixes_preserve_user_methods_with_builtin_spellings() {
    let files = [
        (
            "main.lsc",
            "import items\nfn main[log]():\n  print(items.Item().read_text())\n  print(7.bit_and(3))\n",
        ),
        ("items/item.lsc", "struct Item:\n  fn read_text(self) -> str: \"user\"\n"),
    ];
    let workspace = Workspace::new("resolved-methods", &files);
    let output = workspace.run(&["fix", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("read_text") && stderr(&output).contains("manually"));
    let main = workspace.read("main.lsc");
    assert!(main.contains(".read_text()") && main.contains(".bitAnd(3)"), "{main}");
    assert!(workspace.read("items/item.lsc").contains("fn read_text(self)"));
    let output = workspace.run(&["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "user\n3\n");
}

#[test]
fn imported_legacy_errors_leave_every_file_unchanged() {
    let files = [
        ("main.lsc", "import items\nfn main[log](): print(7.bit_and(3))\n"),
        ("items/item.lsc", "fn bad( {\n"),
    ];
    let workspace = Workspace::new("bad-import", &files);
    let output = workspace.run(&["fix", "main.lsc"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("items/item.lsc:"), "{}", stderr(&output));
    workspace.assert_unchanged(&files);
}

#[test]
fn imported_resolution_collisions_leave_every_file_unchanged() {
    let files = [
        ("main.lsc", "import items\nfn main[log](): print(items.value())\n"),
        ("items/item.lsc", "fn bitAnd(value: int, other: int) -> int: 99\nfn value() -> int: 7.bit_and(3)\n"),
    ];
    let workspace = Workspace::new("resolution-collision", &files);
    let output = workspace.run(&["fix", "main.lsc"]);
    assert!(!output.status.success(), "a built-in rename must not introduce an ambiguous call");
    let diagnostic = stderr(&output);
    assert!(diagnostic.contains("bitAnd") || diagnostic.contains("collision"), "{diagnostic}");
    workspace.assert_unchanged(&files);
}

#[test]
fn uninferred_imported_closures_are_not_guessed_or_partly_rewritten() {
    let files = [
        ("main.lsc", "import items\nfn main[log](): print(items.value())\n"),
        ("items/item.lsc", "pub fn value() -> int:\n  unused = n -> n.bit_and(1)\n  7.bit_and(3)\n"),
    ];
    let workspace = Workspace::new("unresolved-closure", &files);
    let output = workspace.run(&["fix", "main.lsc"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("cannot infer the type of closure parameter `n`"),
        "{}",
        stderr(&output)
    );
    // The function with the error keeps every name as written: only the
    // old arrow, which the parser alone rewrites, changes.
    workspace.assert_unchanged(&files[..1]);
    assert_eq!(
        workspace.read("items/item.lsc"),
        "pub fn value() -> int:\n  unused = n => n.bit_and(1)\n  7.bit_and(3)\n"
    );
}

#[test]
fn legacy_waits_and_shared_types_are_fixed_across_modules() {
    let files = [
        (
            "main.lsc",
            "import worker\nfn main[task, log]():\n  tasks.all:\n    pending = task worker.word()\n    if value := <= pending: print(value)\n",
        ),
        (
            "worker/word.lsc",
            "struct Shared<T>: value: T\nfn read(value: Shared[Shared[int]]) -> int: value.value.value\nfn word() -> str | null: \"value\"\n",
        ),
    ];
    let workspace = Workspace::new("legacy-waits", &files);
    let output = workspace.run(&["fix", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let main = workspace.read("main.lsc");
    assert!(main.contains("tasks.all:") && main.contains("value <:= pending"), "{main}");
    assert!(workspace.read("worker/word.lsc").contains("Shared<Shared<int>>"));
    let output = workspace.run(&["run", "--dev", "main.lsc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "value\n");
}

/// `lsc fix <package>` makes every fix in the modules of the package that
/// its root does not import, as a library's that only another package
/// imports (lsc-sqlite's `sqlite/gen`), and not only their imports: the
/// release after 2026-11 refuses `sortBy`, whose error says that `lsc fix`
/// rewrites it, and the run of a program that depends on the package only
/// reports the file (`dependency; not written`).
#[test]
fn a_package_fix_rewrites_old_spellings_in_the_modules_its_root_does_not_import() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let files = [
        ("kit/package.lsc", manifest),
        ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
        ("kit/gen/order.lsc", "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortBy(x => x % 7)\n"),
        (
            "kit/vm/rows.lsc",
            "import gen\n\npub fn rows() -> int:\n  gen.order([2, 3]).sortWith((a, b) => a.compare(b)).length()\n",
        ),
    ];
    let workspace = Workspace::new("package-unreached-renames", &files);
    let check = workspace.run(&["fix", "--check", "kit"]);
    assert!(!check.status.success());
    let planned = stderr(&check);
    assert!(planned.contains("kit/gen/order.lsc: would fix"), "{planned}");
    assert!(planned.contains("kit/vm/rows.lsc: would fix"), "{planned}");
    assert!(planned.contains("would make 2 edits in 2 files"), "{planned}");
    assert!(planned.contains("check only, so no files or logs were written"), "{planned}");
    assert!(!workspace.0.join(".lightscript").exists());
    workspace.assert_unchanged(&files);
    let fixed = workspace.run(&["fix", "kit"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(
        workspace.read("kit/gen/order.lsc"),
        "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortedBy(x => x % 7)\n"
    );
    assert_eq!(
        workspace.read("kit/vm/rows.lsc"),
        "import gen\n\npub fn rows() -> int:\n  gen.order([2, 3]).sortedWith((a, b) => a.compare(b)).length()\n"
    );
    let again = workspace.run(&["fix", "--check", "kit"]);
    assert!(again.status.success(), "{}", stderr(&again));
}

/// A module of the package that its root does not import, of two files,
/// with a closure that reads a `let` binding set after it is made beside
/// an old spelling: `lsc fix <package>` makes the copy, which puts a line
/// in the first file and counts for it alone (fix_sources.lsc,
/// `fxSplitByEdit`), and the rename, and writes both files whole. Before
/// the fix, the module's fix ended at the copy and wrote only its imports.
#[test]
fn a_package_fix_copies_a_closure_capture_in_a_module_its_root_does_not_import() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let order = "pub fn above(xs: List<int>) -> List<int>:\n  let floor = 1\n  now floor = 2\n  xs.filter(x => x > floor)\n";
    let sorted = "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortBy(x => x % 7)\n// the end\n";
    let files = [
        ("kit/package.lsc", manifest),
        ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
        ("kit/gen/above.lsc", order),
        ("kit/gen/order.lsc", sorted),
    ];
    let workspace = Workspace::new("package-unreached-copy", &files);
    let fixed = workspace.run(&["fix", "kit"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(
        workspace.read("kit/gen/above.lsc"),
        "pub fn above(xs: List<int>) -> List<int>:\n  let floor = 1\n  now floor = 2\n  floor_now = floor\n  xs.filter(x => x > floor_now)\n",
        "{}",
        stderr(&fixed)
    );
    assert_eq!(
        workspace.read("kit/gen/order.lsc"),
        "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortedBy(x => x % 7)\n// the end\n",
        "{}",
        stderr(&fixed)
    );
    let again = workspace.run(&["fix", "--check", "kit"]);
    assert!(again.status.success(), "{}", stderr(&again));
}

/// A module of the package that its root does not import and that has an
/// error `lsc fix` does not repair gets its other fixes, and the error is
/// reported once, with a failing exit, as for the root.
#[test]
fn a_package_fix_reports_an_error_in_a_module_its_root_does_not_import() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let files = [
        ("kit/package.lsc", manifest),
        ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
        (
            "kit/gen/order.lsc",
            "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortBy(x => x % 7)\n\npub fn broken() -> int:\n  \"text\"\n",
        ),
    ];
    let workspace = Workspace::new("package-unreached-error", &files);
    let fixed = workspace.run(&["fix", "kit"]);
    assert!(!fixed.status.success());
    let said = stderr(&fixed);
    assert!(said.contains("kit/gen/order.lsc:5:3: error: "), "{said}");
    assert!(said.contains("lsc fix: `kit/gen` has errors that lsc fix does not repair"), "{said}");
    assert_eq!(
        workspace.read("kit/gen/order.lsc"),
        "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortedBy(x => x % 7)\n\npub fn broken() -> int:\n  \"text\"\n"
    );
}

/// `lsc fix` rewrites the old literal spellings (`c'x'`, `r'...'`, and a
/// plain `"..."` that interpolates where the file writes each name it
/// reads), beside the renamed built-ins (the release after 2026-11). Nothing else of the file changes: not its
/// layout, nor the text of an interpolated expression but its own old
/// spellings. `lsc fmt --write`, which checks each file's own syntax tree,
/// refuses a plain `"..."` containing `${` and leaves the file untouched;
/// once that string is `f'...'`, `lsc fmt --write` rewrites `c'x'` and
/// `r'...'` and leaves the renamed built-ins to `lsc fix`.
#[test]
fn old_literal_spellings_are_rewritten_with_the_renames_beside_them() {
    let old = "fn main[log, proc]():\n  c = c'x'\n  r = r'a\\b'\n  h = r#'it's'#\n  name = \"bob's\"\n  greeting = \"hi ${name},   it's ${c'y'} and ${[3, 1].sortWith((a, b) => a.compare(b)).length()}\"\n  xs = [3, 1, 2].sortWith((a, b) => a.compare(b))\n  log(f'${c} ${r} ${h} ${greeting} ${xs.length()} ${proc.pid() > 0}')\n";
    let files = [("old.lsc", old)];
    let refused = Workspace::new("old-literals-fmt-refuse", &files);
    let written = refused.run(&["fmt", "--write", "old.lsc"]);
    assert!(!written.status.success(), "{}", stderr(&written));
    assert!(stderr(&written).contains("a plain `\"...\"` does not interpolate"), "{}", stderr(&written));
    refused.assert_unchanged(&files);
    let fmt_only = old.replace(
        "greeting = \"hi ${name},   it's ${c'y'} and ${[3, 1].sortWith((a, b) => a.compare(b)).length()}\"",
        "greeting = f'hi ${name},   it\\'s ${c'y'} and ${[3, 1].sortWith((a, b) => a.compare(b)).length()}'",
    );
    let formatted = Workspace::new("old-literals-fmt", &[("old.lsc", fmt_only.as_str())]);
    let written = formatted.run(&["fmt", "--write", "old.lsc"]);
    assert!(written.status.success(), "{}", stderr(&written));
    let text = formatted.read("old.lsc");
    for kept in ["c = char'x'", "raw'a\\b'", "raw#'it's'#", "${char'y'}", ".sortWith(", "proc.pid()"] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    let workspace = Workspace::new("old-literals", &files);
    let fixed = workspace.run(&["fix", "old.lsc"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(
        workspace.read("old.lsc"),
        "fn main[log, proc]():\n  c = char'x'\n  r = raw'a\\b'\n  h = raw#'it's'#\n  name = \"bob's\"\n  greeting = f'hi ${name},   it\\'s ${char'y'} and ${[3, 1].sortedWith((a, b) => a.compare(b)).length()}'\n  xs = [3, 1, 2].sortedWith((a, b) => a.compare(b))\n  log(f'${c} ${r} ${h} ${greeting} ${xs.length()} ${proc.selfPid() > 0}')\n"
    );
    let run = workspace.run(&["run", "old.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "120 a\\b it's hi bob's,   it's 121 and 2 3 true\n");
}

/// A renamed built-in's old spelling whose new name the program's own
/// function takes: the rewritten call would be the built-in's beside that
/// function, an error, so `lsc fix` leaves the file as it is and
/// reports the error, whose help says to rename that function first. The
/// program calls its function plainly: a method call of it is that same
/// error, which `lsc migrate` writes as the plain call.
#[test]
fn a_rename_that_the_programs_own_function_would_take_is_left_to_the_writer() {
    let source = "fn sortedWith(xs: List<int>, n: int in 0..10) -> int:\n  xs.length() + n\n\nfn main[log]():\n  xs = [3, 1, 2]\n  log(sortedWith(xs, 4))\n  log(xs.sortWith((a, b) => b.compare(a)).length())\n";
    let files = [("own.lsc", source)];
    let workspace = Workspace::new("own-sorted-with", &files);
    let fixed = workspace.run(&["fix", "own.lsc"]);
    assert!(!fixed.status.success());
    let said = stderr(&fixed);
    assert!(said.contains("own.lsc:7:9: error: `sortWith` is now `sortedWith`"), "{said}");
    assert!(
        said.contains("help: your function `sortedWith` takes this receiver too, and the built-in method's call beside it would be an error: rename that function, then `lsc fix` rewrites this call"),
        "{said}"
    );
    assert!(!said.contains("closure"), "{said}");
    workspace.assert_unchanged(&files);
    let renamed = source.replace("sortedWith", "ownSorted");
    std::fs::write(workspace.0.join("own.lsc"), &renamed).unwrap();
    let fixed = workspace.run(&["fix", "own.lsc"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(workspace.read("own.lsc"), renamed.replace("sortWith", "sortedWith"));
}

/// The function a renamed call would take may be one that an
/// import binds by name, in this file or another of the module, or a
/// module's own: `lsc fix` leaves each such call and the check's help says
/// to rename that function first, as for the root module's own function.
/// Once it is renamed, `lsc fix` rewrites the call. Each calls the function
/// plainly, as that error has it.
#[test]
fn a_rename_that_an_imported_or_a_modules_function_would_take_is_left_to_the_writer() {
    let util = "pub fn sortedBy(xs: List<int>, k: int in 0..10) -> int:\n  xs.length() + k\n";
    let main = "import util.{sortedBy}\n\nfn main[log]():\n  xs = [3, 1, 2]\n  log(sortedBy(xs, 4))\n  log(xs.sortBy(x => x).length())\n";
    let own = "fn sortedBy(xs: List<int>, k: int in 0..10) -> int:\n  xs.length() + k\n\npub fn go() -> int:\n  [3, 1, 2].sortBy(x => x).length()\n";
    let sibling = "import util.{sortedBy}\n\nfn helper() -> int:\n  sortedBy([1], 2)\n";
    let cases = [
        (
            "imported",
            vec![("src/main.lsc", main), ("src/util/util.lsc", util)],
            "src/main.lsc",
            "src/main.lsc:6:9",
        ),
        (
            "module",
            vec![("src/main.lsc", "import m\n\nfn main[log]():\n  log(m.go())\n"), ("src/m/m.lsc", own)],
            "src/main.lsc",
            "src/m/m.lsc:5:12",
        ),
        (
            "sibling",
            vec![
                ("src/main.lsc", "fn main[log]():\n  log([3, 1].sortBy(x => x).length())\n"),
                ("src/other.lsc", sibling),
                ("src/util/util.lsc", util),
            ],
            "src",
            "src/main.lsc:2:13",
        ),
    ];
    for (name, files, source, at) in cases {
        let workspace = Workspace::new(&format!("taken-{name}"), &files);
        let fixed = workspace.run(&["fix", source]);
        assert!(!fixed.status.success(), "{name}");
        let said = stderr(&fixed);
        assert!(said.contains(&format!("{at}: error: `sortBy` is now `sortedBy`")), "{name}: {said}");
        assert!(
            said.contains("help: your function `sortedBy` takes this receiver too, and the built-in method's call beside it would be an error: rename that function, then `lsc fix` rewrites this call"),
            "{name}: {said}"
        );
        assert!(!said.contains("collision") && !said.contains("expected"), "{name}: {said}");
        workspace.assert_unchanged(&files);
        for (file, text) in &files {
            std::fs::write(workspace.0.join(file), text.replace("sortedBy", "ownSorted")).unwrap();
        }
        let fixed = workspace.run(&["fix", source]);
        assert!(fixed.status.success(), "{name}: {}", stderr(&fixed));
        let file = at.split(':').next().unwrap();
        let text = workspace.read(file);
        assert!(text.contains(".sortedBy(x => x)") && !text.contains(".sortBy("), "{name}: {text}");
    }
}

/// An old name never calls a function of the program's on a
/// List, where the linker names an imported one or a module's own
/// (`m::sortWith`), as in the root module: a call the built-in does not
/// take is the rename's error, whose help gives the plain call, and one it
/// takes is the rename, which `lsc fix` rewrites.
#[test]
fn an_old_name_beside_an_imported_or_a_modules_function_of_it_is_the_rename() {
    let util = "pub fn sortWith(xs: List<int>, n: int in 0..10) -> int:\n  xs.length() + n\n";
    let main = "import util.{sortWith}\n\nfn main[log]():\n  xs = [3, 1, 2]\n  log(xs.sortWith(3))\n";
    let own = "fn sortWith(xs: List<int>, n: int in 0..10) -> int:\n  xs.length() + n\n\npub fn go() -> int:\n  [3, 1, 2].sortWith(3)\n";
    for (name, files, at) in [
        ("imported", [("src/main.lsc", main), ("src/util/util.lsc", util)], "src/main.lsc:5:9"),
        (
            "module",
            [("src/main.lsc", "import m\n\nfn main[log]():\n  log(m.go())\n"), ("src/m/m.lsc", own)],
            "src/m/m.lsc:5:12",
        ),
    ] {
        let workspace = Workspace::new(&format!("old-name-{name}"), &files);
        let check = workspace.run(&["check", "--dev", "src/main.lsc"]);
        assert!(!check.status.success(), "{name}");
        let said = stderr(&check);
        assert!(said.contains(&format!("{at}: error: `sortWith` is now `sortedWith`")), "{name}: {said}");
        assert!(
            said.contains("help: to call your function `sortWith`, write a plain call with the list first: `.sortWith(...)` is the old name of the built-in `sortedWith`"),
            "{name}: {said}"
        );
        let fixed = workspace.run(&["fix", "src/main.lsc"]);
        assert!(!fixed.status.success(), "{name}");
        workspace.assert_unchanged(&files);
    }
    let comparator = "import util.{sortWith}\n\nfn main[log]():\n  log([3, 1, 2].sortWith((a, b) => b.compare(a)).length())\n";
    let files = [("src/main.lsc", comparator), ("src/util/util.lsc", util)];
    let workspace = Workspace::new("old-name-comparator", &files);
    let fixed = workspace.run(&["fix", "src/main.lsc"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(workspace.read("src/main.lsc"), comparator.replace(".sortWith(", ".sortedWith("));
    let run = workspace.run(&["run", "--dev", "src/main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3\n");
}

/// `lsc fix <package>` says so where it leaves a module its root does not
/// import as it is: one whose files it cannot read, with that error and a
/// failing exit, and a folder of programs that each have a `main`, which
/// `lsc fix` takes one program at a time. The other modules get their
/// fixes.
#[test]
fn a_package_fix_says_which_modules_it_leaves_as_they_are() {
    let manifest =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";
    let files = [
        ("kit/package.lsc", manifest),
        ("kit/kit.lsc", "// The kit.\npub fn version() -> int:\n  1\n"),
        (
            "kit/badlit/badlit.lsc",
            "pub fn odd(xs: List<int>) -> List<int>:\n  s = \"unterminated ${xs.length()\n  xs.sortBy(x => x)\n",
        ),
        ("kit/gen/order.lsc", "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortBy(x => x % 7)\n"),
        ("kit/progs/one.lsc", "fn main[log]():\n  log([2, 1].sortBy(x => x).length())\n"),
        ("kit/progs/two.lsc", "fn main[log]():\n  log([2, 1].sortWith((a, b) => a.compare(b)).length())\n"),
    ];
    let workspace = Workspace::new("package-left-alone", &files);
    let left = [files[2], files[4], files[5]];
    for args in [&["fix", "--check", "kit"][..], &["fix", "kit"][..]] {
        let run = workspace.run(args);
        assert!(!run.status.success());
        let said = stderr(&run);
        assert!(said.contains("kit/badlit/badlit.lsc:2:"), "{said}");
        assert!(
            said.contains("lsc fix: left `kit/badlit` as it is: lsc fix cannot read it; fix the error above, then run `lsc fix` again\n"),
            "{said}"
        );
        assert!(
            said.contains("lsc fix: left `kit/progs` as it is: it is a folder of 2 programs, each with its own `fn main`; run `lsc fix` on each program, as `lsc fix kit/progs/one.lsc`\n"),
            "{said}"
        );
        workspace.assert_unchanged(&left);
    }
    assert_eq!(
        workspace.read("kit/gen/order.lsc"),
        "pub fn order(xs: List<int>) -> List<int>:\n  xs.sortedBy(x => x % 7)\n"
    );
    // As the line says, each program alone.
    for (program, old, new) in
        [("kit/progs/one.lsc", ".sortBy(", ".sortedBy("), ("kit/progs/two.lsc", ".sortWith(", ".sortedWith(")]
    {
        let fixed = workspace.run(&["fix", program]);
        assert!(fixed.status.success(), "{}", stderr(&fixed));
        let text = workspace.read(program);
        assert!(text.contains(new) && !text.contains(old), "{text}");
    }
}

/// `lsc fix <package>` removes a capability that a function holds and never
/// uses, and takes it out of package.lsc once no function holds it. One
/// that the package grants to a dependency stays in package.lsc, since a
/// grant needs it declared; but a function's hold of it is unused like any
/// other when the dependency declares it, since the grant is then the use
/// so `main`'s `clock` goes too
/// (docs/m5-capabilities.md, "Unused capabilities").
#[test]
fn a_package_fix_drops_an_unused_capability_from_package_lsc_unless_a_grant_needs_it() {
    let app = "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log, clock, env]\n  deps: [Dep(name: \"kit\", path: \"../kit\", grant: [clock])]\n)\n";
    let kit =
        "Package(\n  name: \"acme/kit\"\n  version: \"0.1.0\"\n  capabilities: [clock]\n  deps: []\n)\n";
    let files = [
        ("app/package.lsc", app),
        ("app/main.lsc", "import kit\n\nfn main[log, clock, env]():\n  log(kit.one())\n"),
        ("kit/package.lsc", kit),
        ("kit/kit.lsc", "pub fn one() -> int:\n  1\n\npub fn ms[clock]() -> int:\n  clock.nowMs()\n"),
    ];
    let workspace = Workspace::new("package-unused-capability", &files);
    let lock = workspace.run(&["pkg", "lock", "app"]);
    assert!(lock.status.success(), "{}", stderr(&lock));
    let check = workspace.run(&["check", "app"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert!(
        stderr(&check).contains(
            "main.lsc:3:1: warning: `main` holds `clock` and `env` and never uses them: write `fn main[log]()`"
        ),
        "{}",
        stderr(&check)
    );
    let fixed = workspace.run(&["fix", "app"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    // package.lsc's line, then the count; each edit is in the log (L1.3).
    assert_eq!(
        stderr(&fixed),
        concat!(
            "lsc fix: dropped `env` from capabilities in app/package.lsc: no function holds it\n",
            "lsc fix: made 1 edit in 1 file; each edit is in .lightscript/fix.log\n",
        )
    );
    let log = workspace.read(".lightscript/fix.log");
    assert!(
        log.contains(
            "app/main.lsc: fixed\napp/main.lsc:3: `fn main[log, clock, env]():` -> `fn main[log]():`  [unused-capability]\n"
        ),
        "{log}"
    );
    assert_eq!(workspace.read("app/main.lsc"), "import kit\n\nfn main[log]():\n  log(kit.one())\n");
    assert_eq!(workspace.read("app/package.lsc"), app.replace("[log, clock, env]", "[log, clock]"));
    let again = workspace.run(&["check", "app"]);
    assert!(again.status.success() && stderr(&again).is_empty(), "{}", stderr(&again));
}

/// An optional capability declared in package.lsc (the grants design) goes the
/// same way: `lsc fix` takes `fs?` from `main`, which never uses it, and then
/// from package.lsc.
#[test]
fn a_package_fix_drops_an_unused_optional_capability_from_package_lsc() {
    let app =
        "Package(\n  name: \"acme/app\"\n  version: \"0.1.0\"\n  capabilities: [log, fs?]\n  deps: []\n)\n";
    let files = [("app/package.lsc", app), ("app/main.lsc", "fn main[log, fs?]():\n  log(1)\n")];
    let workspace = Workspace::new("package-unused-optional-capability", &files);
    let lock = workspace.run(&["pkg", "lock", "app"]);
    assert!(lock.status.success(), "{}", stderr(&lock));
    let check = workspace.run(&["check", "app"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert!(stderr(&check).contains("`main` holds `fs?` and never uses it"), "{}", stderr(&check));
    let fixed = workspace.run(&["fix", "app"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert!(
        stderr(&fixed)
            .contains("lsc fix: dropped `fs?` from capabilities in app/package.lsc: no function holds it\n"),
        "{}",
        stderr(&fixed)
    );
    assert_eq!(workspace.read("app/main.lsc"), "fn main[log]():\n  log(1)\n");
    assert_eq!(workspace.read("app/package.lsc"), app.replace("[log, fs?]", "[log]"));
}

/// Beside a `.test.lsc` file a folder's `main` is `main$program`, and it
/// keeps `signals`, which installs the signal handlers at start, while
/// `lsc fix <folder>` takes the `clock` it never uses
/// (docs/m5-capabilities.md, "Unused capabilities").
#[test]
fn a_folder_fix_beside_a_test_file_keeps_signals_in_main() {
    let files = [
        ("app/main.lsc", "fn main[signals, log, clock]():\n  log(1)\n"),
        ("app/one.test.lsc", "it \"adds\":\n  pass\n"),
    ];
    let workspace = Workspace::new("test-file-main-signals", &files);
    let fixed = workspace.run(&["fix", "app"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert_eq!(workspace.read("app/main.lsc"), "fn main[signals, log]():\n  log(1)\n", "{}", stderr(&fixed));
}

/// A `cpu.noYield:` block uses the `cpu.noYield` its function holds, so
/// `lsc check` gives no unused-capability warning for it and `lsc fix`
/// leaves the list as it is: dropping it would break the block, which
/// needs it (PREEMPT_SOURCE).
#[test]
fn a_cpu_no_yield_block_uses_the_capability() {
    let main = "fn spin[cpu.noYield](n: int in 0..10) -> int:\n  let i = 0\n  cpu.noYield:\n    while i < n:\n      now i = i.add(1, saturate)\n  i\n\nfn main[log, cpu]():\n  log(spin(3).text())\n";
    let files = [("main.lsc", main)];
    let workspace = Workspace::new("no-yield-uses", &files);
    let check = workspace.run(&["check", "main.lsc"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert!(!stderr(&check).contains("never uses"), "{}", stderr(&check));
    let fixed = workspace.run(&["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    workspace.assert_unchanged(&files);
}
