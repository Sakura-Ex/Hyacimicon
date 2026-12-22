//! 罗刹。4.7 AvatarSkillConfig 120301–04、AvatarRankConfig、AvatarSkillTreeConfig
//! 及 Avatar_Luocha_00_Ability。玩法替换在 currency_wars 中组装。
use crate::{
    characters::{n, set},
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit,
};

const STACKS: &str = "luocha.stacks";
const FIELD: &str = "luocha.field_turns";
const CD: &str = "luocha.cooldown";
const AURA: &str = "luocha.field";
const FATIGUE: &str = "luocha.fatigue";
const RES: &str = "luocha.resistance";
const CONTROL: &str = "luocha.control_res";
const HEAL: &str = "luocha.healing";
const HOLD: &str = "luocha.hold_skill";
const SKILL: &str = "luocha.skill";
const EMERGENCY: &str = "luocha.emergency";

fn read(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn mul(left: Expr, right: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(right).into(),
    }
}
fn active(key: &str) -> Condition {
    Condition::Compare {
        left: read(key),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}
fn not(c: Condition) -> Condition {
    Condition::Not {
        condition: c.into(),
    }
}
fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}
fn half(target: Target, comparison: Comparison) -> Condition {
    let hp = |field| Expr::TargetHealth { target, field };
    Condition::Compare {
        left: hp(TargetHealthField::Hp),
        comparison,
        right: mul(hp(TargetHealthField::MaxHp), 0.5),
    }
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
fn define(m: &mut Mechanics, id: &str, properties: Vec<(Property, f64)>) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Luocha modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties: properties
                .into_iter()
                .map(|(property, v)| PropertyChange {
                    property,
                    value: n(v),
                })
                .collect(),
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
            burn_ratio: None,
            lifetime: (id == RES).then_some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
        },
    );
    if id == RES || id == FATIGUE {
        m.status_rules.insert(
            id.into(),
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: id == RES,
                chance: (id == RES).then_some(Chance::Base(1.)),
            },
        );
    }
    Ok(())
}
fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        event,
        subject: own.then(|| b.owner.clone()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

#[derive(Clone, Copy)]
pub(crate) struct Kit {
    pub permanent: bool,
    pub back: bool,
    pub initial: f64,
    pub skill: (f64, f64),
    pub talent: (f64, f64),
    pub others: Option<(f64, f64)>,
    pub damage: f64,
    pub ultimate: f64,
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    front(b, 1., 1., None).attach(scene, index, b)
}

pub(crate) fn front(b: &CharacterBuild, healing: f64, ultimate: f64, damage: Option<f64>) -> Kit {
    let e3 = u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let scale = |level: u8, base: f64| {
        let i = usize::from(level - 1);
        let ratio = [
            1., 1.0625, 1.125, 1.1875, 1.25, 1.3, 1.35, 1.4, 1.45, 1.5, 1.55, 1.6,
        ][i];
        let flat = [
            1., 1.6, 2.05, 2.5, 2.8, 3.1, 3.325, 3.55, 3.775, 4., 4.225, 4.45,
        ][i];
        (base * healing * ratio / 500., base * healing * flat)
    };
    let i = usize::from(b.levels.ultimate + 2 * e5 - 1);
    Kit {
        permanent: damage.is_some(),
        back: false,
        initial: f64::from(u8::from(damage.is_some())),
        skill: scale(b.levels.skill + 2 * e3, 200.),
        talent: scale(b.levels.talent + 2 * e5, 60.),
        others: b.traces.b2.then_some((0.07, 93.)),
        damage: damage.unwrap_or_default(),
        ultimate: ultimate
            * [
                1.2, 1.28, 1.36, 1.44, 1.52, 1.6, 1.7, 1.8, 1.9, 2., 2.08, 2.16,
            ][i],
    }
}
fn heal(target: Target, (ratio, flat): (f64, f64)) -> Effect {
    Effect::Heal {
        target,
        scale: Scale::Attack,
        ratio,
        flat,
    }
}
fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    amount: f64,
) -> Vec<Effect> {
    let element = Element::Imaginary;
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}
fn basic(b: &CharacterBuild) -> Action {
    let ratio = 0.4 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3));
    let effects = [0.3, 0.3, 0.4]
        .into_iter()
        .flat_map(|share| {
            hit(
                b,
                AbilityTarget,
                AttackType::Direct,
                ratio * share,
                10. * share,
            )
        })
        .collect();
    Action {
        id: "luocha.basic".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}
impl Kit {
    fn field(&self, b: &CharacterBuild, on: bool) -> Vec<Effect> {
        let change = if on { apply } else { remove };
        let mut effects = vec![];
        if b.eidolons >= 1 || self.permanent {
            effects.push(change(AURA, AllAllies));
        }
        if b.eidolons >= 4 {
            effects.push(change(FATIGUE, Target::EnemyAuraRecipients));
        }
        effects
    }
    fn open(&self, b: &CharacterBuild) -> Vec<Effect> {
        let mut effects = vec![
            set(STACKS, n(self.initial)),
            set(FIELD, n(if self.permanent { 1. } else { 2. })),
        ];
        effects.extend(self.field(b, true));
        effects
    }
    fn gain(&self, b: &CharacterBuild) -> Effect {
        let next = add(read(STACKS), n(1.));
        if self.back {
            return set(
                STACKS,
                Expr::Minimum {
                    left: next.into(),
                    right: n(4.).into(),
                },
            );
        }
        if self.permanent {
            return set(STACKS, next);
        }
        when(
            vec![not(active(FIELD))],
            vec![Effect::Conditional {
                condition: active(STACKS),
                then_effects: self.open(b),
                else_effects: vec![set(STACKS, next)],
            }],
        )
    }
    fn treatment(&self, b: &CharacterBuild, target: Target) -> Vec<Effect> {
        let mut effects = vec![];
        let cleanse = Effect::DispelLatest {
            kind: StatusKind::Debuff,
            target,
        };
        if !self.back && b.traces.b1 {
            effects.push(cleanse.clone());
        }
        if b.eidolons >= 2 {
            let attr = |stat| Expr::Attribute {
                stat,
                read: Read::Total,
            };
            let amount = add(mul(attr(Attribute::Attack), 0.18), n(240.));
            effects.push(Effect::Conditional {
                condition: half(target, Comparison::Less),
                then_effects: vec![apply(HEAL, SelfUnit)],
                else_effects: vec![Effect::LayeredShield {
                    key: 120302,
                    mode: ShieldMode::Replace,
                    amount: amount.clone(),
                    max_total: Expr::Multiply {
                        left: amount.into(),
                        right: add(n(1.), attr(Attribute::ShieldBonus)).into(),
                    },
                    duration_turns: 2,
                    target,
                }],
            });
        }
        effects.push(heal(target, self.skill));
        if b.eidolons >= 2 {
            effects.push(remove(HEAL, SelfUnit));
        }
        if self.back {
            effects.push(cleanse);
        }
        effects
    }

    fn request(&self, on_loss: bool) -> Effect {
        let ready = if self.permanent {
            active(STACKS)
        } else {
            not(active(CD))
        };
        let low = if on_loss {
            Condition::All {
                conditions: vec![
                    Condition::EventTargetOnRow {
                        row: BattleRow::Front,
                    },
                    half(EventTarget, Comparison::LessEqual),
                ],
            }
        } else {
            Condition::FrontHpAtMost { fraction: 0.5 }
        };
        when(
            vec![Condition::CanFollowUp, ready, low],
            vec![Effect::Request {
                kind: RequestKind::EmergencyHeal,
                action: Some(EMERGENCY.into()),
                // 本体按生命比例重选。S2 前后台首次锁定损血者，续接时重选。
                target: if on_loss && self.permanent {
                    EventTarget
                } else {
                    SelfUnit
                },
            }],
        )
    }
    fn emergency(&self, b: &CharacterBuild) -> Action {
        let mut effects = vec![if self.permanent {
            set(STACKS, add(read(STACKS), n(-1.)))
        } else {
            set(CD, n(2.))
        }];
        effects.extend(self.treatment(b, AbilityTarget));
        if !self.permanent {
            effects.push(Effect::RegenerateEnergy {
                amount: n(30.),
                target: SelfUnit,
            });
            effects.push(self.gain(b));
        }
        let ready = if self.permanent {
            active(STACKS)
        } else {
            not(active(CD))
        };
        let mut effects = vec![when(
            vec![ready, half(AbilityTarget, Comparison::LessEqual)],
            effects,
        )];
        if self.permanent {
            // 锁定者已恢复到半血以上时也要扫描其他队友。
            effects.push(self.request(false));
        }
        Action {
            id: EMERGENCY.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects,
        }
    }
    fn actions(&self, b: &CharacterBuild) -> Vec<Action> {
        if self.back {
            let action = Action {
                id: "luocha.back.skill".into(),
                kind: ActionKind::Skill,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.,
                energy_gain: 0.,
                effects: vec![
                    self.gain(b),
                    Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::Row(BattleRow::Front),
                            order: TargetOrder::LowestHpRatio,
                            count: Some(1),
                            ..TargetSelection::new(TargetSide::Friendly)
                        },
                        effects: self.treatment(b, ContextTarget),
                    },
                    self.request(false),
                ],
            };
            return vec![action, self.emergency(b)];
        }
        let mut effects = self.treatment(b, AbilityTarget);
        effects.push(self.gain(b));
        let skill = Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 30.,
            effects,
        };
        let mut effects = vec![];
        if b.eidolons >= 6 {
            effects.push(apply(RES, AllEnemies));
        }
        effects.push(Effect::DispelLatest {
            kind: StatusKind::Buff,
            target: AllEnemies,
        });
        if self.permanent {
            effects.push(self.gain(b));
        }
        effects.extend(hit(b, AllEnemies, AttackType::Ultimate, self.ultimate, 20.));
        effects.push(Effect::AttackFinish);
        if !self.permanent {
            effects.push(self.gain(b));
        }
        let ult = Action {
            id: "luocha.ultimate".into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 100.,
            energy_gain: 5.,
            effects,
        };
        vec![skill, basic(b), ult, self.emergency(b)]
    }
    fn recovery(&self) -> Effect {
        let mut effects = vec![heal(EventSource, self.talent)];
        if let Some(other) = self.others {
            let mut selection = TargetSelection::new(TargetSide::Friendly);
            if self.back {
                selection.area = TargetArea::Row(BattleRow::Front);
            }
            effects.push(Effect::WithTargets {
                selection,
                effects: vec![when(
                    vec![not(Condition::ContextTargetIsEventSource)],
                    vec![heal(ContextTarget, other)],
                )],
            });
        }
        let source = if self.back {
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            }
        } else {
            Condition::EventSourceInTeam
        };
        when(vec![active(FIELD), source], effects)
    }
    pub(crate) fn attach(
        &self,
        scene: &mut Scenario,
        index: usize,
        b: &CharacterBuild,
    ) -> Result<(), String> {
        let m = &mut scene.mechanics;
        let mut opening = vec![];
        if self.permanent || b.eidolons >= 1 {
            let mut props = vec![];
            if self.permanent {
                props.push((Property::DamageBonus, self.damage));
            }
            if b.eidolons >= 1 {
                props.push((Property::AttackAddedRatio, 0.2));
            }
            if self.back && b.eidolons >= 6 {
                props.push((Property::Bonus(Attribute::ResistancePenetration), 0.2));
            }
            define(m, AURA, props)?;
        }
        if b.eidolons >= 2 {
            define(
                m,
                HEAL,
                vec![(Property::Bonus(Attribute::HealingBonus), 0.3)],
            )?;
        }
        if b.eidolons >= 4 {
            define(m, FATIGUE, vec![(Property::Fatigue, 0.12)])?;
        }
        if !self.back {
            if b.eidolons >= 6 {
                define(m, RES, vec![(Property::Bonus(Attribute::Resistance), -0.2)])?;
            }
            if b.traces.b3 {
                define(m, CONTROL, vec![(Property::ControlRes, 0.7)])?;
                opening.push(apply(CONTROL, SelfUnit));
            }
            m.ally_target_actions
                .entry(b.owner.clone())
                .or_default()
                .insert(SKILL.into());
            define(m, HOLD, vec![])?;
            m.auto_skip_with_modifier
                .entry(b.owner.clone())
                .or_default()
                .insert(SKILL.into(), HOLD.into());
            listen(
                m,
                b,
                BattleEvent::NormalTurnStartEnd,
                true,
                vec![Effect::Conditional {
                    // Base_Natasha_SingleHeal 在 60% 时仍为 80 分，到 70% 降为零。
                    // 自动选招以高分区为界，手动战技保留全部合法目标。
                    condition: Condition::FrontHpAtMost { fraction: 0.6 },
                    then_effects: vec![remove(HOLD, SelfUnit)],
                    else_effects: vec![apply(HOLD, SelfUnit)],
                }],
            );
        }
        if !self.permanent {
            let mut expire = vec![set(FIELD, add(read(FIELD), n(-1.)))];
            if b.eidolons >= 1 {
                expire.push(when(vec![not(active(FIELD))], self.field(b, false)));
            }
            listen(
                m,
                b,
                BattleEvent::TurnStart,
                true,
                vec![
                    when(vec![active(FIELD)], expire),
                    when(
                        vec![active(CD)],
                        vec![set(CD, add(read(CD), n(-1.))), self.request(false)],
                    ),
                ],
            );
        }
        if self.permanent || b.technique || b.technique_uses > 0 {
            opening.extend(self.open(b));
        }
        if !opening.is_empty() {
            listen(m, b, BattleEvent::BattleStart, false, opening);
        }
        listen(
            m,
            b,
            BattleEvent::AllyHpLost,
            false,
            vec![self.request(true)],
        );
        listen(m, b, BattleEvent::AfterAttack, false, vec![self.recovery()]);
        if b.eidolons >= 4 {
            for event in [
                BattleEvent::WaveStart,
                BattleEvent::EnemyReinforced,
                BattleEvent::EnemyPhaseChanged,
            ] {
                listen(
                    m,
                    b,
                    event,
                    false,
                    vec![when(
                        vec![active(FIELD)],
                        vec![apply(FATIGUE, Target::EnemyAuraRecipients)],
                    )],
                );
            }
        }
        if self.permanent || b.eidolons >= 1 {
            for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
                listen(
                    m,
                    b,
                    event,
                    false,
                    vec![when(vec![active(FIELD)], vec![apply(AURA, AllAllies)])],
                );
            }
        }
        let mut clear = self.field(b, false);
        if self.permanent || b.eidolons >= 1 {
            clear.push(remove(AURA, Target::DefeatedSelf));
        }
        clear.extend([FIELD, STACKS, CD].map(|key| Effect::SetDynamicValue {
            key: key.into(),
            value: n(0.),
            target: EventTarget,
        }));
        listen(m, b, BattleEvent::Death, true, clear);
        let mut revive = vec![];
        if self.permanent {
            revive.extend(self.open(b));
        }
        if !self.back && b.traces.b3 {
            revive.push(apply(CONTROL, SelfUnit));
        }
        if !revive.is_empty() {
            listen(m, b, BattleEvent::Revive, true, revive);
        }
        scene.allies[index].actions = self.actions(b);
        Ok(())
    }
}
