//! 万敌（1404）。依据 4.8.0@1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Mydeimos_00_Ability 结算血仇与两种强化战技。

mod actions;
use crate::{
    content::characters::{
        n, skill_growth_steps as growth,
        support::{grant as apply, has, revoke, when},
    },
    content::prelude::*,
    elements::{DamageElement, Element::Imaginary},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use actions::hit;
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("mydei.basic");
const SKILL: ActionKey = ActionKey::new("mydei.skill");
const ULT: ActionKey = ActionKey::new("mydei.ultimate");
const ENTER: ActionKey = ActionKey::new("mydei.enter");
const KING: ActionKey = ActionKey::new("mydei.kingslayer");
const GOD: ActionKey = ActionKey::new("mydei.godslayer");
const FORM: ModifierKey = ModifierKey::new("mydei.vendetta");
const MARK: ModifierKey = ModifierKey::new("mydei.priority");
const TAUNT: ModifierKey = ModifierKey::new("mydei.taunt");
const OPENING: ModifierKey = ModifierKey::new("mydei.technique_taunt");
const TRACE: ModifierKey = ModifierKey::new("mydei.trace");

crate::variables! {
    Variables(can_save: bool) prefix "mydei." {
        /// 实际损血和治疗转化的充能，封顶 200 点，供血仇和弑神登神扣费。
        charge = 0.;
        /// 致命伤后仍可保留血仇的次数。前台解锁对应行迹时初始为三次。
        saves = if can_save { 3. } else { 0. };
        /// 二魂本次行动已从治疗获得的充能，最多 40 点，行动收尾归零。
        heal_charge = 0.;
        /// 弑神登神行动期间置一，阻止该行动内的扣血与治疗回充。
        lock = 0.;
        /// 本人自然回合内置一，入态时据此选择提前下一条行动轴。
        turn = 0.;
        /// 入场时计算的敌方伤害额外充能比例，自身耗血不享受。
        hit_bonus = 0.;
    }
}

/// 仅在安装时共用本次绑定，动作与天赋读取同一组变量。
struct Mydei {
    vars: Variables,
}

/// 后台只装两种强化战技，沿用本体的充能上限和额外回合调度。
pub(crate) struct Back {
    /// 弑王主目标倍率，邻位取一半。
    pub king: f64,
    /// 弑神主目标倍率，一魂在此基础上加三十个百分点。
    pub god: f64,
    /// 弑神收尾治疗比例，含四魂修正。
    pub recovery: f64,
    /// 每损失百分之一生命上限获得的充能点数。
    pub loss_rate: f64,
    /// 后台血仇直接提供的暴击率。
    pub crit: f64,
}

/// 玩法传入开场受击加成和弑神登神出手前的生命增益。
#[derive(Default)]
pub(crate) struct Rules {
    pub back: Option<Back>,
    pub hit_bonus: Option<Expr>,
    pub before_god: Vec<Effect>,
}

fn plus(l: Expr, r: Expr) -> Expr {
    Expr::Add {
        left: l.into(),
        right: r.into(),
    }
}
fn mul(l: Expr, r: Expr) -> Expr {
    Expr::Multiply {
        left: l.into(),
        right: r.into(),
    }
}
fn min(l: Expr, r: Expr) -> Expr {
    Expr::Minimum {
        left: l.into(),
        right: r.into(),
    }
}
fn compare(left: Expr, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(value),
    }
}
fn form() -> Condition {
    has(FORM, SelfUnit)
}
fn not(c: Condition) -> Condition {
    Condition::Not {
        condition: c.into(),
    }
}
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn heal(ratio: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat: 0.,
        target: SelfUnit,
    }
}
fn prop(property: Property, value: Expr) -> PropertyChange {
    PropertyChange { property, value }
}

/// 状态仅在持有者回合末计时。终结技与秘技分别施加两回合和一回合嘲讽。
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    turns: u32,
) -> Result<(), String> {
    let status = (turns > 0).then_some(StatusRule {
        kind: StatusKind::Control,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: (turns > 0).then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: turns,
                }),
            },
            status,
        )
        .map_err(|key| format!("conflicting Mydei modifier {key:?}"))
}

/// 以万敌为监听者，按事件主体区分本人响应和全场监听。
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let mut trigger = Trigger::new(scene.owner(), event, effects);
    if own {
        trigger.subject = Some(scene.owner().to_owned());
    }
    scene.add_trigger(trigger);
}

/// 先按实际损血或本次原始治疗折算成生命上限百分比，再套用各自的充能系数。
fn percent(field: EventValue) -> Expr {
    Expr::Divide {
        left: mul(Expr::Event { field }, n(100.)).into(),
        right: Expr::MaxHp.into(),
    }
}

impl Mydei {
    /// 充能在每次增加后封顶，达到施放条件时由持续监听申请行动。
    fn gain(&self, amount: Expr) -> Effect {
        self.vars
            .charge
            .set(min(n(200.), plus(self.vars.charge.read(), amount)))
    }

    /// 二魂按本次行动累计转化，超出四十点的部分直接丢弃。包含过量治疗。
    fn healing_charge(&self, scene: &mut CharacterSetup<'_>) {
        let amount = min(
            plus(n(40.), mul(self.vars.heal_charge.read(), n(-1.))),
            mul(percent(EventValue::Healing), n(0.4)),
        );
        listen(
            scene,
            BattleEvent::Heal,
            false,
            vec![when(
                all(vec![
                    form(),
                    Condition::EventFlag {
                        flag: EventFlag::TargetIsSelf,
                    },
                    compare(self.vars.lock.read(), Comparison::Equal, 0.),
                ]),
                vec![
                    self.gain(amount.clone()),
                    self.vars
                        .heal_charge
                        .set(plus(self.vars.heal_charge.read(), amount)),
                ],
            )],
        );
        for event in [BattleEvent::ActionEnd, BattleEvent::InsertEffectsFinish] {
            listen(scene, event, false, vec![self.vars.heal_charge.set(n(0.))]);
        }
    }

    /// 行迹保留血仇时保留充能。次数耗尽后按退态前上限自救，再清空充能和血仇。
    fn rescue(&self, scene: &mut CharacterSetup<'_>) {
        let save = Effect::PreventDeathHeal { fraction: 0.5 };
        let effect = Effect::Conditional {
            condition: compare(self.vars.saves.read(), Comparison::Greater, 0.),
            then_effects: vec![
                self.vars.saves.set(plus(self.vars.saves.read(), n(-1.))),
                save.clone(),
            ],
            else_effects: vec![
                save,
                Effect::RemoveModifier {
                    id: FORM.into(),
                    target: SelfUnit,
                    from_any_source: false,
                },
                self.vars.charge.set(n(0.)),
                self.vars.heal_charge.set(n(0.)),
            ],
        };
        let mut trigger = Trigger::new(
            scene.owner(),
            BattleEvent::BeforeIncapacitation,
            vec![when(form(), vec![effect])],
        );
        trigger.subject = Some(scene.owner().to_owned());
        scene.add_trigger_at(priority::FatalRescue::SelfRescue as i32, trigger);
    }

    /// 第三行迹按开场生命每满一百点计一档，最多四十档。额外受击充能只放大敌方损血。
    fn trace(
        &self,
        scene: &mut CharacterSetup<'_>,
        enabled: bool,
        extra: Option<Expr>,
    ) -> Result<(), String> {
        let mut effects = vec![];
        let mut bonus = extra.unwrap_or_else(|| n(0.));
        if enabled {
            let steps = Expr::Floor {
                value: mul(
                    min(
                        n(4000.),
                        Expr::Maximum {
                            left: n(0.).into(),
                            right: plus(Expr::MaxHp, n(-4000.)).into(),
                        },
                    ),
                    n(0.01),
                )
                .into(),
            };
            define(
                scene,
                TRACE,
                vec![
                    prop(
                        Property::Bonus(Attribute::CritRate),
                        mul(steps.clone(), n(0.012)),
                    ),
                    prop(
                        Property::Bonus(Attribute::IncomingHealingBonus),
                        mul(steps.clone(), n(0.0075)),
                    ),
                ],
                0,
            )?;
            effects.push(apply(TRACE, SelfUnit));
            bonus = plus(bonus, mul(steps, n(0.025)));
        }
        effects.push(self.vars.hit_bonus.set(bonus));
        scene.add_opening(priority::EnterBattle::CharacterBuff, effects);
        Ok(())
    }

    /// 本体与前台共用行迹、星魂、秘技和手动终结技。普通战技在零战技点时仍然可用。
    fn front(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        extra: Option<Expr>,
    ) -> Result<(), String> {
        self.trace(scene, b.traces.b3, extra)?;
        self.rescue(scene);
        if b.eidolons >= 2 {
            self.healing_charge(scene);
        }
        if b.eidolons >= 4 {
            listen(
                scene,
                BattleEvent::AfterBeingAttacked,
                true,
                vec![when(
                    all(vec![form(), not(Condition::EventSourceInTeam)]),
                    vec![heal(0.1)],
                )],
            );
        }
        define(scene, MARK, vec![], 0)?;
        let taunt = || vec![prop(Property::ForcedTaunt, n(1.))];
        define(scene, TAUNT, taunt(), 2)?;
        if b.technique {
            define(scene, OPENING, taunt(), 1)?;
            let mut effects = hit(b, AllEnemies, AttackType::Maze, 0.8, 0.);
            effects.extend([
                Effect::AttackFinish,
                apply(OPENING, AllEnemies),
                self.gain(n(50.)),
            ]);
            scene.add_opening(priority::EnterBattle::CharacterDamage, effects);
        }
        if b.eidolons >= 6 {
            scene.add_opening(
                priority::EnterBattle::CharacterInsert,
                vec![self.gain(n(100.))],
            );
        }
        scene.prefer_enemy(GOD.name(), MARK.name());
        scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
        for id in [BASIC, SKILL] {
            if !scene.require_action_modifier(id.name(), FORM.name(), false) {
                return Err(format!("duplicate Mydei action requirement {id:?}"));
            }
        }
        Ok(())
    }
}

/// 本体入口，角色技能等级包含三魂、五魂的各自加级。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with(scene, b, Rules::default())
}

/// 两种站位共用血仇、按实际损血计量的充能和弑神额外回合。后台没有退态自救。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    rules: Rules,
) -> Result<(), String> {
    let back = rules.back.is_some();
    let vars = Variables::bind(scene, b.traces.b1 && !back)?;
    Mydei { vars }.install_rules(scene, b, rules)
}

impl Mydei {
    /// 前后台共用充能、额外回合和强化动作，前台另装救命与治疗监听。
    fn install_rules(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        mut rules: Rules,
    ) -> Result<(), String> {
        let back = rules.back.is_some();
        let cost = if b.eidolons >= 6 { 100. } else { 150. };
        let skill = if back {
            0.
        } else {
            growth(b.levels.skill + 2 * u8::from(b.eidolons >= 3))
        };
        let mut properties = vec![
            prop(Property::MaxHpMultiplier, n(0.5)),
            prop(Property::AutomaticTurn, n(1.)),
        ];
        if b.eidolons >= 2 {
            properties.push(prop(Property::Bonus(Attribute::DefenseIgnore), n(0.15)));
        }
        if b.eidolons >= 4 {
            properties.push(prop(Property::CritDamage, n(0.3)));
        }
        let (mut actions, loss) = if let Some(data) = &rules.back {
            properties.push(prop(Property::Bonus(Attribute::CritRate), n(data.crit)));
            if b.eidolons >= 6 {
                scene.add_opening(
                    priority::EnterBattle::CharacterBuff,
                    vec![self.gain(n(100.))],
                );
            }
            (
                vec![],
                self.gain(mul(percent(EventValue::HpLoss), n(data.loss_rate))),
            )
        } else {
            properties.push(prop(Property::ZeroDefense, n(1.)));
            if b.traces.b2 {
                properties.push(prop(Property::Immunity(StatusKind::Control), n(1.)));
            }
            self.front(scene, b, rules.hit_bonus.take())?;
            let loss = percent(EventValue::HpLoss);
            let charge = Effect::Conditional {
                condition: Condition::EventSourceInTeam,
                then_effects: vec![self.gain(loss.clone())],
                else_effects: vec![self.gain(mul(loss, plus(n(1.), self.vars.hit_bonus.read())))],
            };
            // ComplexSkillAI 的邻位权重为 10 倍，强敌每档加 100 分。
            // 普攻的单攻、弱点和邻位同时减半，固定项不影响同招式内选敌。
            for (id, weights, strength) in [
                (SKILL, [0, 60, 10], 100),
                (BASIC, [50, 15, 5], 0),
                (ULT, [10, 20, 10], 100),
            ] {
                scene.register_blast(
                    id,
                    Imaginary,
                    weights,
                    false,
                    SingleAttackScoring::HealthWithNeighborFactor { strength },
                );
            }
            (self.front_actions(b, skill), charge)
        };
        define(scene, FORM, properties, 0)?;
        listen(
            scene,
            BattleEvent::HpLost,
            true,
            vec![when(
                compare(self.vars.lock.read(), Comparison::Equal, 0.),
                vec![loss],
            )],
        );
        for id in [KING, GOD] {
            if !scene.require_action_modifier(id.name(), FORM.name(), true) {
                return Err(format!("duplicate Mydei action requirement {id:?}"));
            }
            scene.register_blast(
                id,
                Imaginary,
                [0, 20, 10],
                back,
                SingleAttackScoring::HealthWithNeighborFactor { strength: 100 },
            );
        }
        // OnBeforeAction 与 OnAfterAction 覆盖整次弑神，包括两段伤害外的治疗和联动扣血。
        let mut start = vec![self.vars.lock.set(n(1.))];
        start.append(&mut rules.before_god);
        for (event, effects) in [
            (BattleEvent::ActionStart, start),
            (BattleEvent::ActionEnd, vec![self.vars.lock.set(n(0.))]),
        ] {
            let mut trigger = Trigger::new(scene.owner(), event, effects);
            trigger.subject = Some(scene.owner().to_owned());
            trigger.action = Some(GOD.into());
            scene.add_trigger(trigger);
        }
        scene.request_only(GOD);
        scene.add_persistent_listener(
            all(vec![
                form(),
                compare(self.vars.charge.read(), Comparison::GreaterEqual, cost),
            ]),
            PersistentResponse::ExtraTurnSkill { action: GOD.into() },
        );
        actions.extend(self.enhanced(b, rules.back, skill, cost));
        actions.push(self.entry(scene, b, back));
        scene.set_actions(actions);
        Ok(())
    }
}
