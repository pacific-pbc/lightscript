// Pass a 1,000-item list 1,000,000 times (bench/efficiency/list_pass.lsc),
// written as Rust is written: `first` borrows a slice.
use std::time::Instant;

fn first(xs: &[i64]) -> i64 {
    xs.first().copied().unwrap_or(0)
}

fn main() {
    let mut xs: Vec<i64> = Vec::new();
    for i in 0..1000 {
        xs.push(i);
    }
    let started = Instant::now();
    let mut total: i64 = 0;
    let mut n = 0;
    while n < 1_000_000 {
        total = total.saturating_add(first(&xs));
        n += 1;
    }
    println!("total={total}");
    println!("list_pass_ms={}", started.elapsed().as_millis());
}
