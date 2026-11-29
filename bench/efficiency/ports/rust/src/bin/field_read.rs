// The loops of bench/efficiency/field_read.lsc, written as Rust is written:
// each `readN` borrows its struct (`&FN`) and reads one field.
use std::time::Instant;

#[allow(dead_code)]
struct F0 {
    n: i64,
}

#[allow(dead_code)]
struct F4 {
    n: i64,
    a: String,
    b: String,
    c: String,
    d: String,
}

#[allow(dead_code)]
struct F16 {
    n: i64,
    a: String,
    b: String,
    c: String,
    d: String,
    e: String,
    f: String,
    g: String,
    h: String,
    i: String,
    j: String,
    k: String,
    l: String,
    m: String,
    o: String,
    p: String,
    q: String,
}

fn str(n: i64) -> String {
    format!("buffer {n}")
}

macro_rules! read {
    ($name:literal, $s:expr, $count:expr) => {{
        let started = Instant::now();
        let mut total: i64 = 0;
        let mut i = 0;
        while i < $count {
            total = total.saturating_add($s.n);
            i += 1;
        }
        println!("{} total={total}", $name);
        started.elapsed().as_millis() as i64
    }};
}

fn read0(s: &F0, count: i64) -> i64 {
    read!("read0", s, count)
}

fn read4(s: &F4, count: i64) -> i64 {
    read!("read4", s, count)
}

fn read16(s: &F16, count: i64) -> i64 {
    read!("read16", s, count)
}

fn main() {
    let count = 10_000_000;
    println!("field_read0_ms={}", read0(&F0 { n: 1 }, count));
    let f4 = F4 { n: 1, a: str(1), b: str(2), c: str(3), d: str(4) };
    println!("field_read4_ms={}", read4(&f4, count));
    let f16 = F16 {
        n: 1,
        a: str(1),
        b: str(2),
        c: str(3),
        d: str(4),
        e: str(5),
        f: str(6),
        g: str(7),
        h: str(8),
        i: str(9),
        j: str(10),
        k: str(11),
        l: str(12),
        m: str(13),
        o: str(14),
        p: str(15),
        q: str(16),
    };
    println!("field_read16_ms={}", read16(&f16, count));
}
