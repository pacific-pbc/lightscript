//! Shared staging recipes for the non-package TLS test harnesses under
//! `lib/tls/harness/` and `lib/tls_client/harness/`, and the TLS fuzzer under
//! `fuzz/tls/`.
//!
//! Each harness builds an internal entry by copying `lib/tls` or
//! `lib/tls_client` sources with `pub ` stripped (programs have no exports),
//! adding the harness or fuzzer files (and, for `lib/tls` harnesses or
//! `fuzz/tls`, stubbing or renaming hook functions with exact-count asserts),
//! rewriting the manifest's name, capabilities, and relative dependency paths,
//! and invoking the caller's lock callback (`lsc pkg lock .`).
//!
//! Loaded via `#[path = "support/tls_harness.rs"] mod tls_harness;` by
//! `tests/l8_tls_roots.rs`, `tests/l8_tls_x509.rs`, `tests/l8_tls_handshake.rs`,
//! `tests/l8_tls_fuzz.rs`, and `tests/compiler_lsc_fix.rs` so the l8 tests and
//! the `waits` guards always stage the exact same programs. Holds no `#[test]`
//! functions of its own.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The 6 non-package TLS harness folders under `lib/tls/harness/` and
/// `lib/tls_client/harness/`.
pub const EXPECTED_HARNESS_DIRS: &[&str] = &[
    "lib/tls/harness/roots",
    "lib/tls/harness/x509",
    "lib/tls_client/harness/feed",
    "lib/tls_client/harness/handshake",
    "lib/tls_client/harness/real",
    "lib/tls_client/harness/wipe",
];

/// Recipe for one `lib/tls/harness/x509` program (`main.lsc` or `bounds.lsc`).
pub struct X509HarnessSpec {
    pub label: &'static str,
    pub slug: &'static str,
    pub main_file: &'static str,
    pub capabilities: &'static str,
}

pub const X509_MAIN: X509HarnessSpec = X509HarnessSpec {
    label: "lib/tls/harness/x509/main.lsc",
    slug: "tls_harness_x509_main",
    main_file: "main.lsc",
    capabilities: "fs.read, log",
};

pub const X509_BOUNDS: X509HarnessSpec = X509HarnessSpec {
    label: "lib/tls/harness/x509/bounds.lsc",
    slug: "tls_harness_x509_bounds",
    main_file: "bounds.lsc",
    capabilities: "log, clock, args",
};

pub const X509_HARNESSES: &[X509HarnessSpec] = &[X509_MAIN, X509_BOUNDS];

/// Recipe for one `lib/tls_client/harness/*` program.
pub struct TlsClientHarnessSpec {
    pub label: &'static str,
    pub slug: &'static str,
    pub capabilities: &'static str,
    pub library_skips: &'static [&'static str],
    pub harnesses: &'static [(&'static str, &'static [&'static str])],
}

pub const TLS_CLIENT_HANDSHAKE: TlsClientHarnessSpec = TlsClientHarnessSpec {
    label: "lib/tls_client/harness/handshake",
    slug: "program",
    capabilities: "log, net, listen, task, args, random, clock",
    library_skips: &["servercert.lsc", "signature.lsc"],
    harnesses: &[("handshake", &[])],
};

pub const TLS_CLIENT_REAL: TlsClientHarnessSpec = TlsClientHarnessSpec {
    label: "lib/tls_client/harness/real",
    slug: "real",
    capabilities: "log, net, listen, task, args, random, clock",
    library_skips: &[],
    harnesses: &[("handshake", &["main.lsc", "servercert.lsc", "signature.lsc"]), ("real", &[])],
};

pub const TLS_CLIENT_FEED: TlsClientHarnessSpec = TlsClientHarnessSpec {
    label: "lib/tls_client/harness/feed",
    slug: "feed",
    capabilities: "log, net, listen, task, args, random, clock",
    library_skips: &["servercert.lsc", "signature.lsc"],
    harnesses: &[("handshake", &["main.lsc"]), ("feed", &[])],
};

pub const TLS_CLIENT_WIPE: TlsClientHarnessSpec = TlsClientHarnessSpec {
    label: "lib/tls_client/harness/wipe",
    slug: "wipe",
    capabilities: "log, net, listen, task, args, random, clock, stdio",
    library_skips: &["servercert.lsc", "signature.lsc"],
    harnesses: &[("handshake", &["main.lsc"]), ("wipe", &[])],
};

pub const TLS_CLIENT_HARNESSES: &[TlsClientHarnessSpec] =
    &[TLS_CLIENT_HANDSHAKE, TLS_CLIENT_REAL, TLS_CLIENT_FEED, TLS_CLIENT_WIPE];

/// Copies every top-level `.lsc` file from `src_dir` (skipping `package.lsc`
/// and any file named in `skips`) into `dst_dir` with leading `pub ` stripped
/// so library sources compile as a standalone program.
pub fn copy_lsc_strip_pub(src_dir: &Path, dst_dir: &Path, skips: &[&str]) {
    let mut entries: Vec<PathBuf> =
        std::fs::read_dir(src_dir).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !path.is_file() || !name.ends_with(".lsc") || name == "package.lsc" || skips.contains(&name) {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let source = format!("\n{source}").replace("\npub ", "\n");
        std::fs::write(dst_dir.join(name), &source[1..]).unwrap();
    }
}

fn rewrite_relative_paths(manifest: &str, base_dir: &Path) -> String {
    let mut out = manifest.to_string();
    while let Some(at) = out.find("path: \"../") {
        let from = at + "path: \"".len();
        let end = from + out[from..].find('"').unwrap();
        let absolute = base_dir.join(&out[from..end]).canonicalize().unwrap();
        out.replace_range(from..end, absolute.to_str().unwrap());
    }
    out
}

/// Writes `lib/tls/signature.lsc` into `directory` with `verify` renamed
/// `realVerify` and `checkServerKey` renamed `realCheckServerKey` (asserting
/// each appears exactly once), plus `lib/tls/harness/x509/stub.lsc` beside it.
pub fn write_tls_stubbed_signature(checkout: &Path, directory: &Path) {
    let library = checkout.join("lib/tls");
    let source = std::fs::read_to_string(library.join("signature.lsc")).unwrap();
    let source = format!("\n{source}").replace("\npub ", "\n");
    assert_eq!(source.matches("\nfn verify(").count(), 1, "signature.lsc defines `verify` once");
    assert_eq!(
        source.matches("\nfn checkServerKey(").count(),
        1,
        "signature.lsc defines `checkServerKey` once"
    );
    let source = source
        .replace("\nfn verify(", "\nfn realVerify(")
        .replace("\nfn checkServerKey(", "\nfn realCheckServerKey(");
    std::fs::write(directory.join("signature.lsc"), &source[1..]).unwrap();
    std::fs::copy(library.join("harness/x509/stub.lsc"), directory.join("stub.lsc")).unwrap();
}

/// Stages `lib/tls`'s sources into `directory` as one program (`pub` dropped)
/// with a rewritten manifest declaring `capabilities`. When `keep_signature` is
/// false, `signature.lsc` is omitted so the caller can install the stubbed copy.
pub fn stage_tls_library_program(
    checkout: &Path,
    directory: &Path,
    manifest_name: &str,
    keep_signature: bool,
    capabilities: &str,
) {
    std::fs::create_dir_all(directory).unwrap();
    let library = checkout.join("lib/tls");
    let skips: &[&str] = if keep_signature { &[] } else { &["signature.lsc"] };
    copy_lsc_strip_pub(&library, directory, skips);
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    assert!(manifest.contains("capabilities: []"), "lib/tls's manifest changed: {manifest}");
    let manifest = manifest
        .replace("name: \"lsc/tls\"", &format!("name: \"{manifest_name}\""))
        .replace("capabilities: []", &format!("capabilities: [{capabilities}]"));
    let manifest = rewrite_relative_paths(&manifest, &library);
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
}

/// Stages `lib/tls/harness/x509` (`spec.main_file` as `main.lsc`, plus
/// `build.lsc` and the stubbed `signature.lsc`/`stub.lsc`) into `directory` and
/// runs `lock(directory)`.
pub fn stage_x509_program<F: FnMut(&Path)>(
    checkout: &Path,
    directory: &Path,
    spec: &X509HarnessSpec,
    mut lock: F,
) {
    stage_tls_library_program(checkout, directory, "lsc/tls_x509_test", false, spec.capabilities);
    let harness = checkout.join("lib/tls/harness/x509");
    write_tls_stubbed_signature(checkout, directory);
    std::fs::copy(harness.join("build.lsc"), directory.join("build.lsc")).unwrap();
    std::fs::copy(harness.join(spec.main_file), directory.join("main.lsc")).unwrap();
    lock(directory);
}

/// Stages `lib/tls/harness/roots` (`lib/tls` sources + stubbed signature +
/// `x509/build.lsc` + `roots/main.lsc` + `lib/tls_roots` dep) into `directory`
/// and runs `lock(directory)`.
pub fn stage_roots_program<F: FnMut(&Path)>(checkout: &Path, directory: &Path, mut lock: F) {
    stage_tls_library_program(checkout, directory, "lsc/tls_roots_test", false, "log, fs.read, env, args");
    let library = checkout.join("lib/tls");
    write_tls_stubbed_signature(checkout, directory);
    std::fs::copy(library.join("harness/x509/build.lsc"), directory.join("build.lsc")).unwrap();
    std::fs::copy(library.join("harness/roots/main.lsc"), directory.join("main.lsc")).unwrap();
    let mut manifest = std::fs::read_to_string(directory.join("package.lsc")).unwrap();
    let roots = checkout.join("lib/tls_roots").canonicalize().unwrap();
    let last = manifest.rfind(")]").expect("lib/tls's manifest ends its deps with `)]`");
    manifest.insert_str(
        last + 1,
        &format!(", Dep(name: \"tls_roots\", path: \"{}\", grant: [fs.read, env])", roots.display()),
    );
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    lock(directory);
}

/// `lib/tls_client`'s manifest as a program's: named `manifest_name`, declaring
/// `capabilities`, its relative dependency paths made absolute.
pub fn tls_client_manifest(checkout: &Path, manifest_name: &str, capabilities: &str) -> String {
    let library = checkout.join("lib/tls_client");
    let manifest = std::fs::read_to_string(library.join("package.lsc")).unwrap();
    assert!(
        manifest.contains("capabilities: [random, clock]"),
        "lib/tls_client's manifest changed: {manifest}"
    );
    let manifest = manifest
        .replace("name: \"lsc/tls_client\"", &format!("name: \"{manifest_name}\""))
        .replace("capabilities: [random, clock]", &format!("capabilities: [{capabilities}]"));
    rewrite_relative_paths(&manifest, &library)
}

/// Stages one `lib/tls_client/harness/*` program into `directory`, asserting no
/// harness file overwrites an already-staged file, and runs `lock(directory)`.
pub fn stage_tls_client_program<F: FnMut(&Path)>(
    checkout: &Path,
    directory: &Path,
    spec: &TlsClientHarnessSpec,
    mut lock: F,
) {
    std::fs::create_dir_all(directory).unwrap();
    let library = checkout.join("lib/tls_client");
    copy_lsc_strip_pub(&library, directory, spec.library_skips);
    for &(harness, skips) in spec.harnesses {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(library.join("harness").join(harness))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.is_file() && file.ends_with(".lsc") && !skips.contains(&file) {
                assert!(!directory.join(file).exists(), "{file} is in two of the program's sources");
                std::fs::copy(&path, directory.join(file)).unwrap();
            }
        }
    }
    std::fs::write(
        directory.join("package.lsc"),
        tls_client_manifest(checkout, "lsc/tls_handshake_test", spec.capabilities),
    )
    .unwrap();
    lock(directory);
}

/// Stages all 7 non-package TLS harness programs (`roots`, `x509/main.lsc`,
/// `x509/bounds.lsc`, and `tls_client`'s `handshake`, `real`, `feed`, `wipe`)
/// under `scratch_root`, asserting first that the subdirectories of
/// `lib/tls/harness/` and `lib/tls_client/harness/` match `EXPECTED_HARNESS_DIRS`.
pub fn stage_all_harness_programs<F: FnMut(&Path)>(
    checkout: &Path,
    scratch_root: &Path,
    mut lock: F,
) -> Vec<(String, PathBuf)> {
    let mut actual_dirs = BTreeSet::new();
    for base in [checkout.join("lib/tls/harness"), checkout.join("lib/tls_client/harness")] {
        for entry in std::fs::read_dir(&base).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                actual_dirs.insert(path.strip_prefix(checkout).unwrap().to_str().unwrap().to_string());
            }
        }
    }
    let expected_dirs: BTreeSet<String> = EXPECTED_HARNESS_DIRS.iter().map(|s| (*s).to_string()).collect();
    assert_eq!(
        actual_dirs, expected_dirs,
        "non-package TLS harness folders under lib/ changed; update tests/support/tls_harness.rs"
    );

    let mut out = Vec::new();

    let roots_dst = scratch_root.join("tls_harness_roots");
    stage_roots_program(checkout, &roots_dst, &mut lock);
    out.push(("lib/tls/harness/roots".to_string(), roots_dst));

    for spec in X509_HARNESSES {
        let dst = scratch_root.join(spec.slug);
        stage_x509_program(checkout, &dst, spec, &mut lock);
        out.push((spec.label.to_string(), dst));
    }

    for spec in TLS_CLIENT_HARNESSES {
        let dst = scratch_root.join(spec.label.replace('/', "_"));
        stage_tls_client_program(checkout, &dst, spec, &mut lock);
        out.push((spec.label.to_string(), dst));
    }

    out
}

/// Capabilities declared by the `fuzz/tls` program (`random` and `clock` for
/// `lib/tls_client` and timing; `fs.read` for `cases.txt` and replayed inputs).
pub const TLS_FUZZ_CAPABILITIES: &str = "log, args, clock, random, fs.read";

/// `source` with the function `name` defined once, renamed `to`.
fn rename_single_fn(source: &str, name: &str, to: &str) -> String {
    let from = format!("\nfn {name}(");
    assert_eq!(source.matches(&from).count(), 1, "the source defines `{name}` once");
    source.replace(&from, &format!("\nfn {to}("))
}

/// Whether `dir` contains any `.lsc` file (recursively).
fn dir_has_lsc(dir: &Path) -> bool {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if dir_has_lsc(&path) {
                return true;
            }
        } else if path.extension().is_some_and(|e| e == "lsc") {
            return true;
        }
    }
    false
}

/// Stages the `fuzz/tls` program into `directory` (copying `lib/tls_client`
/// sources with `pub ` stripped, renaming `serverPublicKey` and `verify` to
/// `realServerPublicKey` and `realVerify`, adding handshake/real helpers and
/// `fuzz/tls/*.lsc`, writing the `lsc/tls_fuzz` manifest) and runs
/// `lock(directory)`.
pub fn stage_tls_fuzz_program<F: FnMut(&Path)>(checkout: &Path, directory: &Path, mut lock: F) {
    std::fs::create_dir_all(directory).unwrap();
    let library = checkout.join("lib/tls_client");
    copy_lsc_strip_pub(&library, directory, &["servercert.lsc", "signature.lsc"]);
    for (file, from, to) in [
        ("servercert.lsc", "serverPublicKey", "realServerPublicKey"),
        ("signature.lsc", "verify", "realVerify"),
    ] {
        let source = std::fs::read_to_string(library.join(file)).unwrap();
        let source = format!("\n{source}").replace("\npub ", "\n");
        let source = rename_single_fn(&source, from, to);
        std::fs::write(directory.join(file), &source[1..]).unwrap();
    }
    for file in ["common.lsc", "trace.lsc", "server.lsc"] {
        assert!(!directory.join(file).exists(), "{file} is in two of the program's sources");
        std::fs::copy(library.join("harness/handshake").join(file), directory.join(file)).unwrap();
    }
    assert!(!directory.join("pki.lsc").exists(), "pki.lsc is in two of the program's sources");
    std::fs::copy(library.join("harness/real/pki.lsc"), directory.join("pki.lsc")).unwrap();
    let mut fuzz_entries: Vec<PathBuf> =
        std::fs::read_dir(checkout.join("fuzz/tls")).unwrap().map(|entry| entry.unwrap().path()).collect();
    fuzz_entries.sort();
    for path in fuzz_entries {
        if path.is_dir() {
            assert!(
                !dir_has_lsc(&path),
                "unexpected nested .lsc directory under fuzz/tls: {}",
                path.display()
            );
            continue;
        }
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !path.is_file() || !file.ends_with(".lsc") {
            continue;
        }
        let to = if file == "main.lsc" { file.to_string() } else { format!("fz_{file}") };
        assert!(!directory.join(&to).exists(), "{to} is in two of the program's sources");
        std::fs::copy(&path, directory.join(&to)).unwrap();
    }
    std::fs::write(
        directory.join("package.lsc"),
        tls_client_manifest(checkout, "lsc/tls_fuzz", TLS_FUZZ_CAPABILITIES),
    )
    .unwrap();
    lock(directory);
}
