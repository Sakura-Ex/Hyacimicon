//! 光环附带的战斗规则。战斗适配从参战者读取，临时计数由一次战斗持有。
/// 战斗签发时的规则快照。用图鉴编号和本场单位定位来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightPayload {
    /// 光环编号。
    pub source: super::SpotlightId,
    /// 本场上阵的角色实例。
    pub holder: crate::UnitId,
    /// 传递给战斗的动态规则。
    pub rule: BattleSpotlight,
}

/// 由光环携带者触发的战斗规则。属性以百分点表示，静态加成已计入成员属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleSpotlight {
    /// 伤害结算后追加一次真实伤害，跳过该追加伤害自身。
    SoulStrike {
        /// 追加真实伤害占原次结算伤害的百分比。
        percent: u8,
    },
    /// 每个自身回合开始时承受基于生命上限的固定风属性附加伤害。
    WindEye {
        /// 回合开始时固定风伤占本人生命上限的百分比。
        max_hp_percent: u8,
    },
    /// 效果随名单的借用羁绊传入。
    Savior,
    /// 生命降至阈值以下时回满、激活终结技、获得额外回合并叠加增伤。
    SitUps {
        /// 剩余生命百分比严格低于此值时触发。
        below_percent: u8,
        /// 每次触发时为本场累加的增伤百分点。
        damage_per_trigger: u8,
        /// 一场战斗内允许触发的总次数。
        limit: u8,
    },
    /// 战斗中把实时幸运一击率的百分点转为等量额外幸运一击伤害。
    LuckyHero,
    /// 主角每次施放终结技后延长战斗倒计时，触发上限按本场计算。
    Gravity {
        /// 触发一次为倒计时增加的行动值。
        action_value: u8,
        /// 本场前多少次终结技可以延长倒计时。
        limit: u8,
    },
    /// 主角每完成指定次数的行动就提前行动。
    SunStride {
        /// 每触发一次所需完成的主角行动次数。
        interval: u8,
        /// 每次触发时主角行动提前的百分比。
        advance: u8,
    },
    /// 无法恢复能量。强度和增伤已在名单中结算。
    NoEnergyRecovery,
    /// 主角行动后全队叠加增伤。
    Motivator {
        /// 每次主角行动后全队增加的伤害百分点。
        damage_per_action: u8,
        /// 本场可累计的行动层数上限。
        limit: u8,
    },
    /// 独立锁定改件。常驻速度和材料加成已计入成员属性。
    Boots {
        /// 锁定在独立改件位的靴履改件。
        implant: SpotlightImplant,
        /// 每回合额外叠加的速度百分点。
        speed_per_turn: u8,
    },
    /// 主角攻击附加脆弱。全队攻击虚弱目标时额外增伤。
    FragileKiller {
        /// 目标进入脆弱状态后受到伤害的增幅百分点。
        vulnerability: u8,
        /// 全队对虚弱目标的额外增伤百分点。
        team_damage_vs_weak: u8,
    },
    /// 主角在场时使敌人虚弱，并提高脆弱目标受到的伤害。已按费用换算。
    WeakHunter {
        /// 敌人进入虚弱状态后的伤害降低百分点，已计入主角费用。
        weakness: u8,
        /// 脆弱目标受到伤害的额外增幅百分点，已计入主角费用。
        vulnerability_vs_fragile: u8,
    },
    /// 主角向我方目标施放技能时，为该目标提供限时加成。
    Inspire {
        /// 受益角色获得的前台强度百分点。
        front_power: u8,
        /// 受益角色获得的减伤百分点。
        damage_reduction: u8,
        /// 本次加成持续的回合数。
        turns: u8,
    },
    /// 入场激活终结技。全队增伤已计入成员属性。
    OpeningUltimate,

    /// 主角的锁定改件。强度、原伤害倍率已计入成员属性。
    Collector(SpotlightImplant),
    /// 消耗战技点时按权重抽取一次，金币汇入本场战果。
    SkillLottery {
        /// 提供奖池的锁定改件。
        implant: SpotlightImplant,
        /// 按抽取顺序排列的四组相对权重与奖项。
        prizes: [(u8, TicketPrize); 4],
    },
    /// 每次终结技后逐个随机选择敌方单体，造成火属性攻击力伤害。
    UltimateFire {
        /// 首次施放终结技后发射的火球数。
        first: u8,
        /// 每多施放一次终结技增加的火球数。
        additional_per_cast: u8,
        /// 每枚火球伤害使用的攻击力百分比。
        attack_percent: u16,
    },
    /// 累计自身持续伤害，触发后全体敌人分摊冰伤。阈值与伤害以基础伤害百分比表示。
    Frost {
        /// 首次触发所需的持续伤害总量，以基础伤害的百分比表示。
        threshold: u16,
        /// 首次触发由全体敌人分摊的冰伤总量，以基础伤害的百分比表示。
        damage: u16,
        /// 每次触发后提高的门槛百分点。
        threshold_step: u16,
        /// 每次触发后提高的冰伤倍率百分点。
        damage_step: u16,
    },
    /// 阿哈时刻开始时获得笑点。常驻速度已计入成员属性。
    AhaMoment {
        /// 每次阿哈时刻开始时获得的笑点数。
        punchlines: u8,
    },
    /// 召唤忆灵时主角和自身忆灵同步提高前后台强度。常驻强度已计入成员属性。
    Memosprite {
        /// 每次召唤为主角与自身忆灵增加的前后台强度百分点。
        power_per_summon: u8,
        /// 为真时计入全队的召唤，否则仅计主角的召唤。
        team_summons: bool,
    },
    /// 触发击破效果后累加击破伤害增幅。
    Breaker {
        /// 弱点击破效率加成百分点。
        efficiency: u8,
        /// 每次击破额外叠加的击破伤害百分点。
        damage_per_break: u8,
        /// 本场击破增伤的层数上限。
        limit: u8,
    },
    /// 普攻期间增加连击率，普攻后叠加速度和伤害。自动战斗优先普攻。
    BasicCombo {
        /// 普攻时每层增加的连击率百分点。
        combo_chance: u8,
        /// 连击率加成是否随普攻次数叠加。
        stack_combo: bool,
        /// 普攻后每层增加的速度百分点。
        speed: u8,
        /// 普攻后每层增加的伤害百分点。
        damage: u8,
        /// 普攻加成的层数上限。
        limit: u8,
        /// 自动战斗是否优先选择普攻。
        prefer_basic: bool,
    },
    /// 施加负面状态时附加解构。目标受伤后按本次伤害追加真实伤害。
    Deconstruction {
        /// 解构追加真实伤害占本次受伤数值的百分比。
        true_damage: u8,
    },
    /// 实时速度每满 100，前后台强度各提高 6%。常驻速度已计入成员属性。
    Turbo,
    /// 实时前台强度增幅额外提高 40%。常驻前台强度已计入成员属性。
    FrontExpert,
    /// 实时后台强度增幅额外提高 40%。常驻后台强度已计入成员属性。
    BackExpert,
    /// 分摊其他前台队友所受伤害。仅本人死亡免行动值惩罚。
    Guardian {
        /// 从其他前台队友承受的伤害中分摊的百分比。
        front_share: u8,
        /// 主角本人阵亡时是否免除行动值惩罚。
        ignore_own_death_penalty: bool,
    },
    /// 实时速度增幅的额外放大比例。
    SpeedExpert {
        /// 相对实时速度增幅再提高的百分比。
        amplification: u8,
    },
    /// 非真实攻击的最终伤害固定为 1 点。
    Torch,
    /// 被主角提前行动的角色整场获得一次增伤。
    Stimulant {
        /// 队友被提前行动后获得的整场增伤百分点。
        damage: u8,
        /// 同一队友多次受益能否重复叠加。
        stackable: bool,
    },
    /// 攻击后按剩余生命百分比严格小于阈值斩杀，对所有敌人有效。
    Reaper {
        /// 攻击后按敌人剩余生命百分比判断斩杀，等于此值时保留目标。
        below_percent: u8,
    },
    /// 师父的当前上阵实例。借用效果见 BattleMember::borrowed_traits。
    Apprentice {
        /// 当前生效的师父实例，本场缺少合格师父时为 `None`。
        mentor: Option<crate::UnitId>,
    },
    /// 行动后判定行动提前。第二档将 KO 值累积量翻倍。
    JointFollowUp {
        /// 行动后触发提前的概率，单位为百分比。
        chance: u8,
        /// 触发后行动提前的百分比。
        advance: u8,
        /// 该档位的 KO 值累计倍率，1 表示原值。
        ko_multiplier: u8,
    },
}

/// 由主角光环提供的锁定改件，判定时使用游戏定义编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SpotlightImplant {
    /// 刀具收藏家的前台改件。
    StarBlade = 353001,
    /// 靴履收藏家的速度改件。
    AntiGravityBoots = 353003,
    /// 枪炮收藏家的后台改件。
    OrbitalCannon = 353002,
    /// 消耗战技点时抽奖的改件。
    SkillTicket = 353004,
}

/// 战技点奖券的一次奖励。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketPrize {
    /// 普攻和战技伤害增幅，持续到主角下回合开始。
    BasicAndSkillDamage(u8),
    /// 立即获得战技点和额外回合。
    ExtraTurns {
        /// 立即获得的战技点数。
        points: u8,
        /// 追加的回合数。
        turns: u8,
    },
    /// 需要累计到本次有效战果中的金币数。
    Gold(u8),
}

/// 仰卧起坐触发后的本场状态。计数和总增伤替换上次结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SitUpEffect {
    /// 含本次在内的已触发次数，下次检查时传回。
    pub triggers: u8,
    /// 生效后的目标生命值，按检查时的生命上限确定。
    pub restore_hp_to: u64,
    /// 本次触发是否激活终结技。
    pub activate_ultimate: bool,
    /// 本次获得的额外回合数。
    pub extra_turns: u8,
    /// 本场累计增伤百分点。
    pub total_damage_bonus: u16,
}

fn percent_of(value: u64, rate: u8) -> u64 {
    (u128::from(value) * u128::from(rate) / 100).min(u128::from(u64::MAX)) as u64
}

impl BattleSpotlight {
    /// 灵魂打击者追加的真实伤害。传入原次结算值和该次伤害是否由本效果产生。
    pub fn extra_true_damage(self, original: u64, from_soul_strike: bool) -> u64 {
        match self {
            Self::SoulStrike { percent } if !from_soul_strike => percent_of(original, percent),
            _ => 0,
        }
    }

    /// 风眼骑士回合开始时本人承受的固定风属性附加伤害。
    pub fn turn_start_wind_damage(self, max_hp: u64) -> u64 {
        match self {
            Self::WindEye { max_hp_percent } => percent_of(max_hp, max_hp_percent),
            _ => 0,
        }
    }

    /// 在本次生命值下降后、判定阵亡前调用。触发次数按本场已完成的次数传入。
    ///
    /// ```
    /// use run_core::spotlight::BattleSpotlight;
    /// let rule = BattleSpotlight::SitUps { below_percent: 30, damage_per_trigger: 30, limit: 3 };
    /// assert!(rule.sit_up(30, 100, 0).is_none());
    /// let effect = rule.sit_up(29, 100, 1).unwrap();
    /// assert_eq!((effect.restore_hp_to, effect.total_damage_bonus), (100, 60));
    /// ```
    pub fn sit_up(self, hp_after: u64, max_hp: u64, previous: u8) -> Option<SitUpEffect> {
        let Self::SitUps {
            below_percent,
            damage_per_trigger,
            limit,
        } = self
        else {
            return None;
        };
        if previous >= limit
            || u128::from(hp_after) * 100 >= u128::from(max_hp) * u128::from(below_percent)
        {
            return None;
        }
        let triggers = previous + 1;
        Some(SitUpEffect {
            triggers,
            restore_hp_to: max_hp,
            activate_ultimate: true,
            extra_turns: 1,
            total_damage_bonus: u16::from(triggers) * u16::from(damage_per_trigger),
        })
    }

    /// 输入含常驻加成的实时幸运一击率（百分点），结果替换上次的额外伤害加成。
    pub fn extra_lucky_damage(self, lucky_chance: f64) -> f64 {
        if self == Self::LuckyHero {
            lucky_chance.max(0.0)
        } else {
            0.0
        }
    }

    /// 这次终结技带来的额外行动值。次数从 1 开始，重开从头计算。
    pub fn ultimate_extension(self, cast: u32) -> u8 {
        match self {
            Self::Gravity {
                action_value,
                limit,
            } if (1..=u32::from(limit)).contains(&cast) => action_value,
            _ => 0,
        }
    }
    /// 主角第几次行动结束后获得的行动提前比例，单位为百分点。
    pub fn advance_after_action(self, completed: u32) -> u8 {
        match self {
            Self::SunStride { interval, advance }
                if completed != 0 && interval != 0 && completed.is_multiple_of(interval.into()) =>
            {
                advance
            }
            _ => 0,
        }
    }
    /// 本场截至当前行动次数提供的全队增伤总量，单位为百分点。
    pub fn team_damage_after_actions(self, completed: u32) -> u16 {
        match self {
            Self::Motivator {
                damage_per_action,
                limit,
            } => u16::from(damage_per_action) * u16::from(completed.min(limit.into()) as u8),
            _ => 0,
        }
    }

    /// 输入包含常驻加速，排除本次放大的速度增幅百分点。返回额外增幅。
    pub fn extra_speed(self, speed_bonus: f64) -> f64 {
        match self {
            Self::SpeedExpert { amplification } => speed_bonus * f64::from(amplification) / 100.0,
            _ => 0.0,
        }
    }

    /// 攻击结算时处理薪火相传。真实伤害保留原值。
    pub fn attack_damage(self, damage: u64, true_damage: bool) -> u64 {
        if matches!(self, Self::Torch) && !true_damage && damage > 0 {
            1
        } else {
            damage
        }
    }

    /// 「收割者」在光环携带者攻击结算后检查目标。
    pub fn executes(self, remaining: u64, maximum: u64) -> bool {
        let Self::Reaper { below_percent } = self else {
            return false;
        };
        currency_wars_rules::investment::below_health_threshold(remaining, maximum, below_percent)
    }

    /// 返回当前额外的（前台强度、后台强度）百分点。速度取实时最终值。
    /// 输入强度增幅包含光环常驻部分，排除本方法上次的返回值。每次更新替换旧值。
    ///
    /// ```
    /// use run_core::spotlight::BattleSpotlight;
    /// assert_eq!(BattleSpotlight::Turbo.extra_power(150.0, 0.0, 0.0), (6.0, 6.0));
    /// assert_eq!(BattleSpotlight::FrontExpert.extra_power(150.0, 40.0, 0.0), (16.0, 0.0));
    /// ```
    pub fn extra_power(self, speed: f64, front_bonus: f64, back_bonus: f64) -> (f64, f64) {
        match self {
            Self::Turbo => {
                let bonus = (speed.max(0.0) / 100.0).floor() * 6.0;
                (bonus, bonus)
            }
            Self::FrontExpert => (front_bonus * 0.4, 0.0),
            Self::BackExpert => (0.0, back_bonus * 0.4),
            _ => (0.0, 0.0),
        }
    }

    /// 当前光环的奖券结果。输入为 0 到 99 的均匀抽样，越界或其他光环返回 None。
    ///
    /// ```
    /// use run_core::spotlight::BattleSpotlight;
    /// assert_eq!(BattleSpotlight::OpeningUltimate.ticket_prize(0), None);
    /// ```
    pub fn ticket_prize(self, mut roll: u8) -> Option<TicketPrize> {
        let Self::SkillLottery { prizes, .. } = self else {
            return None;
        };
        if roll >= 100 {
            return None;
        }
        for (weight, prize) in prizes {
            if roll < weight {
                return Some(prize);
            }
            roll -= weight;
        }
        None
    }
}
