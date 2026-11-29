// bench/efficiency/read_at.lsc in Rust as Rust is written: `read_at`
// (pread) of 4,096-byte pages of a cached 4 MiB file, 200,000 a round,
// each a page 7 on from the last, then 200,000 reads of its first 100
// bytes; the rows are the median ns a call over 5 rounds.
use std::os::unix::fs::FileExt;
use std::time::Instant;

fn median(xs: &mut [u128]) -> u128 {
    xs.sort();
    xs[xs.len() / 2]
}

fn main() {
    let dir = std::env::temp_dir().join(format!("read-at-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("make the folder");
    let path = dir.join("pages.db");
    let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).expect("open");
    let page: Vec<u8> = (0..4096u32).map(|k| (k % 251) as u8).collect();
    for p in 0..1024u64 {
        file.write_all_at(&page, p * 4096).expect("write");
    }
    let calls: u128 = 200_000;
    let (mut page_ns, mut header_ns) = (Vec::new(), Vec::new());
    let mut bytes = 0u128;
    let mut buf = vec![0u8; 4096];
    for _ in 0..5 {
        bytes = 0;
        let started = Instant::now();
        let mut at = 0u64;
        for _ in 0..calls {
            bytes += file.read_at(&mut buf, at * 4096).expect("read") as u128;
            at = (at + 7) % 1024;
        }
        let paged = Instant::now();
        for _ in 0..calls {
            bytes += file.read_at(&mut buf[..100], 0).expect("read") as u128;
        }
        let ended = Instant::now();
        page_ns.push((paged - started).as_nanos() / calls);
        header_ns.push((ended - paged).as_nanos() / calls);
    }
    drop(file);
    std::fs::remove_dir_all(&dir).expect("remove the folder");
    assert_eq!(bytes, calls * 4196);
    println!("bytes={bytes}");
    println!("page_ns={}", median(&mut page_ns));
    println!("header_ns={}", median(&mut header_ns));
}
