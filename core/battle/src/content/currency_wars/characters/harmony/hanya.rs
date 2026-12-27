//! 4.8.0 1d1c113d0，S2 BattleEvent_GridFight_S2_Hanya_00_Ability 与同名 Config。
//! 星级参数来自 GridFightBackBESkillConfig，六魂取 GridFightRankSkillModify。
use crate::{
    content::characters::harmony::hanya::{
        bonus, common, hit, mark, set, speed, speed_without_haste, status, trigger, Rules, BURDEN,
    },
    content::characters::n,
    content::characters::support::{grant as apply, when},
    content::prelude::*,
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::{Attribute, Layer},
    modifiers::{CurrencyWarsProperty, Property, PropertyChange},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

/// 连击率由玩法按共享键结算。终结技在前台接收者身上累加，基础值由寒鸦提供。
const COMBO: VariableKey = VariableKey::new(3, CURRENCY_WARS_COMBO_RATE);
const BASE_COMBO: VariableKey = VariableKey::new(4, CURRENCY_WARS_BASE_COMBO_RATE);
const SKILL: ActionKey = ActionKey::new("hanya.back.skill");
const ULT: ActionKey = ActionKey::new("hanya.back.ultimate");
const STAGE: ModifierKey = ModifierKey::new("hanya.back.stage");
const VULN: ModifierKey = ModifierKey::new("hanya.back.vulnerability");
const ATK: ModifierKey = ModifierKey::new("hanya.back.attack");
const SPEED: ModifierKey = ModifierKey::new("hanya.back.speed");
const OTHER: ModifierKey = ModifierKey::new("hanya.back.other_speed");
const TEAM: ModifierKey = ModifierKey::new("hanya.back.team");
const KILL: ModifierKey = ModifierKey::new("hanya.back.e1");

/// 主目标获得三次回点额度，火令对其他存活敌人逐个结算。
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

/// 指定前台累加连击率并获得完整加速，其他队友获得半额加速。
fn ultimate(i: usize, eidolons: u8) -> Action {
    let combo = Expr::Minimum {
        left: n(1.).into(),
        right: Expr::Add {
            left: Expr::VariableOrDefault {
                key: COMBO.into(),
                default: 0.,
            }
            .into(),
            right: n([0.3, 0.45, 0.6][i]).into(),
        }
        .into(),
    };
    let mut effects = vec![
        set(COMBO, AbilityTarget, combo),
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

/// 按 GridFightRoleStar 121502 的星级与后台星魂安装寒鸦。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let stage_speed = [1.6, 2., 2.4][i];
    let payout = team.level_base_attack * [3.2, 4., 5.76][i];
    if !payout.is_finite() || payout <= 0. {
        return Err("backline Hanya requires a positive finite level_base_attack".into());
    }
    let front_base = [100., 160., 220.][i];
    let back_base = [175., 280., 500.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 2., 0.)
        .map_err(|_| "missing Hanya panel")?;
    scene.set_automatic();
    // Add01_Hanya_BPSkill 无印时强度分乘 0.75。三档中最小的带印优势为 10 分，
    // 统一加 10 分保留相同排序，Base_GridFight_BE_DefaultAttack 的 1 分只打破平局。
    scene.set_enemy_score(
        SKILL,
        EnemyScore {
            unmarked_percent: None,
            compare_basic: None,
            strength: [40., 60., 100.],
            neighbors: [0.; 3],
            modifier: BURDEN.into(),
            ranges: vec![[1., 2., 10., 10.]],
            prefer_lowest_hp: true,
        },
    );
    scene.set_value(BASE_COMBO.into(), [0.15, 0.2, 0.3][i]);
    let damage_bonus = [0.3, 0.5, 0.8][i] + if input.eidolons >= 6 { 0.3 } else { 0. };
    // 入场面板已有星级倍率。二魂按速度白值另加，同时受星级和后台倍率影响。
    let haste_multiplier = [1.3, 1.43, 1.56][i] * stage_speed;
    common(
        scene,
        input,
        team,
        Rules {
            haste_multiplier,
            ultimate: ULT,
            kill_buff: KILL,
            damage_bonus,
            follow_damage: Some(payout),
        },
    )?;
    status(
        scene,
        VULN,
        vec![bonus(Property::Vulnerability, [0.3, 0.5, 0.8][i])],
        Some(2),
    )?;
    let duration = Some(2 + u32::from(input.eidolons >= 4));
    if input.eidolons >= 1 {
        status(scene, KILL, vec![], duration)?;
    }
    let ratio = [0.2, 0.28, 0.36][i];
    status(scene, SPEED, vec![speed(ratio)], duration)?;
    status(scene, OTHER, vec![speed(ratio / 2.)], duration)?;
    status(
        scene,
        ATK,
        vec![bonus(Property::AttackAddedRatio, [0.8, 1.2, 2.][i])],
        duration,
    )?;
    // StageAbility 的速度倍率参与终结技取值，速度转化区排除在外。
    let stage_base = speed_without_haste(scene, input, haste_multiplier);
    status(
        scene,
        STAGE,
        vec![PropertyChange {
            property: Property::Snapshot {
                target: Attribute::Speed,
                layer: Layer::Basic,
            },
            value: Expr::Multiply {
                left: stage_base.into(),
                right: n(stage_speed - 1.).into(),
            },
        }],
        None,
    )?;
    // 只有后台倍率依赖队友的速度加成。星魂增益仍按角色的开场顺序生效。
    scene.add_opening(priority::EnterBattle::Default, vec![apply(STAGE, SelfUnit)]);
    // GridFightBackRoleRank 12150203、12150205 的 AllMemberGeneralPropertyList。
    if input.eidolons >= 3 {
        let independent = Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus);
        let amount = if input.eidolons >= 5 { 0.06 } else { 0.03 };
        status(scene, TEAM, vec![bonus(independent, amount)], None)?;
        let team = vec![apply(TEAM, Target::AllAllies)];
        scene.add_opening(priority::EnterBattle::CharacterBuff, team.clone());
        scene.add_trigger(trigger(scene, BattleEvent::Revive, false, team));
    }
    // 后台倍率是入场快照。复活保留常驻状态，重新取值会把战技的二魂加速也固定下来。
    scene.add_speed_snapshot(trigger(
        scene,
        BattleEvent::Revive,
        true,
        vec![when(
            Condition::Not {
                condition: Condition::HasModifier {
                    id: STAGE.into(),
                    target: SelfUnit,
                }
                .into(),
            },
            vec![apply(STAGE, SelfUnit)],
        )],
    ));
    scene.add_trigger(trigger(
        scene,
        BattleEvent::HpLost,
        true,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    ));
    scene.set_actions(vec![skill(input, i), ultimate(i, input.eidolons)]);
    Ok(())
}
