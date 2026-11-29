// 100,000 OS threads, each started and joined in turn
// (bench/efficiency/spawn.lsc). spawn_tokio.rs is the async version.
fn one(n: i64) -> i64 {
    n
}

fn main() {
    let mut total: i64 = 0;
    for i in 0..100_000 {
        let v = std::thread::spawn(move || one(i)).join().unwrap();
        total = total.saturating_add(v);
    }
    println!("{total}");
}
