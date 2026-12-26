//! 千冶·刃的货币战争淬刀效果、前台装配与后台自动攻击。
use crate::{
    content::characters::{n, nihility::blade_sp as base},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{
    AllEnemies, ContextTarget, EnemyAuraRecipients, ParticipantRoster, SelfUnit, TeamAuraRecipients,
};

const SKILL: ActionKey = ActionKey::new("blade_sp.back.skill");
const ULTIMATE: ActionKey = ActionKey::new("blade_sp.back.ultimate");
const FOLLOW: ActionKey = ActionKey::new("blade_sp.back.follow");
const CHARGE: VariableKey = VariableKey::new(0, "blade_sp.back.charge");

const FORGE: ModifierKey = ModifierKey::new("forge");
const RESISTANCE: ModifierKey = ModifierKey::new("resistance");
const MARK: ModifierKey = ModifierKey::new("mark");
const ZONE: ModifierKey = ModifierKey::new("zone");
const FURY: ModifierKey = ModifierKey::new("fury");
const E2_ULTIMATE: ModifierKey = ModifierKey::new("e2.ultimate");

fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn status(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    let id = format!("cw/blade_sp/{}/{}", scene.owner(), key.name());
    scene
        .register_modifier(
            &id,
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Blade SP modifier {id}"))?;
    Ok(id)
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        subject: subject.map(Into::into),
        ..Trigger::new(scene.owner(), event, effects)
    });
}

/// 依阵位安装本体或后台动作，并按本场装备配置登记淬刀。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let star = usize::from(input.stars - 1);
    let back = scene.row() == BattleRow::Back;
    if !back {
        base::install(scene, input, reg, team)?;
    }
    let base_strength = [175., 245., 400.][star];
    scene.set_panel_base(Some(base_strength), Some(base_strength), 0., 0.)?;
    forge(scene, team, star)?;
    if back {
        install_back(scene, input, star)?;
    }
    Ok(())
}

fn forge(scene: &mut CharacterSetup<'_>, team: &Team, star: usize) -> Result<(), String> {
    // ForgeReassign 读取备战的 MortenaxBlade 标记。当前并列按留场阵容顺序取首人。
    let count = team.equipment_counts.values().sum::<usize>() as f64;
    let max = team.equipment_counts.values().max();
    let holder = scene
        .participants()
        .find(|(_, u)| team.equipment_counts.get(&u.id) == max)
        .map(|(_, unit)| unit.id)
        .ok_or("missing tempered blade holder")?;
    let element = *team
        .elements
        .get(&holder)
        .ok_or("missing tempered blade element")?;
    scene.prepare_element(element);
    let factor = 1. + 0.1 * count;
    let sword = status(
        scene,
        FORGE,
        vec![bonus(Property::DamageBonus, [0.5, 0.6, 0.8][star] * factor)],
    )?;
    // ForgeReassign 在普通角色增益和开场攻击之前分配淬刀。
    scene.add_opening(
        priority::EnterBattle::StageBuff,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Ally(holder),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(&sword, ContextTarget)],
        }],
    );
    listen(
        scene,
        BattleEvent::AttackCompleted,
        Some(holder),
        vec![when(
            Condition::HasModifier {
                id: sword,
                target: Target::EventSource,
            },
            vec![Effect::RetargetAttackRandom {
                effects: vec![Effect::AdditionalDamage {
                    from_context: false,
                    scale: Scale::MaxHp,
                    ratio: n([1.2, 1.5, 2.16][star] * factor),
                    flat: n(0.),
                    element: DamageElement::Fixed { element },
                    attack_type: AttackType::Pursued,
                    can_crit: true,
                    counts_as_hit: false,
                    target: ContextTarget,
                }],
                empty_effects: vec![],
            }],
        )],
    );
    Ok(())
}

fn change(delta: f64) -> Effect {
    CHARGE.set(Expr::Add {
        left: CHARGE.read().into(),
        right: n(delta).into(),
    })
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn skill(input: &CharacterBuild, star: usize, follow: bool) -> Action {
    let kind = if follow {
        AttackType::Insert
    } else {
        AttackType::Direct
    };
    let mut effects = Vec::new();
    // Skill02_Phase02 插入施放时额外回能，常规的 30 点仍然生效。
    if follow {
        effects.push(change(-base::follow_up_cost(input.eidolons)));
        effects.push(Effect::RegenerateEnergy {
            amount: n(25.),
            target: SelfUnit,
        });
    }
    effects.push(Effect::RegenerateEnergy {
        amount: n(30.),
        target: SelfUnit,
    });
    effects.extend(base::hit(
        input,
        AllEnemies,
        kind,
        [1., 1.25, 1.8][star],
        10.,
    ));
    effects.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: base::hit(input, ContextTarget, kind, [0.4, 0.5, 0.72][star], 5.),
    });
    if input.eidolons >= 6 {
        effects.push(change(1.));
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: if follow { FOLLOW } else { SKILL }.into(),
        kind: if follow {
            ActionKind::FollowUp
        } else {
            ActionKind::Skill
        },
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if follow && input.eidolons >= 1 {
            5.
        } else {
            0.
        },
        effects,
    }
}
fn ultimate(input: &CharacterBuild, star: usize) -> Action {
    let ratio = [4., 5., 7.2][star] * if input.eidolons >= 6 { 1.5 } else { 1. };
    let mut effects = base::hit(input, AllEnemies, AttackType::Ultimate, ratio, 20.);
    effects.push(Effect::AttackFinish);
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 160.,
        energy_gain: 5.,
        effects,
    }
}

// GridFightBackRoleRank 和 GridFightRankSkillModify 按 150702xx 核对。
fn install_back(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    star: usize,
) -> Result<(), String> {
    scene.set_automatic();
    scene.prefer_common_attack(SKILL, Element::Fire, [10, 10], true);
    scene.prefer_common_attack(ULTIMATE, Element::Fire, [0, 0], true);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
    let rank = input.eidolons;
    let ranks = f64::from(u8::from(rank >= 3) + u8::from(rank >= 5));
    scene.add_team_multiplier(ranks * 0.07, ranks * 0.02);
    let extra = [0.75, 0.9, 1.2][star];
    let team_bonus = [0.5, 0.6, 0.8][star];
    let enemy = vec![
        bonus(Property::DefenseReductionTaken, 0.3),
        bonus(Property::Vulnerability, team_bonus),
    ];
    if rank >= 1 {
        // 一魂减抗来自结界，后续入场的敌人首次受击前就已生效。
        let resist = status(
            scene,
            RESISTANCE,
            vec![bonus(Property::Bonus(Attribute::Resistance), -0.2)],
        )?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![apply(&resist, EnemyAuraRecipients)],
        );
        for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
            listen(
                scene,
                event,
                None,
                vec![apply(&resist, Target::EventTarget)],
            );
        }
    }
    let mark = status(scene, MARK, enemy)?;
    let mut team = vec![bonus(
        Property::DamageBonus,
        team_bonus + if rank >= 4 { 0.5 } else { 0. },
    )];
    team.push(bonus(Property::UltimateDamageBonus, extra));
    let mut shared = Vec::new();
    if rank >= 2 {
        let ultimate = status(
            scene,
            E2_ULTIMATE,
            vec![bonus(Property::UltimateAsFollowUp, 1.)],
        )?;
        shared.push(apply(&ultimate, ParticipantRoster));
        team.push(bonus(Property::InsertDamageBonus, 0.75));
    }
    let aura = status(scene, ZONE, team)?;
    shared.push(apply(&aura, TeamAuraRecipients));
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        listen(scene, event, None, shared.clone());
    }
    let fury = status(
        scene,
        FURY,
        vec![
            bonus(Property::Bonus(Attribute::CritRate), 0.2),
            bonus(Property::CritDamage, [0.6, 0.9, 1.2][star]),
            bonus(Property::DamageBonus, extra),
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
                    right: n([0.6, 1., 1.4][star]).into(),
                },
            },
        ],
    )?;
    shared.extend([apply(&fury, SelfUnit), apply(&mark, AllEnemies)]);
    scene.add_opening(priority::EnterBattle::CharacterBuff, shared);
    let owner = scene.owner();
    listen(
        scene,
        BattleEvent::HpLost,
        Some(owner),
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );

    scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    // 后台单独装配追击，与前台充能分属不同形态，可复用 0 号槽。
    scene.set_variable(CHARGE, 0.)?;
    // 后台常驻结界，追击不耗血，按后台独立充能判断。
    let charged = Condition::Compare {
        left: CHARGE.read(),
        comparison: Comparison::GreaterEqual,
        right: n(base::follow_up_cost(rank)),
    };
    scene.add_persistent_listener(
        charged.clone(),
        PersistentResponse::FollowUp {
            action: FOLLOW.into(),
        },
    );
    listen(
        scene,
        BattleEvent::AttackCompleted,
        None,
        vec![when(
            Condition::Any {
                conditions: vec![
                    Condition::AllyAttackHitEnemy,
                    Condition::EventFlag {
                        flag: EventFlag::SourceIsSelf,
                    },
                ],
            },
            vec![
                Effect::ForEachAttackTarget {
                    effects: vec![apply(&mark, ContextTarget)],
                },
                change(1.),
                when(
                    charged,
                    vec![Effect::RequestUniqueFollowUp {
                        action: FOLLOW.into(),
                        inherit_primary: false,
                    }],
                ),
            ],
        )],
    );
    scene.set_actions(vec![
        skill(input, star, false),
        ultimate(input, star),
        skill(input, star, true),
    ]);
    Ok(())
}
