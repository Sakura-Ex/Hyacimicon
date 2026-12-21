//! 后台卡厄斯兰那常驻原阵容槽，使用独立技能和团队被动。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

const SKILL: &str = "phainon.back.skill";
const COUNT: &str = "phainon.back.targets";
const DAMAGE: &str = "phainon.back.damage";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

fn hit(input: &CharacterBuild, ratio: Expr, stance: f64, target: Target) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn skill(input: &CharacterBuild, i: usize) -> Action {
    let bounce = [1.4, 1.75, 2.52, 3.92][i];
    let mut finish = [14., 17.5, 25.2, 39.2][i];
    if input.eidolons >= 4 {
        finish += 5.;
    }
    // Skill22 一次获得并消耗四点毁伤，每点弹射四次。
    let mut effects = vec![Effect::DynamicBounce {
        hits: n(16.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(input, n(bounce), 10. / 3., Target::ContextTarget),
    }];
    // Phase02 弹射后才统计存活目标。最后一个目标的序号就是均分人数。
    effects.push(set(COUNT, n(1.)));
    effects.push(Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![set(
            COUNT,
            Expr::TargetContext {
                field: TargetContextField::TargetIndex,
            },
        )],
    });
    let ratio = Expr::Divide {
        left: n(finish).into(),
        right: var(COUNT).into(),
    };
    effects.extend(hit(input, ratio, 20., Target::AllEnemies));
    effects.push(Effect::AttackFinish);
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

pub(super) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    i: usize,
) -> Result<(), String> {
    let unit = &mut scene.allies[index];
    unit.max_energy = 0.;
    unit.initial_energy = 0.;
    unit.actions.push(skill(input, i));
    let owner = &unit.id;
    let m = &mut scene.mechanics;
    m.automatic_allies.insert(owner.clone());
    let bonus = |property, value| PropertyChange {
        property,
        value: n(value),
    };
    // Switch 常驻卡厄斯兰那。StageAbility 读取 Skill22 第七项作为后台速度倍率。
    let mut form = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            }
            .into(),
            right: n([2.4, 3., 3.6, 4.2][i] - 1.).into(),
        },
    }];
    let mut team = vec![bonus(
        Property::CurrencyWars(CurrencyWarsProperty::LuckyHitRate),
        [0.2, 0.3, 0.4, 0.5][i],
    )];
    if input.eidolons >= 1 {
        form.push(bonus(Property::Bonus(Attribute::CritDamage), 0.5));
        team.push(bonus(Property::SpeedAddedRatio, 0.05));
    }
    if input.eidolons >= 2 {
        team.push(bonus(
            Property::Bonus(Attribute::ResistancePenetration),
            0.1,
        ));
    }
    for rank in [3, 5] {
        if input.eidolons >= rank {
            team.push(bonus(
                Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                0.03,
            ));
        }
    }
    let form_id = format!("phainon.back.form/{owner}");
    let team_id = format!("phainon.back.team/{owner}");
    for (id, properties) in [(&form_id, form), (&team_id, team)] {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Phainon modifier {id}"));
        }
        m.modifier_definitions.insert(
            id.clone(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                burn_ratio: None,
            },
        );
    }
    let apply = |id: &str, target| Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    };
    let trigger = |event, subject, action, effects| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action,
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    };
    let opening = vec![
        apply(&form_id, Target::SelfUnit),
        apply(&team_id, Target::AllAllies),
    ];
    m.triggers.extend([
        trigger(BattleEvent::BattleStart, None, None, opening.clone()),
        trigger(BattleEvent::Revive, Some(owner.clone()), None, opening),
        trigger(
            BattleEvent::MemospriteEnter,
            None,
            None,
            vec![apply(&team_id, Target::EventTarget)],
        ),
        trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            None,
            vec![Effect::RemoveModifier {
                id: team_id,
                target: Target::AllAllies,
                from_any_source: false,
            }],
        ),
    ]);
    if input.eidolons >= 6 {
        // PC01_LuckListen 按攻击清零，在收尾时从实际命中的目标中选取生命上限最高者。
        let listen =
            |event, effect| trigger(event, Some(owner.clone()), Some(SKILL.into()), vec![effect]);
        m.triggers.extend([
            listen(BattleEvent::AttackStart, set(DAMAGE, n(0.))),
            listen(
                BattleEvent::Hit,
                set(
                    DAMAGE,
                    Expr::Add {
                        left: var(DAMAGE).into(),
                        right: Expr::Event {
                            field: EventValue::Damage,
                        }
                        .into(),
                    },
                ),
            ),
            listen(
                BattleEvent::AfterAttack,
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::AttackTargets,
                        order: TargetOrder::HighestMaxHp,
                        count: Some(1),
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![Effect::TrueDamage {
                        amount: Expr::Multiply {
                            left: var(DAMAGE).into(),
                            right: n(0.36).into(),
                        },
                        target: Target::ContextTarget,
                    }],
                },
            ),
        ]);
    }
    Ok(())
}
