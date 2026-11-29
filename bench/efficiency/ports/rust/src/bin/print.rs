// 100,000 lines through println!, Rust's default print: stdout is line
// buffered, so one write per line (bench/efficiency/print.lsc).
fn main() {
    for i in 0..100_000 {
        println!("{i}");
    }
}
