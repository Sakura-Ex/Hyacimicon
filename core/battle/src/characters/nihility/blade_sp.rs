//! 4.7 Avatar_MortenaxBlade_00_Ability。基础角色与货币战争前台共用。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, SelfUnit};

const BASIC: &str = "blade_sp.basic";
const FOLLOW: &str = "blade_sp.follow";
const ZONE: &str = "blade_sp.zone";
const TIME: &str = "blade_sp.remaining_av";
const LOCK: &str = "blade_sp.lock";
const FIRE: &str = "blade_sp.fire";
const TAUNT: &str = "blade_sp.taunt";
const TEAM: &str = "blade_sp.team";
const CHARGE: &str = "blade_sp.charge";
const BANK: &str = "blade_sp.overflow";

const E1: &str = "blade_sp.e1";
const E2: &str = "blade_sp.e2";
const E6: &str = "blade_sp.e6";
const TECH: &str = "blade_sp.technique";
const DURATION: f64 = 10000. / 70.;

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn sub(left: Expr, right: Expr) -> Expr {
    Expr::Subtract {
        left: left.into(),
        right: right.into(),
    }
}
fn accumulate(key: &str, amount: Expr, cap: f64) -> Effect {
    set(
        key,
        Expr::Minimum {
            left: add(var(key), amount).into(),
            right: n(cap).into(),
        },
    )
}
fn compare(left: Expr, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(value),
    }
}
fn active() -> Condition {
    compare(var(TIME), Comparison::Greater, 0.)
}
fn enough_hp() -> Condition {
    compare(
        Expr::TargetHealth {
            target: SelfUnit,
            field: TargetHealthField::Hp,
        },
        Comparison::Greater,
        1.,
    )
}
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn choose(condition: Condition, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}
fn when(condition: Condition, effects: Vec<Effect>) -> Effect {
    choose(condition, effects, vec![])
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn status(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
        return Err(format!("conflicting Blade SP modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            burn_ratio: None,
            lifetime: ticks.map(|ticks| Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
    );
    Ok(())
}
fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        subject: own.then(|| b.owner.clone()),
        event,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}
fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}
fn consume(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: SelfUnit,
    }
}
fn toughness(b: &CharacterBuild, target: Target, amount: f64) -> Option<Effect> {
    b.break_damage
        .map(|break_damage| Effect::ElementalToughness {
            amount,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        })
}
fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    effects.extend(toughness(b, target, stance));
    effects
}
fn action(id: &str, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: if kind == ActionKind::Ultimate {
            160.
        } else {
            0.
        },
        energy_gain,
        effects,
    }
}
fn basic(b: &CharacterBuild) -> Action {
    let ratio = 0.2 + 0.05 * f64::from(b.levels.basic + u8::from(b.eidolons >= 5));
    let single = hit(b, AbilityTarget, AttackType::Direct, ratio, 10.);
    let mut enhanced = vec![];
    for _ in 0..5 {
        enhanced.extend(hit(b, AbilityTarget, AttackType::Direct, ratio * 0.4, 2.));
    }
    action(
        BASIC,
        ActionKind::Basic,
        20.,
        vec![
            choose(active(), enhanced, single),
            apply(TAUNT, AbilityTarget),
            Effect::AttackFinish,
        ],
    )
}
fn skill(b: &CharacterBuild, follow: bool) -> Action {
    let multiplier = 1. + 0.1 * growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
    let ty = if follow {
        AttackType::Insert
    } else {
        AttackType::Direct
    };
    let mut effects = vec![];
    if follow {
        let cost = if b.eidolons >= 2 { 7. } else { 9. };
        let talent = 15. + growth(b.levels.talent + 2 * u8::from(b.eidolons >= 3));
        effects.extend([
            set(CHARGE, sub(var(CHARGE), n(cost))),
            Effect::RegenerateEnergy {
                amount: n(talent),
                target: SelfUnit,
            },
        ]);
    }
    effects.push(consume(0.1));
    effects.extend(hit(b, AllEnemies, ty, 0.36 * multiplier, 10.));
    effects.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(b, ContextTarget, ty, 0.12 * multiplier, 5.),
    });
    effects.push(Effect::AttackFinish);
    if follow {
        if b.eidolons >= 1 {
            effects.push(when(
                active(),
                vec![set(TIME, add(var(TIME), n(0.15 * DURATION)))],
            ));
        }
        action(FOLLOW, ActionKind::FollowUp, 30., effects)
    } else {
        action("blade_sp.skill", ActionKind::Skill, 30., effects)
    }
}
fn update_lock() -> Effect {
    choose(
        all(vec![active(), enough_hp()]),
        vec![remove(LOCK, SelfUnit)],
        vec![apply(LOCK, SelfUnit)],
    )
}
fn ultimate(b: &CharacterBuild, level: f64) -> Action {
    let mut open = vec![
        apply(FIRE, AllEnemies),
        consume(0.2),
        set(TIME, n(DURATION)),
        apply(ZONE, SelfUnit),
        update_lock(),
    ];
    if b.eidolons >= 1 {
        open.push(apply(E1, AllEnemies));
    }
    if b.traces.b3 {
        open.push(apply(TEAM, AllAllies));
    }
    let ratio = (2.1 + 0.14 * level) * if b.eidolons >= 6 { 1.5 } else { 1. };
    let mut attack = hit(b, AllEnemies, AttackType::Ultimate, ratio, 20.);
    attack.push(Effect::AttackFinish);
    let mut effects = vec![choose(active(), attack, open)];
    if b.traces.b1 {
        effects.extend([
            Effect::DynamicEnergy {
                amount: var(BANK),
                target: SelfUnit,
            },
            set(BANK, n(0.)),
        ]);
    }
    action("blade_sp.ultimate", ActionKind::Ultimate, 5., effects)
}

// 满额后保留多出的充能。每次追击执行时才扣除，追击本身也会再次触发攻击结束。
fn talent(m: &mut Mechanics, b: &CharacterBuild) {
    let threshold = if b.eidolons >= 2 { 7. } else { 9. };
    let ready = when(
        all(vec![
            active(),
            enough_hp(),
            compare(var(CHARGE), Comparison::GreaterEqual, threshold),
            Condition::CanFollowUp,
        ]),
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    );
    let charge = set(CHARGE, add(var(CHARGE), n(1.)));
    listen(
        m,
        b,
        BattleEvent::AttackCompleted,
        false,
        vec![when(
            all(vec![
                active(),
                Condition::Any {
                    conditions: vec![
                        Condition::AllyAttackHitEnemy,
                        Condition::EventFlag {
                            flag: EventFlag::SourceIsSelf,
                        },
                    ],
                },
            ]),
            vec![
                Effect::ForEachAttackTarget {
                    effects: vec![apply(FIRE, ContextTarget)],
                },
                charge.clone(),
                ready.clone(),
            ],
        )],
    );
    if b.traces.b2 {
        listen(
            m,
            b,
            BattleEvent::AfterBeingAttacked,
            true,
            vec![when(
                active(),
                vec![apply(FIRE, EventSource), charge.clone(), ready.clone()],
            )],
        );
    }
    if b.eidolons >= 6 {
        let extra = when(
            all(vec![active(), compare(var(E6), Comparison::Equal, 0.)]),
            vec![set(E6, n(1.)), charge, ready.clone()],
        );
        listen(m, b, BattleEvent::HpConsumed, true, vec![extra.clone()]);
        listen(
            m,
            b,
            BattleEvent::DamageResolved,
            false,
            vec![when(
                Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
                vec![extra],
            )],
        );
        listen(m, b, BattleEvent::TurnEnd, false, vec![set(E6, n(0.))]);
    }
    listen(
        m,
        b,
        BattleEvent::Heal,
        false,
        vec![when(
            Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            vec![update_lock(), ready.clone()],
        )],
    );
    listen(m, b, BattleEvent::ActionEnd, false, vec![ready]);
}
fn floor_energy() -> Effect {
    when(
        compare(
            Expr::TargetEnergy { target: SelfUnit },
            Comparison::Less,
            120.,
        ),
        vec![Effect::DynamicEnergy {
            amount: sub(n(120.), Expr::TargetEnergy { target: SelfUnit }),
            target: SelfUnit,
        }],
    )
}
fn energy(m: &mut Mechanics, b: &CharacterBuild) {
    listen(
        m,
        b,
        BattleEvent::EnergyGained,
        true,
        vec![when(
            compare(
                Expr::TargetEnergy { target: SelfUnit },
                Comparison::GreaterEqual,
                160.,
            ),
            vec![Effect::Dispel {
                kind: StatusKind::Debuff,
                count: None,
                target: SelfUnit,
            }],
        )],
    );
    let amount = Expr::Event {
        field: EventValue::ResourceAmount,
    };
    listen(
        m,
        b,
        BattleEvent::EnergyOverflow,
        true,
        vec![accumulate(BANK, amount, 80.)],
    );
}
fn countdown(m: &mut Mechanics, b: &CharacterBuild) {
    // 结界销毁关闭能量条，G_EnergyCount 仅在入场时初始化。
    let mut close = vec![
        set(TIME, n(0.)),
        remove(ZONE, SelfUnit),
        apply(LOCK, SelfUnit),
    ];
    if b.eidolons >= 1 {
        close.push(remove(E1, AllEnemies));
        for event in [
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
            BattleEvent::EnemyPhaseChanged,
        ] {
            listen(
                m,
                b,
                event,
                false,
                vec![when(active(), vec![apply(E1, AllEnemies)])],
            );
        }
    }
    if b.traces.b3 {
        close.push(remove(TEAM, AllAllies));
    }
    if b.traces.b1 {
        close.push(floor_energy());
    }
    listen(
        m,
        b,
        BattleEvent::TimeAdvanced,
        false,
        vec![when(
            active(),
            vec![
                set(
                    TIME,
                    sub(
                        var(TIME),
                        Expr::Event {
                            field: EventValue::ElapsedAv,
                        },
                    ),
                ),
                when(
                    compare(var(TIME), Comparison::LessEqual, 1e-9),
                    close.clone(),
                ),
            ],
        )],
    );
    // 归零时 HasModifier 不匹配，倒计时仍然可以读取。先恢复生命再移除本人状态。
    close.insert(0, Effect::RestoreEventHp { fraction: 0.5 });
    listen(
        m,
        b,
        BattleEvent::BeforeIncapacitation,
        true,
        vec![when(active(), close)],
    );
    for event in [
        BattleEvent::HpLost,
        BattleEvent::Revive,
        BattleEvent::TurnStart,
        BattleEvent::ExtraTurnStart,
    ] {
        listen(m, b, event, true, vec![update_lock()]);
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    let level = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    let m = &mut scene.mechanics;
    let mut start = vec![apply(LOCK, SelfUnit)];
    status(
        m,
        LOCK,
        vec![bonus(Property::Restrict(Permission::Skill), 1.)],
        None,
    )?;
    status(m, TAUNT, vec![bonus(Property::ForcedTaunt, 1.)], Some(1))?;
    status(
        m,
        FIRE,
        vec![
            bonus(Property::DefenseReductionTaken, 0.2 + 0.01 * level),
            bonus(Property::Vulnerability, 0.3 + 0.02 * level),
        ],
        Some(2),
    )?;
    for (id, kind) in [(TAUNT, StatusKind::Control), (FIRE, StatusKind::Debuff)] {
        m.status_rules.insert(
            id.into(),
            StatusRule {
                kind,
                dispellable: true,
                chance: None,
            },
        );
    }
    let mut zone = vec![
        bonus(Property::Bonus(Attribute::CritRate), 0.2),
        bonus(Property::CritDamage, 0.3 + 0.03 * level),
    ];
    if b.traces.b1 {
        energy(m, b);
        start.push(floor_energy());
    }
    if b.traces.b2 {
        zone.extend([
            bonus(Property::TauntRatio, 10.),
            bonus(Property::DamageReduction, 0.5),
            bonus(Property::Bonus(Attribute::IncomingHealingBonus), 0.5),
        ]);
    }
    if b.traces.b3 {
        let mut shared = vec![bonus(
            Property::DamageBonus,
            if b.eidolons >= 4 { 1. } else { 0.5 },
        )];
        if team
            .paths
            .iter()
            .any(|(owner, path)| owner != &b.owner && *path == CharacterPath::Nihility)
        {
            shared.push(bonus(Property::UltimateDamageBonus, 0.75));
        } else {
            zone.push(bonus(Property::DamageBonus, 0.75));
        }
        status(m, TEAM, shared, None)?;
    }
    status(m, ZONE, zone, None)?;
    if b.eidolons >= 1 {
        status(
            m,
            E1,
            vec![bonus(Property::Bonus(Attribute::Resistance), -0.2)],
            None,
        )?;
    }
    if b.eidolons >= 2 {
        status(
            m,
            E2,
            vec![
                bonus(Property::InsertDamageBonus, 0.75),
                bonus(Property::UltimateAsFollowUp, 1.),
            ],
            None,
        )?;
        start.push(apply(E2, AllAllies));
    }
    if b.technique {
        status(
            m,
            TECH,
            vec![bonus(Property::DamageReduction, 0.9)],
            Some(2),
        )?;
        start.extend([apply(TECH, SelfUnit), apply(TAUNT, AllEnemies)]);
        start.extend(toughness(b, AllEnemies, 20.));
    }
    m.strong_enemy_targets
        .entry(b.owner.clone())
        .or_default()
        .insert(BASIC.into(), TAUNT.into());
    listen(m, b, BattleEvent::BattleStart, false, start);
    countdown(m, b);
    talent(m, b);
    scene.allies[index].actions = vec![
        skill(b, false),
        basic(b),
        ultimate(b, level),
        skill(b, true),
    ];
    Ok(())
}
