//! 忘归人通过狐祈让队友跨弱点削韧，并为击破后的敌人提供额外韧性。

mod generated_ai;
use crate::{
    content::characters::{attack_damage, attack_hit, n, skill_growth_steps, support::*},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit, TeamAuraRecipients};

const BASIC: ActionKey = ActionKey::new("fugue.basic");
const ENHANCED: ActionKey = ActionKey::new("fugue.enhanced_basic");
const SKILL: ActionKey = ActionKey::new("fugue.skill");
const ULTIMATE: ActionKey = ActionKey::new("fugue.ultimate");
const TORRID: ModifierKey = ModifierKey::new("fugue.torrid");
const PRAYER: ModifierKey = ModifierKey::new("fugue.foxian_prayer");
const DEFENSE: ModifierKey = ModifierKey::new("fugue.defense_down");
const CLOUD: ModifierKey = ModifierKey::new("fugue.cloudflame");
const SUPER: ModifierKey = ModifierKey::new("fugue.super_break");
const FRAGILE: ModifierKey = ModifierKey::new("fugue.break_vulnerability");
const PERSONAL: ModifierKey = ModifierKey::new("fugue.personal");
const GIFT: ModifierKey = ModifierKey::new("fugue.break_effect");
const COUNT: VariableKey = VariableKey::new(0, "fugue.enhanced_count");

/// 装配时选定的前后台技能参数。
pub(crate) struct Kit {
    pub enhanced: f64,
    pub effect: f64,
    pub defense: f64,
    pub super_break: f64,
    pub cloud: f64,
    pub reduction: f64,
    pub vulnerability: f64,
    pub back: bool,
}

impl Kit {
    /// 按角色技能等级生成本体参数。
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let skill = skill_growth_steps(b.levels.skill + 2 * e3);
        let talent = skill_growth_steps(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
        Self {
            enhanced: 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1),
            effect: 0.15 + 0.015 * skill,
            defense: 0.08 + 0.01 * skill,
            super_break: 0.5 + 0.05 * talent,
            cloud: 0.4,
            reduction: 0.,
            vulnerability: 0.,
            back: false,
        }
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
    max_stacks: u32,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                properties,
                lifetime,
                max_stacks,
                stack_mode: if max_stacks == 1 {
                    StackMode::ReplaceBySource
                } else {
                    StackMode::AddBySource
                },
            },
            status,
        )
        .map_err(|id| format!("conflicting Fugue modifier {id}"))
}

fn two_turns() -> Option<Lifetime> {
    Some(Lifetime {
        unit: TickUnit::Owner,
        event: BattleEvent::TurnEnd,
        ticks: 2,
    })
}

fn on_owner(scene: &mut CharacterSetup<'_>, event: BattleEvent, effects: Vec<Effect>) {
    let owner = scene.owner();
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, effects)
    });
}

/// 登记狐祈的受益范围、削韧比例和攻击减防。
fn prayer(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, kit: &Kit) -> Result<(), String> {
    let boosted = kit.back && b.eidolons >= 6;
    let mut properties = vec![
        change(
            Property::Bonus(Attribute::BreakEffect),
            kit.effect + if boosted { 0.3 } else { 0. },
        ),
        change(
            Property::IgnoreWeaknessRatio,
            if boosted { 0.8 } else { 0.5 },
        ),
    ];
    if b.eidolons >= 1 {
        properties.push(change(Property::BreakEfficiency, 0.5));
    }
    if b.eidolons >= 4 {
        properties.push(change(Property::BreakDamageBonus, 0.2));
    }
    let duration = (!kit.back).then_some(Lifetime {
        unit: TickUnit::Source,
        event: BattleEvent::TurnStart,
        ticks: 3,
    });
    register(scene, TORRID, vec![], duration, 1, None)?;
    register(scene, PRAYER, properties, None, 1, None)?;
    if !kit.back {
        on_owner(
            scene,
            BattleEvent::TurnStart,
            vec![when(
                Condition::Not {
                    condition: Box::new(has(TORRID, SelfUnit)),
                },
                vec![revoke(PRAYER)],
            )],
        );
    }
    register(
        scene,
        DEFENSE,
        vec![change(Property::DefenseReductionTaken, kit.defense)],
        two_turns(),
        1,
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: Some(Chance::Base(1.)),
        }),
    )?;
    scene.add_modifier_trigger(
        PRAYER.name(),
        ModifierTrigger {
            event: BattleEvent::BeforeGroupHit,
            effects: vec![grant(DEFENSE, EventTarget)],
        },
    )?;
    if !kit.back && b.eidolons < 6 {
        for event in [BattleEvent::Death, BattleEvent::MemospriteExit] {
            scene.add_trigger(Trigger::new(
                b.owner,
                event,
                vec![when(
                    Condition::Compare {
                        left: Expr::ModifierStacks {
                            id: PRAYER.into(),
                            target: EventTarget,
                        },
                        comparison: Comparison::Greater,
                        right: n(0.),
                    },
                    vec![revoke(TORRID), revoke(PRAYER)],
                )],
            ));
        }
    }
    Ok(())
}

/// 按入场、阵亡和复活事件维护敌方虚韧性与我方超击破来源。
fn talent(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, kit: &Kit) -> Result<(), String> {
    let mut enemy = vec![change(Property::ExoToughnessRatio, kit.cloud)];
    if kit.vulnerability > 0. {
        enemy.push(change(Property::ExoToughnessReduction, kit.reduction));
        register(
            scene,
            FRAGILE,
            vec![change(Property::BreakVulnerability, kit.vulnerability)],
            None,
            4,
            None,
        )?;
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::ExoBreak,
            vec![grant(FRAGILE, EventTarget)],
        ));
    }
    register(scene, CLOUD, enemy, None, 1, None)?;
    register(
        scene,
        SUPER,
        vec![change(Property::TeamSuperBreak, kit.super_break)],
        None,
        1,
        None,
    )?;
    let mut personal = vec![];
    if b.eidolons >= 6 {
        personal.push(change(Property::BreakEfficiency, 0.5));
    }
    if !kit.back && b.traces.b2 {
        personal.push(change(Property::Bonus(Attribute::BreakEffect), 0.3));
    }
    let mut deploy = vec![
        grant(SUPER, TeamAuraRecipients),
        grant(CLOUD, Target::EnemyAuraRecipients),
    ];
    if !personal.is_empty() {
        register(scene, PERSONAL, personal, None, 1, None)?;
        deploy.push(grant(PERSONAL, SelfUnit));
    }
    if kit.back {
        deploy.extend([grant(TORRID, SelfUnit), grant(PRAYER, TeamAuraRecipients)]);
    }
    scene.add_opening(priority::EnterBattle::BeforeBattle, deploy.clone());
    for event in [BattleEvent::EnemyEntered, BattleEvent::EnemyPhaseChanged] {
        scene.add_trigger(Trigger::new(
            b.owner,
            event,
            vec![grant(CLOUD, EventTarget)],
        ));
    }
    let mut enter = vec![grant(SUPER, EventTarget)];
    if kit.back || b.eidolons >= 6 {
        enter.push(when(
            has(TORRID, SelfUnit),
            vec![grant(PRAYER, EventTarget)],
        ));
    }
    for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
        scene.add_trigger(Trigger::new(
            b.owner,
            event,
            vec![when(Condition::EventTargetInTeam, enter.clone())],
        ));
    }
    on_owner(
        scene,
        BattleEvent::Death,
        vec![revoke(CLOUD), revoke(SUPER), revoke(TORRID), revoke(PRAYER)],
    );
    on_owner(scene, BattleEvent::Revive, deploy);
    Ok(())
}

/// 击破时按忘归人的击破特攻选择队友加成档位。
fn before_break(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    const VALUE: VariableKey = VariableKey::new(0, "fugue.trace_value");
    scene.set_variable(VALUE, 0.)?;
    register(
        scene,
        GIFT,
        vec![PropertyChange {
            property: Property::Bonus(Attribute::BreakEffect),
            value: VALUE.read_or(0.),
        }],
        two_turns(),
        2,
        None,
    )?;
    let effect = Expr::Add {
        left: n(b.break_damage.map_or(0., |p| p.break_effect)).into(),
        right: Expr::Attribute {
            stat: Attribute::BreakEffect,
            read: Read::Total,
        }
        .into(),
    };
    let select = Effect::Conditional {
        condition: Condition::Compare {
            left: effect,
            comparison: Comparison::GreaterEqual,
            right: n(2.2),
        },
        then_effects: vec![VALUE.set(n(0.18))],
        else_effects: vec![VALUE.set(n(0.06))],
    };
    let grant_team = Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![grant(GIFT, ContextTarget)],
    };
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::BeforeBreak,
        vec![when(
            Condition::AlliedSource { row: None },
            vec![select, grant_team],
        )],
    ));
    Ok(())
}

fn advance() -> Effect {
    Effect::Advance {
        target: Target::AllAllies,
        fraction: 0.24,
    }
}

fn after_skill(scene: &mut CharacterSetup<'_>, key: ActionKey, effects: Vec<Effect>, uses: u32) {
    let owner = scene.owner();
    scene.add_trigger(Trigger {
        action: Some(key.into()),
        subject: Some(owner.into()),
        uses,
        ..Trigger::new(owner, BattleEvent::ActionEnd, effects)
    });
}

/// 登记秘技、首次施放战技和击破时触发的效果。
fn traces(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    if b.technique {
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![
                Effect::Advance {
                    target: SelfUnit,
                    fraction: 0.4,
                },
                grant(DEFENSE, AllEnemies),
            ],
        );
    }
    if b.traces.b2 {
        after_skill(scene, SKILL, vec![Effect::SkillPoints { amount: n(1.) }], 1);
    }
    if b.traces.b3 {
        before_break(scene, b)?;
    }
    let mut effects = vec![];
    if b.traces.b1 {
        effects.push(Effect::Advance {
            target: EventTarget,
            fraction: -0.15,
        });
    }
    if b.eidolons >= 2 {
        effects.push(Effect::RegenerateEnergy {
            amount: n(3.),
            target: SelfUnit,
        });
        after_skill(scene, ULTIMATE, vec![advance()], 0);
    }
    if !effects.is_empty() {
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::Break,
            vec![when(Condition::AlliedSource { row: None }, effects)],
        ));
    }
    Ok(())
}

/// 构造命中主目标及相邻敌人的强化普攻。
fn enhanced(b: &CharacterBuild, kit: &Kit) -> Action {
    let mut effects = attack_hit(
        Element::Fire,
        AbilityTarget,
        AttackType::Direct,
        n(kit.enhanced),
        10.,
        b.break_damage,
    );
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: attack_hit(
            Element::Fire,
            ContextTarget,
            AttackType::Direct,
            n(kit.enhanced * 0.5),
            5.,
            b.break_damage,
        ),
    });
    Action {
        id: ENHANCED.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: u8::from(!kit.back),
        energy_cost: 0.,
        energy_gain: if kit.back { 0. } else { 20. },
        effects,
    }
}

/// 构造无视弱点属性的多段全体攻击。
fn ultimate(b: &CharacterBuild) -> Action {
    let level = b.levels.ultimate + 2 * u8::from(b.eidolons >= 5);
    let ratio = 1. + 0.1 * skill_growth_steps(level);
    let mut effects = Vec::with_capacity(5);
    for weight in [0.6, 0.1, 0.1, 0.1, 0.1] {
        let mut hit = vec![attack_damage(
            Element::Fire,
            AllEnemies,
            AttackType::Ultimate,
            n(weight * ratio),
        )];
        if let Some(break_damage) = b.break_damage {
            hit.push(Effect::ElementalToughness {
                amount: weight * 20.,
                element: Element::Fire,
                ignore_weakness: 1.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target: AllEnemies,
            });
        }
        effects.push(Effect::AttackSegment { effects: hit });
    }
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 130.,
        energy_gain: 5.,
        effects,
    }
}

/// 用炽灼状态切换普攻，并按组装时的击破特攻与输出权重设置自动战技偏好。
fn front(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    traces(scene, b)?;
    for (key, active) in [(BASIC, false), (ENHANCED, true)] {
        if !scene.require_action_modifier(key.name(), TORRID.name(), active) {
            return Err(format!("conflicting Fugue action {}", key.name()));
        }
    }
    let weights = scene
        .participants()
        .map(|(_, unit)| {
            let effect = team
                .break_profiles
                .get(&unit.id)
                .map_or(0., |p| p.break_effect);
            let carry = team
                .input
                .scores
                .get(&unit.id)
                .map_or(0., |s| s.damage_carry);
            (unit.id, generated_ai::ally(effect, carry))
        })
        .collect();
    scene.set_ally_preference(SKILL, weights, None);
    generated_ai::install(scene, SKILL);
    scene.auto_skip_with_modifier(SKILL.name(), TORRID.name());
    scene.prefer_common_attack(BASIC, Element::Fire, generated_ai::BASIC_WEIGHTS, false);
    scene.prefer_weighted_blast(ENHANCED, Element::Fire, generated_ai::ENHANCED_WEIGHTS);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    let recipient = if b.eidolons >= 6 {
        TeamAuraRecipients
    } else {
        AbilityTarget
    };
    let skill = Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: vec![
            revoke(PRAYER),
            grant(TORRID, SelfUnit),
            grant(PRAYER, recipient),
        ],
    };
    let basic = Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects: attack_hit(
            Element::Fire,
            AbilityTarget,
            AttackType::Direct,
            n(kit.enhanced),
            10.,
            b.break_damage,
        ),
    };
    scene.set_actions(vec![skill, basic, enhanced(b, kit), ultimate(b)]);
    Ok(())
}

/// 后台持续使用强化普攻，二魂每两次强化普攻推进全队行动。
fn back(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, kit: &Kit) -> Result<(), String> {
    scene.set_automatic();
    scene.auto_precheck(&[], &[ENHANCED], false);
    scene.register_blast(
        ENHANCED,
        Element::Fire,
        generated_ai::BACK_WEIGHTS,
        true,
        SingleAttackScoring::Health,
    );
    if b.eidolons >= 2 {
        scene.set_variable(COUNT, 0.)?;
        let trigger = Effect::Conditional {
            condition: Condition::Compare {
                left: COUNT.read_or(0.),
                comparison: Comparison::Equal,
                right: n(1.),
            },
            then_effects: vec![COUNT.set(n(0.)), advance()],
            else_effects: vec![COUNT.set(n(1.))],
        };
        after_skill(scene, ENHANCED, vec![trigger], 0);
    }
    scene.set_actions(vec![enhanced(b, kit)]);
    Ok(())
}

impl Kit {
    /// 先登记狐祈和天赋，再按站位登记可用动作。
    pub(crate) fn install(
        self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        prayer(scene, b, &self)?;
        talent(scene, b, &self)?;
        if self.back {
            back(scene, b, &self)
        } else {
            front(scene, b, team, &self)
        }
    }
}

/// 安装忘归人本体的技能和天赋。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    Kit::base(b).install(scene, b, team)
}
