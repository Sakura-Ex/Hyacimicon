//! 位面饰品的实时属性变化。账号已经提供各套装无条件的常驻属性。

use super::{
    add_buff, direct_properties, number, on_owner, opening, opening_if, personal_buff,
    require_base, share_with_memosprite, when, RelicLoadout, RelicTeammate,
};
use crate::{
    expression::Expression,
    mechanics::attributes::{Attribute, Layer, Read},
    model::{
        priority::EnterBattle, BattleEvent, Comparison, Condition, Effect, Scenario, Target,
        Trigger, UnitId,
    },
    modifiers::{Lifetime, Property, PropertyChange, TickUnit},
};

fn threshold(stat: Attribute, minimum: f64, bonus: f64) -> Expression {
    threshold_value(
        Expression::Attribute {
            stat,
            read: Read::Total,
        },
        minimum,
        bonus,
    )
}

/// 先把属性限制在零到正门槛之间，再除以门槛并向下取整，得到 0 或 1。
/// 门槛小于 1 时先除后截断会让很大的有限值溢出。
/// 运行时按当前总值求值，变速或状态移除后无需另行维护开关。
fn threshold_value(value: Expression, minimum: f64, bonus: f64) -> Expression {
    let bounded = Expression::Minimum {
        left: Box::new(number(minimum)),
        right: Box::new(Expression::Maximum {
            left: Box::new(number(0.0)),
            right: Box::new(value),
        }),
    };
    let ratio = Expression::Divide {
        left: Box::new(bounded),
        right: Box::new(number(minimum)),
    };
    Expression::Multiply {
        left: Box::new(Expression::Floor {
            value: Box::new(ratio),
        }),
        right: Box::new(number(bonus)),
    }
}

/// 两档速度加成只取当前生效的较高一档。每个元组依次为速度门槛和加成。
fn speed_tiers(low: (f64, f64), high: (f64, f64)) -> Expression {
    Expression::Maximum {
        left: Box::new(threshold(Attribute::Speed, low.0, low.1)),
        right: Box::new(threshold(Attribute::Speed, high.0, high.1)),
    }
}

fn live(target: Attribute, value: Expression) -> PropertyChange {
    PropertyChange {
        property: Property::Conversion {
            target,
            layer: Layer::Basic,
        },
        value,
    }
}

/// 外圈写入前已核对过名称的内圈状态。
pub(super) struct PlanarBuffs {
    pan_cosmic: Option<String>,
    fleet: Vec<FleetTarget>,
    differentiator: Option<String>,
    keel: Option<String>,
    sigonia: Option<String>,
    izumo: Option<String>,
    lushaka: Option<(String, UnitId, f64)>,
    bone: Option<String>,
    tree: Option<String>,
    livestream: Option<String>,
    star: Option<String>,
    institute: Option<String>,
}

impl RelicLoadout<'_> {
    pub(super) fn planar_buffs(
        &self,
        scene: &Scenario,
        wearer: usize,
        team: &[RelicTeammate<impl Eq>],
    ) -> Result<PlanarBuffs, String> {
        let owner = scene.allies[wearer].id;
        let personal = |set| {
            if self.counts.get(set) != Some(&2) {
                return Ok(None);
            }
            let id = format!("relics/{owner}/{set}");
            if scene.mechanics.modifier_id_in_use(&id) {
                return Err(format!("duplicate relic modifier {id}"));
            }
            Ok(Some(id))
        };
        let pan_cosmic = personal("303")?;
        if pan_cosmic.is_some() {
            require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
        }
        let mut lushaka = None;
        if let Some(id) = personal("317")? {
            if let Some(first) = first_character(scene).filter(|&first| first != owner) {
                let attack = require_base(scene.mechanics.base_attack.get(&first), "attack", first)
                    .map_err(|_| {
                        format!("missing or invalid base attack for first character {first}")
                    })?;
                lushaka = Some((id, first, attack));
            }
        }
        let mut izumo = personal("314")?;
        let mut star = personal("327")?;
        if izumo.is_some() || star.is_some() {
            // 出云和坠星都要求另一名参战角色，忆灵模板与仅上阵者不参加。
            let teammates = || {
                scene
                    .participants()
                    .filter(|(i, _)| *i != wearer)
                    .map(|(i, _)| &team[i])
            };
            let current = &team[wearer];
            if current.path.is_none() || !teammates().any(|other| other.path == current.path) {
                izumo = None;
            }
            if !current.astral_express || !teammates().any(|other| other.astral_express) {
                star = None;
            }
        }
        Ok(PlanarBuffs {
            fleet: if self.counts.get("302") == Some(&2) {
                fleet_targets(scene, owner)?
            } else {
                vec![]
            },
            pan_cosmic,
            differentiator: personal("305")?,
            keel: personal("310")?,
            sigonia: personal("313")?,
            izumo,
            lushaka,
            bone: personal("319")?,
            tree: personal("320")?,
            livestream: personal("324")?,
            star,
            institute: personal("328")?,
        })
    }

    pub(super) fn planar_triggers(
        &self,
        scene: &mut Scenario,
        owner: UnitId,
        buffs: PlanarBuffs,
    ) -> Result<(), String> {
        for target in buffs.fleet {
            install_fleet(scene, owner, target)?;
        }
        // 泛银河按基本区效果命中取快照。回合阶段只看穿戴者，技能前后监听所有施放者。
        if let Some(id) = buffs.pan_cosmic {
            let ratio = Expression::Minimum {
                left: Box::new(number(0.25)),
                right: Box::new(Expression::Multiply {
                    left: Box::new(Expression::Attribute {
                        stat: Attribute::EffectHit,
                        read: Read::Basic,
                    }),
                    right: Box::new(number(0.25)),
                }),
            };
            let buff = personal_buff(scene, id, Property::AttackAddedRatio, ratio, 1, None)?;
            opening(scene, owner, EnterBattle::CharacterBuff, vec![buff.clone()]);
            for event in [BattleEvent::TurnStart, BattleEvent::TurnEnd] {
                scene
                    .mechanics
                    .register_trigger(on_owner(owner, event, buff.clone()));
            }
            for event in [BattleEvent::BeforeSkillUse, BattleEvent::ActionEnd] {
                scene
                    .mechanics
                    .register_trigger(Trigger::new(owner, event, vec![buff.clone()]));
            }
        }
        // 星体差分机。首次攻击收尾才扣完这一次，非攻击动作不会消耗。
        if let Some(id) = buffs.differentiator {
            let buff = personal_buff(
                scene,
                id,
                Property::Bonus(Attribute::CritRate),
                number(0.60),
                1,
                Some(Lifetime {
                    event: BattleEvent::AttackCompleted,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
            )?;
            opening_if(scene, owner, Attribute::CritDamage, 1.20, buff);
        }
        if let Some(id) = buffs.keel {
            keel(scene, owner, id)?;
        }
        // 茨冈尼亚按敌人计数，队友击败的敌人也给穿戴者加层。
        if let Some(id) = buffs.sigonia {
            let stack = personal_buff(scene, id, Property::CritDamage, number(0.04), 10, None)?;
            scene.mechanics.register_trigger(Trigger::new(
                owner,
                BattleEvent::EnemyDefeated,
                vec![stack],
            ));
        }
        for (id, stat, amount) in [
            (buffs.izumo, Attribute::CritRate, 0.12),
            (buffs.star, Attribute::CritDamage, 0.32),
        ] {
            if let Some(id) = id {
                let buff =
                    personal_buff(scene, id, Property::Bonus(stat), number(amount), 1, None)?;
                opening(scene, owner, EnterBattle::CharacterBuff, vec![buff]);
            }
        }
        if let Some((id, first, attack)) = buffs.lushaka {
            let buff = add_buff(
                scene,
                id.clone(),
                vec![live(Attribute::Attack, while_alive(number(0.12 * attack)))],
                1,
                None,
                Target::ContextTarget,
            )?;
            grant_to_ally(scene, owner, first, buff);
            scene.mechanics.register_trigger(on_owner(
                owner,
                BattleEvent::Death,
                Effect::RevokeModifier { id },
            ));
        }
        // 谧宁拾骨地按穿戴者当前生命上限判定，忆灵的生命上限不参与。
        if let Some(id) = buffs.bone {
            let bonus = threshold_value(Expression::MaxHp, 5000.0, 0.28);
            share_with_memosprite(scene, owner, id, live(Attribute::CritDamage, bonus))?;
        }
        // 渊思寂虑的巨树
        if let Some(id) = buffs.tree {
            let bonus = speed_tiers((135.0, 0.12), (180.0, 0.20));
            share_with_memosprite(scene, owner, id, live(Attribute::HealingBonus, bonus))?;
        }
        if let Some(id) = buffs.livestream {
            livestream(scene, owner, id)?;
        }
        // 寰宇生研院只在角色开战增益阶段读取能量上限。系数保留套装表原值。
        if let Some(id) = buffs.institute {
            let limit = Expression::TargetMaxEnergy {
                target: Target::SelfUnit,
            };
            let eligible = Condition::Compare {
                left: limit.clone(),
                comparison: Comparison::Greater,
                right: number(200.0),
            };
            let excess = Expression::Subtract {
                left: Box::new(limit),
                right: Box::new(number(200.0)),
            };
            let bonus = Expression::Minimum {
                left: Box::new(number(0.32)),
                right: Box::new(Expression::Multiply {
                    left: Box::new(excess),
                    right: Box::new(number(0.001_999_999_9)),
                }),
            };
            let buff = personal_buff(scene, id, Property::DamageBonus, bonus, 1, None)?;
            opening(
                scene,
                owner,
                EnterBattle::CharacterBuff,
                vec![when(eligible, buff)],
            );
        }
        // 翁瓦克和神的瞬息欢愉只在首波开战时推进一次行动。
        for (set, stat, minimum) in [
            ("308", Attribute::Speed, 120.0),
            ("329", Attribute::Elation, 0.40),
        ] {
            if self.counts.get(set) == Some(&2) {
                opening_if(
                    scene,
                    owner,
                    stat,
                    minimum,
                    Effect::Advance {
                        fraction: 0.40,
                        target: Target::SelfUnit,
                    },
                );
            }
        }
        Ok(())
    }

    /// 触发门槛读取实时面板。攻击和防御的百分比只乘角色加光锥的白值。
    pub(super) fn planar_properties(
        &self,
        scene: &Scenario,
        owner: UnitId,
        properties: &mut Vec<PropertyChange>,
    ) -> Result<(), String> {
        // 太空封印站
        if self.counts.get("301") == Some(&2) {
            let attack = require_base(scene.mechanics.base_attack.get(&owner), "attack", owner)?;
            properties.push(live(
                Attribute::Attack,
                threshold(Attribute::Speed, 120.0, 0.12 * attack),
            ));
        }
        // 筑城者的贝洛伯格
        if self.counts.get("304") == Some(&2) {
            let defense = require_base(scene.mechanics.base_defense.get(&owner), "defense", owner)?;
            properties.push(live(
                Attribute::Defense,
                threshold(Attribute::EffectHit, 0.50, 0.15 * defense),
            ));
        }
        // 盗贼公国塔利亚
        if self.counts.get("307") == Some(&2) {
            properties.push(live(
                Attribute::BreakEffect,
                threshold(Attribute::Speed, 145.0, 0.20),
            ));
        }
        // 苍穹战线格拉默的两档共用一个增伤效果，达到高档时取较高值。
        if self.counts.get("311") == Some(&2) {
            properties.push(live(
                Attribute::DamageBonus,
                speed_tiers((135.0, 0.12), (160.0, 0.18)),
            ));
        }
        Ok(())
    }
}

/// 天国@直播间在每次自然回合开始时开放计数，只累计穿戴者本人的实付。
/// 首次回合开始前不计数，达到门槛后本回合不再刷新。
fn livestream(scene: &mut Scenario, owner: UnitId, id: String) -> Result<(), String> {
    use crate::model::EventValue;

    let buff = personal_buff(
        scene,
        id,
        Property::CritDamage,
        number(0.32),
        1,
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 3,
        }),
    )?;
    const SPENT: &str = "relics/324/spent";
    let spent = Expression::VariableOrDefault {
        key: SPENT.into(),
        default: 3.0,
    };
    let record = |value| Effect::SetDynamicValue {
        key: SPENT.into(),
        value,
        target: Target::SelfUnit,
    };
    let below_limit = Condition::Compare {
        left: spent.clone(),
        comparison: Comparison::Less,
        right: number(3.0),
    };
    let add_cost = record(Expression::Add {
        left: Box::new(spent.clone()),
        right: Box::new(Expression::Event {
            field: EventValue::ResourceAmount,
        }),
    });
    let reached = Condition::Compare {
        left: spent,
        comparison: Comparison::GreaterEqual,
        right: number(3.0),
    };
    // 状态回调可以先于普通的回合开始监听扣点。两处按能力编号共享一次清零，
    // 无论谁先到，都保留本回合已经计入的实付。
    let reset = Effect::Limited {
        scope: crate::model::LimitScope::NaturalTurn,
        key: 53241,
        max_uses: 1,
        effects: vec![record(number(0.0))],
    };
    scene.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::TurnStart,
        vec![reset.clone()],
    ));
    let count = Effect::Conditional {
        condition: below_limit,
        then_effects: vec![add_cost, when(reached, buff)],
        else_effects: vec![],
    };
    scene.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, BattleEvent::SkillPointsSpent, vec![reset, count])
    });
    Ok(())
}

/// 露莎卡只选阵列中的参战角色。前排优先，同排从左到右，未填格号时沿用阵容顺序。
fn first_character(scene: &Scenario) -> Option<UnitId> {
    use crate::model::{BattlePosition, BattleRow};

    scene
        .participants()
        .filter_map(|(i, unit)| {
            let row = scene.mechanics.line_row(i)?;
            let slot = match scene.mechanics.ally_positions.get(i) {
                Some(BattlePosition::Line { slot, .. }) => *slot,
                _ => i,
            };
            Some(((row == BattleRow::Back, slot), unit.id))
        })
        .min_by_key(|&(order, _)| order)
        .map(|(_, id)| id)
}

/// 折断的龙骨随穿戴者当前效果抵抗变化。每名穿戴者独立提供一份全队加成。
fn keel(scene: &mut Scenario, owner: UnitId, id: String) -> Result<(), String> {
    let change = live(
        Attribute::CritDamage,
        while_alive(threshold(Attribute::EffectRes, 0.30, 0.10)),
    );
    let buff = add_buff(
        scene,
        id.clone(),
        direct_properties(change),
        1,
        None,
        Target::TeamAuraRecipients,
    )?;
    opening(scene, owner, EnterBattle::CharacterBuff, vec![buff.clone()]);
    scene.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::MemospriteEnter,
        vec![Effect::AddModifier {
            id: id.clone(),
            stacks: number(1.0),
            target: Target::EventTarget,
        }],
    ));
    scene.mechanics.register_trigger(on_owner(
        owner,
        BattleEvent::Death,
        Effect::RevokeModifier { id },
    ));
    scene
        .mechanics
        .register_trigger(on_owner(owner, BattleEvent::Revive, buff));
    Ok(())
}

/// 按实际角色编号绑定开战受益人，施加者仍是穿戴者。
fn grant_to_ally(scene: &mut Scenario, owner: UnitId, ally: UnitId, buff: Effect) {
    use crate::model::{TargetArea, TargetSelection, TargetSide};
    let mut selection = TargetSelection::new(TargetSide::Friendly);
    selection.area = TargetArea::AllyIncludingUnselectable(ally);
    opening(
        scene,
        owner,
        EnterBattle::CharacterBuff,
        vec![Effect::WithTargets {
            selection,
            effects: vec![buff],
        }],
    );
}

/// 仙舟用穿戴者的实时速度和受益者的白值，装配时按受益者分别固定白值。
struct FleetTarget {
    id: String,
    unit: UnitId,
    attack: f64,
    sprite: bool,
}

fn fleet_targets(scene: &Scenario, owner: UnitId) -> Result<Vec<FleetTarget>, String> {
    use crate::model::BattlePosition;

    scene.validate_declared_order()?;
    let allies = scene
        .participants()
        .filter(|(i, _)| {
            !matches!(
                scene.mechanics.ally_positions.get(*i),
                Some(BattlePosition::Beyond)
            )
        })
        .map(|(_, unit)| (unit.id, scene.mechanics.base_attack.get(&unit.id), false));
    let sprites = scene
        .mechanics
        .memosprites
        .iter()
        .filter(|sprite| scene.is_participant(sprite.owner.index()))
        // 忆灵不在 base_attack 的合法编号中。与引擎的百分比攻击加成一样，取模板攻击。
        .map(|sprite| (sprite.unit.id, Some(&sprite.unit.stats.attack), true));
    allies
        .chain(sprites)
        .map(|(unit, base, sprite)| {
            let id = format!("relics/{owner}/302/{unit}");
            if scene.mechanics.modifier_id_in_use(&id) {
                return Err(format!("duplicate relic modifier {id}"));
            }
            let attack = require_base(base, "attack", unit).map_err(|_| {
                format!("missing or invalid base attack for fleet recipient {unit}")
            })?;
            Ok(FleetTarget {
                id,
                unit,
                attack,
                sprite,
            })
        })
        .collect()
}

/// 生命可小于 1。用 -floor(-min(HP, 1)) 区分零血和正生命，静默倒下和即时复活也随之生效。
fn while_alive(value: Expression) -> Expression {
    use crate::expression::TargetHealthField;
    let hp = Expression::TargetHealth {
        target: Target::SelfUnit,
        field: TargetHealthField::Hp,
    };
    let capped = Expression::Minimum {
        left: Box::new(hp),
        right: Box::new(number(1.0)),
    };
    let neg = |value| Expression::Negate {
        value: Box::new(value),
    };
    let alive = neg(Expression::Floor {
        value: Box::new(neg(capped)),
    });
    Expression::Multiply {
        left: Box::new(alive),
        right: Box::new(value),
    }
}

fn install_fleet(
    scene: &mut Scenario,
    owner: UnitId,
    recipient: FleetTarget,
) -> Result<(), String> {
    let bonus = threshold(Attribute::Speed, 120.0, 0.08 * recipient.attack);
    let change = live(Attribute::Attack, while_alive(bonus));
    let target = if recipient.sprite {
        Target::EventTarget
    } else {
        Target::ContextTarget
    };
    let buff = add_buff(
        scene,
        recipient.id,
        direct_properties(change),
        1,
        None,
        target,
    )?;
    if recipient.sprite {
        scene.mechanics.register_trigger(Trigger {
            subject: Some(recipient.unit.into()),
            ..Trigger::new(owner, BattleEvent::MemospriteEnter, vec![buff])
        });
    } else {
        grant_to_ally(scene, owner, recipient.unit, buff);
    }
    Ok(())
}
