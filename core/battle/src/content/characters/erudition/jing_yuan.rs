//! 景元通过技能增加神君段数。神君独立行动，逐段选择主目标和相邻目标。
mod generated_ai;
// 4.8.0 @1d1c113d0，Avatar_JingYuan_00_Ability，GridFight/4.7 同名角色与战斗事件。
use crate::{
    content::characters::{attack_damage, attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    elements::Element::Thunder,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit, TeamAuraRecipients};

const BASIC: ActionKey = ActionKey::new("jing_yuan.basic");
const SKILL: ActionKey = ActionKey::new("jing_yuan.skill");
const ULTIMATE: ActionKey = ActionKey::new("jing_yuan.ultimate");
const LORD: ActionKey = ActionKey::new("jing_yuan.lightning_lord");
const HITS: VariableKey = VariableKey::new(0, "jing_yuan.hits");
const LEFT: VariableKey = VariableKey::new(1, "jing_yuan.remaining_hits");
const RESUMING: ModifierKey = ModifierKey::new("jing_yuan.resuming");
const SPEED: ModifierKey = ModifierKey::new("jing_yuan.speed");
const CRIT: ModifierKey = ModifierKey::new("jing_yuan.crit");
const CRIT_DAMAGE: ModifierKey = ModifierKey::new("jing_yuan.crit_damage");
const COMMAND: ModifierKey = ModifierKey::new("jing_yuan.command");
const DIRECT: ModifierKey = ModifierKey::new("jing_yuan.direct");
const VULNERABILITY: ModifierKey = ModifierKey::new("jing_yuan.vulnerability");
const ENHANCED: ModifierKey = ModifierKey::new("jing_yuan.enhanced");
const PASSIVE: ModifierKey = ModifierKey::new("jing_yuan.passive");
const SUMMON_AURA: ModifierKey = ModifierKey::new("jing_yuan.summon_aura");

/// 按景元技能等级、星魂与站位确定的面板参数。速度为神君三段时的基础速度。
pub(crate) struct Rates {
    basic: f64,
    pub(crate) skill: f64,
    pub(crate) ultimate: f64,
    pub(crate) talent: f64,
    pub(crate) speed: f64,
    pub(crate) wars: bool,
    pub(crate) back: bool,
    pub(crate) crit_rate: f64,
    pub(crate) crit_damage: f64,
    pub(crate) summon_bonus: f64,
}

impl Rates {
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        Self {
            basic: 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1),
            skill: 0.5 + 0.05 * growth(b.levels.skill + 2 * e5),
            ultimate: 1.2 + 0.08 * growth(b.levels.ultimate + 2 * e3),
            talent: 0.33 + 0.033 * growth(b.levels.talent + 2 * e5),
            speed: 60.,
            wars: false,
            back: false,
            crit_rate: if b.traces.b3 { 0.1 } else { 0. },
            crit_damage: if b.traces.b1 { 0.25 } else { 0. },
            summon_bonus: 0.,
        }
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    turns: u32,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    let stack = key == VULNERABILITY;
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if stack {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks: if stack { 3 } else { 1 },
                lifetime: (turns > 0).then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: turns,
                }),
                properties,
            },
            stack.then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: false,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Jing Yuan modifier {id}"))
}

fn at_least(hits: f64) -> Condition {
    Condition::Compare {
        left: HITS.read(),
        comparison: Comparison::GreaterEqual,
        right: n(hits),
    }
}

/// 增加段数并刷新神君速度。奇缘星魂达到上限时将神君推进至当前时刻。
fn add_hits(b: &CharacterBuild, r: &Rates, amount: f64) -> Vec<Effect> {
    let cap = if r.wars { 30. } else { 10. } + if b.ex_rank { 20. } else { 0. };
    let mut effects = vec![
        HITS.set(Expr::Minimum {
            left: Box::new(n(cap)),
            right: Box::new(Expr::Add {
                left: Box::new(HITS.read()),
                right: Box::new(n(amount)),
            }),
        }),
        grant(SPEED, SelfUnit),
    ];
    if b.ex_rank {
        effects.push(when(
            at_least(cap),
            vec![Effect::AdvanceAxes {
                target: SelfUnit,
                scope: AxisScope::Summons,
                fraction: 1.,
            }],
        ));
    }
    effects
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        target: SelfUnit,
        amount: n(amount),
    }
}

fn has_remainder() -> Condition {
    Condition::Compare {
        left: LEFT.read(),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

/// 为神君构造一次多段追击。敌人补位或换波时续打剩余段数，最后一段结束后重置速度。
fn lord(b: &CharacterBuild, r: &Rates) -> Vec<Effect> {
    let mut effects = vec![];
    if r.wars {
        effects.push(Effect::Conditional {
            condition: has_remainder(),
            then_effects: vec![grant(RESUMING, SelfUnit)],
            else_effects: vec![LEFT.set(HITS.read())],
        });
    }
    if r.crit_damage > 0. {
        effects.push(when(at_least(6.), vec![grant(CRIT_DAMAGE, SelfUnit)]));
    }
    let mut hit = attack_hit(
        Thunder,
        ContextTarget,
        AttackType::Insert,
        n(r.talent),
        5.,
        b.break_damage,
    );
    let splash = if r.wars { 0.5 } else { 0.25 } + if b.eidolons >= 1 { 0.25 } else { 0. };
    let mut selection = TargetSelection::new(TargetSide::Opposing);
    selection.area = TargetArea::ContextSplash;
    hit.push(Effect::WithTargets {
        selection,
        effects: vec![attack_damage(
            Thunder,
            ContextTarget,
            AttackType::Insert,
            n(r.talent * splash),
        )],
    });
    if b.eidolons >= 4 {
        hit.push(energy(if r.back { 1. } else { 2. }));
    }
    if b.eidolons >= 6 {
        hit.push(grant(VULNERABILITY, ContextTarget));
    }
    if r.wars {
        hit.push(LEFT.set(Expr::Subtract {
            left: Box::new(LEFT.read()),
            right: Box::new(n(1.)),
        }));
    }
    effects.push(Effect::DynamicBounce {
        hits: if r.wars { LEFT.read() } else { HITS.read() },
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit,
    });
    effects.push(Effect::AttackFinish);
    if b.eidolons >= 6 {
        effects.push(revoke(VULNERABILITY));
    }
    if r.crit_damage > 0. {
        effects.push(revoke(CRIT_DAMAGE));
    }
    let reset = vec![HITS.set(n(3.)), revoke(SPEED)];
    if r.wars {
        effects.push(when(
            Condition::Not {
                condition: Box::new(has_remainder()),
            },
            reset,
        ));
    } else {
        effects.extend(reset);
    }
    let mut rewards = vec![];
    if b.eidolons >= 2 {
        rewards.push(grant(COMMAND, SelfUnit));
    }
    if b.ex_rank {
        effects.push(grant(ENHANCED, SelfUnit));
    }
    if r.wars {
        rewards.extend([
            Effect::AdvanceAxes {
                target: SelfUnit,
                scope: AxisScope::Primary,
                fraction: 0.5,
            },
            Effect::SkillPoints { amount: n(1.) },
        ]);
    }
    // 后台的 IsLeftCountInsert 保护二魂、景元拉条及战技点，前台脚本无此判断。
    if r.back {
        effects.push(when(
            Condition::Not {
                condition: Box::new(has(RESUMING, SelfUnit)),
            },
            rewards,
        ));
    } else {
        effects.extend(rewards);
    }
    if r.wars {
        effects.push(revoke(RESUMING));
    }
    effects
}

fn direct(b: &CharacterBuild, r: &Rates, key: ActionKey) -> Vec<Effect> {
    let mut effects = vec![];
    if b.eidolons >= 2 {
        effects.push(when(has(COMMAND, SelfUnit), vec![grant(DIRECT, SelfUnit)]));
    }
    let (target, kind, rate, stance, split): (_, _, _, _, &[f64]) = if key == BASIC {
        (
            AbilityTarget,
            AttackType::Direct,
            r.basic,
            10.,
            &[0.45, 0.55],
        )
    } else if key == SKILL {
        effects.extend(add_hits(b, r, 2.));
        (
            AllEnemies,
            AttackType::Direct,
            r.skill,
            10.,
            &[0.4, 0.3, 0.3],
        )
    } else {
        (AllEnemies, AttackType::Ultimate, r.ultimate, 20., &[1.])
    };
    for &part in split {
        effects.extend(attack_hit(
            Thunder,
            target,
            kind,
            n(rate * part),
            stance * part,
            b.break_damage,
        ));
    }
    effects.push(Effect::AttackFinish);
    if b.eidolons >= 2 {
        effects.push(revoke(DIRECT));
    }
    if key == SKILL && r.crit_rate > 0. {
        effects.push(grant(CRIT, SelfUnit));
    }
    if key == ULTIMATE {
        effects.extend(add_hits(b, r, 3.));
    }
    if key != BASIC {
        if b.ex_rank {
            effects.push(when(
                has(ENHANCED, SelfUnit),
                add_hits(b, r, if key == SKILL { 6. } else { 12. }),
            ));
        }
        // PC_PassiveSkill01 在 OnAfterSkillUse 另加一份，前后台相同。
        if r.wars {
            effects.extend(add_hits(b, r, if key == SKILL { 2. } else { 3. }));
        }
    }
    effects
}

fn buffs(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, r: &Rates) -> Result<(), String> {
    scene.set_variable(HITS, 3.)?;
    if r.wars {
        scene.set_variable(LEFT, 0.)?;
        register(scene, RESUMING, 0, vec![])?;
        for event in [BattleEvent::WaveStart, BattleEvent::EnemyReinforced] {
            scene.add_trigger(Trigger::new(
                b.owner,
                event,
                vec![when(has_remainder(), vec![Effect::ResumeSummon])],
            ));
        }
    }
    // 召唤轴速度百分比统一乘轴白值，按每段固定速度折算，保留已走距离。
    let per_hit = if r.wars { 20. } else { 10. };
    register(
        scene,
        SPEED,
        0,
        vec![PropertyChange {
            property: Property::SummonSpeedAddedRatio,
            value: Expr::Multiply {
                left: Box::new(Expr::Subtract {
                    left: Box::new(HITS.read()),
                    right: Box::new(n(3.)),
                }),
                right: Box::new(n(per_hit / r.speed)),
            },
        }],
    )?;
    let mut opening = vec![];
    if b.eidolons >= 2 {
        register(scene, COMMAND, 2, vec![])?;
        register(scene, DIRECT, 0, vec![change(Property::DamageBonus, 0.2)])?;
    }
    if b.eidolons >= 6 {
        register(
            scene,
            VULNERABILITY,
            0,
            vec![change(Property::Vulnerability, 0.12)],
        )?;
    }
    if b.ex_rank {
        register(
            scene,
            ENHANCED,
            4,
            vec![change(Property::DamageBonus, if r.back { 2. } else { 2.4 })],
        )?;
        opening.push(grant(ENHANCED, SelfUnit));
    }
    if r.crit_rate > 0. {
        register(
            scene,
            CRIT,
            2,
            vec![change(Property::Bonus(Attribute::CritRate), r.crit_rate)],
        )?;
    }
    if r.crit_damage > 0. {
        register(
            scene,
            CRIT_DAMAGE,
            0,
            vec![change(Property::InsertCritDamage, r.crit_damage)],
        )?;
    }
    let mut passive = vec![change(Property::SummonRequiresUncontrolledOwner, 1.)];
    if r.wars && !r.back {
        passive.push(change(Property::Immunity(StatusKind::Control), 1.));
    }
    register(scene, PASSIVE, 0, passive)?;
    opening.push(grant(PASSIVE, SelfUnit));
    if !r.back {
        if b.technique {
            opening.extend(add_hits(b, r, 3.));
        }
        if b.traces.b2 {
            opening.push(energy(15.));
        }
    }
    // PC_PassiveSkill02 由 Origin_200602 激活。每次行动只在 ActionStart 计一次。
    if r.summon_bonus > 0. {
        register(
            scene,
            SUMMON_AURA,
            0,
            vec![
                change(Property::SummonDamageBonus, r.summon_bonus),
                change(Property::ExcludeFromInheritance, 1.),
            ],
        )?;
        opening.push(grant(SUMMON_AURA, TeamAuraRecipients));
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(Trigger::new(
                b.owner,
                event,
                vec![grant(SUMMON_AURA, TeamAuraRecipients)],
            ));
        }
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(b.owner, BattleEvent::Death, vec![revoke(SUMMON_AURA)])
        });
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::ActionStart,
            vec![when(Condition::OtherAlliedSummonAction, add_hits(b, r, 1.))],
        ));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    Ok(())
}

/// 将神君绑定到景元实例。前台保留手动技能，后台以零战技点施放战技。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rates,
) -> Result<(), String> {
    buffs(scene, b, &r)?;
    scene.add_summon(TraditionalSummon {
        id: LORD.into(),
        owner: b.owner,
        speed: r.speed,
        action: Action {
            id: LORD.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects: lord(b, &r),
        },
    })?;
    let mut actions = vec![];
    actions.push(Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!r.back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: direct(b, &r, SKILL),
    });
    if !r.back {
        generated_ai::install(scene, BASIC, SKILL, Thunder).count_attack = Some(BlastScoring {
            element: Thunder,
            weights: generated_ai::BASIC_PRE,
            single: SingleAttackScoring::Health,
            prefer_lowest_hp: false,
        });
        actions.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: direct(b, &r, BASIC),
        });
    }
    actions.push(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 130.,
        energy_gain: 5.,
        effects: direct(b, &r, ULTIMATE),
    });
    if r.back {
        scene.auto_precheck(&[], &[], true);
    } else {
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    }
    scene.set_actions(actions);
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_kit(scene, b, Rates::new(b))
}
