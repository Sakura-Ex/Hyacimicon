//! 遐蝶（1407）。依据 4.8 的 Avatar_Castorice_00_Ability、AvatarSkillConfig 和
//! AvatarRankConfig 装配主人与死龙。新蕊、死龙生命与溢出记录均以生命点数计量。
use crate::{
    content::characters::{
        n, remembrance::cyrene::blessings::castorice as blessing, set,
        skill_growth_steps as growth, var,
    },
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, EventTarget, OwnedMemosprite, SelfUnit};

mod actions;
pub(crate) mod dragon;
pub(crate) mod global;
mod talent;

/// 昔涟祝福和终结技资源共同读写的当前新蕊，包含祝福允许的溢出。
pub(crate) const NEWBUD: VariableKey = VariableKey::new(0, "castorice/newbud");
const OVERFLOW: VariableKey = VariableKey::new(1, "castorice/overflow");
const REFUND: VariableKey = VariableKey::new(2, "castorice/refund");
const FIELD: ModifierKey = ModifierKey::new("castorice/field");
const DRAGON: ModifierKey = ModifierKey::new("castorice/dragon");
const TALENT: ModifierKey = ModifierKey::new("castorice/talent");
const BASIC: ActionKey = ActionKey::new("castorice.basic");
const SKILL: ActionKey = ActionKey::new("castorice.skill");
const ENHANCED: ActionKey = ActionKey::new("castorice.enhanced_skill");
const ULTIMATE: ActionKey = ActionKey::new("castorice.ultimate");

/// 主人与死龙共用的技能参数。倍率均以遐蝶生命上限为基数。
pub(crate) struct Kit {
    /// 新蕊的施放门槛，同时决定死龙的固定生命上限。
    pub maximum: f64,
    /// 是否启用货币战争前台规则。
    pub front: bool,
    /// 遗世冥域降低全属性抗性的比例。
    pub resistance: f64,
    /// 天赋每层增伤。
    pub talent: f64,
    /// 普通战技与连携战技的当前生命消耗比例。
    pub cost: [f64; 2],
    /// 普通战技的中心与邻位倍率。
    pub skill: [f64; 2],
    /// 连携中主人与死龙各自的群攻倍率。
    pub linked: [f64; 2],
    /// 死龙退场时返还的溢出比例。
    pub overflow: f64,
    /// 按一至四、五、六、七人分档的新蕊额外获取比例。
    pub extra: [f64; 4],
}

impl Kit {
    /// 五魂提高两种战技与天赋等级，三魂提高终结技等级。
    pub(crate) fn base(b: &CharacterBuild, maximum: f64) -> Self {
        let extra = 2 * u8::from(b.eidolons >= 5);
        let skill = 1. + 0.1 * growth(b.levels.skill + extra);
        Self {
            maximum,
            front: false,
            resistance: 0.1 + 0.01 * growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)),
            talent: 0.1 + 0.01 * growth(b.levels.talent + extra),
            cost: [0.3, 0.4],
            skill: [0.25 * skill, 0.15 * skill],
            linked: [0.15 * skill, 0.25 * skill],
            overflow: 0.,
            extra: [0.; 4],
        }
    }
}

/// 世界等级达到五级时按 80 级计算 34000 点新蕊。低世界等级或缺省时
/// 取在场角色最高等级的平方乘 5.3125，最低 2000 点。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let level = if team.input.world_level.is_some_and(|v| v >= 5) {
        80
    } else {
        scene
            .participants()
            .map(|(_, u)| u.stats.level)
            .max()
            .unwrap_or(80)
    };
    install_front(
        scene,
        b,
        team,
        Kit::base(b, (5.3125 * f64::from(level).powi(2)).max(2000.)),
    )
}

/// 注册资源后安装死龙、监听与主人动作。终结技先读取祝福溢出，再清空同一个余额。
pub(crate) fn install_front(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: Kit,
) -> Result<(), String> {
    for key in [NEWBUD, OVERFLOW, REFUND] {
        scene.set_variable(key, 0.)?;
    }
    scene.register_resource(ResourceDefinition {
        initial: 0.,
        maximum: kit.maximum,
        threshold: kit.maximum,
        promoted_maximum: None,
        cost: None,
        dynamic_key: Some(NEWBUD.into()),
    })?;
    blessing::bind(scene, team, kit.maximum)?;
    if team
        .base_ids()
        .values()
        .any(|&id| id == crate::content::characters::remembrance::cyrene::BASE_ID)
        && scene.line_row(scene.index()) == Some(BattleRow::Front)
    {
        scene.set_resource_overflow(blessing::BLESSING, kit.maximum * 2.)?;
    }
    let id = format!("{}/dragon", scene.owner());
    talent::install(scene, b, &kit, &id)?;
    dragon::install(scene, b, team, &kit)?;
    actions::install(scene, b, team, &kit, &id)
}

/// 主人连携与死龙攻击共用一魂模板。每次命中前按当前目标生命比例选择倍率。
fn rank_one(hit: impl Fn(f64) -> Effect) -> Effect {
    let below = |ratio| Condition::Compare {
        left: hp(ContextTarget),
        comparison: Comparison::LessEqual,
        right: mul(
            Expr::TargetHealth {
                target: ContextTarget,
                field: TargetHealthField::MaxHp,
            },
            n(ratio),
        ),
    };
    Effect::Conditional {
        condition: below(0.5),
        then_effects: vec![hit(1.4)],
        else_effects: vec![Effect::Conditional {
            condition: below(0.8),
            then_effects: vec![hit(1.2)],
            else_effects: vec![hit(1.)],
        }],
    }
}

fn has(key: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: key.into(),
        target,
    }
}
fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        stacks: n(1.),
        target,
    }
}
fn remove(key: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: key.into(),
        target,
        from_any_source: false,
    }
}
fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) {
    let mut trigger = Trigger::new(scene.owner(), event, effects);
    trigger.subject = subject.map(str::to_owned);
    scene.add_trigger(trigger);
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn mul(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}
fn min(left: Expr, right: Expr) -> Expr {
    Expr::Minimum {
        left: left.into(),
        right: right.into(),
    }
}
fn sub(left: Expr, right: Expr) -> Expr {
    Expr::Subtract {
        left: left.into(),
        right: right.into(),
    }
}
fn hp(target: Target) -> Expr {
    Expr::TargetHealth {
        target,
        field: TargetHealthField::Hp,
    }
}
