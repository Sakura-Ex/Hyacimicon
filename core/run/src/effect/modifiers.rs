//! 固定加成在安装时合并，依赖阵容的部分在签发战斗时计算。
use super::*;
use crate::session::InvestmentBonuses;

#[derive(Clone, Debug, Default)]
pub(super) struct Modifiers {
    pub battle_stars: Vec<(u8, u8, u8)>,
    pub keep_streak: Option<u8>,
    pub plane_xp: u8,
    pub plane_rolls: u8,
    pub shop_stars: Option<(u8, u8)>,
    pub recommended_dice: bool,
    pub welcome_package: Option<(u8, u8)>,
    pub endorsement: Option<([u32; 2], u32)>,
    pub trait_cap: Option<u8>,
    pub basic_box: Option<EquipmentBoxKind>,
    pub pay_companions: bool,
    pub extra_supply: bool,
    pub supply_reduction: u8,
    pub lucky_craft: bool,
    pub slot_damage: u8,
    pub slot_hp: u8,
    pub final_healing: u8,
    pub duplicate_gold: u32,
    pub boss_gold: u32,
    pub supply_gold: u32,
    pub craft_refresh: u32,
    pub reduction: i16,
    pub elite_reduction: i16,
    base: InvestmentBonuses,
    pub dissolution: Option<&'static crate::session::Dissolution>,
    pub fusion: bool,
    pub population: u8,
    pub fleet_privilege: u8,
    pub temporary_privilege: Option<u8>,
    pub dynamic: Vec<TeamRule>,
    pub members: Vec<MemberRule>,
    pub disassemble: bool,
    pub upgrade_basic: bool,
    pub aha_damage: u8,
    pub aha_choices: u8,
    pub entry_growth: Vec<(Variable, u8, u8, u8)>,
    pub row_power: Option<(u8, [u8; 2])>,
    pub diamond_damage: u8,
}
impl Modifiers {
    // 同目标的静态加成在登记时合并，战斗名单中每个成员只需匹配一次。
    pub(super) fn add_member_rule(&mut self, rule: MemberRule) {
        if let MemberRule::Targeted { target, bonuses } = rule {
            for prior in &mut self.members {
                if let MemberRule::Targeted {
                    target: other,
                    bonuses: total,
                } = prior
                    && *other == target
                {
                    *total = total.saturating_add(bonuses);
                    return;
                }
            }
        }
        self.members.push(rule);
    }

    pub(super) fn add_buff(&mut self, buff: Buff) {
        let b = &mut self.base;
        match buff {
            Buff::Mitigation(n) => b.damage_reduction.add_source(n.into()),
            Buff::TrainDamage(percent) => {
                b.traits.train_bonus = b
                    .traits
                    .train_bonus
                    .max(u16::from(percent).saturating_sub(100))
            }
            Buff::ExtraUltimates(extra) => {
                b.traits.extra_ultimates = b.traits.extra_ultimates.saturating_add(extra)
            }
            Buff::SummonPower(power) => {
                b.traits.power_per_companion = b.traits.power_per_companion.saturating_add(power)
            }
            Buff::Reflection { per_hit, limit } => {
                b.traits.reflection_per_hit = per_hit;
                b.traits.reflection_limit = limit;
            }
            Buff::ExecuteBelow(n) => b.hit.execute_below = b.hit.execute_below.max(n),
            Buff::Hammer { damage, boss_cap } => {
                b.hit.hammer_damage = damage;
                b.hit.hammer_boss_cap = boss_cap;
            }
            Buff::DelayedDamage { av, damage } => {
                b.hit.delay_av = av;
                b.hit.delayed_damage = damage;
            }
            Buff::Wave {
                damage,
                vulnerability,
            } => {
                b.hit.wave_damage_multiplier = damage;
                b.hit.wave_vulnerability = vulnerability;
            }
            Buff::EarlyPower { power, progress } => {
                b.power.early_power = power;
                b.power.progress_limit = progress;
            }
            Buff::Energy(n) => b.entry.opening_energy = b.entry.opening_energy.saturating_add(n),
            Buff::LeaderTrueDamage(n) => {
                b.hit.leader_true_damage = b.hit.leader_true_damage.saturating_add(n.into())
            }
            Buff::SpeedAndLuck {
                speed,
                chance,
                interval,
            } => {
                b.entry.speed_boost = speed;
                b.entry.lucky_boost = chance;
                b.entry.boost_interval = interval;
            }
            Buff::DefenseToDamage(reduction) => {
                b.damage_reduction.add_source(reduction.into());
                b.hit.defense_to_damage = true;
            }
            Buff::LuckyDodge(ratio) => b.hit.lucky_dodge = ratio,
            Buff::FullLuckyDamage(n) => {
                b.entry.full_lucky_damage = b.entry.full_lucky_damage.saturating_add(n.into())
            }
            Buff::KillEnergy { ordinary, elite } => {
                b.hit.kill_energy = b.hit.kill_energy.saturating_add(ordinary.into());
                b.hit.elite_kill_energy = b.hit.elite_kill_energy.saturating_add(elite.into());
            }
            Buff::LeaderPower(n) => b.power.leader_power = b.power.leader_power.saturating_add(n),
            Buff::StarAdvantage { speed, damage } => {
                b.speed = b.speed.saturating_add(u16::from(speed));
                b.hit.lower_star_true_damage = damage;
            }
            Buff::TeamPower(n) => b.team_power = b.team_power.saturating_add(u16::from(n)),
            Buff::Speed(n) => b.speed = b.speed.saturating_add(n.into()),
            Buff::FrontPower(n) => b.front_power = b.front_power.saturating_add(n.into()),
            Buff::BackPower(n) => b.back_power = b.back_power.saturating_add(n.into()),
            Buff::LuckyDamage(n) => b.lucky_damage = b.lucky_damage.saturating_add(n.into()),
            Buff::ExcessLuck { threshold, damage } => {
                b.hit.lucky_threshold = threshold;
                b.hit.excess_lucky_damage = damage;
            }
            Buff::LuckyChance(n) => b.lucky_chance = b.lucky_chance.saturating_add(n.into()),
            Buff::FlatEnergy(n) => {
                b.entry.initial_energy = b.entry.initial_energy.saturating_add(n.into())
            }
            Buff::Damage(n) => b.damage = b.damage.saturating_add(n),
            Buff::Crowd { minimum, power } => {
                b.power.crowd_threshold = minimum;
                b.power.crowd_power = power;
            }
            Buff::DecayingPower {
                advance,
                power,
                decay,
            } => {
                b.entry.action_advance = advance;
                b.power.initial_power = power;
                b.power.power_decay = decay;
            }
            Buff::Trauma { hp, penalty } => {
                b.entry.hp_loss = hp;
                b.entry.penalty_reduction = penalty;
            }
            Buff::ExchangePower { front, back } => {
                b.entry.front_from_back = front;
                b.entry.back_from_front = back;
            }
            Buff::RankedPower { leader, others } => {
                b.power.leader_power = b.power.leader_power.saturating_add(leader);
                b.power.other_power = b.power.other_power.saturating_add(others);
            }
            Buff::LuckyHit { damage, turns } => {
                b.hit.lucky_vulnerability = damage;
                b.hit.vulnerability_turns = turns;
            }
        }
    }
}
impl Effects {
    pub(crate) fn disassemble_on_sale(&self) -> bool {
        self.bindings.modifiers.disassemble
    }
    pub(crate) fn upgrade_basic(&self) -> bool {
        self.bindings.modifiers.upgrade_basic
    }
    pub(crate) fn aha_choices(&self) -> u8 {
        self.bindings.modifiers.aha_choices
    }
    pub(crate) fn lucky_craft(&self) -> bool {
        self.bindings.modifiers.lucky_craft
    }
    pub(crate) fn extra_supply(&self) -> bool {
        self.bindings.modifiers.extra_supply
    }
    pub(crate) fn slot_damage(&self) -> u8 {
        self.bindings.modifiers.slot_damage
    }
    pub(crate) fn slot_hp(&self) -> u8 {
        self.bindings.modifiers.slot_hp
    }
    pub(crate) fn final_healing(&self) -> u32 {
        self.bindings.modifiers.final_healing.into()
    }
    pub(crate) fn loss_penalty(&self) -> Option<u8> {
        self.bindings.modifiers.keep_streak
    }
    pub(crate) fn plane_xp(&self) -> u32 {
        self.bindings.modifiers.plane_xp.into()
    }
    pub(crate) fn trait_cap(&self) -> usize {
        self.bindings
            .modifiers
            .trait_cap
            .map_or(usize::MAX, usize::from)
    }
    pub(crate) fn recommended_dice(&self) -> bool {
        self.bindings.modifiers.recommended_dice
    }
    pub(crate) fn welcome_package(&self) -> Option<(u8, u8)> {
        self.bindings.modifiers.welcome_package
    }
    pub(crate) fn dissolution(&self) -> Option<&'static crate::session::Dissolution> {
        self.bindings.modifiers.dissolution
    }
    pub(crate) fn fusion(&self) -> bool {
        self.bindings.modifiers.fusion
    }
    pub(crate) fn population_bonus(&self) -> usize {
        self.bindings.modifiers.population.into()
    }

    pub(crate) fn fleet_privilege(&self) -> u8 {
        self.bindings.modifiers.fleet_privilege
    }

    pub(crate) fn temporary_privilege(&self) -> Option<u8> {
        self.bindings.modifiers.temporary_privilege
    }
    pub(crate) fn received_item(&self, item: u32) -> u32 {
        if let Some((materials, product)) = self.bindings.modifiers.endorsement
            && materials.contains(&item)
        {
            product
        } else {
            item
        }
    }

    pub(crate) fn basic_box(&self) -> Option<EquipmentBoxKind> {
        self.bindings.modifiers.basic_box
    }
    pub(crate) fn two_star_chance(&self, level: u8) -> u8 {
        self.bindings
            .modifiers
            .shop_stars
            .map_or(0, |(base, step)| {
                base.saturating_add(step.saturating_mul(level - 1)).min(100)
            })
    }
    pub(crate) fn difficulty_delta(&self, kind: NodeKind) -> i16 {
        let m = &self.bindings.modifiers;
        let elite = if matches!(kind, NodeKind::Encounter | NodeKind::Boss) {
            m.elite_reduction
        } else {
            0
        };
        (-m.reduction).saturating_sub(elite)
    }
}
impl RunState {
    /// S2 每屏补给组数。extra_unlocked 表示账号已解锁「额外补给」。
    pub fn supply_group_count(&self, extra_unlocked: bool) -> usize {
        use crate::generated_run_catalog::economy::{BASE_SUPPLY_GROUPS, EXTRA_SUPPLY_GROUPS};
        let base = BASE_SUPPLY_GROUPS + usize::from(extra_unlocked) * EXTRA_SUPPLY_GROUPS;
        base.saturating_sub(self.effects.bindings.modifiers.supply_reduction.into())
            .max(1)
    }

    /// 从下次补给起还能连续领齐几屏。多个来源同时计次，每组发放一次。
    pub fn remaining_full_supplies(&self) -> u32 {
        self.effects
            .bindings
            .triggers
            .all_supply
            .iter()
            .map(|&slot| self.effects.vars.read(slot))
            .fold(0, u32::max)
    }

    pub(crate) fn victory_bonus(&self, loss: u32) -> u32 {
        if loss == 0 && self.effects.bindings.modifiers.pay_companions {
            self.peppy_count()
        } else {
            0
        }
    }
    /// 按当前阵容计算投资和光环提供的全队入战加成，百分数 1 表示 1%。
    pub fn investment_bonuses(&self) -> InvestmentBonuses {
        self.investment_bonuses_with(&self.spotlight_promotions(), &[])
    }
    pub(crate) fn investment_bonuses_with(
        &self,
        temporary_stars: &[crate::session::BattlePromotion],
        temporary_gear: &[crate::Equipment],
    ) -> InvestmentBonuses {
        let m = &self.effects.bindings.modifiers;
        let mut b = m.base;
        let t = &mut b.traits;
        if t.train_bonus != 0 && self.s2_tier(100502) == 0 {
            t.train_bonus = 0;
        }
        if t.extra_ultimates != 0 && self.s2_tier(200902) == 0 {
            t.extra_ultimates = 0;
        }
        if t.reflection_limit != 0 && self.s2_tier(200802) == 0 {
            t.reflection_limit = 0;
            t.reflection_per_hit = 0;
        }
        if t.power_per_companion != 0 {
            if self.s2_tier(200602) == 0 {
                t.power_per_companion = 0;
            } else {
                let companions = self.npcs().len()
                    + self
                        .field()
                        .iter()
                        .flatten()
                        .filter(|&&unit| self.is_summoned(unit))
                        .count();
                t.summon_power = t.total_summon_bonus(companions.min(usize::from(u16::MAX)) as u16);
            }
        }
        if let Some(rule) = m.dissolution {
            let worn = self
                .field()
                .iter()
                .flatten()
                .flat_map(|&unit| {
                    self.battle_equipment_with(unit, temporary_gear)
                        .into_iter()
                        .filter(move |item| item.worn_by(unit))
                })
                .map(|piece| piece.definition_id);
            let fixed = self
                .npcs()
                .iter()
                .flat_map(|npc| npc.equipment.into_iter().flatten());
            for id in worn.chain(fixed) {
                if let Some(tier) = rule.equipment.iter().position(|&liquid| liquid == id) {
                    b.damage_reduction.add_source(rule.reduction[tier].into());
                }
            }
        }
        self.add_spotlight_team_bonuses(&mut b, temporary_gear);
        if self.aha_stars() > 0 {
            b.aha_damage = m.aha_damage;
        }
        for &(slot, speed, power, hp) in &m.entry_growth {
            let entries = self.effects.vars.read(slot).min(u16::MAX.into()) as u16;
            b.hp = b.hp.saturating_add(entries.saturating_mul(hp.into()));
            b.speed = b.speed.saturating_add(entries.saturating_mul(speed.into()));
            b.team_power = b
                .team_power
                .saturating_add(entries.saturating_mul(power.into()));
        }
        let stars_in = |row: &[Option<crate::UnitId>]| {
            row.iter().flatten().fold(0u16, |sum, &id| {
                let stars = self.combat_stars(temporary_stars, id);
                sum.saturating_add(stars.into())
            })
        };
        for &buff in &m.dynamic {
            match buff {
                TeamRule::CompanionPower { npc_id, power } => {
                    if self.npcs().iter().any(|npc| npc.npc_id == npc_id) {
                        b.team_power = b.team_power.saturating_add(power.into());
                    }
                }
                TeamRule::TraitPower(power) => {
                    b.team_power = b
                        .team_power
                        .saturating_add(self.active_traits(false).saturating_mul(u16::from(power)))
                }
                TeamRule::TraitDefense { damage, reduction } => {
                    let n = self.active_traits(false);
                    b.damage = b
                        .damage
                        .saturating_add((n.min(u16::from(u8::MAX)) as u8).saturating_mul(damage));
                    b.damage_reduction
                        .add_source(n.saturating_mul(reduction.into()));
                }
                TeamRule::WindVolley { multiplier, extra } => {
                    b.entry.wind_arrows = stars_in(self.field()).saturating_add(extra.into());
                    b.entry.wind_damage_multiplier = multiplier;
                }
                TeamRule::BackStarPower(power) => {
                    let gain = stars_in(self.back()).saturating_mul(power.into());
                    b.back_power = b.back_power.saturating_add(gain);
                }
                TeamRule::BackRowTiers { speed, power } => {
                    let index = match self.back().iter().flatten().count() {
                        0..=2 => continue,
                        3..=4 => 0,
                        _ => 1,
                    };
                    b.speed = b.speed.saturating_add(speed[index].into());
                    b.team_power = b.team_power.saturating_add(power[index].into());
                }
                TeamRule::BackRowSpeed { minimum, speed } => {
                    if self.back().iter().flatten().count() >= usize::from(minimum) {
                        b.speed = b.speed.saturating_add(u16::from(speed))
                    }
                }
                TeamRule::CostBonus {
                    cost,
                    speed,
                    reduction,
                    scale,
                } => {
                    let mut count = 0u16;
                    for &id in self.field().iter().flatten() {
                        let unit = self.unit(id);
                        if self.character_cost(unit.character) == cost {
                            count += if self.combat_stars(temporary_stars, id) == 3 {
                                u16::from(scale)
                            } else {
                                1
                            };
                        }
                    }
                    b.speed = b
                        .speed
                        .saturating_add(count.saturating_mul(u16::from(speed)));
                    b.damage_reduction
                        .add_source(count.saturating_mul(u16::from(reduction)));
                }
                TeamRule::StarCount {
                    stars,
                    power,
                    reduction,
                } => {
                    let n = self
                        .field()
                        .iter()
                        .flatten()
                        .filter(|&&id| self.combat_stars(temporary_stars, id) == stars)
                        .count() as u16;
                    b.team_power = b.team_power.saturating_add(n.saturating_mul(power.into()));
                    b.damage_reduction
                        .add_source(n.saturating_mul(reduction.into()));
                }
                TeamRule::ActiveTraits { power, hp } | TeamRule::UniqueEquipment { power, hp } => {
                    let n = if matches!(buff, TeamRule::ActiveTraits { .. }) {
                        self.active_traits(true)
                    } else {
                        self.different_equipment(temporary_gear)
                    };
                    b.team_power = b.team_power.saturating_add(n.saturating_mul(power.into()));
                    b.hp = b.hp.saturating_add(n.saturating_mul(hp.into()));
                }
            }
        }
        b
    }
    pub(crate) fn reserve_equipment_empty(&self) -> bool {
        !self.equipment().iter().any(|e| match e.location {
            crate::EquipmentLocation::Implant { .. } => false,
            crate::EquipmentLocation::Bag => true,
            crate::EquipmentLocation::Equipped { unit, .. } => self
                .bench()
                .contains(&Some(crate::BenchOccupant::Unit(unit))),
        })
    }
    pub(crate) fn temporary_stars(
        &self,
        below: Draw<'_>,
    ) -> Arc<[crate::session::BattlePromotion]> {
        use crate::session::BattlePromotion;
        let rules = &self.effects.bindings.modifiers.battle_stars;
        let mut selected: Vec<BattlePromotion> = Vec::with_capacity(rules.len());
        for &(cost, stars, power) in rules {
            let eligible = self.field().iter().flatten().copied().filter(|&id| {
                self.character_cost(self.unit(id).character) == cost && !self.is_summoned(id)
            });
            // 优先抽尚未被提拔的角色。只剩同一人可选时，星级取高，强度叠加。
            let fresh = eligible
                .clone()
                .filter(|&id| !selected.iter().any(|p| p.unit == id));
            let Some(unit) = crate::sampling::pick(fresh, below)
                .or_else(|| crate::sampling::pick(eligible, below))
            else {
                continue;
            };
            BattlePromotion {
                unit,
                stars: stars.max(self.unit(unit).stars),
                power: power.into(),
            }
            .merge(&mut selected);
        }
        self.add_spotlight_promotions(&mut selected);
        if selected.is_empty() {
            Arc::default()
        } else {
            selected.into()
        }
    }
}
impl RunState {
    pub(crate) fn active_traits(&self, include_unique: bool) -> u16 {
        (0..self.catalog().trait_count())
            .map(crate::TraitId::from_index)
            .filter(|&id| {
                self.trait_status(id).active_threshold > 0
                    && (include_unique
                        || matches!(
                            self.catalog().trait_definition(id).kind,
                            crate::TraitKind::Style | crate::TraitKind::Faction
                        ))
            })
            .count()
            .min(u16::MAX as usize) as u16
    }
}
