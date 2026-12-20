//! 4.7 S2 后台 110702。dfdfe3337 的 GridFightRoleStar、GridFightBackBESkillConfig、
//! GridFightBackRoleRank、GridFightRankAttachment、GridFightClaraEnhance。
//! 行号对应 BattleEvent_GridFight_S2_Klara_00_Ability.json，参数由同名 Config 绑定。
use super::clara_front::Upgrades;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const SKILL: &str = "clara.skill";
const ULTIMATE: &str = "clara.ultimate";
const COUNTER: &str = "clara.enhanced";
const MARK: &str = "clara.mark";
const CHARGE: &str = "clara.charge";
const PASSIVE: &str = "clara.back.passive";
const TEAM: &str = "clara.back.team";
const BOOST: &str = "clara.back.counter_bonus";
const LUCK: &str = "clara.back.luck";
const VULNERABLE: &str = "clara.back.vulnerability";
const DEFENSE: &str = "clara.back.defense";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(id: &str, target: Target) -> Effect {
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
        burn_ratio: None,
    }
}

fn bonus(property: Property, amount: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(amount),
    }
}

fn set_charge(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    }
}

fn counter_request() -> Effect {
    let charge = Expr::Variable { key: CHARGE.into() };
    Effect::Conditional {
        condition: Condition::Compare {
            left: charge.clone(),
            comparison: Comparison::Greater,
            right: n(0.),
        },
        then_effects: vec![Effect::RequestCounterOnAllyAttacked {
            action: COUNTER.into(),
            // 1969–2009。原攻击者失效时，从存活敌人中随机补选。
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
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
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

// 2558–2749。群伤循环次数随改造增加，标记追伤固定四段，按总弹数均摊。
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
    // 2753–2902。两种减益在全部伤害结束后各施加一次。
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

fn counter(input: &CharacterBuild, upgrades: &Upgrades, ratio: f64) -> Action {
    let mut effects = vec![apply(BOOST, SelfUnit)];
    if upgrades.luck > 0. {
        effects.push(apply(LUCK, SelfUnit));
    }
    if upgrades.energy > 0. {
        // 1286–1301 使用 AddValue，计入能量恢复效率。
        effects.push(Effect::RegenerateEnergy {
            amount: n(upgrades.energy),
            target: SelfUnit,
        });
    }
    // 1318–1546。虚影基础倍率并入主目标和相邻命中。各相邻目标再受一段，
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
        id: COUNTER.into(),
        kind: ActionKind::FollowUp,
        effects,
        energy_cost: 0.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    svarog: &SvarogBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Clara requires 1 to 3 stars".into()),
    };
    let unit = &mut scene.allies[index];
    let m = &mut scene.mechanics;
    let owner = &unit.id;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Clara panel")?;
    panel.front.base = [200., 320., 2000.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 2.25;
    panel.correction_per_eidolon = 0.1;
    let variables = m.dynamic_values.entry(owner.clone()).or_default();
    if m.ultimate_resources.contains_key(owner) || variables.contains_key(CHARGE) {
        return Err(format!("conflicting Clara resources for {owner:?}"));
    }
    variables.insert(CHARGE.into(), 0.);
    m.automatic_allies.insert(owner.clone());
    let mut register = |id: &str, definition| -> Result<(), String> {
        if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
            return Err(format!("conflicting Clara modifier {id:?}"));
        }
        m.modifier_definitions.insert(id.into(), definition);
        Ok(())
    };
    register(MARK, status(vec![]))?;
    // 191–210。Skill02 第四项是后台速度倍率，读取基本区后写入额外区。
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
        passive.push(bonus(
            Property::Bonus(Attribute::Attack),
            unit.stats.attack * 0.3,
        ));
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
    register(PASSIVE, status(passive))?;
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
        register(TEAM, status(team))?;
        opening.push(apply(TEAM, AllAllies));
        m.triggers.extend([
            trigger(
                BattleEvent::MemospriteEnter,
                None,
                vec![apply(TEAM, Target::EventTarget)],
            ),
            trigger(
                BattleEvent::Death,
                Some(owner),
                vec![remove(TEAM, AllAllies)],
            ),
        ]);
    }
    m.triggers.extend([
        trigger(BattleEvent::BattleStart, None, opening.clone()),
        trigger(BattleEvent::Revive, Some(owner), opening),
        trigger(
            BattleEvent::AfterFrontTargetAttacked,
            None,
            vec![counter_request()],
        ),
    ]);

    // GridFightTraitMazebuffS2 110000031–042。天命模组使用同一改造的二级参数。
    let upgrades = Upgrades::new(svarog);
    register(
        BOOST,
        status(vec![bonus(
            Property::DamageBonus,
            [3., 3.75, 30.][i] + upgrades.counter_bonus,
        )]),
    )?;
    if upgrades.luck > 0. {
        register(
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
    unit.actions = vec![
        skill(input, [1.6, 2., 16.][i], &upgrades),
        ultimate(input, &upgrades, unit.max_energy),
        counter(input, &upgrades, [6., 7.5, 60.][i]),
    ];
    Ok(())
}
