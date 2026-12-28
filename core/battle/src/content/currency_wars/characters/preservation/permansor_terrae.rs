//! 4.8.0（1d1c113d0）S2 后台丹恒·腾荒，角色编号 141402。
//!
//! 星级参数取自 GridFightRoleStar 和 GridFightBackBESkillConfig 的
//! 1414020201–03、1414020401–03。星魂取自 GridFightBackRoleRank 的 14140201–06。
mod generated_ai;
use crate::{
    content::characters::{
        attack_hit,
        preservation::permansor_terrae::{
            BOND, DRAGON, DRAGON_SHIELD, EARTH, EARTH_ACTIVE, SHIELD_RATIO,
        },
    },
    content::currency_wars::twin_dragons,
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

const SKILL: ActionKey = ActionKey::new("twin_dragons.skill");
const SPIRIT: ActionKey = ActionKey::new("twin_dragons.spirit");
const DEPLOYED: VariableKey = VariableKey::new(0, "permansor_terrae.deployed");
const RANK_THREE: ModifierKey = ModifierKey::new("permansor_terrae.rank3");
const RANK_FIVE: ModifierKey = ModifierKey::new("permansor_terrae.rank5");
const HALO: ModifierKey = ModifierKey::new("permansor_terrae.vulnerability");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(value: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(ratio).into(),
    }
}
fn plus(value: Expr, flat: f64) -> Expr {
    Expr::Add {
        left: value.into(),
        right: n(flat).into(),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn allies(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}
fn front(effects: Vec<Effect>) -> Effect {
    allies(TargetArea::Row(BattleRow::Front), effects)
}
fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}
fn listener(
    owner: UnitId,
    event: BattleEvent,
    subject: Option<UnitId>,
    action: Option<ActionKey>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        subject: subject.map(Into::into),
        action: action.map(Into::into),
        ..Trigger::new(owner, event, effects)
    }
}
fn advance(fraction: f64) -> Effect {
    Effect::AdvanceAxes {
        fraction,
        target: SelfUnit,
        scope: AxisScope::Summons,
    }
}
fn deploy() -> Effect {
    Effect::DeploySingleUseSummon {
        action: SPIRIT.into(),
        immediate: false,
    }
}
fn has_bond(target: Target) -> Condition {
    Condition::HasModifier {
        id: BOND.into(),
        target,
    }
}

/// 按腾荒扣除转化部分的攻击力给同袍加攻，随来源面板变化重新求值。
fn companion_bond(ratio: f64, rank: u8) -> ModifierDefinition {
    let mut properties = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Attack,
            layer: Layer::Extra,
        },
        value: mul(Expr::attribute(Attribute::Attack), ratio),
    }];
    for (minimum, property, amount) in [
        (1, Property::Bonus(Attribute::ResistancePenetration), 0.18),
        (4, Property::DamageReduction, 0.2),
        (6, Property::Bonus(Attribute::DefenseIgnore), 0.12),
    ] {
        if rank >= minimum {
            properties.push(PropertyChange {
                property,
                value: n(amount),
            });
        }
    }
    status(properties)
}

fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
    }
}

fn blessed(key: VariableKey) -> Condition {
    Condition::Compare {
        left: key.read_or(0.),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

fn clear_earth() -> Effect {
    Effect::RemoveModifier {
        id: EARTH.into(),
        target: Target::ParticipantRoster,
        from_any_source: true,
    }
}

/// 按停云的输出评分组抽取一名前台角色，选中后撤销旧同袍状态并绑定新同袍。
/// 旧同袍即使暂离或倒下，回场后也不能与新同袍同时触发龙灵提前。
fn skill(shield: Effect, scored: bool, has_cyrene: bool) -> Action {
    // 仅在选到新同袍后更换绑定。昔涟在队时，先撤销旧祝福再同步给新同袍。
    let mut effects = vec![];
    if has_cyrene {
        effects.push(when(blessed(EARTH_ACTIVE), vec![clear_earth()]));
    }
    effects.extend([
        Effect::RevokeModifier { id: BOND.into() },
        Effect::AddModifier {
            id: BOND.into(),
            stacks: n(1.),
            target: ContextTarget,
        },
    ]);
    if has_cyrene {
        effects.push(when(
            blessed(EARTH_ACTIVE),
            vec![Effect::AddModifier {
                id: EARTH.into(),
                stacks: n(1.),
                target: ContextTarget,
            }],
        ));
    }
    // 已在轴上的龙灵再次部署会追加一次行动。换同袍时保留原进度。
    effects.push(when(
        Condition::Compare {
            left: DEPLOYED.read(),
            comparison: Comparison::Equal,
            right: n(0.),
        },
        vec![deploy(), DEPLOYED.set(n(1.))],
    ));
    action(
        SKILL,
        ActionKind::Skill,
        vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::RosterRow(BattleRow::Front),
                    order: if scored {
                        TargetOrder::WeightedScore
                    } else {
                        TargetOrder::Random
                    },
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects,
            },
            front(vec![shield]),
        ],
    )
}

/// 龙灵先驱散再加盾，随后发动一次四段追击。同袍的附伤沿用自己的属性和暴击。
fn spirit(
    front_elements: impl Iterator<Item = (UnitId, Element)>,
    shield: Effect,
    ratio: f64,
    input: &CharacterBuild,
    has_cyrene: bool,
) -> Action {
    let rank = input.eidolons;
    // SkillP01 的 StanceDamageDisplay 为 20，四段各占 25%。
    let segment = attack_hit(
        Element::Physical,
        AllEnemies,
        AttackType::Insert,
        n(ratio * 0.25),
        5.,
        input.break_damage,
    );
    let mut attack = vec![Effect::Repeat {
        count: n(4.),
        effects: segment,
    }];
    // BE_InsertAttack_Phase02 末段依次乘 Rank02 和 (1 + Rank06)。
    let extra = ratio
        * match rank {
            6.. => 4.,
            2.. => 2.,
            _ => 1.,
        };
    for (id, element) in front_elements {
        // BattleEventOwner 从 AllTeamMemberWithUnselectable 中查找同袍。
        attack.push(allies(
            TargetArea::AllyIncludingUnselectable(id),
            vec![when(
                has_bond(ContextTarget),
                vec![Effect::AdditionalDamage {
                    from_context: true,
                    scale: Scale::Attack,
                    ratio: n(extra),
                    flat: n(0.),
                    element: DamageElement::Fixed { element },
                    attack_type: AttackType::Pursued,
                    can_crit: true,
                    target: AllEnemies,
                    counts_as_hit: false,
                }],
            )],
        ));
        if !has_cyrene {
            continue;
        }
        // 1141525。由同袍出伤，四段攻击结束后读取当下剩余的所有护盾。
        attack.push(when(
            blessed(DRAGON),
            vec![allies(
                TargetArea::AllyIncludingUnselectable(id),
                vec![when(
                    has_bond(ContextTarget),
                    vec![Effect::AdditionalDamage {
                        from_context: true,
                        scale: Scale::Attack,
                        ratio: n(0.),
                        flat: Expr::Multiply {
                            left: Expr::TargetHealth {
                                target: SelfUnit,
                                field: crate::expression::TargetHealthField::Shield,
                            }
                            .into(),
                            // 倍率写在各前台候选人身上，按附伤来源读取。
                            right: Expr::VariableOrDefault {
                                key: SHIELD_RATIO.into(),
                                default: 0.,
                            }
                            .into(),
                        },
                        element: DamageElement::Fixed { element },
                        attack_type: AttackType::Pursued,
                        can_crit: true,
                        target: AllEnemies,
                        counts_as_hit: false,
                    }],
                )],
            )],
        ));
    }
    let mut effects = vec![
        allies(
            TargetArea::RowIncludingUnselectable(BattleRow::Front),
            vec![Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target: ContextTarget,
            }],
        ),
        front(vec![shield]),
        Effect::AttackInstance { effects: attack },
    ];
    if has_cyrene {
        // 龙灵由丹恒执行，攻击结束后再扣除本人持有的祝福。
        effects.extend([
            when(
                blessed(DRAGON),
                vec![DRAGON.set(plus(DRAGON.read_or(0.), -1.))],
            ),
            when(blessed(DRAGON_SHIELD), vec![DRAGON_SHIELD.set(n(0.))]),
        ]);
    }
    effects.push(Effect::DismissSummon);
    action(SPIRIT, ActionKind::FollowUp, effects)
}

/// 安装后台战技与龙灵。双龙吟由运营提供绑定，饮月终结技监听独立按参战实例登记。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let duplicate = "duplicate Permansor Terrae spirit or bond";
    let star = usize::from(input.stars - 1);
    let rank = input.eidolons;
    let bond = companion_bond([0.15, 0.2, 0.3][star], rank);
    scene
        .register_modifier(BOND.name(), bond, None)
        .map_err(|_| duplicate)?;
    let healing = team
        .input
        .imbibitor_lunae
        .contains(&ImbibitorLunaePath::Healing);
    let front_base = [100., 160., 220.][star];
    let back_base = [200., 320., 2000.][star];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 0.5, 0.)
        .map_err(|_| "missing Permansor Terrae panel")?;
    if healing {
        // 输入速度已含星级。治疗与星级加速相加，再乘后台倍率。
        let multiplier = [1.6, 2., 2.4][star];
        let inferred = scene.unit().stats.speed / (1. + [0.45, 0.6, 3.][star]) / multiplier;
        let base = scene.ensure_base_speed(inferred);
        scene.add_speed(base * [0.5, 0.8, 2.][star] * multiplier);
    }
    // 附伤使用同袍面板，补齐各前台对应的属性与各波敌人的抗性。
    let front_elements = scene.prepare_front_elements(&team.elements, Element::Imaginary);
    for element in Element::ALL {
        scene.prepare_element_with_resistance(element);
    }
    let bonus = if healing {
        [1600., 2400., 6000.][star]
    } else {
        0.
    };
    let skill_ratio = [0.44, 0.66, 0.88][star];
    let skill_flat = [600., 900., 1200.][star];
    let strength = [0.8, 1., 1.2][star];
    let total = |stat| Expr::Attribute {
        stat,
        read: Read::Total,
    };
    let amount = |ratio, flat| mul(plus(mul(total(Attribute::Attack), ratio), flat), strength);
    // StackShield.MaxStack 读取战技基础固定值。治疗赋能只加在每次施加量上。
    let cap = Expr::Multiply {
        left: mul(amount(skill_ratio, skill_flat), 3.).into(),
        right: plus(total(Attribute::ShieldBonus), 1.).into(),
    };
    let shield = |amount| Effect::LayeredShield {
        key: 141402,
        mode: ShieldMode::Stack,
        amount,
        max_total: cap.clone(),
        duration_turns: 3,
        target: ContextTarget,
    };
    // BE_AddShield 在二魂乘区之后加治疗赋能的固定值。
    let factor = if rank >= 2 { 2. } else { 1. };
    let spirit_amount = amount(
        [0.21, 0.315, 0.42][star] * factor,
        [300., 450., 600.][star] * factor + bonus,
    );
    // 昔涟在队时登记祝福槽，并为战技和龙灵装入对应效果。祝福强化龙灵的下一次出手。
    let has_cyrene = team
        .base_ids()
        .values()
        .any(|&id| id == crate::content::characters::remembrance::cyrene::BASE_ID);
    let spirit_shield = if has_cyrene {
        for key in [EARTH_ACTIVE, DRAGON, DRAGON_SHIELD] {
            scene.set_variable(key, 0.)?;
        }
        shield(Expr::Multiply {
            left: spirit_amount.into(),
            right: plus(mul(DRAGON_SHIELD.read_or(0.), 0.5), 1.).into(),
        })
    } else {
        shield(spirit_amount)
    };
    // 同一次抽选使用同一来源。缺少任何前台的赛季覆盖值时沿用均匀抽选。
    let front_ids = front_elements.iter().map(|&(i, _)| scene.allies()[i].id);
    let supplied = front_ids
        .clone()
        .any(|id| team.input.scores.contains_key(&id));
    let weights = front_ids
        .map(|id| {
            let weight = if supplied {
                let score = team.input.scores.get(&id).copied().unwrap_or_default();
                generated_ai::weight(score.damage_carry, score.damage_need_attack)
            } else {
                generated_ai::weight(team.damage_carry.get(&id).copied().flatten()?, None)
            };
            Some((id, weight))
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    let companions = front_elements
        .into_iter()
        .map(|(index, element)| (scene.allies()[index].id, element));
    let spirit_action = spirit(
        companions,
        spirit_shield,
        [1., 2., 4.][star],
        input,
        has_cyrene,
    );
    scene.add_action(skill(
        shield(amount(skill_ratio, skill_flat + bonus)),
        !weights.is_empty(),
        has_cyrene,
    ));
    scene.set_automatic();
    scene
        .add_summon(TraditionalSummon {
            id: SPIRIT.into(),
            owner: scene.owner(),
            speed: [220., 280., 340.][star],
            action: spirit_action,
        })
        .map_err(|_| duplicate)?;
    // Base_Tingyun_CompareDPT 的标签默认值为 0.1，DamageCarry 指数为 2。
    for (id, weight) in weights {
        if !weight.is_finite() {
            return Err("invalid comrade weight".into());
        }
        scene.set_target_score(id, weight);
    }

    scene.set_variable(DEPLOYED, 0.)?;
    if team
        .input
        .twin_dragons
        .as_ref()
        .is_some_and(|pair| pair.companion == scene.owner())
    {
        scene
            .set_variable(twin_dragons::CHARGE, twin_dragons::INITIAL_CHARGE)
            .map_err(|_| "conflicting twin dragons charge")?;
    }
    // 龙灵由腾荒执行，行动结束事件以主人为主体，动作名区分龙灵与本人。
    scene.add_trigger(listener(
        scene.owner(),
        BattleEvent::ActionEnd,
        Some(scene.owner()),
        Some(SPIRIT),
        vec![deploy()],
    ));
    scene.add_trigger(listener(
        scene.owner(),
        BattleEvent::AttackStart,
        None,
        None,
        vec![when(has_bond(Target::EventSource), vec![advance(0.15)])],
    ));

    // PassiveSkill01 按参战饮月的实例监听，本体和 S2 均生效，与双龙吟无关。
    for (&subject, &base_id) in team.base_ids() {
        if base_id != 1213 || rank == 0 {
            continue;
        }
        let ultimate = Some(crate::content::characters::destruction::imbibitor_lunae::ULTIMATE);
        scene.add_trigger(listener(
            scene.owner(),
            BattleEvent::BeforeSkillUse,
            Some(subject),
            ultimate,
            vec![Effect::SkillPoints { amount: n(1.) }],
        ));
        if rank >= 2 {
            scene.add_trigger(listener(
                scene.owner(),
                BattleEvent::ActionEnd,
                Some(subject),
                ultimate,
                vec![advance(1.)],
            ));
        }
    }
    install_ranks(scene, rank)
}

/// 三、五魂分别提供全队增幅。六魂随存活同袍刷新，覆盖暂时不可选的敌人。
fn install_ranks(scene: &mut CharacterSetup<'_>, rank: u8) -> Result<(), String> {
    let conflict = |id: &str| format!("conflicting Permansor Terrae modifier {id}");
    for (level, id) in [(3, RANK_THREE), (5, RANK_FIVE)] {
        if rank >= level {
            scene
                .register_modifier(
                    id.name(),
                    status(vec![PropertyChange {
                        property: Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                        value: n(0.03),
                    }]),
                    None,
                )
                .map_err(conflict)?;
            scene.add_opening(
                priority::EnterBattle::CharacterBuff,
                vec![Effect::AddModifier {
                    id: id.into(),
                    stacks: n(1.),
                    target: Target::TeamAuraRecipients,
                }],
            );
        }
    }
    if rank < 6 {
        return Ok(());
    }
    scene
        .register_modifier(
            HALO.name(),
            status(vec![PropertyChange {
                property: Property::Vulnerability,
                value: n(0.2),
            }]),
            None,
        )
        .map_err(conflict)?;
    // 同袍更换、退场和新敌人入场时重新检查六魂光环。
    let refresh = || {
        vec![
            Effect::RemoveModifier {
                id: HALO.into(),
                target: Target::EnemyAuraRecipients,
                from_any_source: false,
            },
            allies(
                TargetArea::RosterRowIncludingUnselectable(BattleRow::Front),
                vec![when(
                    has_bond(ContextTarget),
                    vec![Effect::AddModifier {
                        id: HALO.into(),
                        stacks: n(1.),
                        target: Target::EnemyAuraRecipients,
                    }],
                )],
            ),
        ]
    };
    scene.add_trigger(listener(
        scene.owner(),
        BattleEvent::ActionEnd,
        Some(scene.owner()),
        Some(SKILL),
        refresh(),
    ));
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::Death,
        BattleEvent::Revive,
    ] {
        scene.add_trigger(listener(scene.owner(), event, None, None, refresh()));
    }
    Ok(())
}
