//! 绯英的选敌与伤害结算。终结技逐段重选存活目标，所有段共用施放时的增幅。
mod generated_ai;
use super::*;
use crate::model::performers::{registration::SpecialAttack, AttackContext, SkillAttack};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain,
        energy_cost: if kind == ActionKind::Ultimate {
            240.
        } else {
            0.
        },
        sp_gain: u8::from(kind == ActionKind::Basic),
        sp_cost: 0,
        effects,
    }
}

fn echo(target: Target, ratio: f64) -> Effect {
    Effect::Conditional {
        condition: Condition::HasBanger,
        then_effects: vec![Effect::ElationAdditionalDamage {
            element: Physical,
            ratio,
            target,
            highest_banger: false,
        }],
        else_effects: vec![],
    }
}

impl Evanescia {
    fn skill(&self) -> Action {
        let mut effects = Vec::new();
        for fraction in [0.2, 0.2, 0.2, 0.4] {
            effects.extend(attack_hit(
                Physical,
                AbilityTarget,
                AttackType::Direct,
                n(self.skill * fraction),
                20. * fraction,
                self.break_damage,
            ));
        }
        let mut splash = attack_hit(
            Physical,
            ContextTarget,
            AttackType::Direct,
            n(self.skill * 0.5),
            10.,
            self.break_damage,
        );
        splash.push(echo(ContextTarget, self.skill_echo));
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Splash,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: splash,
        });
        effects.push(echo(AbilityTarget, self.skill_echo));
        effects.push(Effect::AttackFinish);
        effects.push(Effect::GainPunchlines {
            amount: self.punchlines,
        });
        let mut cast = action(
            SKILL,
            ActionKind::Skill,
            if self.back { 0. } else { 30. },
            effects,
        );
        cast.sp_cost = u8::from(!self.back);
        cast
    }

    fn fox(&self) -> Action {
        let mut effects = Vec::new();
        if self.expose {
            effects.push(apply(EXPOSE, AllEnemies));
        }
        effects.extend(attack_hit(
            Physical,
            AllEnemies,
            AttackType::Insert,
            n(self.fox),
            10.,
            self.break_damage,
        ));
        effects.push(echo(AllEnemies, self.fox_echo));
        effects.push(Effect::AttackFinish);
        effects.push(Effect::RegenerateEnergy {
            amount: n(self.fox_energy),
            target: SelfUnit,
        });
        action(FOX, ActionKind::FollowUp, 0., effects)
    }

    fn performance(&self) -> Action {
        let mut effects = vec![Effect::ElationDamage {
            element: Physical,
            ratio: self.performance,
            target: AllEnemies,
        }];
        if let Some(br) = self.break_damage {
            effects.push(attack_toughness(Physical, AllEnemies, 20., br));
        }
        effects.extend([Effect::AttackFinish, Effect::GainBanger { amount: 5. }]);
        if self.rank >= 1 {
            effects.push(Effect::GainBanger { amount: 10. });
        }
        action(ELATION, ActionKind::Elation, 5., effects)
    }

    /// 后台保留自动战技、终结技、追击和欢愉技。前台另有普攻和可选的秘技开场。
    pub(super) fn actions(&self, scene: &mut CharacterSetup<'_>, build: &CharacterBuild) {
        let mut actions = vec![self.skill()];
        if !self.back {
            actions.push(action(
                BASIC,
                ActionKind::Basic,
                20.,
                attack_hit(
                    Physical,
                    AbilityTarget,
                    AttackType::Direct,
                    n(self.basic),
                    10.,
                    self.break_damage,
                ),
            ));
            scene.register_blast(
                BASIC,
                Physical,
                generated_ai::BASIC_WEIGHTS,
                false,
                SingleAttackScoring::HealthWithBase {
                    fixed: generated_ai::BASIC_FIXED,
                },
            );
        }
        if self.back {
            scene.auto_precheck(&[], &[SKILL], true);
            scene.set_auto_ultimate_priority(generated_ai::BACK_PRIORITY);
        } else {
            generated_ai::install(scene, BASIC, SKILL);
            scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
        }
        scene.register_blast(
            SKILL,
            Physical,
            generated_ai::SKILL_WEIGHTS,
            self.back,
            SingleAttackScoring::HealthWithNeighborFactor {
                strength: generated_ai::STRENGTH,
            },
        );
        actions.extend([
            action(
                ULT,
                ActionKind::Ultimate,
                5.,
                vec![Effect::PerformerSequence],
            ),
            self.fox(),
            self.performance(),
        ]);
        scene.set_actions(actions);
        if build.technique && !self.back {
            let mut effects = attack_hit(
                Physical,
                AllEnemies,
                AttackType::Maze,
                n(1.),
                20.,
                self.break_damage,
            );
            effects.extend([Effect::AttackFinish, Effect::GainBanger { amount: 20. }]);
            scene.add_opening(priority::EnterBattle::CharacterDamage, effects);
        }
    }

    fn ultimate_hit(
        &self,
        ctx: &mut dyn AttackContext,
        target: Target,
        factor: f64,
        direct: f64,
        echo: f64,
        stance: f64,
    ) -> Result<(), String> {
        ctx.effects(&[attack_damage(
            Physical,
            target,
            AttackType::Ultimate,
            n(direct * factor),
        )])?;
        if let Some(br) = self.break_damage {
            ctx.toughness(Physical, stance, br, target)?;
        }
        let held = ctx.banger();
        if held > 0. {
            let correction = ctx.multiplier(held.max(480.)) / ctx.multiplier(ctx.points());
            ctx.elation_hit(Physical, echo * factor * correction, target)?;
        }
        Ok(())
    }
}

impl SpecialAttack for Evanescia {
    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        _: Option<&str>,
        _: SkillAttack,
    ) -> Result<(), String> {
        let extra = if self.extra_hits && !self.back {
            match ctx.enemy_count()? {
                1 => 4,
                2 => 2,
                _ => 1,
            }
        } else {
            0
        };
        let factor = 1. + self.moon + ctx.value(runtime::BOOST);
        ctx.write(runtime::BOOST, 0.)?;
        self.ultimate_hit(
            ctx,
            AllEnemies,
            factor,
            self.ultimate,
            self.ultimate_echo,
            20.,
        )?;
        for _ in 0..5 + extra {
            if !ctx.alive() || ctx.enemy_count()? == 0 {
                break;
            }
            ctx.random_segment(&mut |hit| {
                self.ultimate_hit(
                    hit,
                    ContextTarget,
                    factor,
                    self.bounce,
                    self.bounce_echo,
                    5.,
                )
            })?;
        }
        ctx.effects(&[Effect::AttackFinish])?;
        runtime::finish_ultimate(self, ctx)
    }
}
