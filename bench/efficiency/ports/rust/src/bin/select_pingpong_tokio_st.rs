// 100,000 round trips between two tokio tasks over two channels of
// capacity 1, the replier waiting in tokio::select! on two receive arms
// (bench/efficiency/select_pingpong.lsc). std::sync::mpsc cannot select
// and the crate has no crossbeam, so there is no std-thread version.
// On tokio's current_thread runtime: every task on the main thread.
use tokio::sync::mpsc::channel;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (request_tx, mut request_rx) = channel::<i64>(1);
    let (reply_tx, mut reply_rx) = channel::<i64>(1);
    let (stop_tx, mut stop_rx) = channel::<i64>(1);
    let worker = tokio::spawn(async move {
        let mut open = true;
        while open {
            tokio::select! {
                n = request_rx.recv() => match n {
                    Some(n) => {
                        if reply_tx.send(n).await.is_err() {
                            return;
                        }
                    }
                    None => open = false,
                },
                _ = stop_rx.recv() => open = false,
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
    drop(stop_tx);
    println!("{i}");
}
