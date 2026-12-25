//! 老主顾按敌方实例持有。换标时同步更新昔涟的专属减防，追击出队时重新选择当前老主顾。
use super::*;
use crate::content::characters::remembrance::cyrene::blessings::refresh_cipher;
use crate::{dynamic_scope::DynamicScope, expression::TargetHealthField};

/// 选人任务的临时变量，随任务帧释放，与角色的持久槽位分开。
const MAX_HP: VariableKey = VariableKey::new(0, "cipher/max_hp");

/// 技能主动换标，清理范围包含暂时不可选的敌人。
pub(super) fn designate(target: Target) -> Vec<Effect> {
    vec![
        remove(PATRON, EnemyAuraRecipients),
        apply(PATRON, target),
        refresh_cipher(),
    ]
}

/// 脚本先洗牌再按生命上限降序排列。这里先取最高值，再按随机顺序取首个同值者。
/// 上限只在这次选人期间有效，跨波或嵌套攻击不会覆盖账本变量。
pub(super) fn highest() -> Effect {
    let scope = DynamicScope::TaskTemplate;
    let hp = Expr::TargetHealth {
        target: ContextTarget,
        field: TargetHealthField::MaxHp,
    };
    let first = all(vec![
        not(has(PATRON, AllEnemies)),
        Condition::Compare {
            left: hp.clone(),
            comparison: Comparison::Equal,
            right: Expr::ScopedVariable {
                scope,
                key: MAX_HP.into(),
            },
        },
    ]);
    Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::HighestMaxHp,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::WithDynamicScope {
            scope,
            effects: vec![
                Effect::SetScopedDynamicValue {
                    scope,
                    key: MAX_HP.into(),
                    value: hp,
                },
                remove(PATRON, EnemyAuraRecipients),
                Effect::WithTargets {
                    selection: TargetSelection {
                        order: TargetOrder::Random,
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![when(first, vec![apply(PATRON, ContextTarget)])],
                },
                refresh_cipher(),
            ],
        }],
    }
}

/// 保留可选的老主顾，失效时再按当前场上的生命上限补选。
fn restore() -> Effect {
    when(not(has(PATRON, AllEnemies)), vec![highest()])
}

/// 追击在实际出手时扣次数。受控时保留请求，解除后检查存活目标和当前额度。
fn request() -> Effect {
    when(
        all(vec![
            compare(read(PENDING), Comparison::Greater, 0.),
            compare(read(USED), Comparison::Equal, 0.),
            Condition::CanFollowUp,
            Condition::HasSelectableEnemy,
        ]),
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}

/// 四魂响应一次完整受击，包括赛飞儿本人的攻击。附加伤害沿用她自己的攻击面板。
fn additional(mut effects: Vec<Effect>) -> Effect {
    effects.push(Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: n(0.5),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: EventTarget,
        counts_as_hit: false,
    });
    when(
        all(vec![Condition::EventSourceInTeam, has(PATRON, EventTarget)]),
        effects,
    )
}

/// 先按角色增益档位指定老主顾，再允许秘技和其他开场攻击记账。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: &Kit,
) -> Result<(), String> {
    register(scene, PATRON, &[], None, None)?;
    let mut opening = vec![restore()];
    let mut cleanup = vec![
        remove(PATRON, EnemyAuraRecipients),
        refresh_cipher(),
        Effect::SetDynamicValue {
            key: PENDING.into(),
            value: n(0.),
            target: EventTarget,
        },
    ];
    if kit.vulnerability > 0. {
        register(
            scene,
            AURA,
            &[(Property::Vulnerability, kit.vulnerability)],
            None,
            None,
        )?;
        opening.push(apply(AURA, EnemyAuraRecipients));
        cleanup.push(remove(AURA, EnemyAuraRecipients));
        for event in [
            BattleEvent::EnemyEntered,
            BattleEvent::EnemyPhaseChanged,
            BattleEvent::Revive,
        ] {
            listen(
                scene,
                event,
                false,
                vec![when(
                    not(Condition::EventTargetInTeam),
                    vec![apply(AURA, EventTarget)],
                )],
            );
        }
    }
    // Insert_Buffer 在换波时可恢复此前因敌方退场而无法执行的追击。
    opening.push(request());
    scene.add_wave_opening(priority::EnterBattle::CharacterBuff, opening.clone());
    listen(scene, BattleEvent::Revive, true, opening);
    listen(scene, BattleEvent::Death, true, cleanup);
    for event in [BattleEvent::EnemyDefeated, BattleEvent::TurnStart] {
        listen(scene, event, false, vec![restore()]);
    }
    for event in [BattleEvent::EnemyPhaseChanged, BattleEvent::EnemyReinforced] {
        listen(scene, event, false, vec![restore(), request()]);
    }
    listen(scene, BattleEvent::TurnStart, true, vec![set(USED, n(0.))]);
    listen(
        scene,
        BattleEvent::AfterAttack,
        false,
        vec![when(
            all(vec![
                Condition::TeammateAttackHitModifier { id: PATRON.into() },
                compare(read(USED), Comparison::Equal, 0.),
            ]),
            vec![set(PENDING, n(1.)), request()],
        )],
    );
    listen(
        scene,
        BattleEvent::FollowUpReadyAfterControl,
        true,
        vec![request()],
    );
    if b.eidolons >= 4 {
        let mut effects = if !kit.back && b.traces.b1 {
            actions::refresh_crit()
        } else {
            Vec::new()
        };
        effects.push(apply(E2, EventTarget));
        listen(
            scene,
            BattleEvent::UnitAttacked,
            false,
            vec![additional(effects)],
        );
    }
    scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    scene.prefer_enemy(FOLLOW.name(), PATRON.name());
    Ok(())
}
