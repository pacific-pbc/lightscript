// 10,000,000 integers through nested generators, each an iterator made by
// std::iter::from_fn over captured state, as m25_generator.rs's is, with a
// `continue` and a `break` in the inner loop
// (bench/efficiency/generator_nested.lsc).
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
    let outer = rounds.saturating_mul(1000);
    let mut total: i64 = 0;
    for a in numbers(outer) {
        for b in numbers(10001) {
            if b == 10000 {
                break;
            }
            if b & 7 == 3 {
                continue;
            }
            total = total.saturating_add(a ^ b);
        }
    }
    println!("{total}");
}
