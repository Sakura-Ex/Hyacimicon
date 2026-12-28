//! 组装火花的普攻、终结技与欢愉技。强化普攻在命中时读取本次连线累积的互动次数。

use super::*;
use crate::model::performers::{registration::SpecialAttack, AttackContext, SkillAttack};

fn elation(target: Target, ratio: f64) -> Effect {
    Effect::ElationDamage {
        element: Fire,
        ratio,
        target,
    }
}

fn splash(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn enhanced_ratio(base: f64, increment: f64) -> Expr {
    add(n(base), scale(INTERACTIONS.read(), increment))
}

impl Kit {
    /// 先绑定开播选敌和续点条件，再按阵位登记技能。终结技额外收益取决于前台欢愉人数。
    pub(super) fn actions(
        &self,
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        team: &Team,
    ) -> Result<(), String> {
        let opening = self.preparation(true);
        scene.score_enemy_attack(
            &opening,
            Fire,
            [0, 50, 7],
            SingleAttackScoring::HealthWithNeighborFactor { strength: 200 },
        );
        let profile = if self.runtime.back {
            scene.auto_precheck(&[ENGAGE], &[SKILL], false)
        } else {
            scene.auto_precheck(&[SKILL, ENGAGE], &[BASIC, SKILL], true)
        };
        profile.tags.insert(AutoTag::PreferSkill);
        let mut actions = vec![opening, self.preparation(false), self.enhanced()];
        if !self.runtime.back {
            scene.set_energy_pool(self.skills.ultimate_cost, scene.unit().initial_energy)?;
            scene.prefer_common_attack(BASIC, Fire, [30, 30], false);
            scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
            let count = if b.traces.b2 {
                scene
                    .participants()
                    .filter(|(index, unit)| {
                        scene.line_row(*index) == Some(BattleRow::Front)
                            && team.paths.get(&unit.id) == Some(&CharacterPath::Elation)
                    })
                    .count()
            } else {
                0
            };
            actions.extend([self.basic(), self.ultimate(count)]);
        }
        actions.push(self.performance());
        scene.set_actions(actions);
        Ok(())
    }

    fn basic(&self) -> Action {
        let p = self.skills;
        let mut effects = attack_hit(
            Fire,
            AbilityTarget,
            AttackType::Direct,
            n(p.basic),
            p.basic_stance,
            self.runtime.break_damage,
        );
        effects.push(Effect::AttackFinish);
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            energy_gain: p.basic_energy,
            energy_cost: 0.,
            sp_cost: 0,
            sp_gain: p.basic_sp_gain,
            effects,
        }
    }

    /// 强化普攻先结算主目标及相邻目标。持有好活时，每次互动追加一段随机欢愉伤害。
    fn enhanced(&self) -> Action {
        let p = self.skills;
        let mut effects = vec![self.release_target()];
        effects.extend(attack_hit(
            Fire,
            AbilityTarget,
            AttackType::Direct,
            enhanced_ratio(p.enhanced, p.increment),
            p.enhanced_stance[0] / 3.,
            self.runtime.break_damage,
        ));
        effects.push(splash(attack_hit(
            Fire,
            ContextTarget,
            AttackType::Direct,
            enhanced_ratio(p.enhanced_splash, p.increment_splash),
            p.enhanced_stance[2] / 3.,
            self.runtime.break_damage,
        )));
        let mut bounce = vec![elation(ContextTarget, p.echo_bounce)];
        if let Some(br) = self.runtime.break_damage {
            bounce.push(attack_toughness(Fire, ContextTarget, p.echo_stance, br));
        }
        effects.push(conditional(
            Condition::HasBanger,
            vec![
                elation(AbilityTarget, p.echo),
                splash(vec![elation(ContextTarget, p.echo_splash)]),
                Effect::Repeat {
                    count: INTERACTIONS.read(),
                    effects: vec![Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::Blast,
                            order: TargetOrder::Random,
                            count: Some(1),
                            ..TargetSelection::new(TargetSide::Opposing)
                        },
                        effects: bounce,
                    }],
                },
            ],
            vec![],
        ));
        effects.extend([Effect::AttackFinish, self.reset_draws()]);
        if self.runtime.back {
            effects.push(Effect::SkillPoints {
                amount: n(self.refund),
            });
        }
        Action {
            id: ENHANCED.into(),
            kind: ActionKind::Basic,
            energy_gain: p.enhanced_energy,
            energy_cost: 0.,
            sp_cost: 0,
            sp_gain: p.enhanced_sp_gain,
            effects,
        }
    }

    fn ultimate(&self, count: usize) -> Action {
        let p = self.skills;
        let (extra, thrill) = match count {
            0 => (0., 0.),
            1 => (PUNCHLINES_ONE, THRILL_ONE),
            2 => (PUNCHLINES_TWO, THRILL_TWO),
            _ => (PUNCHLINES_THREE_PLUS, THRILL_THREE_PLUS),
        };
        let mut effects = Vec::new();
        if self.runtime.rank >= 4 {
            effects.push(Effect::GainPunchlines {
                amount: E4_PUNCHLINES,
            });
        }
        effects.push(Effect::GainPunchlines {
            amount: p.ultimate_points + extra,
        });
        if thrill > 0. {
            effects.push(stream::thrill(thrill));
        }
        let ratio = add(
            n(p.ultimate),
            scale(
                Expr::Attribute {
                    stat: Attribute::Elation,
                    read: Read::Total,
                },
                p.ultimate_elation,
            ),
        );
        effects.extend(attack_hit(
            Fire,
            AllEnemies,
            AttackType::Ultimate,
            ratio,
            p.ultimate_stance,
            self.runtime.break_damage,
        ));
        effects.push(conditional(
            Condition::HasBanger,
            vec![elation(AllEnemies, p.ultimate_echo)],
            vec![],
        ));
        effects.push(Effect::AttackFinish);
        Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            energy_gain: p.ultimate_energy,
            energy_cost: p.ultimate_cost,
            sp_cost: 0,
            sp_gain: 0,
            effects,
        }
    }

    /// 登记欢愉技的群攻和逐段弹射。前台火花在弹射前获得爆点。
    fn performance(&self) -> Action {
        let p = self.skills;
        let mut effects = vec![conditional(
            Condition::ElationPromoted,
            vec![elation(
                AllEnemies,
                p.area * self.runtime.promoted_multiplier(),
            )],
            vec![elation(AllEnemies, p.area)],
        )];
        if let Some(br) = self.runtime.break_damage {
            effects.push(attack_toughness(
                Fire,
                AllEnemies,
                p.elation_stance[1] / 3.,
                br,
            ));
        }
        if !self.runtime.back {
            effects.push(stream::thrill(p.thrill));
        }
        effects.extend([Effect::PerformerSequence, Effect::AttackFinish]);
        Action {
            id: ELATION.into(),
            kind: ActionKind::Elation,
            energy_gain: if self.runtime.back {
                0.
            } else {
                p.elation_energy
            },
            energy_cost: 0.,
            sp_cost: 0,
            sp_gain: 0,
            effects,
        }
    }
}

impl Sparxie {
    fn promoted_multiplier(&self) -> f64 {
        if self.enhanced_passive {
            2.2
        } else {
            1.5
        }
    }
}

impl SpecialAttack for Sparxie {
    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        _: Option<&str>,
        attack: SkillAttack,
    ) -> Result<(), String> {
        if !matches!(attack, SkillAttack::Sequence) {
            return Err("unexpected Sparxie attack".into());
        }
        let count = if self.rank >= 6 {
            let extra = (ctx.points() / E6_PUNCHLINES_PER_HIT).floor();
            (f64::from(self.bounces) + extra).min(E6_HIT_CAP) as u8
        } else {
            self.bounces
        };
        let ratio = if ctx.promoted() {
            self.bounce * self.promoted_multiplier()
        } else {
            self.bounce
        };
        for _ in 0..count {
            if !ctx.alive() || ctx.enemy_count()? == 0 {
                break;
            }
            ctx.random_segment(&mut |hit| {
                hit.elation_hit(Fire, ratio, ContextTarget)?;
                if let Some(br) = self.break_damage {
                    hit.toughness(Fire, self.bounce_stance, br, ContextTarget)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}
