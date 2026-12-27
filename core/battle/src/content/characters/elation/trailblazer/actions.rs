//! 开拓者·欢愉的主动技能与自动选招。
//!
//! 普攻和战技使用攻击力结算。战技额外伤害、欢愉技随机段与均分尾段
//! 使用欢愉伤害公式。终结技通过公共插入队列请求指定队员单独施放欢愉技。

mod generated_ai;
use super::*;
pub(crate) use generated_ai::DRAW;

/// 构造供自动和手动战斗共用的动作。
///
/// 普攻恢复一个战技点，终结技支付 160 点普通能量。
/// 战技消耗由具体站位决定。
fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_gain: u8::from(kind == ActionKind::Basic),
        sp_cost: 0,
        energy_gain,
        energy_cost: if kind == ActionKind::Ultimate {
            160.
        } else {
            0.
        },
        effects,
    }
}

/// 此即应援。
///
/// 两次命中各占总倍率的一半，各削减五点韧性。
/// 普攻基础回能为 20，天赋的固定回能在完整攻击结束时另行结算。
fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 5);
    let ratio = 0.2 + 0.05 * f64::from(level);

    let effects = (0..2)
        .flat_map(|_| {
            attack_hit(
                Element::Thunder,
                AbilityTarget,
                AttackType::Direct,
                n(ratio),
                5.,
                b.break_damage,
            )
        })
        .collect();

    action(BASIC, ActionKind::Basic, 20., effects)
}

/// 风暴甚是喧嚣。
///
/// 行迹三先补充两点好活当赏，再检查本次攻击能否触发天赋附伤。
/// 天赋附伤使用全队最高的好活当赏数值。
/// 战技本身提供的好活当赏在攻击结束后发放。
fn skill(b: &CharacterBuild, k: &Kit) -> Action {
    let mut effects = Vec::new();

    if b.eidolons >= 1 {
        effects.push(apply(E1, SelfUnit));
    }

    if !k.back && b.traces.b3 {
        effects.push(when(
            has(BONUS),
            vec![Effect::GainBanger { amount: 2. }, remove(BONUS)],
        ));
    }

    effects.extend(attack_hit(
        Element::Thunder,
        AllEnemies,
        AttackType::Direct,
        n(k.skill),
        20.,
        b.break_damage,
    ));

    effects.push(when(
        Condition::HasBanger,
        vec![Effect::ElationAdditionalDamage {
            element: Element::Thunder,
            ratio: k.talent,
            target: AllEnemies,
            highest_banger: true,
        }],
    ));

    effects.push(Effect::AttackFinish);

    effects.push(Effect::GainBanger { amount: k.banger });

    let mut skill = action(SKILL, ActionKind::Skill, 30., effects);
    skill.sp_cost = u8::from(!k.back);
    skill
}

/// 按一魂当前层数计算终结技额外发放的好活当赏。
///
/// 本体和前台每层增加两点，后台每层增加五点。
/// 一次终结技最多消耗三层，每个档位只执行一次。
fn rank_one(b: &CharacterBuild, k: &Kit) -> Vec<Effect> {
    if b.eidolons < 1 {
        return vec![Effect::GiveBanger {
            target: AbilityTarget,
            amount: 10.,
        }];
    }

    let step = if k.back { 5. } else { 2. };
    let mut effects = Vec::new();

    for level in 0..=3 {
        effects.push(when(
            Condition::Compare {
                left: Expr::ModifierStacks {
                    id: E1.into(),
                    target: SelfUnit,
                },
                comparison: Comparison::Equal,
                right: n(f64::from(level)),
            },
            vec![Effect::GiveBanger {
                target: AbilityTarget,
                amount: 10. + step * f64::from(level),
            }],
        ));
    }

    effects.push(remove(E1));
    effects
}

/// 为拥有欢愉技的终结技目标发放好活当赏，并请求一次独立施放。
///
/// 指定升格状态下的星神★阿哈时，开拓者先以三倍原倍率施放欢愉技，后台强化档为四倍。
/// 阿哈随后按这次欢愉技伤害的 20% 结算均分真实伤害。
/// 两次施放由同一个插入请求维持顺序。
fn support(b: &CharacterBuild, k: &Kit) -> Vec<Effect> {
    let mut effects = rank_one(b, k);

    effects.push(Effect::RequestElation {
        target: AbilityTarget,
        punchlines: k.fixed,
        promoted_multiplier: if k.enhanced_manifold { 4. } else { 3. },
        promoted_share: 0.2,
    });

    effects
}

/// 放心飞，开拓永相随！
///
/// 优先解除指定目标的控制状态，发放笑点与暴击伤害加成。
/// 欢愉命途升格时暴击伤害加成扩展至全队，额外提高 20%，后台强化档为 30%。
/// 二魂、好活当赏和行动提前始终针对本次选定的队员。
fn ultimate(b: &CharacterBuild, k: &Kit) -> Action {
    let mut effects = vec![
        Effect::Dispel {
            kind: StatusKind::Control,
            count: None,
            target: AbilityTarget,
        },
        Effect::GainPunchlines { amount: 5. },
        Effect::Conditional {
            condition: Condition::ElationPromoted,
            then_effects: vec![apply(CRIT, AllAllies), apply(PROMOTED, AllAllies)],
            else_effects: vec![apply(CRIT, AbilityTarget)],
        },
    ];

    if b.eidolons >= 2 {
        effects.push(apply(E2, AbilityTarget));
    }

    effects.push(Effect::Conditional {
        condition: Condition::HasElationSkill {
            target: AbilityTarget,
        },
        then_effects: support(b, k),
        else_effects: vec![Effect::Advance {
            fraction: 0.5,
            target: AbilityTarget,
        }],
    });

    action(ULTIMATE, ActionKind::Ultimate, 5., effects)
}

/// 我说欢愉，你耳朵聋吗？
///
/// 四魂易伤和六魂暴伤在首段伤害前生效。
/// 前八次命中逐次从当前可选敌人中随机选择目标，可重复命中同一敌人。
/// 最后一段在仍可选的敌人之间均分总倍率，每名受击者削减二十点韧性。
fn performance(b: &CharacterBuild, k: &Kit) -> Action {
    let mut effects = Vec::new();

    if b.eidolons >= 6 {
        effects.push(apply(E6, SelfUnit));
    }

    if b.eidolons >= 4 {
        effects.push(apply(E4, AllEnemies));
    }

    effects.push(Effect::Repeat {
        count: n(8.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: vec![Effect::ElationDamage {
                element: Element::Thunder,
                ratio: k.bounce,
                target: ContextTarget,
            }],
        }],
    });

    effects.push(Effect::SplitElationDamage {
        element: Element::Thunder,
        ratio: 3. * k.bounce,
    });

    if let Some(profile) = b.break_damage {
        effects.push(attack_toughness(Element::Thunder, AllEnemies, 20., profile));
    }

    action(ELATION, ActionKind::Elation, 5., effects)
}

/// 按输出标签、命途和站位为终结技选择队友。升格优先阿哈，手动选人保留完整合法集合。
fn ally_preference(scene: &mut CharacterSetup<'_>, team: &Team, back: bool) {
    let weights = scene
        .participants()
        .filter(|(i, _)| !back || scene.line_row(*i) == Some(BattleRow::Front))
        .map(|(_, unit)| {
            let tag = team
                .input
                .scores
                .get(&unit.id)
                .map(|score| score.damage_carry)
                .or_else(|| team.damage_carry.get(&unit.id).copied().flatten())
                .unwrap_or_default();
            let elation = team.paths.get(&unit.id) == Some(&CharacterPath::Elation);
            (unit.id, generated_ai::ally(tag, elation))
        })
        .collect::<BTreeMap<_, _>>();
    let promoted = team
        .base_ids()
        .iter()
        .find(|(_, id)| **id == generated_ai::PROMOTED_ID)
        .map(|(id, _)| (*id, generated_ai::PROMOTED_BONUS));
    if back {
        scene.set_ally_target(ULTIMATE.name(), Some(weights.clone()));
    }
    scene.set_ally_preference(ULTIMATE, weights, promoted);
}

/// 安装普通行动、终结技和参演动作。
///
/// 本体和前台保留手动选择本人或其他队员的能力。
/// 后台使用玩法层提供的前台候选权重，普通回合只施放战技。
pub(super) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, team: &Team, k: &Kit) {
    let mut actions = vec![skill(b, k)];

    if !k.back {
        actions.push(basic(b));
    }

    actions.push(ultimate(b, k));
    actions.push(performance(b, k));

    scene.set_actions(actions);

    ally_preference(scene, team, k.back);
    if k.back {
        scene.auto_precheck(&[], &[], true);
        scene.set_auto_ultimate_priority(generated_ai::BACK_PRIORITY);
    } else {
        // Skill02_Player_40_Check 在两点起为 1，基础分各 100。
        generated_ai::install(scene, BASIC, SKILL, Element::Thunder).skill_point_gate =
            Some(generated_ai::MIN_SP);
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    }
}
