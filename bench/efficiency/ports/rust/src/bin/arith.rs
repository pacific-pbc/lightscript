// 100,000,000 saturating adds (bench/efficiency/arith.lsc).
fn main() {
    let mut total: i64 = 0;
    for i in 0..100_000_000i64 {
        total = total.saturating_add(i);
    }
    println!("{total}");
}
