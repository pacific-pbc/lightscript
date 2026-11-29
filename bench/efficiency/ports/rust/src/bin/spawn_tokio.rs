// 100,000 tokio tasks, each spawned and awaited in turn, on tokio's default
// multi-thread runtime (bench/efficiency/spawn.lsc).
fn one(n: i64) -> i64 {
    n
}

#[tokio::main]
async fn main() {
    let mut total: i64 = 0;
    for i in 0..100_000 {
        let v = tokio::spawn(async move { one(i) }).await.unwrap();
        total = total.saturating_add(v);
    }
    println!("{total}");
}
