//! 4.8.0 S2 双龙吟。羁绊参数取自 130010202，充能按
//! `GridFight_Origin_300102_StageAbility` 的行动结束回调结算。
use crate::{
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

/// 充能由后台腾荒持有，槽 0 留给龙灵部署标记。
pub(crate) const CHARGE: VariableKey = VariableKey::new(1, "twin_dragons.charge");
pub(crate) const INITIAL_CHARGE: f64 = 8.;
const THRESHOLD: f64 = 12.;

/// 运营已激活的双龙吟。战斗按实例绑定，沿用备战确定的装备和站位。
#[derive(Clone, Debug)]
pub struct TwinDragonsBuild {
    /// 饮月的参战实例 ID。
    pub imbibitor: String,
    /// 后台腾荒的参战实例 ID。
    pub companion: String,
    /// 本关基础攻击力，用于计算合击的虚数和物理伤害。
    pub level_base_attack: f64,
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(value: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(ratio).into(),
    }
}
fn plus(value: Expr, flat: f64) -> Expr {
    Expr::Add {
        left: value.into(),
        right: n(flat).into(),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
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
fn front(effects: Vec<Effect>) -> Effect {
    allies(TargetArea::Row(BattleRow::Front), effects)
}
/// 先计入本次行动，再扣除一次合击的消耗。饮月从 11 点充到 13 点时保留 1 点。
fn charge(points: f64, damage: f64, shield: f64) -> Vec<Effect> {
    let current = || Expr::Variable { key: CHARGE.into() };
    let set = |value| Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    };
    let hit = |element, share| Effect::TraitDamage {
        amount: damage * share,
        element,
        target: AllEnemies,
    };
    // 合击来自羁绊。按受盾者的生命上限封顶，避免借用监听者腾荒的护盾量加成。
    let joint_shield = mul(
        Expr::TargetHealth {
            target: ContextTarget,
            field: TargetHealthField::MaxHp,
        },
        shield,
    );
    // Origin 300102 的虚数段为 5×10% + 50%，物理段为 4×25%。
    let joint = Effect::AttackInstance {
        effects: vec![
            Effect::Repeat {
                count: n(5.),
                effects: vec![hit(Element::Imaginary, 0.1)],
            },
            hit(Element::Imaginary, 0.5),
            Effect::Repeat {
                count: n(4.),
                effects: vec![hit(Element::Physical, 0.25)],
            },
            front(vec![Effect::LayeredShield {
                key: 300102,
                mode: ShieldMode::Replace,
                amount: joint_shield.clone(),
                max_total: joint_shield,
                // 合击与 MCommon_Protect_Shield 都未指定时限，后一次合击覆盖旧盾。
                duration_turns: 0,
                target: ContextTarget,
            }]),
        ],
    };
    vec![
        set(plus(current(), points)),
        when(
            Condition::Compare {
                left: current(),
                comparison: Comparison::GreaterEqual,
                right: n(THRESHOLD),
            },
            vec![set(plus(current(), -THRESHOLD)), joint],
        ),
    ]
}

/// 在原名单中核对绑定双方，依次返回饮月、腾荒行动结束时的效果。
pub(crate) fn charge_effects(
    lineup: &[CharacterBuild],
    build: &TwinDragonsBuild,
    paths: &[ImbibitorLunaePath],
) -> Result<[Vec<Effect>; 2], String> {
    let imbibitor = lineup
        .iter()
        .find(|c| c.owner == build.imbibitor && c.id == 121302)
        .ok_or("expected twin dragons Imbibitor Lunae instance")?;
    if !lineup
        .iter()
        .any(|c| c.owner == build.companion && c.id == 141402)
    {
        return Err("expected twin dragons Permansor Terrae instance".into());
    }
    let star = usize::from(imbibitor.stars - 1);
    let summon = paths.contains(&ImbibitorLunaePath::Summon);
    let damage = 15. * build.level_base_attack * if summon { [2., 3., 6.][star] } else { 1. };
    if !damage.is_finite() || damage <= 0. {
        return Err("invalid twin dragons level base attack".into());
    }
    // MCommon_Protect_Shield 的 MDF_ShowValue 先相加基础比例与召唤赋能，再乘目标生命上限。
    let shield = 0.3 + if summon { [0.25, 0.35, 0.5][star] } else { 0. };
    // 引擎的传统召唤物 ActionEnd 以主人为主体，龙灵和腾荒共用一次 +1。
    Ok([charge(2., damage, shield), charge(1., damage, shield)])
}
