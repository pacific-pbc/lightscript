// 100 full copies of an 8 MB Vec with clone, each written and read
// (bench/efficiency/cow_copy.lsc).
fn main() {
    let mut base: Vec<i64> = Vec::new();
    for i in 0..1_000_000 {
        base.push(i);
    }
    let mut total: i64 = 0;
    for round in 0..100 {
        let mut copy = base.clone();
        if !copy.is_empty() {
            copy[0] = round;
            total = total.saturating_add(copy[0]);
        }
        total = total.saturating_add(copy.get(999_999).copied().unwrap_or(0));
    }
    println!("{total}");
}
