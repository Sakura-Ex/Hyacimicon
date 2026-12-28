//! 千冶·刃本体与前台的结界、失血充能和追击。
mod generated_ai;
use crate::{
    content::characters::{n, skill_growth_steps as growth},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllEnemies, ContextTarget, EnemyAuraRecipients, EventSource, ParticipantRoster,
    SelfUnit, TeamAuraRecipients,
};

const BASIC: ActionKey = ActionKey::new("blade_sp.basic");
const SKILL: ActionKey = ActionKey::new("blade_sp.skill");
const ULTIMATE: ActionKey = ActionKey::new("blade_sp.ultimate");
const FOLLOW: ActionKey = ActionKey::new("blade_sp.follow");
const ZONE: ModifierKey = ModifierKey::new("blade_sp.zone");
const TIME: VariableKey = VariableKey::new(3, "blade_sp.remaining_av");
const LOCK: ModifierKey = ModifierKey::new("blade_sp.lock");
const FIRE: ModifierKey = ModifierKey::new("blade_sp.fire");
const TAUNT: ModifierKey = ModifierKey::new("blade_sp.taunt");
const TEAM: ModifierKey = ModifierKey::new("blade_sp.team");
const CHARGE: VariableKey = VariableKey::new(0, "blade_sp.charge");
const BANK: VariableKey = VariableKey::new(1, "blade_sp.overflow");

const E1: ModifierKey = ModifierKey::new("blade_sp.e1");
const E2: ModifierKey = ModifierKey::new("blade_sp.e2");
const E2_ULTIMATE: ModifierKey = ModifierKey::new("blade_sp.e2.ultimate");
const E6: VariableKey = VariableKey::new(2, "blade_sp.e6");
const TECH: ModifierKey = ModifierKey::new("blade_sp.technique");
const DURATION: f64 = 10000. / 70.;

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
fn accumulate(key: VariableKey, amount: Expr, cap: f64) -> Effect {
    key.set(Expr::Minimum {
        left: add(key.read_or(0.), amount).into(),
        right: n(cap).into(),
    })
}
fn compare(left: Expr, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(value),
    }
}
fn set_remaining(remaining_av: Expr) -> Effect {
    Effect::SetTimer {
        key: TIME.into(),
        speed: 70.,
        remaining_av,
    }
}
fn remaining() -> Expr {
    TIME.read_or(0.)
}
fn active() -> Condition {
    compare(remaining(), Comparison::Greater, 0.)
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
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: ModifierKey, target: Target) -> Effect {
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
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    let kind = match id {
        TAUNT => Some(StatusKind::Control),
        FIRE => Some(StatusKind::Debuff),
        _ => None,
    };
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: ticks.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
            },
            kind.map(|kind| StatusRule {
                kind,
                dispellable: true,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Blade SP modifier {id}"))
}
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let subject = own.then(|| scene.owner().into());
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        subject,
        event,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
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
/// 按最大生命值倍率构造一次火属性命中。配置击破伤害时，在伤害后按 `stance` 削韧。
pub(crate) fn hit(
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
fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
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

/// 本体与货币战争前后台共用追击消耗，各自判断当前能否出手。
pub(crate) fn follow_up_cost(rank: u8) -> f64 {
    if rank >= 2 {
        7.
    } else {
        9.
    }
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
        let cost = follow_up_cost(b.eidolons);
        let talent = 15. + growth(b.levels.talent + 2 * u8::from(b.eidolons >= 3));
        effects.extend([
            CHARGE.set(sub(CHARGE.read_or(0.), n(cost))),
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
                vec![set_remaining(add(remaining(), n(0.15 * DURATION)))],
            ));
        }
        action(FOLLOW, ActionKind::FollowUp, 30., effects)
    } else {
        action(SKILL, ActionKind::Skill, 30., effects)
    }
}
fn update_lock() -> Effect {
    choose(
        all(vec![active(), enough_hp()]),
        vec![remove(LOCK, SelfUnit)],
        vec![apply(LOCK, SelfUnit)],
    )
}
fn e2_aura() -> [Effect; 2] {
    [
        apply(E2, TeamAuraRecipients),
        apply(E2_ULTIMATE, ParticipantRoster),
    ]
}
fn ultimate(b: &CharacterBuild, level: f64) -> Action {
    let mut open = vec![
        apply(FIRE, AllEnemies),
        consume(0.2),
        set_remaining(n(DURATION)),
        apply(ZONE, SelfUnit),
        update_lock(),
    ];
    if b.eidolons >= 1 {
        open.push(apply(E1, EnemyAuraRecipients));
    }
    if b.traces.b3 {
        open.push(apply(TEAM, TeamAuraRecipients));
    }
    let ratio = (2.1 + 0.14 * level) * if b.eidolons >= 6 { 1.5 } else { 1. };
    let mut attack = hit(b, AllEnemies, AttackType::Ultimate, ratio, 20.);
    attack.push(Effect::AttackFinish);
    let mut effects = vec![choose(active(), attack, open)];
    if b.traces.b1 {
        effects.extend([
            Effect::DynamicEnergy {
                amount: BANK.read_or(0.),
                target: SelfUnit,
            },
            BANK.set(n(0.)),
        ]);
    }
    action(ULTIMATE, ActionKind::Ultimate, 5., effects)
}

// 排队期间退界或降至 1 点生命时保留充能。实际出手才扣除，追击本身也能充能。
fn talent(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    let threshold = follow_up_cost(b.eidolons);
    let condition = all(vec![
        active(),
        enough_hp(),
        compare(CHARGE.read_or(0.), Comparison::GreaterEqual, threshold),
    ]);
    scene.add_persistent_listener(
        condition.clone(),
        PersistentResponse::FollowUp {
            action: FOLLOW.into(),
        },
    );
    let ready = when(
        condition,
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    );
    let charge = CHARGE.set(add(CHARGE.read_or(0.), n(1.)));
    listen(
        scene,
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
            scene,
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
            all(vec![
                active(),
                compare(E6.read_or(0.), Comparison::Equal, 0.),
            ]),
            vec![E6.set(n(1.)), charge, ready.clone()],
        );
        listen(scene, BattleEvent::HpLost, true, vec![extra]);
        listen(
            scene,
            BattleEvent::NormalTurnStartEnd,
            false,
            vec![E6.set(n(0.))],
        );
    }
    listen(
        scene,
        BattleEvent::Heal,
        false,
        vec![when(
            Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            vec![update_lock(), ready],
        )],
    );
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
fn energy(scene: &mut CharacterSetup<'_>) {
    listen(
        scene,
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
        scene,
        BattleEvent::EnergyOverflow,
        true,
        vec![accumulate(BANK, amount, 80.)],
    );
}
fn countdown(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    // 结界销毁关闭能量条，G_EnergyCount 仅在入场时初始化。
    let mut close = vec![remove(ZONE, SelfUnit), apply(LOCK, SelfUnit)];
    if b.eidolons >= 6 {
        close.push(E6.set(n(0.)));
    }
    if b.eidolons >= 1 {
        close.push(Effect::RevokeModifier { id: E1.into() });
        for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
            listen(
                scene,
                event,
                false,
                vec![when(active(), vec![apply(E1, Target::EventTarget)])],
            );
        }
    }
    if b.traces.b3 {
        close.push(Effect::RevokeModifier { id: TEAM.into() });
    }
    if b.traces.b1 {
        close.push(floor_energy());
    }
    scene.add_trigger(Trigger::on_timer(scene.owner(), TIME.name(), close.clone()));
    // 保命会提前结束结界。先恢复生命并取消计时，再移除本人状态。
    close.insert(0, set_remaining(n(0.)));
    close.insert(0, Effect::RestoreEventHp { fraction: 0.5 });
    let mut rescue = Trigger::new(
        scene.owner(),
        BattleEvent::BeforeIncapacitation,
        vec![when(active(), close)],
    );
    rescue.subject = Some(scene.owner().into());
    // OnLimboWaitHeal：结界自救（-80）先于藿藿二魂救援（-70）。
    scene.add_trigger_at(-80, rescue);
    for event in [
        BattleEvent::HpLost,
        BattleEvent::Revive,
        BattleEvent::TurnStart,
        BattleEvent::ExtraTurnStart,
    ] {
        listen(scene, event, true, vec![update_lock()]);
    }
}

/// 为当前实例登记普通和结界内动作，以及结界倒计时、救援和能量溢出规则。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let level = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    scene.declare_variable(CHARGE)?;
    scene.declare_variable(TIME)?;
    if b.eidolons >= 6 {
        scene.declare_variable(E6)?;
    }
    let mut start = vec![apply(LOCK, SelfUnit)];
    status(
        scene,
        LOCK,
        vec![bonus(Property::Restrict(Permission::Skill), 1.)],
        None,
    )?;
    status(
        scene,
        TAUNT,
        vec![bonus(Property::ForcedTaunt, 1.)],
        Some(1),
    )?;
    status(
        scene,
        FIRE,
        vec![
            bonus(Property::DefenseReductionTaken, 0.2 + 0.01 * level),
            bonus(Property::Vulnerability, 0.3 + 0.02 * level),
        ],
        Some(2),
    )?;
    let mut zone = vec![
        bonus(Property::Bonus(Attribute::CritRate), 0.2),
        bonus(Property::CritDamage, 0.3 + 0.03 * level),
    ];
    if b.traces.b1 {
        scene.declare_variable(BANK)?;
        energy(scene);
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
            .any(|(owner, path)| *owner != scene.owner() && *path == CharacterPath::Nihility)
        {
            shared.push(bonus(Property::UltimateDamageBonus, 0.75));
        } else {
            zone.push(bonus(Property::DamageBonus, 0.75));
        }
        status(scene, TEAM, shared, None)?;
    }
    status(scene, ZONE, zone, None)?;
    if b.eidolons >= 1 {
        status(
            scene,
            E1,
            vec![bonus(Property::Bonus(Attribute::Resistance), -0.2)],
            None,
        )?;
    }
    if b.eidolons >= 2 {
        status(
            scene,
            E2,
            vec![bonus(Property::InsertDamageBonus, 0.75)],
            None,
        )?;
        status(
            scene,
            E2_ULTIMATE,
            vec![bonus(Property::UltimateAsFollowUp, 1.)],
            None,
        )?;
        start.extend(e2_aura());
    }
    if b.technique {
        status(
            scene,
            TECH,
            vec![bonus(Property::DamageReduction, 0.9)],
            Some(2),
        )?;
        start.extend([apply(TECH, SelfUnit), apply(TAUNT, AllEnemies)]);
        start.extend(toughness(b, AllEnemies, 20.));
    }
    if b.traces.b3 || b.eidolons >= 2 {
        let mut refresh = vec![];
        if b.traces.b3 {
            refresh.push(when(active(), vec![apply(TEAM, TeamAuraRecipients)]));
        }
        if b.eidolons >= 2 {
            refresh.extend(e2_aura());
        }
        listen(scene, BattleEvent::MemospriteEnter, false, refresh.clone());
        listen(scene, BattleEvent::Revive, false, refresh);
    }
    generated_ai::install(scene, SKILL).ultimate_override =
        Some((ZONE.into(), generated_ai::ZONE_PRIORITY as i32));
    // 两套普攻均不引用 DefaultNormalSkill 的正式优先标记。
    scene.prefer_enemy(BASIC.name(), TAUNT.name());
    scene.register_blast(
        BASIC,
        Element::Fire,
        generated_ai::BASIC_WEIGHTS,
        false,
        SingleAttackScoring::StrengthWithoutMark,
    );
    scene.prefer_common_attack(SKILL, Element::Fire, [0, 0], false);
    scene.auto_blast_attack(
        SKILL,
        AutoBlastAttack {
            attack: BASIC.into(),
            precheck: Some(
                [generated_ai::BASIC_PRE, [0, 0, 0]].map(|weights| BlastScoring {
                    element: Element::Fire,
                    single: SingleAttackScoring::Health,
                    weights,
                    prefer_lowest_hp: false,
                }),
            ),
            by_sp: vec![0.],
        },
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.add_opening(priority::EnterBattle::CharacterBuff, start);
    scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    countdown(scene, b);
    talent(scene, b);
    scene.set_actions(vec![
        skill(b, false),
        basic(b),
        ultimate(b, level),
        skill(b, true),
    ]);
    Ok(())
}
