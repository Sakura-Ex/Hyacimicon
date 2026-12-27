//! 大黑塔（1401）。依据 4.8.0@1d1c113d0 的 Avatar_TheHerta_00_Ability、
//! AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig 与 ComplexSkillAI。
//! 解读属于每个敌人，谜底与灵感由施放者持有。强化战技在重置前记录本次倍率。

use crate::{
    content::characters::{
        attack_hit, n, skill_growth_steps,
        support::{change, grant, has, revoke, when},
    },
    content::prelude::*,
    dynamic_scope::DynamicScope,
    elements::Element::Ice,
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
    variables::VariableId,
};
use Target::{AbilityTarget, ContextTarget, EventSource, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("the_herta.basic");
const SKILL: ActionKey = ActionKey::new("the_herta.skill");
const ENHANCED: ActionKey = ActionKey::new("the_herta.enhanced_skill");
const ULTIMATE: ActionKey = ActionKey::new("the_herta.ultimate");
const MARK: ModifierKey = ModifierKey::new("the_herta.interpretation");
const ANSWER: ModifierKey = ModifierKey::new("the_herta.answer");
const INSPIRATION: ModifierKey = ModifierKey::new("the_herta.inspiration");
const INSIGHT: ModifierKey = ModifierKey::new("the_herta.insight");
const ATTACK: ModifierKey = ModifierKey::new("the_herta.ultimate_attack");
const TECHNIQUE: ModifierKey = ModifierKey::new("the_herta.technique");
const MAGE: ModifierKey = ModifierKey::new("the_herta.erudition");
const CRIT: ModifierKey = ModifierKey::new("the_herta.crit_damage");
const SPEED: ModifierKey = ModifierKey::new("the_herta.speed");
const PEN: ModifierKey = ModifierKey::new("the_herta.penetration");
const SPREAD: ModifierKey = ModifierKey::new("the_herta.spread");
// 强化战技帧依次保存计入倍率的解读层数、邻域最高层数和剩余灵感。
const COUNT: VariableId = VariableId::new(0);
const MAX: VariableId = VariableId::new(1);
const LEFT: VariableId = VariableId::new(2);

/// 玩法覆盖天赋一级的主目标倍率、每档易伤和额外计入智识的羁绊。
#[derive(Clone, Copy)]
pub(crate) struct Talent {
    /// 每名敌人入场的解读层数及每档易伤所需的层数。
    pub group: std::num::NonZeroU32,
    /// 玩法覆盖的单目标层数上限。
    pub cap: u32,
    /// 保留原有解读时，强化战技额外施加的层数。
    pub extra_layers: f64,
    pub ratio: f64,
    pub vulnerability: f64,
    pub extra_trait: u32,
}

/// 同一场的天赋参数和入战时确定的智识人数条件。
struct Rules<'a> {
    build: &'a CharacterBuild,
    talent: Option<Talent>,
    double: bool,
}

/// 组合固定倍率与施放时读取的额外倍率。
fn plus(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

/// 按每层倍率或每个目标的能量换算总量。
fn times(value: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(factor).into(),
    }
}

/// 在对应效果执行时比较层数或目标数量。
fn compare(left: Expr, comparison: Comparison, right: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}

/// 读取当前技能或攻击收尾监听单独保存的值。
fn read(id: VariableId) -> Expr {
    Expr::ScopedVariable {
        scope: DynamicScope::Ability,
        id,
    }
}

/// 保存本次施放的快照，嵌套监听使用自己的变量范围。
fn write(id: VariableId, value: Expr) -> Effect {
    Effect::SetScopedDynamicValue {
        scope: DynamicScope::Ability,
        id,
        value,
    }
}

/// 只读取当前大黑塔施加的层数。
fn layers(key: ModifierKey, target: Target) -> Expr {
    Expr::ModifierStacks {
        id: key.into(),
        target,
    }
}

/// 按状态定义的上限累加本次获得的层数。
fn stack(key: ModifierKey, target: Target, stacks: Expr) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks,
    }
}

/// 重设前清除指定目标上本人的旧层数。
fn remove(key: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: key.into(),
        target,
        from_any_source: false,
    }
}

/// 将选区中的每名敌人依次绑定为当前目标。
fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

/// 登记按来源隔离的标记与增益，有限寿命在持有者回合结束时扣减。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    max_stacks: u32,
    turns: Option<u32>,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties,
        max_stacks,
        stack_mode: if max_stacks > 1 {
            StackMode::AddBySource
        } else {
            StackMode::ReplaceBySource
        },
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
    };
    scene
        .register_modifier(key.name(), definition, None)
        .map_err(|id| format!("conflicting The Herta modifier {id}"))
}

impl Rules<'_> {
    /// 每个敌人独立持有的解读上限。
    fn cap(&self) -> u32 {
        self.talent.map_or(42, |t| t.cap)
    }

    /// 只有新施加的解读累计谜底。重排、离场转移和强化战技重设层数独立处理。
    fn apply(&self, target: Target, count: f64) -> Vec<Effect> {
        let mut effects = vec![stack(MARK, target, n(count))];
        if self.build.traces.b3 {
            effects.push(stack(ANSWER, SelfUnit, n(count)));
        }
        effects
    }

    /// 双智识行迹每次投放一层，已满层时改选其余命中目标。
    /// 逐层重选可以在本次攻击内先补满第一名，再把余量给第二名。
    fn extra_layer(&self) -> Effect {
        const HIGHEST: VariableId = VariableId::new(0);
        let current = || layers(MARK, ContextTarget);
        let mut effects = vec![
            write(HIGHEST, n(0.)),
            area(
                TargetArea::AttackTargets,
                vec![when(
                    compare(current(), Comparison::Less, n(f64::from(self.cap()))),
                    vec![write(
                        HIGHEST,
                        Expr::Maximum {
                            left: read(HIGHEST).into(),
                            right: current().into(),
                        },
                    )],
                )],
            ),
            area(
                TargetArea::AttackTargets,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            compare(read(HIGHEST), Comparison::Greater, n(0.)),
                            compare(current(), Comparison::Equal, read(HIGHEST)),
                        ],
                    },
                    vec![grant(MARK, ContextTarget), write(HIGHEST, n(0.))],
                )],
            ),
        ];
        if self.build.traces.b3 {
            // PointB2_Ally 的成功和满层分支均给一层谜底，后者要求仍有命中目标。
            effects.push(Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AttackTargets,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![grant(ANSWER, SelfUnit)],
            });
        }
        Effect::WithDynamicScope {
            scope: DynamicScope::Ability,
            effects,
        }
    }

    /// 首波在队友开场攻击前挂解读。之后的入场通知补齐增援与后续波次，
    /// 首波已带有本人标记的敌人保留开场攻击累积的层数。
    fn install_marks(&self, scene: &mut CharacterSetup<'_>) {
        let initial = self.talent.map_or(1., |t| f64::from(t.group.get()));
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![area(TargetArea::All, self.apply(ContextTarget, initial))],
        );
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::EnemyEntered,
            vec![when(
                compare(layers(MARK, EventTarget), Comparison::Equal, n(0.)),
                self.apply(EventTarget, initial),
            )],
        ));
        if self.talent.is_none() {
            scene.add_wave_opening(
                priority::EnterBattle::CharacterBuff,
                vec![Effect::WithTargets {
                    selection: TargetSelection {
                        count: Some(1),
                        order: TargetOrder::StrongestRandom,
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: self.apply(ContextTarget, 25.),
                }],
            );
        }
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::EnemyDefeated,
            vec![Effect::RedistributeModifier {
                id: MARK.into(),
                from_exit: true,
            }],
        ));
    }

    /// 冷漠的诚实在每个敌人首次被命中前加层，收尾按不同敌人数固定回能。
    fn listen(&self, scene: &mut CharacterSetup<'_>) {
        let owner = scene.owner();
        let mut listen = |event, effects| scene.add_trigger(Trigger::new(owner, event, effects));
        let mut finish = vec![];
        let dual_trace = self.double && self.build.traces.b2;
        if self.build.traces.b1 {
            listen(
                BattleEvent::BeforeAttackHit,
                vec![when(
                    Condition::EventSourceInTeam,
                    self.apply(EventTarget, 1.),
                )],
            );
            let count = Expr::Minimum {
                left: Expr::Event {
                    field: EventValue::TargetCount,
                }
                .into(),
                right: n(5.).into(),
            };
            let count = if dual_trace {
                Expr::Maximum {
                    left: count.into(),
                    right: n(3.).into(),
                }
            } else {
                count
            };
            finish.push(Effect::DynamicEnergy {
                target: SelfUnit,
                amount: times(count, 3.),
            });
        }
        if dual_trace {
            finish.push(self.extra_layer());
            finish.push(when(
                has(MAGE, EventSource),
                vec![self.extra_layer(), self.extra_layer()],
            ));
            listen(
                BattleEvent::MemospriteEnter,
                vec![grant(CRIT, Target::TeamAuraRecipients)],
            );
        }
        if !finish.is_empty() {
            listen(
                BattleEvent::AfterAttack,
                vec![when(Condition::TeamAttackHitEnemy, finish)],
            );
        }
    }

    /// 一魂先读取主目标与相邻格中的最大层数，增伤门槛先于双智识翻倍。
    /// S2 的 Skill21_Phase02 保留原标记，先加十层，再加一层或一魂的十五层。
    /// 两种形态随后都调用 SKL02 模板另加一层，行迹首次命中另计。
    fn prepare(&self) -> Vec<Effect> {
        let mut effects = vec![write(COUNT, layers(MARK, AbilityTarget))];
        let e1 = self.build.eidolons >= 1;
        if e1 {
            effects.extend([
                write(MAX, n(0.)),
                area(
                    TargetArea::Blast,
                    vec![write(
                        MAX,
                        Expr::Maximum {
                            left: read(MAX).into(),
                            right: layers(MARK, ContextTarget).into(),
                        },
                    )],
                ),
                write(COUNT, plus(read(COUNT), times(read(MAX), 0.5))),
            ]);
        }
        if self.build.traces.b1 {
            effects.push(when(
                compare(read(COUNT), Comparison::GreaterEqual, n(42.)),
                vec![grant(INSIGHT, SelfUnit)],
            ));
        }
        if let Some(talent) = self.talent {
            effects.push(stack(MARK, AbilityTarget, n(talent.extra_layers)));
        } else {
            effects.push(remove(MARK, AbilityTarget));
        }
        effects.push(stack(MARK, AbilityTarget, n(if e1 { 15. } else { 1. })));
        effects
    }

    /// 战技前三段按主目标、左右一格、已命中者的相邻格依次展开。
    /// 第二段前固定下一段范围，敌人中途退场时保留原落点，空格切断传播。
    fn skill(&self, enhanced: bool) -> Action {
        let b = self.build;
        let boost = 2 * u8::from(b.eidolons >= 3);
        let scale = 1. + skill_growth_steps(b.levels.skill + boost) * 0.1;
        let ratio = if enhanced { 0.4 } else { 0.35 } * scale;
        let hit =
            |target, value| attack_hit(Ice, target, AttackType::Direct, value, 5., b.break_damage);
        let mut effects = if enhanced { self.prepare() } else { vec![] };
        effects.extend(self.apply(AbilityTarget, 1.));
        effects.extend([
            Effect::AttackSegment {
                effects: hit(AbilityTarget, n(ratio)),
            },
            area(
                TargetArea::Blast,
                vec![area(
                    TargetArea::ContextBlast,
                    vec![grant(SPREAD, ContextTarget)],
                )],
            ),
            Effect::AttackSegment {
                effects: vec![area(TargetArea::Blast, hit(ContextTarget, n(ratio)))],
            },
            Effect::AttackSegment {
                effects: vec![area(
                    TargetArea::All,
                    vec![when(
                        has(SPREAD, ContextTarget),
                        hit(ContextTarget, n(ratio)),
                    )],
                )],
            },
            revoke(SPREAD),
        ]);
        if enhanced {
            let talent = self.talent.map_or(0.04, |t| t.ratio)
                * (1. + 0.1 * skill_growth_steps(b.levels.talent + boost))
                * if self.double { 2. } else { 1. };
            let primary = Expr::TargetContext {
                field: TargetContextField::IsPrimary,
            };
            let extra = plus(
                times(read(COUNT), talent * 0.5),
                Expr::Multiply {
                    left: times(read(COUNT), talent * 0.5).into(),
                    right: primary.into(),
                },
            );
            effects.push(Effect::AttackSegment {
                effects: vec![area(
                    TargetArea::All,
                    hit(ContextTarget, plus(n(scale * 0.2), extra)),
                )],
            });
        }
        effects.push(Effect::AttackFinish);
        if enhanced {
            if b.eidolons >= 2 {
                effects.push(Effect::AdvanceNext {
                    target: SelfUnit,
                    fraction: 0.35,
                });
            }
            effects.extend([
                revoke(INSIGHT),
                write(LEFT, plus(layers(INSPIRATION, SelfUnit), n(-1.))),
                remove(INSPIRATION, SelfUnit),
                when(
                    compare(read(LEFT), Comparison::Greater, n(0.)),
                    vec![stack(INSPIRATION, SelfUnit, read(LEFT))],
                ),
            ]);
        }
        Action {
            id: if enhanced { ENHANCED } else { SKILL }.into(),
            kind: ActionKind::Skill,
            energy_cost: 0.,
            energy_gain: 30.,
            sp_cost: 1,
            sp_gain: 0,
            effects: if enhanced {
                vec![Effect::WithDynamicScope {
                    scope: DynamicScope::Ability,
                    effects,
                }]
            } else {
                effects
            },
        }
    }

    /// 施放时固定谜底倍率与六魂敌人数分档。重排后先获得攻击力，再结算冰伤。
    fn ultimate(&self) -> Action {
        const MULTIPLIER: VariableId = VariableId::new(0);
        const ENEMY_COUNT: VariableId = VariableId::new(1);
        let b = self.build;
        let rank = b.eidolons;
        let scale = 1. + skill_growth_steps(b.levels.ultimate + 2 * u8::from(rank >= 5)) * 0.1;
        let mut effects = vec![
            Effect::RedistributeModifier {
                id: MARK.into(),
                from_exit: false,
            },
            grant(ATTACK, SelfUnit),
            write(
                MULTIPLIER,
                plus(n(scale), times(layers(ANSWER, SelfUnit), 0.01)),
            ),
        ];
        if rank >= 6 {
            effects.extend([
                write(ENEMY_COUNT, n(0.)),
                area(
                    TargetArea::All,
                    vec![write(ENEMY_COUNT, plus(read(ENEMY_COUNT), n(1.)))],
                ),
                Effect::Conditional {
                    condition: compare(read(ENEMY_COUNT), Comparison::GreaterEqual, n(3.)),
                    then_effects: vec![write(MULTIPLIER, plus(read(MULTIPLIER), n(1.4)))],
                    else_effects: vec![Effect::Conditional {
                        condition: compare(read(ENEMY_COUNT), Comparison::Equal, n(2.)),
                        then_effects: vec![write(MULTIPLIER, plus(read(MULTIPLIER), n(2.5)))],
                        else_effects: vec![write(MULTIPLIER, plus(read(MULTIPLIER), n(4.)))],
                    }],
                },
            ]);
        }
        effects.extend(attack_hit(
            Ice,
            Target::AllEnemies,
            AttackType::Ultimate,
            read(MULTIPLIER),
            20.,
            b.break_damage,
        ));
        effects.extend([
            Effect::AttackFinish,
            stack(INSPIRATION, SelfUnit, n(if rank >= 2 { 2. } else { 1. })),
            Effect::ActImmediately,
        ]);
        Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            energy_cost: 220.,
            energy_gain: 5.,
            sp_cost: 0,
            sp_gain: 0,
            effects: vec![Effect::WithDynamicScope {
                scope: DynamicScope::Ability,
                effects,
            }],
        }
    }
}

/// Skill01 在 42 层时不再鼓励普攻该目标。Skill21 的满层评分跃升到两万。
/// 普通战技更偏好两个邻位都可选的中心。
fn targeting(scene: &mut CharacterSetup<'_>) {
    let score = |strength, neighbors, ranges| EnemyScore {
        unmarked_percent: None,
        compare_basic: None,
        strength,
        neighbors,
        ranges,
        modifier: MARK.into(),
        prefer_lowest_hp: false,
    };
    scene.set_enemy_score(
        BASIC,
        score(
            [0.; 3],
            [0.; 3],
            vec![
                [0., 5., 2., 20.],
                [5., 10., 20., 40.],
                [10., 20., 40., 70.],
                [20., 30., 70., 100.],
                [30., 41.5, 100., 150.],
            ],
        ),
    );
    scene.set_enemy_score(SKILL, score([20., 400., 550.], [50., 350., 1500.], vec![]));
    scene.set_enemy_score(
        ENHANCED,
        score(
            [200., 4000., 5500.],
            [500., 500., 3000.],
            vec![
                [0., 5., 2000., 2000.],
                [5., 10., 2000., 4000.],
                [10., 20., 4000., 7000.],
                [20., 30., 7000., 10000.],
                [30., 41.5, 10000., 16000.],
                [41.5, 1000., 20000., 20000.],
            ],
        ),
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
}

/// 安装本体和前台共用动作。智识和群攻按参战实例取并集，四魂按真实命途加速。
/// 三魂提高战技与天赋两级，五魂提高普攻一级与终结技两级。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    talent: Option<Talent>,
) -> Result<(), String> {
    let mages: Vec<_> = scene
        .participants()
        .filter_map(|(_, unit)| {
            let mage = team.paths.get(&unit.id) == Some(&CharacterPath::Erudition);
            let extra = talent.is_some_and(|t| {
                team.input
                    .member_traits
                    .get(&unit.id)
                    .is_some_and(|ids| ids.contains(&t.extra_trait))
            });
            (mage || extra).then_some((unit.id, mage))
        })
        .collect();
    let rules = Rules {
        build: b,
        talent,
        double: mages.len() >= 2,
    };
    let mut properties = vec![];
    if let Some(t) = talent {
        properties.push(change(
            Property::VulnerabilityPerGroup { size: t.group },
            t.vulnerability,
        ));
    }
    define(scene, MARK, rules.cap(), None, properties)?;
    define(scene, ANSWER, 99, None, vec![])?;
    define(scene, INSPIRATION, 4, None, vec![])?;
    define(scene, SPREAD, 1, None, vec![])?;
    define(scene, MAGE, 1, None, vec![])?;
    let ult = skill_growth_steps(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
    define(
        scene,
        ATTACK,
        1,
        Some(3),
        vec![change(Property::AttackAddedRatio, 0.4 + 0.04 * ult)],
    )?;
    define(
        scene,
        INSIGHT,
        1,
        None,
        vec![change(Property::DamageBonus, 0.5)],
    )?;
    let mut opening = vec![];
    if b.technique {
        define(
            scene,
            TECHNIQUE,
            1,
            Some(2),
            vec![change(Property::AttackAddedRatio, 0.6)],
        )?;
        opening.push(grant(TECHNIQUE, SelfUnit));
    }
    if b.eidolons >= 2 {
        opening.push(grant(INSPIRATION, SelfUnit));
    }
    if b.eidolons >= 4 {
        scene.prepare_ally_speeds();
        define(
            scene,
            SPEED,
            1,
            None,
            vec![change(Property::SpeedAddedRatio, 0.12)],
        )?;
    }
    if b.eidolons >= 6 {
        define(
            scene,
            PEN,
            1,
            None,
            vec![change(Property::ElementResistancePenetration(Ice), 0.2)],
        )?;
        opening.push(grant(PEN, SelfUnit));
    }
    if rules.double && b.traces.b2 {
        define(
            scene,
            CRIT,
            1,
            None,
            vec![
                change(Property::Bonus(Attribute::CritDamage), 0.8),
                change(Property::ExcludeFromInheritance, 1.),
            ],
        )?;
        opening.push(grant(CRIT, Target::TeamAuraRecipients));
    }
    for (id, real) in mages {
        let mut effects = vec![grant(MAGE, ContextTarget)];
        if real && b.eidolons >= 4 {
            effects.push(grant(SPEED, ContextTarget));
        }
        opening.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllyIncludingUnselectable(id),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects,
        });
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    rules.install_marks(scene);
    rules.listen(scene);
    targeting(scene);
    for (key, active) in [(SKILL, false), (ENHANCED, true)] {
        if !scene.require_action_modifier(key.name(), INSPIRATION.name(), active) {
            return Err(format!(
                "duplicate The Herta skill requirement {}",
                key.name()
            ));
        }
    }
    let level = b.levels.basic + u8::from(b.eidolons >= 5);
    let mut basic = attack_hit(
        Ice,
        AbilityTarget,
        AttackType::Direct,
        n(0.4 + 0.1 * f64::from(level)),
        10.,
        b.break_damage,
    );
    basic.push(Effect::AttackFinish);
    scene.set_actions(vec![
        rules.skill(true),
        rules.skill(false),
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            energy_cost: 0.,
            energy_gain: 20.,
            sp_cost: 0,
            sp_gain: 1,
            effects: basic,
        },
        rules.ultimate(),
    ]);
    Ok(())
}
