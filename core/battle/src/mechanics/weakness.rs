//! 用 [`crate::model::Condition::HasWeakness`] 检查实时弱点，用 [`WeaknessState`] 读取观测。
//! 弱点与元素抗性分别维护。
use crate::{elements::Element, model::Target};
use std::collections::BTreeSet;

/// 条件检查的弱点范围。调用方显式选择，锁韧不改变查询结果。
///
/// 按 4.8.0 配置中的嵌套判断，模拟时用 [`Self::Effective`] 检查全部有效弱点，
/// 再用 [`Self::Natural`] 区分天然弱点与后天获得的弱点。例如，判断目标是否仅靠附加
/// 效果获得冰弱点时，用 [`crate::model::Condition::All`] 组合有效冰弱点与天然冰弱点的
/// 取反结果。未公开弱点的筛选规则待核。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum WeaknessSource {
    /// 入场时绑定的天然弱点表，含召唤物继承的表。空表表示没有天然弱点，缺表报错。
    Natural,
    /// 天然弱点、实时植入、形态附加及全属性覆盖。全属性覆盖时可省略天然弱点表。
    /// 隐藏弱点在匹配元素的命中计算期间及公开后生效，查询本身保持其可见性。
    Effective,
}

/// 弱点判断使用的元素，求值时无需随机抽取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum WeaknessElement {
    /// 按指定元素判断。
    Fixed(Element),
    /// 读取指定单位的战斗属性，沿用忆灵的身份继承规则。缺少绑定或战斗身份时报错。
    Unit(Target),
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 自然弱点、活动状态附加弱点及其并集。
pub struct WeaknessState {
    /// 输入提供的自然弱点集合。
    pub natural: BTreeSet<Element>,
    /// 当前活动状态贡献的附加弱点。
    pub attached: BTreeSet<Element>,
    /// 自然与附加弱点的去重并集。
    pub all: BTreeSet<Element>,
}

impl WeaknessState {
    /// 分别去重自然与附加弱点，并计算二者并集。
    pub fn compose(natural: &[Element], attached: impl IntoIterator<Item = Element>) -> Self {
        // 元素种类少，直接插入有序集合，省去批量收集时用于排序的临时列表。
        let mut state = Self {
            natural: BTreeSet::new(),
            attached: BTreeSet::new(),
            all: BTreeSet::new(),
        };
        state.natural.extend(natural.iter().copied());
        state.attached.extend(attached);
        state
            .all
            .extend(state.natural.union(&state.attached).copied());
        state
    }
}
