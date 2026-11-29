// Port of bench/efficiency/long_label.lsc: a large program's long-label scan on
// a 100 KB label. The sets hold `&str`s borrowed from the pool,
// as a Rust program would write it.
use std::collections::HashSet;
use std::time::Instant;

fn median(xs: &mut Vec<u128>) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

fn words(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let characters: Vec<char> = value.chars().collect();
    let mut current = String::new();
    let mut before: Option<char> = None;
    for at in 0..characters.len() {
        let point = characters[at];
        if point.is_alphabetic() || point.is_numeric() {
            let following = characters.get(at + 1).copied();
            if let (false, Some(b)) = (current.is_empty(), before) {
                let digits = (point.is_numeric() && b.is_alphabetic())
                    || (point.is_alphabetic() && b.is_numeric());
                let capital_run = point.is_uppercase()
                    && b.is_uppercase()
                    && following.map_or(false, |f| f.is_lowercase());
                if (point.is_uppercase() && b.is_lowercase()) || digits || capital_run {
                    found.push(current.to_lowercase());
                    current = String::new();
                }
            }
            current.push(point);
            before = Some(point);
        } else {
            if !current.is_empty() {
                found.push(current.to_lowercase());
            }
            current = String::new();
            before = None;
        }
    }
    if !current.is_empty() {
        found.push(current.to_lowercase());
    }
    found
}

fn ascii(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    for c in value.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            found.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        found.push(current);
    }
    found
}

fn joins(found: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    for at in 0..found.len() {
        let mut joined = String::new();
        for piece in found.iter().skip(at).take(5) {
            joined.push_str(piece);
            all.push(joined.clone());
        }
    }
    all
}

fn main() {
    let filler = "lorem ipsum dolor sit amet ".repeat(1850);
    let label = format!("{filler}City {filler}");
    let mut split_ms = Vec::new();
    let mut joins_ms = Vec::new();
    let mut unique_ms = Vec::new();
    let mut set_ms = Vec::new();
    let mut total_ms = Vec::new();
    let mut pooled_count = 0;
    let mut distinct = 0;
    let mut added = 0;
    for _ in 0..5 {
        let started = Instant::now();
        let humps = words(&label);
        let letters = ascii(&label);
        let split = Instant::now();
        let mut pooled = joins(&humps);
        pooled.extend(joins(&letters));
        let joined = Instant::now();
        let mut once: HashSet<&str> = HashSet::new();
        let kept: Vec<&str> = pooled
            .iter()
            .map(|s| s.as_str())
            .filter(|s| once.insert(s))
            .collect();
        let uniqued = Instant::now();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut fresh = 0;
        for token in &pooled {
            if seen.insert(token.as_str()) {
                fresh += 1;
            }
        }
        let done = Instant::now();
        split_ms.push(split.duration_since(started).as_millis());
        joins_ms.push(joined.duration_since(split).as_millis());
        unique_ms.push(uniqued.duration_since(joined).as_millis());
        set_ms.push(done.duration_since(uniqued).as_millis());
        total_ms.push(done.duration_since(started).as_millis());
        pooled_count = pooled.len();
        distinct = kept.len();
        added = fresh;
    }
    println!("bytes={}", label.len());
    println!("pooled={pooled_count}");
    println!("distinct={distinct}");
    println!("added={added}");
    println!("split_ms={}", median(&mut split_ms));
    println!("joins_ms={}", median(&mut joins_ms));
    println!("unique_ms={}", median(&mut unique_ms));
    println!("set_ms={}", median(&mut set_ms));
    println!("total_ms={}", median(&mut total_ms));
}
