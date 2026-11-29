// bench/efficiency/read_files.lsc in Rust as Rust is written: read_dir of
// the folder, then read_to_string of each file, 20 times a round over
// 1,000 files of about 1 KB in a temporary folder; the row is the median
// of 5 rounds.
use std::time::Instant;

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

fn main() {
    let dir = std::env::temp_dir().join(format!("read-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("make the folder");
    let record = format!("{}\n", "x".repeat(1000));
    for i in 0..1000 {
        std::fs::write(dir.join(format!("r{i}.txt")), &record).expect("write");
    }
    let mut read_ms = Vec::new();
    let mut bytes = 0;
    let mut files = 0;
    for _ in 0..5 {
        let started = Instant::now();
        for _ in 0..20 {
            let names: Vec<_> = std::fs::read_dir(&dir).expect("list").map(|e| e.expect("entry").file_name()).collect();
            files = names.len();
            bytes = 0;
            for name in &names {
                let text = std::fs::read_to_string(dir.join(name)).expect("read");
                bytes += text.len();
            }
        }
        read_ms.push(started.elapsed().as_millis());
    }
    std::fs::remove_dir_all(&dir).expect("remove the folder");
    assert_eq!(files, 1000);
    println!("files={files}");
    println!("bytes={bytes}");
    println!("read_ms={}", median(&mut read_ms));
}
