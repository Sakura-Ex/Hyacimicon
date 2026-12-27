//! 共享只读布阵，各线程独立推进并累计整数计数，最后统一计算胜负频率。
use super::{prepare, run_batch, validate_trials, BatchRequest, BatchResult, Scenario};
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    thread,
};

/// 在多个线程上评估同一个场景。短批次可直接用 [`run_batch`]。
///
/// `workers` 是包含调用线程在内的并行上限。实际线程数还受请求场数和
/// [`thread::available_parallelism`] 限制。只有一个线程可用时沿用串行入口。
/// 每场按主种子和从零开始的场次编号取独立种子。正常完成的汇总和逐场记录
/// 与串行相同，诊断记录按场次排序。
///
/// 线程会并发调用 `cancel`。观察到取消后停止发放新场次，已领取的场次在
/// 引擎边界检查取消。取消时已启动的场次构成连续前缀，具体数量随调度而变。
/// 已完成的样本正常计入频率，未完成和未启动的场次均从分母中排除。
///
/// # 错误
///
/// 线程上限为零或场数越界时先报错。创建线程失败、场景无效或战斗执行失败时
/// 返回错误，丢弃局部统计。多场同时失败时报告已启动场次中编号最小的错误。
#[cfg_attr(
    feature = "diagnostics",
    doc = r#"
# 示例

```
use battle_core::{batch::{run_batch, run_batch_parallel, BatchRequest}, diagnostics::ScenarioFile};
# let scene = ScenarioFile::from_slice(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/duel.json")))?.battle;
let request = BatchRequest { trials: 16, seed: 42 };
let result = run_batch_parallel(&scene, &request, 4, &|| false)?;
let reference = run_batch(&scene, &request, &mut || false)?;
assert_eq!(result.started, 16);
assert_eq!(result.win_rate, reference.win_rate);
assert!(result.ledger.iter().enumerate().all(|(i, t)| t.index as usize == i));
# Ok::<(), String>(())
```
"#
)]
pub fn run_batch_parallel(
    input: &Scenario,
    request: &BatchRequest,
    workers: usize,
    cancel: &(impl Fn() -> bool + Sync),
) -> Result<BatchResult, String> {
    validate_trials(request)?;
    if workers == 0 {
        return Err("workers must be positive".into());
    }
    let workers = workers
        .min(request.trials as usize)
        .min(thread::available_parallelism().map_or(1, |n| n.get()));
    if workers == 1 {
        return run_batch(input, request, &mut || cancel());
    }
    let mut output = BatchResult::empty(request);
    if cancel() {
        output.cancellation_requested = true;
        return output.finish();
    }
    let prepared = prepare(input, request.seed)?;
    // 领取和停止都只修改 next。将它放到末尾后，再领取时只能拿到越界编号。
    // 原子量只传递数值，布阵由作用域借用，汇总在 join 后读取。
    let next = AtomicU32::new(0);
    let cancelled = AtomicBool::new(false);
    let stop = || next.store(request.trials, Relaxed);
    let poll = || {
        if cancelled.load(Relaxed) {
            return true;
        }
        if cancel() {
            stop();
            cancelled.store(true, Relaxed);
            return true;
        }
        false
    };

    let work = || {
        let mut local = BatchResult::empty(request);
        let mut check_cancel = poll;
        while next.load(Relaxed) < request.trials && !check_cancel() {
            let index = next.fetch_add(1, Relaxed);
            if index >= request.trials {
                break;
            }
            // 已领的任务即使遇到取消也要登记。错误停止派发，保留低编号场次的结果。
            if let Err(error) = local.run_trial(&prepared, index, &mut check_cancel) {
                stop();
                return Err((index, error));
            }
            if local.cancellation_requested {
                stop();
                cancelled.store(true, Relaxed);
                break;
            }
        }
        Ok(local)
    };

    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers - 1);
        for _ in 1..workers {
            if next.load(Relaxed) >= request.trials {
                break;
            }
            let worker = thread::Builder::new()
                .spawn_scoped(scope, work)
                .map_err(|error| {
                    stop();
                    format!("cannot spawn battle worker: {error}")
                })?;
            handles.push(worker);
        }
        let mut first_error = None;
        let mut merge = |result| match result {
            Ok(local) => output.merge(local),
            Err((index, error)) => {
                if first_error.as_ref().is_none_or(|(i, _)| index < *i) {
                    first_error = Some((index, error));
                }
            }
        };
        merge(work());
        for handle in handles {
            merge(handle.join().map_err(|_| "battle worker panicked")?);
        }
        if let Some((_, error)) = first_error {
            return Err(error);
        }
        output.cancellation_requested = cancelled.load(Relaxed);
        #[cfg(feature = "diagnostics")]
        output.ledger.sort_unstable_by_key(|trial| trial.index);
        output.finish()
    })
}

impl BatchResult {
    fn merge(&mut self, local: Self) {
        self.started += local.started;
        self.wins += local.wins;
        self.losses += local.losses;
        self.draws += local.draws;
        self.incomplete += local.incomplete;
        self.cancelled += local.cancelled;
        #[cfg(feature = "diagnostics")]
        self.ledger.extend(local.ledger);
    }
}
