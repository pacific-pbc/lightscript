// 10,000,000 integers summed through a generator: an iterator made by
// std::iter::from_fn over captured state, the closest stable Rust has to a
// generator (bench/efficiency/m25-generator.lsc).
fn numbers(limit: i64) -> impl Iterator<Item = i64> {
    let mut index = 0;
    std::iter::from_fn(move || {
        if index < limit {
            let value = index;
            index += 1;
            Some(value)
        } else {
            None
        }
    })
}

fn main() {
    let rounds = (std::env::args().count() as i64 - 1).saturating_add(1);
    let limit = rounds.saturating_mul(10_000_000);
    let mut total: i64 = 0;
    for value in numbers(limit) {
        total = total.saturating_add(value);
    }
    println!("{total}");
}
