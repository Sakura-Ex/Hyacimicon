use super::*;

pub(super) const CLEANSED: &str = "cyrene.cleansed";
const AURA: &str = "cyrene.aura";
const FUTURE: &str = "cyrene.future";
const CONTRIBUTED: &str = "cyrene.contributed";
const FRESH: &str = "cyrene.fresh_field";
const SPEED: &str = "cyrene.speed";

pub(super) fn open_field() -> Vec<Effect> {
    vec![apply(FIELD, SelfUnit), apply(FRESH, SelfUnit)]
}

// 7 至 10 级每级成长 12.5%，其余每级 10%。
fn growth(level: u8) -> f64 {
    1. + 0.1 * f64::from(level - 1) + 0.025 * f64::from(level.saturating_sub(6).min(4))
}

fn opening(input: &CharacterBuild, ids: &BTreeMap<String, u32>) -> f64 {
    let mut amount = if input.eidolons >= 2 { 12. } else { 0. };
    if input.traces.b2 {
        let count = ids
            .iter()
            .filter(|(owner, id)| {
                *owner != &input.owner
                    && (matches!(**id, 1402..=1410 | 1412..=1415 | 8007 | 8008)
                        || character_registration(**id)
                            .is_some_and(|r| r.path == Some(CharacterPath::Remembrance)))
            })
            .count();
        amount += [0., 2., 3., 6.][count.min(3)];
    }
    amount
}

fn capped(left: Expr, cap: f64) -> Expr {
    Expr::Minimum {
        left: Expr::Maximum {
            left: left.into(),
            right: n(0.).into(),
        }
        .into(),
        right: n(cap).into(),
    }
}

fn conversion(target: Attribute, value: Expr) -> PropertyChange {
    PropertyChange {
        property: Property::Conversion {
            target,
            layer: Layer::Extra,
        },
        value,
    }
}

fn future() -> Effect {
    select(
        TargetArea::Row(BattleRow::Front),
        true,
        vec![apply(FUTURE, ContextTarget)],
    )
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    ids: &BTreeMap<String, u32>,
    rules: Field,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let owner = &input.owner;
    let e3 = u8::from(input.eidolons >= 3) * 2;
    let e5 = u8::from(input.eidolons >= 5);
    let field = rules.base_ratio * growth(input.levels.skill + 2 * e5);
    let mut aura = vec![change(
        Property::DamageBonus,
        0.1 * growth(input.levels.talent + e3),
    )];
    let mut start = vec![];
    if input.traces.b3 {
        // Conversion 按状态来源实时求值，所有受益者共用昔涟本人的速度。
        let speed = Expr::Attribute {
            stat: Attribute::Speed,
            read: Read::Total,
        };
        let threshold = Expr::Floor {
            value: capped(add(speed.clone(), n(-179.)), 1.).into(),
        };
        aura.push(conversion(Attribute::DamageBonus, mul(threshold, n(0.2))));
        let excess = capped(add(speed, n(-180.)), 60.);
        define(
            m,
            SPEED,
            1,
            vec![conversion(
                Attribute::ResistancePenetration,
                mul(excess, n(0.02)),
            )],
        )?;
        start.push(apply(SPEED, SelfUnit));
    }
    define(m, AURA, 1, aura)?;
    define(
        m,
        RIPPLE,
        1,
        vec![
            change(
                Property::Bonus(Attribute::CritRate),
                0.25 * growth(input.levels.ultimate + e3),
            ),
            change(
                Property::MaxHpRatio,
                0.024 * f64::from(4 + input.levels.memosprite_talent + e5),
            ),
        ],
    )?;
    for id in [FIELD, FRESH, FUTURE, CONTRIBUTED, CLEANSED] {
        define(m, id, 1, vec![])?;
    }
    define(m, STORIES, 3, vec![])?;
    define(m, DANCES, 24, vec![])?;
    define(
        m,
        DEF_DOWN,
        1,
        vec![change(Property::DefenseReductionTaken, 0.2)],
    )?;

    let area = if rules.include_back {
        TargetArea::All
    } else {
        TargetArea::Row(BattleRow::Front)
    };
    start.push(select(area, false, vec![apply(AURA, ContextTarget)]));
    start.push(future());
    start.extend(gain(opening(input, ids)));
    if input.technique || input.technique_uses > 0 {
        start.extend(open_field());
    }
    listen(m, owner, BattleEvent::BattleStart, None, start);
    listen(
        m,
        owner,
        BattleEvent::TurnStart,
        Some(owner),
        vec![when(
            not(has(RIPPLE, SelfUnit)),
            vec![
                when(not(has(FRESH, SelfUnit)), vec![remove(FIELD, SelfUnit)]),
                remove(FRESH, SelfUnit),
            ],
        )],
    );
    listen(
        m,
        owner,
        BattleEvent::ActionEnd,
        Some(owner),
        vec![future()],
    );

    // 德谬歌直接继承主人的增伤，排除重复施加。
    let front = Condition::EventTargetOnRow {
        row: BattleRow::Front,
    };
    let mut enter = vec![];
    if rules.include_back {
        enter.push(apply(AURA, EventTarget));
    } else {
        enter.push(when(front.clone(), vec![apply(AURA, EventTarget)]));
    }
    if input.traces.b1 {
        enter.push(when(front, vec![apply(FUTURE, EventTarget)]));
    }
    listen(
        m,
        owner,
        BattleEvent::MemospriteEnter,
        None,
        vec![when(Condition::EventSourceIsTeammate, enter)],
    );

    let mut consume = gain(1.);
    consume.push(when(
        not(has(CONTRIBUTED, EventSource)),
        vec![
            apply(CONTRIBUTED, EventSource),
            increment(CONTRIBUTORS, SelfUnit),
        ],
    ));
    let take = remove(FUTURE, EventSource);
    consume.push(if input.traces.b1 {
        when(
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: true,
            },
            vec![take],
        )
    } else {
        take
    });
    listen(
        m,
        owner,
        BattleEvent::ActionStart,
        None,
        vec![when(
            Condition::All {
                conditions: vec![Condition::EventSourceIsTeammate, has(FUTURE, EventSource)],
            },
            consume,
        )],
    );

    let rate = if input.eidolons >= 2 {
        add(
            n(field),
            mul(n(0.06), capped(counter(BLESSED, SelfUnit), 4.)),
        )
    } else {
        n(field)
    };
    listen(
        m,
        owner,
        BattleEvent::DamageResolved,
        None,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::TeamDamageToEnemy,
                    not(Condition::HitAttackType {
                        attack_type: AttackType::TrueDamage,
                    }),
                    has(FIELD, SelfUnit),
                ],
            },
            vec![Effect::EventSourceTrueDamage {
                amount: mul(
                    Expr::Event {
                        field: EventValue::Damage,
                    },
                    rate,
                ),
            }],
        )],
    );
    listen(
        m,
        owner,
        BattleEvent::Death,
        Some(owner),
        vec![select(
            area,
            false,
            vec![remove(AURA, ContextTarget), remove(FUTURE, ContextTarget)],
        )],
    );
    // 系统复活保留原有实例。恢复在场光环，清掉阵亡前的限时结界。
    listen(
        m,
        owner,
        BattleEvent::Revive,
        Some(owner),
        vec![
            select(area, false, vec![apply(AURA, ContextTarget)]),
            remove(FRESH, SelfUnit),
            when(not(has(RIPPLE, SelfUnit)), vec![remove(FIELD, SelfUnit)]),
        ],
    );
    Ok(())
}
