//! 后台死龙无独立回合。晦翼使用主人的生命上限，退场后以同一标识创建新实例。
use super::*;
use crate::dynamic_scope::DynamicScope;

const SNAPSHOT: VariableKey = VariableKey::new(0, "castorice/wings_max_hp");

/// 晦翼第二阶段开始时锁定主人生命上限，弹射和收尾治疗共用该次快照。
fn snapshot() -> Expr {
    Expr::ScopedVariable {
        scope: DynamicScope::TaskTemplate,
        key: SNAPSHOT.into(),
    }
}

fn health(target: Target, field: TargetHealthField) -> Expr {
    Expr::TargetHealth { target, field }
}

fn write_owner(key: VariableKey, value: f64) -> Effect {
    Effect::SetDynamicValue {
        target: MemospriteOwner,
        key: key.into(),
        value: n(value),
    }
}

/// 一魂逐段检查本次落点的剩余生命，前一段压低生命后下一段即可跨档。
fn bounce(b: &CharacterBuild, ratio: Expr) -> Vec<Effect> {
    let damage = mul(snapshot(), ratio);
    let strike = |factor| hit(b, ContextTarget, mul(damage.clone(), n(factor)), 5., true);
    if b.eidolons == 0 {
        return strike(1.);
    }
    let above = |percent| Condition::Compare {
        left: health(ContextTarget, TargetHealthField::Hp),
        comparison: Comparison::Greater,
        right: mul(health(ContextTarget, TargetHealthField::MaxHp), n(percent)),
    };
    vec![Effect::Conditional {
        condition: above(0.8),
        then_effects: strike(1.),
        else_effects: vec![Effect::Conditional {
            condition: above(0.5),
            then_effects: strike(1.2),
            else_effects: strike(1.4),
        }],
    }]
}

/// 出手前复查保命后的余额。晦翼结算期间暂停新蕊记账，弹射完成后再施加易伤和治疗。
fn wings(b: &CharacterBuild, i: usize, step: f64) -> Action {
    let base = [1., 1.25, 1.8][i] + if b.eidolons >= 2 { 0.2 } else { 0. };
    let mut effects = vec![
        write_owner(CYCLING, 1.),
        Effect::SetScopedDynamicValue {
            scope: DynamicScope::TaskTemplate,
            key: SNAPSHOT.into(),
            value: health(MemospriteOwner, TargetHealthField::MaxHp),
        },
        Effect::DynamicBounce {
            hits: n(if b.eidolons >= 6 { 9. } else { 6. }),
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: bounce(b, storm::wings(base, step)),
        },
        Effect::AttackFinish,
    ];
    if b.eidolons >= 2 {
        effects.extend([
            Effect::Advance {
                fraction: 1.,
                target: MemospriteOwner,
            },
            write_owner(REFILL, 1.),
        ]);
    }
    effects.push(apply(VULNERABLE, Target::EnemyAuraRecipients));
    let amount = add(
        mul(snapshot(), n([0.06, 0.075, 0.09][i])),
        n([800., 1000., 1200.][i]),
    );
    // 收尾治疗使用 AllLightTeam。战技耗血和四魂另有包含不可选单位的显式选区。
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::DynamicHeal {
            amount,
            target: ContextTarget,
        }],
    });
    let balance = Expr::TargetVariable {
        target: MemospriteOwner,
        key: NEWBUD.into(),
        default: 0.,
    };
    Action {
        id: WINGS.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            write_owner(QUEUED, 0.),
            when(
                compare(balance, Comparison::GreaterEqual, MAX),
                vec![Effect::WithDynamicScope {
                    scope: DynamicScope::TaskTemplate,
                    effects,
                }],
            ),
        ],
    }
}

/// 复用后台面板。新蕊决定死龙生命，天赋增伤由本人和当前死龙分别持有。
fn register(scene: &mut CharacterSetup<'_>, action: Action) -> Result<(), String> {
    let mut stats = scene.unit().stats.clone();
    stats.max_hp = MAX;
    stats.speed = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;
    stats.healing_bonus = 0.;
    let inheritance = [
        InheritedStat::CritRate,
        InheritedStat::CritDamage,
        InheritedStat::DefenseIgnore,
        InheritedStat::ResistancePenetration,
        InheritedStat::HealingBonus,
        InheritedStat::BreakEffect,
    ]
    .into_iter()
    .map(|stat| MemospriteInheritance {
        stat,
        mode: InheritanceMode::Dynamic,
        ratio: 1.,
    })
    .collect();
    // CreateServant 的 AttachEntityUnselectable 使死龙避开敌方单攻和群攻。
    // 后援位置保留主人的后台面板，并允许主人同步生命、施加增益。
    let position = BattlePosition::Support;
    let mut sprite =
        scene.register_memosprite("dragon", stats, vec![action], position, inheritance, vec![])?;
    sprite.set_supply_only();
    sprite.extra_turns_only();
    sprite.set_automatic();
    Ok(())
}

/// 在晦翼动作结束时由主人执行退场和再召唤，重建后按脚本保留一点新蕊。
/// 每次入场同步生命并重新应用六魂。龙力由共用召唤监听结算。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
    id: &str,
    step: f64,
) -> Result<(), String> {
    register(scene, wings(b, i, step))?;
    let summon = Effect::SummonMemosprite { id: id.into() };
    let mut enter = vec![set(QUEUED.name(), n(0.)), talent::sync()];
    if b.eidolons >= 6 {
        enter.push(apply(PEN, OwnedMemosprite));
    }
    enter.push(talent::request(id));
    scene.add_trigger(Trigger {
        subject: Some(id.into()),
        ..Trigger::new("", BattleEvent::MemospriteEnter, enter)
    });
    let refresh = when(
        compare(var(CYCLING.name()), Comparison::Equal, 1.),
        vec![
            Effect::DismissMemosprite { id: id.into() },
            set(NEWBUD.name(), n(1.)),
            set(CYCLING.name(), n(0.)),
            summon.clone(),
        ],
    );
    scene.add_trigger(Trigger {
        subject: Some(id.into()),
        action: Some(WINGS.into()),
        ..Trigger::new("", BattleEvent::ActionEnd, vec![refresh])
    });
    scene.add_opening(priority::EnterBattle::CharacterInsert, vec![summon]);
    Ok(())
}
