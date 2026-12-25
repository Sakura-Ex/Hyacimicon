//! 克拉拉 S2 后台 110702。4.8.0（1d1c113d0）的 GridFightRoleStar、GridFightBackBESkillConfig、
//! GridFightBackRoleRank、GridFightRankAttachment、GridFightClaraEnhance。
//! 行为依据 BattleEvent_GridFight_S2_Klara_00_Ability.json，参数由同名 Config 绑定。
use super::clara_front::Upgrades;
use crate::{
    content::characters::{
        attack_hit,
        destruction::clara::{
            apply, change as bonus, register, CHARGE, ENHANCED, MARK, SKILL, ULTIMATE,
        },
    },
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const PASSIVE: ModifierKey = ModifierKey::new("clara.back.passive");
const TEAM: ModifierKey = ModifierKey::new("clara.back.team");
const BOOST: ModifierKey = ModifierKey::new("clara.back.counter_bonus");
const LUCK: ModifierKey = ModifierKey::new("clara.back.luck");
const VULNERABLE: ModifierKey = ModifierKey::new("clara.back.vulnerability");
const DEFENSE: ModifierKey = ModifierKey::new("clara.back.defense");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
    }
}

fn set_charge(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    }
}

/// 敌方整次攻击结束后再检查剩余次数，群攻和多段命中共用一次入队。
fn counter_request() -> Effect {
    let charge = Expr::Variable { key: CHARGE.into() };
    Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::EnemyAttackHitFront,
                Condition::Compare {
                    left: charge.clone(),
                    comparison: Comparison::Greater,
                    right: n(0.),
                },
            ],
        },
        then_effects: vec![Effect::RequestCounterOnAllyAttacked {
            action: ENHANCED.into(),
            // 原攻击者失效时，从存活敌人中随机补选。
            on_invalid: CounterFallback::RandomEnemy,
            on_queued: vec![set_charge(Expr::Subtract {
                left: charge.into(),
                right: n(1.).into(),
            })],
        }],
        else_effects: vec![],
    }
}

fn hit(
    input: &CharacterBuild,
    ratio: f64,
    stance: f64,
    attack_type: AttackType,
    target: Target,
) -> Vec<Effect> {
    attack_hit(
        Element::Physical,
        target,
        attack_type,
        n(ratio),
        stance,
        input.break_damage.filter(|_| stance > 0.),
    )
}

fn group(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

/// 群伤循环次数随改造增加，标记追伤固定四段，按总弹数均摊。
fn skill(input: &CharacterBuild, ratio: f64, upgrades: &Upgrades) -> Action {
    let missiles = 4. + upgrades.extra;
    let marked = Effect::Conditional {
        condition: Condition::HasModifier {
            id: MARK.into(),
            target: ContextTarget,
        },
        then_effects: hit(
            input,
            ratio * missiles / 4.,
            0.,
            AttackType::Direct,
            ContextTarget,
        ),
        else_effects: vec![],
    };
    let mut effects = vec![
        Effect::Repeat {
            count: n(missiles),
            effects: hit(input, ratio, 2.5, AttackType::Direct, AllEnemies),
        },
        Effect::Repeat {
            count: n(4.),
            effects: vec![group(TargetArea::All, vec![marked])],
        },
        Effect::AttackFinish,
        Effect::RegenerateEnergy {
            amount: n(30.),
            target: SelfUnit,
        },
    ];
    // 两种减益在全部伤害结束后各施加一次。
    if upgrades.vulnerability > 0. {
        effects.push(apply(VULNERABLE, AllEnemies));
    }
    if upgrades.defense > 0. {
        effects.push(apply(DEFENSE, AllEnemies));
    }
    if input.eidolons == 0 {
        effects.push(remove(MARK, AllEnemies));
    }
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        effects,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

/// 后台终结技刷新四次强化反击，六魂另加两次。改造 2004 随后追加免费战技。
fn ultimate(input: &CharacterBuild, upgrades: &Upgrades, cost: f64) -> Action {
    let mut effects = vec![set_charge(n(if input.eidolons >= 6 { 6. } else { 4. }))];
    if upgrades.auto_skill {
        effects.push(Effect::RequestAreaSkill {
            action: SKILL.into(),
        });
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        effects,
        energy_cost: cost,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

/// 后台反击在伤害前叠加幸运一击增益，完成主目标和虚影伤害后挂标。
fn counter(input: &CharacterBuild, upgrades: &Upgrades, ratio: f64) -> Action {
    let mut effects = vec![apply(BOOST, SelfUnit)];
    if upgrades.luck > 0. {
        effects.push(apply(LUCK, SelfUnit));
    }
    if upgrades.energy > 0. {
        // 使用 AddValue，计入能量恢复效率。
        effects.push(Effect::RegenerateEnergy {
            amount: n(upgrades.energy),
            target: SelfUnit,
        });
    }
    // 虚影基础倍率并入主目标和相邻命中。各相邻目标再受一段，
    // 并从各自的位置向两侧扩散，允许中心目标再次受击。
    let extra = upgrades.coordinated;
    let insert = AttackType::Insert;
    effects.extend(hit(input, ratio + extra, 10., insert, AbilityTarget));
    let mut splash = hit(input, ratio * 0.5 + extra, 10., insert, ContextTarget);
    if extra > 0. {
        splash.extend(hit(input, extra, 10., insert, ContextTarget));
        splash.push(group(
            TargetArea::ContextSplash,
            hit(input, extra, 10., insert, ContextTarget),
        ));
    }
    effects.extend([
        group(TargetArea::Splash, splash),
        remove(BOOST, SelfUnit),
        apply(MARK, AbilityTarget),
        Effect::AttackFinish,
    ]);
    Action {
        id: ENHANCED.into(),
        kind: ActionKind::FollowUp,
        effects,
        energy_cost: 0.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

/// 后台由战斗事件自动施放群攻和终结技，强化反击按前台受击事件登记。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Clara requires 1 to 3 stars".into()),
    };
    let owner = scene.owner().to_owned();
    let base_strength = [200., 320., 2000.][i];
    scene.set_panel_base(Some(base_strength), Some(base_strength), 2.25, 0.1)?;
    if scene.has_ultimate_resource() {
        return Err(format!("conflicting Clara resources for {owner:?}"));
    }
    scene.set_variable(CHARGE, 0.)?;
    scene.set_automatic();
    // 4.8 后台默认攻击只参与选敌，群攻仍覆盖全体敌人。
    scene.prefer_common_attack(SKILL, Element::Physical, [0, 20], true);
    register(scene, MARK, status(vec![]))?;
    // Skill02 第四项是后台速度倍率，读取基本区后写入额外区。
    let mut passive = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            }
            .into(),
            right: n([0.6, 1., 1.4][i]).into(),
        },
    }];
    if input.eidolons >= 2 {
        passive.push(bonus(Property::AttackAddedRatio, 0.3));
    }
    let mut team = vec![];
    for rank in [3, 5] {
        if input.eidolons >= rank {
            let independent = Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus);
            passive.push(bonus(independent, 0.05));
            team.push(bonus(independent, 0.02));
        }
    }
    if input.eidolons >= 4 {
        team.push(bonus(Property::DamageReduction, 0.1));
    }
    register(scene, PASSIVE, status(passive))?;
    let mut opening = vec![apply(PASSIVE, SelfUnit)];
    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: owner.clone(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };
    if !team.is_empty() {
        register(scene, TEAM, status(team))?;
        opening.push(apply(TEAM, AllAllies));
        scene.add_triggers([
            trigger(
                BattleEvent::MemospriteEnter,
                None,
                vec![apply(TEAM, Target::EventTarget)],
            ),
            trigger(
                BattleEvent::Death,
                Some(&owner),
                vec![remove(TEAM, AllAllies)],
            ),
        ]);
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening.clone());
    scene.set_insert_ability_priority(ENHANCED.name(), InsertAbilityPriority::Attack);
    scene.add_triggers([
        trigger(BattleEvent::Revive, Some(&owner), opening),
        trigger(BattleEvent::AttackCompleted, None, vec![counter_request()]),
    ]);

    // GridFightTraitMazebuffS2 110000031–042。天命模组使用同一改造的二级参数。
    let upgrades = Upgrades::new(svarog);
    register(
        scene,
        BOOST,
        status(vec![bonus(
            Property::DamageBonus,
            [3., 3.75, 30.][i] + upgrades.counter_bonus,
        )]),
    )?;
    if upgrades.luck > 0. {
        register(
            scene,
            LUCK,
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 99,
                ..status(vec![bonus(
                    Property::CurrencyWars(CurrencyWarsProperty::LuckyHitDamage),
                    upgrades.luck,
                )])
            },
        )?;
    }
    if upgrades.vulnerability > 0. {
        register(
            scene,
            VULNERABLE,
            ModifierDefinition {
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: if upgrades.ultra { 4 } else { 2 },
                }),
                ..status(vec![bonus(Property::Vulnerability, upgrades.vulnerability)])
            },
        )?;
    }
    if upgrades.defense > 0. {
        register(
            scene,
            DEFENSE,
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: if upgrades.ultra { 6 } else { 3 },
                ..status(vec![bonus(
                    Property::DefenseReductionTaken,
                    upgrades.defense,
                )])
            },
        )?;
    }
    scene.set_actions(vec![
        skill(input, [1.6, 2., 16.][i], &upgrades),
        ultimate(input, &upgrades, scene.unit().max_energy),
        counter(input, &upgrades, [6., 7.5, 60.][i]),
    ]);
    Ok(())
}
