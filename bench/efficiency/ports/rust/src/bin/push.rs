// 1,000,000 pushes to a Vec, then a sum (bench/efficiency/push.lsc).
fn main() {
    let mut xs: Vec<i64> = Vec::new();
    for i in 0..1_000_000 {
        xs.push(i);
    }
    let mut total: i64 = 0;
    for value in &xs {
        total = total.saturating_add(*value);
    }
    println!("{total}");
}
