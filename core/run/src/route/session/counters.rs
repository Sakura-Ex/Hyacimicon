//! 整局持有的角色成长。用实际场格核对能写回累计量的角色和前后台。
use super::{BattleCounters, BattleInput, BattleRoster, FinishNodeError, NodeResult, RunState};
use crate::FRONT_SLOTS;

/// 结算完毕后带入后续战斗的角色数值。同名换卡和临时下场保留累计量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct CharacterGrowth {
    /// 前台波提欧胜利后保留的优势口袋，S2 最高 99 层。
    pub boothill_pocket: u8,
    /// 海瑟音已施放的终结技次数。
    pub hysilens_ultimates: u32,
    /// 前台那刻夏的魔术技巧层数。
    pub anaxa_magic_layers: u32,
    /// 绯英的增伤层数。
    pub evanescia_layers: u32,
    // 用原始位保存有限非负数，分叉和诊断回放保留每次增加的精度。
    march_7th_hunt_bits: u64,
}

impl CharacterGrowth {
    /// 后台巡猎三月七跨场累计的强度增量。
    pub fn march_7th_hunt(self) -> f64 {
        f64::from_bits(self.march_7th_hunt_bits)
    }

    /// 写入含入战前数值的累计强度。拒绝非有限数和负数。
    ///
    /// ```
    /// use run_core::session::CharacterGrowth;
    /// let mut growth = CharacterGrowth::default();
    /// growth.set_march_7th_hunt(12.345).unwrap();
    /// assert_eq!(growth.march_7th_hunt(), 12.345);
    /// assert!(growth.set_march_7th_hunt(f64::NAN).is_err());
    /// ```
    pub fn set_march_7th_hunt(&mut self, total: f64) -> Result<(), FinishNodeError> {
        if !total.is_finite() || total < 0. {
            return Err(FinishNodeError::InvalidOutcome);
        }
        self.march_7th_hunt_bits = (if total == 0. { 0. } else { total }).to_bits();
        Ok(())
    }
}

/// 本场能积累各项战斗数值的角色场格，按原始场格编号保留空位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CounterFields {
    pub feixiao: Option<usize>,
    pub cipher: Option<usize>,
    pub boothill: Option<usize>,
    pub hysilens: Option<usize>,
    pub anaxa: Option<usize>,
    pub evanescia: Option<usize>,
    pub march_7th_hunt: Option<usize>,
}

impl CounterFields {
    fn collect(members: impl Iterator<Item = (usize, u32)>) -> Self {
        let mut slots = Self::default();
        for (field, role) in members {
            let front = field < FRONT_SLOTS;
            let slot = match role {
                122002 if front => &mut slots.feixiao,
                140602 if !front => &mut slots.cipher,
                131502 if front => &mut slots.boothill,
                141002 => &mut slots.hysilens,
                140502 if front => &mut slots.anaxa,
                150502 => &mut slots.evanescia,
                122402 if !front => &mut slots.march_7th_hunt,
                _ => continue,
            };
            *slot = Some(field);
        }
        slots
    }
}

impl RunState {
    /// 当前站位允许结算的角色场格。
    pub fn counter_fields(&self) -> CounterFields {
        CounterFields::collect(self.field().iter().enumerate().filter_map(|(field, slot)| {
            self.battle_role(self.unit((*slot)?).character)
                .map(|role| (field, role))
        }))
    }

    /// 已接受的战果累计值。重开与暂离不写入这份记录。
    pub fn battle_counters(&self) -> BattleCounters {
        self.battle_counters
    }
}

impl BattleInput {
    /// 当前尝试签发时有资格回传累计值的场格。
    pub fn counter_fields(&self) -> CounterFields {
        CounterFields::collect(
            self.roster
                .members
                .iter()
                .map(|member| (member.field, member.role.number())),
        )
    }
}

impl<M> BattleRoster<M> {
    /// 本次签发的入战前累计量。
    pub fn counters(&self) -> BattleCounters {
        BattleCounters {
            feixiao_merit: self.feixiao_merit,
            cipher_coins: self.cipher_coins,
            growth: self.growth,
        }
    }
}

impl BattleCounters {
    pub(super) fn check(self, run: &RunState, result: NodeResult) -> Result<(), FinishNodeError> {
        let old = run.battle_counters();
        if self == old {
            return Ok(());
        }
        let slots = run.counter_fields();
        let g = self.growth;
        let prev = old.growth;
        let increased = |before: u32, now: u32, slot: Option<usize>| {
            now == before || (now > before && slot.is_some())
        };
        let valid = increased(old.feixiao_merit, self.feixiao_merit, slots.feixiao)
            && increased(old.cipher_coins, self.cipher_coins, slots.cipher)
            && increased(prev.anaxa_magic_layers, g.anaxa_magic_layers, slots.anaxa)
            && increased(
                prev.hysilens_ultimates,
                g.hysilens_ultimates,
                slots.hysilens,
            )
            && increased(prev.evanescia_layers, g.evanescia_layers, slots.evanescia)
            && g.boothill_pocket <= 99
            && (g.boothill_pocket == prev.boothill_pocket
                || (g.boothill_pocket > prev.boothill_pocket
                    && slots.boothill.is_some()
                    && result == NodeResult::Win))
            && (g.march_7th_hunt_bits == prev.march_7th_hunt_bits
                || (slots.march_7th_hunt.is_some()
                    && g.march_7th_hunt().is_finite()
                    && g.march_7th_hunt() > prev.march_7th_hunt()));
        if !valid {
            return Err(FinishNodeError::InvalidOutcome);
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "diagnostics"))]
#[test]
fn replay_preserves_fractional_growth_and_defaults_older_reports() {
    let mut counters: BattleCounters =
        serde_json::from_str(r#"{"feixiao_merit":31,"cipher_coins":7}"#).unwrap();
    assert_eq!(counters.growth, CharacterGrowth::default());
    let strength = 123.45678901234567;
    counters.growth.set_march_7th_hunt(strength).unwrap();
    for invalid in [-1., f64::NAN, f64::INFINITY] {
        assert!(counters.growth.set_march_7th_hunt(invalid).is_err());
    }
    let json = serde_json::to_string(&counters).unwrap();
    let replayed: BattleCounters = serde_json::from_str(&json).unwrap();
    assert_eq!(replayed, counters);
    assert_eq!(
        replayed.growth.march_7th_hunt().to_bits(),
        strength.to_bits()
    );
}
