//! 4.7 GridFightRoleStar 120802、GridFightBackBESkillConfig、GridFightBackRoleRank
//! 与 BattleEvent_GridFight_S2_FuXuan_00_Ability。
use crate::{
    characters::preservation::fu_xuan::{
        self as base, add, apply, compare, define, health, listen, mul, n, prop, set, var, when,
        GUARD, MATRIX, POINTS,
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

fn rescue(m: &mut Mechanics, b: &CharacterBuild, i: usize) -> Result<Action, String> {
    define(
        m,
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
        listen(m, b, event, false, vec![request.clone()]);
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

fn opening(m: &mut Mechanics, b: &CharacterBuild, i: usize, shield: f64) -> Result<(), String> {
    let layers = height(m, b)?;
    let weighted = m
        .trait_status
        .iter()
        .any(|t| t.id == Some(200802) && t.active_threshold > 0);
    m.team_damage_shares
        .insert(MATRIX.into(), weighted.then_some(0.6));
    define(
        m,
        MATRIX,
        vec![prop(Property::DamageReduction, [0.1, 0.15, 0.3][i])],
        0,
    )?;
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
    define(m, TEAM, team, 0)?;
    define(
        m,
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
        m,
        b,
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
        m,
        b,
        BattleEvent::Revive,
        false,
        vec![when(
            vec![Condition::EventTargetInTeam],
            vec![apply(TEAM, EventTarget), front(line)],
        )],
    );
    listen(
        m,
        b,
        BattleEvent::MemospriteEnter,
        false,
        vec![when(
            vec![Condition::EventTargetInTeam],
            vec![apply(TEAM, EventTarget)],
        )],
    );
    // MStageAbility_GridFight_S2_FuXuan_00_Basic.OnCreate 的 LockHP 下限为 0.1%。
    listen(
        m,
        b,
        BattleEvent::HpLost,
        true,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Fu Xuan panel")?;
    panel.front.base = [100., 140., 180.][i];
    panel.back.base = [150., 210., 270.][i];
    panel.base_correction = 1.;
    panel.correction_per_eidolon = 0.;
    if m.ally_row(index) == BattleRow::Front {
        return base::install(scene, index, input);
    }

    m.inactive_turns.insert(input.owner.clone());
    m.automatic_allies.insert(input.owner.clone());
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    for panel in &mut m.currency_wars {
        panel.independent_multiplier += 0.03 * f64::from(ranks);
    }
    base::passives(m, input, true)?;
    let insert = rescue(m, input, i)?;
    let unit = &mut scene.allies[index];
    let shield = [70., 80., 90.][i] * (1. + unit.stats.shield_bonus);
    opening(m, input, i, shield)?;
    let heal = front(vec![Effect::DynamicHeal {
        amount: add(
            mul(Expr::MaxHp, [0.04, 0.06, 0.08][i]),
            n([120., 180., 240.][i]),
        ),
        target: ContextTarget,
    }]);
    unit.actions = vec![
        base::ultimate(
            input,
            [1.2, 1.5, 2.16][i],
            [4., 4., 5.][i],
            true,
            vec![heal],
        ),
        insert,
    ];
    Ok(())
}
