//! 已激活奇兽花园的战斗名单。静态属性和角色触发条件均按本次尝试读取。
use crate::{
    generated_run_catalog as data,
    route::session::{BattleMember, MemberBonuses},
};

/// 由指定角色触发的奇美拉效果。触发次数随战斗重置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChimeraTrigger {
    /// 终结技后恢复的能量点数。
    UltimateEnergy(u16),
    /// 普攻后获得的剑锋。
    BasicSword(u16),
    /// 风堇或小伊卡攻击后获得的全队增伤百分数与叠层上限。
    AttackDamage {
        /// 每次触发为全队增加的伤害百分点。
        per_hit: u16,
        /// 本场该效果的叠层上限。
        limit: u16,
    },
}

/// 4.8 奇美拉各星级的生效规则。百分数 1 表示 1%。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChimeraEffect {
    /// 角色专属奇美拉。全队加成与开战能量常驻，角色加成要求指定角色参与战斗。
    Exclusive {
        /// 该居民对应的 S2 角色编号。
        role: u32,
        /// 该星级提供的全队常驻属性。
        team: &'static MemberBonuses,
        /// 仅适用于对应角色的属性加成。
        member: &'static MemberBonuses,
        /// 全队开战能量点数。
        energy: u16,
        /// 指定角色在场时的全队增伤。
        fielded_damage: u16,
        /// 后台赛飞儿的翻飞之币点数，已计入战斗名单。
        cipher_coins: u16,
        /// 对应角色可触发的战斗规则，`None` 表示无额外触发。
        trigger: Option<ChimeraTrigger>,
    },
    /// 每次进入节点获得的金币。
    EntryGold(u16),
    /// 未完美通关时获得的免费刷新。
    ImperfectRefresh(u16),
    /// 经历指定次数的入场后获得一次金币。
    DelayedGold {
        /// 从入住起需要经历的有效入场次数。
        entries: u16,
        /// 倒计时结束后一次性获得的金币数。
        gold: u16,
    },
    /// 提高五费角色的商店概率，单位为百分点。
    FiveCostChance(u8),
    /// 全队和奇美拉小队的开场行动提前百分数与倒计时扣减。
    Advance {
        /// 开场时全队和奇美拉小队行动提前的百分比。
        percent: u16,
        /// 开战时从倒计时扣除的行动值。
        countdown: u16,
    },
    /// 招聘时交换生命值与金币。
    Exchange,
    /// 招聘时遣散原有奇美拉，每星折算金币和全队增伤。
    Release {
        /// 被遣散居民每星折算的金币。
        gold: u16,
        /// 被遣散居民每星折算的全队增伤百分点。
        damage: u16,
    },
}

/// 已入住且本场生效的一只奇美拉。同种个体分别保留。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleChimera {
    /// GridFightChimeraInfo 的游戏编号。
    pub id: u32,
    /// 本次战斗签发的星级。
    pub stars: u8,
    /// 该居民在签发星级下生效的规则。
    pub effect: &'static ChimeraEffect,
}

/// 本场奇美拉小队的行动参数与角色增益。用 [Self::bonuses_for] 取得指定角色的合计属性。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleGarden {
    /// 本场生效的各个居民，重复个体各自提供效果。
    pub residents: Vec<BattleChimera>,
    /// 奇美拉小队的行动速度。
    pub speed: u32,
    /// 小队全体物理攻击的倍率百分数。300 表示 300%。
    pub damage_percent: u32,
    /// 全队静态加成，已含队伍中实际在场角色解锁的全队增幅。
    pub team: MemberBonuses,
    /// 每位角色的开战能量点数。
    pub energy: u32,
    /// 全队及奇美拉小队的开场行动提前百分数。
    pub advance: u16,
    /// 开战倒计时扣减。
    pub countdown_loss: u32,
}

impl BattleGarden {
    /// 全队与角色专属部分相加。传入战斗名单的 S2 角色编号。
    pub fn bonuses_for(&self, role: u32) -> MemberBonuses {
        self.residents
            .iter()
            .fold(self.team, |total, r| match *r.effect {
                ChimeraEffect::Exclusive {
                    role: target,
                    member,
                    ..
                } if target == role => total.saturating_add(*member),
                _ => total,
            })
    }

    /// 角色触发的各条规则。相同专属奇美拉有多只时逐只计算。
    pub fn triggers_for(&self, role: u32) -> impl Iterator<Item = ChimeraTrigger> + '_ {
        self.residents.iter().filter_map(move |r| match *r.effect {
            ChimeraEffect::Exclusive {
                role: target,
                trigger,
                ..
            } if target == role => trigger,
            _ => None,
        })
    }
}

impl super::Garden {
    pub(super) fn bound_residents(&self) -> impl Iterator<Item = BattleChimera> + '_ {
        self.definition.s2_ids.iter().flat_map(|ids| {
            self.residents.iter().map(move |r| {
                let id = ids[r.id.index()];
                BattleChimera {
                    id,
                    stars: r.stars,
                    effect: data::chimera_effect(id, r.stars),
                }
            })
        })
    }
}

impl crate::traits::Traits {
    pub(super) fn active_residents(&self) -> impl Iterator<Item = BattleChimera> + '_ {
        self.garden()
            .filter(|garden| self.status(garden.definition.trait_id).active_threshold > 0)
            .into_iter()
            .flat_map(super::Garden::bound_residents)
    }

    pub(crate) fn battle_garden(&self, members: &[BattleMember]) -> Option<BattleGarden> {
        let garden = self.garden()?;
        let tier = self.status(garden.definition.trait_id).active_threshold;
        if tier == 0 || garden.residents.is_empty() || garden.definition.s2_ids.is_none() {
            return None;
        }
        let [speed, base, speed_per_star, damage_per_star] = data::chimera_squad(tier);
        let mut squad = BattleGarden {
            residents: Vec::with_capacity(garden.residents.len()),
            speed,
            damage_percent: base,
            team: MemberBonuses::ZERO,
            energy: 0,
            advance: 0,
            countdown_loss: 0,
        };
        for resident in garden.bound_residents() {
            let stars = u32::from(resident.stars);
            squad.speed = squad
                .speed
                .saturating_add(speed_per_star.saturating_mul(stars));
            squad.damage_percent = squad
                .damage_percent
                .saturating_add(damage_per_star.saturating_mul(stars));
            match *resident.effect {
                ChimeraEffect::Exclusive {
                    role,
                    team,
                    energy,
                    fielded_damage,
                    ..
                } => {
                    squad.team = squad.team.saturating_add(*team);
                    squad.energy = squad.energy.saturating_add(energy.into());
                    if fielded_damage != 0 && members.iter().any(|m| m.role == role) {
                        squad.team.damage = squad.team.damage.saturating_add(fielded_damage.into());
                    }
                }
                ChimeraEffect::Advance { percent, countdown } => {
                    squad.advance = squad.advance.saturating_add(percent);
                    squad.countdown_loss = squad.countdown_loss.saturating_add(countdown.into());
                }
                _ => {}
            }
            squad.residents.push(resident);
        }
        squad.team.damage = squad.team.damage.saturating_add(garden.release_damage);
        Some(squad)
    }
}
