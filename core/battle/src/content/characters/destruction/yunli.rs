//! 云璃本体（1221）的格挡、反击和勘破。
//!
//! 依据 4.8.0（1d1c113d0）Avatar_Yunli_00_Ability、AvatarSkillConfig
//! 122101 至 122104、122107、AvatarRankConfig 及行迹 1221101 至 1221103。

use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element::Physical,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("yunli.basic");
const SKILL: ActionKey = ActionKey::new("yunli.skill");
const ULTIMATE: ActionKey = ActionKey::new("yunli.ultimate");
const COUNTER: ActionKey = ActionKey::new("yunli.counter");
const SLASH: ActionKey = ActionKey::new("yunli.slash");
const CULL: ActionKey = ActionKey::new("yunli.cull");
const TECHNIQUE: ActionKey = ActionKey::new("yunli.technique");
const PARRY: ModifierKey = ModifierKey::new("yunli.parry");
/// 格挡后已有单位取得行动权，允许在该回合结束时结算落空。
const EXPIRES: ModifierKey = ModifierKey::new("yunli.parry_expires");
const TAUNT: ModifierKey = ModifierKey::new("yunli.taunt");
const CRIT: ModifierKey = ModifierKey::new("yunli.crit");
const READY: ModifierKey = ModifierKey::new("yunli.cull_ready");
const ATTACK: ModifierKey = ModifierKey::new("yunli.attack");
const IGNORE: ModifierKey = ModifierKey::new("yunli.e2");
const RESIST: ModifierKey = ModifierKey::new("yunli.e4");
const ENHANCE: ModifierKey = ModifierKey::new("yunli.intuit");
const OPENING: ModifierKey = ModifierKey::new("yunli.opening");

fn scaled(value: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(value),
        right: Box::new(n(factor)),
    }
}

fn hit(
    b: &CharacterBuild,
    target: Target,
    kind: AttackType,
    ratio: Expr,
    stance: f64,
) -> Vec<Effect> {
    attack_hit(Physical, target, kind, ratio, stance, b.break_damage)
}

/// 以动作主目标为中心结算一段扩散，邻位各自削韧。
pub(crate) fn blast(
    b: &CharacterBuild,
    kind: AttackType,
    main: Expr,
    adjacent: Expr,
    stance: [f64; 2],
) -> Vec<Effect> {
    let mut effects = hit(b, AbilityTarget, kind, main, stance[0]);
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, kind, adjacent, stance[1]),
    });
    vec![Effect::AttackSegment { effects }]
}

/// 生成“勘破·灭”的扩散与弹射。调用方传入整次扩散倍率、单次弹射倍率和次数。
///
/// 前七段各占扩散的 12%，末段占 16%。每次弹射独立抽取目标，允许重复命中。
/// 攻击分类别名和整次攻击的收尾由调用方设置。
pub(crate) fn cull(
    b: &CharacterBuild,
    main: Expr,
    adjacent: Expr,
    bounce: Expr,
    count: f64,
) -> Vec<Effect> {
    let split = |part| {
        blast(
            b,
            AttackType::Insert,
            scaled(main.clone(), part),
            scaled(adjacent.clone(), part),
            [20. * part, 10. * part],
        )
    };
    let mut effects = vec![Effect::Repeat {
        count: n(7.),
        effects: split(0.12),
    }];
    effects.extend(split(0.16));
    effects.push(Effect::DynamicBounce {
        hits: n(count),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(b, ContextTarget, AttackType::Insert, bounce, 5.),
    });
    effects
}

fn add(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(key: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: key.into(),
        target,
        from_any_source: false,
    }
}

fn has(key: ModifierKey) -> Condition {
    Condition::HasModifier {
        id: key.into(),
        target: SelfUnit,
    }
}

fn branch(condition: Condition, then_effects: Vec<Effect>, else_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}

fn request(key: ActionKey, prefer_source: bool) -> Effect {
    Effect::RequestReactiveFollowUp {
        action: key.into(),
        prefer_source,
    }
}

fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 格挡与嘲讽由同一次反击或到期事件清除。行迹和四魂按云璃自己的回合计时。
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    one_turn: bool,
) -> Result<(), String> {
    let status = (id == TAUNT).then_some(StatusRule {
        kind: StatusKind::Control,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: one_turn.then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
            },
            status,
        )
        .map_err(|key| format!("conflicting Yunli modifier {key:?}"))
}

/// 格挡期间禁用终结技。二行迹同时提供控制免疫和减伤。
fn statuses(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, crit: f64) -> Result<(), String> {
    let mut guard = vec![change(Property::Restrict(Permission::Ultimate), 1.)];
    if b.traces.b2 {
        guard.extend([
            change(Property::Immunity(StatusKind::Control), 1.),
            change(Property::DamageReduction, 0.2),
        ]);
    }
    define(scene, PARRY, guard, false)?;
    define(scene, EXPIRES, vec![], false)?;
    define(scene, TAUNT, vec![change(Property::ForcedTaunt, 1.)], false)?;
    define(
        scene,
        CRIT,
        vec![change(Property::InsertCritDamage, crit)],
        false,
    )?;
    if b.traces.b1 {
        define(scene, READY, vec![], false)?;
    }
    if b.traces.b3 {
        define(
            scene,
            ATTACK,
            vec![change(Property::AttackAddedRatio, 0.3)],
            true,
        )?;
    }
    if b.technique {
        define(
            scene,
            OPENING,
            vec![change(Property::DamageBonus, 0.8)],
            false,
        )?;
    }
    if b.eidolons >= 1 {
        let mut enhanced = vec![change(Property::DamageBonus, 0.2)];
        if b.eidolons >= 6 {
            enhanced.extend([
                change(Property::Bonus(Attribute::CritRate), 0.15),
                change(Property::ElementResistancePenetration(Physical), 0.2),
            ]);
        }
        define(scene, ENHANCE, enhanced, false)?;
    }
    if b.eidolons >= 2 {
        define(
            scene,
            IGNORE,
            vec![change(Property::Bonus(Attribute::DefenseIgnore), 0.2)],
            false,
        )?;
    }
    if b.eidolons >= 4 {
        define(scene, RESIST, vec![change(Property::EffectRes, 0.5)], true)?;
    }
    Ok(())
}

fn action(key: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: key.into(),
        kind,
        effects,
        energy_gain,
        energy_cost: 0.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

/// 反击开始时刷新攻击力。二魂忽防覆盖全部反击，一魂与六魂只覆盖勘破。
fn counter(b: &CharacterBuild, key: ActionKey, mut hits: Vec<Effect>) -> Action {
    let enhanced = key != COUNTER;
    let mut effects = Vec::new();
    if key == CULL || key == SLASH {
        effects.extend(end_parry());
    }
    if b.traces.b3 {
        effects.push(add(ATTACK, SelfUnit));
    }
    if b.eidolons >= 2 {
        effects.push(add(IGNORE, SelfUnit));
    }
    if enhanced && b.eidolons >= 1 {
        effects.push(add(ENHANCE, SelfUnit));
    }
    if key == TECHNIQUE {
        effects.push(add(OPENING, SelfUnit));
    }
    hits.push(Effect::AttackFinish);
    if enhanced {
        effects.push(Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Ultimate,
            effects: hits,
        });
    } else {
        effects.extend(hits);
    }
    if b.eidolons >= 2 {
        effects.push(remove(IGNORE, SelfUnit));
    }
    if enhanced && b.eidolons >= 1 {
        effects.push(remove(ENHANCE, SelfUnit));
    }
    if key == TECHNIQUE {
        effects.push(remove(OPENING, SelfUnit));
    }
    if enhanced && b.eidolons >= 4 {
        effects.push(add(RESIST, SelfUnit));
    }
    if key == SLASH && b.traces.b1 {
        effects.push(add(READY, SelfUnit));
    }
    effects.push(remove(CRIT, SelfUnit));
    // 普通反击在 Counter_Phase02 中按天赋 SPBase 的一半回能。
    // 勘破挂在 SkillP01 下，主目标的 SPHitRatio 为 1，分段权重合计为 1。
    let passive_base = 10.;
    let energy = if key == COUNTER {
        passive_base * 0.5
    } else {
        passive_base
    };
    action(key, ActionKind::FollowUp, energy, effects)
}

/// 勘破开始时撤回本人的嘲讽。等待出队期间格挡仍然生效，连续受击只登记一次勘破。
fn end_parry() -> Vec<Effect> {
    vec![
        remove(PARRY, SelfUnit),
        remove(EXPIRES, SelfUnit),
        Effect::RevokeModifier { id: TAUNT.into() },
    ]
}

/// 主动格挡成功保留一行迹储存的强化机会，仅在下次格挡落空时消耗。
fn resolve_parry(b: &CharacterBuild, attacked: bool) -> Vec<Effect> {
    let follow = if attacked {
        request(CULL, true)
    } else if b.traces.b1 {
        branch(
            has(READY),
            vec![remove(READY, SelfUnit), request(CULL, false)],
            vec![request(SLASH, false)],
        )
    } else {
        request(SLASH, false)
    };
    let mut abort = end_parry();
    abort.push(remove(CRIT, SelfUnit));
    vec![branch(Condition::CanFollowUp, vec![follow], abort)]
}

/// 每次受击收尾额外恢复十五点能量。六魂在敌方技能结束时补判，
/// 普通反击和勘破分别按照 AbilityOwnerInsertUnusedCount 的上限一登记。
/// 选招前开启的格挡从本回合普攻或战技开始计时。收尾时插入的额外战技沿用原回合，
/// 此时新开的格挡留到下一回合计时。
fn reactions(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    let owner = scene.owner();
    let listen = |event, own: bool, effects| Trigger {
        owner: owner.into(),
        event,
        subject: own.then(|| owner.into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    scene.add_trigger(listen(
        BattleEvent::AfterBeingAttacked,
        true,
        vec![
            Effect::RegenerateEnergy {
                amount: n(15.),
                target: SelfUnit,
            },
            branch(
                has(PARRY),
                resolve_parry(b, true),
                vec![branch(
                    Condition::CanFollowUp,
                    vec![request(COUNTER, true)],
                    vec![],
                )],
            ),
        ],
    ));
    if b.eidolons >= 6 {
        scene.add_trigger(listen(
            BattleEvent::ActionEnd,
            false,
            vec![branch(
                Condition::All {
                    conditions: vec![has(PARRY), Condition::EventSourceIsEnemy],
                },
                resolve_parry(b, true),
                vec![],
            )],
        ));
    }
    for event in [
        BattleEvent::TurnStart,
        BattleEvent::ExtraTurnStart,
        BattleEvent::ActionStart,
    ] {
        let mut conditions = vec![has(PARRY)];
        if event == BattleEvent::ActionStart {
            conditions.push(Condition::Not {
                condition: Box::new(Condition::ExtraSkill),
            });
            conditions.push(Condition::Any {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Basic,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                ],
            });
        }
        scene.add_trigger(listen(
            event,
            false,
            vec![branch(
                Condition::All { conditions },
                vec![add(EXPIRES, SelfUnit)],
                vec![],
            )],
        ));
    }
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        scene.add_trigger(listen(
            event,
            false,
            vec![branch(
                Condition::All {
                    conditions: vec![
                        has(PARRY),
                        has(EXPIRES),
                        Condition::CanFundFollowUp {
                            action: CULL.into(),
                            available: n(1.),
                            cost: 1,
                        },
                        Condition::Any {
                            conditions: vec![
                                Condition::EventSourceInTeam,
                                Condition::EventSourceIsEnemy,
                            ],
                        },
                    ],
                },
                resolve_parry(b, false),
                vec![],
            )],
        ));
    }
    scene.add_trigger(listen(
        BattleEvent::Death,
        true,
        vec![Effect::RevokeModifier { id: TAUNT.into() }],
    ));
}

/// 战技先按自身攻击力治疗，再攻击选定目标及邻位。固定治疗量遵循独立成长表。
fn skill(b: &CharacterBuild, level: u8) -> Action {
    let i = usize::from(level - 1);
    let flat = [
        50., 80., 102.5, 125., 140., 155., 166.25, 177.5, 188.75, 200., 211.25, 222.5,
    ][i];
    let ratio = [
        0.2, 0.2125, 0.225, 0.2375, 0.25, 0.26, 0.27, 0.28, 0.29, 0.3, 0.31, 0.32,
    ][i];
    let mut effects = vec![Effect::Heal {
        scale: Scale::Attack,
        ratio,
        flat,
        target: SelfUnit,
    }];
    let main = 0.6 + 0.06 * growth(level);
    effects.extend(blast(
        b,
        AttackType::Direct,
        n(main),
        n(main / 2.),
        [20., 10.],
    ));
    Action {
        sp_cost: 1,
        ..action(SKILL, ActionKind::Skill, 30., effects)
    }
}

/// 安装本体。勘破弹射采用独立倍率，逐级成长与主目标一致。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with(scene, b, 1.32, 0.432, n(1.))
}

/// 根据一级勘破倍率和追加攻击基础伤害乘区构建本体或前台动作。
/// 三魂提升普攻与终结技，五魂提升战技与天赋。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    main: f64,
    bounce: f64,
    multiplier: Expr,
) -> Result<(), String> {
    let e3 = u8::from(b.eidolons >= 3);
    let e5 = 2 * u8::from(b.eidolons >= 5);
    let ult = 0.6 + 0.04 * growth(b.levels.ultimate + 2 * e3);
    statuses(scene, b, ult)?;
    reactions(scene, b);
    let basic = 0.4 + 0.1 * f64::from(b.levels.basic + e3);
    let talent = 0.6 + 0.06 * growth(b.levels.talent + e5);
    let ratio = |base| scaled(multiplier.clone(), base);
    let main = main * ult / 0.6;
    let count = if b.eidolons >= 1 { 9. } else { 6. };
    let full = cull(
        b,
        ratio(main),
        ratio(main / 2.),
        ratio(bounce * ult / 0.6),
        count,
    );
    let mut actions = vec![
        skill(b, b.levels.skill + e5),
        Action {
            sp_gain: 1,
            ..action(
                BASIC,
                ActionKind::Basic,
                20.,
                hit(b, AbilityTarget, AttackType::Direct, n(basic), 10.),
            )
        },
        Action {
            energy_cost: 120.,
            ..action(
                ULTIMATE,
                ActionKind::Ultimate,
                5.,
                vec![
                    add(PARRY, SelfUnit),
                    add(CRIT, SelfUnit),
                    add(TAUNT, AllEnemies),
                ],
            )
        },
        counter(
            b,
            COUNTER,
            blast(
                b,
                AttackType::Insert,
                ratio(talent),
                ratio(talent / 2.),
                [10., 10.],
            ),
        ),
        counter(
            b,
            SLASH,
            blast(
                b,
                AttackType::Insert,
                ratio(main),
                ratio(main / 2.),
                [20., 10.],
            ),
        ),
    ];
    if b.technique {
        actions.push(counter(b, TECHNIQUE, full.clone()));
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![request(TECHNIQUE, false)],
        );
        scene.set_insert_ability_priority(TECHNIQUE.name(), InsertAbilityPriority::Attack);
    }
    actions.push(counter(b, CULL, full));
    scene.set_actions(actions);
    for id in [COUNTER, CULL] {
        scene.set_insert_ability_priority(id.name(), InsertAbilityPriority::Attack);
    }
    scene.prefer_common_attack(BASIC, Physical, [40, 30], false);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    // Avatar_Yunli_00_ComplexSkillAI 的战技按弱点击破、邻位和战技点分别计分。
    scene.prefer_weighted_blast(SKILL, Physical, [0, 40, 70]);
    scene.auto_blast_attack(
        SKILL,
        AutoBlastAttack {
            precheck: None,
            attack: BASIC.into(),
            by_sp: vec![0., 10., 20., 40., 100.],
        },
    );
    Ok(())
}
