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
    Environment = 0,
    Opening = 1,
    Shop = 2,
    Investment = 3,
    Supply = 4,
    Encounter = 5,
    Spotlight = 6,
    Settlement = 7,
    Battle = 8,
    Opponents = 9,
    /// 投资「爆晶矿」掉落的品质与内容，按每次正式签发重置。
    KillLoot = 10,
}

#[derive(Clone)]
pub(super) struct Streams([ChaCha8Rng; 11]);

impl Streams {
    pub fn new(seed: u64) -> Self {
        let base = ChaCha8Rng::seed_from_u64(seed);
        Self(std::array::from_fn(|index| {
            let mut rng = base.clone();
            rng.set_stream(index as u64);
            rng
        }))
    }

    pub fn begin(&self, stream: Stream, #[cfg(feature = "diagnostics")] trace: bool) -> Draws {
        Draws {
            rng: self.0[stream as usize].clone(),
            stream,
            #[cfg(feature = "diagnostics")]
            values: trace.then(Vec::new),
        }
    }

    pub fn commit(&mut self, draws: Draws) {
        self.0[draws.stream as usize] = draws.rng;
    }
}

pub(super) struct Draws {
    rng: ChaCha8Rng,
    stream: Stream,
    #[cfg(feature = "diagnostics")]
    pub values: Option<Vec<super::diagnostics::Draw>>,
}

impl Draws {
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

    pub fn battle_seed(&mut self) -> u64 {
        let seed = self.rng.next_u64();
        #[cfg(feature = "diagnostics")]
        if let Some(values) = &mut self.values {
            values.push(super::diagnostics::Draw::BattleSeed(seed));
        }
        seed
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    pub fn distinct<T: Copy, const N: usize>(&mut self, items: &[T]) -> [T; N] {
        crate::sampling::distinct_indices(items.len(), |n| self.below(n)).map(|i| items[i])
    }
}

#[test]
fn kill_rewards_use_the_attempt_seed_independently_of_settlement() {
    let next = |seed| Draws::attempt(seed, Stream::KillLoot).below(1 << 24);
    assert_eq!(next(35), next(35));
    assert_ne!(next(35), next(36));
    assert_ne!(
        next(35),
        Draws::attempt(35, Stream::Settlement).below(1 << 24)
    );
}
