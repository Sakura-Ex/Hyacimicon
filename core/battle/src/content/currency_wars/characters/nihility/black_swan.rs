//! 第二赛季黑天鹅。前台沿用本体，后台用记忆计数触发追击。

use crate::{
    content::characters::{
        attack_hit, n,
        nihility::black_swan::{self as base, add, mul, register, stacks, Arcana, SKILL},
        support::*,
    },
    content::prelude::*,
    elements::Element::Wind,
    expression::Expression as Expr,
    modifiers::Property,
};
use Target::{AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const MEMORY: VariableKey = VariableKey::new(0, "black_swan.memory");
const FOLLOW: ActionKey = ActionKey::new("black_swan.recollection");
const AURA: ModifierKey = ModifierKey::new("black_swan.exposure");
const WINDOW: ModifierKey = ModifierKey::new("black_swan.memory_window");

/// 增加一点记忆，满五点时扣除本次消耗并申请追击。
fn gain() -> Vec<Effect> {
    vec![
        MEMORY.set(add(MEMORY.read(), n(1.))),
        when(
            Condition::Compare {
                left: MEMORY.read(),
                comparison: Comparison::GreaterEqual,
                right: n(5.),
            },
            vec![
                MEMORY.set(add(MEMORY.read(), n(-5.))),
                Effect::Request {
                    kind: RequestKind::FollowUp,
                    action: Some(FOLLOW.into()),
                    target: SelfUnit,
                },
            ],
        ),
    ]
}
fn close(target: Target) -> Effect {
    Effect::RemoveModifier {
        id: WINDOW.into(),
        target,
        from_any_source: false,
    }
}
/// 后台战技结束固定计数，敌人回合开始时仅对首笔持续伤害判定一次。
fn memory(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, chance: f64) -> Result<(), String> {
    scene.set_variable(MEMORY, 0.)?;
    register(scene, WINDOW, vec![], None)?;
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        action: Some(SKILL.into()),
        ..Trigger::new(b.owner, BattleEvent::ActionEnd, gain())
    });
    let mut start = vec![grant(WINDOW, EventSource)];
    if b.eidolons >= 4 {
        let advance = Effect::Advance {
            fraction: 0.06,
            target: SelfUnit,
        };
        start.push(advance.clone());
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::EnemyDefeated,
            vec![advance],
        ));
    }
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::TurnStart,
        vec![when(Condition::EventSourceIsEnemy, start)],
    ));
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::NormalTurnStartEnd,
        vec![when(
            Condition::EventSourceIsEnemy,
            vec![close(EventSource)],
        )],
    ));
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::DamageResolved,
        vec![when(
            Condition::All {
                conditions: vec![
                    base::dot_hit(),
                    Condition::OwnerHasModifier {
                        id: WINDOW.into(),
                        target: EventTarget,
                    },
                ],
            },
            vec![
                close(EventTarget),
                Effect::Chance {
                    chance: Chance::Base(chance),
                    target: EventTarget,
                    effects: gain(),
                },
            ],
        )],
    ));
    Ok(())
}

/// 先造成全体伤害，再按各目标的奥迹层数追加层数并引爆风化。
fn follow(b: &CharacterBuild, dot: Arcana, i: usize, factor: f64) -> Action {
    let mut effects = attack_hit(
        Wind,
        AllEnemies,
        AttackType::Insert,
        n(2. * factor),
        20.,
        b.break_damage,
    );
    let extra = Expr::Floor {
        value: mul(stacks(ContextTarget), [0.30, 0.35, 0.40, 0.45][i]).into(),
    };
    effects.push(Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![when(
            Condition::Compare {
                left: extra.clone(),
                comparison: Comparison::Greater,
                right: n(0.),
            },
            vec![dot.apply(ContextTarget, extra, 1.)],
        )],
    });
    effects.push(Effect::Detonate {
        ratio: [1., 1.2, 1.4, 1.6][i],
        element: Some(Wind),
        target: AllEnemies,
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: FOLLOW.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 根据星级写入面板，并为后台登记自动战技和追击。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = match b.stars {
        1..=4 => usize::from(b.stars - 1),
        _ => return Err("Black Swan requires 1 to 4 stars".into()),
    };
    let strength = [100., 160., 220., 280.][i];
    scene.set_panel_base(Some(strength), Some(strength), 1., 0.05)?;
    if scene.row() == BattleRow::Front {
        return base::install(scene, b, reg, team);
    }
    scene.set_automatic();
    scene.disable_energy();
    scene.ensure_base_speed(102.);
    scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
    let ranks = f64::from(u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5));
    scene.add_team_multiplier(0.07 * ranks, 0.02 * ranks);
    let factor = [1., 1.25, 1.8, 2.8][i];
    let dot = Arcana {
        ratio: 3. * factor,
        splash: 1.8 * factor,
        chance: 0.5,
        e6: b.eidolons >= 6,
        back: true,
    };
    let bonus = [0.2, 0.25, 0.3, 0.35][i] + if b.eidolons >= 4 { 0.2 } else { 0. };
    register(
        scene,
        AURA,
        vec![change(Property::Vulnerability, bonus)],
        None,
    )?;
    base::enemy_aura(scene, b, AURA);
    memory(scene, b, [0.5, 0.6, 0.7, 0.8][i])?;
    base::install_arcana(scene, b, dot, [0.16, 0.20, 0.24, 0.28][i])?;
    scene.set_actions(vec![
        base::skill(b, factor, true),
        follow(b, dot, i, factor),
    ]);
    scene.prefer_weighted_blast(SKILL, Wind, [0, 20, 50]);
    Ok(())
}
