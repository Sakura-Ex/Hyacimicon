//! 战技在扩散前展开结界。终结技先锁定分母，弹射每段重新抽取存活目标。
mod generated_ai;
use super::*;

const BASIC: ActionKey = ActionKey::new("dahlia.basic");
const ULTIMATE: ActionKey = ActionKey::new("dahlia.ultimate");
const WAIT: ActionKey = ActionKey::new("dahlia.back.wait");
const TECH: ModifierKey = ModifierKey::new("dahlia/technique");
const AURA: ModifierKey = ModifierKey::new("dahlia/zone_aura");

/// 结界按 AllTeammateWithUnselectable 覆盖全队，包含已在场的界外忆灵。
/// 持续时间归大丽花本人，后入场和复活的队员共享同一个到期时点。
fn deploy() -> Vec<Effect> {
    vec![
        apply(ZONE, SelfUnit),
        apply(AURA, Target::TeamAuraRecipients),
    ]
}

fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain,
        effects,
    }
}

/// 后台 OnEnterBattle 通过 TurnInsertAction 自动施放 ControlSkill02。
/// 只给扩散中心评分一次，左右相邻目标由该中心确定。追击每段独立随机选敌。
fn blast(b: &CharacterBuild, kit: &Kit) -> Vec<Effect> {
    let hit = Effect::WithTargets {
        selection: TargetSelection {
            area: if kit.back {
                TargetArea::ContextBlast
            } else {
                TargetArea::Blast
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: attack_hit(
            Element::Fire,
            ContextTarget,
            AttackType::Direct,
            n(kit.skill),
            10.,
            b.break_damage,
        ),
    };
    let attack = if kit.back {
        Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::BreakBlast {
                    element: Element::Fire,
                    prefer_lowest_hp: true,
                },
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::AttackInstance { effects: vec![hit] }],
        }
    } else {
        hit
    };
    let mut effects = deploy();
    effects.push(attack);
    effects
}

/// 每名敌人各吃完整削韧，仅攻击力倍率按施放时目标数均分。
fn ultimate(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = vec![
        COUNT.set(n(0.)),
        Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects: vec![COUNT.set(add(COUNT.read_or(0.), n(1.)))],
        },
    ];
    effects.extend(partners::wilt(kit, AllEnemies, false, b.eidolons >= 2));
    effects.extend(attack_hit(
        Element::Fire,
        AllEnemies,
        AttackType::Ultimate,
        Expr::Divide {
            left: n(kit.ultimate).into(),
            right: Expr::Maximum {
                left: n(1.).into(),
                right: COUNT.read_or(0.).into(),
            }
            .into(),
        },
        20.,
        b.break_damage,
    ));
    Action {
        energy_cost: 130.,
        ..action(ULTIMATE, ActionKind::Ultimate, 5., effects)
    }
}

/// 一次追击共用一份回能和战技点判定，逐段天赋倍率叠加共舞者的转化。
fn follow(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = vec![];
    if b.eidolons >= 4 {
        effects.push(apply(VULN, AllEnemies));
    }
    if b.eidolons >= 6 {
        effects.extend(partners::advance(kit.back));
    }
    let mut hit = attack_hit(
        Element::Fire,
        ContextTarget,
        AttackType::Insert,
        n(kit.follow),
        3.,
        b.break_damage,
    );
    if let Some(Effect::ElementalToughness { super_break, .. }) = hit.last_mut() {
        *super_break = Some(kit.bounce_break);
    }
    effects.push(Effect::DynamicBounce {
        hits: n(if b.eidolons >= 4 { 10. } else { 5. }),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit,
    });
    if b.traces.b2 && !kit.back {
        // Tree02_CD 仅在追击时变化，第一次回复，第二次消耗冷却标记。
        effects.push(Effect::Conditional {
            condition: has(POINT_CD, SelfUnit),
            then_effects: vec![remove(POINT_CD, SelfUnit)],
            else_effects: vec![
                Effect::SkillPoints { amount: n(1.) },
                apply(POINT_CD, SelfUnit),
            ],
        });
    }
    action(
        FOLLOW,
        ActionKind::FollowUp,
        if kit.back { 30. } else { 2. },
        effects,
    )
}

fn request() -> Effect {
    Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some(FOLLOW.into()),
        target: SelfUnit,
    }
}

/// 结界存在时，Aura 把 BPSkillPriority 置零，按常规预检比较普攻和战技。
/// 普攻 BaseWeight 为 100，战技为 50 加 AddNP_Common_BPSkill 的 15%。
/// 三点时战技为 80 分，四点起为 125 分。结界结束时恢复优先施放战技。
fn front_auto(scene: &mut CharacterSetup<'_>) {
    // Aura 建立和销毁分别清除、恢复 BPSkillPriority。有结界时四点起超过普攻。
    generated_ai::install(scene, BASIC, SKILL);
    scene.prefer_weighted_blast(BASIC, Element::Fire, generated_ai::BASIC_WEIGHTS);
    scene.auto_skip_with_modifier(SKILL.name(), ZONE.name());
    scene.auto_skip_below_sp(SKILL, generated_ai::MIN_SP);
    scene.prefer_break_blast(SKILL, Element::Fire);
}

/// 后台回合开始的 InsertNoCost 不占队友攻击触发次数。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    if kit.back {
        scene.auto_precheck(&[], &[], true);
    }
    let lifetime = (!kit.back).then_some(Lifetime {
        event: BattleEvent::TurnStart,
        unit: TickUnit::Source,
        ticks: 3,
    });
    register(scene, ZONE, vec![], lifetime, false)?;
    register(
        scene,
        AURA,
        vec![
            prop(Property::BreakEfficiency, 0.5),
            prop(Property::SuperBreakBeforeBreak, 1.),
        ],
        None,
        false,
    )?;
    let clear = Effect::RevokeModifier { id: AURA.into() };
    listen(
        scene,
        BattleEvent::Death,
        true,
        vec![clear.clone(), remove(ZONE, Target::DefeatedSelf)],
    );
    if kit.back {
        listen(scene, BattleEvent::Revive, true, deploy());
    } else {
        listen(
            scene,
            BattleEvent::NormalTurnStartEnd,
            true,
            vec![when(not(has(ZONE, SelfUnit)), vec![clear])],
        );
    }
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        listen(
            scene,
            event,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![Condition::EventTargetInTeam, has(ZONE, SelfUnit)],
                },
                vec![apply(AURA, EventTarget)],
            )],
        );
    }
    if b.eidolons >= 4 {
        register(
            scene,
            VULN,
            vec![prop(Property::Vulnerability, 0.12)],
            turns(2),
            true,
        )?;
    }
    if b.traces.b2 && !kit.back {
        register(scene, POINT_CD, vec![], None, false)?;
    }
    let mut reset = vec![USES.set(n(0.))];
    let mut actions = vec![];
    if kit.back {
        scene.set_automatic();
        scene.add_opening(priority::EnterBattle::CharacterDamage, blast(b, kit));
        reset.push(when(Condition::CanFollowUp, vec![request()]));
        actions.push(action(WAIT, ActionKind::Basic, 0., vec![]));
    } else {
        front_auto(scene);
        if b.technique {
            // SkillMazeInLevel 的领域自身不发动攻击。只有触发战斗的角色
            // 在开战削韧时能获得额外倍率，其他人的秘技和后续行动均不继承。
            scene.add_opening(priority::EnterBattle::BeforeBattle, deploy());
            if let Some(starter) = team.input.initiator {
                register(
                    scene,
                    TECH,
                    vec![prop(Property::SuperBreakBrokenOnly, 0.6)],
                    None,
                    false,
                )?;
                scene.add_opening(
                    priority::EnterBattle::BeforeBattle,
                    vec![allies(
                        TargetArea::Ally(starter),
                        vec![apply(TECH, ContextTarget)],
                    )],
                );
                scene.add_opening(
                    priority::EnterBattle::FeverBreak,
                    vec![remove(TECH, ParticipantRoster)],
                );
            }
        }
        let basic = 0.5 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3) - 1);
        actions.push(Action {
            sp_cost: 1,
            ..action(SKILL, ActionKind::Skill, 30., blast(b, kit))
        });
        actions.push(Action {
            sp_gain: 1,
            ..action(
                BASIC,
                ActionKind::Basic,
                20.,
                attack_hit(
                    Element::Fire,
                    Target::AbilityTarget,
                    AttackType::Direct,
                    n(basic),
                    10.,
                    b.break_damage,
                ),
            )
        });
    }
    listen(scene, BattleEvent::TurnStart, true, reset);
    listen(
        scene,
        BattleEvent::AfterAttack,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::AllyAttackHitEnemy,
                    has(PARTNER, EventSource),
                    Condition::CanFollowUp,
                    Condition::HasSelectableEnemy,
                    compare(USES.read_or(0.), Comparison::Less, n(kit.limit)),
                ],
            },
            vec![USES.set(add(USES.read_or(0.), n(1.))), request()],
        )],
    );
    actions.extend([ultimate(b, kit), follow(b, kit)]);
    scene.set_actions(actions);
    Ok(())
}
