// 8 rounds of 200,000 small string allocations on one thread
// (bench/efficiency/alloc_serial.lsc).
fn churn(_n: i64) -> i64 {
    let mut total: i64 = 0;
    for i in 0..200_000i64 {
        let s = i.to_string();
        total = total.saturating_add(s.len() as i64);
    }
    total
}

fn main() {
    let mut total: i64 = 0;
    for round in 0..8 {
        total = total.saturating_add(churn(round));
    }
    println!("{total}");
}
