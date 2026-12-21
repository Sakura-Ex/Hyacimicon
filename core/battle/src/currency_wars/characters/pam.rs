//! 4.7 S2 帕姆王。62560 绑定 BattleEvent_GridFight_Origin_100502_00。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

const RECORD: &str = "pam.record_damage";
const SNAPSHOT: &str = "pam.record_damage_snapshot";
const COUNT: &str = "pam.targets";
const BONUS: &str = "pam.record_ratio_bonus";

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

fn attack(input: &CharacterBuild, i: usize, ultimate: bool, debuff: &str) -> Action {
    // Skill02 前五段各 15%，Skill03 前十段各 5%，末段补足倍率和削韧。
    let (ratio, stance, kind, repeats, part, last) = if ultimate {
        (
            [16., 20., 160.][i],
            30.,
            AttackType::Ultimate,
            10.,
            0.05,
            0.5,
        )
    } else {
        ([8., 10., 80.][i], 20., AttackType::Direct, 5., 0.15, 0.25)
    };
    let hit = |share: f64| {
        let mut effects = vec![Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: n(ratio * share),
            flat: n(0.),
            element: DamageElement::Fixed {
                element: Element::Quantum,
            },
            attack_type: kind,
            can_crit: true,
            target: Target::AllEnemies,
        }];
        if let Some(break_damage) = input.break_damage {
            effects.push(Effect::ElementalToughness {
                amount: stance * share,
                element: Element::Quantum,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target: Target::AllEnemies,
            });
        }
        effects
    };
    let mut effects = vec![Effect::Repeat {
        count: n(repeats),
        effects: hit(part),
    }];
    effects.extend(hit(last));
    if ultimate {
        // Phase02 最后一段量子伤害也计入快照。按真伤出手时的存活名单均分。
        effects.extend([
            set(SNAPSHOT, var(RECORD)),
            set(COUNT, n(1.)),
            Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::All,
                effects: vec![set(
                    COUNT,
                    Expr::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                )],
            },
            Effect::TrueDamage {
                amount: Expr::Divide {
                    left: var(SNAPSHOT).into(),
                    right: var(COUNT).into(),
                },
                target: Target::AllEnemies,
            },
            Effect::AttackFinish,
            set(RECORD, n(0.)),
            set(SNAPSHOT, n(0.)),
        ]);
    } else {
        // DamagePerformFinish 后才挂易伤，ModifySPNew 读取 Skill03 第二项。
        effects.extend([
            Effect::AttackFinish,
            Effect::AddModifier {
                id: debuff.into(),
                target: Target::AllEnemies,
                stacks: n(1.),
            },
            Effect::RegenerateEnergy {
                amount: n(60.),
                target: Target::SelfUnit,
            },
        ]);
    }
    Action {
        id: if ultimate {
            "pam.ultimate"
        } else {
            "pam.skill"
        }
        .into(),
        kind: if ultimate {
            ActionKind::Ultimate
        } else {
            ActionKind::Skill
        },
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: if ultimate { 120. } else { 0. },
        energy_gain: 0.,
        effects,
    }
}

fn record(rate: f64) -> Effect {
    // PassiveSkillP01 扣除溢出，保留护盾吸收量。353201 的加成随装备动态变化。
    let ratio = Expr::Add {
        left: n(rate).into(),
        right: Expr::VariableOrDefault {
            key: BONUS.into(),
            default: 0.,
        }
        .into(),
    };
    let gain = Expr::Multiply {
        left: Expr::Event {
            field: EventValue::EffectiveDamage,
        }
        .into(),
        right: ratio.into(),
    };
    Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::TeamDamageToEnemy,
                Condition::Not {
                    condition: Box::new(Condition::HitAttackType {
                        attack_type: AttackType::TrueDamage,
                    }),
                },
            ],
        },
        then_effects: vec![set(
            RECORD,
            Expr::Add {
                left: var(RECORD).into(),
                right: gain.into(),
            },
        )],
        else_effects: vec![],
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Pam requires 1 to 3 stars".into()),
    };
    let unit = &mut scene.allies[index];
    let owner = &unit.id;
    let m = &mut scene.mechanics;
    let panel = m.currency_wars.get_mut(index).ok_or("missing Pam panel")?;
    // 星级生命、速度由有效面板提供。RankAttachment 各星魂均无额外修正。
    panel.front.base = [100., 160., 220.][i];
    panel.back.base = [200., 320., 2000.][i];
    panel.base_correction = 0.25;
    panel.correction_per_eidolon = 0.;
    // 两件植入物都提供 ExtraBackPowerAddedRatio1。353202 的临时换装由运营完成。
    let enhanced_record = input.equipment_ids.contains(&353201);
    for &id in &input.equipment_ids {
        if matches!(id, 353201 | 353202) {
            panel.back.bonus += 0.2;
        }
    }
    let vars = m.dynamic_values.entry(owner.clone()).or_default();
    if enhanced_record {
        vars.insert(BONUS.into(), 0.2);
    }
    for key in [RECORD, SNAPSHOT, COUNT] {
        if vars.insert(key.into(), 0.).is_some() {
            return Err(format!("conflicting Pam variable {key} for {owner}"));
        }
    }
    let speed = format!("pam.speed/{owner}");
    let debuff = format!("pam.vulnerability/{owner}");
    let mut register = |id: &str, change, lifetime| -> Result<(), String> {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Pam modifier {id}"));
        }
        m.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                properties: vec![change],
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime,
                burn_ratio: None,
            },
        );
        Ok(())
    };
    register(
        &debuff,
        PropertyChange {
            property: Property::Vulnerability,
            value: n([0.3, 0.4, 0.6][i]),
        },
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 2,
        }),
    )?;
    // StageAbility 的 ExtraSpeedAddedRatio3 读取 Skill02 第四项减一。
    register(
        &speed,
        PropertyChange {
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
                right: n([1.6, 2., 2.4][i] - 1.).into(),
            },
        },
        None,
    )?;
    let trigger = |event, subject, effect| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action: None,
        effects: vec![effect],
        uses: 0,
        expires_on: None,
        duration: 0,
    };
    let boost = Effect::AddModifier {
        id: speed,
        target: Target::SelfUnit,
        stacks: n(1.),
    };
    m.triggers.extend([
        trigger(BattleEvent::BattleStart, None, boost.clone()),
        trigger(BattleEvent::Revive, Some(owner.clone()), boost),
        // StageAbility.LockHP 按生命上限的 0.1% 保底，在退场判定前恢复。
        trigger(
            BattleEvent::HpLost,
            Some(owner.clone()),
            Effect::RestoreEventHp { fraction: 0.001 },
        ),
        trigger(BattleEvent::DamageResolved, None, record([0.3, 0.4, 1.][i])),
    ]);
    if enhanced_record {
        // GridFight_Equipment_05 的 353201 监听自身 OnAfterAction，含终结技。
        m.triggers.push(trigger(
            BattleEvent::ActionEnd,
            Some(owner.clone()),
            Effect::RegenerateEnergy {
                amount: n(10.),
                target: Target::SelfUnit,
            },
        ));
    }
    m.automatic_allies.insert(owner.clone());
    unit.actions.extend([
        attack(input, i, false, &debuff),
        attack(input, i, true, &debuff),
    ]);
    Ok(())
}
