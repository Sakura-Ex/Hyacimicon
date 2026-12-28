//! 管理一次直播的敌方目标、互动次数和礼物池。攻击结束后清理本次连线的状态。

use super::*;
use crate::{dynamic_scope::DynamicScope, variables::VariableId};

fn compare(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
    }
}

fn spend(id: ModifierKey, on_empty: Vec<Effect>) -> Effect {
    let mut empty = vec![remove(id)];
    empty.extend(on_empty);
    conditional(
        compare(stacks(id), Comparison::Greater, 1.),
        vec![apply(id, SelfUnit, add(stacks(id), n(-1.)))],
        empty,
    )
}

/// 为火花增加可抵扣战技点的爆点。实际消耗由准备输入处理。
pub(super) fn thrill(amount: f64) -> Effect {
    apply(
        THRILL,
        SelfUnit,
        capped(add(stacks(THRILL), n(amount)), 9999.),
    )
}

impl Kit {
    /// 绑定输入条件和抵扣状态。锁定目标失效后，按敌方站位补选仍可命中的目标。
    pub(super) fn install_stream(&self, scene: &mut CharacterSetup<'_>) -> Result<(), String> {
        let p = self.skills;
        scene.set_variable(INTERACTIONS, 0.)?;
        scene.set_variable(GRAND, p.grand)?;
        scene.set_variable(MINOR, p.pool - p.grand)?;
        scene.set_variable(STREAK, 0.)?;
        for (id, limit) in [(STREAM, 1), (LOCK, 1), (GUARANTEE, 9999), (THRILL, 9999)] {
            modifier(scene, id, StackMode::ReplaceBySource, limit, None, vec![])?;
        }
        modifier(
            scene,
            LIMIT,
            StackMode::ReplaceBySource,
            1,
            None,
            vec![PropertyChange {
                property: Property::Restrict(Permission::Skill),
                value: n(1.),
            }],
        )?;
        if !self.runtime.back {
            modifier(
                scene,
                GRAND_PRIZE,
                StackMode::AddBySource,
                9999,
                None,
                vec![],
            )?;
        }
        scene.free_skill_while(THRILL);
        for (id, active) in [
            (SKILL, false),
            (ENGAGE, true),
            (ENHANCED, true),
            (BASIC, false),
        ] {
            if self.runtime.back && id == BASIC {
                continue;
            }
            if !scene.require_action_modifier(id.name(), STREAM.name(), active) {
                return Err(format!(
                    "duplicate Sparxie action requirement {}",
                    id.name()
                ));
            }
        }
        scene.require_enemy_mark(ENHANCED, LOCK);
        let owner = scene.owner();
        for event in [
            BattleEvent::EnemyDefeated,
            BattleEvent::EnemyPhaseChanged,
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
        ] {
            scene.add_trigger(Trigger::new(
                owner,
                event,
                vec![conditional(
                    Condition::All {
                        conditions: vec![
                            has(STREAM),
                            Condition::Not {
                                condition: Condition::OwnerHasModifier {
                                    target: AllEnemies,
                                    id: LOCK.into(),
                                }
                                .into(),
                            },
                        ],
                    },
                    vec![
                        Effect::RevokeModifier { id: LOCK.into() },
                        Effect::WithTargets {
                            selection: TargetSelection {
                                count: Some(1),
                                ..TargetSelection::new(TargetSide::Opposing)
                            },
                            effects: vec![apply(LOCK, ContextTarget, n(1.))],
                        },
                    ],
                    vec![],
                )],
            ));
        }
        Ok(())
    }

    fn refill(&self) -> Vec<Effect> {
        vec![
            GRAND.set(n(self.skills.grand)),
            MINOR.set(n(self.skills.pool - self.skills.grand)),
        ]
    }

    /// 原强化普攻开始时解除连线与目标锁定，复制动作保留原动作需要的状态。
    pub(super) fn release_target(&self) -> Effect {
        conditional(
            Condition::CopiedAction,
            vec![],
            vec![
                remove(STREAM),
                Effect::RevokeModifier { id: LOCK.into() },
                remove(LIMIT),
            ],
        )
    }

    /// 原强化普攻结算后清零互动次数并重置礼物池，连续未获大奖次数跨连线保留。
    pub(super) fn reset_draws(&self) -> Effect {
        let mut reset = vec![INTERACTIONS.set(n(0.))];
        reset.extend(self.refill());
        conditional(Condition::CopiedAction, vec![], reset)
    }

    /// 先判定必得和保底，再按池中剩余份数随机抽取。每次互动共享一次抽取结果。
    fn draw(&self) -> Effect {
        let p = self.skills;
        let scope = DynamicScope::Ability;
        let id = VariableId::new(0);
        let result = |value| Effect::SetScopedDynamicValue {
            scope,
            id,
            value: n(value),
        };
        let won = || compare(Expr::ScopedVariable { scope, id }, Comparison::Equal, 1.);
        let pity = Condition::All {
            conditions: vec![
                compare(STREAK.read(), Comparison::GreaterEqual, p.pity - 1.),
                compare(GRAND.read(), Comparison::Greater, 0.),
            ],
        };
        let pick = conditional(
            Condition::Any {
                conditions: vec![has(GUARANTEE), pity],
            },
            vec![result(1.)],
            vec![
                result(0.),
                Effect::DynamicChance {
                    probability: Expr::Divide {
                        left: GRAND.read().into(),
                        right: add(GRAND.read(), MINOR.read()).into(),
                    },
                    effects: vec![result(1.)],
                },
            ],
        );
        let update_pool = conditional(
            has(GUARANTEE),
            vec![],
            vec![
                conditional(
                    won(),
                    vec![GRAND.set(add(GRAND.read(), n(-1.))), STREAK.set(n(0.))],
                    vec![
                        MINOR.set(add(MINOR.read(), n(-1.))),
                        STREAK.set(add(STREAK.read(), n(1.))),
                    ],
                ),
                conditional(
                    compare(add(GRAND.read(), MINOR.read()), Comparison::Equal, 0.),
                    self.refill(),
                    vec![],
                ),
            ],
        );
        Effect::WithDynamicScope {
            scope,
            effects: vec![
                pick,
                update_pool,
                conditional(
                    won(),
                    self.grand_prize(),
                    vec![Effect::GainPunchlines {
                        amount: p.minor_points,
                    }],
                ),
                conditional(
                    has(GUARANTEE),
                    vec![spend(GUARANTEE, self.refill())],
                    vec![],
                ),
            ],
        }
    }

    fn grand_prize(&self) -> Vec<Effect> {
        let p = self.skills;
        let bonus = capped(
            Expr::Floor {
                value: Expr::Divide {
                    left: Expr::Banger.into(),
                    right: n(10.).into(),
                }
                .into(),
            },
            if self.runtime.enhanced_passive {
                12.
            } else {
                8.
            },
        );
        let mut effects = Vec::new();
        if !self.runtime.back {
            effects.push(grant(GRAND_PRIZE));
        }
        effects.extend([
            Effect::SkillPoints {
                amount: n(p.grand_sp),
            },
            conditional(
                Condition::ElationPromoted,
                vec![Effect::GainDynamicPunchlines {
                    amount: add(n(p.grand_points), bonus),
                }],
                vec![Effect::GainPunchlines {
                    amount: p.grand_points,
                }],
            ),
        ]);
        effects
    }

    /// 开播时锁定目标并抽一次礼物，续点时沿用锁定目标。到达互动上限后等待强化普攻。
    pub(super) fn preparation(&self, opening: bool) -> Action {
        let cost = if opening {
            if self.runtime.back {
                0
            } else {
                self.skills.skill_sp_cost
            }
        } else {
            self.skills.engage_sp_cost
        };
        let mut effects = vec![Effect::PrepareSkill {
            max_uses_per_turn: if opening {
                1
            } else {
                self.skills.max_interactions as u8
            },
            count_free_sp: true,
        }];
        if cost > 0 {
            let mut pay = vec![spend(THRILL, vec![])];
            if self.runtime.rank >= 2 {
                pay.push(grant(THRILL_CRIT));
            }
            effects.push(conditional(has(THRILL), pay, vec![]));
        } else if opening && self.runtime.back {
            effects.push(Effect::SkillPoints { amount: n(1.) });
        }
        if opening {
            effects.push(grant(STREAM));
            effects.push(apply(LOCK, AbilityTarget, n(1.)));
        }
        effects.extend([
            self.draw(),
            INTERACTIONS.set(add(INTERACTIONS.read(), n(1.))),
            conditional(
                compare(
                    INTERACTIONS.read(),
                    Comparison::GreaterEqual,
                    self.skills.max_interactions,
                ),
                vec![grant(LIMIT)],
                vec![],
            ),
        ]);
        Action {
            id: if opening { SKILL } else { ENGAGE }.into(),
            kind: ActionKind::Skill,
            energy_gain: 0.,
            energy_cost: 0.,
            sp_cost: cost,
            sp_gain: 0,
            effects,
        }
    }
}
