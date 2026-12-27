//! 飞霄本体。依据 4.7 dfdfe3337 的 1220 技能、行迹、星魂和 Avatar_Feixiao_00。
//! 飞黄只在攻击收尾结算。战技自带追击与队友触发的限次追击各自入队。
mod generated_ai;
use crate::{
    content::characters::{
        attack_hit, n, skill_growth_steps as growth,
        support::{change, grant, when},
    },
    content::prelude::*,
    elements::Element::Wind,
    expression::Expression as E,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, StackMode, TickUnit},
};
use Target::{AbilityTarget, SelfUnit};
mod ultimate;
pub(crate) use ultimate::{scaled, LEFT};

const BASIC: ActionKey = ActionKey::new("feixiao/basic");
const SKILL: ActionKey = ActionKey::new("feixiao/skill");
const FOLLOW: ActionKey = ActionKey::new("feixiao/follow_up");
const ULT: ActionKey = ActionKey::new("feixiao/ultimate");
const READY: VariableKey = VariableKey::new(0, "feixiao/follow_ready");
const COUNT: VariableKey = VariableKey::new(1, "feixiao/e2_count");
const OVERFLOW: VariableKey = VariableKey::new(2, "feixiao/overflow");
const INSERT_CRIT: ModifierKey = ModifierKey::new("feixiao/insert_crit");
const PENETRATION: ModifierKey = ModifierKey::new("feixiao/penetration");
const BOOST: ModifierKey = ModifierKey::new("feixiao/damage");
const SPEED: ModifierKey = ModifierKey::new("feixiao/speed");
const POWER: ModifierKey = ModifierKey::new("feixiao/attack");
const CRIT: ModifierKey = ModifierKey::new("feixiao/technique_crit");

/// 一次安装所需的飞黄获取规则和终结技。普攻、战技与追击共用本体实现。
pub(crate) struct Skills<'a> {
    build: &'a CharacterBuild,
    pub charge: Effect,
    pub ultimate: ultimate::Ultimate,
}

impl<'a> Skills<'a> {
    pub(crate) fn new(build: &'a CharacterBuild) -> Self {
        Self {
            build,
            charge: charge(build),
            ultimate: ultimate::Ultimate::new(build),
        }
    }
}

pub(crate) fn add(left: E, right: E) -> E {
    E::Add {
        left: left.into(),
        right: right.into(),
    }
}

/// 构造相乘表达式，供分段倍率和玩法加成共用。
pub(crate) fn times(left: E, right: E) -> E {
    E::Multiply {
        left: left.into(),
        right: right.into(),
    }
}

/// 在效果执行时比较动态表达式和固定阈值。
pub(crate) fn compare(left: E, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(value),
    }
}

/// 按结算时的条件执行其中一组效果。
pub(crate) fn branch(
    condition: Condition,
    then_effects: Vec<Effect>,
    else_effects: Vec<Effect>,
) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn own() -> Condition {
    Condition::EventFlag {
        flag: EventFlag::SourceIsSelf,
    }
}

fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 把事件限定在当前飞霄实例，可进一步限定到她的某个动作。
fn own_hook(
    owner: UnitId,
    event: BattleEvent,
    action: Option<ActionKey>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        action: action.map(String::from),
        ..Trigger::new(owner, event, effects)
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    property: Property,
    value: f64,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties: vec![change(property, value)],
            },
            None,
        )
        .map_err(|id| format!("conflicting modifier {id}"))
}

fn gain(amount: E) -> Effect {
    Effect::UltimateResource {
        amount,
        target: SelfUnit,
    }
}

/// 满十二点后仍可保存一次前台攻击进度。完整一点的奖励不占用此半点。
fn half() -> Effect {
    branch(
        compare(
            E::TargetUltimateResource { target: SelfUnit },
            Comparison::GreaterEqual,
            12.,
        ),
        vec![OVERFLOW.set(n(0.5))],
        vec![gain(n(0.5))],
    )
}

/// 从十一点半获得整点时，将已有的半点进度留到下次扣费后。
pub(crate) fn full() -> Vec<Effect> {
    vec![
        when(
            compare(
                E::TargetUltimateResource { target: SelfUnit },
                Comparison::Equal,
                11.5,
            ),
            vec![OVERFLOW.set(n(0.5))],
        ),
        gain(n(1.)),
    ]
}

/// 每次完整攻击只记一次。后台按独立的一次一档计算，二魂将前六次追击提高到一点。
fn charge(b: &CharacterBuild) -> Effect {
    let mut count = half();
    if b.eidolons >= 2 {
        let mut enhanced = vec![COUNT.set(add(COUNT.read(), n(1.)))];
        enhanced.extend(full());
        count = branch(
            all(vec![
                Condition::AttackIncludesFollowUp,
                compare(COUNT.read(), Comparison::Less, 6.),
            ]),
            enhanced,
            vec![count],
        );
    }
    count
}

fn counters(owner: UnitId, b: &CharacterBuild, count: Effect) -> Vec<Trigger> {
    use BattleEvent::*;
    let valid = all(vec![
        Condition::TeamAttackHitEnemy,
        Condition::Not {
            condition: Box::new(all(vec![
                own(),
                Condition::ActionKind {
                    kind: ActionKind::Ultimate,
                },
            ])),
        },
    ]);
    let chase = when(
        all(vec![
            Condition::AllyAttackHitEnemy,
            Condition::CanFollowUp,
            compare(READY.read(), Comparison::Greater, 0.),
        ]),
        vec![
            READY.set(n(0.)),
            Effect::RequestFollowUpOnAllyAttack {
                action: FOLLOW.into(),
            },
        ],
    );
    let mut reset = vec![];
    if b.traces.b1 {
        reset.push(when(
            compare(READY.read(), Comparison::Greater, 0.),
            vec![half()],
        ));
    }
    reset.extend([READY.set(n(1.)), COUNT.set(n(0.))]);
    vec![
        Trigger::new(
            owner,
            AttackCompleted,
            vec![when(valid, vec![count]), chase],
        ),
        own_hook(
            owner,
            AttackCompleted,
            Some(SKILL),
            vec![when(
                Condition::CanFollowUp,
                vec![Effect::RequestFollowUpOnOwnAttack {
                    action: FOLLOW.into(),
                }],
            )],
        ),
        own_hook(owner, TurnStart, None, reset),
        own_hook(
            owner,
            BeforeSkillUse,
            Some(ULT),
            vec![when(
                all(vec![
                    compare(OVERFLOW.read(), Comparison::Greater, 0.),
                    compare(
                        E::TargetUltimateResource { target: SelfUnit },
                        Comparison::Less,
                        12.,
                    ),
                ]),
                vec![gain(OVERFLOW.read()), OVERFLOW.set(n(0.))],
            )],
        ),
    ]
}

/// 普攻和战技逐次命中。战技的追加攻击由完整攻击事件发出，不消耗天赋次数。
fn direct(b: &CharacterBuild, skill: bool) -> Action {
    let (id, kind, ratio, stance, parts) = if skill {
        (
            SKILL,
            ActionKind::Skill,
            1. + 0.1 * growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5)),
            20.,
            [0.34, 0.33, 0.33],
        )
    } else {
        (
            BASIC,
            ActionKind::Basic,
            0.5 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3) - 1),
            10.,
            [0.2, 0.2, 0.6],
        )
    };
    let effects = parts
        .into_iter()
        .flat_map(|part| {
            attack_hit(
                Wind,
                AbilityTarget,
                AttackType::Direct,
                n(ratio * part),
                stance * part,
                b.break_damage,
            )
        })
        .collect();
    action(id, kind, effects)
}

/// 追击的两回合增伤在本次命中前生效。六魂同时保留追击与终结技分类。
fn follow(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let steps = growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
    register(
        scene,
        BOOST,
        Property::DamageBonus,
        0.3 + 0.03 * steps,
        Some(2),
    )?;
    let mut effects = vec![grant(BOOST, SelfUnit)];
    if b.eidolons >= 4 {
        register(scene, SPEED, Property::SpeedAddedRatio, 0.08, Some(2))?;
        effects.push(grant(SPEED, SelfUnit));
    }
    let hits = attack_hit(
        Wind,
        AbilityTarget,
        AttackType::Insert,
        n(0.55 + 0.055 * steps + if b.eidolons >= 6 { 1.4 } else { 0. }),
        if b.eidolons >= 4 { 10. } else { 5. },
        b.break_damage,
    );
    if b.eidolons >= 6 {
        effects.push(Effect::WithAttackTypeAlias {
            original: AttackType::Insert,
            regarded_as: AttackType::Ultimate,
            effects: hits,
        });
    } else {
        effects.extend(hits);
    }
    Ok(action(FOLLOW, ActionKind::FollowUp, effects))
}

/// 场景通过 `feixiao/dragged` 指定牵引人数，默认一人。首波和后续波次都发动独立攻击，必暴仅覆盖秘技。
fn technique(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    register(scene, CRIT, Property::Bonus(Attribute::CritRate), 1., None)?;
    let count = scene.value("feixiao/dragged").unwrap_or(1.);
    if !(1.0..=f64::from(u32::MAX)).contains(&count) || count.fract() != 0. {
        return Err("invalid Feixiao dragged count".into());
    }
    let hits = attack_hit(
        Wind,
        Target::AllEnemies,
        AttackType::Maze,
        n((count + 1.).min(10.)),
        10.,
        b.break_damage,
    );
    scene.add_wave_opening(
        priority::EnterBattle::CharacterDamage,
        vec![
            grant(CRIT, SelfUnit),
            Effect::AttackInstance { effects: hits },
            Effect::RemoveModifier {
                id: CRIT.into(),
                target: SelfUnit,
                from_any_source: false,
            },
        ],
    );
    Ok(())
}

/// 安装风属性巡猎飞霄。终结技门槛和费用均为六点，普通能量回复不改变飞黄。
impl Skills<'_> {
    pub(crate) fn install(self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        let b = self.build;
        scene.register_resource(ResourceDefinition::paid(
            scene.unit().initial_energy,
            12.,
            6.,
        ))?;
        scene.disable_energy();
        // 四魂按基础速度计算加速。保留调用方指定的白值，普通模板使用角色基础速度。
        scene.ensure_base_speed(112.);
        // 队友攻击也会触发追击判定，次数与溢出始终归飞霄本人。
        for (key, value) in [(READY, 1.), (COUNT, 0.), (OVERFLOW, 0.)] {
            scene.set_variable(key, value)?;
        }
        scene.declare_variable(LEFT)?;
        scene.declare_variable(ultimate::STACKS)?;
        let owner = scene.owner();
        scene.add_triggers(counters(owner, b, self.charge));
        let mut opening = vec![];
        if b.traces.b1 {
            opening.push(gain(n(3.)));
        }
        if b.traces.b2 {
            register(scene, INSERT_CRIT, Property::InsertCritDamage, 0.36, None)?;
            opening.push(grant(INSERT_CRIT, SelfUnit));
        }
        if b.traces.b3 {
            register(scene, POWER, Property::AttackAddedRatio, 0.48, Some(3))?;
            scene.add_trigger(own_hook(
                owner,
                BattleEvent::BeforeSkillUse,
                Some(SKILL),
                vec![grant(POWER, SelfUnit)],
            ));
        }
        if b.eidolons >= 6 {
            register(
                scene,
                PENETRATION,
                Property::UltimateResistancePenetration,
                0.2,
                None,
            )?;
            opening.push(grant(PENETRATION, SelfUnit));
        }
        if b.technique {
            opening.push(gain(n(1.)));
            technique(scene, b)?;
        }
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
        scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
        let basic = BASIC;
        let skill = SKILL;
        let ult = ULT;
        generated_ai::install(scene, basic, skill, ult);
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
        // 普攻与战技同比除以二，终结技同比除以二十。强度每档都折合一百分。
        for key in [basic, skill] {
            scene.register_blast(
                key,
                Wind,
                generated_ai::ATTACK_WEIGHTS,
                false,
                SingleAttackScoring::HealthWithNeighborFactor { strength: 100 },
            );
        }
        scene.register_blast(
            ult,
            Wind,
            generated_ai::ATTACK_WEIGHTS,
            false,
            SingleAttackScoring::MidHealthStrongPriority,
        );
        let chase = follow(scene, b)?;
        scene.set_actions(vec![direct(b, true), direct(b, false), chase]);
        self.ultimate.install(scene, b);
        Ok(())
    }
}
