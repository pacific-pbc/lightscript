// Structural == on small values, 2,000,000 times each
// (bench/efficiency/small_eq_paths.lsc), written as Rust is written:
// `Vec<i64>` and a derived PartialEq, values borrowed. Each pass compares
// `xs[k]` with `ys[k]` for k = i & 1, as the lsc program does, so LLVM
// cannot hoist the compare out of the loop.
use std::time::Instant;

#[derive(PartialEq)]
struct Spot {
    depth: i64,
    key: String,
    path: Vec<i64>,
}

// A path of `length` items, built by pushes, so two calls give two buffers.
fn path(length: i64, last: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut i = 1;
    while i < length {
        out.push(i);
        i += 1;
    }
    out.push(last);
    out
}

// Two separate paths, equal to each other.
fn paths(length: i64, last: i64) -> Vec<Vec<i64>> {
    vec![path(length, last), path(length, last)]
}

fn eq_paths(name: &str, xs: &[Vec<i64>], ys: &[Vec<i64>], count: i64) {
    let started = Instant::now();
    let mut total: i64 = 0;
    let mut i: i64 = 0;
    while i < count {
        let k = (i & 1) as usize;
        if xs[k] == ys[k] {
            total = total.saturating_add(1);
        }
        i += 1;
    }
    let ms = started.elapsed().as_millis();
    println!("{name} true={total} ms={ms}");
}

fn eq_spots(name: &str, xs: &[Spot], ys: &[Spot], count: i64) {
    let started = Instant::now();
    let mut total: i64 = 0;
    let mut i: i64 = 0;
    while i < count {
        let k = (i & 1) as usize;
        if xs[k] == ys[k] {
            total = total.saturating_add(1);
        }
        i += 1;
    }
    let ms = started.elapsed().as_millis();
    println!("{name} true={total} ms={ms}");
}

fn spot(key: String) -> Spot {
    Spot { depth: 3, key, path: path(4, 9) }
}

fn main() {
    let count = 2_000_000;
    eq_paths("path1_equal", &paths(1, 9), &paths(1, 9), count);
    eq_paths("path2_equal", &paths(2, 9), &paths(2, 9), count);
    eq_paths("path4_equal", &paths(4, 9), &paths(4, 9), count);
    eq_paths("path8_equal", &paths(8, 9), &paths(8, 9), count);
    eq_paths("path8_last_differs", &paths(8, 9), &paths(8, 7), count);
    let shared = paths(8, 9);
    eq_paths("path8_same_buffer", &shared, &shared, count);
    eq_spots(
        "spot_equal",
        &[spot("k".to_string() + "ey"), spot("k".to_string() + "ey")],
        &[spot("ke".to_string() + "y"), spot("ke".to_string() + "y")],
        count,
    );
}
