//! 逐击使用扣盾和扣血之和记账。换标、速度变化和翻飞之币跨档只影响后续记录。
use super::*;

/// 命中时按总速度选择行迹档位。
pub(super) fn speed_at_least(speed: f64) -> Condition {
    compare(
        Expr::Attribute {
            stat: Attribute::Speed,
            read: Read::Total,
        },
        Comparison::GreaterEqual,
        speed,
    )
}

fn self_hit(attack_type: AttackType) -> Condition {
    all(vec![
        Condition::EventFlag {
            flag: EventFlag::SourceIsSelf,
        },
        Condition::HitAttackType { attack_type },
    ])
}

/// 致死一击时目标生命已归零，直接读受击者持有的标记层数。
fn rate(kit: &Kit) -> Effect {
    let stacks = Expr::ModifierStacks {
        id: PATRON.into(),
        target: EventTarget,
    };
    Effect::Conditional {
        condition: compare(stacks, Comparison::Greater, 0.),
        then_effects: vec![set(RATE, n(kit.main_ratio))],
        else_effects: vec![set(RATE, n(kit.other_ratio))],
    }
}

/// 六魂只增加赛飞儿本人天赋追击的比例。先合并比例，再应用一魂、行迹和秘技增幅。
pub(super) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, kit: &Kit) {
    let mut record = vec![rate(kit)];
    if let Some(bonus) = &kit.extra_record {
        record.push(set(RATE, add(read(RATE), bonus.clone())));
    }
    if b.eidolons >= 6 {
        record.push(when(
            all(vec![
                self_hit(AttackType::Insert),
                Condition::ActionKind {
                    kind: ActionKind::FollowUp,
                },
            ]),
            vec![set(RATE, add(read(RATE), n(0.16)))],
        ));
    }
    if !kit.back && b.traces.b1 {
        record.push(Effect::Conditional {
            condition: speed_at_least(170.),
            then_effects: vec![set(RATE, mul(read(RATE), n(2.)))],
            else_effects: vec![when(
                speed_at_least(140.),
                vec![set(RATE, mul(read(RATE), n(1.5)))],
            )],
        });
    }
    if !kit.back && b.technique {
        record.push(when(
            self_hit(AttackType::Maze),
            vec![set(RATE, mul(read(RATE), n(3.)))],
        ));
    }
    let mut damage = Expr::Event {
        field: EventValue::EffectiveDamage,
    };
    if b.eidolons >= 1 {
        damage = mul(n(1.5), damage);
    }
    record.push(set(RECORD, add(read(RECORD), mul(damage, read(RATE)))));
    listen(
        scene,
        BattleEvent::DamageResolved,
        false,
        vec![when(
            all(vec![
                Condition::EventSourceInTeam,
                not(Condition::EventTargetInTeam),
                not(Condition::HitAttackType {
                    attack_type: AttackType::TrueDamage,
                }),
            ]),
            record,
        )],
    );
}

/// 单体真伤共五段，每段读取当前账本的 5%。真伤本身不入账。
pub(super) fn single() -> Vec<Effect> {
    vec![
        Effect::TrueDamage {
            amount: mul(read(RECORD), n(0.05)),
            target: AbilityTarget
        };
        5
    ]
}

/// 群攻可能使敌方减员。先固定存活人数与人均真伤，再逐个施加。
pub(super) fn split(area: TargetArea) -> Vec<Effect> {
    vec![
        set(COUNT, n(0.)),
        enemies(area, vec![set(COUNT, add(read(COUNT), n(1.)))]),
        when(
            compare(read(COUNT), Comparison::Greater, 0.),
            vec![
                set(
                    SHARE,
                    Expr::Divide {
                        left: mul(read(RECORD), n(0.75)).into(),
                        right: read(COUNT).into(),
                    },
                ),
                enemies(
                    area,
                    vec![Effect::TrueDamage {
                        amount: read(SHARE),
                        target: ContextTarget,
                    }],
                ),
            ],
        ),
    ]
}
