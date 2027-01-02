//! 开拓银轨的列车与改件。战斗端按场次维护撞击、战技和战技点计数。
use super::{MemberBonuses, below_health_threshold};

/// 星穹列车开战时的状态。强化保留至局末，光轨层数每场重新计算。
///
/// ```
/// use currency_wars_rules::investment::{TrainRules, TraitRules};
/// let train = TrainRules {
///     id: 201, speed: Some(300), spent: 50, base_percent: 250, per_power_bp: 250,
///     track_limit: 2, track_gain: 1, track_power: 30, ..TrainRules::default()
/// };
/// let rules = TraitRules { train_bonus: 100, ..TraitRules::default() };
/// assert_eq!(rules.train_multiplier(&train), 7.5);
/// assert_eq!(train.power_after_strikes(3), 60);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrainRules {
    /// 当前生效的开拓商品。
    pub id: u32,
    /// 本局累计消费的开拓力，包含本次列车及所有强化。
    pub spent: u32,
    /// 按行动条出手的列车使用加速后的速度，开战时只撞一次的列车为 None。
    pub speed: Option<u32>,
    /// 基础伤害倍率，单位为百分数。
    pub base_percent: u16,
    /// 每点已消费开拓力提供的额外伤害倍率，单位为基点。
    pub per_power_bp: u16,
    /// 光轨层数上限。
    pub track_limit: u16,
    /// 每次列车撞击提供的光轨层数。
    pub track_gain: u16,
    /// 每层光轨提供的前后台强度百分数。
    pub track_power: u16,
    /// 每次列车撞击产生的开拓力。
    pub fuel: u16,
}

impl TrainRules {
    /// 同类光轨来源累加上限，撞击时共用一套层数和每层强度。
    pub fn add_track(&mut self, limit: u16, gain: u16, power: u16) {
        self.track_limit = self.track_limit.saturating_add(limit);
        self.track_gain = gain;
        self.track_power = power;
    }

    /// 按本局消费计算原伤害倍率。返回 2.5 表示 250%。投资增幅见 [super::TraitRules::train_multiplier]。
    pub fn base_multiplier(&self) -> f64 {
        (f64::from(self.base_percent) * 100. + f64::from(self.spent) * f64::from(self.per_power_bp))
            / 10000.
    }

    /// 按本场累计撞击次数计算小队前后台强度加成百分数。全体攻击计一次。
    pub fn power_after_strikes(&self, strikes: u32) -> u32 {
        let layers = strikes
            .saturating_mul(self.track_gain.into())
            .min(self.track_limit.into());
        layers.saturating_mul(self.track_power.into())
    }
}

/// 战斗名单中一件开拓改件的效果。常驻属性单独计算，避免把改件算作普通装备。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailblazeImplant {
    /// 穿戴者的常驻加成。含普攻、战技或终结技的固定增幅。
    pub base: MemberBonuses,
    /// 由穿戴者触发的额外效果。
    pub trigger: ImplantTrigger,
}

/// 改件的触发条件及参数。伤害、记录比例和斩杀阈值均以百分点表示。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImplantTrigger {
    /// 帕姆王真实伤害的记录比例增幅和每次行动后的回能点数。
    Record { bonus: u16, energy: u16 },
    /// 帕姆王的首件进阶装备已在战斗名单中临时升级。
    Privilege,
    /// 每次战技为终结技增伤，施放终结技后清空。
    AfterSkill { per_skill: u16, limit: u16 },
    /// 每消耗一点战技点，为下一次普攻增加幸运一击伤害。
    SpendPoints { per_point: u16, cap: u16 },
    /// 穿戴者攻击后，对低于阈值的存活目标执行斩杀。
    Execute(u8),
    /// 施放终结技后追加一次当前等级的列车撞击。光轨上限已计入本场列车。
    SummonTrain { limit: u16, power: u16 },
}

impl ImplantTrigger {
    /// 只计算自上次终结技后施放战技叠加的额外伤害增幅。
    pub fn extra_ultimate_damage(self, skills: u32) -> u32 {
        match self {
            Self::AfterSkill { per_skill, limit } => {
                skills.min(limit.into()) * u32::from(per_skill)
            }
            _ => 0,
        }
    }

    /// 自上次普攻后消耗的战技点，为本次普攻提供的幸运一击伤害加成。
    pub fn extra_basic_lucky_damage(self, points: u32) -> u32 {
        match self {
            Self::SpendPoints { per_point, cap } => {
                points.saturating_mul(per_point.into()).min(cap.into())
            }
            _ => 0,
        }
    }

    /// 在穿戴者完成攻击后按当前生命判定，等于阈值时保留目标。
    pub fn should_execute(self, hp: u64, maximum: u64) -> bool {
        matches!(self,Self::Execute(threshold) if below_health_threshold(hp,maximum,threshold))
    }
}
