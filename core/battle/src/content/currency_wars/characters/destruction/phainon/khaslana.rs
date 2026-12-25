//! 后台卡厄斯兰那常驻原阵容槽，使用独立技能和团队被动。
use crate::{
    content::characters::attack_hit,
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

pub(crate) const SKILL: ActionKey = ActionKey::new("phainon.back.skill");
const FORM: ModifierKey = ModifierKey::new("phainon.back.form");
const TEAM: ModifierKey = ModifierKey::new("phainon.back.team");
const COUNT: VariableKey = VariableKey::new(0, "phainon.back.targets");
const DAMAGE: VariableKey = VariableKey::new(1, "phainon.back.damage");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn var(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}

fn set(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

fn hit(input: &CharacterBuild, ratio: Expr, stance: f64, target: Target) -> Vec<Effect> {
    attack_hit(
        Element::Physical,
        target,
        AttackType::Direct,
        ratio,
        stance,
        input.break_damage,
    )
}

/// 弹射结束后按存活敌人均分末段伤害。等待转阶段的零血敌人同时退出计数和受击名单。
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

/// 队伍增益按施加者区分，阵亡时撤回，复活时重新施加。六魂按每次攻击独立累计。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    i: usize,
) -> Result<(), String> {
    scene.set_variable(COUNT, 0.)?;
    if input.eidolons >= 6 {
        scene.set_variable(DAMAGE, 0.)?;
    }
    scene.disable_energy();
    scene.add_action(skill(input, i));
    let owner = scene.owner().to_owned();
    scene.set_automatic();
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
        scene.prepare_ally_speeds();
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
    let form_id = format!("{}/{owner}", FORM.name());
    let team_id = format!("{}/{owner}", TEAM.name());
    for (id, properties) in [(&form_id, form), (&team_id, team)] {
        scene
            .register_modifier(
                id,
                ModifierDefinition {
                    properties,
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                },
                None,
            )
            .map_err(|id| format!("conflicting Phainon modifier {id}"))?;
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
    // 开场增益先于默认档的速度快照，复活时仍按原监听恢复。
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening.clone());
    scene.add_triggers([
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
        scene.add_triggers([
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
