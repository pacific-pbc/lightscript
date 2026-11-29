// 1,000,000 calls of a method that appends three pieces to a field
// (bench/efficiency/field_append.lsc).
struct Out {
    output: String,
}

impl Out {
    #[inline(never)]
    fn key(&mut self, key: &str) {
        self.output.push_str(",\"");
        self.output.push_str(key);
        self.output.push_str("\":");
    }
}

fn main() {
    let mut o = Out { output: String::new() };
    let key = std::hint::black_box("abcdef");
    for _ in 0..1_000_000 {
        o.key(key);
    }
    println!("{}", o.output.len());
}
