// The loops of bench/efficiency/small_eq.lsc, written as Rust is written:
// derived PartialEq, values borrowed. Each pass compares `xs[k]` with
// `ys[k]` for k = i & 1, as the lsc program does, so LLVM cannot hoist the
// compare out of the loop.
use std::time::Instant;

#[derive(PartialEq)]
struct Name {
    text: String,
}

#[derive(PartialEq)]
struct Units {
    units: Vec<String>,
}

#[derive(PartialEq)]
struct Empty {
    units: Vec<String>,
}

#[allow(dead_code)]
#[derive(PartialEq)]
struct Two {
    n: i64,
}

#[allow(dead_code)]
#[derive(PartialEq)]
enum Part {
    Units(Units),
    Two(Two),
}

fn str(n: i64) -> String {
    format!("unit {n}")
}

// `$test` is a closure of the pair one pass compares.
macro_rules! timed {
    ($name:literal, $count:expr, $xs:expr, $ys:expr, $test:expr) => {{
        let (xs, ys, test) = ($xs, $ys, $test);
        let started = Instant::now();
        let mut total: i64 = 0;
        let mut i: i64 = 0;
        while i < $count {
            let k = (i & 1) as usize;
            if test(&xs[k], &ys[k]) {
                total = total.saturating_add(1);
            }
            i += 1;
        }
        println!("{} total={total}", $name);
        started.elapsed().as_millis() as i64
    }};
}

fn eq_name(xs: &[Name], ys: &[Name], count: i64) -> i64 {
    timed!("name", count, xs, ys, |x: &Name, y: &Name| x == y)
}

fn eq_empty(xs: &[Empty], ys: &[Empty], count: i64) -> i64 {
    timed!("empty", count, xs, ys, |x: &Empty, y: &Empty| x == y)
}

fn eq_units(xs: &[Units], ys: &[Units], count: i64) -> i64 {
    timed!("units", count, xs, ys, |x: &Units, y: &Units| x == y)
}

fn eq_part(xs: &[Part], ys: &[Part], count: i64) -> i64 {
    timed!("part", count, xs, ys, |x: &Part, y: &Part| x == y)
}

fn eq_by_hand(xs: &[Units], ys: &[Units], count: i64) -> i64 {
    timed!("byhand", count, xs, ys, |x: &Units, y: &Units| {
        x.units.len() == y.units.len()
            && x.units.first().map(String::as_str).unwrap_or("")
                == y.units.first().map(String::as_str).unwrap_or("")
    })
}

// Two separate values, equal to each other: one of `xs` or `ys`.
fn names() -> Vec<Name> {
    vec![Name { text: str(1) }, Name { text: str(1) }]
}

fn empties() -> Vec<Empty> {
    vec![Empty { units: vec![] }, Empty { units: vec![] }]
}

fn units() -> Vec<Units> {
    vec![Units { units: vec![str(1)] }, Units { units: vec![str(1)] }]
}

fn parts() -> Vec<Part> {
    vec![Part::Units(Units { units: vec![str(1)] }), Part::Units(Units { units: vec![str(1)] })]
}

fn main() {
    let count = 10_000_000;
    println!("eq_name_ms={}", eq_name(&names(), &names(), count));
    println!("eq_empty_list_ms={}", eq_empty(&empties(), &empties(), count));
    println!("eq_one_unit_list_ms={}", eq_units(&units(), &units(), count));
    println!("eq_union_one_unit_ms={}", eq_part(&parts(), &parts(), count));
    println!("eq_by_hand_ms={}", eq_by_hand(&units(), &units(), count));
}
