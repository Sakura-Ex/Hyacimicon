//! 136、137 的永久增量回放。随机来源和战斗属性结算由调用方处理。
use super::{Effect, EnvironmentError, EnvironmentInputs};
use crate::{
    CharacterCatalog, CharacterId, RunState, UnitId,
    route::{NodeKind, ROUTE},
};
use std::{fmt, sync::Arc};

/// 4.7 GridFightRolePropertyConfig 的 PropertyType。只用来识别属性，不代表环境可抽池。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrowthProperty {
    ExtraAttackAddedRatio1,
    ExtraAttackAddedRatio2,
    ExtraAttackAddedRatio3,
    ExtraAttackAddedRatio4,
    ExtraDefenceAddedRatio1,
    ExtraDefenceAddedRatio2,
    ExtraDefenceAddedRatio3,
    ExtraDefenceAddedRatio4,
    ExtraHPAddedRatio1,
    ExtraHPAddedRatio2,
    ExtraHPAddedRatio3,
    ExtraHPAddedRatio4,
    ExtraHealAddedRatio,
    ExtraAllDamageTypeAddedRatio1,
    ExtraAllDamageTypeAddedRatio2,
    ExtraAllDamageTypeAddedRatio3,
    ExtraAllDamageTypeAddedRatio4,
    ExtraAllDamageReduce,
    ExtraTotalAllDamageReduce,
    ExtraShieldAddedRatio,
    ExtraSpeedAddedRatio1,
    ExtraSpeedAddedRatio2,
    ExtraSpeedAddedRatio3,
    ExtraSpeedAddedRatio4,
    ExtraLuckChance,
    ExtraLuckDamage,
    ExtraFrontPowerBase,
    ExtraFrontPowerAddedRatio1,
    ExtraFrontPowerAddedRatio2,
    ExtraBackPowerBase,
    ExtraBackPowerAddedRatio1,
    ExtraBackPowerAddedRatio2,
    ExtraTotalFrontPower,
    ExtraTotalBackPower,
    StanceBreakAddedRatio,
    ExtraHealBase,
    ExtraShieldBase,
    ExtraTotalSpeedAddedRatio,
    ExtraTotalHealPower,
    ExtraTotalShieldPower,
    ExtraEnergyBar,
    ExtraInitSP,
    ExtraUltraDamageAddedRatio1,
    ExtraSkillDamageAddedRatio1,
    ExtraNormalDamageAddedRatio1,
    ExtraInsertDamageAddedRatio1,
    ExtraDOTDamageAddedRatio1,
    ExtraElementDamageAddedRatio1,
    ExtraDamageAddedRatio1,
    ExtraLuckChanceBase,
    ExtraLuckDamageBase,
    ExtraTotalLuckChance,
    ExtraTotalLuckDamage,
    ExtraQuantumResonance,
    ExtraElationDamageAddedRatio1,
    ExtraHeight,
    ExtraComboRate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrowthGain {
    pub property: GrowthProperty,
    /// 本次增量，单位为原始属性值的百万分之一。比例值 1% 传 10_000。
    pub micros: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowthStart {
    /// 将 1-1 计入第一次成长。
    Opening,
    /// 自 1-2 起成长。
    AfterOpening,
}

impl GrowthStart {
    pub(super) fn skipped_entries(self) -> usize {
        usize::from(self == Self::AfterOpening)
    }
}

#[derive(Clone)]
pub struct GrowthReplay {
    pub recruit: CharacterId,
    pub start: GrowthStart,
    /// 从指定时点开始，每次正式入场给原实例的一项已确定增量。
    pub gains: Box<[GrowthGain]>,
}

impl fmt::Debug for GrowthReplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrowthReplay")
            .field("recruit", &self.recruit)
            .field("start", &self.start)
            .field("count", &self.gains.len())
            .finish_non_exhaustive()
    }
}

impl GrowthReplay {
    pub(super) fn resolve(
        portal: u32,
        catalog: &CharacterCatalog,
        inputs: &EnvironmentInputs,
    ) -> Result<Arc<Self>, EnvironmentError> {
        use EnvironmentError::*;
        let record = inputs.growth_replay.as_ref().ok_or(MissingGrowthReplay)?;
        let recruit = record.recruit;
        let tier = usize::from(portal == 137);
        if !catalog.tier_range(tier).contains(&recruit.index())
            || catalog.get(recruit).max_stars < 2
        {
            return Err(InvalidGrowthRecruit(recruit));
        }
        if portal == 136 {
            // 4.7 S2 试算口径。只取一费中前后台技能展示均含 DPS 标签的角色。
            let role = catalog.s2_role(recruit).ok_or(MissingS2Roles)?;
            if !matches!(
                role,
                100402
                    | 111202
                    | 120402
                    | 121002
                    | 122402
                    | 130702
                    | 131502
                    | 140502
                    | 150102
                    | 141302
            ) {
                return Err(InvalidGrowthRecruit(recruit));
            }
        }
        let skip = record.start.skipped_entries();
        let expected = ROUTE
            .iter()
            .filter(|node| node.kind != NodeKind::Supply)
            .count()
            - skip;
        if record.gains.len() != expected {
            return Err(EnvironmentError::InvalidGrowthLength {
                expected,
                actual: record.gains.len(),
            });
        }
        if let Some(i) = record.gains.iter().position(|gain| gain.micros == 0) {
            return Err(EnvironmentError::EmptyGrowthGain {
                entry: i + 1 + skip,
            });
        }
        Ok(Arc::new(record.clone()))
    }
}

impl RunState {
    /// 当前获赠实例与生效次数。若已被消耗或售出，后来的同名角色不继承。
    pub fn growth_triggers(&self) -> Option<(UnitId, usize)> {
        match self.environment.as_ref()?.effect {
            Effect::Growth {
                unit: Some(unit),
                count,
                ..
            } if self.has_unit(unit) => Some((unit, count)),
            _ => None,
        }
    }

    /// 只读当前已生效的增量。其他实例和已离局的角色返回 None。
    pub fn growth_gains(&self, unit: UnitId) -> Option<&[GrowthGain]> {
        let (holder, count) = self.growth_triggers()?;
        if holder != unit {
            return None;
        }
        let Effect::Growth { replay: record, .. } = &self.environment.as_ref()?.effect else {
            return None;
        };
        Some(&record.gains[..count])
    }

    /// 相同属性按原始单位累计，最多 20 个 u32 增量。属性之间的换算由战斗侧负责。
    pub fn growth_bonus_micros(&self, unit: UnitId, property: GrowthProperty) -> Option<u64> {
        Some(
            self.growth_gains(unit)?
                .iter()
                .filter(|gain| gain.property == property)
                .map(|gain| u64::from(gain.micros))
                .sum(),
        )
    }
}
