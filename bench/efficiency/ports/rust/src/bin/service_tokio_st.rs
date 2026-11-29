// 100,000 calls on a counter held by one tokio task, each request carrying
// a oneshot reply (bench/efficiency/service.lsc): the usual tokio actor.
// On tokio's current_thread runtime: every task on the main thread, as
// a program whose tasks only hand values to each other is usually run.
use tokio::sync::{mpsc, oneshot};

struct Add {
    n: i64,
    reply: oneshot::Sender<i64>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (tx, mut rx) = mpsc::channel::<Add>(1);
    let worker = tokio::spawn(async move {
        let mut count: i64 = 0;
        while let Some(request) = rx.recv().await {
            count = count.saturating_add(request.n);
            let _ = request.reply.send(count);
        }
    });
    let mut last = 0;
    for _ in 0..100_000 {
        let (reply_tx, reply_rx) = oneshot::channel();
        tx.send(Add { n: 1, reply: reply_tx }).await.unwrap();
        last = reply_rx.await.unwrap();
    }
    drop(tx);
    worker.await.unwrap();
    println!("{last}");
}
