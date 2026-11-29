// The loops of bench/efficiency/value_copy.lsc, written as Rust is written:
// each union is an enum, `c = u` is a borrow (`let c = &u`), and `passN`
// takes `&U`. So a copy costs what a borrow costs; the lsc program pays its
// value copies (reference counts) instead.
use std::time::Instant;

#[allow(dead_code)]
struct S0 {
    n: i64,
}

#[allow(dead_code)]
struct S1 {
    a: String,
}

#[allow(dead_code)]
struct S4 {
    a: String,
    b: String,
    c: String,
    d: String,
}

#[allow(dead_code)]
struct S16 {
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
    n: String,
    o: String,
    p: String,
}

#[allow(dead_code)]
struct Other {
    n: i64,
}

#[allow(dead_code)]
enum U0 {
    S0(S0),
    Other(Other),
}

#[allow(dead_code)]
enum U1 {
    S1(S1),
    Other(Other),
}

#[allow(dead_code)]
enum U4 {
    S4(S4),
    Other(Other),
}

#[allow(dead_code)]
// Inline, as the LightScript union is; boxing S16 would not change the loops.
#[allow(clippy::large_enum_variant)]
enum U16 {
    S16(S16),
    Other(Other),
}

fn pass0(u: &U0) -> i64 {
    if matches!(u, U0::Other(_)) { 0 } else { 1 }
}

fn pass1(u: &U1) -> i64 {
    if matches!(u, U1::Other(_)) { 0 } else { 1 }
}

fn pass4(u: &U4) -> i64 {
    if matches!(u, U4::Other(_)) { 0 } else { 1 }
}

fn pass16(u: &U16) -> i64 {
    if matches!(u, U16::Other(_)) { 0 } else { 1 }
}

// A heap string of its own, so each field has a separate buffer.
fn str(n: i64) -> String {
    format!("buffer {n}")
}

fn elapsed(started: Instant) -> i64 {
    started.elapsed().as_millis() as i64
}

// One timed loop: `$test` decides whether the iteration counts.
macro_rules! timed {
    ($name:literal, $count:expr, $test:expr) => {{
        let started = Instant::now();
        let mut total: i64 = 0;
        let mut i = 0;
        while i < $count {
            total = total.saturating_add($test);
            i += 1;
        }
        println!("{} total={total}", $name);
        elapsed(started)
    }};
}

fn copy0(u: &U0, count: i64) -> i64 {
    timed!("copy0", count, {
        let c = u;
        if matches!(c, U0::S0(_)) { 1 } else { 0 }
    })
}

fn copy1(u: &U1, count: i64) -> i64 {
    timed!("copy1", count, {
        let c = u;
        if matches!(c, U1::S1(_)) { 1 } else { 0 }
    })
}

fn copy4(u: &U4, count: i64) -> i64 {
    timed!("copy4", count, {
        let c = u;
        if matches!(c, U4::S4(_)) { 1 } else { 0 }
    })
}

fn copy16(u: &U16, count: i64) -> i64 {
    timed!("copy16", count, {
        let c = u;
        if matches!(c, U16::S16(_)) { 1 } else { 0 }
    })
}

fn call0(u: &U0, count: i64) -> i64 {
    timed!("call0", count, pass0(u))
}

fn call1(u: &U1, count: i64) -> i64 {
    timed!("call1", count, pass1(u))
}

fn call4(u: &U4, count: i64) -> i64 {
    timed!("call4", count, pass4(u))
}

fn call16(u: &U16, count: i64) -> i64 {
    timed!("call16", count, pass16(u))
}

fn main() {
    let count = 10_000_000;
    let u0 = U0::S0(S0 { n: 1 });
    let u1 = U1::S1(S1 { a: str(1) });
    let u4 = U4::S4(S4 { a: str(1), b: str(2), c: str(3), d: str(4) });
    let u16 = U16::S16(S16 {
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
        n: str(14),
        o: str(15),
        p: str(16),
    });
    println!("copy0_ms={}", copy0(&u0, count));
    println!("copy1_ms={}", copy1(&u1, count));
    println!("copy4_ms={}", copy4(&u4, count));
    println!("copy16_ms={}", copy16(&u16, count));
    println!("call0_ms={}", call0(&u0, count));
    println!("call1_ms={}", call1(&u1, count));
    println!("call4_ms={}", call4(&u4, count));
    println!("call16_ms={}", call16(&u16, count));
}
