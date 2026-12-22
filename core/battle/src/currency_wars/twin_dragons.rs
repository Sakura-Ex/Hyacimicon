//! 4.7 S2，GridFight_Origin_300102_StageAbility。
use crate::{
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    model::*,
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

const CHARGE: &str = "twin_dragons.charge";

#[derive(Clone, Debug)]
pub struct TwinDragonsBuild {
    pub imbibitor: String,
    pub companion: String,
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
fn listen(
    owner: &str,
    event: BattleEvent,
    subject: &str,
    action: Option<&str>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: Some(subject.into()),
        action: action.map(String::from),
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}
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
                amount: mul(
                    Expr::TargetHealth {
                        target: ContextTarget,
                        field: TargetHealthField::MaxHp,
                    },
                    shield,
                ),
                max_total: n(f64::MAX),
                duration_turns: 3,
                target: ContextTarget,
            }]),
        ],
    };
    vec![
        set(Expr::Minimum {
            left: plus(current(), points).into(),
            right: n(12.).into(),
        }),
        when(
            Condition::Compare {
                left: current(),
                comparison: Comparison::GreaterEqual,
                right: n(12.),
            },
            vec![set(n(0.)), joint],
        ),
    ]
}

pub(crate) fn bind(
    scene: &mut CharacterSetup<'_>,
    lineup: &[CharacterBuild],
    build: &TwinDragonsBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let front = lineup
        .iter()
        .find(|c| c.owner == build.imbibitor && c.id == 121302)
        .ok_or("expected twin dragons Imbibitor Lunae instance")?;
    let back = lineup
        .iter()
        .find(|c| c.owner == build.companion && c.id == 141402)
        .ok_or("expected twin dragons Permansor Terrae instance")?;
    let owner = back.owner.as_str();
    let star = usize::from(front.stars - 1);
    let summon = team.imbibitor_lunae.contains(&ImbibitorLunaePath::Summon);
    let damage = 15. * build.level_base_attack * if summon { [2., 3., 6.][star] } else { 1. };
    if !damage.is_finite() || damage <= 0. {
        return Err("invalid twin dragons level base attack".into());
    }
    let m = &mut *scene.mechanics;
    let vars = m.dynamic_values.entry(owner.into()).or_default();
    if vars.insert(CHARGE.into(), 8.).is_some() {
        return Err("conflicting twin dragons charge".into());
    }
    let shield = 0.3 * if summon { [1.25, 1.35, 1.5][star] } else { 1. };
    // 引擎的传统召唤物 ActionEnd 以主人为主体，龙灵和腾荒共用一次 +1。
    for (subject, points) in [(front.owner.as_str(), 2.), (owner, 1.)] {
        m.triggers.push(listen(
            owner,
            BattleEvent::ActionEnd,
            subject,
            None,
            charge(points, damage, shield),
        ));
    }
    Ok(())
}
