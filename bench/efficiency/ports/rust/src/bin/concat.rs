// 1,000,000 appends of 10 bytes to one String (bench/efficiency/concat.lsc).
fn main() {
    let mut s = String::new();
    for _ in 0..1_000_000 {
        s.push_str("0123456789");
    }
    println!("{}", s.len());
}
