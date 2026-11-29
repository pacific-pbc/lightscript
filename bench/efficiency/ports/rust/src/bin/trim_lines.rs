// bench/efficiency/trim_lines.lsc in Rust as Rust is written: the same
// generated text, split('\n') collected into a Vec<&str>, then str::trim
// (Unicode White_Space at both ends, as lsc's trim) and starts_with on each
// line, five times each; the rows are the medians.
use std::time::Instant;

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

// The LCG's next state: (s * 1103515245 + 12345) mod 2^31.
fn next(s: i64) -> i64 {
    s.wrapping_mul(1103515245).wrapping_add(12345) & 2147483647
}

fn body(a: i64, c: i64) -> String {
    let n = a % 100000;
    let kind = c / 256 % 20;
    match kind {
        0 | 1 => format!("import pkg/mod{n}"),
        2 => format!("import\tnot/counted{n}"),
        3 => String::new(),
        4 => format!("label = \"caf\u{e9} \u{65e5}\u{672c}\u{200b}\u{3000}x\" + s{n}"),
        5 => format!("\u{feff}import hidden{n}"),
        6 => format!("// import {n}"),
        _ => format!("let v{n} = compute(v{}, \"text\")", n + 1),
    }
}

fn generate(seed: i64, count: usize) -> String {
    let leads = ["", "  ", "    ", "\t", "\t\t", " \t ", "\u{3000}", "\u{a0}\u{2003}"];
    let trails = ["", " ", "   ", "\t", " \t", "\u{a0}", "\u{3000}\u{85}", " \r"];
    let mut lines: Vec<String> = Vec::with_capacity(count);
    let mut s = seed;
    for _ in 0..count {
        s = next(s);
        let a = s;
        s = next(s);
        let b = s;
        s = next(s);
        let c = s;
        let lead = leads[(a / 256 % 8) as usize];
        let trail = trails[(b / 256 % 8) as usize];
        lines.push(format!("{lead}{}{trail}", body(a, c)));
    }
    lines.join("\n")
}

fn main() {
    let argc = std::env::args().count() as i64 - 1;
    let text = generate(12345 + argc, 850000);
    let mut split_ms = Vec::new();
    let mut trim_ms = Vec::new();
    let mut total_ms = Vec::new();
    let mut lines = 0;
    let mut imports = 0;
    let mut trimmed = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let parts: Vec<&str> = text.split('\n').collect();
        let split = Instant::now();
        let mut found = 0;
        let mut kept = 0;
        for line in &parts {
            let t = line.trim();
            if t.starts_with("import ") {
                found += 1;
            }
            kept += t.len();
        }
        let done = Instant::now();
        split_ms.push(split.duration_since(started).as_millis());
        trim_ms.push(done.duration_since(split).as_millis());
        total_ms.push(done.duration_since(started).as_millis());
        lines = parts.len();
        imports = found;
        trimmed = kept;
    }
    println!("bytes={}", text.len());
    println!("lines={lines}");
    println!("imports={imports}");
    println!("trimmed_bytes={trimmed}");
    println!("split_ms={}", median(&mut split_ms));
    println!("trim_ms={}", median(&mut trim_ms));
    println!("total_ms={}", median(&mut total_ms));
}
