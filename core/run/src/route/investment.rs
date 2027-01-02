//! 投资策略静态注册、可见候选选择和本局事件监听。
mod generated_investment;
mod gold;
mod prismatic;
mod selection;
mod shared;
mod silver;
#[cfg(test)]
mod tests;

pub(crate) use generated_investment::GOLD_TRASH_COINS;

use super::{InvestmentQuality, RouteChange, RouteProgress, RouteStage};
use crate::RunState;
use generated_investment::CATALOG;

/// 静态目录按 S2 配置顺序排列，每项直接引用对应的效果。
pub(super) struct InvestmentRegistration {
    pub id: u32,
    pub quality: InvestmentQuality,
    pub planes: u8,
    pub effects: &'static [crate::effect::Effect],
}

impl InvestmentRegistration {
    /// 生成目录按游戏编号登记品质、可选位面和效果。`planes` 的低三位依次代表三个位面，零表示全部可选。
    pub const fn new(
        id: u32,
        quality: InvestmentQuality,
        planes: u8,
        effects: &'static [crate::effect::Effect],
    ) -> Self {
        Self {
            id,
            quality,
            planes,
            effects,
        }
    }
}

/// S2 投资策略在静态目录中的下标。
///
/// ```
/// use run_core::route::InvestmentId;
/// let id = InvestmentId::from_id(100101).ok_or("unknown")?;
/// assert_eq!(id.id(), 100101);
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InvestmentId(u16);
impl InvestmentId {
    /// 从游戏编号解析，在外部输入处调用一次。
    pub fn from_id(id: u32) -> Option<Self> {
        CATALOG
            .iter()
            .position(|row| row.id == id)
            .map(|i| Self(i as u16))
    }
    fn definition(self) -> &'static InvestmentRegistration {
        &CATALOG[usize::from(self.0)]
    }
    /// 游戏编号。
    pub fn id(self) -> u32 {
        self.definition().id
    }
    /// 候选品质。
    pub fn quality(self) -> InvestmentQuality {
        self.definition().quality
    }
    /// 是否满足配置表中的位面限制。
    pub fn available_in(self, plane: u8) -> bool {
        let mask = self.definition().planes;
        (1..=3).contains(&plane) && (mask == 0 || mask & (1 << (plane - 1)) != 0)
    }
}

impl RunState {
    /// 按 S2 配置顺序列出本局可抽取的投资。检查位面、品质、已持有项及领取所需的资源。
    /// 没有佩佩时排除需要复制佩佩的投资。此查询不消耗随机数。
    pub fn investment_candidates(
        &self,
        plane: u8,
        quality: InvestmentQuality,
    ) -> impl Iterator<Item = InvestmentId> + Clone + '_ {
        CATALOG.iter().enumerate().filter_map(move |(index, row)| {
            let id = InvestmentId(index as u16);
            (row.quality == quality
                && id.available_in(plane)
                && !self.investments.contains(&id)
                && self.validate_effects(row.effects).is_ok())
            .then_some(id)
        })
    }

    /// 按取得顺序查看本局已选择的投资策略。
    pub fn investments(&self) -> &[InvestmentId] {
        &self.investments
    }
}
