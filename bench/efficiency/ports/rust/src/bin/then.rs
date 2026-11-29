// 100,000 iterations of a thread A computing one(i) and a continuation
// thread B that joins A and adds 1; main joins B (bench/efficiency/then.lsc).
// then_tokio.rs is the async version.
fn one(n: i64) -> i64 {
    n
}

fn main() {
    let mut total: i64 = 0;
    for i in 0..100_000 {
        let first = std::thread::spawn(move || one(i));
        let next = std::thread::spawn(move || first.join().unwrap().saturating_add(1));
        total = total.saturating_add(next.join().unwrap());
    }
    println!("{total}");
}
