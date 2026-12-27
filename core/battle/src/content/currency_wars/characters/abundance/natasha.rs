//! 娜塔莎 110502 后台。4.8.0 1d1c113d0 的 GridFightRoleStar、
//! GridFightBackBESkillConfig、GridFightBackRoleRank、GridFightRankSkillModify
//! 和 BattleEvent_GridFight_S2_Natasha_00_Ability。
mod generated_ai;
mod rescue;

use crate::{
    content::characters::{attack_hit, n},
    content::prelude::*,
    elements::Element::Physical,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventSource, SelfUnit};

const BASIC: ActionKey = ActionKey::new("natasha.back.basic");
const ULTIMATE: ActionKey = ActionKey::new("natasha.back.ultimate");
const BLEED: ModifierKey = ModifierKey::new("natasha.back.bleed");
const HOT: ModifierKey = ModifierKey::new("natasha.back.continue_heal");
const ATTACK: ModifierKey = ModifierKey::new("natasha.back.attack");
const HEALING: ModifierKey = ModifierKey::new("natasha.back.healing");

/// 自然回合开始阶段结束时扣除持有者的一回合寿命。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    property: Option<(Property, f64)>,
    turns: Option<u32>,
    status: Option<StatusRule>,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties: property
            .into_iter()
            .map(|(property, value)| PropertyChange {
                property,
                value: n(value),
            })
            .collect(),
        max_stacks: 1,
        stack_mode: StackMode::ReplaceBySource,
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::NormalTurnStartEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
    };
    scene
        .register_modifier(key.name(), definition, status)
        .map_err(|id| format!("conflicting Natasha modifier {id}"))
}

/// 施加一层状态，重复命中时刷新同一来源的实例。
fn apply(key: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: key.into(),
        target,
        stacks: n(1.),
    }
}

/// 在事件处理时检查条件，满足后依次结算效果。
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

/// 按后台娜塔莎的生命上限和固定值治疗。
fn heal(target: Target, ratio: f64, flat: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat,
        target,
    }
}

/// 先向主目标与邻位分别判定裂伤，再造成扩散伤害。两段共用 30 点原始削韧值。
fn basic(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, i: usize) -> Result<Action, String> {
    let cap = [10., 12.5, 18., 28.][i] + if b.eidolons >= 6 { 10. } else { 0. };
    define(
        scene,
        BLEED,
        Some((Property::CappedBleed { max_hp_percent: 10 }, cap)),
        Some(3),
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: Some(Chance::Base([1., 1.2, 1.4, 1.6][i])),
        }),
    )?;
    let area = |area, effects| Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    };
    let hit = |target, ratio| {
        attack_hit(
            Physical,
            target,
            AttackType::Direct,
            n(ratio),
            10.,
            b.break_damage,
        )
    };
    let ratio = [1.6, 2., 2.88, 4.48][i];
    let mut effects = vec![area(TargetArea::Blast, vec![apply(BLEED, ContextTarget)])];
    effects.extend(hit(AbilityTarget, ratio));
    effects.push(area(TargetArea::Splash, hit(ContextTarget, ratio / 2.)));
    effects.push(Effect::AttackFinish);
    Ok(Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects,
    })
}

/// 对前台全体依次执行群疗、逐人解除最新负面、施加两回合持续治疗。二魂只强化后续治疗。
fn ultimate(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
) -> Result<Action, String> {
    define(
        scene,
        HOT,
        None,
        Some(2),
        Some(StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance: None,
        }),
    )?;
    let bonus = f64::from(u8::from(b.eidolons >= 2));
    // ContinueHeal.OnPhase1 指向后台本人 GridFight_S2_Natasha，逐跳读取治疗者属性。
    let tick = heal(
        EventSource,
        [0.16, 0.24, 0.32, 0.4][i] + bonus * 0.08,
        [400., 600., 800., 1000.][i] + bonus * 200.,
    );
    scene.add_trigger(Trigger::new(
        scene.owner(),
        BattleEvent::TurnStart,
        vec![when(
            Condition::HasModifier {
                id: HOT.into(),
                target: EventSource,
            },
            vec![tick],
        )],
    ));
    let front = |effect| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RowIncludingUnselectable(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![effect],
    };
    Ok(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 90.,
        energy_gain: 5.,
        effects: vec![
            front(heal(
                ContextTarget,
                [0.24, 0.36, 0.48, 0.6][i],
                [600., 900., 1200., 1500.][i],
            )),
            front(Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target: ContextTarget,
            }),
            front(apply(HOT, ContextTarget)),
        ],
    })
}

/// 小队攻击力覆盖两排和新入场忆灵。三、五魂分别提供一层全队玩法倍率。
fn passive(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, i: usize) -> Result<(), String> {
    define(
        scene,
        ATTACK,
        Some((Property::AttackAddedRatio, [0.4, 0.6, 0.8, 1.][i])),
        None,
        None,
    )?;
    let aura = || apply(ATTACK, Target::TeamAuraRecipients);
    let mut opening = vec![aura()];
    if b.eidolons >= 1 {
        define(
            scene,
            HEALING,
            Some((Property::Bonus(Attribute::HealingBonus), 0.1)),
            None,
            None,
        )?;
        opening.push(apply(HEALING, SelfUnit));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        scene.add_trigger(Trigger::new(scene.owner(), event, vec![aura()]));
    }
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.01 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    if b.eidolons >= 4 {
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::AfterAttack,
            vec![when(
                Condition::EventSourceIsEnemy,
                vec![Effect::RegenerateEnergy {
                    amount: n(5.),
                    target: SelfUnit,
                }],
            )],
        ));
    }
    Ok(())
}

/// 安装 S2 后台战斗事件 62503，普攻按邻位、弱点击破和最低当前生命评分，终结技充满即释放。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &Team,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    scene.set_panel_base(
        Some([100., 140., 180., 220.][i]),
        Some([125., 175., 225., 275.][i]),
        2.,
        0.,
    )?;
    scene.set_automatic();
    generated_ai::install(scene, BASIC, Physical);
    scene.scale_speed([1.6, 2., 2.4, 2.8][i]);
    scene.add_trigger(Trigger {
        subject: Some(scene.owner().into()),
        ..Trigger::new(
            scene.owner(),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHp { fraction: 0.001 }],
        )
    });
    let actions = vec![basic(scene, b, i)?, ultimate(scene, b, i)?];
    scene.set_actions(actions);
    passive(scene, b, i)?;
    rescue::install(scene, i)
}
