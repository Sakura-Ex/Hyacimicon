//! 星期日（1313）本体与货币战争 S2 共用的技能。
//!
//! 依据 4.8.0（1d1c113d0）Avatar_Sunday_10_Ability、AvatarSkillConfig、
//! AvatarSkillTreeConfig 和 AvatarRankConfig。战技和蒙福在施放时选中主人和在场忆灵，
//! 后召出的忆灵不补领。传统召唤物沿主人结算伤害，行动轴独立。

use crate::content::characters::support::{change, grant, has, revoke, when};
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AbilityTargetMemosprite, SelfUnit};

/// S2 战技暂时降低刚被拉条者的再次选中权重。
pub(crate) const JUST_ADVANCED: ModifierKey = ModifierKey::new("sunday.just_advanced");

/// S2 蒙福期间全队共享的暴伤转化。
pub(crate) const TEAM_CRIT: ModifierKey = ModifierKey::new("sunday.team_crit");

const BASIC: ActionKey = ActionKey::new("sunday.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("sunday.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("sunday.ultimate");

const DAMAGE: ModifierKey = ModifierKey::new("sunday.skill_damage");
const EXTRA: ModifierKey = ModifierKey::new("sunday.summon_damage");
const CRIT: ModifierKey = ModifierKey::new("sunday.talent");
const PENETRATION: ModifierKey = ModifierKey::new("sunday.penetration");
const SPRITE_PENETRATION: ModifierKey = ModifierKey::new("sunday.sprite_penetration");
const FIRST: ModifierKey = ModifierKey::new("sunday.first_ultimate");
const READY: ModifierKey = ModifierKey::new("sunday.technique_ready");
const TECHNIQUE: ModifierKey = ModifierKey::new("sunday.technique");

/// 蒙福持有者的属性和战技返还判定。
pub(crate) const BLESSED: ModifierKey = ModifierKey::new("sunday.blessed");

/// 星期日身上的蒙福计时，供玩法光环和自动战技判断。
pub(crate) const LINK: ModifierKey = ModifierKey::new("sunday.link");

/// 同源状态刷新回合。六魂天赋叠至三层并同时刷新所有层。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    turns: Option<u32>,
    layers: u32,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties,
        max_stacks: layers,
        stack_mode: if layers > 1 {
            StackMode::AddBySource
        } else {
            StackMode::ReplaceBySource
        },
        lifetime: turns.map(|ticks| Lifetime {
            event: if key == LINK {
                BattleEvent::TurnStart
            } else {
                BattleEvent::TurnEnd
            },
            unit: TickUnit::Owner,
            ticks,
        }),
    };
    scene
        .register_modifier(key.name(), definition, None)
        .map_err(|id| format!("conflicting Sunday modifier {id}"))
}

/// 本体蒙福实时读取星期日暴伤基本区。S2 将暴伤移到玩法光环，蒙福改为加速。
///
/// 本体终结技每个成长单位增加 1.8% 的暴伤转化系数和 0.4% 的固定暴伤。
/// 三魂提高终结技两级。二魂的额外增伤随蒙福一同生效和撤销。
fn blessing(b: &CharacterBuild, s2: Option<(f64, f64, f64)>) -> Vec<PropertyChange> {
    let mut properties = vec![change(Property::ExcludeFromInheritance, 1.)];

    if let Some((speed, _, _)) = s2 {
        properties.push(change(Property::SpeedAddedRatio, speed));
        properties.push(change(Property::SummonSpeedAddedRatio, speed));
    } else {
        let steps = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
        properties.push(PropertyChange {
            property: Property::Conversion {
                target: Attribute::CritDamage,
                layer: Layer::Extra,
            },
            value: Expr::Add {
                left: Expr::Multiply {
                    left: Expr::Attribute {
                        stat: Attribute::CritDamage,
                        read: Read::Basic,
                    }
                    .into(),
                    right: n(0.12 + 0.018 * steps).into(),
                }
                .into(),
                right: n(0.08 + 0.004 * steps).into(),
            },
        });
    }

    if b.eidolons >= 2 {
        properties.push(change(Property::DamageBonus, 0.3));
    }

    properties
}

/// 登记本体和 S2 共用的战技、天赋、星魂、秘技及蒙福状态。
///
/// `s2` 依次传入蒙福速度、全队暴伤转化系数和固定暴伤。玩法模块登记全队光环。
/// `back` 依次传入后台暴击率、基础增伤和有召唤物时的额外增伤。
/// 前台按本体技能等级计算，五魂提高战技和天赋各两级。
///
/// 主人和在场忆灵分别持有状态，阻止忆灵通过继承重复获得同一份增益。
/// 传统召唤物使用主人面板，一魂在主人 16% 无视防御的基础上追加 24%。
/// 忆灵独立获得 40% 无视防御。
pub(crate) fn install_buffs(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    s2: Option<(f64, f64, f64)>,
    back: Option<(f64, f64, f64)>,
) -> Result<(), String> {
    let (rate, base, extra) = back.unwrap_or_else(|| {
        let boost = 2 * u8::from(b.eidolons >= 5);
        let skill = growth(b.levels.skill + boost);
        (
            0.1 + 0.01 * growth(b.levels.talent + boost),
            0.15 + 0.015 * skill,
            0.25 + 0.025 * skill,
        )
    });

    let isolated = || change(Property::ExcludeFromInheritance, 1.);

    for (key, value) in [(DAMAGE, base), (EXTRA, extra), (TECHNIQUE, 0.5)] {
        define(
            scene,
            key,
            vec![isolated(), change(Property::DamageBonus, value)],
            Some(2),
            1,
        )?;
    }

    let mut crit = vec![
        isolated(),
        change(Property::Bonus(Attribute::CritRate), rate),
    ];
    let e6 = b.eidolons >= 6;

    if e6 {
        // 每溢出 1% 暴击率增加 2% 暴伤。引擎按状态实例计算一次转化，
        // 天赋层数仅叠加暴击率，避免重复乘算溢出转化系数。
        crit.push(change(Property::OverflowCritDamage, 2.));
    }

    define(
        scene,
        CRIT,
        crit,
        Some(if e6 { 4 } else { 3 }),
        if e6 { 3 } else { 1 },
    )?;

    if b.eidolons >= 1 {
        define(
            scene,
            PENETRATION,
            vec![
                isolated(),
                change(Property::Bonus(Attribute::DefenseIgnore), 0.16),
                change(Property::SummonDefenseIgnore, 0.24),
            ],
            Some(2),
            1,
        )?;

        define(
            scene,
            SPRITE_PENETRATION,
            vec![
                isolated(),
                change(Property::Bonus(Attribute::DefenseIgnore), 0.4),
            ],
            Some(2),
            1,
        )?;
    }

    define(scene, BLESSED, blessing(b, s2), None, 1)?;
    define(scene, LINK, vec![], Some(3), 1)?;
    define(scene, READY, vec![], None, 1)?;

    if b.eidolons >= 2 {
        define(scene, FIRST, vec![], None, 1)?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![grant(FIRST, SelfUnit)],
        );
    }

    let owner = scene.owner().to_owned();
    let mut clear = vec![revoke(BLESSED)];

    if s2.is_some() {
        clear.push(revoke(TEAM_CRIT));
    }

    let mut on_death = clear.clone();
    on_death.push(revoke(LINK));

    // Link_ForCaster 在星期日的回合开始阶段扣除寿命。
    // 引擎先处理到期状态，再执行监听，因此第三次回合开始时可直接撤销蒙福。
    for (event, effects) in [
        (
            BattleEvent::TurnStart,
            vec![when(
                Condition::Not {
                    condition: Box::new(has(LINK, SelfUnit)),
                },
                clear,
            )],
        ),
        (BattleEvent::Death, on_death),
    ] {
        scene.add_trigger(Trigger {
            subject: Some(owner.clone()),
            ..Trigger::new(&owner, event, effects)
        });
    }

    Ok(())
}

mod actions;
pub(crate) use actions::{skill_effects, ultimate_effects};

/// 配置星期日战技和终结技的友方选人规则。
///
/// 两个动作共用运营提供的输出权重。首次登记写入权重，第二次传入空表复用。
/// 前后台战技均为蒙福目标增加 5000 分，并合并主人与忆灵的选择。
///
/// 前台自动战技要求星期日持有蒙福计时状态且战技点至少为二。
/// 自动终结技排除自己及满能量目标。返回同一份输出评分，供后台限定前台人选。
/// 刚被拉条目标的评分修正由 S2 模块追加。
pub(crate) fn targeting(
    scene: &mut CharacterSetup<'_>,
    team: &Team,
    skill: ActionKey,
    ultimate: ActionKey,
    back: bool,
) -> Result<std::collections::BTreeMap<String, f64>, String> {
    let mut weights = std::collections::BTreeMap::new();
    let mut draw = std::collections::BTreeMap::new();

    for (i, unit) in scene.participants() {
        let score = team.input.scores.get(&unit.id).copied().unwrap_or_default();
        let own = i == scene.index();

        weights.insert(unit.id.clone(), if own { -1. } else { score.damage_carry });
        draw.insert(unit.id.clone(), if own { 0. } else { score.carry_weight });
    }

    if !back {
        scene.set_ally_preference(skill, weights.clone(), None);
        scene.set_ally_preference(ultimate, weights.clone(), None);
    }
    scene.merge_memosprite_target(skill);
    scene.merge_memosprite_target(ultimate);

    if draw.values().any(|&w| w > 0.) {
        scene.set_ally_random_bonus(skill, draw, 100.)?;
        scene.set_ally_random_bonus(ultimate, std::collections::BTreeMap::new(), 100.)?;
    }

    scene.ally_score_modifier(skill, BLESSED, 5000., 1.);

    if !back {
        scene.auto_support(skill, LINK, 2);
    }
    scene.auto_energy_target(ultimate);
    Ok(weights)
}

/// 安装星期日本体或 S2 前台。
///
/// 本体使用 131301 至 131304 的倍率和星魂等级修正。S2 前台继承普攻、
/// 战技和天赋，通过 `s2` 参数替换蒙福属性。玩法模块负责星级面板和全队光环。
///
/// 第二行迹在首波入战时恢复 25 点能量，秘技和二魂首次终结技标记各安装一次。
/// 四魂在星期日自身自然回合开始时恢复 8 点能量。
///
/// 普攻为单段虚数伤害，三级星魂提高普攻一级。战技与终结技的基础回能
/// 分别为 30 和 5，终结技消耗 130 点能量。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    s2: Option<(f64, f64, f64)>,
) -> Result<(), String> {
    install_buffs(scene, b, s2, None)?;
    targeting(scene, team, SKILL, ULTIMATE, false)?;

    scene.prefer_common_attack(BASIC, Element::Imaginary, [20, 40], false);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::AddSp);

    let mut opening = vec![];

    if b.traces.b2 {
        opening.push(Effect::RegenerateEnergy {
            target: SelfUnit,
            amount: n(25.),
        });
    }

    if b.technique {
        opening.push(grant(READY, SelfUnit));
    }

    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);

    if b.eidolons >= 4 {
        let owner = scene.owner().to_owned();
        scene.add_trigger(Trigger {
            subject: Some(owner.clone()),
            ..Trigger::new(
                owner,
                BattleEvent::TurnStart,
                vec![Effect::RegenerateEnergy {
                    target: SelfUnit,
                    amount: n(8.),
                }],
            )
        });
    }

    let level = b.levels.basic + u8::from(b.eidolons >= 3);

    let mut basic = attack_hit(
        Element::Imaginary,
        AbilityTarget,
        AttackType::Direct,
        n(0.4 + 0.1 * f64::from(level)),
        10.,
        b.break_damage,
    );

    basic.push(Effect::AttackFinish);

    scene.set_actions(vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            energy_cost: 0.,
            energy_gain: 30.,
            sp_cost: 1,
            sp_gain: 0,
            effects: skill_effects(b, false, team, s2.is_some()),
        },
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            energy_cost: 0.,
            energy_gain: 20.,
            sp_cost: 0,
            sp_gain: 1,
            effects: basic,
        },
        Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            energy_cost: 130.,
            energy_gain: 5.,
            sp_cost: 0,
            sp_gain: 0,
            effects: ultimate_effects(b, false, s2.is_some()),
        },
    ]);

    Ok(())
}
