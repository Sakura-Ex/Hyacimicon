//! 普攻与战技仍接受手动主目标。后台战技按生命上限重选老主顾，追击只消费一次额度。
mod generated_ai;
use super::*;

/// 构造零消耗动作，普攻、战技和终结技在各自入口补充收支。
fn action(id: ActionKey, kind: ActionKind, gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: gain,
        effects,
    }
}

/// 每段各自判定二魂易伤和暴击。削韧沿用分段权重，零削韧段不发起击破。
fn hit(
    b: &CharacterBuild,
    target: Target,
    kind: AttackType,
    ratio: f64,
    toughness: f64,
) -> Vec<Effect> {
    let mut effects = Vec::new();
    if b.eidolons >= 2 {
        effects.push(apply(E2, target));
    }
    let profile = if toughness > 0. { b.break_damage } else { None };
    effects.extend(attack_hit(
        Element::Quantum,
        target,
        kind,
        n(ratio),
        toughness,
        profile,
    ));
    effects
}

/// 战技先换标并施加两回合虚弱与攻击加成。前台扩散，后台六段均为全体伤害。
fn skill(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = if kit.back {
        vec![patron::highest()]
    } else {
        patron::designate(AbilityTarget)
    };
    let area = if kit.back {
        TargetArea::All
    } else {
        TargetArea::Blast
    };
    effects.push(enemies(area, vec![apply(WEAK, ContextTarget)]));
    effects.push(apply(ATK, SelfUnit));
    for weight in [0.1, 0.1, 0.1, 0.1, 0.1, 0.5] {
        if kit.back {
            effects.extend(hit(
                b,
                AllEnemies,
                AttackType::Direct,
                weight * kit.skill,
                0.,
            ));
        } else {
            effects.extend(hit(
                b,
                AbilityTarget,
                AttackType::Direct,
                weight * kit.skill,
                20. * weight,
            ));
            effects.push(enemies(
                TargetArea::Splash,
                hit(
                    b,
                    ContextTarget,
                    AttackType::Direct,
                    weight * kit.skill * 0.5,
                    10. * weight,
                ),
            ));
        }
    }
    Action {
        sp_cost: u8::from(!kit.back),
        ..action(SKILL, ActionKind::Skill, 30., effects)
    }
}

/// 先结算单体量子伤害和五次真伤，随后结算群攻和均分真伤。
/// 攻击结束时四魂附伤也可入账，最后清空记录，六魂留下两成。
fn ultimate(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = patron::designate(AbilityTarget);
    effects.extend(hit(
        b,
        AbilityTarget,
        AttackType::Ultimate,
        kit.ultimate,
        10.,
    ));
    effects.extend(ledger::single());
    let area = if kit.back {
        TargetArea::All
    } else {
        TargetArea::Blast
    };
    effects.push(enemies(
        area,
        hit(b, ContextTarget, AttackType::Ultimate, kit.blast, 20.),
    ));
    effects.extend(ledger::split(area));
    effects.push(Effect::AttackFinish);
    let retained = if b.eidolons >= 6 {
        mul(n(0.2), RECORD.read())
    } else {
        n(0.)
    };
    effects.push(RECORD.set(retained));
    Action {
        energy_cost: 130.,
        ..action(ULTIMATE, ActionKind::Ultimate, 5., effects)
    }
}

/// 一魂攻击加成从本次追击首段生效。四段共用一次回能。
fn follow(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = vec![USED.set(n(1.)), PENDING.set(n(0.))];
    if b.eidolons >= 1 {
        effects.push(apply(E1, SelfUnit));
    }
    let target = if kit.back { AllEnemies } else { AbilityTarget };
    for weight in [0.2, 0.1, 0.1, 0.6] {
        effects.extend(hit(
            b,
            target,
            AttackType::Insert,
            kit.follow * weight,
            20. * weight,
        ));
    }
    action(
        FOLLOW,
        ActionKind::FollowUp,
        if kit.back { 10. } else { 5. },
        effects,
    )
}

const LOW: ModifierKey = ModifierKey::new("cipher/speed_140");
const HIGH: ModifierKey = ModifierKey::new("cipher/speed_170");

/// 施放和四魂附伤前按速度更新暴击率。记账倍率在每笔伤害结算时读取速度。
pub(super) fn refresh_crit() -> Vec<Effect> {
    vec![
        remove(LOW, SelfUnit),
        remove(HIGH, SelfUnit),
        Effect::Conditional {
            condition: ledger::speed_at_least(170.),
            then_effects: vec![apply(HIGH, SelfUnit)],
            else_effects: vec![when(
                ledger::speed_at_least(140.),
                vec![apply(LOW, SelfUnit)],
            )],
        },
    ]
}

/// 登记两个互斥的暴击档位，入场和复活时同步当前档位。
fn speed_bonus(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    for (id, rate) in [(LOW, 0.25), (HIGH, 0.5)] {
        register(
            scene,
            id,
            &[(Property::Bonus(Attribute::CritRate), rate)],
            None,
            None,
        )?;
    }
    let update = refresh_crit();
    scene.add_opening(priority::EnterBattle::CharacterBuff, update.clone());
    listen(scene, BattleEvent::BeforeSkillUse, true, update.clone());
    listen(scene, BattleEvent::Revive, true, update);
    Ok(())
}

/// 前台普攻和战技偏好老主顾，终结技优先首领和精英，同级再看标记。
/// 自动行动时战技点不足则回退普攻，手动模式保留全部合法目标。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: &Kit,
) -> Result<(), String> {
    let mut weak = vec![(Property::Fatigue, kit.weaken)];
    if kit.skill_vulnerability > 0. {
        weak.push((Property::Vulnerability, kit.skill_vulnerability));
    }
    register(scene, WEAK, &weak, Some(2), Some(1.2))?;
    register(
        scene,
        ATK,
        &[(Property::AttackAddedRatio, kit.atk_buff)],
        Some(2),
        None,
    )?;
    if b.eidolons >= 1 {
        register(
            scene,
            E1,
            &[(Property::AttackAddedRatio, 0.8)],
            Some(2),
            None,
        )?;
    }
    if b.eidolons >= 2 {
        register(
            scene,
            E2,
            &[(Property::Vulnerability, 0.3)],
            Some(2),
            Some(1.2),
        )?;
    }
    let mut passive = vec![];
    if !kit.back && b.traces.b3 {
        passive.push((Property::InsertCritDamage, 1.));
    }
    if b.eidolons >= 6 {
        passive.push((Property::InsertDamageBonus, 3.5));
    }
    if !passive.is_empty() {
        register(scene, PASSIVE, &passive, None, None)?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![apply(PASSIVE, SelfUnit)],
        );
        listen(
            scene,
            BattleEvent::Revive,
            true,
            vec![apply(PASSIVE, SelfUnit)],
        );
    }
    let mut actions = vec![skill(b, kit)];
    if !kit.back {
        if b.traces.b1 {
            speed_bonus(scene)?;
        }
        if b.technique {
            let mut entry = hit(b, AllEnemies, AttackType::Maze, 1., 0.);
            entry.push(Effect::AttackFinish);
            scene.add_opening(priority::EnterBattle::CharacterInsert, entry);
        }
        let basic = 0.5 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3) - 1);
        actions.push(Action {
            sp_gain: 1,
            ..action(
                BASIC,
                ActionKind::Basic,
                20.,
                hit(b, AbilityTarget, AttackType::Direct, basic, 10.),
            )
        });
        generated_ai::install(scene, BASIC, SKILL);
        // 普攻预检在 50 至 93.75 分之间。战技三点时 40，四点时 100。
        scene.auto_blast_attack(
            SKILL,
            AutoBlastAttack {
                attack: BASIC.into(),
                precheck: Some(
                    [generated_ai::BASIC_PRE, [0, 0, 0]].map(|weights| BlastScoring {
                        element: Element::Quantum,
                        weights,
                        single: SingleAttackScoring::Health,
                        prefer_lowest_hp: false,
                    }),
                ),
                // 普攻固定余量为 65，双方平移 15 分。
                by_sp: generated_ai::BY_SP.to_vec(),
            },
        );
        scene.register_blast(
            BASIC,
            Element::Quantum,
            generated_ai::BASIC_WEIGHTS,
            false,
            SingleAttackScoring::HealthWithMark {
                points: generated_ai::BASIC_MARK,
            },
        );
        scene.register_blast(
            SKILL,
            Element::Quantum,
            generated_ai::SKILL_WEIGHTS,
            false,
            SingleAttackScoring::HealthWithMark {
                points: generated_ai::SKILL_MARK,
            },
        );
        scene.prefer_enemy(BASIC.name(), PATRON.name());
        scene.prefer_enemy(SKILL.name(), PATRON.name());
        // 终结技的强度、生命和老主顾三项同比除以二十。
        scene.prefer_enemy(ULTIMATE.name(), PATRON.name());
        scene.register_blast(
            ULTIMATE,
            Element::Quantum,
            generated_ai::ULT_WEIGHTS,
            false,
            SingleAttackScoring::MidHealthStrongMark {
                points: generated_ai::ULT_MARK,
            },
        );
    } else {
        scene.register_blast(
            ULTIMATE,
            Element::Quantum,
            generated_ai::BACK_ULT,
            true,
            SingleAttackScoring::MidHealthRaw,
        );
    }
    scene.auto_precheck(&[], &[ULTIMATE], true);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    actions.extend([ultimate(b, kit), follow(b, kit)]);
    scene.set_actions(actions);
    Ok(())
}
