// 10,000,000 integers summed by a loop whose limit comes from the argument
// count, so it is not a constant (bench/efficiency/m25-while.lsc).
fn main() {
    let rounds = (std::env::args().count() as i64 - 1).saturating_add(1);
    let limit = rounds.saturating_mul(10_000_000);
    let mut total: i64 = 0;
    let mut index = 0;
    while index < limit {
        total = total.saturating_add(index);
        index += 1;
    }
    println!("{total}");
}
