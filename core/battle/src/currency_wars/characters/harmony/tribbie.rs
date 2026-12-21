//! 4.7 GridFightRoleStar 140302、GridFightFrontSkill、GridFightBackBESkillConfig。
use crate::{
    characters::harmony::tribbie::{base_rules, common, hit, FOLLOW},
    expression::Expression as Expr,
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

const PARTS: &str = "tribbie.parts";
const DAMAGE: &str = "tribbie.back.damage";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn parts() -> Expr {
    Expr::VariableOrDefault {
        key: PARTS.into(),
        default: 0.,
    }
}

fn set_parts(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: PARTS.into(),
        target: Target::SelfUnit,
        value,
    }
}

fn gain(amount: f64, cap: f64) -> Effect {
    set_parts(Expr::Minimum {
        left: n(cap).into(),
        right: Expr::Add {
            left: parts().into(),
            right: n(amount).into(),
        }
        .into(),
    })
}

// 100902 的 ExtraHeightMark 在羁绊生效时才建立，六人档从四层跳到六层。
fn height(m: &Mechanics, input: &CharacterBuild) -> Result<f64, String> {
    let Some(origin) = m.trait_status.iter().find(|t| t.id == Some(100902)) else {
        // 直接组装可省略羁绊目录，此时由调用方提供实际身高层数。
        return Ok(f64::from(input.extra_height));
    };
    let threshold = origin.active_threshold;
    let layers = match threshold {
        0 => return Ok(0.),
        2..=5 => (threshold - 1) as f64,
        6 => 6.,
        _ => return Err(format!("invalid 100902 threshold {threshold}")),
    };
    Ok(layers + f64::from(input.extra_height))
}

fn trigger(input: &CharacterBuild, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: input.owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn back_passives(m: &mut Mechanics, index: usize, input: &CharacterBuild) -> Result<(), String> {
    m.automatic_allies.insert(input.owner.clone());
    // GridFightBackRoleRank 03、05 各给全队 2%，给自己额外 5%。
    let ranks = f64::from(u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5));
    for (i, panel) in m.currency_wars.iter_mut().enumerate() {
        panel.independent_multiplier += ranks * if i == index { 0.07 } else { 0.02 };
    }
    if m.status_rules.contains_key(DAMAGE) || m.modifier_definitions.contains_key(DAMAGE) {
        return Err(format!("conflicting Tribbie modifier {DAMAGE}"));
    }
    m.modifier_definitions.insert(
        DAMAGE.into(),
        ModifierDefinition {
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: n(0.72),
            }],
            stack_mode: StackMode::AddBySource,
            max_stacks: 3,
            burn_ratio: None,
            lifetime: None,
        },
    );
    let mut buff = trigger(
        input,
        BattleEvent::ActionEnd,
        vec![Effect::AddModifier {
            id: DAMAGE.into(),
            target: Target::SelfUnit,
            stacks: n(1.),
        }],
    );
    buff.subject = Some(input.owner.clone());
    buff.action = Some(FOLLOW.into());
    let mut lock = trigger(
        input,
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(input.owner.clone());
    m.triggers.extend([buff, lock]);
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let m = &mut scene.mechanics;
    let back = m.ally_row(index) == BattleRow::Back;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Tribbie panel")?;
    panel.front.base = [175., 245., 400.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.;

    let mut rules = base_rules(input);
    rules.back = back;
    rules.penetration = [0.24, 0.30, 0.45][i];
    rules.skill_extra.push(PropertyChange {
        property: Property::CurrencyWars(CurrencyWarsProperty::LuckyHitDamage),
        value: n([0.15, 0.30, 0.60][i] + 0.15 * height(m, input)?),
    });
    let base = [0.09, 0.1125, 0.162][i];
    let missile = if back {
        back_passives(m, index, input)?;
        rules.ultimate_ratio = [0.30, 0.375, 0.54][i];
        rules.vulnerability = 0.30;
        rules.additional_ratio = [0.12, 0.15, 0.216][i];
        rules.follow_ratio = base * 2.;
        rules.follow_ratio
    } else {
        // 共用天赋已含等级和五魂，独立的 SkillPC01 固定一级。
        rules.follow_ratio *= [1., 1.25, 1.8][i];
        base
    };
    let cap = [18., 24., 30.][i];
    m.dynamic_values
        .entry(input.owner.clone())
        .or_default()
        .insert(PARTS.into(), [8., 12., 16.][i]);
    m.triggers.push(trigger(
        input,
        BattleEvent::AfterAttack,
        vec![Effect::Conditional {
            condition: Condition::EventSourceInTeam,
            then_effects: vec![gain(1., cap)],
            else_effects: vec![],
        }],
    ));
    rules.ultimate_extra.push(gain([12., 16., 20.][i], cap));
    // 每两枚零件发射一枚无削韧火箭。余数一并消耗，本次追击收尾再获得一枚。
    rules.follow_extra.extend([
        Effect::Repeat {
            count: Expr::Floor {
                value: Expr::Multiply {
                    left: parts().into(),
                    right: n(0.5).into(),
                }
                .into(),
            },
            effects: hit(
                input,
                Target::EnemyRandomUniform,
                missile,
                0.,
                AttackType::Insert,
            ),
        },
        set_parts(n(0.)),
    ]);
    common(scene, index, input, team, rules)
}
