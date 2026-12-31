//! 运营在开战时汇总静态修正。战斗端以实时进度、排名、行动值和命中结果求值。
//! 战后按 [ReportNeeds] 收集最终一次尝试的 [BattleStats]。

mod trailblaze;
pub use trailblaze::{ImplantTrigger, TrailblazeImplant, TrainRules};

/// 入战时一次计算的能量、行动提前、生命与一号位强度交换。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryRules {
    /// 入战恢复的能量占各自能量上限的百分数。
    pub opening_energy: u8,
    /// 入战固定能量，独立于按上限回复的部分。
    pub initial_energy: u16,
    pub action_advance: u8,
    pub hp_loss: u8,
    pub penalty_reduction: u8,
    pub front_from_back: u8,
    pub back_from_front: u8,
    /// 入场时幸运一击率达到 100% 后，角色与忆灵共享的额外幸运一击伤害。
    pub full_lucky_damage: u16,
    /// 开战时按小队实际总星数计算的风箭数量。
    pub wind_arrows: u16,
    /// 每根风箭的基础伤害倍数。
    pub wind_damage_multiplier: u8,
    /// 「更快，更幸运」的速度增幅与幸运一击率，单位为百分点。
    pub speed_boost: u8,
    pub lucky_boost: u8,
    /// 相邻两次发放之间的行动值，0 表示未启用。
    pub boost_interval: u8,
}

/// 受进度、伤害排名、出场人数和行动值影响的强度。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerRules {
    /// 关卡进度严格低于该百分数时生效。
    pub progress_limit: u8,
    pub early_power: u8,
    /// 当前伤害榜第一名额外获得的强度。
    pub leader_power: u8,
    pub crowd_threshold: u8,
    pub crowd_power: u8,
    pub initial_power: u8,
    pub power_decay: u8,
    pub other_power: u8,
}

/// 独立减伤按受伤倍率相乘。内部保留十亿分之一，复制战斗快照时可精确比较。
///
/// ```
/// use currency_wars_rules::investment::DamageReduction;
/// let a = DamageReduction::from_percent(4);
/// assert_eq!(a.combine(a).percent(), 7.84);
/// assert_eq!(a.combine(DamageReduction::from_percent(25)).damage_multiplier(), 0.72);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DamageReduction(u32);

impl DamageReduction {
    const SCALE: u64 = 1_000_000_000;
    pub const ZERO: Self = Self(0);

    /// 将同一来源已合计的百分数转换为减伤，最高 100%。
    pub const fn from_percent(percent: u16) -> Self {
        let capped = if percent > 100 { 100 } else { percent };
        Self(capped as u32 * 10_000_000)
    }

    /// 合并两个独立来源，先乘受伤倍率再转回减伤。
    pub const fn combine(self, other: Self) -> Self {
        let taken = (Self::SCALE - self.0 as u64) * (Self::SCALE - other.0 as u64);
        Self((Self::SCALE - (taken + Self::SCALE / 2) / Self::SCALE) as u32)
    }

    pub fn add_source(&mut self, percent: u16) {
        *self = self.combine(Self::from_percent(percent));
    }

    pub fn percent(self) -> f64 {
        f64::from(self.0) / 10_000_000.0
    }

    pub fn damage_multiplier(self) -> f64 {
        (Self::SCALE - u64::from(self.0)) as f64 / Self::SCALE as f64
    }
}

/// 存活目标的生命比例是否严格低于给定百分数。由调用方判断攻击者和触发时机。
///
/// ```
/// use currency_wars_rules::investment::below_health_threshold;
/// assert!(below_health_threshold(119, 1000, 12));
/// assert!(!below_health_threshold(120, 1000, 12));
/// assert!(!below_health_threshold(0, 1000, 12));
/// ```
pub fn below_health_threshold(remaining: u64, maximum: u64, percent: u8) -> bool {
    remaining > 0 && u128::from(remaining) * 100 < u128::from(maximum) * u128::from(percent)
}

/// 重锤比较当前生命，首领的伤害上限按最大生命计算。
#[derive(Clone, Copy, Debug)]
pub struct WaveTarget {
    pub current_hp: f64,
    pub max_hp: f64,
    pub boss: bool,
}

/// 「分解万物」的普通、特权两套参数。外层下标 0 为进阶，1 为特权。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dissolution {
    pub equipment: [u32; 2],
    pub extra_hits: u8,
    /// 每段额外真实伤害占目标生命上限的百分数。内层依次为普通、精英及首领。
    pub damage: [[u8; 2]; 2],
    pub reduction: [u8; 2],
}

impl Dissolution {
    /// 物质分解液触发后，返回同一目标额外受到的段数和每段真实伤害。
    pub fn extra_damage(&self, item: u32, max_hp: f64, elite_or_boss: bool) -> Option<(u8, f64)> {
        let tier = self.equipment.iter().position(|&id| id == item)?;
        let percent = self.damage[tier][usize::from(elite_or_boss)];
        Some((self.extra_hits, max_hp * f64::from(percent) / 100.0))
    }
}

/// 波次开场、伤害、额外真实伤害和幸运一击规则。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HitRules {
    /// 攻击后严格低于该生命百分数时斩杀。
    pub execute_below: u8,
    /// 重锤的基础伤害百分数及首领生命上限百分数。
    pub hammer_damage: u32,
    pub hammer_boss_cap: u8,
    /// 每波开始时命中最高生命上限敌人的基础伤害倍数。
    pub wave_damage_multiplier: u8,
    /// 命中目标受到的伤害增加百分数。
    pub wave_vulnerability: u8,
    pub delay_av: u8,
    pub delayed_damage: u8,
    /// 对低星敌人的额外真实伤害比例。
    pub lower_star_true_damage: u8,
    pub lucky_vulnerability: u8,
    /// 超额幸运的起算百分数和每超出一个百分点提供的伤害百分数。
    pub lucky_threshold: u8,
    pub excess_lucky_damage: u8,
    pub vulnerability_turns: u8,
    /// 队友攻击后，按当前榜首累计伤害结算的真实伤害百分数。
    pub leader_true_damage: u16,
    /// 每次消灭普通敌人时，按能量上限回复的百分数。
    pub kill_energy: u16,
    /// 每次消灭精英或首领时，按能量上限回复的百分数。
    pub elite_kill_energy: u16,
    /// 对敌伤害增幅计入该角色当前的伤害减免。
    pub defense_to_damage: bool,
    /// 以角色幸运一击率的该百分比判定闪避。
    pub lucky_dodge: u8,
}

/// 本场已激活的羁绊和对应投资提供的加成。战斗中的额外成员和受击次数由调用方按本场计数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TraitRules {
    /// 原伤害以外的列车伤害加成，单位为百分数。
    pub train_bonus: u16,
    /// 能量羁绊充满后额外激活终结技的次数。
    pub extra_ultimates: u8,
    /// 入战时已在场的非角色成员提供的召唤力。
    pub summon_power: u16,
    /// 战斗端新增的每名非角色成员提供的召唤力。
    pub power_per_companion: u8,
    /// 反击王每次受击增加的反伤倍率百分数和层数上限。
    pub reflection_per_hit: u8,
    pub reflection_limit: u8,
}

impl TraitRules {
    /// 当前列车撞击的总倍率，包含全速开拓的增幅。返回 5.0 表示 500%。
    pub fn train_multiplier(&self, train: &TrainRules) -> f64 {
        self.train_damage(train.base_multiplier())
    }

    /// 将全速开拓作用于列车本次的原伤害。
    pub fn train_damage(&self, damage: f64) -> f64 {
        damage * (1. + f64::from(self.train_bonus) / 100.)
    }
    /// 只传入未计入开战快照的额外成员数。
    pub fn total_summon_bonus(&self, extra_companions: u16) -> u16 {
        self.summon_power
            .saturating_add(extra_companions.saturating_mul(self.power_per_companion.into()))
    }
    /// 从战斗开始到本次受击为止，反击王获得的反伤倍率增量。
    pub fn reflection_bonus(&self, hits: u32) -> u16 {
        u16::from(self.reflection_per_hit) * hits.min(self.reflection_limit.into()) as u16
    }
}

/// 本场的全队加成和战斗规则。百分数 1 表示 1%。
///
/// ```
/// use currency_wars_rules::investment::{InvestmentBonuses, PowerRules};
/// let bonus = InvestmentBonuses {
///     power: PowerRules { progress_limit: 50, early_power: 40, leader_power: 25, ..Default::default() },
///     ..Default::default()
/// };
/// assert_eq!(bonus.power_at(49.9, true), 65);
/// assert_eq!(bonus.power_at(50.0, true), 25);
/// assert_eq!(bonus.power_at(50.0, false), 0);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InvestmentBonuses {
    /// 全队前后台强度加成，单位为百分数。
    pub team_power: u16,
    /// 全队速度增幅。
    pub speed: u16,
    /// 全队伤害减免。
    pub damage_reduction: DamageReduction,
    /// 队伍百分数，前后台分项与 team_power 相加。
    pub front_power: u16,
    pub back_power: u16,
    pub hp: u16,
    pub damage: u8,
    pub lucky_chance: u16,
    pub lucky_damage: u16,
    /// 欢愉激活后阿哈的伤害增幅。
    pub aha_damage: u8,
    pub entry: EntryRules,
    pub power: PowerRules,
    pub hit: HitRules,
    pub traits: TraitRules,
}

impl InvestmentBonuses {
    /// 从战斗开始到当前累计消耗的行动值达到门槛时获得的伤害增幅。
    pub fn damage_at(&self, elapsed_av: f64) -> u8 {
        if elapsed_av >= f64::from(self.hit.delay_av) {
            self.damage.saturating_add(self.hit.delayed_damage)
        } else {
            self.damage
        }
    }
    /// 将队伍、角色个人及其他来源的减伤合并为最终减伤。
    pub fn effective_reduction(
        &self,
        member: MemberBonuses,
        other: DamageReduction,
    ) -> DamageReduction {
        self.damage_reduction
            .combine(member.damage_reduction)
            .combine(other)
    }

    /// 战斗中按当前行动值和角色最终伤害减免算队伍提供的伤害增幅。
    /// `reduction` 已包含队伍伤害减免，单位为百分点。
    pub fn damage_with_reduction(&self, elapsed_av: f64, reduction: f64) -> f64 {
        let extra = if self.hit.defense_to_damage {
            reduction
        } else {
            0.0
        };
        f64::from(self.damage_at(elapsed_av)) + extra
    }

    /// 敌人攻击时，用角色当前的幸运一击率判定本次受伤。概率和幸运一击率均用百分数。
    /// 仅概率介于 0 和 100 之间时调用 `roll`，随机源返回 [0, 1) 内的数。
    pub fn damage_after_lucky_dodge(
        &self,
        damage: f64,
        lucky_chance: f64,
        roll: impl FnOnce() -> f64,
    ) -> f64 {
        let chance = lucky_chance * f64::from(self.hit.lucky_dodge) / 10_000.0;
        if damage > 1.0 && (chance >= 1.0 || chance > 0.0 && roll() < chance) {
            1.0
        } else {
            damage
        }
    }

    /// 取「更快，更幸运」下一名受益角色的名单下标及其与忆灵共享的加成。
    /// `speeds` 按固定名单顺序排列，速度非正表示当前无法选取。入场选速度最高者，同速取前者。
    /// 此后每个间隔从未获得者中随机选一名，`below(n)` 返回 0..n 的下标。
    /// 发放后将下标加入 `granted`，跨过多个间隔时可用同一行动值继续调用。
    ///
    /// ```
    /// use currency_wars_rules::investment::{EntryRules, InvestmentBonuses};
    /// let rules = InvestmentBonuses {
    ///     entry: EntryRules { speed_boost: 8, lucky_boost: 12, boost_interval: 20, ..Default::default() },
    ///     ..Default::default()
    /// };
    /// let speeds = [100., 130., 110.];
    /// let (first, bonus) = rules.next_speed_boost(0., &speeds, &[], |_| unreachable!()).unwrap();
    /// assert_eq!((first, bonus.speed, bonus.lucky_chance), (1, 8, 12));
    /// assert!(rules.next_speed_boost(19., &speeds, &[first], |_| unreachable!()).is_none());
    /// let (next, _) = rules.next_speed_boost(20., &speeds, &[first], |n| n - 1).unwrap();
    /// assert_eq!(next, 2);
    /// assert!(rules.next_speed_boost(60., &speeds, &[first, next, 0], |_| unreachable!()).is_none());
    /// ```
    pub fn next_speed_boost(
        &self,
        elapsed_av: f64,
        speeds: &[f64],
        granted: &[usize],
        below: impl FnOnce(usize) -> usize,
    ) -> Option<(usize, MemberBonuses)> {
        let interval = self.entry.boost_interval;
        if interval == 0 || elapsed_av < granted.len() as f64 * f64::from(interval) {
            return None;
        }
        let mut eligible = (0..speeds.len()).filter(|&i| speeds[i] > 0.0 && !granted.contains(&i));
        let index = if granted.is_empty() {
            eligible
                .rev()
                .max_by(|&i, &j| speeds[i].total_cmp(&speeds[j]))?
        } else {
            match eligible.clone().count() {
                0 => return None,
                1 => eligible.next()?,
                n => eligible.nth(below(n))?,
            }
        };
        Some((
            index,
            MemberBonuses {
                speed: self.entry.speed_boost.into(),
                lucky_chance: self.entry.lucky_boost.into(),
                ..MemberBonuses::ZERO
            },
        ))
    }

    /// 按本次攻击实际造成的伤害计算一次追加真实伤害。
    pub fn extra_true_damage(&self, source_stars: u8, target_stars: u8, damage: f64) -> f64 {
        if source_stars > target_stars {
            damage * f64::from(self.hit.lower_star_true_damage) / 100.0
        } else {
            0.0
        }
    }

    /// 「爆仓」在小队成员攻击结算后检查目标。
    pub fn should_execute(&self, current_hp: u64, max_hp: u64) -> bool {
        below_health_threshold(current_hp, max_hp, self.hit.execute_below)
    }

    /// 每波开场重锤命中当前生命最高的存活敌人，同值取前者。返回目标下标和伤害。
    pub fn hammer_strike(&self, base_damage: f64, enemies: &[WaveTarget]) -> Option<(usize, f64)> {
        if self.hit.hammer_damage == 0 {
            return None;
        }
        let (index, enemy) = enemies
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, target)| target.current_hp > 0.0)
            .max_by(|a, b| a.1.current_hp.total_cmp(&b.1.current_hp))?;
        let damage = base_damage * f64::from(self.hit.hammer_damage) / 100.0;
        let capped = if enemy.boss {
            damage.min(enemy.max_hp * f64::from(self.hit.hammer_boss_cap) / 100.0)
        } else {
            damage
        };
        Some((index, capped))
    }

    /// 返回波次开场打击的目标下标、基础伤害和易伤百分数。同上限取首个。
    pub fn wave_strike(&self, base_damage: f64, enemy_max_hp: &[f64]) -> Option<(usize, f64, u8)> {
        if self.hit.wave_damage_multiplier == 0 {
            return None;
        }
        let (target, _) = enemy_max_hp
            .iter()
            .enumerate()
            .rev()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((
            target,
            base_damage * f64::from(self.hit.wave_damage_multiplier),
            self.hit.wave_vulnerability,
        ))
    }
    /// 根据此刻的关卡进度与伤害榜位置计算成员前后台强度加成。
    pub fn power_at(&self, progress_percent: f64, damage_leader: bool) -> u16 {
        self.team_power
            .saturating_add(if progress_percent < f64::from(self.power.progress_limit) {
                u16::from(self.power.early_power)
            } else {
                0
            })
            .saturating_add(if damage_leader {
                u16::from(self.power.leader_power)
            } else {
                u16::from(self.power.other_power)
            })
    }
    /// 实时队伍强度百分数，包含进度、伤害排名、在场角色与忆灵总数、已消耗行动值。
    /// 角色专属及前后台分项由调用方另加。
    pub fn power_during(
        &self,
        progress_percent: f64,
        damage_leader: bool,
        present: usize,
        elapsed_av: f64,
    ) -> f64 {
        let crowd = if present > usize::from(self.power.crowd_threshold) {
            self.power.crowd_power
        } else {
            0
        };
        let remaining = (f64::from(self.power.initial_power)
            - elapsed_av.max(0.0) * f64::from(self.power.power_decay))
        .max(0.0);
        f64::from(self.power_at(progress_percent, damage_leader)) + f64::from(crowd) + remaining
    }
    /// 用入战时前后台一号位的原始强度同时计算两侧增量，忆灵跟随所属角色。
    pub fn first_slot_power(&self, front: Option<f64>, back: Option<f64>) -> (f64, f64) {
        match (front, back) {
            (Some(f), Some(b)) => (
                b * f64::from(self.entry.front_from_back) / 100.,
                f * f64::from(self.entry.back_from_front) / 100.,
            ),
            _ => (0., 0.),
        }
    }
    /// 幸运一击结算后，给本次受击目标施加的易伤百分数与持续回合。
    pub fn after_lucky_hit(&self) -> Option<(u8, u8)> {
        (self.hit.vulnerability_turns != 0)
            .then_some((self.hit.lucky_vulnerability, self.hit.vulnerability_turns))
    }
    /// 超额幸运按当前总幸运一击率计算。每次伤害判定时将返回值与入战加成相加。
    /// 输入和返回值都用百分数，保留不足一个百分点的部分。
    pub fn excess_lucky_damage(&self, total_chance: f64) -> f64 {
        (total_chance - f64::from(self.hit.lucky_threshold)).max(0.)
            * f64::from(self.hit.excess_lucky_damage)
    }

    /// 入战时合并队伍、成员和其他来源的幸运一击率，固定角色与忆灵的入战加成。
    /// `other_chance` 使用百分数，只传投资以外的来源。
    pub fn lucky_damage_on_entry(&self, member: MemberBonuses, other_chance: f64) -> u16 {
        let chance = other_chance + f64::from(self.lucky_chance) + f64::from(member.lucky_chance);
        let damage = self.lucky_damage.saturating_add(member.lucky_damage);
        if chance >= 100.0 {
            damage.saturating_add(self.entry.full_lucky_damage)
        } else {
            damage
        }
    }

    /// 每消灭一名敌人，根据敌人类型和成员能量上限计算该成员获得的能量。
    pub fn energy_on_kill(&self, maximum: f64, elite_or_boss: bool) -> f64 {
        let percent = if elite_or_boss {
            self.hit.elite_kill_energy
        } else {
            self.hit.kill_energy
        };
        maximum * f64::from(percent) / 100.0
    }

    /// 在一次攻击结束时取当前伤害榜第一名，计算对攻击目标追加的真实伤害。
    pub fn leader_true_damage(&self, attacker_is_leader: bool, leader_damage: f64) -> f64 {
        if attacker_is_leader {
            0.
        } else {
            leader_damage * f64::from(self.hit.leader_true_damage) / 100.0
        }
    }

    /// 开战时逐箭返回存活敌人中的目标下标与风属性伤害。每次取下一箭时重新读取存活人数。
    /// `below(n)` 等概率返回 `0..n` 中的下标。没有目标时结束本轮。
    ///
    /// ```
    /// use currency_wars_rules::investment::{EntryRules, InvestmentBonuses};
    /// let rules = InvestmentBonuses {
    ///     entry: EntryRules { wind_arrows: 3, wind_damage_multiplier: 16, ..Default::default() },
    ///     ..Default::default()
    /// };
    /// let mut alive = [2, 1, 0].into_iter();
    /// let hits = rules.wind_volley(100., || alive.next().unwrap_or(0), |n| n - 1);
    /// assert!(hits.eq([(1, 1600.), (0, 1600.)]));
    /// ```
    pub fn wind_volley(
        &self,
        base_damage: f64,
        mut living: impl FnMut() -> usize,
        mut below: impl FnMut(usize) -> usize,
    ) -> impl Iterator<Item = (usize, f64)> {
        let damage = base_damage * f64::from(self.entry.wind_damage_multiplier);
        (0..self.entry.wind_arrows)
            .map_while(move |_| {
                let count = living();
                (count > 0).then(|| (if count == 1 { 0 } else { below(count) }, damage))
            })
            .fuse()
    }

    /// 进入战斗时的固定能量与按上限回复量之和。
    pub fn energy_on_entry(&self, maximum: f64) -> f64 {
        f64::from(self.entry.initial_energy)
            + maximum * f64::from(self.entry.opening_energy) / 100.0
    }
}

/// 成员的投资、光环、装备与羁绊加成。星魂以阶计，强度余数以基点计。全队部分见 [InvestmentBonuses]。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemberBonuses {
    pub eidolon_bonus: u8,
    /// 生命增幅。
    pub hp: u16,
    /// 终结技伤害增幅，与通用伤害增幅分别记录。
    pub ultimate_damage: u16,
    /// 普攻伤害增幅，与通用增伤分别记录。
    pub basic_damage: u16,
    /// 战技伤害增幅，与通用增伤分别记录。
    pub skill_damage: u16,
    /// 持续伤害增幅。
    pub dot_damage: u16,
    /// 击破伤害增幅。
    pub break_damage: u16,
    /// 治疗强度。
    pub healing: u16,
    /// 护盾强度。
    pub shield: u16,
    /// 强度不足一个百分点的余数，单位为基点，100 基点为 1%。
    pub power_basis_points: u8,
    /// 独立于伤害增幅的原伤害额外百分比。100 表示造成原伤害的两倍。
    pub original_damage_bonus: u16,
    /// 前后台共用强度，分别与对应位置的额外强度相加。
    pub power: u16,
    pub front_power: u16,
    pub back_power: u16,
    pub speed: u16,
    pub damage_reduction: DamageReduction,
    pub damage: u32,
    pub lucky_chance: u16,
    pub lucky_damage: u16,
}

impl MemberBonuses {
    /// 在静态效果定义里把未指定的加成设为零。
    pub const ZERO: Self = Self {
        eidolon_bonus: 0,
        hp: 0,
        ultimate_damage: 0,
        basic_damage: 0,
        skill_damage: 0,
        dot_damage: 0,
        break_damage: 0,
        healing: 0,
        shield: 0,
        power_basis_points: 0,
        original_damage_bonus: 0,
        power: 0,
        front_power: 0,
        back_power: 0,
        speed: 0,
        damage_reduction: DamageReduction::ZERO,
        damage: 0,
        lucky_chance: 0,
        lucky_damage: 0,
    };

    /// 在账号已有星魂上加上本场增益，最高六阶。
    pub fn effective_eidolon(&self, owned: u8) -> u8 {
        owned.saturating_add(self.eidolon_bonus).min(6)
    }

    /// 按基点生成前后台共用强度。整数和余数一起在 65535.99% 封顶。
    ///
    /// ```
    /// use currency_wars_rules::investment::MemberBonuses;
    /// let power = MemberBonuses::from_power_basis_points(150);
    /// assert_eq!((power.power, power.power_basis_points), (1, 50));
    /// let capped = MemberBonuses::from_power_basis_points(u32::MAX);
    /// assert_eq!((capped.power, capped.power_basis_points), (u16::MAX, 99));
    /// assert_eq!(capped.saturating_add(power), capped);
    /// ```
    pub const fn from_power_basis_points(points: u32) -> Self {
        const MAX: u32 = u16::MAX as u32 * 100 + 99;
        let points = if points > MAX { MAX } else { points };
        Self {
            power: (points / 100) as u16,
            power_basis_points: (points % 100) as u8,
            ..Self::ZERO
        }
    }

    /// 追加整数百分点，保留已有基点并按共用强度上限封顶。
    ///
    /// ```
    /// use currency_wars_rules::investment::MemberBonuses;
    /// let mut bonuses = MemberBonuses::from_power_basis_points(6_553_450);
    /// bonuses.add_power_percent(1);
    /// assert_eq!((bonuses.power, bonuses.power_basis_points), (65535, 50));
    /// bonuses.add_power_percent(1);
    /// assert_eq!((bonuses.power, bonuses.power_basis_points), (65535, 99));
    /// ```
    pub const fn add_power_percent(&mut self, percent: u16) {
        *self = self.saturating_add(Self {
            power: percent,
            ..Self::ZERO
        });
    }

    /// 合并成员加成。强度满 100 基点进位，减伤按独立来源乘算，其余数值做饱和加法。
    ///
    /// ```
    /// use currency_wars_rules::investment::MemberBonuses;
    /// let gear = MemberBonuses { power: 30, speed: 20, eidolon_bonus: 1, power_basis_points: 75, ..MemberBonuses::ZERO };
    /// let aura = MemberBonuses {
    ///     hp: 15, power_basis_points: 50, basic_damage: 12, skill_damage: 24, ..MemberBonuses::ZERO
    /// };
    /// let total = gear.saturating_add(aura);
    /// assert_eq!((total.power, total.power_basis_points, total.speed), (31, 25, 20));
    /// assert_eq!((total.eidolon_bonus, total.hp), (1, 15));
    /// assert_eq!((total.basic_damage, total.skill_damage), (12, 24));
    /// ```
    pub const fn saturating_add(self, other: Self) -> Self {
        let power = Self::from_power_basis_points(
            (self.power as u32 + other.power as u32) * 100
                + self.power_basis_points as u32
                + other.power_basis_points as u32,
        );
        Self {
            eidolon_bonus: self.eidolon_bonus.saturating_add(other.eidolon_bonus),
            power: power.power,
            hp: self.hp.saturating_add(other.hp),
            ultimate_damage: self.ultimate_damage.saturating_add(other.ultimate_damage),
            basic_damage: self.basic_damage.saturating_add(other.basic_damage),
            skill_damage: self.skill_damage.saturating_add(other.skill_damage),
            dot_damage: self.dot_damage.saturating_add(other.dot_damage),
            break_damage: self.break_damage.saturating_add(other.break_damage),
            healing: self.healing.saturating_add(other.healing),
            shield: self.shield.saturating_add(other.shield),
            power_basis_points: power.power_basis_points,
            original_damage_bonus: self
                .original_damage_bonus
                .saturating_add(other.original_damage_bonus),
            front_power: self.front_power.saturating_add(other.front_power),
            back_power: self.back_power.saturating_add(other.back_power),
            speed: self.speed.saturating_add(other.speed),
            damage_reduction: self.damage_reduction.combine(other.damage_reduction),
            damage: self.damage.saturating_add(other.damage),
            lucky_chance: self.lucky_chance.saturating_add(other.lucky_chance),
            lucky_damage: self.lucky_damage.saturating_add(other.lucky_damage),
        }
    }
}

/// 开战时需要记录的战斗统计。已领取的单次奖励会在下场开战时移除对应需求。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReportNeeds {
    /// 普通战的 4035 生命刺客需要统计实际扣血的攻击次数。
    pub assassin_attacks: bool,
    /// 场上有人携带红烧狮子头，需要回传生命成长次数。
    pub meatball_hits: bool,
    /// 列车强化「燃料」需要统计撞击次数。
    pub train_strikes: bool,
    /// 本场是否需要汇报战技点奖券金币。
    pub ticket_gold: bool,
    /// 击杀计数，用于战后抽取掉落。
    pub kills: bool,
    /// 是否有人倒下。
    pub any_knockout: bool,
    /// 伤害为零的人数。
    pub zero_damage_members: bool,
    /// 结束时剩余的完整行动值。
    pub remaining_av: bool,
    /// 本场达到过的最高前台或后台强度。
    pub peak_power: bool,
}

impl ReportNeeds {
    /// 无统计需求时可省略战果中的统计块。
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// 最终一次尝试的战斗统计。零伤害人数按实际进入伤害统计的成员计算。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct BattleStats {
    /// 小队生命刺客触发扣血的攻击次数。多段和群攻按一次攻击计一次。
    pub assassin_attacks: u32,
    /// 红烧狮子头因受击或消耗生命实际增长的次数，每场最多 20。
    pub meatball_hits: u8,
    /// 最终尝试中列车实际完成的撞击次数，每次全体攻击计一次。
    pub train_strikes: u32,
    /// 最终尝试中所有战技点奖券实际抽到的金币总数。
    pub ticket_gold: u32,
    pub kills: u16,
    pub any_knockout: bool,
    pub zero_damage_members: u8,
    /// 战斗结束剩余的完整行动值，超时取 0。
    pub remaining_av: u32,
    /// 本场任一我方成员达到过的最高前台或后台强度。
    pub peak_power: u32,
}
