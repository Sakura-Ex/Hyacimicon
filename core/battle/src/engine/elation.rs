//! 独立行动轴连续施放已登记的欢愉技。按一次轴行动计入场景预算，
//! 每个施放者各自触发动作、攻击、受击与收尾事件，排队请求在轴结束后处理。
use crate::characters::elation::moment;
use crate::engine::*;

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn spawn_moment(&mut self) -> Result<(), String> {
        if let Some(config) = &self.input.mechanics.aha_moment {
            config.validate(self.input, self.input.mechanics.aha.as_ref(), true)?;
            self.register_independent(MOMENT_AXIS, config.speed, IndependentAction::Moment);
        } else if self.input.mechanics.aha.is_some() {
            return Err("missing moment for Aha".into());
        }
        Ok(())
    }

    pub(in crate::engine) fn act_moment(&mut self, _axis: usize) -> Result<(), String> {
        let config = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing moment configuration")?;
        self.actions += 1;
        trace!(
            self,
            "aha_moment_start",
            Source::Axis(_axis),
            None,
            None,
            None,
            None
        );
        // 开始时扣除现有余额，施放期间新获得的笑点留给下一次时刻。
        let consumed = std::mem::take(&mut self.independents.punchlines);
        self.independents.moment_damage = Some(0.);
        let result = moment::perform(self, config, self.input.mechanics.aha.as_ref());
        let _total = self.independents.moment_damage.take();
        result?;
        if let Some(star) = self
            .input
            .mechanics
            .aha
            .as_ref()
            .filter(|c| c.full.is_some())
        {
            let owner = self.participant(&star.owner)?;
            if let Some(used) = self.units[owner].dynamic_values.get_mut(AHA_THRESHOLD) {
                *used = 0.;
            }
            if self.elation_promoted(owner) && consumed > 0. {
                // 配置为消耗量乘 10%，小数截断时点待实测。
                self.gain_punchlines(MOMENT_AXIS, consumed * 0.1)?;
            }
        }
        trace!(
            self,
            "aha_moment_end",
            Source::Axis(_axis),
            None,
            None,
            _total,
            None
        );
        Ok(())
    }

    pub(in crate::engine) fn gain_punchlines(
        &mut self,
        action: &str,
        amount: f64,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("invalid punchline gain".into());
        }
        if self.input.mechanics.aha_moment.is_none() {
            return Err("missing moment configuration".into());
        }
        let config = self.input.mechanics.aha.as_ref();
        let total = finite(self.independents.punchlines + amount, "punchlines")?;
        self.independents.punchlines = total;
        let Some(config) = config else { return Ok(()) };
        let owner = self.participant(&config.owner)?;
        let unit = &self.units[owner];
        let trigger = config.full.is_some()
            && total >= 40.
            && amount > 0.
            && unit.alive()
            && unit
                .dynamic_values
                .get(AHA_THRESHOLD)
                .copied()
                .unwrap_or_default()
                == 0.;
        trace!(
            self,
            "punchlines",
            owner,
            None,
            Some(action),
            Some(total),
            None
        );
        if trigger {
            *self.units[owner]
                .dynamic_values
                .entry(AHA_THRESHOLD.into())
                .or_default() = 1.;
            self.change_ultimate_resource(owner, action, Target::SelfUnit, 1.)?;
            self.apply_effect(
                owner,
                action,
                &Effect::AddModifier {
                    id: AHA_CRIT.into(),
                    target: Target::AllAllies,
                    stacks: crate::expression::Expression::Constant { value: 1. },
                },
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn elation_promoted(&self, actor: usize) -> bool {
        let Some(config) = &self.input.mechanics.aha else {
            return false;
        };
        let Some(unit) = self.input.allies.get(actor) else {
            return false;
        };
        if !config.extended_manifold && self.input.mechanics.ally_row(actor) == BattleRow::Back {
            return false;
        }
        (unit.id == config.owner
            || self
                .input
                .mechanics
                .aha_moment
                .as_ref()
                .is_some_and(|m| m.performers.iter().any(|p| p.owner == unit.id)))
            && self.units.iter().any(|u| {
                u.ally
                    && u.spec.id == config.owner
                    && u.alive()
                    && u.modifiers
                        .instances
                        .iter()
                        .any(|m| m.state.id == AHA_MANIFOLD)
            })
    }

    pub(in crate::engine) fn aha_skill_build(
        &self,
        actor: usize,
        action: &Action,
    ) -> Option<&'a AhaBuild> {
        let config = self.input.mechanics.aha.as_ref()?;
        if action.kind != ActionKind::Skill
            || action.id != AHA_SKILL
            || self.units[actor].spec.id != config.owner
        {
            return None;
        }
        config.full.as_ref()
    }

    pub(in crate::engine) fn emanator(&self) -> Option<usize> {
        self.field.side(true).iter().copied().find(|&i| {
            self.units[i].alive()
                && self.units[i]
                    .modifiers
                    .instances
                    .iter()
                    .any(|m| m.state.id == AHA_EMANATOR)
        })
    }

    // 继承 Avatar_Nihilux_10_ComplexSkillAI 的 HighWP_DamageCarry。
    pub(in crate::engine) fn select_emanator(
        &self,
        actor: usize,
        build: &AhaBuild,
    ) -> Option<usize> {
        let weight = |i: usize| {
            build
                .carry_weights
                .get(self.units[i].spec.id)
                .copied()
                .unwrap_or_default()
        };
        (0..self.input.allies.len())
            .filter(|&i| i != actor && self.selectable(actor, i))
            .max_by(|&a, &b| weight(a).total_cmp(&weight(b)).then(b.cmp(&a)))
    }

    fn participant(&self, id: &str) -> Result<usize, String> {
        self.input
            .allies
            .iter()
            .position(|u| u.id == id)
            .ok_or_else(|| format!("missing performer {id}"))
    }

    fn perform_skill(&mut self, actor: usize, id: &str) -> Result<(), String> {
        if !self.can_act(actor)
            || !self
                .field
                .side(false)
                .iter()
                .any(|&i| self.units[i].alive())
        {
            return Ok(());
        }
        let action = self.units[actor]
            .spec
            .actions
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(|| format!("missing elation skill {id}"))?;
        self.act(actor, action, CastMode::Moment, None)
    }

    pub(in crate::engine) fn emanator_bonus(&self, actor: usize, stat: Attribute) -> f64 {
        let Some(moment) = &self.input.mechanics.aha_moment else {
            return 0.;
        };
        let unit = &self.units[actor];
        if !unit.ally {
            return 0.;
        }
        let mut base = if stat == Attribute::Elation {
            moment
                .elation
                .get(unit.spec.id)
                .copied()
                .unwrap_or_default()
        } else {
            0.
        };
        let Some(config) = &self.input.mechanics.aha else {
            return base;
        };
        if stat == Attribute::Elation
            && unit.spec.id == config.owner
            && config.full.as_ref().is_some_and(|b| b.point_b3)
        {
            let speed = unit
                .axis
                .map_or(unit.unmodified_speed, |i| self.axes[i].speed);
            base += if speed >= 150. {
                1.5
            } else if speed >= 125. {
                1.2
            } else {
                0.
            };
        }
        let active = moment
            .emanator_status
            .as_ref()
            .is_some_and(|id| unit.modifiers.instances.iter().any(|m| m.state.id == *id))
            && self
                .units
                .iter()
                .any(|u| u.spec.id == config.owner && u.ally && u.alive());
        if !active {
            return base;
        }
        match stat {
            Attribute::CritDamage => config.emanator_crit_damage,
            Attribute::Elation => base + config.emanator_elation,
            _ => base,
        }
    }
}

impl<F: DamageFormula> moment::MomentTurn for State<'_, F> {
    fn promoted(&self, owner: &str) -> Result<bool, String> {
        Ok(self.elation_promoted(self.participant(owner)?))
    }
    fn cast(&mut self, owner: &str, skill: &str, borrow: bool) -> Result<(), String> {
        let actor = self.participant(owner)?;
        if !borrow {
            return self.perform_skill(actor, skill);
        }
        let panel = &self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing moment")?
            .bonuses;
        self.units[actor].borrowed = Some(panel);
        self.units[actor].modifiers.currency_wars_revision += 1;
        let result = self.perform_skill(actor, skill);
        self.units[actor].borrowed = None;
        self.units[actor].modifiers.currency_wars_revision += 1;
        result
    }
}
