//! 爻光的结界与额外阿哈时刻在组装时登记。大吉大利在一组攻击完成后选取仍存活的受击者。
pub(crate) mod assembly;
mod generated_ai;
use crate::model::performers::{registration::*, Additional, AttackBonus, Panel, Values};
use crate::{
    content::characters::{
        attack_damage, attack_toughness, n, skill_growth_steps as growth,
        support::{change, grant, has, when},
    },
    content::prelude::*,
    elements::Element,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, StackMode, TickUnit},
};
use std::collections::BTreeMap;

pub(crate) const BASIC: ActionKey = ActionKey::new("yao_guang/basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("yao_guang/skill");
pub(crate) const ULT: ActionKey = ActionKey::new("yao_guang/ultimate");
pub(crate) const ELATION: ActionKey = ActionKey::new("yao_guang/elation");
pub(crate) const FIELD: ModifierKey = ModifierKey::new("yao_guang/field");
pub(crate) const WHISPER: ModifierKey = ModifierKey::new("yao_guang/whisper");
pub(crate) const FORTUNE: ActionKey = ActionKey::new("yao_guang/fortune");
const PEN: ModifierKey = ModifierKey::new("yao_guang/penetration");

/// 天赋在原攻击的存活目标里选人。耗点重选和命中全部目标各自决定次数与落点。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub(crate) enum FortuneTargets {
    #[default]
    RandomRepeatOnSpend,
    AllHit,
}

/// 需要在场景和回放中保存的监听条件。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub(crate) struct Reactions {
    pub fortune: FortuneTargets,
    pub passive_team_boost: bool,
    pub after_moment_energy: Option<f64>,
}

pub(crate) enum Refund {
    None,
    BeforeDamage,
    AfterDamage,
}

/// 动作与结界装配后保存在场景中。运行时直接执行生成的效果序列。
pub(crate) struct Skills {
    pub basic_energy: f64,
    pub field_turns: Option<u32>,
    pub field_gain: Option<f64>,
    pub opening_field: bool,
    pub refund: Refund,
    pub borrow: f64,
}

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct YaoGuang {
    pub(crate) owner: UnitId,
    pub(crate) ally_elements: BTreeMap<UnitId, Element>,
    pub(crate) rank: u8,
    pub(crate) reactions: Reactions,
    /// 后台心灵感应使用阿哈二魂档。升格状态在附伤和终结技各自结算时判断。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(crate) enhanced_manifold: bool,
    pub(crate) field_share: f64,
    pub(crate) axis_speed: f64,
    pub(crate) basic: f64,
    pub(crate) splash: f64,
    pub(crate) field_points: f64,
    pub(crate) ultimate_points: f64,
    pub(crate) fixed_points: f64,
    pub(crate) penetration: f64,
    pub(crate) talent: f64,
    pub(crate) crit_damage: f64,
    pub(crate) own_elation: f64,
    pub(crate) group: f64,
    pub(crate) bounce: f64,
    pub(crate) vulnerability: f64,
    speed_trace: bool,
    extend: bool,
}

impl YaoGuang {
    /// 心灵感应只提高大吉大利的原倍率，普通欢愉技的群攻与弹射独立结算。
    fn fortune_multiplier(&self, promoted: bool) -> f64 {
        match (promoted, self.enhanced_manifold) {
            (false, _) => 1.,
            (true, false) => 1.2,
            (true, true) => 1.4,
        }
    }

    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let l = b.levels;
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let basic = 0.15 + 0.03 * f64::from(l.basic + e3 - 1);
        let scale = |level| 0.1 + 0.01 * growth(level);
        let bounce = scale(l.elation + e3 + e5);
        Self {
            owner: b.owner,
            rank: b.eidolons,
            basic: 3. * basic,
            splash: basic,
            field_share: scale(l.skill + 2 * e3),
            field_points: 3.,
            ultimate_points: 5.,
            fixed_points: if b.eidolons >= 1 { 40. } else { 20. },
            penetration: scale(l.ultimate + 2 * e5),
            talent: scale(l.talent + 2 * e5),
            group: 5. * bounce,
            bounce,
            vulnerability: 0.16,
            speed_trace: b.traces.b1,
            crit_damage: if b.traces.b2 { 0.6 } else { 0. },
            extend: b.traces.b3,
            ally_elements: BTreeMap::new(),
            reactions: Reactions::default(),
            enhanced_manifold: false,
            axis_speed: 0.,
            own_elation: 0.,
        }
    }

    pub(crate) fn elation_rules(&self, borrow: f64) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: u8::from(self.extend),
            borrow,
            fixed_punchlines: self.fixed_points,
            merrymaking: 0., // 六魂由全队欢愉伤害共用。
            aha_speed_bonus: self.axis_speed,
        }
    }
}

/// 大吉大利按完整攻击触发，消耗战技点时的第二次附伤沿用同一倍率。
impl AttackBonus for YaoGuang {
    fn additional(
        &self,
        attacker: UnitId,
        banger: f64,
        spent_sp: bool,
        promoted: &dyn Fn() -> bool,
    ) -> Option<Additional> {
        if banger <= 0. {
            return None;
        }
        let (repeats, all_targets) = match self.reactions.fortune {
            FortuneTargets::RandomRepeatOnSpend => (1 + u8::from(spent_sp), false),
            FortuneTargets::AllHit => (1, true),
        };
        Some(Additional {
            action: FORTUNE.name(),
            element: *self.ally_elements.get(&attacker)?,
            ratio: self.talent * self.fortune_multiplier(promoted()),
            repeats,
            all_targets,
        })
    }

    fn damage(
        &self,
        hit: &Additional,
        level: f64,
        multiplier: f64,
        attacker: f64,
        owner: f64,
    ) -> f64 {
        level * hit.ratio * multiplier * (1. + attacker.max(owner))
    }
}

/// 结界的团队增益。刷新和移除由持有者身上的同名修饰器决定。
struct DivinationField;

impl DivinationField {
    /// 普通模式二魂随结界生效。货币战争二魂常驻，结界只负责分享欢愉度。
    fn register(kit: &YaoGuang, rules: &mut Vec<Rule<'_>>) {
        let enhanced = kit.rank >= 2 && !kit.reactions.passive_team_boost;
        let team = enhanced.then_some(&TeamBoost as &dyn Bonus);
        rules.push(Rule::Field(
            FIELD.name(),
            Attribute::Elation,
            kit.field_share,
            team,
        ));
        if enhanced {
            rules.push(Rule::Field(FIELD.name(), Attribute::Speed, 0., team));
        }
    }
}

/// 二魂团队增量。玩法改变其生效条件，两个模式共用相同的数值。
struct TeamBoost;

impl Bonus for TeamBoost {
    fn bonus(&self, stat: Attribute, p: Panel, _: &dyn Values) -> f64 {
        match stat {
            Attribute::Speed => p.base_speed * 0.12,
            Attribute::Elation => 0.16,
            _ => 0.,
        }
    }
}

impl YaoGuang {
    /// 常驻面板、完整攻击附伤与结界分别登记。团队速度需要追踪到结界移除之后。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = vec![
            Rule::Attribute(Attribute::CritDamage, Scope::Allies, self),
            Rule::Attribute(Attribute::Elation, Scope::Allies, self),
            Rule::AttackBonus(self),
        ];
        DivinationField::register(self, &mut rules);
        if self.rank >= 1 {
            rules.push(Rule::DefenseIgnore(0.2));
        }
        if self.rank >= 2 {
            if self.reactions.passive_team_boost {
                rules.push(Rule::Attribute(Attribute::Speed, Scope::Allies, &TeamBoost));
            }
            rules.push(Rule::TeamSpeed);
        }
        if self.rank >= 4 {
            rules.push(Rule::ExtraMultiplier(1.5));
        }
        if self.rank >= 6 {
            rules.push(Rule::TeamMerrymaking(0.25));
        }
        if let Some(energy) = self.reactions.after_moment_energy {
            rules.push(Rule::AfterMoment(energy));
        }
        Registration {
            base: ELATION.name(),
            counters: None,
            rules,
        }
    }
}
impl Bonus for YaoGuang {
    fn bonus(&self, stat: Attribute, panel: Panel, values: &dyn Values) -> f64 {
        let Panel { own, speed, .. } = panel;
        match stat {
            Attribute::CritDamage if own => self.crit_damage,
            Attribute::Elation => {
                let mut value = if self.reactions.passive_team_boost && self.rank >= 2 {
                    TeamBoost.bonus(stat, panel, values)
                } else {
                    0.
                };
                if own {
                    value += self.own_elation;
                    if self.speed_trace && speed >= 120. {
                        value += 0.3 + (speed - 120.).floor().min(200.) * 0.01;
                    }
                }
                value
            }
            _ => 0.,
        }
    }
}

fn hit(b: &CharacterBuild, target: Target, ratio: f64, stance: f64, elation: bool) -> Vec<Effect> {
    let element = Element::Physical;
    let mut effects = vec![if elation {
        Effect::ElationDamage {
            element,
            ratio,
            target,
        }
    } else {
        attack_damage(element, target, AttackType::Direct, n(ratio))
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(attack_toughness(element, target, stance, break_damage));
    }
    effects
}

fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: if kind == ActionKind::Ultimate {
            180.
        } else {
            0.
        },
        effects,
    }
}

fn performance(b: &CharacterBuild, kit: &YaoGuang, refund: Refund) -> Action {
    let factor = if kit.rank >= 6 { 2. } else { 1. };
    let mut effects = vec![grant(WHISPER, Target::AllEnemies)];
    let recover = Effect::SkillPoints { amount: n(1.) };
    if matches!(refund, Refund::BeforeDamage) {
        effects.push(recover.clone());
    }
    effects.extend(hit(b, Target::AllEnemies, kit.group * factor, 20., true));
    effects.push(Effect::Repeat {
        count: n(5.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: hit(b, Target::ContextTarget, kit.bounce * factor, 5., true),
        }],
    });
    if matches!(refund, Refund::AfterDamage) {
        effects.push(recover);
    }
    action(ELATION, ActionKind::Elation, 5., effects)
}

/// 升格期间施放终结技后固定回能，两档均获得十点爽点。
fn ultimate(kit: &YaoGuang) -> Action {
    action(
        ULT,
        ActionKind::Ultimate,
        5.,
        vec![
            Effect::GainPunchlines {
                amount: kit.ultimate_points,
            },
            grant(PEN, Target::AllAllies),
            Effect::ExtraMoment {
                punchlines: kit.fixed_points,
            },
            Effect::Conditional {
                condition: Condition::ElationPromoted,
                then_effects: vec![
                    Effect::DynamicEnergy {
                        amount: n(if kit.enhanced_manifold { 30. } else { 12. }),
                        target: Target::SelfUnit,
                    },
                    Effect::GainPunchlines { amount: 10. },
                ],
                else_effects: vec![],
            },
        ],
    )
}

/// 普攻四段共用选定的主目标，每段分别结算中心和相邻目标的削韧。
fn basic(b: &CharacterBuild, kit: &YaoGuang, energy: f64) -> Action {
    let mut effects = Vec::new();
    for _ in 0..4 {
        effects.extend(hit(b, Target::AbilityTarget, kit.basic / 4., 2.5, false));
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Splash,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: hit(b, Target::ContextTarget, kit.splash / 4., 1.25, false),
        });
    }
    effects.push(when(
        has(FIELD, Target::SelfUnit),
        vec![Effect::GainPunchlines {
            amount: kit.field_points,
        }],
    ));
    action(BASIC, ActionKind::Basic, energy, effects)
}

fn statuses(
    scene: &mut CharacterSetup<'_>,
    kit: &YaoGuang,
    field_turns: Option<u32>,
) -> Result<(), String> {
    let turns = |event, ticks| Lifetime {
        event,
        unit: if event == BattleEvent::TurnStart {
            TickUnit::Source
        } else {
            TickUnit::Owner
        },
        ticks,
    };
    for (id, lifetime, properties) in [
        (
            FIELD,
            field_turns.map(|ticks| turns(BattleEvent::TurnStart, ticks)),
            vec![],
        ),
        (
            PEN,
            Some(turns(BattleEvent::TurnEnd, 3)),
            vec![change(
                Property::Bonus(Attribute::ResistancePenetration),
                kit.penetration,
            )],
        ),
        (
            WHISPER,
            Some(turns(BattleEvent::TurnEnd, 3)),
            vec![change(Property::Vulnerability, kit.vulnerability)],
        ),
    ] {
        scene
            .register_modifier(
                id.name(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceGlobal,
                    max_stacks: 1,
                    lifetime,
                    properties,
                },
                None,
            )
            .map_err(|id| format!("duplicate modifier {id}"))?;
    }
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: &YaoGuang,
    skills: Skills,
) -> Result<(), String> {
    scene.ensure_base_speed(101.);
    statuses(scene, kit, skills.field_turns)?;

    let mut field = vec![grant(FIELD, Target::AllAllies)];
    if let Some(amount) = skills.field_gain {
        field.push(Effect::GainPunchlines { amount });
    }
    // 结界存在时 CheckCasterBuff 乘零，消失后战技重新优先，仍须检查留点。
    scene.auto_skip_with_modifier(SKILL.name(), FIELD.name());
    let basic_key = BASIC;
    let back = scene.row() == BattleRow::Back;
    if back {
        scene.auto_precheck(&[], &[basic_key], true);
    } else {
        generated_ai::install(scene, basic_key, SKILL);
    }
    scene.register_blast(
        basic_key,
        Element::Physical,
        generated_ai::BASIC_WEIGHTS,
        back,
        SingleAttackScoring::HealthWithNeighborFactor {
            strength: generated_ai::STRENGTH,
        },
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    if skills.opening_field {
        scene.add_opening(
            priority::EnterBattle::CharacterInsert,
            vec![Effect::RequestAreaSkill {
                action: SKILL.into(),
            }],
        );
    }
    scene.set_actions(vec![
        action(SKILL, ActionKind::Skill, 30., field),
        basic(b, kit, skills.basic_energy),
        ultimate(kit),
        performance(b, kit, skills.refund),
    ]);

    Ok(())
}
