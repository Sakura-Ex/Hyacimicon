//! 独立的操作随机流。一次操作借用一个副本，成功后才推进该流。
use rand_chacha::{
    ChaCha8Rng,
    rand_core::{RngCore, SeedableRng},
};

/// 流编号是回放格式的一部分。按触发操作归类，包括该操作产生的连锁奖励。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[repr(usize)]
pub enum Stream {
    /// 首屏环境候选及全盘刷新。
    Environment = 0,
    /// 确认环境时的阵容、初始资源和首轮发牌。
    Opening = 1,
    /// 普通与特殊商店交易、手刷及备战计时引起的抽取。
    Shop = 2,
    /// 生成投资候选或单格重抽。
    Investment = 3,
    /// 生成或整组重抽补给候选。
    Supply = 4,
    /// 生成或刷新遭遇难度组合。
    Encounter = 5,
    /// 光环候选的生成、刷新与确认。
    Spotlight = 6,
    /// 节点结算、道具、阵容及相关连锁奖励。
    Settlement = 7,
    /// 开战、选择遭遇或暂离重入时的战斗种子。直接重开复用原种子。
    Battle = 8,
    /// 整局敌方计划、伙伴与幻月路线的预抽。
    Opponents = 9,
    /// 待揭晓战利品的抽取。投资「爆晶矿」用同一流编号配合战斗种子重建独立序列。
    KillLoot = 10,
}

#[derive(Clone)]
pub(super) struct Streams([ChaCha8Rng; 11]);

impl Streams {
    /// 从同一种子按 [`Stream`] 的固定编号建立独立序列，保证同一版本可重放。
    pub fn new(seed: u64) -> Self {
        let base = ChaCha8Rng::seed_from_u64(seed);
        Self(std::array::from_fn(|index| {
            let mut rng = base.clone();
            rng.set_stream(index as u64);
            rng
        }))
    }

    /// 取一份流的副本供本次操作抽取。失败时丢弃副本即可保留原位置。
    pub fn begin(&self, stream: Stream, #[cfg(feature = "diagnostics")] trace: bool) -> Draws {
        Draws {
            rng: self.0[stream as usize].clone(),
            stream,
            #[cfg(feature = "diagnostics")]
            values: trace.then(Vec::new),
        }
    }

    /// 操作及回放校验均成功后，用副本的新位置替换对应的流。
    pub fn commit(&mut self, draws: Draws) {
        self.0[draws.stream as usize] = draws.rng;
    }
}

pub(super) struct Draws {
    rng: ChaCha8Rng,
    stream: Stream,
    #[cfg(feature = "diagnostics")]
    values: Option<Vec<super::diagnostics::Draw>>,
}

impl Draws {
    /// 创建记录或核验回放时，每条流的抽取记录随事件取走一次。
    #[cfg(feature = "diagnostics")]
    pub(super) fn take_trace(&mut self) -> Vec<super::diagnostics::Draw> {
        self.values.take().expect("已为当前操作启用抽取记录")
    }

    /// 当前战斗的独立抽取，预览、直接重开与分叉不会消费整局操作流。
    pub(super) fn attempt(seed: u64, stream: Stream) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(stream as u64);
        Self {
            rng,
            stream,
            #[cfg(feature = "diagnostics")]
            values: None,
        }
    }
    /// 预定敌人的掉落按原始模板和遭遇难度分流。高位区分整局的操作流。
    pub(super) fn fixed_loot(
        seed: u64,
        template: crate::route::NodeId,
        encounter: Option<u8>,
    ) -> Self {
        let lane = (1u64 << 63)
            | (u64::from(template.0) << 16)
            | (u64::from(template.1) << 8)
            | u64::from(encounter.unwrap_or(0));
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(lane);
        Self {
            rng,
            stream: Stream::Settlement,
            #[cfg(feature = "diagnostics")]
            values: None,
        }
    }

    /// 拒绝不能均分的区间，保留零到 upper 的半开区间。
    pub fn below(&mut self, upper: usize) -> usize {
        let value = crate::sampling::below(&mut self.rng, upper);
        #[cfg(feature = "diagnostics")]
        if let Some(values) = &mut self.values {
            values.push(super::diagnostics::Draw::Below { upper, value });
        }
        value
    }

    /// 为首次开战或暂离重进抽取战斗种子，同时按诊断设置记录实际值。
    pub fn battle_seed(&mut self) -> u64 {
        let seed = self.rng.next_u64();
        #[cfg(feature = "diagnostics")]
        if let Some(values) = &mut self.values {
            values.push(super::diagnostics::Draw::BattleSeed(seed));
        }
        seed
    }

    /// 从非空候选中等概率抽一项。调用前先验证池中至少有一项。
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// 按下标无放回抽取 `N` 项。候选数须至少为 `N`，不同下标可以存放相同的值。
    pub fn distinct<T: Copy, const N: usize>(&mut self, items: &[T]) -> [T; N] {
        crate::sampling::distinct_indices(items.len(), |n| self.below(n)).map(|i| items[i])
    }
}

#[cfg(test)]
mod tests;
