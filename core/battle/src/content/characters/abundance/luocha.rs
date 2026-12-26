//! 罗刹。4.7 AvatarSkillConfig 120301–04、AvatarRankConfig、AvatarSkillTreeConfig
//! 及 Avatar_Luocha_00_Ability。玩法替换在 currency_wars 中组装。
use crate::{
    content::characters::{attack_hit, n},
    content::prelude::*,
    elements::Element,
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit,
};

const STACKS: VariableKey = VariableKey::new(0, "luocha.stacks");
const FIELD: VariableKey = VariableKey::new(1, "luocha.field_turns");
/// 急救未触发时保留冷却字段缺省，读取时按零回合处理。
const CD: VariableKey = VariableKey::new(3, "luocha.cooldown");
const AURA: &str = "luocha.field";
const FATIGUE: &str = "luocha.fatigue";
const RES: &str = "luocha.resistance";
const CONTROL: &str = "luocha.control_res";
const HEAL: &str = "luocha.healing";
const HOLD: &str = "luocha.hold_skill";
const SKILL: &str = "luocha.skill";
const RESCAN: VariableKey = VariableKey::new(2, "luocha.rescan");
const EMERGENCY: &str = "luocha.emergency";
const OPEN_FIELD: &str = "luocha.open_field";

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
fn cooldown() -> Expr {
    CD.read_or(0.)
}
fn active(left: Expr) -> Condition {
    Condition::Compare {
        left,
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
fn define(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<(Property, f64)>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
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
                lifetime: (id == RES).then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
            },
            (id == RES || id == FATIGUE).then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: id == RES,
                chance: (id == RES).then_some(Chance::Base(1.)),
            }),
        )
        .map_err(|id| format!("conflicting Luocha modifier {id}"))
}
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

#[derive(Clone, Copy)]
pub(crate) enum Cleanse {
    None,
    BeforeHeal,
    AfterHeal,
}

#[derive(Clone, Copy)]
pub(crate) enum Rescue {
    Cooldown,
    Charges { initial: f64, limit: Option<f64> },
}

impl Rescue {
    fn ready(self) -> Condition {
        match self {
            Self::Cooldown => not(active(cooldown())),
            Self::Charges { .. } => active(STACKS.read_or(0.)),
        }
    }
    fn initial(self) -> f64 {
        match self {
            Self::Cooldown => 0.,
            Self::Charges { initial, .. } => initial,
        }
    }
}

pub(crate) enum Skills {
    Standard { ultimate_scale: f64 },
    Automatic(Action),
}

pub(crate) struct Kit {
    pub permanent: bool,
    pub rescue: Rescue,
    pub cleanse: Cleanse,
    pub recovery_row: Option<BattleRow>,
    pub aura_penetration: Option<f64>,
    pub skill: (f64, f64),
    pub talent: (f64, f64),
    pub others: Option<(f64, f64)>,
    pub damage: Option<f64>,
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    base(b, 1.).attach(scene, b, Skills::Standard { ultimate_scale: 1. })
}

pub(crate) fn base(b: &CharacterBuild, healing: f64) -> Kit {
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
    Kit {
        permanent: false,
        rescue: Rescue::Cooldown,
        cleanse: if b.traces.b1 {
            Cleanse::BeforeHeal
        } else {
            Cleanse::None
        },
        recovery_row: None,
        aura_penetration: None,
        skill: scale(b.levels.skill + 2 * e3, 200.),
        talent: scale(b.levels.talent + 2 * e5, 60.),
        others: b.traces.b2.then_some((0.07, 93.)),
        damage: None,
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
    attack_hit(
        Element::Imaginary,
        target,
        attack_type,
        n(ratio),
        amount,
        b.break_damage,
    )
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
    fn has_aura(&self, b: &CharacterBuild) -> bool {
        b.eidolons >= 1 || self.damage.is_some() || self.aura_penetration.is_some()
    }
    fn field(&self, b: &CharacterBuild, on: bool) -> Vec<Effect> {
        let change = |id: &str, target| {
            if on {
                apply(id, target)
            } else {
                Effect::RevokeModifier { id: id.into() }
            }
        };
        let mut effects = vec![];
        if self.has_aura(b) {
            effects.push(change(AURA, AllAllies));
        }
        if b.eidolons >= 4 {
            effects.push(change(FATIGUE, Target::EnemyAuraRecipients));
        }
        effects
    }
    fn open(&self, b: &CharacterBuild) -> Vec<Effect> {
        let mut effects = vec![STACKS.set(n(self.rescue.initial()))];
        effects.extend(self.activate_field(b));
        effects
    }
    fn activate_field(&self, b: &CharacterBuild) -> Vec<Effect> {
        let mut effects = vec![FIELD.set(n(if self.permanent { 1. } else { 2. }))];
        effects.extend(self.field(b, true));
        effects
    }
    pub(crate) fn gain(&self) -> Effect {
        let next = add(STACKS.read_or(0.), n(1.));
        if let Rescue::Charges { limit, .. } = self.rescue {
            return STACKS.set(match limit {
                Some(cap) => Expr::Minimum {
                    left: next.into(),
                    right: n(cap).into(),
                },
                None => next,
            });
        }
        when(
            vec![not(active(FIELD.read_or(0.)))],
            vec![
                STACKS.set(Expr::Minimum {
                    left: next.into(),
                    right: n(2.).into(),
                }),
                Effect::request_insert_effects(OPEN_FIELD),
            ],
        )
    }
    pub(crate) fn treatment(&self, b: &CharacterBuild, target: Target) -> Vec<Effect> {
        let mut effects = vec![];
        let cleanse = Effect::DispelLatest {
            kind: StatusKind::Debuff,
            target,
        };
        if matches!(self.cleanse, Cleanse::BeforeHeal) {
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
        if matches!(self.cleanse, Cleanse::AfterHeal) {
            effects.push(cleanse);
        }
        effects
    }

    /// 损血、冷却结束、后台开场结界或后台战技结算后发起检查。
    /// 在排队前记录机会，受控导致未入队或出队作废时仍可续救。
    pub(crate) fn request(&self, on_loss: bool) -> Effect {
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
            Condition::LivingFrontHpAtMost { fraction: 0.5 }
        };
        when(
            vec![self.rescue.ready(), low],
            vec![
                RESCAN.set(n(1.)),
                Effect::RequestOrdered {
                    action: EMERGENCY.into(),
                    target: on_loss.then_some(EventTarget),
                },
            ],
        )
    }
    fn emergency(&self, b: &CharacterBuild) -> Action {
        let mut effects = vec![match self.rescue {
            Rescue::Cooldown => CD.set(n(2.)),
            Rescue::Charges { .. } => STACKS.set(add(STACKS.read_or(0.), n(-1.))),
        }];
        effects.extend(self.treatment(b, AbilityTarget));
        if matches!(self.rescue, Rescue::Cooldown) {
            effects.push(Effect::RegenerateEnergy {
                amount: n(30.),
                target: SelfUnit,
            });
            effects.push(self.gain());
        }
        // 插入时按当前生命复核扣费条件。仍有次数时由持续监听续救。
        let effects = vec![when(
            vec![
                self.rescue.ready(),
                half(AbilityTarget, Comparison::LessEqual),
            ],
            effects,
        )];
        Action::insert_effects(EMERGENCY, effects)
    }
    fn standard_actions(&self, b: &CharacterBuild, ultimate_scale: f64) -> Vec<Action> {
        let e5 = u8::from(b.eidolons >= 5);
        let i = usize::from(b.levels.ultimate + 2 * e5 - 1);
        let ultimate = ultimate_scale
            * [
                1.2, 1.28, 1.36, 1.44, 1.52, 1.6, 1.7, 1.8, 1.9, 2., 2.08, 2.16,
            ][i];
        let mut effects = self.treatment(b, AbilityTarget);
        effects.push(self.gain());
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
        if matches!(self.rescue, Rescue::Charges { .. }) {
            effects.push(self.gain());
        }
        effects.extend(hit(b, AllEnemies, AttackType::Ultimate, ultimate, 20.));
        effects.push(Effect::AttackFinish);
        if matches!(self.rescue, Rescue::Cooldown) {
            effects.push(self.gain());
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
            if let Some(row) = self.recovery_row {
                selection.area = TargetArea::Row(row);
            }
            effects.push(Effect::WithTargets {
                selection,
                effects: vec![when(
                    vec![not(Condition::ContextTargetIsEventSource)],
                    vec![heal(ContextTarget, other)],
                )],
            });
        }
        // 结界只授予己方。双方都有前排，后台形态还要在己方内限定阵位。
        let mut conditions = vec![active(FIELD.read_or(0.)), Condition::EventSourceInTeam];
        if let Some(row) = self.recovery_row {
            conditions.push(Condition::EventSourceOnRow {
                row,
                roster_only: false,
            });
        }
        when(conditions, effects)
    }
    pub(crate) fn attach(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        skills: Skills,
    ) -> Result<(), String> {
        for key in [FIELD, STACKS, RESCAN, CD] {
            scene.declare_variable(key)?;
        }
        let mut opening = vec![];
        if self.has_aura(b) {
            let mut props = vec![];
            if let Some(damage) = self.damage {
                props.push((Property::DamageBonus, damage));
            }
            if b.eidolons >= 1 {
                props.push((Property::AttackAddedRatio, 0.2));
            }
            if let Some(ratio) = self.aura_penetration {
                props.push((Property::Bonus(Attribute::ResistancePenetration), ratio));
            }
            define(scene, AURA, props)?;
        }
        if b.eidolons >= 2 {
            define(
                scene,
                HEAL,
                vec![(Property::Bonus(Attribute::HealingBonus), 0.3)],
            )?;
        }
        if b.eidolons >= 4 {
            define(scene, FATIGUE, vec![(Property::Fatigue, 0.12)])?;
        }
        let insert_field = matches!(&skills, Skills::Automatic(_));
        let (mut actions, control) = match skills {
            Skills::Standard { ultimate_scale } => {
                if b.eidolons >= 6 {
                    define(
                        scene,
                        RES,
                        vec![(Property::Bonus(Attribute::Resistance), -0.2)],
                    )?;
                }
                if b.traces.b3 {
                    define(scene, CONTROL, vec![(Property::ControlRes, 0.7)])?;
                    opening.push(apply(CONTROL, SelfUnit));
                }
                scene.set_ally_target(SKILL, None);
                define(scene, HOLD, vec![])?;
                scene.auto_skip_with_modifier(SKILL, HOLD);
                listen(
                    scene,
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
                (self.standard_actions(b, ultimate_scale), b.traces.b3)
            }
            Skills::Automatic(action) => (vec![action, self.emergency(b)], false),
        };
        let mut ticks = vec![];
        if !self.permanent {
            // 本体叠满后等待可施放的窗口。结界真正展开时清空层数，解控后无需再获得一层。
            scene.set_insert_ability_priority(OPEN_FIELD, InsertAbilityPriority::BuffSelf);
            scene.add_persistent_listener(
                Condition::All {
                    conditions: vec![
                        not(active(FIELD.read_or(0.))),
                        Condition::Compare {
                            left: STACKS.read_or(0.),
                            comparison: Comparison::GreaterEqual,
                            right: n(2.),
                        },
                    ],
                },
                PersistentResponse::InsertEffects {
                    action: OPEN_FIELD.into(),
                },
            );
            actions.push(Action::insert_effects(OPEN_FIELD, self.open(b)));
            let mut expire = vec![FIELD.set(add(FIELD.read_or(0.), n(-1.)))];
            if self.has_aura(b) {
                expire.push(when(
                    vec![not(active(FIELD.read_or(0.)))],
                    self.field(b, false),
                ));
            }
            ticks.push(when(vec![active(FIELD.read_or(0.))], expire));
        }
        if matches!(self.rescue, Rescue::Cooldown) {
            ticks.push(when(
                vec![active(cooldown())],
                vec![CD.set(add(cooldown(), n(-1.))), self.request(false)],
            ));
        }
        if !ticks.is_empty() {
            listen(scene, BattleEvent::TurnStart, true, ticks);
        }
        if insert_field {
            // 后台结界出队前可能已获得白花，开场先初始化层数，展开时保留当前值。
            opening.push(STACKS.set(n(self.rescue.initial())));
            let mut effects = self.activate_field(b);
            effects.push(self.request(false));
            scene.set_insert_ability_priority(OPEN_FIELD, InsertAbilityPriority::BuffSelf);
            actions.push(Action::insert_effects(OPEN_FIELD, effects));
            scene.add_opening(
                priority::EnterBattle::CharacterInsert,
                vec![Effect::request_insert_effects(OPEN_FIELD)],
            );
        } else if self.permanent || b.technique || b.technique_uses > 0 {
            opening.extend(self.open(b));
        }
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
        // 其他治疗可能在急救出队前抬起所有目标。结束检查时清空本轮候选。
        // 启动和保留检查都允许患者暂时不可选，实际治疗仍要求可选。
        let keep_scanning = Condition::All {
            conditions: vec![
                self.rescue.ready(),
                Condition::LivingFrontHpAtMost { fraction: 0.5 },
            ],
        };
        let finished = vec![active(RESCAN.read_or(0.)), not(keep_scanning)];
        let cancel = vec![
            RESCAN.set(n(0.)),
            Effect::CancelOrdered {
                action: EMERGENCY.into(),
            },
        ];
        // 治疗后可能紧接着转阶段并再次损血。先关闭本轮检查，调度边界再补查其他恢复途径。
        listen(
            scene,
            BattleEvent::Heal,
            false,
            vec![when(finished.clone(), cancel.clone())],
        );
        scene.add_persistent_listener(
            Condition::All {
                conditions: finished,
            },
            PersistentResponse::Effects {
                id: "luocha.end_rescan".into(),
                effects: cancel,
            },
        );
        scene.add_persistent_listener(
            Condition::All {
                conditions: vec![
                    active(RESCAN.read_or(0.)),
                    self.rescue.ready(),
                    Condition::FrontHpAtMost { fraction: 0.5 },
                ],
            },
            PersistentResponse::Ordered {
                action: EMERGENCY.into(),
                kind: RequestKind::InsertEffects,
                side: TargetSide::Friendly,
                row: Some(BattleRow::Front),
                eligible: half(ContextTarget, Comparison::LessEqual).into(),
                source: OrderedSource::Events {
                    fallback: Some(TargetOrder::LowestHpRatio),
                },
            },
        );
        listen(
            scene,
            BattleEvent::AllyHpLost,
            false,
            vec![self.request(true)],
        );
        listen(
            scene,
            BattleEvent::AfterAttack,
            false,
            vec![self.recovery()],
        );
        if b.eidolons >= 4 {
            for event in [
                BattleEvent::WaveStart,
                BattleEvent::EnemyReinforced,
                BattleEvent::EnemyPhaseChanged,
            ] {
                listen(
                    scene,
                    event,
                    false,
                    vec![when(
                        vec![active(FIELD.read_or(0.))],
                        vec![apply(FATIGUE, Target::EnemyAuraRecipients)],
                    )],
                );
            }
        }
        if self.has_aura(b) {
            for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
                listen(
                    scene,
                    event,
                    false,
                    vec![when(
                        vec![active(FIELD.read_or(0.))],
                        vec![apply(AURA, AllAllies)],
                    )],
                );
            }
        }
        let mut clear = self.field(b, false);
        // 阵亡后仍要清空罗刹的状态，按死亡事件目标写入已离场的实例。
        clear.extend(
            [FIELD.name(), STACKS.name(), CD.name(), RESCAN.name()].map(|key| {
                Effect::SetDynamicValue {
                    key: key.into(),
                    value: n(0.),
                    target: EventTarget,
                }
            }),
        );
        listen(scene, BattleEvent::Death, true, clear);
        let mut revive = vec![];
        if self.permanent {
            revive.extend(self.open(b));
        }
        if control {
            revive.push(apply(CONTROL, SelfUnit));
        }
        if !revive.is_empty() {
            listen(scene, BattleEvent::Revive, true, revive);
        }
        scene.set_insert_ability_priority(EMERGENCY, InsertAbilityPriority::HealAlly);
        scene.set_actions(actions);
        Ok(())
    }
}
