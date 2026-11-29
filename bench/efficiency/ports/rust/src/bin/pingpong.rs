// 100,000 round trips between two OS threads over two channels of capacity 1
// (bench/efficiency/pingpong.lsc). pingpong_tokio.rs is the async version.
use std::sync::mpsc::sync_channel;

fn main() {
    let (request_tx, request_rx) = sync_channel::<i64>(1);
    let (reply_tx, reply_rx) = sync_channel::<i64>(1);
    let worker = std::thread::spawn(move || {
        while let Ok(n) = request_rx.recv() {
            if reply_tx.send(n).is_err() {
                return;
            }
        }
    });
    let mut i = 0;
    while i < 100_000 {
        request_tx.send(i).unwrap();
        reply_rx.recv().unwrap();
        i += 1;
    }
    drop(request_tx);
    worker.join().unwrap();
    println!("{i}");
}
