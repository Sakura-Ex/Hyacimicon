//! 货币战争符玄（120802）。后台为前排队员布阵，并按生命比例锁定回天目标。
use crate::{
    content::characters::preservation::fu_xuan::{
        self as base, add, compare, conflict, define, definition, health, listen, mul, when, GUARD,
        HP, MATRIX, POINTS,
    },
    content::characters::{
        n,
        support::{change as prop, grant as apply},
    },
    content::currency_wars::height,
    content::prelude::*,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Property, PropertyChange},
};
use Target::{AllAllies, ContextTarget, EventTarget, SelfUnit};

const TEAM: ModifierKey = ModifierKey::new("fu_xuan.universal_prescience");
const REGEN: ModifierKey = ModifierKey::new("fu_xuan.guardian");
const BUFF: ModifierKey = ModifierKey::new("fu_xuan.huitian_bonus");
const RESCUE: ActionKey = ActionKey::new("fu_xuan.rescue");

fn front(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

/// 申请回天时固定生命比例最低的前台。出队时原目标仍低于 40% 才扣点并治疗其邻位。
fn rescue(scene: &mut CharacterSetup<'_>, i: usize) -> Result<Action, String> {
    define(
        scene,
        BUFF,
        vec![prop(Property::DamageBonus, [0.2, 0.4, 0.6][i])],
        2,
    )?;
    // CanRunOnUnselectableTarget 只延续这次已申请的回天。扫描时仍需目标可选。
    scene
        .set_insert_ability_priority(RESCUE.name(), InsertAbilityPriority::HealAlly)
        .keep_unselectable_target = true;
    scene.add_persistent_listener(
        compare(POINTS.read_or(0.), Comparison::Greater, n(0.)),
        PersistentResponse::Ordered {
            action: RESCUE.into(),
            kind: RequestKind::InsertEffects,
            side: TargetSide::Friendly,
            row: Some(BattleRow::Front),
            eligible: Box::new(compare(
                health(ContextTarget, TargetHealthField::Hp),
                Comparison::Less,
                mul(health(ContextTarget, TargetHealthField::MaxHp), 0.4),
            )),
            source: OrderedSource::Ranked {
                order: TargetOrder::LowestHpRatio,
                roster_only: true,
            },
        },
    );
    // 同一次行动内首次符合条件时保留患者。受控和无可选对象时由持续监听补查。
    listen(
        scene,
        BattleEvent::FrontCharacterHpLost,
        false,
        vec![rescue_request()],
    );
    let heal = |target| Effect::DynamicHeal {
        amount: mul(
            health(target, TargetHealthField::MaxHp),
            [0.4, 0.5, 0.65][i],
        ),
        target,
    };
    Ok(Action::insert_effects(
        RESCUE,
        vec![
            POINTS.set(add(POINTS.read_or(0.), n(-1.))),
            heal(Target::AbilityTarget),
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AbilitySplash,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![when(
                    vec![Condition::ContextTargetIsCharacter],
                    vec![heal(ContextTarget)],
                )],
            },
            apply(BUFF, AllAllies),
        ],
    ))
}

fn rescue_request() -> Effect {
    Effect::RequestOrdered {
        action: RESCUE.into(),
        target: None,
    }
}

fn opening(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
    shield: f64,
) -> Result<(), String> {
    let layers = height(scene.trait_status(), b)?;
    let mut team = vec![
        PropertyChange {
            property: Property::MaxHpFlat,
            value: HP.read_or(0.),
        },
        prop(Property::DamageBonus, [0.1, 0.2, 0.3][i] + 0.1 * layers),
        prop(Property::Bonus(Attribute::CritRate), 0.12),
    ];
    if b.eidolons >= 1 {
        team.push(prop(Property::CritDamage, 0.3));
    }
    define(scene, TEAM, team, 0)?;
    define(
        scene,
        REGEN,
        vec![prop(
            Property::Bonus(Attribute::EnergyRegenRate),
            (shield / 5.).floor() * 0.01,
        )],
        0,
    )?;
    let mut line = vec![apply(MATRIX, ContextTarget)];
    if b.eidolons >= 2 {
        line.push(apply(GUARD, ContextTarget));
    }
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![
            POINTS.set(n(f64::from(b.stars))),
            HP.set(mul(Expr::MaxHp, [0.03, 0.06, 0.09][i] + 0.03 * layers)),
            apply(TEAM, AllAllies),
            apply(REGEN, SelfUnit),
            front(TargetArea::RosterRow(BattleRow::Front), line.clone()),
        ],
    );
    listen(
        scene,
        BattleEvent::Revive,
        false,
        vec![when(
            vec![Condition::EventTargetInTeam],
            vec![
                apply(TEAM, EventTarget),
                front(TargetArea::RosterRow(BattleRow::Front), line),
            ],
        )],
    );
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        false,
        vec![when(
            vec![Condition::EventTargetInTeam],
            vec![apply(TEAM, EventTarget)],
        )],
    );
    // MStageAbility_GridFight_S2_FuXuan_00_Basic.OnCreate 的 LockHP 下限为 0.1%。
    listen(
        scene,
        BattleEvent::HpLost,
        true,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    Ok(())
}

/// 按站位选择本体或后台规则，后台按星级登记分摊和回天效果。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let front_base = [100., 140., 180.][i];
    let back_base = [150., 210., 270.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 1., 0.)
        .map_err(|_| "missing Fu Xuan panel")?;
    if scene.row() == BattleRow::Front {
        return base::install(scene, input);
    }

    scene.set_inactive_turns();
    scene.set_automatic();
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    let weighted = scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(200802) && t.active_threshold > 0);
    let matrix = definition(
        vec![prop(Property::DamageReduction, [0.1, 0.15, 0.3][i])],
        0,
    );
    scene
        .register_team_damage_share(MATRIX.name(), matrix, weighted.then_some(0.6))
        .map_err(conflict)?;
    let energy = if input.eidolons >= 4 { 11. } else { 6. };
    listen(
        scene,
        BattleEvent::UnitAttacked,
        false,
        vec![when(
            vec![
                Condition::EventTargetInTeam,
                Condition::EventTargetOnRow {
                    row: BattleRow::Front,
                },
                Condition::Not {
                    condition: Condition::EventTargetIsCharacter.into(),
                },
            ],
            vec![Effect::RegenerateEnergy {
                amount: n(energy),
                target: SelfUnit,
            }],
        )],
    );
    base::passives(
        scene,
        input,
        base::Protection {
            fraction: 1.,
            heal_first: true,
            attack_energy: 6.,
            include_self: true,
            loss_condition: Condition::EventTargetOnRow {
                row: BattleRow::Front,
            },
        },
    )?;
    let insert = rescue(scene, i)?;
    let shield = [70., 80., 90.][i] * (1. + scene.unit().stats.shield_bonus);
    opening(scene, input, i, shield)?;
    // 开场先取得回天次数并施加穷观阵，再按入场后的生命比例锁定患者。
    scene.add_wave_opening(priority::EnterBattle::CharacterBuff, vec![rescue_request()]);
    let heal = front(
        TargetArea::RowIncludingUnselectable(BattleRow::Front),
        vec![Effect::DynamicHeal {
            amount: add(
                mul(Expr::MaxHp, [0.04, 0.06, 0.08][i]),
                n([120., 180., 240.][i]),
            ),
            target: ContextTarget,
        }],
    );
    scene.auto_precheck(&[], &[], true);
    scene.set_actions(vec![
        base::ultimate(input, [1.2, 1.5, 2.16][i], [4., 4., 5.][i], 0., vec![heal]),
        insert,
    ]);
    Ok(())
}
