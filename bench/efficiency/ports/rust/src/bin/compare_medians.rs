// bench/efficiency/compare_medians.lsc in Rust: read bench/efficiency's
// compare records, parse each with serde_json into a Value (lsc/json's Doc
// is untyped too), walk every program, variant and run, and sort the keys
// and take the median wall time and self-timed row of each in microseconds,
// the lines it prints. Thirty rounds, each phase timed in each; the rows are
// each phase's total over them.
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

fn median_i64(xs: &[i64]) -> i64 {
    let mut sorted = xs.to_vec();
    sorted.sort();
    sorted[sorted.len() / 2]
}

fn micros(ms: f64) -> i64 {
    (ms * 1000.0).round() as i64
}

fn items(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).expect("a string field")
}

fn float(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).expect("a number field")
}

// Every run of every variant of every program in one record, into `walls`
// (by `program/variant`) and `rows` (by `program/variant/row`); gives the
// runs and how many matched.
fn walk(
    doc: &Value,
    walls: &mut HashMap<String, Vec<i64>>,
    rows: &mut HashMap<String, Vec<i64>>,
) -> (usize, usize) {
    let mut runs = 0;
    let mut matched = 0;
    for p in items(doc.get("programs")) {
        let name = string(p, "name");
        for v in items(p.get("variants")) {
            let key = format!("{name}/{}", string(v, "id"));
            for r in items(v.get("runs")) {
                runs += 1;
                if r.get("matched").and_then(Value::as_bool).unwrap_or(false) {
                    matched += 1;
                }
                walls.entry(key.clone()).or_default().push(micros(float(r, "wall_ms")));
                for row in items(r.get("rows")) {
                    rows.entry(format!("{key}/{}", string(row, "name")))
                        .or_default()
                        .push(micros(float(row, "ms")));
                }
            }
        }
    }
    (runs, matched)
}

// The printed line of each key, sorted, with its median.
fn median_lines(by_key: &HashMap<String, Vec<i64>>) -> Vec<String> {
    let mut keys: Vec<&String> = by_key.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let values = &by_key[key];
            format!("  {key} n={} median_us={}", values.len(), median_i64(values))
        })
        .collect()
}

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    assert!(!paths.is_empty(), "expected compare records");
    let mut parse = Duration::ZERO;
    let mut walking = Duration::ZERO;
    let mut summing = Duration::ZERO;
    let mut wall_lines: Vec<String> = Vec::new();
    let mut row_lines: Vec<String> = Vec::new();
    let mut bytes = 0;
    let mut runs = 0;
    let mut matched = 0;
    let mut walls: HashMap<String, Vec<i64>> = HashMap::new();
    let mut rows: HashMap<String, Vec<i64>> = HashMap::new();
    for _ in 0..30 {
        let started = Instant::now();
        let mut docs: Vec<Value> = Vec::new();
        let mut size = 0;
        for path in &paths {
            let text = std::fs::read_to_string(path).expect("a readable record");
            size += text.len();
            docs.push(serde_json::from_str(&text).expect("valid JSON"));
        }
        let parsed = Instant::now();
        let mut w = HashMap::new();
        let mut r = HashMap::new();
        let mut n = 0;
        let mut m = 0;
        for doc in &docs {
            let (got_runs, got_matched) = walk(doc, &mut w, &mut r);
            n += got_runs;
            m += got_matched;
        }
        let walked = Instant::now();
        wall_lines = median_lines(&w);
        row_lines = median_lines(&r);
        let done = Instant::now();
        parse += parsed.duration_since(started);
        walking += walked.duration_since(parsed);
        summing += done.duration_since(walked);
        bytes = size;
        runs = n;
        matched = m;
        walls = w;
        rows = r;
    }
    println!("records={}", paths.len());
    println!("bytes={bytes}");
    println!("runs={runs}");
    println!("matched={matched}");
    println!("variants={}", walls.len());
    for line in &wall_lines {
        println!("{line}");
    }
    println!("rows={}", rows.len());
    for line in &row_lines {
        println!("{line}");
    }
    println!("parse_ms={}", parse.as_millis());
    println!("walk_ms={}", walking.as_millis());
    println!("medians_ms={}", summing.as_millis());
    println!("total_ms={}", (parse + walking + summing).as_millis());
}
