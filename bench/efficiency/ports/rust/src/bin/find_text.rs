// bench/efficiency/find_text.lsc in Rust as Rust is written: the same
// generated files, then str::contains of each part in each file, five
// times; contains_ms is the median. Then 20 searches of 1 MB of "a" for
// 80 bytes of "a" with one "b" in the middle (periodic_ms).
use std::time::Instant;

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

// The LCG's next state: (s * 1103515245 + 12345) mod 2^31.
fn next(s: i64) -> i64 {
    s.wrapping_mul(1103515245).wrapping_add(12345) & 2147483647
}

fn line(a: i64, c: i64) -> String {
    let n = a % 1000;
    let kind = c / 256 % 16;
    match kind {
        0..=2 => format!("import lib/pkg{n}/mod.lsc"),
        3 => String::new(),
        4 => format!("  label = \"caf\u{e9} \u{65e5}\u{672c} x\" + s{n}"),
        5 => format!("  // see tools/testrunner/case{n}.md"),
        6 => format!("  path = \"fixtures/data{n}.json\""),
        _ => format!("  let v{n} = compute(v{}, \"text\")", n + 1),
    }
}

fn generate(seed: i64, count: usize, lines: usize) -> Vec<String> {
    let mut files = Vec::with_capacity(count);
    let mut s = seed;
    for _ in 0..count {
        let mut out: Vec<String> = Vec::with_capacity(lines);
        for _ in 0..lines {
            s = next(s);
            let a = s;
            s = next(s);
            out.push(line(a, s));
        }
        files.push(out.join("\n"));
    }
    files
}

fn main() {
    let argc = std::env::args().count() as i64 - 1;
    let files = generate(12345 + argc, 500, 300);
    let parts = [
        "lib/pkg7/mod.lsc",
        "lib/pkg999/mod.lsc",
        "tools/testrunner/case12.md",
        "fixtures/data5.json",
        "fixtures/data1000.json",
        "lib/testrunner/affected.lsc",
        "project-2/clip/main.lsc",
        "\u{65e5}\u{672c}\u{8a9e}",
        "compute(v0,",
        "import lib/pkg42/mod.lsc",
        "testrunner_affected",
        "\"text\")\n  let v999 ",
    ];
    let bytes: usize = files.iter().map(|f| f.len()).sum();
    let mut contains_ms = Vec::new();
    let mut found = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let mut hits = 0;
        for part in &parts {
            for text in &files {
                if text.contains(part) {
                    hits += 1;
                }
            }
        }
        contains_ms.push(started.elapsed().as_millis());
        found = hits;
    }
    let long = "a".repeat(1000000);
    let periodic_part = format!("{}b{}", "a".repeat(40), "a".repeat(39));
    let started = Instant::now();
    let mut periodic_found = 0;
    for _ in 0..20 {
        if std::hint::black_box(&long).contains(periodic_part.as_str()) {
            periodic_found += 1;
        }
    }
    let periodic_ms = started.elapsed().as_millis();
    println!("bytes={bytes}");
    println!("found={found}");
    println!("periodic_found={periodic_found}");
    println!("contains_ms={}", median(&mut contains_ms));
    println!("periodic_ms={periodic_ms}");
}
