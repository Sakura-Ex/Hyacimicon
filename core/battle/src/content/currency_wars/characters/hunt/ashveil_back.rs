//! 4.8.0 S2 后台 150402。1d1c113d0 GridFightBackBESkillConfig、GridFightRoleStar、
//! GridFightBackRoleRank 和 GridFightRankSkillModify。行号对应
//! BattleEvent_GridFight_S2_Ashveil_00_Ability.json，动态参数由同名 Config 绑定。
pub(crate) mod assembly;
use crate::{
    content::characters::hunt::ashveil::{
        action, apply, bonus, can_spend, energy, mark, record_spent, remove, repeat, reset_spent,
        scope, spend_four, status, times, when, Rules, BAIT, ENHANCED_FOLLOW_UP, ENHANCED_PENDING,
        FOLLOW_BONUS, FOLLOW_UP, SKILL, ULTIMATE,
    },
    content::prelude::*,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, SelfUnit};

const PASSIVE: ModifierKey = ModifierKey::new("ashveil.passive");

/// 按星级组装后的后台面板和技能配置。
pub(crate) struct Kit {
    pub front: f64,
    pub back: f64,
    pub charge: f64,
    pub modifiers: BTreeMap<ModifierKey, ModifierDefinition>,
    pub bait_actions: [ActionKey; 3],
    pub actions: Vec<Action>,
    pub opening: Vec<Effect>,
    pub triggers: Vec<Trigger>,
}

/// 普通追击在出手时花费充能，首段后回能一次，整次攻击结束后增加婪酣。
fn normal(r: &Rules<'_>, main: f64) -> Action {
    let mut effects = r.follow_hits(main, 10., true);
    effects.push(Effect::AttackFinish);
    effects.extend(r.gain(2.));
    action(FOLLOW_UP, ActionKind::FollowUp, effects)
}

/// 强化追击首击三段，每轮消耗四层婪酣追加群攻，尾击再结算一次完整天赋伤害。
fn enhanced(r: &Rules<'_>, main: f64, feast: f64, enemies: u32) -> Action {
    let mut effects = vec![remove(ENHANCED_PENDING, SelfUnit)];
    for fraction in [0.334, 0.333, 0.333] {
        effects.extend(r.hit(
            main * fraction,
            5. * fraction,
            AttackType::Insert,
            AllEnemies,
        ));
    }
    effects.push(energy(10.));
    let mut consume = vec![spend_four(), apply(FOLLOW_BONUS, SelfUnit)];
    if r.input.eidolons >= 2 {
        effects.push(reset_spent());
        consume.push(record_spent());
    }
    // 4150–4254。每次先扣四层，再打两个半段。每名敌人消灭时最多再提供两层，
    // 因而可由本波人数给出循环上界。每轮重读层数，场上全灭立即跳过余下伤害。
    consume.push(repeat(
        2,
        r.hit(feast / 2., 0., AttackType::Insert, AllEnemies),
    ));
    let can_eat = Condition::All {
        conditions: vec![Condition::HasSelectableEnemy, can_spend()],
    };
    effects.push(repeat(
        u32::from(r.cap) / 4 + enemies / 2,
        vec![when(can_eat, consume)],
    ));
    effects.push(when(
        Condition::HasSelectableEnemy,
        r.hit(main, 5., AttackType::Insert, AllEnemies),
    ));
    effects.push(Effect::AttackFinish);
    effects.extend(r.gain(2.));
    // 4753–4884。只对本次实际消耗总数取整一次，返还量也计入六魂。
    if r.input.eidolons >= 2 {
        effects.push(r.refund());
        effects = scope(effects);
    }
    action(ENHANCED_FOLLOW_UP, ActionKind::FollowUp, effects)
}

/// 按后台技能表读取倍率。三星的战技附伤与强化追击追加伤害分别取 20 和 3.6。
pub(crate) fn back(input: &CharacterBuild, energy_cost: f64, enemies: u32) -> Result<Kit, String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Ashveil requires 1 to 3 stars".into()),
    };
    let eid = input.eidolons;
    let main = [3., 3.75, 30.][i];
    let extra = [2., 2.5, 20.][i];
    let feast = [2., 2.5, 3.6][i];
    let boost = [0.8, 1., 1.2][i];
    // 899–945、8128–8260。后台被动按星级生效，独立于本体的行迹开关。
    let r = Rules {
        input,
        cap: if eid >= 2 { 24 } else { 16 },
        gain_on_cast: true,
        follow_bonus: Some((boost, [0.1, 0.125, 0.15][i])),
        insert_crit: Some(boost),
    };
    let mut modifiers = r.modifiers([0.3, 0.4, 0.5][i]);
    let mut passive = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: times(
            Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            },
            [0.6, 1., 1.4][i],
        ),
    }];
    // 15040203、15040205 的独立增幅与其他来源及开场独立增幅相加。
    for rank in [3, 5] {
        if eid >= rank {
            passive.push(bonus(
                Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                0.08,
            ));
        }
    }
    modifiers.insert(PASSIVE, status(passive));
    let mut opening = vec![apply(PASSIVE, SelfUnit)];
    opening.extend(r.opening());
    // 961–1128、9716–9789。退场和转阶段都先增加两层婪酣，再补回饲饵与减防。
    // 9218–9246。六魂按获得量累计。
    let mut enemy_transition = r.gain(2.);
    enemy_transition.extend(mark());
    let mut revive = opening.clone();
    revive.extend(mark());
    let mut triggers = vec![
        r.trigger(BattleEvent::WaveStart, None, mark()),
        r.trigger(BattleEvent::EnemyReinforced, None, mark()),
        r.trigger(BattleEvent::EnemyDefeated, None, enemy_transition.clone()),
        r.trigger(BattleEvent::EnemyPhaseChanged, None, enemy_transition),
        // 796–890。只看前台本次攻击命中的旧标记。无充能仍固定回能。
        r.on_attack(Condition::FrontAttackHitModifier { id: BAIT.into() }),
        r.trigger(BattleEvent::Death, Some(&input.owner), r.cleanup()),
        r.trigger(BattleEvent::Revive, Some(&input.owner), revive),
    ];
    triggers.extend(r.aura_triggers());
    Ok(Kit {
        front: [100., 160., 220.][i],
        back: [200., 320., 2000.][i],
        // 1148–1176 直接读取 SkillP01 前两项，覆盖后台面板显示的 3/5。
        charge: 2.,
        modifiers,
        bait_actions: [SKILL, ULTIMATE, FOLLOW_UP],
        actions: vec![
            // 463–519、618。旧饵附伤使用独立倍率，后台不消耗战技点。
            r.skill(main, extra, 0),
            // 7667–7971。二十段群攻，回能来自后续强化追击。
            r.ultimate(vec![], energy_cost, main, 1., AllEnemies),
            normal(&r, main),
            enhanced(&r, main, feast, enemies),
        ],
        opening,
        triggers,
    })
}
