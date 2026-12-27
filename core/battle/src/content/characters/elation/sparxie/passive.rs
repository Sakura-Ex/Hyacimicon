//! 登记火花的全队属性、行迹、星魂及秘技。笑点变化后，属性按当前余额重新计算。

use super::*;
use crate::model::performers::{
    registration::{Bonus, Registration, Rule, Scope},
    Panel, Values,
};

impl Sparxie {
    /// 按已解锁的行迹与星魂提供伤害规则，覆盖范围由当前参战位置决定。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = vec![
            Rule::Attack(self),
            Rule::Attribute(Attribute::DefenseIgnore, Scope::Allies, self),
        ];
        if self.basic_borrow > 0. {
            rules.push(Rule::BasicBorrow(self.basic_borrow));
        }
        if self.crit_per_point > 0. {
            rules.push(Rule::Field(
                CRIT.name(),
                Attribute::CritDamage,
                0.,
                Some(self),
            ));
        }
        if self.rank >= 1 {
            rules.push(Rule::Field(
                RES_PEN.name(),
                Attribute::ResistancePenetration,
                0.,
                Some(self),
            ));
        }
        Registration {
            base: ELATION.name(),
            counters: None,
            rules,
        }
    }
}

impl Bonus for Sparxie {
    fn bonus(&self, stat: Attribute, panel: Panel, _: &dyn Values) -> f64 {
        if !self.back && !panel.front && !panel.own {
            return 0.;
        }
        match stat {
            Attribute::CritDamage if self.back => self.crit_per_point * panel.punchlines.min(10.),
            Attribute::CritDamage => (self.crit_per_point * panel.punchlines).min(CRIT_DAMAGE_CAP),
            Attribute::ResistancePenetration => {
                (E1_PEN_PER_PUNCHLINE * panel.punchlines).min(E1_PEN_CAP)
            }
            Attribute::DefenseIgnore if panel.promoted => {
                if self.enhanced_passive {
                    0.2
                } else {
                    0.15
                }
            }
            _ => 0.,
        }
    }
}

fn attack_conversion() -> PropertyChange {
    let excess = Expr::Maximum {
        left: add(Expr::attribute(Attribute::Attack), n(-ATTACK_THRESHOLD)).into(),
        right: n(0.).into(),
    };
    let steps = Expr::Floor {
        value: Expr::Divide {
            left: excess.into(),
            right: n(ATTACK_STEP).into(),
        }
        .into(),
    };
    PropertyChange {
        property: Property::conversion(Attribute::Elation),
        value: capped(scale(steps, ELATION_PER_STEP), ELATION_CAP),
    }
}

fn bonus(stat: Attribute, amount: f64) -> PropertyChange {
    PropertyChange {
        property: Property::Bonus(stat),
        value: n(amount),
    }
}

/// 申请时刻结束后的额外回合。无法行动时暂存次数，满足条件后按层补发。
fn extra_turn(scene: &mut CharacterSetup<'_>) -> Result<Effect, String> {
    modifier(
        scene,
        SAVED_TURNS,
        StackMode::AddBySource,
        9999,
        None,
        vec![],
    )?;
    let ready = Condition::All {
        conditions: vec![
            Condition::CanAct { target: SelfUnit },
            Condition::HasSelectableEnemy,
        ],
    };
    let request = Effect::RequestExtraTurnOrSave {
        priority: InsertActionPriority::Normal,
        modifier: SAVED_TURNS.into(),
    };
    scene.add_persistent_listener(
        Condition::All {
            conditions: vec![has(SAVED_TURNS), ready.clone()],
        },
        PersistentResponse::Effects {
            id: SAVED_TURNS.into(),
            effects: vec![
                Effect::Repeat {
                    count: stacks(SAVED_TURNS),
                    effects: vec![request.clone()],
                },
                remove(SAVED_TURNS),
            ],
        },
    );
    Ok(conditional(ready, vec![request], vec![grant(SAVED_TURNS)]))
}

impl Kit {
    /// 为本次安装登记开战、复活、时刻结束及技能施放前的监听。
    pub(super) fn passives(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
    ) -> Result<(), String> {
        let owner = scene.owner();
        let rank = self.runtime.rank;
        let mut opening = Vec::new();
        if !self.runtime.back && b.traces.b1 {
            modifier(
                scene,
                SIGNING,
                StackMode::ReplaceBySource,
                1,
                None,
                vec![attack_conversion()],
            )?;
            opening.push(grant(SIGNING));
        }
        if self.runtime.crit_per_point > 0. {
            modifier(scene, CRIT, StackMode::ReplaceBySource, 1, None, vec![])?;
            opening.push(grant(CRIT));
        }
        if rank >= 1 {
            modifier(scene, RES_PEN, StackMode::ReplaceBySource, 1, None, vec![])?;
            opening.push(grant(RES_PEN));
            let mut end = vec![Effect::GainPunchlines {
                amount: E1_PUNCHLINES,
            }];
            if rank >= 2 {
                modifier(
                    scene,
                    THRILL_CRIT,
                    StackMode::AddBySource,
                    E2_CRIT_STACKS as u32,
                    Some(E2_CRIT_TURNS as u32),
                    vec![bonus(Attribute::CritDamage, E2_CRIT_DAMAGE)],
                )?;
                end.push(extra_turn(scene)?);
                end.push(stream::thrill(E2_THRILL));
            }
            scene.add_trigger(Trigger::new(owner, BattleEvent::AhaMomentEnd, end));
        }
        if rank >= 4 {
            modifier(
                scene,
                FAME,
                StackMode::ReplaceBySource,
                1,
                (!self.runtime.back).then_some(E4_TURNS as u32),
                vec![bonus(Attribute::Elation, E4_ELATION)],
            )?;
            if self.runtime.back {
                opening.push(grant(FAME));
                scene.add_trigger(Trigger {
                    subject: Some(owner.into()),
                    ..Trigger::new(
                        owner,
                        BattleEvent::TurnStart,
                        vec![Effect::GainPunchlines {
                            amount: E4_PUNCHLINES,
                        }],
                    )
                });
            } else {
                scene.add_trigger(Trigger {
                    subject: Some(owner.into()),
                    action: Some(ULTIMATE.into()),
                    ..Trigger::new(owner, BattleEvent::BeforeSkillUse, vec![grant(FAME)])
                });
            }
        }
        if rank >= 6 {
            modifier(
                scene,
                PENETRATION,
                StackMode::ReplaceBySource,
                1,
                None,
                vec![bonus(Attribute::ResistancePenetration, E6_PEN)],
            )?;
            opening.push(grant(PENETRATION));
        }
        if !opening.is_empty() {
            scene.add_opening(priority::EnterBattle::BeforeBattle, opening.clone());
            scene.add_trigger(Trigger {
                subject: Some(owner.into()),
                ..Trigger::new(owner, BattleEvent::Revive, opening)
            });
        }
        if self.basic_points > 0. {
            for id in [ENHANCED, BASIC] {
                if self.runtime.back && id == BASIC {
                    continue;
                }
                scene.add_trigger(Trigger {
                    subject: Some(owner.into()),
                    action: Some(id.into()),
                    ..Trigger::new(
                        owner,
                        BattleEvent::BeforeSkillUse,
                        vec![Effect::GainPunchlines {
                            amount: self.basic_points,
                        }],
                    )
                });
            }
        }
        if b.technique && !self.runtime.back {
            scene.add_opening(
                priority::EnterBattle::CharacterDamage,
                vec![
                    attack_damage(Fire, AllEnemies, AttackType::Maze, n(self.skills.technique)),
                    Effect::AttackFinish,
                    Effect::SkillPoints {
                        amount: n(self.skills.technique_sp),
                    },
                ],
            );
        }
        Ok(())
    }
}
