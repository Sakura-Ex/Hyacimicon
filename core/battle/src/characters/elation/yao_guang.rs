//! 4.7 AvatarSkillConfig 150201–04、150207、150220、150229 与 Avatar_YaoGuang_00_Ability。
pub(crate) mod assembly;
#[expect(deprecated, reason = "爻光沿用旧欢愉监听接口")]
use super::runtime::{Additional, AttackBonus, Panel, Performer, Support, Values};
use crate::{
    characters::{attack_damage, attack_toughness, n, skill_growth_steps as growth},
    elements::Element,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;

pub(crate) const BASIC: &str = "yao_guang/basic";
pub(crate) const SKILL: &str = "yao_guang/skill";
pub(crate) const ULT: &str = "yao_guang/ultimate";
pub(crate) const ELATION: &str = "yao_guang/elation";
pub(crate) const FIELD: &str = "yao_guang/field";
pub(crate) const WHISPER: &str = "yao_guang/whisper";
pub(crate) const FORTUNE: &str = "yao_guang/fortune";
const PEN: &str = "yao_guang/penetration";

#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct YaoGuang {
    pub(crate) owner: String,
    pub(crate) ally_elements: BTreeMap<String, Element>,
    pub(crate) rank: u8,
    pub(crate) war: bool,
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
    pub(crate) recover_sp: bool,
    speed_trace: bool,
    extend: bool,
}

impl YaoGuang {
    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let l = b.levels;
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let basic = 0.15 + 0.03 * f64::from(l.basic + e3 - 1);
        let scale = |level| 0.1 + 0.01 * growth(level);
        let bounce = scale(l.elation + e3 + e5);
        Self {
            owner: b.owner.clone(),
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
            recover_sp: b.traces.b2,
            extend: b.traces.b3,
            ..Self::default()
        }
    }

    pub(crate) fn elation_rules(&self) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: u8::from(self.extend),
            borrow: if self.war { 1. } else { 0. },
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
        attacker: &str,
        banger: f64,
        spent_sp: bool,
        promoted: &dyn Fn() -> bool,
    ) -> Option<Additional> {
        if banger <= 0. {
            return None;
        }
        Some(Additional {
            action: FORTUNE,
            element: *self.ally_elements.get(attacker)?,
            ratio: self.talent * if promoted() { 1.2 } else { 1. },
            repeats: 1 + u8::from(!self.war && spent_sp),
            all_targets: self.war,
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

#[expect(deprecated, reason = "爻光保留既有欢愉监听实现")]
impl Performer for YaoGuang {
    fn base(&self) -> &'static str {
        ELATION
    }

    fn field(&self) -> Option<&'static str> {
        Some(FIELD)
    }

    fn field_share(&self, stat: Attribute, active: bool) -> f64 {
        if active && stat == Attribute::Elation {
            self.field_share
        } else {
            0.
        }
    }

    fn attack_bonus(&self) -> Option<&dyn AttackBonus> {
        Some(self)
    }

    fn support(&self) -> Support {
        Support {
            grants_team_speed: self.rank >= 2,
            elation_defense_ignore: if self.rank >= 1 { 0.2 } else { 0. },
            extra_moment_multiplier: if self.rank >= 4 { 1.5 } else { 1. },
            team_merrymaking: if self.rank >= 6 { 0.25 } else { 0. },
            ..Support::default()
        }
    }

    fn affects(&self, stat: Attribute) -> bool {
        matches!(
            stat,
            Attribute::Speed | Attribute::CritDamage | Attribute::Elation
        )
    }

    fn bonus(&self, stat: Attribute, panel: Panel, _values: &dyn Values) -> f64 {
        let Panel {
            own,
            speed,
            base_speed,
            field_active,
            grants_team_speed,
            ..
        } = panel;
        let e2 = grants_team_speed && (field_active || self.war);
        match stat {
            Attribute::Speed if e2 => base_speed * 0.12,
            Attribute::CritDamage if own => self.crit_damage,
            Attribute::Elation => {
                let mut value = if e2 { 0.16 } else { 0. };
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

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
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

fn action(id: &str, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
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

fn performance(b: &CharacterBuild, kit: &YaoGuang) -> Action {
    let factor = if kit.rank >= 6 { 2. } else { 1. };
    let mut effects = vec![apply(WHISPER, Target::AllEnemies)];
    let recover = Effect::SkillPoints { amount: n(1.) };
    if kit.war {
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
    if !kit.war && kit.recover_sp {
        effects.push(recover);
    }
    action(ELATION, ActionKind::Elation, 5., effects)
}

fn ultimate(kit: &YaoGuang) -> Action {
    action(
        ULT,
        ActionKind::Ultimate,
        5.,
        vec![
            Effect::GainPunchlines {
                amount: kit.ultimate_points,
            },
            apply(PEN, Target::AllAllies),
            Effect::ExtraMoment {
                punchlines: kit.fixed_points,
            },
            Effect::Conditional {
                condition: Condition::ElationPromoted,
                then_effects: vec![
                    Effect::DynamicEnergy {
                        amount: n(12.),
                        target: Target::SelfUnit,
                    },
                    Effect::GainPunchlines { amount: 10. },
                ],
                else_effects: vec![],
            },
        ],
    )
}

fn basic(b: &CharacterBuild, kit: &YaoGuang) -> Action {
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
    effects.push(Effect::Conditional {
        condition: Condition::HasModifier {
            id: FIELD.into(),
            target: Target::SelfUnit,
        },
        then_effects: vec![Effect::GainPunchlines {
            amount: kit.field_points,
        }],
        else_effects: vec![],
    });
    action(
        BASIC,
        ActionKind::Basic,
        if kit.war { 20. } else { 30. },
        effects,
    )
}

fn statuses(scene: &mut CharacterSetup<'_>, kit: &YaoGuang) -> Result<(), String> {
    let turns = |event| {
        Some(Lifetime {
            event,
            unit: if event == BattleEvent::TurnStart {
                TickUnit::Source
            } else {
                TickUnit::Owner
            },
            ticks: 3,
        })
    };
    let bonus = |property, value| {
        vec![PropertyChange {
            property,
            value: n(value),
        }]
    };
    for (id, lifetime, properties) in [
        (
            FIELD,
            if kit.war {
                None
            } else {
                turns(BattleEvent::TurnStart)
            },
            vec![],
        ),
        (
            PEN,
            turns(BattleEvent::TurnEnd),
            bonus(
                Property::Bonus(Attribute::ResistancePenetration),
                kit.penetration,
            ),
        ),
        (
            WHISPER,
            turns(BattleEvent::TurnEnd),
            bonus(Property::Vulnerability, kit.vulnerability),
        ),
    ] {
        scene
            .register_modifier(
                id,
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceGlobal,
                    max_stacks: 1,
                    burn_ratio: None,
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
) -> Result<(), String> {
    scene.ensure_base_speed(101.);
    statuses(scene, kit)?;
    let mut actions = vec![];
    let mut field = vec![apply(FIELD, Target::AllAllies)];
    if !kit.war {
        field.push(Effect::GainPunchlines {
            amount: kit.field_points,
        });
    }
    actions.push(action(SKILL, ActionKind::Skill, 30., field));
    scene.auto_skip_with_modifier(SKILL, FIELD);
    if kit.war || b.technique {
        scene.add_trigger(Trigger {
            owner: scene.owner().into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::RequestAreaSkill {
                action: SKILL.into(),
            }],
        });
    }
    actions.extend([basic(b, kit), ultimate(kit), performance(b, kit)]);
    scene.set_actions(actions);
    Ok(())
}
