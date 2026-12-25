//! 万敌的普通动作、强化战技和血仇入态动作。
use super::*;

/// 同一段的主目标和邻位共享攻击段，两个半段分别触发命中与削韧。
pub(super) fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element: Imaginary },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Imaginary,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}
/// 主目标与相邻目标共用命中段，独立结算各自的伤害和削韧。
fn blast(b: &CharacterBuild, kind: AttackType, ratio: [f64; 2], stance: [f64; 2]) -> Effect {
    let mut effects = hit(b, AbilityTarget, kind, ratio[0], stance[0]);
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, kind, ratio[1], stance[1]),
    });
    Effect::AttackSegment { effects }
}
/// 按当前生命付费，最低保留一点生命。
fn consume(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Current { ratio },
        minimum_hp: 1.,
        target: SelfUnit,
    }
}
/// 构造万敌不消耗战技点的动作，普攻回点和终结技费用由调用处补充。
fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain,
        energy_cost: 0.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

impl Mydei {
    /// 普通战技消耗当前生命。终结技的主目标标记持续到下次弑神登神或重新指定。
    pub(super) fn front_actions(&self, b: &CharacterBuild, skill: f64) -> Vec<Action> {
        let rank = u8::from(b.eidolons >= 3);
        let basic = 0.2 + 0.05 * f64::from(b.levels.basic + rank);
        let ult = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
        vec![
            action(
                SKILL,
                ActionKind::Skill,
                30.,
                vec![
                    consume(0.5),
                    blast(
                        b,
                        AttackType::Direct,
                        [0.45 + 0.045 * skill, 0.25 + 0.025 * skill],
                        [20., 10.],
                    ),
                    Effect::AttackFinish,
                ],
            ),
            Action {
                sp_gain: 1,
                ..action(
                    BASIC,
                    ActionKind::Basic,
                    20.,
                    hit(b, AbilityTarget, AttackType::Direct, basic, 10.),
                )
            },
            Action {
                energy_cost: 160.,
                ..action(
                    ULT,
                    ActionKind::Ultimate,
                    5.,
                    vec![
                        heal(0.15 + 0.005 * ult),
                        self.gain(n(20.)),
                        blast(
                            b,
                            AttackType::Ultimate,
                            [0.96 + 0.064 * ult, 0.6 + 0.04 * ult],
                            [20., 20.],
                        ),
                        Effect::AttackFinish,
                        Effect::WithTargets {
                            selection: TargetSelection {
                                area: TargetArea::Blast,
                                ..TargetSelection::new(TargetSide::Opposing)
                            },
                            effects: vec![apply(TAUNT, ContextTarget)],
                        },
                        revoke(MARK),
                        apply(MARK, AbilityTarget),
                    ],
                )
            },
        ]
    }

    /// 弑王每回合自动施放。弑神占用独立额外回合，扣费后两段各占一半倍率和削韧。
    pub(super) fn enhanced(
        &self,
        b: &CharacterBuild,
        back: Option<Back>,
        skill: f64,
        cost: f64,
    ) -> [Action; 2] {
        let (king, god, stance, energy, recovery) = match back {
            Some(back) => (
                [back.king, back.king * 0.5],
                [back.god, back.god * 0.6],
                [20., 10.],
                [0., 0.],
                Some(back.recovery),
            ),
            None => (
                [0.55 + 0.055 * skill, 0.33 + 0.033 * skill],
                [1.4 + 0.14 * skill, 0.84 + 0.084 * skill],
                [30., 20.],
                [30., 10.],
                None,
            ),
        };
        let king = action(
            KING,
            ActionKind::Skill,
            energy[0],
            vec![
                consume(0.35),
                blast(b, AttackType::Direct, king, [20., 10.]),
                Effect::AttackFinish,
            ],
        );
        let mut effects = vec![self
            .vars
            .charge
            .set(plus(self.vars.charge.read(), n(-cost)))];
        for _ in 0..2 {
            effects.push(if b.eidolons >= 1 {
                Effect::AttackSegment {
                    effects: hit(
                        b,
                        AllEnemies,
                        AttackType::Direct,
                        (god[0] + 0.3) * 0.5,
                        stance[0] * 0.5,
                    ),
                }
            } else {
                blast(
                    b,
                    AttackType::Direct,
                    god.map(|v| v * 0.5),
                    stance.map(|v| v * 0.5),
                )
            });
        }
        effects.push(Effect::AttackFinish);
        if let Some(ratio) = recovery {
            effects.push(heal(ratio));
        } else {
            effects.push(revoke(MARK));
        }
        [king, action(GOD, ActionKind::Skill, energy[1], effects)]
    }

    /// 血仇通过自身增益插入窗口生效。本人自然回合内入态时提前下一条行动轴。
    pub(super) fn entry(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        back: bool,
    ) -> Action {
        let mut effects = vec![];
        if !back {
            effects.push(
                self.vars
                    .charge
                    .set(plus(self.vars.charge.read(), n(-100.))),
            );
        }
        effects.push(apply(FORM, SelfUnit));
        if !back {
            let level = b.levels.talent + 2 * u8::from(b.eidolons >= 5);
            effects.push(heal(0.15 + 0.01 * growth(level)));
        }
        effects.push(Effect::Conditional {
            condition: compare(self.vars.turn.read(), Comparison::Equal, 1.),
            then_effects: vec![Effect::AdvanceNext {
                fraction: 1.,
                target: SelfUnit,
            }],
            else_effects: vec![Effect::Advance {
                fraction: 1.,
                target: SelfUnit,
            }],
        });
        listen(
            scene,
            BattleEvent::TurnStart,
            true,
            vec![self.vars.turn.set(n(1.))],
        );
        listen(
            scene,
            BattleEvent::TurnEnd,
            true,
            vec![self.vars.turn.set(n(0.))],
        );
        let mut conditions = vec![not(form()), Condition::HasSelectableEnemy];
        if !back {
            conditions.push(compare(
                self.vars.charge.read(),
                Comparison::GreaterEqual,
                100.,
            ));
        }
        scene.set_insert_ability_priority(ENTER.name(), InsertAbilityPriority::BuffSelf);
        scene.add_persistent_listener(
            all(conditions),
            PersistentResponse::InsertEffects {
                action: ENTER.into(),
            },
        );
        Action::insert_effects(ENTER.name(), effects)
    }
}
