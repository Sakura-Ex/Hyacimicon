//! 货币战争 S2 万敌（140402）。4.8.0@1d1c113d0 的 GridFightRoleStar、
//! GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank 和
//! GridFightRankSkillModify。后台战斗事件 62536 以 Skill21 的第四参数修正速度。

use crate::{
    content::characters::{
        destruction::mydei::{self, Back, Rules},
        n,
        support::{change, grant, when},
    },
    content::prelude::*,
    expression::Expression as Expr,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, StackMode},
};
use Target::{ContextTarget, SelfUnit};

const POWER: ModifierKey = ModifierKey::new("mydei.power");
const HP: ModifierKey = ModifierKey::new("mydei.hp");
const TOTAL: VariableKey = VariableKey::new(6, "mydei.front_healing");

/// 未激活反击时固定前台一号位。激活后仅在前台反击成员中按装备数量、最终站位排序。
fn recipient(scene: &CharacterSetup<'_>, team: &Team) -> Option<usize> {
    const COUNTER: u32 = 200802;
    let active = scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(COUNTER) && t.active_threshold > 0);
    scene
        .participants()
        .filter_map(|(i, u)| {
            if scene.line_row(i) != Some(BattleRow::Front) {
                return None;
            }
            let slot = scene.line_slot(i)?;
            if !active {
                return (slot == 0).then_some((std::cmp::Reverse(0), slot, i));
            }
            if !team
                .input
                .member_traits
                .get(&u.id)
                .is_some_and(|traits| traits.contains(&COUNTER))
            {
                return None;
            }
            let count = team
                .equipment_counts
                .get(&u.id)
                .copied()
                .unwrap_or_default();
            Some((std::cmp::Reverse(count), slot, i))
        })
        .min()
        .map(|(_, _, i)| i)
}

/// 前台治疗量跨行动累计。按整档回复本人，保留未满两千的余数。
fn shared_heal(scene: &mut CharacterSetup<'_>, ratio: f64) -> Result<(), String> {
    scene.set_variable(TOTAL, 0.)?;
    let total = || Expr::Variable { key: TOTAL.into() };
    let write = |value| Effect::SetDynamicValue {
        key: TOTAL.into(),
        target: SelfUnit,
        value,
    };
    let steps = || Expr::Floor {
        value: Expr::Divide {
            left: total().into(),
            right: n(2000.).into(),
        }
        .into(),
    };
    let heal = Effect::DynamicHeal {
        target: SelfUnit,
        amount: Expr::Multiply {
            left: Expr::MaxHp.into(),
            right: Expr::Multiply {
                left: steps().into(),
                right: n(ratio).into(),
            }
            .into(),
        },
    };
    let consume = write(Expr::Subtract {
        left: total().into(),
        right: Expr::Multiply {
            left: steps().into(),
            right: n(2000.).into(),
        }
        .into(),
    });
    let effects = vec![
        write(Expr::Add {
            left: total().into(),
            right: Expr::Event {
                field: EventValue::Healing,
            }
            .into(),
        }),
        when(
            Condition::Compare {
                left: total(),
                comparison: Comparison::GreaterEqual,
                right: n(2000.),
            },
            vec![heal, consume],
        ),
    ];
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::Heal,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::EventTargetInTeam,
                    Condition::EventTargetOnRow {
                        row: BattleRow::Front,
                    },
                ],
            },
            effects,
        )],
    ));
    Ok(())
}

/// 前台 PC02 与本体第三行迹分别取开场快照。八千以上每满千点追加十五个百分点。
fn hit_bonus() -> Expr {
    let excess = Expr::Subtract {
        left: Expr::MaxHp.into(),
        right: n(8000.).into(),
    };
    let capped = Expr::Minimum {
        left: n(50000.).into(),
        right: Expr::Maximum {
            left: n(0.).into(),
            right: excess.into(),
        }
        .into(),
    };
    let steps = Expr::Floor {
        value: Expr::Divide {
            left: capped.into(),
            right: n(1000.).into(),
        }
        .into(),
    };
    Expr::Multiply {
        left: steps.into(),
        right: n(0.15).into(),
    }
}

/// 前后台的伤害增幅、弑神生命叠层相同，后台另有前台受益者和独立星魂组。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (power, damage, hp, speed, king) = match b.stars {
        1 => (125., 0.15, 0.15, 1.6, 2.),
        2 => (175., 0.30, 0.20, 2., 2.5),
        3 => (225., 0.45, 0.25, 2.4, 3.6),
        4 => (275., 0.60, 0.30, 2.8, 5.6),
        _ => return Err("Mydei requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some(power), Some(power), 1., 0.)?;
    for (id, property, value, cap) in [
        (
            POWER,
            Property::CurrencyWars(CurrencyWarsProperty::DamageBonus),
            damage,
            1,
        ),
        (HP, Property::MaxHpRatio, hp, 4),
    ] {
        scene
            .register_modifier(
                id.name(),
                ModifierDefinition {
                    properties: vec![change(property, value)],
                    stack_mode: StackMode::AddBySource,
                    max_stacks: cap,
                    lifetime: None,
                },
                None,
            )
            .map_err(|key| format!("conflicting Mydei modifier {key:?}"))?;
    }
    let mut opening = vec![grant(POWER, SelfUnit)];
    let mut rules = Rules {
        before_god: vec![grant(HP, SelfUnit)],
        ..Rules::default()
    };
    if scene.row() == BattleRow::Back {
        scene.set_automatic();
        scene.disable_energy();
        scene.scale_speed(speed);
        let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
        scene.add_team_multiplier(0.08 * f64::from(ranks), 0.);
        if let Some(i) = recipient(scene, team) {
            opening.push(Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AllyIncludingUnselectable(i),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![grant(POWER, ContextTarget)],
            });
        }
        let mut lock = Trigger::new(
            scene.owner(),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        );
        lock.subject = Some(scene.owner().to_owned());
        scene.add_trigger(lock);
        shared_heal(scene, if b.eidolons >= 2 { 0.012 } else { 0.01 })?;
        rules.back = Some(Back {
            king,
            god: king * 2.,
            recovery: if b.eidolons >= 4 { 0.9 } else { 0.7 },
            loss_rate: 3.,
            crit: 0.48,
        });
    } else {
        rules.hit_bonus = Some(hit_bonus());
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    mydei::install_with(scene, b, rules)
}
