// 300,000 values from three producer tokio tasks, each taken by
// tokio::select! over three receive arms (bench/efficiency/select_fanin.lsc).
// std::sync::mpsc cannot select and the crate has no crossbeam, so there is
// no std-thread version.
// On tokio's current_thread runtime: every task on the main thread.
use tokio::sync::mpsc::{Sender, channel};

// Returns the sender so that the channel stays open until main has taken
// every value: a dropped sender closes its channel, and a closed arm of
// select! completes at once with None.
async fn produce(ch: Sender<i64>, count: i64) -> Sender<i64> {
    let mut i = 0;
    while i < count {
        ch.send(i).await.unwrap();
        i += 1;
    }
    ch
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (a_tx, mut a) = channel::<i64>(16);
    let (b_tx, mut b) = channel::<i64>(16);
    let (c_tx, mut c) = channel::<i64>(16);
    let pa = tokio::spawn(produce(a_tx, 100_000));
    let pb = tokio::spawn(produce(b_tx, 100_000));
    let pc = tokio::spawn(produce(c_tx, 100_000));
    let mut sum: i64 = 0;
    let mut n = 0;
    while n < 300_000 {
        tokio::select! {
            v = a.recv() => sum = sum.saturating_add(v.unwrap_or(0)),
            v = b.recv() => sum = sum.saturating_add(v.unwrap_or(0)),
            v = c.recv() => sum = sum.saturating_add(v.unwrap_or(0)),
        }
        n += 1;
    }
    let _keep = (pa.await.unwrap(), pb.await.unwrap(), pc.await.unwrap());
    println!("{sum}");
}
