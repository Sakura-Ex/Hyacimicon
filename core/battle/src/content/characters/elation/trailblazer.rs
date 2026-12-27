//! 开拓者·欢愉（8009、8010）。
//!
//! 依据 4.8.0 1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_PlayerBoy_40_Ability。
//! 两种性别共用技能与星魂，货币战争通过技能参数替换倍率和站位规则。

use crate::{
    content::characters::{attack_hit, attack_toughness, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

mod actions;
pub(crate) use actions::DRAW;
mod passive;

/// 两段雷属性单攻。
pub(crate) const BASIC: ActionKey = ActionKey::new("trailblazer_elation.basic");

/// 先结算全体攻击和天赋附伤，再获得战技提供的好活当赏。
pub(crate) const SKILL: ActionKey = ActionKey::new("trailblazer_elation.skill");

/// 指定友方单体的应援终结技。货币战争安可监听此动作。
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("trailblazer_elation.ultimate");

/// 普通阿哈时刻和终结技指定施放共用的欢愉技。
pub(crate) const ELATION: ActionKey = ActionKey::new("trailblazer_elation.elation");

/// 终结技提供的基础暴击伤害加成。
const CRIT: ModifierKey = ModifierKey::new("trailblazer_elation/crit_damage");

/// 欢愉命途升格后额外提供的全队暴击伤害加成。
const PROMOTED: ModifierKey = ModifierKey::new("trailblazer_elation/promoted_crit_damage");

/// 行迹三记录下一次战技的额外好活当赏。
const BONUS: ModifierKey = ModifierKey::new("trailblazer_elation/next_skill");

/// 一魂累计的战技次数，最多三层。
const E1: ModifierKey = ModifierKey::new("trailblazer_elation/echo");

/// 二魂提供给终结技指定目标的欢愉度。
const E2: ModifierKey = ModifierKey::new("trailblazer_elation/elation");

/// 四魂施放欢愉技时施加的全体易伤。
const E4: ModifierKey = ModifierKey::new("trailblazer_elation/vulnerability");

/// 六魂施放欢愉技时获得的自身暴击伤害加成。
const E6: ModifierKey = ModifierKey::new("trailblazer_elation/crit_boost");

/// 本体与货币战争共用的技能参数。
///
/// 伤害倍率和属性加成使用小数比例，笑点与好活当赏使用实际点数。
/// 玩法层在完成星级和站位选择后覆盖相应字段，再调用 [`Kit::install`]。
pub(crate) struct Kit {
    /// 后台使用自动战技，不安装本体普攻、秘技和普通行迹。
    pub back: bool,

    /// 主角光环的强化档。战斗中仍须升格才能获得额外暴伤和指定阿哈的连携增幅。
    pub enhanced_manifold: bool,

    /// 战技对每个敌人造成的攻击力倍率。
    pub skill: f64,

    /// 战技完成攻击后获得的好活当赏。
    pub banger: f64,

    /// 战技触发的额外欢愉伤害倍率。
    pub talent: f64,

    /// 每次完整攻击结束时获得的笑点。
    pub points: f64,

    /// 终结技提供的基础暴击伤害加成。
    pub crit: f64,

    /// 终结技指定施放欢愉技时固定计入的笑点。
    pub fixed: f64,

    /// 欢愉技每次随机命中的倍率，末段使用三倍倍率。
    pub bounce: f64,

    /// 施放欢愉技时借用阿哈面板的比例。
    pub borrow: f64,
}

impl Kit {
    /// 按本体养成计算技能参数。
    ///
    /// 三魂提升战技和天赋等级，五魂提升普攻和终结技等级。
    /// 两个星魂分别使欢愉技提高一级。
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);

        Self {
            back: false,
            enhanced_manifold: false,
            skill: 0.3 + 0.03 * growth(b.levels.skill + 2 * e3),
            banger: 20.,
            talent: 0.15 + 0.015 * growth(b.levels.talent + 2 * e3),
            points: 3.,
            crit: 0.3 + 0.02 * growth(b.levels.ultimate + 2 * e5),
            fixed: 20.,
            bounce: 0.1 + 0.01 * growth(b.levels.elation + e3 + e5),
            borrow: 0.,
        }
    }

    /// 为当前角色安装被动、主动技能和欢愉技。
    ///
    /// 主动技能使用同一套角色参数，阿哈时刻和独立插入施放
    /// 通过同一个参演动作读取当前角色的伤害与属性。
    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        passive::install(scene, b, &self)?;
        actions::install(scene, b, team, &self);

        let rules = ElationSkillRules {
            borrow: self.borrow,
            fixed_punchlines: self.fixed,
            ..Default::default()
        };

        if !scene.register_elation_skill(rules) {
            return Err(format!(
                "duplicate Elation Trailblazer rules for {:?}",
                scene.owner()
            ));
        }

        scene.register_performer(ELATION.name(), 120)
    }
}

/// 安装开拓者的欢愉命途本体。
///
/// 男女主角使用相同的养成等级和动作表，终结技消耗 160 点普通能量。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Kit::base(b).install(scene, b, team)
}

/// 给指定目标添加一层当前开拓者持有的状态。
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

/// 检查当前开拓者是否持有指定状态。
fn has(id: ModifierKey) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target: SelfUnit,
    }
}

/// 移除当前开拓者自身施加的状态。
fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}

/// 条件满足时按声明顺序执行效果。
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: Vec::new(),
    }
}
