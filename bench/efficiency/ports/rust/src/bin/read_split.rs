// bench/efficiency/read_split.lsc in Rust as Rust is written: read_to_string
// (one read and a UTF-8 check) and split('\n') collected into a Vec<&str>,
// five times each; the rows are the medians.
use std::time::Instant;

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

fn main() {
    let path = std::env::args().nth(1).expect("expected input path");
    let mut read_ms = Vec::new();
    let mut split_ms = Vec::new();
    let mut bytes = 0;
    let mut lines = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let source = std::fs::read_to_string(&path).expect("read");
        let read = Instant::now();
        let parts: Vec<&str> = source.split('\n').collect();
        let split = Instant::now();
        read_ms.push(read.duration_since(started).as_millis());
        split_ms.push(split.duration_since(read).as_millis());
        bytes = source.len();
        lines = parts.len();
    }
    println!("bytes={bytes}");
    println!("lines={lines}");
    println!("read_ms={}", median(&mut read_ms));
    println!("split_ms={}", median(&mut split_ms));
}
