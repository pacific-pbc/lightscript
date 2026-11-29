// 8 threads, each making 200,000 small string allocations at once
// (bench/efficiency/alloc_parallel.lsc).
fn churn(_n: i64) -> i64 {
    let mut total: i64 = 0;
    for i in 0..200_000i64 {
        let s = i.to_string();
        total = total.saturating_add(s.len() as i64);
    }
    total
}

fn main() {
    let parts: Vec<i64> = std::thread::scope(|scope| {
        let handles: Vec<_> = (1..=8).map(|n| scope.spawn(move || churn(n))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut total: i64 = 0;
    for part in parts {
        total = total.saturating_add(part);
    }
    println!("{total}");
}
