// 10 rounds of mapping x => x * 2 over 1,000,000 items into a new Vec
// (bench/efficiency/closure_map.lsc).
// Pushes one at a time, as the .lsc does.
#[allow(clippy::same_item_push)]
fn main() {
    let mut xs: Vec<i64> = Vec::new();
    for _ in 0..1_000_000 {
        xs.push(7);
    }
    let mut total: i64 = 0;
    for _ in 0..10 {
        let doubled: Vec<i64> = xs.iter().map(|x| x * 2).collect();
        for d in &doubled {
            total = total.saturating_add(*d);
        }
    }
    println!("{total}");
}
