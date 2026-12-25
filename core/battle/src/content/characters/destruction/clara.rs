//! 克拉拉本体及前台共用的反击、战技和星魂。
//!
//! 4.8.0（1d1c113d0） Avatar_Klara_00_Ability，AvatarSkillConfig 110701–04/07，
//! AvatarRankConfig 110701–06，AvatarSkillTreeConfig 1107101–03。
use crate::{
    content::characters::{attack_hit, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, SelfUnit};

/// 本体和 S2 前台共用动作名，后台沿用战技、终结技和强化反击的编号。
const BASIC: ActionKey = ActionKey::new("clara.basic");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("clara.ultimate");
const COUNTER: ActionKey = ActionKey::new("clara.counter");
pub(crate) const ENHANCED: ActionKey = ActionKey::new("clara.enhanced");
pub(crate) const MARK: ModifierKey = ModifierKey::new("clara.mark");
/// 强化反击剩余次数。前后台共用零号槽，机兵从一号槽开始登记。
pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "clara.charge");
const GUARD: ModifierKey = ModifierKey::new("clara.guard");
const TALENT: ModifierKey = ModifierKey::new("clara.talent");
const TECHNIQUE: ModifierKey = ModifierKey::new("clara.technique");
const ATTACK: ModifierKey = ModifierKey::new("clara.e2");
const REDUCTION: ModifierKey = ModifierKey::new("clara.e4");
pub(crate) const SKILL: ActionKey = ActionKey::new("clara.skill");

/// 技能一级倍率与形态差异。导弹形态的战技倍率按单发计算。
pub(crate) struct Parameters {
    pub basic: f64,
    pub skill: f64,
    pub talent: f64,
    pub ultimate: f64,
    pub charges: f64,
    pub volley: bool,
    pub on_invalid: CounterFallback,
    pub before_counter: Vec<Effect>,
    pub after_skill: Vec<Effect>,
}

/// 超级拼装对克拉拉自身招式的修正。默认值用于未安装改造的本体。
#[derive(Default)]
pub(crate) struct Upgrades {
    pub(crate) counter_bonus: f64,
    pub(crate) coordinated: f64,
    pub(crate) extra: f64,
    pub(crate) auto_skill: bool,
    pub(crate) luck: f64,
    pub(crate) energy: f64,
    pub(crate) vulnerability: f64,
    pub(crate) defense: f64,
    pub(crate) ultra: bool,
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn set(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}

fn positive(key: VariableKey) -> Condition {
    Condition::Compare {
        left: Expr::Variable { key: key.into() },
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

/// 为指定目标施加一层由当前行动者提供的状态。
pub(crate) fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

/// 构造固定属性变化。百分比属性以小数保存。
pub(crate) fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 以场景兼容名称登记克拉拉的状态定义，冲突时返回对应名称。
pub(crate) fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    definition: ModifierDefinition,
) -> Result<(), String> {
    scene
        .register_modifier(id.name(), definition, None)
        .map_err(|id| format!("conflicting Clara modifier {id:?}"))
}

/// 同来源重新施加时覆盖原状态。有期限的状态按持有者回合结束计时。
pub(crate) fn status(properties: Vec<PropertyChange>, turns: Option<u32>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
    }
}

fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        effects,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain,
    }
}

fn hit(
    input: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    attack_hit(
        Element::Physical,
        target,
        attack_type,
        n(ratio),
        stance,
        input.break_damage.filter(|_| stance > 0.),
    )
}

fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

/// 本体先结算标记弹再群攻，前台先发射群攻导弹。零魂在整次攻击结束后清标。
fn skill(input: &CharacterBuild, p: &Parameters, upgrades: &Upgrades) -> Action {
    let level = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    let ratio = p.skill * (1. + growth(level) * 0.1);
    let mut effects = Vec::new();
    let missiles = 4. + upgrades.extra;
    if p.volley {
        // 改造增加群攻弹数，削韧仍按原始四发分摊。标记弹固定四发。
        effects.push(Effect::Repeat {
            count: n(missiles),
            effects: hit(input, AllEnemies, AttackType::Direct, ratio, 2.5),
        });
    }
    let marked = ratio * if p.volley { missiles } else { 1. } / 4.;
    effects.push(Effect::Repeat {
        count: n(4.),
        effects: vec![area(
            TargetArea::All,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: MARK.into(),
                    target: ContextTarget,
                },
                then_effects: hit(input, ContextTarget, AttackType::Direct, marked, 0.),
                else_effects: vec![],
            }],
        )],
    });
    if !p.volley {
        effects.extend(hit(input, AllEnemies, AttackType::Direct, ratio, 10.));
    }
    effects.push(Effect::AttackFinish);
    effects.extend_from_slice(&p.after_skill);
    if input.eidolons == 0 {
        effects.push(Effect::RemoveModifier {
            id: MARK.into(),
            target: AllEnemies,
            from_any_source: false,
        });
    }
    Action {
        sp_cost: 1,
        ..action(SKILL, ActionKind::Skill, 30., effects)
    }
}

/// 强化反击将终结技倍率加到天赋倍率，再将合计倍率的一半用于相邻目标。
fn counter(input: &CharacterBuild, p: &Parameters, upgrades: &Upgrades, enhanced: bool) -> Action {
    let levels = input.levels;
    let bonus = 2 * u8::from(input.eidolons >= 5);
    let mut ratio = p.talent * (1. + growth(levels.talent + bonus) * 0.1);
    if enhanced {
        ratio += p.ultimate * (1. + growth(levels.ultimate + bonus) / 15.);
    }
    let mut effects = p.before_counter.clone();
    effects.extend(hit(
        input,
        AbilityTarget,
        AttackType::Insert,
        ratio + upgrades.coordinated,
        10.,
    ));
    if enhanced || upgrades.coordinated > 0. {
        let splash = if enhanced { ratio * 0.5 } else { 0. } + upgrades.coordinated;
        let mut adjacent = hit(input, ContextTarget, AttackType::Insert, splash, 10.);
        if enhanced && upgrades.coordinated > 0. {
            adjacent.extend(hit(
                input,
                ContextTarget,
                AttackType::Insert,
                upgrades.coordinated,
                10.,
            ));
            adjacent.push(area(
                TargetArea::ContextSplash,
                hit(
                    input,
                    ContextTarget,
                    AttackType::Insert,
                    upgrades.coordinated,
                    10.,
                ),
            ));
        }
        effects.push(area(TargetArea::Splash, adjacent));
    }
    let id = if enhanced { ENHANCED } else { COUNTER };
    action(id, ActionKind::FollowUp, 5., effects)
}

/// 每次敌方攻击结束时登记一次反击。强化次数在入队成功时扣除。
fn reactions(input: &CharacterBuild, on_invalid: CounterFallback) -> Vec<Effect> {
    let normal = Effect::RequestFrontCounterOnAllyAttacked {
        action: COUNTER.into(),
        on_invalid,
        on_queued: vec![],
    };
    let enhanced = Effect::RequestFrontCounterOnAllyAttacked {
        action: ENHANCED.into(),
        on_invalid,
        on_queued: vec![set(
            CHARGE,
            Expr::Add {
                left: Box::new(Expr::Variable { key: CHARGE.into() }),
                right: Box::new(n(-1.)),
            },
        )],
    };
    let mut ally = Vec::new();
    let mut effects = Vec::new();
    if input.eidolons >= 6 {
        // Rank06_ListenBeHit 先挂标，再判定是否反击。
        effects.push(Effect::Conditional {
            condition: Condition::AttackHitSelf,
            then_effects: vec![],
            else_effects: vec![apply(MARK, EventSource)],
        });
        ally.push(Effect::Chance {
            chance: Chance::Fixed(0.5),
            target: SelfUnit,
            effects: vec![normal.clone()],
        });
    }
    effects.push(Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::HasModifier {
                    id: GUARD.into(),
                    target: SelfUnit,
                },
                positive(CHARGE),
            ],
        },
        then_effects: vec![enhanced],
        else_effects: vec![Effect::Conditional {
            condition: Condition::AttackHitSelf,
            then_effects: vec![normal],
            else_effects: ally,
        }],
    });
    vec![Effect::Conditional {
        condition: Condition::EnemyAttackHitFront,
        then_effects: effects,
        else_effects: vec![],
    }]
}

/// Avatar_Klara_00_ComplexSkillAI 的普攻按单攻和弱点击破评分。
///
/// 战技取固定 20 分，加上战技点分的 30% 和反击标记分的 50%。
/// 标记数为三时取第二段右端点，四名起使用第三段。S2 前台的专用组为空，沿用本体。
fn automatic(scene: &mut CharacterSetup<'_>) {
    scene.prefer_common_attack(BASIC, Element::Physical, [40, 30], false);
    scene.auto_marked_attack(
        SKILL,
        AutoMarkedAttack {
            attack: BASIC.into(),
            modifier: MARK.into(),
            by_sp: vec![20., 35., 50., 80., 170.],
            by_count: vec![0., 25., 50., 75., 75., 100.],
        },
    );
}

/// 安装 1107 的基础技能、行迹与星魂。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let p = Parameters {
        basic: 0.5,
        skill: 0.6,
        talent: 0.8,
        ultimate: 0.96,
        charges: 2.,
        volley: false,
        on_invalid: CounterFallback::Cancel,
        before_counter: vec![],
        after_skill: vec![],
    };
    install_with(scene, input, &p, &Upgrades::default())
}

/// 按形态提供的倍率、反击目标规则和改造效果组装前台动作。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    p: &Parameters,
    upgrades: &Upgrades,
) -> Result<(), String> {
    let owner = scene.owner().to_owned();
    if scene.has_ultimate_resource() {
        return Err(format!("conflicting Clara resources for {owner:?}"));
    }
    scene.set_variable(CHARGE, 0.)?;
    let mut passive = vec![change(Property::DamageReduction, 0.1)];
    if input.traces.b2 {
        passive.push(change(Property::ControlRes, 0.35));
    }
    let counter_bonus = upgrades.counter_bonus + if input.traces.b3 { 0.3 } else { 0. };
    if counter_bonus > 0. {
        passive.push(change(Property::InsertDamageBonus, counter_bonus));
    }
    register(scene, TALENT, status(passive, None))?;
    register(scene, MARK, status(vec![], None))?;
    let ultimate_level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    register(
        scene,
        GUARD,
        status(
            vec![
                change(Property::TauntRatio, 5.),
                change(
                    Property::DamageReduction,
                    0.15 + 0.01 * growth(ultimate_level),
                ),
            ],
            Some(2),
        ),
    )?;

    let mut opening = vec![apply(TALENT, SelfUnit)];
    if input.technique {
        register(
            scene,
            TECHNIQUE,
            status(vec![change(Property::TauntRatio, 5.)], Some(2)),
        )?;
        opening.push(apply(TECHNIQUE, SelfUnit));
    }
    let mut ultimate = vec![
        apply(GUARD, SelfUnit),
        set(
            CHARGE,
            n(p.charges + if input.eidolons >= 6 { 1. } else { 0. }),
        ),
    ];
    if input.eidolons >= 2 {
        register(
            scene,
            ATTACK,
            status(vec![change(Property::AttackAddedRatio, 0.3)], Some(2)),
        )?;
        ultimate.push(apply(ATTACK, SelfUnit));
    }
    if upgrades.auto_skill {
        ultimate.push(Effect::RequestAreaSkill {
            action: SKILL.into(),
        });
    }
    let mut before = vec![apply(MARK, EventSource)];
    if input.traces.b1 {
        before.push(Effect::Chance {
            chance: Chance::Fixed(0.35),
            target: SelfUnit,
            effects: vec![Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target: SelfUnit,
            }],
        });
    }
    let trigger = |event, subject, effects| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    if input.eidolons >= 4 {
        let mut reduction = status(vec![change(Property::DamageReduction, 0.3)], None);
        reduction.lifetime = Some(Lifetime {
            event: BattleEvent::TurnStart,
            unit: TickUnit::Owner,
            ticks: 1,
        });
        register(scene, REDUCTION, reduction)?;
        scene.add_trigger(trigger(
            BattleEvent::AfterBeingAttacked,
            Some(owner.clone()),
            vec![apply(REDUCTION, SelfUnit)],
        ));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    scene.add_triggers([
        trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            vec![set(CHARGE, n(0.)), apply(TALENT, SelfUnit)],
        ),
        trigger(
            BattleEvent::BeforeBeingAttacked,
            Some(owner.clone()),
            before,
        ),
        trigger(
            BattleEvent::AttackCompleted,
            None,
            reactions(input, p.on_invalid),
        ),
        // PassiveATKCount 与 WarriorMode 同期到期。回合结束的监听器在状态到期后执行。
        trigger(
            BattleEvent::TurnEnd,
            Some(owner.clone()),
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: GUARD.into(),
                    target: SelfUnit,
                },
                then_effects: vec![],
                else_effects: vec![set(CHARGE, n(0.))],
            }],
        ),
        trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![
                set(CHARGE, n(0.)),
                Effect::RemoveModifier {
                    id: MARK.into(),
                    target: AllEnemies,
                    from_any_source: false,
                },
            ],
        ),
    ]);
    let basic_level = input.levels.basic + u8::from(input.eidolons >= 3);
    let basic = p.basic * (1. + 0.2 * f64::from(basic_level - 1));
    automatic(scene);
    scene.set_actions(vec![
        skill(input, p, upgrades),
        Action {
            sp_gain: 1,
            ..action(
                BASIC,
                ActionKind::Basic,
                20.,
                hit(input, AbilityTarget, AttackType::Direct, basic, 10.),
            )
        },
        Action {
            energy_cost: 110.,
            ..action(ULTIMATE, ActionKind::Ultimate, 5., ultimate)
        },
        counter(input, p, upgrades, false),
        counter(input, p, upgrades, true),
    ]);
    for id in [COUNTER, ENHANCED] {
        scene.set_insert_ability_priority(id.name(), InsertAbilityPriority::Attack);
    }
    Ok(())
}
