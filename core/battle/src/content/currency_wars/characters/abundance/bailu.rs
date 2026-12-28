//! 白露 S2 后台形态 121102，战斗事件 62511。
//!
//! 星级和星魂取自 4.8.0 `1d1c113d0` 的 GridFightRoleStar、GridFightBackBESkillConfig、
//! GridFightBackRoleRank 和 GridFightRankSkillModify。触发顺序与目标范围按
//! BattleEvent_GridFight_S2_Bailu_00_Ability 执行。

use crate::{
    content::characters::{
        abundance::bailu::{bounce, healing_base, rank_four, rescue},
        n,
    },
    content::prelude::*,
    expression::{Expression, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, EventSource, SelfUnit};

const SKILL: ActionKey = ActionKey::new("bailu.back.skill");
const INVIGORATION: ModifierKey = ModifierKey::new("bailu.back.invigoration");
const COOLDOWN: ModifierKey = ModifierKey::new("bailu.back.energy_cooldown");
const HEALING: ModifierKey = ModifierKey::new("bailu.back.healing");

/// 登记同源覆盖的单层状态。生息和二魂常驻，一魂冷却由各目标独立计时。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
                lifetime,
            },
            None,
        )
        .map_err(|id| format!("conflicting Bailu modifier {id}"))
}

/// 施加一层来自后台白露的状态。
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 一魂在前台目标满血开回合时固定恢复 8 点能量。
///
/// 触发当回合的开始阶段结束时扣第一回合，随后两回合仍在冷却中。
fn rank_one(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    define(
        scene,
        COOLDOWN,
        vec![],
        Some(Lifetime {
            event: BattleEvent::NormalTurnStartEnd,
            unit: TickUnit::Owner,
            ticks: 3,
        }),
    )?;
    let health = |field| Expression::TargetHealth {
        target: EventSource,
        field,
    };
    let condition = Condition::All {
        conditions: vec![
            Condition::EventSourceInTeam,
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            },
            Condition::Compare {
                left: health(TargetHealthField::Hp),
                comparison: Comparison::Equal,
                right: health(TargetHealthField::MaxHp),
            },
            Condition::Not {
                condition: Box::new(Condition::HasModifier {
                    id: COOLDOWN.into(),
                    target: EventSource,
                }),
            },
        ],
    };
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::TurnStart,
        vec![Effect::Conditional {
            condition,
            then_effects: vec![
                Effect::Energy {
                    target: EventSource,
                    amount: 8.,
                },
                apply(COOLDOWN, EventSource),
            ],
            else_effects: vec![],
        }],
    ));
    Ok(())
}

/// 入场时先计入二魂治疗加成，再为当时的前台成员保存生息治疗快照。
/// 生息覆盖暂不可选的前台和已入场的忆灵，每次受击后治疗一次。
fn invigoration(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
) -> Result<(), String> {
    let mut opening = vec![];
    if b.eidolons >= 2 {
        define(
            scene,
            HEALING,
            vec![PropertyChange {
                property: Property::Bonus(Attribute::HealingBonus),
                value: n(0.15),
            }],
            None,
        )?;
        opening.push(apply(HEALING, SelfUnit));
    }
    let bonus = [0.12, 0.15, 0.18, 0.21][i];
    let heal = ([0.08, 0.12, 0.16, 0.2][i], [160., 240., 320., 400.][i]);
    define(
        scene,
        INVIGORATION,
        vec![
            PropertyChange {
                property: Property::MaxHpRatio,
                value: n(bonus),
            },
            PropertyChange {
                property: Property::DamageReduction,
                value: n(bonus),
            },
            PropertyChange {
                property: Property::HealingOnHit,
                value: healing_base(heal),
            },
        ],
        None,
    )?;
    opening.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RowIncludingUnselectable(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![apply(INVIGORATION, ContextTarget)],
    });
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    Ok(())
}

/// 后台唯一主动技能按生命比例选择首个治疗目标，再独立弹射两次。
/// 四魂按每段实际命中的目标叠加，重复命中同一人也逐段结算。
fn skill(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, i: usize) -> Result<Action, String> {
    scene.set_ally_target(SKILL.name(), None);
    let heal = ([0.16, 0.24, 0.32, 0.4][i], [320., 480., 640., 800.][i]);
    Ok(Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: bounce(heal, 0.15, rank_four(scene, b)?),
    })
}

/// 安装后台星级面板、自动战技、连击、生息和全队共用的复活次数。
/// 小队增伤按实际羁绊求交，同一队员命中多项羁绊时只追加一次。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    scene.set_panel_base(
        Some([100., 140., 180., 220.][i]),
        Some([125., 175., 225., 275.][i]),
        1.,
        0.,
    )?;
    scene.set_automatic();
    scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
    scene.set_value(
        CURRENCY_WARS_BASE_COMBO_RATE.into(),
        [0.15, 0.2, 0.3, 0.4][i],
    );
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        )
    });
    let action = skill(scene, b, i)?;
    scene.set_actions(vec![action]);
    scene.add_team_damage_bonus([0.15, 0.2, 0.25, 0.3][i]);
    scene.add_shared_trait_damage_bonus(team, [0.6, 0.8, 1., 1.2][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    if b.eidolons >= 1 {
        rank_one(scene)?;
    }
    invigoration(scene, b, i)?;
    let uses = [1, 1, 2, 2][i] + u32::from(b.eidolons >= 6);
    let heal = ([0.24, 0.36, 0.48, 0.6][i], [480., 720., 960., 1200.][i]);
    rescue(scene, uses, heal)
}
