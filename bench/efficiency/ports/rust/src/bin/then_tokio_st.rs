// 100,000 iterations of a task A computing one(i) and a continuation task B
// that awaits A and adds 1; main awaits B (bench/efficiency/then.lsc).
// On tokio's current_thread runtime: every task on the main thread, as
// a program whose tasks only hand values to each other is usually run.
fn one(n: i64) -> i64 {
    n
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut total: i64 = 0;
    for i in 0..100_000 {
        let first = tokio::spawn(async move { one(i) });
        let next = tokio::spawn(async move { first.await.unwrap().saturating_add(1) });
        total = total.saturating_add(next.await.unwrap());
    }
    println!("{total}");
}
