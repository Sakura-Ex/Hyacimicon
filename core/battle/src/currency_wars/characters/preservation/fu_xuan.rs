//! 4.7 GridFightRoleStar 120802、GridFightBackBESkillConfig、GridFightBackRoleRank
//! 与 BattleEvent_GridFight_S2_FuXuan_00_Ability。
use crate::{
    characters::preservation::fu_xuan::{
        self as base, add, apply, compare, conflict, define, definition, health, listen, mul, n,
        prop, set, var, when, GUARD, MATRIX, POINTS,
    },
    currency_wars::height,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Property, PropertyChange},
};
use Target::{AllAllies, ContextTarget, EventTarget, SelfUnit};

const TEAM: &str = "fu_xuan.universal_prescience";
const REGEN: &str = "fu_xuan.guardian";
const BUFF: &str = "fu_xuan.huitian_bonus";
const RESCUE: &str = "fu_xuan.rescue";

fn front(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RosterRow(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

// 同一行动可使多人跌破阈值。实际插入时重选最低者，避免重复治疗已被相邻治疗救起的角色。
fn lowest(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RosterRow(BattleRow::Front),
            order: TargetOrder::LowestHpRatio,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![when(
            vec![
                compare(var(POINTS), Comparison::Greater, n(0.)),
                compare(
                    health(ContextTarget, TargetHealthField::Hp),
                    Comparison::Less,
                    mul(health(ContextTarget, TargetHealthField::MaxHp), 0.4),
                ),
            ],
            effects,
        )],
    }
}

fn rescue(scene: &mut CharacterSetup<'_>, i: usize) -> Result<Action, String> {
    define(
        scene,
        BUFF,
        vec![prop(Property::DamageBonus, [0.2, 0.4, 0.6][i])],
        2,
    )?;
    let request = lowest(vec![Effect::RequestUniqueFollowUp {
        action: RESCUE.into(),
        inherit_primary: false,
    }]);
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::FrontCharacterHpLost,
        BattleEvent::ActionEnd,
    ] {
        listen(scene, event, false, vec![request.clone()]);
    }

    let heal = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::ContextAllyBlast,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::DynamicHeal {
            amount: mul(
                health(ContextTarget, TargetHealthField::MaxHp),
                [0.4, 0.5, 0.65][i],
            ),
            target: ContextTarget,
        }],
    };
    let spend = vec![
        set(POINTS, add(var(POINTS), n(-1.))),
        heal,
        apply(BUFF, AllAllies),
    ];
    Ok(Action {
        id: RESCUE.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![lowest(spend)],
    })
}

fn opening(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
    shield: f64,
) -> Result<(), String> {
    let layers = height(scene.trait_status(), b)?;
    let weighted = scene
        .trait_status()
        .iter()
        .any(|t| t.id == Some(200802) && t.active_threshold > 0);
    let matrix = definition(
        vec![prop(Property::DamageReduction, [0.1, 0.15, 0.3][i])],
        0,
    );
    scene
        .register_team_damage_share(MATRIX, matrix, weighted.then_some(0.6))
        .map_err(conflict)?;
    let mut team = vec![
        PropertyChange {
            property: Property::MaxHpFlat,
            value: var("fu_xuan.hp_bonus"),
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
    listen(
        scene,
        BattleEvent::BattleStart,
        false,
        vec![
            set(POINTS, n(f64::from(b.stars))),
            set(
                "fu_xuan.hp_bonus",
                mul(Expr::MaxHp, [0.03, 0.06, 0.09][i] + 0.03 * layers),
            ),
            apply(TEAM, AllAllies),
            apply(REGEN, SelfUnit),
            front(line.clone()),
        ],
    );
    listen(
        scene,
        BattleEvent::Revive,
        false,
        vec![when(
            vec![Condition::EventTargetInTeam],
            vec![apply(TEAM, EventTarget), front(line)],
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
    let heal = front(vec![Effect::DynamicHeal {
        amount: add(
            mul(Expr::MaxHp, [0.04, 0.06, 0.08][i]),
            n([120., 180., 240.][i]),
        ),
        target: ContextTarget,
    }]);
    scene.set_actions(vec![
        base::ultimate(input, [1.2, 1.5, 2.16][i], [4., 4., 5.][i], 0., vec![heal]),
        insert,
    ]);
    Ok(())
}
