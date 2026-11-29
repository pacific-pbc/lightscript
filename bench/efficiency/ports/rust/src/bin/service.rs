// 100,000 calls on a counter held by one OS thread, each request carrying
// its reply channel (bench/efficiency/service.lsc): an actor on std.
// service_tokio.rs is the async version.
use std::sync::mpsc::{SyncSender, channel, sync_channel};

struct Add {
    n: i64,
    reply: SyncSender<i64>,
}

fn main() {
    let (tx, rx) = channel::<Add>();
    let worker = std::thread::spawn(move || {
        let mut count: i64 = 0;
        for request in rx {
            count = count.saturating_add(request.n);
            let _ = request.reply.send(count);
        }
    });
    let (reply_tx, reply_rx) = sync_channel::<i64>(1);
    let mut last = 0;
    for _ in 0..100_000 {
        tx.send(Add { n: 1, reply: reply_tx.clone() }).unwrap();
        last = reply_rx.recv().unwrap();
    }
    drop(tx);
    worker.join().unwrap();
    println!("{last}");
}
