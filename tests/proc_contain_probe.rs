//! Real scratch-fork failures: the capability probe, not the caller or
//! requested command, receives SIGKILL or a nonzero exit. Production hooks
//! are unnecessary: patch only the ABI-check body in a fresh runtime home.
//! Linux cross-builds the same binaries; Darwin executes and checks them.

#[path = "support/patched_runtime.rs"]
mod patched_runtime;
#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn fresh() -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_contain_probe")
        .join(format!("{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn replace_function(source: &str, name: &str, replacement: &str) -> String {
    let prefix = format!("fn {name}(");
    let start = source.find(&prefix).expect("probe function exists");
    let text = &source[start..];
    let mut end = text.find(":\n").expect("signature ends") + 2;
    for line in text[end..].split_inclusive('\n') {
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        end += line.len();
    }
    format!("{}{}\n{}", &source[..start], replacement, &text[end..])
}

#[test]
fn killed_or_nonzero_probe_child_is_unsupported_without_starting_requested_child() {
    let dir = fresh();
    for (name, body, stage) in
        [("sigkill", "  systemKill(systemProcess(), 9)\n  7\n", 137), ("nonzero", "  7\n", 7)]
    {
        let home = dir.join(name);
        let compiler = patched_runtime::runtime_home(&home, |runtime| {
            let file = runtime.join("darwin.lsc");
            let source = std::fs::read_to_string(&file).unwrap();
            let replacement = format!("fn containAbiCheck() -> int:\n{body}");
            std::fs::write(&file, replace_function(&source, "containAbiCheck", &replacement)).unwrap();
        });
        let source = home.join("main.lsc");
        let marker = home.join("must-not-exist");
        std::fs::write(
            &source,
            format!(
                r#"
fn main[proc, log]() -> null | IoError:
  let i = 0
  while i < 2:
    p <= proc.start("/bin/sh", args: ["-c", "echo wrongly-started > {}"], contain: .tracked)
    if p is UnsupportedError:
      log(p.message)
    elif p is IoError:
      return p
    else:
      _ <= p.wait()
      return InvalidError(message: "probe failure started the requested command")
    now i = i.add(1, saturate)
  null
"#,
                marker.display()
            ),
        )
        .unwrap();
        let exe = home.join("probe");
        let mut build = Command::new(&compiler);
        build.args(["build", "--dev"]);
        if cfg!(target_os = "linux") {
            build.args(["--target", "arm64-macos"]);
        }
        build.arg(&source).arg("-o").arg(&exe);
        let output = shared_lsc::cpu_limit::run(&mut build, Duration::from_secs(600)).unwrap();
        assert!(
            output.status.success(),
            "{name}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        #[cfg(target_os = "macos")]
        {
            let output =
                shared_lsc::cpu_limit::run(&mut Command::new(&exe), Duration::from_secs(30)).unwrap();
            assert!(
                output.status.success(),
                "{name}: {:?}: {}{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let stdout = String::from_utf8_lossy(&output.stdout);
            let lines: Vec<_> = stdout.lines().collect();
            assert_eq!(lines.len(), 2, "{name}: original and cached failure must both return");
            assert_eq!(lines[0], lines[1], "{name}: cached diagnostic changed");
            assert!(lines[0].contains(&format!("[Mach ABI probe stage {stage}]")), "{name}: {stdout}");
            assert!(output.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&output.stderr));
            assert!(!marker.exists(), "{name}: refused start executed requested command");
        }
        #[cfg(not(target_os = "macos"))]
        let _ = stage;
    }
}
