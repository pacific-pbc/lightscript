// 100,000 round trips between two tokio tasks over two channels of
// capacity 1 (bench/efficiency/pingpong.lsc).
// On tokio's current_thread runtime: every task on the main thread, as
// a program whose tasks only hand values to each other is usually run.
use tokio::sync::mpsc::channel;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (request_tx, mut request_rx) = channel::<i64>(1);
    let (reply_tx, mut reply_rx) = channel::<i64>(1);
    let worker = tokio::spawn(async move {
        while let Some(n) = request_rx.recv().await {
            if reply_tx.send(n).await.is_err() {
                return;
            }
        }
    });
    let mut i = 0;
    while i < 100_000 {
        request_tx.send(i).await.unwrap();
        reply_rx.recv().await.unwrap();
        i += 1;
    }
    drop(request_tx);
    worker.await.unwrap();
    println!("{i}");
}
