//! 数值的读取时机由使用它的效果决定。同一输入可以实时读取，也可以在指定步骤固定。
//!
//! 每次施加、每段削韧或每批写入各自创建绑定。用 [`ValueBinding::capture`] 通知
//! 已到达的步骤，用 [`ValueBinding::read`] 读取。两者相邻时用 [`ValueBinding::read_at`]。
//! 求值器由调用方传入，保留该次执行的来源、目标、属性依赖链和随机源。
//! 长期保存的状态可以直接取走求值结果，继续使用各自的紧凑快照。

use super::expression::Expression;

/// 一次效果内部的取值步骤。步骤由现有执行路径驱动，顺序由各效果的规则决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CapturePoint {
    /// 选出第一位接收者后、写入变量前。
    VariableWrite,
    /// 施加状态前，同批接收者共用来源面板。
    ModifierApplication,
    /// 每个目标首次安装持续伤害，独立实例各自捕获。
    DotFirstInstall,
    /// 安装或刷新持续伤害，在免疫与命中判定通过后。
    DotInstall,
    /// 忆灵入场，在共享状态和入场回调前。
    Summon,
    /// 当前目标的削韧段开始，早于击破和伤害回调。
    ToughnessSegment,
}

/// 绑定持有输入或已捕获的结果。嵌套效果持有自己的绑定，返回时外层继续使用原值。
///
/// 输入通常是借用的表达式，也可以是读取面板需要的单位与参数。
/// 结果默认为单个数值，多个同一时点的读数可以一起保存为专用快照。
#[derive(Clone)]
pub(crate) enum ValueBinding<I, V = f64> {
    /// 声明中的固定值或一次成功捕获的结果。
    Fixed(V),
    /// 每次读取都在当前上下文中求值。
    Live(I),
    /// 等待指定步骤，在该步骤第一次成功求值后转为固定值。
    Snapshot(CapturePoint, I),
}

impl<I: Copy, V: Copy> ValueBinding<I, V> {
    /// 返回这一步刚捕获的结果。已固定、实时或时点不符时返回 `None`，不调用求值器。
    /// 失败保留原绑定，求值器已执行的操作由调用方管理。
    pub(crate) fn capture(
        &mut self,
        point: CapturePoint,
        evaluate: impl FnOnce(I) -> Result<V, String>,
    ) -> Result<Option<V>, String> {
        let Self::Snapshot(at, input) = *self else {
            return Ok(None);
        };
        if at != point {
            return Ok(None);
        }
        let value = evaluate(input)?;
        *self = Self::Fixed(value);
        Ok(Some(value))
    }

    /// 提前读取快照会报告缺少的步骤。固定值和未就绪的快照都跳过求值器。
    pub(crate) fn read(&self, evaluate: impl FnOnce(I) -> Result<V, String>) -> Result<V, String> {
        match *self {
            Self::Fixed(value) => Ok(value),
            Self::Live(input) => evaluate(input),
            Self::Snapshot(point, _) => Err(format!("value not captured at {point:?}")),
        }
    }

    /// 到达步骤后立即取值。每次调用至多求值一次，重复到达时沿用固定值。
    pub(crate) fn read_at(
        &mut self,
        point: CapturePoint,
        mut evaluate: impl FnMut(I) -> Result<V, String>,
    ) -> Result<V, String> {
        self.capture(point, &mut evaluate)?;
        self.read(evaluate)
    }
}

impl<'a> ValueBinding<&'a Expression> {
    /// 有限常量直接取值。非法常量留给表达式在实际读取时报告，空选区仍然跳过。
    pub(crate) fn live(input: &'a Expression) -> Self {
        match *input {
            Expression::Constant { value } if value.is_finite() => Self::Fixed(value),
            _ => Self::Live(input),
        }
    }

    /// 一批变量写入共用首次读取的事件参数，其余动态输入逐个接收者求值。
    pub(crate) fn assignment(input: &'a Expression) -> Self {
        match input {
            Expression::Event { .. } => Self::Snapshot(CapturePoint::VariableWrite, input),
            _ => Self::live(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CapturePoint::*, ValueBinding};
    use crate::expression::Expression;

    #[test]
    fn one_formula_can_be_live_or_frozen_at_different_points() -> Result<(), String> {
        let key = crate::variables::ValueKey::from("amount");
        let missing = format!("unresolved dynamic key {key}");
        let input = Expression::Variable { key };
        let live = ValueBinding::live(&input);
        let mut early = ValueBinding::Snapshot(ModifierApplication, &input);
        let mut late = ValueBinding::Snapshot(DotFirstInstall, &input);
        let lookup = |amount| move |expr: &Expression| expr.evaluate(&|_| amount);

        assert_eq!(
            early.capture(ModifierApplication, lookup(Some(0.)))?,
            Some(0.)
        );
        assert_eq!(late.capture(ModifierApplication, lookup(None))?, None);
        assert_eq!(
            late.read(lookup(Some(4.))).unwrap_err(),
            "value not captured at DotFirstInstall"
        );
        assert_eq!(
            late.capture(DotFirstInstall, lookup(None)).unwrap_err(),
            missing
        );
        late.capture(DotFirstInstall, lookup(Some(7.)))?;
        assert_eq!(early.capture(ModifierApplication, lookup(None))?, None);
        assert_eq!(early.read(lookup(None))?, 0.);
        assert_eq!(late.read(lookup(None))?, 7.);
        assert_eq!(live.read(lookup(Some(11.)))?, 11.);
        assert_eq!(live.read(lookup(None)).unwrap_err(), missing);
        Ok(())
    }

    #[test]
    fn invalid_constant_is_reported_on_first_read() {
        let expr = Expression::Constant { value: f64::NAN };
        let mut binding = ValueBinding::assignment(&expr);
        let result = binding.read_at(VariableWrite, |v| v.evaluate(&|_| None));
        assert_eq!(result.unwrap_err(), "nonfinite dynamic expression result");
    }
}
