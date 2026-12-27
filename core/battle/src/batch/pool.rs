//! 常驻线程处理独立的战斗槽位，调用方持有会话和补位队列。
use std::{
    cell::Cell,
    panic::{self, AssertUnwindSafe},
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

type Job = Box<dyn FnOnce() + Send>;

thread_local! {
    static IN_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// 跨决策窗口复用的线程池。每轮移入槽位，按原顺序收回更新后的槽位和观测。
/// 多个批次可以并发共享同一个池。借用场景的一次性整场评估可使用 [super::run_batch_parallel]。
///
/// ```
/// use battle_core::batch::BattlePool;
/// let pool = BattlePool::new(2)?;
/// let slots = pool.map_ordered(vec![3, 1, 2], |slot| (slot, slot * 2));
/// assert_eq!(slots, [(3, 6), (1, 2), (2, 4)]);
/// # Ok::<(), String>(())
/// ```
pub struct BattlePool {
    sender: Option<mpsc::Sender<Job>>,
    workers: Vec<JoinHandle<()>>,
}

impl BattlePool {
    /// 零线程或系统无法建立线程时返回错误。单线程模式在调用线程执行。
    pub fn new(threads: usize) -> Result<Self, String> {
        if threads == 0 {
            return Err("threads must be positive".into());
        }
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let mut pool = Self {
            sender: Some(sender),
            workers: Vec::new(),
        };
        if threads > 1 {
            for index in 0..threads {
                let queue = receiver.clone();
                let worker = thread::Builder::new()
                    .name(format!("battle-{index}"))
                    .spawn(move || {
                        IN_WORKER.set(true);
                        loop {
                            // 离开接收锁后再运行任务，避免等待其他槽位。
                            let job = queue.lock().unwrap().recv();
                            let Ok(job) = job else { break };
                            job();
                        }
                    })
                    .map_err(|e| e.to_string())?;
                pool.workers.push(worker);
            }
        }
        Ok(pool)
    }

    /// 每项独立执行一次。短批次和嵌套调用在当前线程执行，避免池内互等。
    /// 并行任务发生 panic 时先等其他任务退出，再在调用线程继续传播。
    pub fn map_ordered<T, R, F>(&self, items: Vec<T>, step: F) -> Vec<R>
    where
        T: Send + 'static,
        R: Send + 'static,
        F: Fn(T) -> R + Send + Sync + 'static,
    {
        let count = items.len();
        if count < 2 || self.workers.is_empty() || IN_WORKER.get() {
            return items.into_iter().map(step).collect();
        }
        let pending = Arc::new(Mutex::new(items.into_iter().enumerate()));
        let step = Arc::new(step);
        let (tx, rx) = mpsc::channel();
        for _ in 0..self.workers.len().min(count) {
            let pending = pending.clone();
            let step = step.clone();
            let tx = tx.clone();
            self.sender
                .as_ref()
                .unwrap()
                .send(Box::new(move || {
                    let result = panic::catch_unwind(AssertUnwindSafe(|| {
                        let mut output = Vec::new();
                        loop {
                            let next = pending.lock().unwrap().next();
                            let Some((i, item)) = next else { break };
                            output.push((i, step(item)));
                        }
                        output
                    }));
                    let _ = tx.send(result);
                }))
                .expect("battle workers stopped");
        }
        drop(tx);
        let mut ordered = Vec::with_capacity(count);
        ordered.resize_with(count, || None);
        let mut failure = None;
        for result in rx {
            match result {
                Ok(rows) => {
                    for (i, row) in rows {
                        ordered[i] = Some(row)
                    }
                }
                Err(payload) => failure = Some(payload),
            }
        }
        if let Some(payload) = failure {
            panic::resume_unwind(payload)
        }
        ordered.into_iter().map(Option::unwrap).collect()
    }
}

impl Drop for BattlePool {
    fn drop(&mut self) {
        self.sender.take();
        for worker in self.workers.drain(..) {
            if worker.thread().id() != thread::current().id() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_windows_reuse_the_same_workers() {
        let pool = BattlePool::new(2).unwrap();
        let window = || {
            let barrier = Arc::new(std::sync::Barrier::new(2));
            pool.map_ordered(vec![(), ()], move |()| {
                barrier.wait();
                thread::current().id()
            })
        };
        let first = window();
        assert_ne!(first[0], first[1]);
        assert!(window().iter().all(|worker| first.contains(worker)));
    }

    #[test]
    fn shared_batches_preserve_order_and_recover_after_panic() {
        assert!(BattlePool::new(0).is_err());
        let pool = Arc::new(BattlePool::new(3).unwrap());
        assert!(pool.map_ordered(Vec::<usize>::new(), |i| i).is_empty());
        thread::scope(|scope| {
            for batch in 0..5 {
                let pool = pool.clone();
                scope.spawn(move || {
                    let nested = pool.clone();
                    let rows = pool.map_ordered((0..80).collect(), move |i| {
                        nested.map_ordered(vec![batch, i], |v| v)
                    });
                    for (i, row) in rows.iter().enumerate() {
                        assert_eq!(row, &[batch, i]);
                    }
                });
            }
        });
        assert!(
            panic::catch_unwind(AssertUnwindSafe(|| pool.map_ordered(vec![0, 1], |i| 1 / i)))
                .is_err()
        );
        assert_eq!(pool.map_ordered(vec![4, 3], |v| v * 2), [8, 6]);
    }
}
