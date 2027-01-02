//! 在装配动作时，用 [`parallel`] 合并多条等待时间已知的脚本轨道。
//!
//! [`Step::Run`] 可以携带已绑定的 [`super::Effect`] 或附带来源位置的操作。
//! 依赖战斗状态的等待需要在运行时求值，装配时应保留这类依赖，避免猜测秒数。

/// 脚本轨道上的一步。每条轨道都从零秒开始计时。
#[derive(Debug)]
pub enum Step<T> {
    /// 将操作安排在本轨当前时刻。
    Run(T),
    /// 等到从脚本开始算起的指定秒数。已到达或已越过该时刻时，保持当前时刻。
    WaitUntil(f64),
    /// 从本轨当前时刻起再等待指定秒数。
    Wait(f64),
}

/// 按执行时刻合并各轨操作，保留同一轨道内的步骤顺序。
///
/// 各轨保留累计秒数，操作排序时将时刻舍入到最近的纳秒。同一纳秒内先登记的轨道优先。
/// 等待只用于排序，不推进战斗行动值（AV），也不消耗随机数。返回的操作按顺序交给调用方执行。
///
/// # 错误
///
/// 等待秒数为负数、非有限值或累计时刻溢出时，返回包含轨道和步骤下标的错误。
/// 两个下标都从零开始。修正输入后可重新装配。
///
/// # 示例
///
/// 第二条轨道先清除持续伤害，第一条轨道随后恢复能量。
///
/// ```
/// use battle_core::model::{Action, Effect, Target};
/// use battle_core::model::script::{parallel, Step::{Run, Wait, WaitUntil}};
///
/// let target = Target::SelfUnit;
/// let effects = parallel([
///     vec![WaitUntil(0.5), Run(Effect::Energy { amount: 10., target })],
///     vec![Wait(0.25), Run(Effect::RemoveDots { target })],
/// ])?;
/// let action = Action::insert_effects("recover", effects);
/// assert!(matches!(action.effects.as_slice(), [
///     Effect::RemoveDots { .. }, Effect::Energy { .. }
/// ]));
/// # Ok::<(), String>(())
/// ```
pub fn parallel<T>(tracks: impl IntoIterator<Item = Vec<Step<T>>>) -> Result<Vec<T>, String> {
    let mut scheduled = Vec::new();
    for (track_index, track) in tracks.into_iter().enumerate() {
        let mut now = 0.0_f64;
        for (step_index, step) in track.into_iter().enumerate() {
            match step {
                Step::Run(operation) => {
                    // 避免 0.1 + 0.2 与 0.3 的表示误差颠倒同刻操作。超出 Duration
                    // 范围的有限值本身间距已大于一纳秒，仍按原秒数排序。
                    let at = std::time::Duration::try_from_secs_f64(now)
                        .map_or(now, |time| time.as_secs_f64());
                    scheduled.push((at, operation));
                }
                Step::WaitUntil(seconds) | Step::Wait(seconds)
                    if !seconds.is_finite() || seconds < 0.0 =>
                {
                    return Err(format!(
                        "track {track_index} step {step_index}: invalid wait in seconds {seconds}"
                    ));
                }
                Step::WaitUntil(at) if at <= now => continue,
                Step::WaitUntil(at) => now = at,
                Step::Wait(seconds) => {
                    now += seconds;
                    if !now.is_finite() {
                        return Err(format!(
                            "track {track_index} step {step_index}: time overflow"
                        ));
                    }
                }
            }
        }
    }
    // 按轨道和步骤顺序收集后，稳定排序即可保留同一时刻的登记顺序。
    scheduled.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(scheduled
        .into_iter()
        .map(|(_, operation)| operation)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{parallel, Step::*};

    #[test]
    fn merges_tracks_without_rewinding_or_reordering_ties() {
        let tracks = [
            vec![
                Wait(0.5),
                Run(1),
                WaitUntil(0.25),
                Run(2),
                Wait(0.5),
                Run(5),
            ],
            vec![
                Run(0),
                Wait(0.25),
                WaitUntil(0.5),
                Run(3),
                Wait(0.25),
                Run(4),
            ],
        ];
        assert_eq!(parallel(tracks).unwrap(), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn decimal_waits_tie_without_merging_adjacent_nanoseconds() {
        let tracks = [
            vec![Wait(0.1), Wait(0.2), Run(1), Wait(1e-9), Run(3)],
            vec![WaitUntil(0.299_999_999), Run(0), WaitUntil(0.3), Run(2)],
        ];
        assert_eq!(parallel(tracks).unwrap(), [0, 1, 2, 3]);
    }

    #[test]
    fn zero_waits_preserve_registration_order() {
        let tracks = [
            vec![Run(1)],
            vec![],
            vec![WaitUntil(-0.0), Run(2), Wait(0.0), Run(3)],
        ];
        assert_eq!(parallel(tracks).unwrap(), [1, 2, 3]);
    }

    #[test]
    fn rejects_invalid_waits_even_after_the_last_operation() {
        for seconds in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for wait in [WaitUntil(seconds), Wait(seconds)] {
                let error = parallel([vec![], vec![Run(()), Wait(1.0), wait]]).unwrap_err();
                assert!(error.starts_with("track 1 step 2: invalid wait"), "{error}");
            }
        }
    }

    #[test]
    fn reports_the_step_that_overflows() {
        let track = vec![WaitUntil(f64::MAX), Wait(f64::MAX)];
        assert_eq!(
            parallel::<()>([track]).unwrap_err(),
            "track 0 step 1: time overflow"
        );
    }
}
