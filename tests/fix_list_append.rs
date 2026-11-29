//! `lsc fix`'s writers that add an item to the end of a list go through
//! one helper (compiler/lsc2/fix_list_append.lsc, `fxAppendItem`), which
//! writes no `,,` after a list that ends in a comma. Each writer whose
//! error a program can reach, end to end, on a list that ends in a comma:
//! the main-signature repair adding a type to an import's `{...}`, and the
//! retired lsc/base64 rewrite adding a label to a call's arguments. The
//! call-list (`call-capability-list`) and declaration-list
//! (`held-capability`) writers have theirs in tests/fix_call_list.rs and
//! tests/fix_held_tests.rs; compiler/lsc2/fix_list_append.test.lsc tests
//! the helper on each list kind.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, source: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_list_append")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Each case: its source, then the lines `lsc fix` leaves, after which the
/// program checks clean.
#[test]
fn lsc_fix_adds_to_a_list_that_ends_in_a_comma() {
    let cases: [(&str, &str, &[&str]); 2] = [
        (
            "import",
            "import lsc/regex.{compile,}\n\nfn main[log]():\n  r = compile(\"a+\")!\n  _ <= log.out(r.matches(\"aa\"))\n",
            &["import lsc/regex.{compile, RegexError}", "fn main[log]() -> null | RegexError:"],
        ),
        (
            "arguments",
            "import lsc/base64\n\nfn main():\n  b = base64.decodeLenient(\"aGk=\",)!\n  print(b.length())\n",
            &["Bytes.fromBase64(\"aGk=\", lenient: true)"],
        ),
    ];
    for (name, source, lines) in cases {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(fix.status.success(), "{name}: lsc fix failed:\n{}\n{fixed}", text(&fix.stderr));
        for line in lines {
            assert!(fixed.contains(line), "{name}: `{line}` not in:\n{fixed}");
        }
        assert!(!fixed.contains(",,"), "{name}:\n{fixed}");
        let after = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(after.status.success(), "{name}: check after fix:\n{}\n{fixed}", text(&after.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
