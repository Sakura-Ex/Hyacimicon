//! 136、137 的永久增量回放。随机来源和战斗属性结算由调用方处理。
use super::{EnvironmentError, EnvironmentInputs, ReplayError, RequiredInput};
pub(crate) const DPS: [u32; 10] = [
    100402, 111202, 120402, 121002, 122402, 130702, 131502, 140502, 150102, 141302,
];
use crate::{
    CharacterId,
    board::CharacterCatalog,
    route::{NodeKind, ROUTE},
};
use std::{fmt, sync::Arc};

/// 4.7 GridFightRolePropertyConfig 的 PropertyType。只用来识别属性，不代表环境可抽池。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrowthProperty {
    /// 攻击力加成比例，配置分项 1。
    ExtraAttackAddedRatio1,
    /// 攻击力加成比例，配置分项 2。
    ExtraAttackAddedRatio2,
    /// 攻击力加成比例，配置分项 3。
    ExtraAttackAddedRatio3,
    /// 攻击力加成比例，配置分项 4。
    ExtraAttackAddedRatio4,
    /// 防御力加成比例，配置分项 1。
    ExtraDefenceAddedRatio1,
    /// 防御力加成比例，配置分项 2。
    ExtraDefenceAddedRatio2,
    /// 防御力加成比例，配置分项 3。
    ExtraDefenceAddedRatio3,
    /// 防御力加成比例，配置分项 4。
    ExtraDefenceAddedRatio4,
    /// 生命上限加成比例，配置分项 1。
    ExtraHPAddedRatio1,
    /// 生命上限加成比例，配置分项 2。
    ExtraHPAddedRatio2,
    /// 生命上限加成比例，配置分项 3。
    ExtraHPAddedRatio3,
    /// 生命上限加成比例，配置分项 4。
    ExtraHPAddedRatio4,
    /// 治疗量加成比例。
    ExtraHealAddedRatio,
    /// 全属性伤害加成比例，配置分项 1。
    ExtraAllDamageTypeAddedRatio1,
    /// 全属性伤害加成比例，配置分项 2。
    ExtraAllDamageTypeAddedRatio2,
    /// 全属性伤害加成比例，配置分项 3。
    ExtraAllDamageTypeAddedRatio3,
    /// 全属性伤害加成比例，配置分项 4。
    ExtraAllDamageTypeAddedRatio4,
    /// 全伤害减免。
    ExtraAllDamageReduce,
    /// 总伤害减免。
    ExtraTotalAllDamageReduce,
    /// 护盾量加成比例。
    ExtraShieldAddedRatio,
    /// 速度加成比例，配置分项 1。
    ExtraSpeedAddedRatio1,
    /// 速度加成比例，配置分项 2。
    ExtraSpeedAddedRatio2,
    /// 速度加成比例，配置分项 3。
    ExtraSpeedAddedRatio3,
    /// 速度加成比例，配置分项 4。
    ExtraSpeedAddedRatio4,
    /// 幸运一击率加成。
    ExtraLuckChance,
    /// 幸运一击伤害加成。
    ExtraLuckDamage,
    /// 前台强度基础值。
    ExtraFrontPowerBase,
    /// 前台强度加成比例，配置分项 1。
    ExtraFrontPowerAddedRatio1,
    /// 前台强度加成比例，配置分项 2。
    ExtraFrontPowerAddedRatio2,
    /// 后台强度基础值。
    ExtraBackPowerBase,
    /// 后台强度加成比例，配置分项 1。
    ExtraBackPowerAddedRatio1,
    /// 后台强度加成比例，配置分项 2。
    ExtraBackPowerAddedRatio2,
    /// 前台总强度。
    ExtraTotalFrontPower,
    /// 后台总强度。
    ExtraTotalBackPower,
    /// 击破特攻加成比例。
    StanceBreakAddedRatio,
    /// 治疗量基础值。
    ExtraHealBase,
    /// 护盾量基础值。
    ExtraShieldBase,
    /// 总速度加成比例。
    ExtraTotalSpeedAddedRatio,
    /// 总治疗强度。
    ExtraTotalHealPower,
    /// 总护盾强度。
    ExtraTotalShieldPower,
    /// 能量条增量。
    ExtraEnergyBar,
    /// 初始战技点增量。
    ExtraInitSP,
    /// 终结技伤害加成比例。
    ExtraUltraDamageAddedRatio1,
    /// 战技伤害加成比例。
    ExtraSkillDamageAddedRatio1,
    /// 普攻伤害加成比例。
    ExtraNormalDamageAddedRatio1,
    /// 追加攻击伤害加成比例。
    ExtraInsertDamageAddedRatio1,
    /// 持续伤害加成比例。
    ExtraDOTDamageAddedRatio1,
    /// 属性伤害加成比例。
    ExtraElementDamageAddedRatio1,
    /// 通用伤害加成比例。
    ExtraDamageAddedRatio1,
    /// 幸运一击率基础值。
    ExtraLuckChanceBase,
    /// 幸运一击伤害基础值。
    ExtraLuckDamageBase,
    /// 总幸运一击率。
    ExtraTotalLuckChance,
    /// 总幸运一击伤害。
    ExtraTotalLuckDamage,
    /// 量子共鸣增量。
    ExtraQuantumResonance,
    /// 欢愉伤害加成比例。
    ExtraElationDamageAddedRatio1,
    /// 配置中的高度增量。
    ExtraHeight,
    /// 连击率加成。
    ExtraComboRate,
}

/// 一次正式入场时记入原角色实例的永久属性增量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrowthGain {
    /// 原始属性键。相同属性的不同编号分开记录。
    pub property: GrowthProperty,
    /// 本次增量，单位为原始属性值的百万分之一。比例值 1% 传 10_000。
    pub micros: u32,
}

/// 成长环境中首条增量对应的节点，影响回放所需条数。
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

/// 环境 136 或 137 的赠送角色和逐次成长记录。每个计入的非补给节点需要一条非零增量。
#[derive(Clone)]
pub struct GrowthReplay {
    /// 开局获得的角色定义。136 要求一费且符合输出名单，137 要求二费，均须支持二星。
    pub recruit: CharacterId,
    /// 选择是否将开局纳入成长，决定首条记录的消费时机。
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
        let record = inputs
            .growth_replay
            .as_ref()
            .ok_or(Missing(RequiredInput::GrowthReplay))?;
        let recruit = record.recruit;
        let tier = usize::from(portal == 137);
        if !catalog.tier_range(tier).contains(&recruit.index())
            || catalog.get(recruit).max_stars < 2
        {
            return Err(Replay(ReplayError::GrowthRecruit(recruit)));
        }
        if portal == 136 {
            // 4.7 S2 试算口径。只取一费中前后台技能展示均含 DPS 标签的角色。
            let role = catalog
                .s2_role(recruit)
                .ok_or(Missing(RequiredInput::S2Roles))?;
            if !DPS.contains(&role) {
                return Err(Replay(ReplayError::GrowthRecruit(recruit)));
            }
        }
        let skip = record.start.skipped_entries();
        let expected = ROUTE
            .iter()
            .filter(|node| node.kind != NodeKind::Supply)
            .count()
            - skip;
        if record.gains.len() != expected {
            return Err(EnvironmentError::Replay(ReplayError::GrowthLength {
                expected,
                actual: record.gains.len(),
            }));
        }
        if let Some(i) = record.gains.iter().position(|gain| gain.micros == 0) {
            return Err(EnvironmentError::Replay(ReplayError::EmptyGrowthGain {
                entry: i + 1 + skip,
            }));
        }
        Ok(Arc::new(record.clone()))
    }
}
