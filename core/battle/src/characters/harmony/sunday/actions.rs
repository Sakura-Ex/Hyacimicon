//! 战技和终结技按施放时的目标确定主人与忆灵各自的增益。
use super::*;

/// 对主目标和施放时在场的忆灵分别施加状态。
///
/// 两个实体独立计算自己的回合。目标没有忆灵时，第二个选择器返回空集合。
fn pair(key: ModifierKey) -> [Effect; 2] {
    [
        grant(key, AbilityTarget),
        grant(key, AbilityTargetMemosprite),
    ]
}

/// 秘技由首次战技或终结技消耗，普攻保留标记。
///
/// 增伤持续目标各自的两个回合。后来召出的忆灵无法取得已消耗的秘技。
fn technique() -> Effect {
    when(
        has(READY, SelfUnit),
        vec![
            revoke(READY),
            grant(TECHNIQUE, AbilityTarget),
            grant(TECHNIQUE, AbilityTargetMemosprite),
        ],
    )
}

/// 构造本体、S2 前台和后台共用的战技效果。
///
/// 先解除主目标和现有忆灵各自最新的一条可驱散负面状态，再按施放时是否存在
/// 召唤物确定增伤。前台消耗秘技并对蒙福目标恢复一个战技点。
///
/// 非同谐目标立即行动，其召唤物紧随其后。同谐目标仍获得增益和解控。
/// S2 在拉条成功后标记主目标，自动选人据此降低重复拉条的评分。
///
/// 天赋和一魂在调整行动顺序后施加。单独选中忆灵时，一魂直接使用忆灵倍率。
pub(crate) fn skill_effects(b: &CharacterBuild, back: bool, team: &Team, s2: bool) -> Vec<Effect> {
    let mut effects = vec![];

    if back || b.traces.b3 {
        for target in [AbilityTarget, AbilityTargetMemosprite] {
            effects.push(Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target,
            });
        }
    }

    effects.extend(pair(DAMAGE));

    // 战技增伤取施放时的召唤物情况。目标失去召唤物后再次接受战技时，
    // 需要清除同来源上次施加的额外增伤。
    effects.push(Effect::Conditional {
        condition: Condition::HasSummon {
            target: AbilityTarget,
        },
        then_effects: pair(EXTRA).into(),
        else_effects: vec![Effect::RemoveModifier {
            id: EXTRA.into(),
            target: AbilityTarget,
            from_any_source: false,
        }],
    });

    if !back {
        effects.push(technique());
        effects.push(when(
            has(BLESSED, AbilityTarget),
            vec![Effect::SkillPoints { amount: n(1.) }],
        ));
    }

    let excluded = team
        .paths
        .iter()
        .filter(|(_, path)| **path == CharacterPath::Harmony)
        .map(|(id, _)| id.clone())
        .collect();

    effects.push(Effect::AdvanceWithSummons {
        target: AbilityTarget,
        excluded,
        after: s2.then(|| JUST_ADVANCED.into()),
    });

    effects.extend(pair(CRIT));

    if b.eidolons >= 1 {
        effects.push(Effect::Conditional {
            condition: Condition::AbilityTargetIsMemosprite,
            then_effects: vec![grant(SPRITE_PENETRATION, AbilityTarget)],
            else_effects: vec![
                grant(PENETRATION, AbilityTarget),
                grant(SPRITE_PENETRATION, AbilityTargetMemosprite),
            ],
        });
    }

    effects
}

/// 构造本体、S2 前台和后台共用的终结技效果。
///
/// 二魂在首次施放时恢复两个战技点。主目标获得自身能量上限 20% 的固定回能，
/// 开启第一行迹或处于后台时至少回复 40 点。
///
/// 对自己施放时保留原有蒙福。改选其他队友时，撤销旧目标及其忆灵的蒙福，
/// 重新开始星期日自身的三回合计时。S2 同时施加玩法模块登记的全队暴伤光环。
///
/// 六魂允许终结技叠加天赋，沿用战技的层数上限和持续时间。
pub(crate) fn ultimate_effects(b: &CharacterBuild, back: bool, s2: bool) -> Vec<Effect> {
    let mut effects = vec![];

    if b.eidolons >= 2 {
        effects.push(when(
            has(FIRST, SelfUnit),
            vec![revoke(FIRST), Effect::SkillPoints { amount: n(2.) }],
        ));
    }

    let amount = Expr::Multiply {
        left: Expr::TargetMaxEnergy {
            target: AbilityTarget,
        }
        .into(),
        right: n(0.2).into(),
    };

    effects.push(Effect::DynamicEnergy {
        target: AbilityTarget,
        amount: if back || b.traces.b1 {
            Expr::Maximum {
                left: amount.into(),
                right: n(40.).into(),
            }
        } else {
            amount
        },
    });

    let mut link = vec![
        grant(LINK, SelfUnit),
        revoke(BLESSED),
        grant(BLESSED, AbilityTarget),
        grant(BLESSED, AbilityTargetMemosprite),
    ];

    if s2 {
        link.push(grant(TEAM_CRIT, Target::TeamAuraRecipients));
    }

    effects.push(when(
        Condition::Not {
            condition: Box::new(Condition::AbilityTargetIsSelf),
        },
        link,
    ));

    if !back {
        effects.push(technique());
    }

    if b.eidolons >= 6 {
        effects.extend(pair(CRIT));
    }

    effects
}
