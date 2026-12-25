//! 小伊卡（11409）共用行为，依据 4.8.0 的 AvatarServantSkillConfig 与 Servant_HyacineServant_00_Ability。
use super::*;

const DAMAGE: ModifierKey = ModifierKey::new("hyacine.damage");
const LOST: ModifierKey = ModifierKey::new("hyacine.lost");

const CYRENE_SKY: VariableKey = VariableKey::new(1, "cyrene.sky");
const CYRENE_RATIO: VariableKey = VariableKey::new(2, "cyrene.sky_ratio");

/// 由本体或 S2 后台提供的小伊卡补疗范围、生命消耗和增伤规则。
pub(crate) struct IcaTalent {
    /// 限定失血标记与补疗的阵位，缺省时覆盖全队。
    pub recovery_row: Option<BattleRow>,
    /// 目标生命不高于一半时的额外治疗加成。
    pub healing_below_half: Option<f64>,
    /// 额外群疗和行动后的追加攻击共用同一触发条件。
    pub extra_condition: Option<Condition>,
    /// 每次补疗取风堇生命上限的比例。
    pub heal_ratio: f64,
    /// 每次补疗的固定生命值。
    pub heal_flat: f64,
    /// 每次补疗检查消耗小伊卡生命上限的比例。
    pub cost: f64,
    /// 每层提供的增伤比例。
    pub damage_bonus: f64,
    /// 增伤的最大层数。
    pub stacks: u32,
    /// 增伤持续的小伊卡行动次数。
    pub ticks: u32,
}

impl IcaTalent {
    /// 本体在雨过天晴期间触发，后台常驻。
    fn extra(&self, effect: Effect) -> Effect {
        match &self.extra_condition {
            Some(condition) => when(condition.clone(), vec![effect]),
            None => effect,
        }
    }
}

/// 读取风堇的累计治疗量，首次治疗前按零计算。
fn recorded() -> Expr {
    Expr::VariableOrDefault {
        key: HEALING.into(),
        default: 0.,
    }
}

/// 将治疗记录写回风堇，表达式在接收者身上求值。
fn record(target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: HEALING.into(),
        value,
    }
}

/// 按出手前的累计治疗量群攻，随后扣除记录并为风堇回能。
pub(crate) fn ica_skill(input: &CharacterBuild, ratio: f64) -> Action {
    let clear = if input.eidolons >= 6 { 0.12 } else { 0.5 };
    let total = Expr::TargetVariable {
        target: MemospriteOwner,
        key: HEALING.into(),
        default: 0.,
    };

    let mut effects = hit(input, AllEnemies, 0., mul(total, ratio));

    effects.push(record(MemospriteOwner, mul(recorded(), 1. - clear)));

    effects.push(Effect::RegenerateEnergy {
        amount: n(5.),
        target: MemospriteOwner,
    });

    Action {
        id: ICA_SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 登记位于前台的小伊卡，动态继承主人属性，仅通过连携获得行动。
pub(crate) fn install_ica(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    action: Action,
    talent: IcaTalent,
) -> Result<(), String> {
    let owner = scene.owner();
    if scene.memosprite_conflict(&format!("{owner}/ica")) {
        return Err(format!("conflicting Ica configuration for {owner}"));
    }
    scene
        .element_profile(owner)
        .ok_or("missing Hyacine element")?;
    let mut stats = scene.unit().stats.clone();

    stats.speed = 0.;
    stats.max_hp = 0.;
    stats.taunt = 125.;
    stats.attack = 0.;
    stats.defense = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.damage_bonus = 0.;
    stats.healing_bonus = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;

    let rules = [
        InheritedStat::MaxHp,
        InheritedStat::Attack,
        InheritedStat::Defense,
        InheritedStat::CritRate,
        InheritedStat::CritDamage,
        InheritedStat::DamageBonus,
        InheritedStat::HealingBonus,
        InheritedStat::DefenseIgnore,
        InheritedStat::ResistancePenetration,
        InheritedStat::BreakEffect,
    ]
    .into_iter()
    .map(|stat| MemospriteInheritance {
        stat,
        mode: InheritanceMode::Dynamic,
        ratio: if stat == InheritedStat::MaxHp {
            0.5
        } else {
            1.
        },
    })
    .collect();

    let position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: scene.next_memosprite_slot(),
    };
    // 小伊卡始终占前台格，装配时按忆灵站位复制面板。
    let triggers = common(scene, input, talent)?;
    let mut sprite =
        scene.register_memosprite("ica", stats, vec![action], position, rules, triggers)?;
    sprite.set_automatic();
    sprite.set_extra_turn_priority(ICA_SKILL.name(), InsertActionPriority::Chain);
    sprite.extra_turns_only();
    Ok(())
}

/// 按本体天赋和忆灵天赋的实际等级分别计算增伤与补疗。
pub(super) fn talent(input: &CharacterBuild) -> IcaTalent {
    let e5 = u8::from(input.eidolons >= 5);
    let level = f64::from(4 + input.levels.memosprite_talent + e5);
    let index = usize::from(input.levels.talent + 2 * e5 - 1);

    IcaTalent {
        recovery_row: None,
        healing_below_half: input.traces.b1.then_some(0.25),
        extra_condition: Some(has(SUNNY, MemospriteOwner)),
        heal_ratio: 0.002 * level,
        heal_flat: 2. * level,
        cost: 0.04,
        damage_bonus: [
            0.4, 0.44, 0.48, 0.52, 0.56, 0.6, 0.65, 0.7, 0.75, 0.8, 0.84, 0.88,
        ][index],
        ticks: 2,
        stacks: 3,
    }
}

/// 一次检查支付一次生命，先治疗失血目标，再按形态结算额外群疗。
fn recovery(rule: &IcaTalent) -> Effect {
    let heal = |target| Effect::DynamicHeal {
        target,
        amount: add(
            mul(
                Expr::TargetHealth {
                    target: MemospriteOwner,
                    field: TargetHealthField::MaxHp,
                },
                rule.heal_ratio,
            ),
            n(rule.heal_flat),
        ),
    };

    // 标记写入时和恢复时检查相同的阵位范围。
    let marked = vec![when(
        has(LOST, ContextTarget),
        vec![remove(LOST, ContextTarget), heal(ContextTarget)],
    )];
    let (targeted, extra) = match rule.recovery_row {
        Some(row) => {
            let group = |effects| Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Row(row),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects,
            };
            (group(marked), group(vec![heal(ContextTarget)]))
        }
        None => (each(marked), heal(AllAllies)),
    };

    when(
        has(LOST, AllAllies),
        vec![
            Effect::ConsumeHp {
                cost: HpCost::Max { ratio: rule.cost },
                minimum_hp: 1.,
                target: SelfUnit,
            },
            targeted,
            rule.extra(extra),
        ],
    )
}

/// 安装小伊卡的免疫、失血标记、治疗记录、增伤和连携监听。
fn common(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    rule: IcaTalent,
) -> Result<Vec<Trigger>, String> {
    let owner = &input.owner;
    let id = format!("{owner}/ica");

    let mut properties = vec![change(Property::Immunity(StatusKind::Debuff), 1.)];

    if let Some(bonus) = rule.healing_below_half {
        properties.push(change(Property::HealingBonusBelowHalf, bonus));
    }

    status(scene, ICA, properties, 1, None)?;
    // 失血标记属于施加它的小伊卡实例，累计治疗另存于主人。
    // 群攻可能先使队友失血、再击杀小伊卡，此时尚未进入行动后补疗。
    // 在原实例退场时清除未消费的标记，避免重召后重复补疗。
    // TickUnit::Source 按实例索引匹配，覆盖死亡退场和主动收回。
    status(
        scene,
        LOST,
        vec![],
        1,
        Some(Lifetime {
            event: BattleEvent::MemospriteExit,
            unit: TickUnit::Source,
            ticks: 1,
        }),
    )?;

    status(
        scene,
        DAMAGE,
        vec![change(Property::DamageBonus, rule.damage_bonus)],
        rule.stacks,
        Some(Lifetime {
            event: BattleEvent::ActionEnd,
            unit: TickUnit::Owner,
            ticks: rule.ticks,
        }),
    )?;

    let mut triggers = Vec::new();
    let mut listen = |owner: &str, event, subject: Option<&str>, effects| {
        triggers.push(listener(owner, event, subject, effects));
    };
    listen(
        &id,
        BattleEvent::MemospriteEnter,
        Some(&id),
        vec![apply(ICA, SelfUnit)],
    );

    // 两个治疗来源共用主人记录，治疗量包含溢出。秘技可在首次召唤前写入。
    let sky = |key: VariableKey| Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    };
    let has_sky = || Condition::Compare {
        left: sky(CYRENE_SKY),
        comparison: Comparison::Greater,
        right: n(0.),
    };
    listen(
        owner,
        BattleEvent::ActionEnd,
        Some(owner),
        vec![when(
            Condition::All {
                conditions: vec![
                    has_sky(),
                    Condition::Any {
                        conditions: vec![
                            Condition::ActionKind {
                                kind: ActionKind::Skill,
                            },
                            Condition::ActionKind {
                                kind: ActionKind::Ultimate,
                            },
                        ],
                    },
                ],
            },
            vec![Effect::SetDynamicValue {
                key: CYRENE_SKY.into(),
                target: SelfUnit,
                value: add(sky(CYRENE_SKY), n(-1.)),
            }],
        )],
    );
    for source in [owner, &id] {
        let mut effects = vec![];
        if source == owner {
            effects.push(when(
                has_sky(),
                vec![record(
                    SelfUnit,
                    add(
                        recorded(),
                        Expr::Multiply {
                            left: Expr::Event {
                                field: EventValue::Healing,
                            }
                            .into(),
                            right: sky(CYRENE_RATIO).into(),
                        },
                    ),
                )],
            ));
        }
        effects.extend([
            record(
                SelfUnit,
                add(
                    recorded(),
                    Expr::Event {
                        field: EventValue::Healing,
                    },
                ),
            ),
            apply(DAMAGE, OwnedMemosprite),
        ]);
        listen(owner, BattleEvent::Heal, Some(source), effects);
    }

    // 小伊卡自身耗血不产生补疗标记。
    listen(
        &id,
        BattleEvent::AllyHpLost,
        None,
        vec![when(
            Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                }
                .into(),
            },
            vec![on_ally_loss(rule.recovery_row, apply(LOST, EventTarget))],
        )],
    );

    for event in [BattleEvent::TurnStart, BattleEvent::ActionEnd] {
        listen(&id, event, None, vec![recovery(&rule)]);
    }

    let request = Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: Some(ICA_SKILL.into()),
        target: SelfUnit,
    };

    listen(
        &id,
        BattleEvent::ActionEnd,
        Some(owner),
        vec![rule.extra(request)],
    );

    Ok(triggers)
}
