// 200,000 inserts, then 200,000 lookups, with int keys, in std's HashMap
// with its default SipHash hasher (bench/efficiency/map_int.lsc).
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<i64, i64> = HashMap::new();
    for i in 0..200_000 {
        m.insert(i, i);
    }
    let mut total: i64 = 0;
    for i in 0..200_000 {
        total = total.saturating_add(m.get(&i).copied().unwrap_or(0));
    }
    println!("{total}");
}
