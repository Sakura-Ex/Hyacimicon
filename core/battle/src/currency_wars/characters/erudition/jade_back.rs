//! 4.7 S2 characters-002（131402）。数据仓库 8f992be
//! data/encyclopedia/character_details.json，后台技能 13140201xx 至 13140204xx、星魂。
//! 监听和伤害顺序据 TurnBasedGameData dfdfe3337 的
//! BattleEvent_GridFight_S2_Jade_00_Ability.json，行号均对应该版本。
//! 星级面板、行迹、光锥与每魂基础修正由组装方提供。未实测的时序见各处注释。
pub(crate) mod assembly;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
};
use std::collections::BTreeMap;

const CHARGE: &str = "jade.charge";
const ENHANCED: &str = "jade.enhanced";
const PAWN: &str = "jade.pawn";
const IN_FOLLOW: &str = "jade.in_follow_up";
const QUANTUM: DamageElement = DamageElement::Fixed {
    element: Element::Quantum,
};

struct Rates {
    speed: f64,
    basic: f64,
    collector_speed: f64,
    collector_crit: f64,
    additional: f64,
    ultimate: f64,
    follow: f64,
    pawn_crit: f64,
    pawn_attack: f64,
}

// docs/game-data/currency-wars-character-data.md，玩法 ID 131402。
pub(crate) fn strength(stars: u8) -> Result<(f64, f64), String> {
    match stars {
        1 => Ok((100., 200.)),
        2 => Ok((160., 320.)),
        3 => Ok((220., 2000.)),
        _ => Err("Jade requires 1 to 3 stars".into()),
    }
}

impl Rates {
    fn at(stars: u8) -> Result<Self, String> {
        let i = match stars {
            1..=3 => usize::from(stars - 1),
            _ => return Err("Jade requires 1 to 3 stars".into()),
        };
        Ok(Self {
            speed: [1.6, 2.0, 2.4][i],
            basic: [3.2, 4.0, 32.0][i],
            collector_speed: [50., 60., 80.][i],
            collector_crit: [0.2, 0.3, 0.4][i],
            additional: [1.6, 2., 16.][i],
            ultimate: [8., 10., 80.][i],
            follow: [6., 7.5, 60.][i],
            pawn_crit: [0.03, 0.04, 0.10][i],
            pawn_attack: [0.05, 0.10, 0.20][i],
        })
    }
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: Box::new(left),
        right: Box::new(right),
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn compare(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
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
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn missing(id: &str, target: Target) -> Condition {
    Condition::Not {
        condition: Box::new(has(id, target)),
    }
}
fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
    }
}
fn damage(ratio: f64, attack_type: AttackType, target: Target) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: QUANTUM,
        attack_type,
        can_crit: true,
        target,
    }
}
fn group(side: TargetSide, area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(side)
        },
        effects,
    }
}

fn basic(r: &Rates) -> Action {
    Action {
        id: JADE_BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 20.,
        effects: vec![
            damage(r.basic, AttackType::Direct, Target::AbilityTarget),
            group(
                TargetSide::Opposing,
                TargetArea::Splash,
                vec![damage(
                    r.basic / 2.,
                    AttackType::Direct,
                    Target::ContextTarget,
                )],
            ),
        ],
    }
}

fn ultimate(r: &Rates, energy: f64, ignore: Option<&str>) -> Action {
    // 暂按重置为两次处理，终结技自己的收尾充能可以触发强化追击。
    let mut effects = vec![set(ENHANCED, n(2.))];
    if let Some(id) = ignore {
        effects.push(apply(id, Target::SelfUnit));
    }
    effects.push(damage(r.ultimate, AttackType::Ultimate, Target::AllEnemies));
    Action {
        id: JADE_ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: energy,
        energy_gain: 0.,
        effects,
    }
}

fn follow_up(r: &Rates, pawn: &str, boost: Option<&str>, crit: Option<&str>) -> Action {
    // “立即获得”按本次伤害已享受新层处理。计数同步封顶，用于二魂阈值。
    let mut effects = vec![
        set(IN_FOLLOW, n(1.)),
        apply(pawn, Target::SelfUnit),
        set(
            PAWN,
            Expr::Minimum {
                left: Box::new(add(var(PAWN), n(1.))),
                right: Box::new(n(99.)),
            },
        ),
    ];
    if let Some(id) = crit {
        effects.push(when(
            compare(var(PAWN), Comparison::Equal, 15.),
            vec![apply(id, Target::SelfUnit)],
        ));
    }
    if let Some(id) = boost {
        effects.push(apply(id, Target::SelfUnit));
    }
    // 2626–3017：五段共享一次攻击，分别判定暴击和幸运一击。
    let hits = |ratio: f64| {
        vec![
            Effect::Repeat {
                count: n(4.),
                effects: vec![damage(ratio * 0.1, AttackType::Insert, Target::AllEnemies)],
            },
            damage(ratio * 0.6, AttackType::Insert, Target::AllEnemies),
        ]
    };
    let mut enhanced = vec![set(ENHANCED, add(var(ENHANCED), n(-1.)))];
    enhanced.extend(hits(r.follow * 2.));
    effects.push(Effect::Conditional {
        condition: compare(var(ENHANCED), Comparison::Greater, 0.),
        then_effects: enhanced,
        else_effects: hits(r.follow),
    });
    if let Some(id) = boost {
        effects.push(remove(id, Target::SelfUnit));
    }
    // 2203、3017、3134：攻击收尾时 InPursuedAttack 仍在，六魂附伤不吃一魂追击增伤。
    effects.extend([Effect::AttackFinish, set(IN_FOLLOW, n(0.))]);
    Action {
        id: JADE_FOLLOW_UP.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects,
    }
}

fn contract_damage(r: &Rates) -> Effect {
    Effect::ForEachAttackTarget {
        effects: vec![Effect::AdditionalDamage {
            from_context: false,
            scale: Scale::Attack,
            ratio: n(r.additional),
            flat: n(0.),
            element: QUANTUM,
            attack_type: AttackType::Pursued,
            can_crit: true,
            target: Target::ContextTarget,
            counts_as_hit: false,
        }],
    }
}

fn charge(compensate: bool) -> Effect {
    let count = Expr::Event {
        field: EventValue::TargetCount,
    };
    // 239–368：一魂补偿要求攻击者持有收债人，命中一人补二点、两人补一点。
    let gain = if compensate {
        Expr::Maximum {
            left: Box::new(count.clone()),
            right: Box::new(n(3.)),
        }
    } else {
        count.clone()
    };
    let mut effects = vec![set(
        CHARGE,
        Expr::Minimum {
            left: Box::new(add(var(CHARGE), gain)),
            right: Box::new(n(99.)),
        },
    )];
    // 按每满八点付费一次，保留余数。排队期间后续攻击可继续攒点。
    effects.push(Effect::Repeat {
        count: Expr::Floor {
            value: Box::new(Expr::Divide {
                left: Box::new(var(CHARGE)),
                right: Box::new(n(8.)),
            }),
        },
        effects: vec![
            set(CHARGE, add(var(CHARGE), n(-8.))),
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(JADE_FOLLOW_UP.into()),
                target: Target::SelfUnit,
            },
        ],
    });
    when(compare(count, Comparison::Greater, 0.), effects)
}

pub(crate) struct JadeBack {
    pub(crate) variables: BTreeMap<String, f64>,
    pub(crate) modifiers: BTreeMap<String, ModifierDefinition>,
    pub(crate) actions: [Action; 3],
    pub(crate) triggers: Vec<Trigger>,
}

// dfdfe3337 ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Jade_00_ComplexSkillAI.json
// 168–229。首段缺省 xmin 暂取 0，按端点线性插值。未覆盖的区间不推断分数。
fn collector_score(input: JadeTargetScore) -> Option<f64> {
    let weight = input.max_skill_tag_weight;
    if !(0.0..=6.0).contains(&weight) {
        return None;
    }
    let factor = match input.damage_carry {
        0.0..=0.5 => 0.01,
        1.0..=2.0 => 1.0,
        _ => return None,
    };
    Some((10.0 + weight * 590.0 / 6.0) * factor)
}

pub(crate) fn back(
    owner: &str,
    stars: u8,
    collector: Option<usize>,
    energy: f64,
    eid: u8,
    scores: &BTreeMap<String, JadeTargetScore>,
) -> Result<JadeBack, String> {
    let r = Rates::at(stars)?;
    let mut variables = BTreeMap::from([
        (CHARGE.into(), 0.),
        (ENHANCED.into(), 0.),
        (PAWN.into(), 0.),
        (IN_FOLLOW.into(), 0.),
    ]);
    for (id, &input) in scores {
        let score = collector_score(input)
            .ok_or_else(|| format!("unsupported Jade AI inputs for {id:?}: {input:?}"))?;
        variables.insert(target_score_key(id), score);
    }
    let mut modifiers = BTreeMap::new();
    let mut register = |name: &str, definition| {
        let id = format!("cw/jade/{owner}/{name}");
        modifiers.insert(id.clone(), definition);
        id
    };
    // 行动速度随基本区速度动态变化。额外区转化是否也受倍率影响待实测。
    let speed = register(
        "speed",
        status(vec![PropertyChange {
            property: Property::Conversion {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            value: Expr::Multiply {
                left: Box::new(Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Basic,
                }),
                right: Box::new(n(r.speed - 1.)),
            },
        }]),
    );
    // 前台契约本身就是监听依据。持有者死亡时在 Death 回调前到期，复活不恢复旧契约。
    let collector_status = ModifierDefinition {
        lifetime: Some(Lifetime {
            event: BattleEvent::Death,
            unit: TickUnit::Owner,
            ticks: 1,
        }),
        ..status(vec![
            bonus(Property::Bonus(Attribute::Speed), r.collector_speed),
            bonus(Property::CritDamage, r.collector_crit),
        ])
    };
    let contract = register("collector", collector_status.clone());
    // Stats 提供入场攻击力。暂以此为百分比加攻基数，待账号白值接入后核对。
    let pawn = register(
        "pawn",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 99,
            ..status(vec![
                bonus(Property::CritDamage, r.pawn_crit),
                bonus(Property::AttackAddedRatio, r.pawn_attack),
            ])
        },
    );
    let mut opening = vec![apply(&speed, Target::SelfUnit)];
    let mut sign = vec![apply(&contract, Target::ContextTarget)];
    let boost =
        (eid >= 1).then(|| register("e1", status(vec![bonus(Property::DamageBonus, 0.32)])));
    let crit = (eid >= 2).then(|| {
        register(
            "e2",
            status(vec![bonus(Property::Bonus(Attribute::CritRate), 0.18)]),
        )
    });
    for rank in [3, 5] {
        if eid >= rank {
            let id = register(
                &format!("e{rank}"),
                status(vec![bonus(
                    Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                    0.03,
                )]),
            );
            opening.push(apply(&id, Target::AllAllies));
        }
    }
    let ignore = (eid >= 4).then(|| {
        register(
            "e4",
            ModifierDefinition {
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                ..status(vec![bonus(Property::Bonus(Attribute::DefenseIgnore), 0.12)])
            },
        )
    });
    // 1237–1320：仅其他收债人扣血，每次攻击先扣一次，再按存活命中名单附伤。
    let front_attack = when(
        has(&contract, Target::EventSource),
        vec![
            Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 0.02 },
                minimum_hp: 1.,
                target: Target::EventSource,
            },
            contract_damage(&r),
            charge(eid >= 1),
        ],
    );
    // 177–205：自身天赋追击既不充能也不触发一魂补偿。六魂的附伤独立判定。
    let outside_follow = compare(var(IN_FOLLOW), Comparison::Equal, 0.);
    let mut on_loss = vec![];
    let self_attack = if eid >= 6 {
        // 1543–1612：六魂同样读取固定速度、暴伤和附伤参数。单独标识本人的副本，
        // 避免前台阵亡后翡翠自身的状态阻止重新签约。
        let mut own = collector_status;
        own.properties.push(bonus(
            Property::ElementResistancePenetration(Element::Quantum),
            0.20,
        ));
        let id = register("e6", own);
        sign.push(apply(&id, Target::SelfUnit));
        on_loss.push(remove(&id, Target::SelfUnit));
        Effect::Conditional {
            condition: has(&id, Target::SelfUnit),
            then_effects: vec![
                contract_damage(&r),
                when(outside_follow.clone(), vec![charge(true)]),
            ],
            else_effects: vec![when(outside_follow, vec![charge(false)])],
        }
    } else {
        when(outside_follow, vec![charge(false)])
    };

    // 68–72、410–422、3421–3447：开战与每个回合开始检查前台契约。
    // 直接在监听中施加免费用的自动战技。指定人仅覆盖开战选人，重签重新选存活前台。
    let select = |area, order| Effect::WithTargets {
        selection: TargetSelection {
            area,
            order,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: sign.clone(),
    };
    // Add01_Common_RandomWeight01 的 0.001 权重暂只用于最高分并列时破同分。
    let order = if scores.is_empty() {
        TargetOrder::Formation
    } else {
        TargetOrder::HighestScore
    };
    let automatic = select(TargetArea::RosterRow(BattleRow::Front), order);
    if let Some(i) = collector {
        opening.push(select(TargetArea::Ally(i), TargetOrder::Formation));
    }
    let absent = missing(&contract, Target::AllAllies);
    let mut retry = on_loss.clone();
    retry.push(automatic);
    let renew = when(absent.clone(), retry);
    opening.push(renew.clone());
    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };
    Ok(JadeBack {
        variables,
        modifiers,
        actions: [
            basic(&r),
            ultimate(&r, energy, ignore.as_deref()),
            follow_up(&r, &pawn, boost.as_deref(), crit.as_deref()),
        ],
        triggers: vec![
            trigger(BattleEvent::BattleStart, None, opening),
            trigger(BattleEvent::TurnStart, None, vec![renew]),
            // 1085–1094、1120–1148：前台死亡即解除六魂副本，施加者死亡解除前台契约。
            trigger(BattleEvent::Death, None, vec![when(absent, on_loss)]),
            trigger(
                BattleEvent::Death,
                Some(owner),
                vec![remove(&contract, Target::AllAllies)],
            ),
            trigger(BattleEvent::AttackCompleted, None, vec![front_attack]),
            trigger(BattleEvent::AttackCompleted, Some(owner), vec![self_attack]),
        ],
    })
}
