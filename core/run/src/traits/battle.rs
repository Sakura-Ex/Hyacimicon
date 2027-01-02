//! 把已生效的羁绊档位展开到本场战斗名单，人数只由备战局面决定。
use crate::{
    UnitId,
    board::FRONT_SLOTS,
    route::session::{
        BattleGarden, BattleMember, BattleRoster, MemberBonuses, TraitRecipient, TraitRules,
    },
};
use currency_wars_rules::LineupTrait;

pub(crate) struct TraitProperties {
    pub members: MemberBonuses,
    pub team: MemberBonuses,
}

impl BattleMember {
    /// 该成员是否拥有或借用指定羁绊。生效档位看 [BattleRoster::traits]。
    pub fn receives_trait(&self, id: u32) -> bool {
        self.trait_ids.contains(&id) || self.borrowed_traits().contains(&id)
    }
}

pub(crate) fn apply_trait_properties(traits: &[LineupTrait], members: &mut [BattleMember]) {
    let mut team = MemberBonuses::ZERO;
    for group in traits.iter().filter(|g| g.active_threshold != 0) {
        let Some(id) = group.id else { continue };
        let Some(props) =
            crate::generated_run_catalog::trait_properties(id, group.active_threshold)
        else {
            continue;
        };
        team = team.saturating_add(props.team);
        if props.members != MemberBonuses::ZERO {
            for member in members.iter_mut().filter(|m| m.receives_trait(id)) {
                member.trait_bonuses = member.trait_bonuses.saturating_add(props.members);
            }
        }
    }
    if team != MemberBonuses::ZERO {
        for member in members {
            member.trait_bonuses = member.trait_bonuses.saturating_add(team);
        }
    }
}

impl<M> BattleRoster<M> {
    /// 按当前档位和伙伴总动员结算。额外成员数只填战斗内新增的非角色成员。
    pub fn summon_power(&self, investment: &TraitRules, extra_companions: u16) -> u16 {
        self.base_summon_power
            .saturating_add(investment.total_summon_bonus(extra_companions))
    }
}
impl BattleMember {
    pub(crate) fn local_bonuses(&self, garden: Option<&BattleGarden>) -> MemberBonuses {
        let mut total = self
            .investment
            .saturating_add(self.trait_bonuses)
            .saturating_add(self.trash_bonuses());
        if let Some(implant) = self.trailblaze_implant() {
            total = total.saturating_add(implant.base);
        }
        if let Some(garden) = garden {
            total = total.saturating_add(garden.bonuses_for(self.role));
        }
        total
    }
}

impl BattleRoster {
    /// 按场格遍历成员与开战属性。合并成员投资、光环、开拓商店、羁绊、花园、垃圾袋和开拓改件。
    /// 环境、全队投资和战斗触发效果分别由战斗端结算。
    pub fn members_with_bonuses(&self) -> impl Iterator<Item = (&BattleMember, MemberBonuses)> {
        self.members
            .iter()
            .map(|member| (member, member.local_bonuses(self.garden.as_ref())))
    }
}

/// 充能完成时可以激活终结技的对象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UltimateTargets {
    /// 从可激活的能量成员中无放回选取至多两人。
    TwoMembers,
    /// 激活所有可行动的能量成员。
    Members,
    /// 激活全队所有符合条件的成员。
    Team,
}

impl UltimateTargets {
    /// 传入本次仍可激活终结技的成员。两人档从能量队员中无放回抽取，人数不足时全部激活。
    pub fn select<'a, T: TraitRecipient + 'a>(
        self,
        available: impl IntoIterator<Item = &'a T>,
        below: impl FnMut(usize) -> usize,
    ) -> Vec<UnitId> {
        let mut units: Vec<_> = available
            .into_iter()
            .filter(|member| self == Self::Team || member.receives_trait(200902))
            .map(TraitRecipient::unit_id)
            .collect();
        if self == Self::TwoMembers && units.len() > 2 {
            let indices = crate::sampling::distinct_indices::<2>(units.len(), below);
            let selected = indices.map(|i| units[i]);
            units.truncate(2);
            units.copy_from_slice(&selected);
        }
        units
    }
}

/// 能量羁绊给能量队员的额外增伤和终结技激活条件。按本场累计施放次数查询。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnergyRules {
    /// 每次充满需要全队施放的终结技数。
    pub threshold: u16,
    /// 首次充满后持续到战斗结束的增伤百分数。
    pub damage: u16,
    /// 充能完成时选择终结技受益者的范围。
    pub targets: UltimateTargets,
}

impl EnergyRules {
    /// 每次施放后查询一次。终结加演允许再充满一次。
    pub fn activation_after(
        &self,
        ultimates: u32,
        investment: &TraitRules,
    ) -> Option<UltimateTargets> {
        let every = u32::from(self.threshold);
        let last = every * (1 + u32::from(investment.extra_ultimates));
        (ultimates != 0 && ultimates <= last && ultimates.is_multiple_of(every))
            .then_some(self.targets)
    }
    /// 充满后的额外伤害百分数，额外激活保持第一次得到的加成。
    pub fn damage_for(&self, member: &impl TraitRecipient, ultimates: u32) -> u16 {
        if ultimates >= u32::from(self.threshold) && member.receives_trait(200902) {
            self.damage
        } else {
            0
        }
    }
}

pub(crate) struct CounterRules {
    pub hp_per_back: u16,
    pub damage_per_back: u16,
    pub reflection: u16,
    pub taunt_vulnerability: u16,
}

/// 本场反击王及其反伤、挑衅参数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CounterKing {
    /// 本场被选为反击王的上阵实例。
    pub unit: UnitId,
    /// 反伤占基础反击伤害的百分数。
    pub reflection: u16,
    /// 挑衅对敌方全体附加的易伤百分数。
    pub taunt_vulnerability: u16,
}

impl CounterKing {
    /// 计入本次攻击的累计受击次数。返回 5.05 表示造成基础反击伤害的 505%。
    pub fn reflection_multiplier(&self, investment: &TraitRules, hits: u32) -> f64 {
        (f64::from(self.reflection) + f64::from(investment.reflection_bonus(hits))) / 100.
    }
}

pub(crate) fn select_counter_king(
    tier: usize,
    members: &mut [BattleMember],
) -> Option<CounterKing> {
    let rule = crate::generated_run_catalog::counter_rules(tier)?;
    let (front, back) = members.split_at_mut(members.partition_point(|m| m.field < FRONT_SLOTS));
    // 成员按场格排列，同件数时优先靠前者。复制的装备仍记录原穿戴者。
    let king = front
        .iter_mut()
        .filter(|m| m.receives_trait(200802))
        .min_by_key(|m| {
            std::cmp::Reverse(
                m.equipment
                    .iter()
                    .filter(|piece| piece.worn_by(m.unit))
                    .count(),
            )
        })?;
    let count = back
        .iter()
        .filter(|m| m.receives_trait(200802))
        .count()
        .min(usize::from(u16::MAX)) as u16;
    let bonus = MemberBonuses {
        hp: rule.hp_per_back.saturating_mul(count),
        damage: u32::from(rule.damage_per_back) * u32::from(count),
        ..MemberBonuses::ZERO
    };
    king.trait_bonuses = king.trait_bonuses.saturating_add(bonus);
    Some(CounterKing {
        unit: king.unit,
        reflection: rule.reflection,
        taunt_vulnerability: rule.taunt_vulnerability,
    })
}
