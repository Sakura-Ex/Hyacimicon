//! 4.7 S2 BattleEvent_GridFight_S2_Hanya_00_Ability 与同名 Config。
//! 星级参数来自 GridFightBackBESkillConfig，六魂取 GridFightRankSkillModify。
use crate::{
    characters::harmony::hanya::{
        apply, bonus, common, hit, mark, n, set, speed, status, trigger, when, Rules,
    },
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, Property, PropertyChange},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};
const SKILL: &str = "hanya.back.skill";
const ULT: &str = "hanya.back.ultimate";
const STAGE: &str = "hanya.back.stage";
const VULN: &str = "hanya.back.vulnerability";
const ATK: &str = "hanya.back.attack";
const SPEED: &str = "hanya.back.speed";
const OTHER: &str = "hanya.back.other_speed";
const TEAM: &str = "hanya.back.team";
const KILL: &str = "hanya.back.e1";

fn skill(input: &CharacterBuild, i: usize) -> Action {
    // 主目标先受击，火令对其他敌人随机无放回排序。每个存活目标在自身伤害后才获得易伤。
    let mut effects = hit(input, AbilityTarget, [3.2, 4., 5.76][i], 20.);
    // S2 承负的 OnCreate 只重置本人的计数，换目标保留其他敌人的印。
    effects.extend(mark(AbilityTarget, 3.));
    effects.push(apply(VULN, AbilityTarget));
    let mut secondary = hit(input, ContextTarget, [2., 2.5, 3.6][i], 20.);
    secondary.push(apply(VULN, ContextTarget));
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![when(
            Condition::Compare {
                left: Expr::TargetContext {
                    field: TargetContextField::IsPrimary,
                },
                comparison: Comparison::Equal,
                right: n(0.),
            },
            secondary,
        )],
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: 30.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

fn ultimate(i: usize, eidolons: u8) -> Action {
    let combo = Expr::Minimum {
        left: n(1.).into(),
        right: Expr::Add {
            left: Expr::VariableOrDefault {
                key: CURRENCY_WARS_COMBO_RATE.into(),
                default: 0.,
            }
            .into(),
            right: n([0.3, 0.45, 0.6][i]).into(),
        }
        .into(),
    };
    let mut effects = vec![
        set(CURRENCY_WARS_COMBO_RATE, AbilityTarget, combo),
        Effect::RemoveModifier {
            id: SPEED.into(),
            from_any_source: false,
            target: Target::AllAllies,
        },
        apply(OTHER, Target::AllAllies),
        Effect::RemoveModifier {
            id: OTHER.into(),
            from_any_source: false,
            target: AbilityTarget,
        },
        apply(SPEED, AbilityTarget),
        apply(ATK, Target::AllAllies),
    ];
    // Rank01_Other 的目标排除了后台战斗事件，攻击增益仍覆盖后台。
    if eidolons >= 1 {
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Row(BattleRow::Front),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(KILL, ContextTarget)],
        });
    }
    Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        energy_cost: 140.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let stage_speed = [1.6, 2., 2.4][i];
    let payout = team.level_base_attack * [3.2, 4., 5.76][i];
    if !payout.is_finite() || payout <= 0. {
        return Err("backline Hanya requires a positive finite level_base_attack".into());
    }
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Hanya panel")?;
    panel.front.base = [100., 160., 220.][i];
    panel.back.base = [175., 280., 500.][i];
    panel.base_correction = 2.;
    panel.correction_per_eidolon = 0.;
    m.automatic_allies.insert(input.owner.clone());
    m.dynamic_values
        .entry(input.owner.clone())
        .or_default()
        .insert(CURRENCY_WARS_BASE_COMBO_RATE.into(), [0.15, 0.2, 0.3][i]);
    let damage_bonus = [0.3, 0.5, 0.8][i] + if input.eidolons >= 6 { 0.3 } else { 0. };
    common(
        m,
        input,
        team,
        Rules {
            // 入场面板已有星级倍率。二魂按速度白值另加，同时受星级和后台倍率影响。
            haste_multiplier: [1.3, 1.43, 1.56][i] * stage_speed,
            skill: SKILL,
            ultimate: ULT,
            kill_buff: KILL,
            damage_bonus,
            follow_damage: Some(payout),
        },
    )?;
    status(
        m,
        VULN,
        vec![bonus(Property::Vulnerability, [0.3, 0.5, 0.8][i])],
        Some(2),
    )?;
    let duration = Some(2 + u32::from(input.eidolons >= 4));
    if input.eidolons >= 1 {
        status(m, KILL, vec![], duration)?;
    }
    let ratio = [0.2, 0.28, 0.36][i];
    status(m, SPEED, vec![speed(ratio)], duration)?;
    status(m, OTHER, vec![speed(ratio / 2.)], duration)?;
    status(
        m,
        ATK,
        vec![bonus(Property::AttackAddedRatio, [0.8, 1.2, 2.][i])],
        duration,
    )?;
    // StageAbility 的速度倍率参与终结技取值，速度转化区排除在外。
    status(
        m,
        STAGE,
        vec![PropertyChange {
            property: Property::Snapshot {
                target: Attribute::Speed,
                layer: Layer::Basic,
            },
            value: Expr::Multiply {
                left: Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Basic,
                }
                .into(),
                right: n(stage_speed - 1.).into(),
            },
        }],
        None,
    )?;
    // GridFightBackRoleRank 12150203、12150205 的 AllMemberGeneralPropertyList。
    let mut opening = vec![apply(STAGE, SelfUnit)];
    if input.eidolons >= 3 {
        let independent = Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus);
        let amount = if input.eidolons >= 5 { 0.06 } else { 0.03 };
        status(m, TEAM, vec![bonus(independent, amount)], None)?;
        opening.push(apply(TEAM, Target::AllAllies));
        m.triggers.push(trigger(
            input,
            BattleEvent::Revive,
            false,
            vec![apply(TEAM, Target::AllAllies)],
        ));
    }
    m.triggers.extend([
        trigger(input, BattleEvent::BattleStart, false, opening),
        trigger(
            input,
            BattleEvent::Revive,
            true,
            vec![apply(STAGE, SelfUnit)],
        ),
        trigger(
            input,
            BattleEvent::HpLost,
            true,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        ),
    ]);
    scene.allies[index].actions = vec![skill(input, i), ultimate(i, input.eidolons)];
    Ok(())
}
