//! 大丽花（1321）。4.8 1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig、Avatar_Constance_00_Ability 与同名 ComplexSkillAI。
//! 共舞与败谢共用参战者的属性表，战斗中重新选人时读取实际击破特攻。
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AllEnemies, ContextTarget, EventSource, EventTarget, ParticipantRoster, SelfUnit};

mod actions;
mod partners;
mod traces;

const SKILL: ActionKey = ActionKey::new("dahlia.skill");
const FOLLOW: ActionKey = ActionKey::new("dahlia.follow_up");
const ZONE: ModifierKey = ModifierKey::new("dahlia/zone");
const PARTNER: ModifierKey = ModifierKey::new("dahlia/partner");
const WILT: ModifierKey = ModifierKey::new("dahlia/wilt");
const ENTRY: ModifierKey = ModifierKey::new("dahlia/entry_wilt");
const RES: ModifierKey = ModifierKey::new("dahlia/resistance");
const VULN: ModifierKey = ModifierKey::new("dahlia/vulnerability");
const POINT_CD: ModifierKey = ModifierKey::new("dahlia/point_cooldown");
const USES: VariableKey = VariableKey::new(0, "dahlia/uses");
const COUNT: VariableKey = VariableKey::new(1, "dahlia/count");
const BEST: VariableKey = VariableKey::new(2, "dahlia/best");

/// 本体按技能等级计算，玩法入口替换星级对应的技能参数。
pub(crate) struct Kit {
    pub skill: f64,
    pub ultimate: f64,
    pub defense: f64,
    pub follow: f64,
    pub bounce_break: f64,
    pub partner_break: f64,
    pub opening_energy: f64,
    pub limit: f64,
    /// 全员成为共舞者时，每名角色每颗星提供的穿透。
    pub per_star: Option<f64>,
    pub back: bool,
}

impl Kit {
    /// 三魂提高普攻和终结技，五魂提高战技和天赋。
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let e5 = 2 * u8::from(b.eidolons >= 5);
        let skill = growth(b.levels.skill + e5);
        let ult = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
        let talent = growth(b.levels.talent + e5);
        Self {
            skill: 0.8 + 0.08 * skill,
            ultimate: 1.8 + 0.12 * ult,
            defense: 0.08 + 0.01 * ult,
            follow: 0.15 + 0.015 * talent,
            bounce_break: 1. + 0.1 * talent,
            partner_break: 0.3 + 0.03 * talent,
            opening_energy: 35.,
            limit: 1.,
            per_star: None,
            back: false,
        }
    }

    /// 先登记共舞与行迹，再安装动作，开战的增益先于攻击生效。
    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        for key in [USES, COUNT, BEST] {
            scene.set_variable(key, 0.)?;
        }
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![Effect::RegenerateEnergy {
                amount: n(self.opening_energy),
                target: SelfUnit,
            }],
        );
        partners::install(scene, b, team, &self)?;
        traces::install(scene, b, team, &self)?;
        actions::install(scene, b, team, &self)
    }
}

/// 安装虚无命途本体。未指定开战者时从在场队友中选击破特攻最高者。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Kit::base(b).install(scene, b, team)
}

fn prop(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
    debuff: bool,
) -> Result<(), String> {
    let status = debuff.then_some(StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                lifetime,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
            },
            status,
        )
        .map_err(|id| format!("conflicting Dahlia modifier {id}"))
}

fn turns(ticks: u32) -> Option<Lifetime> {
    Some(Lifetime {
        unit: TickUnit::Owner,
        event: BattleEvent::TurnEnd,
        ticks,
    })
}

fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn compare(left: Expr, comparison: Comparison, right: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}

fn read(key: VariableKey, target: Target) -> Expr {
    Expr::TargetVariable {
        key: key.into(),
        target,
        default: 0.,
    }
}

fn set(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn times(amount: f64, value: Expr) -> Expr {
    Expr::Multiply {
        left: n(amount).into(),
        right: value.into(),
    }
}

fn allies(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let mut trigger = Trigger::new(scene.owner(), event, effects);
    if own {
        trigger.subject = Some(scene.owner().into());
    }
    scene.add_trigger(trigger);
}
