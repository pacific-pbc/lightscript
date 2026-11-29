// 200,000 inserts, then 200,000 lookups, with String keys, in std's HashMap
// with its default SipHash hasher (bench/efficiency/map_string.lsc).
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<String, i64> = HashMap::new();
    for i in 0..200_000i64 {
        m.insert(format!("key-{i}"), i);
    }
    let mut total: i64 = 0;
    for i in 0..200_000i64 {
        total = total.saturating_add(m.get(&format!("key-{i}")).copied().unwrap_or(0));
    }
    println!("{total}");
}
