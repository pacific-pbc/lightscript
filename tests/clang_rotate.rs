//! A rotate compared with its own input gives the right answer.
//! clang 18's x86_64 backend turned `fshl(v, v, 56) == v`
//! into a compare of byte 0 with byte 7 alone (LLVM issue 108722, fixed in
//! LLVM 19), so it printed `periodic` for each value here whose bytes 0 and
//! 7 match. The program reads its value at run time: a constant folds
//! before the backend runs, and the wrong compare does not show.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::Command;

const PROGRAM: &str = "\
fn periodic(v: uint64) -> bool:
  low = v.bitAnd(255)
  v.shiftRight(8).bitOr(low.shiftLeft(56, wrap)) == v

fn main[args, log]():
  digits = (args.list().get(0) ?: \"0\").bytes()
  let v = uint64(0)
  let i = 0
  while i < digits.length():
    now v = v.mul(10, wrap).add(uint64(digits[i]).sub(48, wrap), wrap)
    now i = i + 1
  _ <= log.out(if periodic(v): \"periodic\" else: \"not periodic\")
";

#[test]
fn a_rotate_compared_with_its_input_is_right() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("clang_rotate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rotate.lsc"), PROGRAM).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .arg("build")
        .arg(dir.join("rotate.lsc"))
        .arg("-o")
        .arg(dir.join("rotate"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    for (value, answer) in [
        ("36028797027352576", "not periodic"), // 0x0080000000800000
        ("72057594037927937", "not periodic"), // 0x0100000000000001
        ("72340172838076673", "periodic"),     // 0x0101010101010101
        ("9259542123273814144", "periodic"),   // 0x8080808080808080
        ("0", "periodic"),
        ("1", "not periodic"),
    ] {
        let ran = Command::new(dir.join("rotate")).arg(value).output().unwrap();
        assert!(ran.status.success(), "{value}: {}", String::from_utf8_lossy(&ran.stderr));
        assert_eq!(String::from_utf8_lossy(&ran.stdout), format!("{answer}\n"), "{value}");
    }
}
