use super::*;
use crate::characters::elation::silver_wolf_999 as wolf;
use wolf::SilverWolf999;

mod barrage;

// 建场沿用持有者的静态绑定。只在适配处读变量表和场景，角色按标量判定。
impl SilverWolf999 {
    pub(crate) const ACTION_RULES: ActionRules = ActionRules {
        allows: |id, values| {
            Self::allows(id, values.get(wolf::REMAIN).copied(), || {
                values.get(wolf::SCORE).copied()
            })
        },
        moment: Some(&MomentReplacement {
            base: wolf::ELATION,
            enhanced: wolf::ENHANCED_ELATION,
            when: |values| Self::transformed(values.get(wolf::REMAIN).copied()),
            missing: "missing enhanced Silver Wolf performance",
        }),
    };

    pub(crate) fn value_rules(&self) -> &'static [DynamicValueRule] {
        const SCORE_RULE: DynamicValueRule = DynamicValueRule {
            key: wolf::SCORE,
            limit: Some(SilverWolf999::limit_score),
            on_gain: None,
            extend_buffs_on_activation: false,
            damage_bonus: Some(|m, value| {
                m.silver_wolf_999
                    .map_or(0., |(_, kit)| kit.amplification(value))
            }),
        };
        const WITH_REWARDS: &[DynamicValueRule] = &[
            DynamicValueRule {
                on_gain: Some(|values, old, new| {
                    SilverWolf999::on_score(values.get(wolf::REMAIN).copied(), old, new)
                }),
                ..SCORE_RULE
            },
            DynamicValueRule {
                key: wolf::REMAIN,
                limit: None,
                on_gain: None,
                extend_buffs_on_activation: true,
                damage_bonus: None,
            },
        ];
        if self.score_rewards() {
            WITH_REWARDS
        } else {
            &[SCORE_RULE]
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn wolf_kit(&self, actor: usize) -> Option<SilverWolf999> {
        let (i, kit) = self.input.mechanics.silver_wolf_999?;
        (i == actor).then_some(kit)
    }

    fn wolf_var(&self, actor: usize, key: &str) -> f64 {
        self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .unwrap_or_default()
    }

    pub(in crate::engine) fn wolf_score(&self, actor: usize) -> f64 {
        self.wolf_var(actor, wolf::SCORE)
    }

    pub(in crate::engine) fn wolf_transformed(&self, actor: usize) -> bool {
        self.wolf_kit(actor).is_some()
            && SilverWolf999::transformed(
                self.units[actor].dynamic_values.get(wolf::REMAIN).copied(),
            )
    }

    pub(in crate::engine) fn wolf_weakness(&self, target: usize) -> bool {
        self.input
            .mechanics
            .silver_wolf_999
            .is_some_and(|(_, kit)| kit.adds_all_weaknesses(self.units[target].ally))
    }

    pub(in crate::engine) fn wolf_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        let Some((i, kit)) = self.input.mechanics.silver_wolf_999 else {
            return 0.;
        };
        let unit = &self.units[actor];
        kit.attribute(
            stat,
            actor == i,
            !unit.ally && self.units[i].alive(),
            || {
                unit.axis
                    .map_or(unit.unmodified_speed, |a| self.axes[a].speed)
            },
            || self.elation_promoted(i),
            || self.wolf_transformed(i),
        )
    }

    pub(in crate::engine) fn wolf_cast(
        &mut self,
        actor: usize,
        action: &Action,
    ) -> Result<(), String> {
        if let Some(kit) = self.wolf_kit(actor) {
            if let Some(effect) = kit.on_cast(action.kind, || self.elation_points(actor)) {
                self.apply_effects(actor, &action.id, &[effect])?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_punchlines(&mut self, amount: f64) -> Result<(), String> {
        if let Some((i, kit)) = self
            .input
            .mechanics
            .silver_wolf_999
            .filter(|(i, _)| self.units[*i].alive())
        {
            if let Some(score) = kit.on_punchlines(amount, || self.wolf_score(i)) {
                let next = finite(score, "hidden score")?;
                self.write_dynamic_value(i, i, wolf::SCORE, next)?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_banger(&mut self, i: usize, amount: f64) -> Result<(), String> {
        if let Some(kit) = self.wolf_kit(i).filter(|_| self.units[i].alive()) {
            if let Some((action, effect)) = kit.banger_action(amount, self.elation_promoted(i)) {
                self.apply_effects(i, action, &[effect])?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn wolf_sp(
        &mut self,
        actor: usize,
        action: &str,
        spent: u8,
    ) -> Result<(), String> {
        if let Some((i, kit)) = self.input.mechanics.silver_wolf_999 {
            if self.units[i].alive() {
                let effects = kit.on_sp(spent, actor == i, self.wolf_transformed(i));
                self.apply_effects(i, action, &effects)?;
            }
        }
        Ok(())
    }

    pub(super) fn wolf_firewall(
        &mut self,
        source: usize,
        target: usize,
        action: &str,
    ) -> Result<(), String> {
        if let Some((i, kit)) = self.input.mechanics.silver_wolf_999 {
            if let Some(effect) = kit.firewall(self.units[source].ally, self.units[target].ally) {
                self.apply_effects(i, action, &[effect])?;
            }
        }
        Ok(())
    }
}
