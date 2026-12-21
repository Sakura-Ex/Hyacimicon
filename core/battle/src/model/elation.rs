use crate::model::*;
impl Scenario {
    pub(super) fn lineup_aha(
        &mut self,
        _: usize,
        input: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &mut super::lineup::Team,
    ) -> Result<(), String> {
        let moment = team
            .input
            .moment
            .take()
            .ok_or("Aha requires team moment settings")?;
        let l = input.levels;
        // AvatarRankConfig 151103、151105。玩法替换的压轴另按星级计算。
        let e3 = u8::from(input.eidolons >= 3);
        let e5 = u8::from(input.eidolons >= 5);
        let build = AhaBuild {
            basic_level: l.basic + e3,
            skill_level: l.skill + 2 * e5,
            ultimate_level: l.ultimate + 2 * e3,
            talent_level: l.talent + 2 * e5,
            elation_level: l.elation + e3 + e5,
            point_b1: input.traces.b1,
            point_b2: input.traces.b2,
            point_b3: input.traces.b3,
            break_damage: input.break_damage,
            ally_elements: team.elements.clone(),
            carry_weights: team
                .input
                .scores
                .iter()
                .map(|(id, score)| (id.clone(), score.carry_weight))
                .collect(),
            ..Default::default()
        };
        let variant = (reg.form != CharacterForm::Base).then_some((reg.id, input.stars));
        self.install_aha_build(&input.owner, moment, build, variant, Some(input.eidolons))
    }

    /// 常规星神★阿哈，使用 151120 的原版倍率和分摊比例。
    pub fn add_base_aha(
        &mut self,
        owner: &str,
        moment: AhaMoment,
        build: AhaBuild,
    ) -> Result<(), String> {
        self.assemble_individual(|scene| scene.install_aha_build(owner, moment, build, None, None))
    }

    pub(crate) fn install_finale(
        &mut self,
        mut moment: AhaMoment,
        config: AhaStar,
        action: Action,
    ) -> Result<usize, String> {
        moment.performers.sort_by_key(|p| p.number);
        let i = moment
            .validate(self, Some(&config), false)?
            .ok_or("missing Aha owner")?;
        self.allies[i].actions.push(action);
        self.mechanics.aha = Some(config);
        self.mechanics.aha_moment = Some(moment);
        Ok(i)
    }

    pub(super) fn install_aha_build(
        &mut self,
        owner: &str,
        mut moment: AhaMoment,
        mut build: AhaBuild,
        variant: Option<(u32, u8)>,
        eidolons: Option<u8>,
    ) -> Result<(), String> {
        if moment
            .emanator_status
            .as_deref()
            .is_some_and(|id| id != AHA_EMANATOR)
            || !(0.0..=10.).contains(&build.initial_wish)
            || !build.initial_punchlines.is_finite()
            || build.initial_punchlines < 0.
            || build.carry_weights.values().any(|v| !v.is_finite())
            || self.mechanics.ultimate_resources.contains_key(owner)
            || self.mechanics.ally_target_actions.contains_key(owner)
        {
            return Err("incompatible Aha build".into());
        }
        for id in build.carry_weights.keys().chain(build.ally_elements.keys()) {
            if !self.allies.iter().any(|u| &u.id == id) {
                return Err(format!("unknown Aha ally {id}"));
            }
        }
        for (i, u) in self.participants() {
            if u.id == owner
                || !build.point_b1
                || matches!(
                    self.mechanics.ally_positions.get(i),
                    Some(BattlePosition::Beyond)
                )
            {
                continue;
            }
            if !build.ally_elements.contains_key(&u.id) {
                let panel = self
                    .mechanics
                    .element_profiles
                    .get(&u.id)
                    .ok_or_else(|| format!("missing element for {}", u.id))?;
                if panel.damage_bonus.len() != 1 {
                    return Err(format!("specify ally_elements for {}", u.id));
                }
                if let Some(&element) = panel.damage_bonus.keys().next() {
                    build.ally_elements.insert(u.id.clone(), element);
                }
            }
        }
        let kit = crate::characters::elation::aha::base(owner, &build)?;
        let m = &mut self.mechanics;
        for (id, definition) in kit.modifiers {
            if m.modifier_definitions
                .insert(id.clone(), definition)
                .is_some()
                || m.status_rules.contains_key(&id)
            {
                return Err(format!("duplicate Aha status {id}"));
            }
        }
        let vars = m.dynamic_values.entry(owner.into()).or_default();
        for (key, value) in kit.variables {
            if vars.insert(key.clone(), value).is_some() {
                return Err(format!("duplicate Aha variable {key}"));
            }
        }
        moment.emanator_status = Some(AHA_EMANATOR.into());
        if let Some((id, stars)) = variant {
            self.install_aha_front(owner, id, stars, moment)?;
        } else {
            let action = crate::characters::elation::aha::base_finale(build.elation_level)?;
            let config = AhaStar {
                owner: owner.into(),
                full: None,
                finale: action.id.clone(),
                extended_manifold: false,
                emanator_elation: 0.,
                emanator_crit_damage: 0.,
            };
            self.install_finale(moment, config, action)?;
        }
        let config = self.mechanics.aha.as_mut().ok_or("missing Aha sequence")?;
        let unit = self
            .allies
            .iter_mut()
            .find(|u| u.id == owner)
            .ok_or("missing Aha")?;
        if unit
            .actions
            .iter()
            .any(|a| kit.actions.iter().any(|new| a.id == new.id))
        {
            return Err("duplicate Aha action".into());
        }
        // 替换占位普攻、战技、终结技，保留已登记的其他被动追击。
        unit.actions
            .retain(|a| matches!(a.kind, ActionKind::FollowUp | ActionKind::Elation));
        unit.actions.extend(kit.actions);
        self.mechanics
            .ally_target_actions
            .insert(owner.into(), [AHA_SKILL.to_owned()].into());
        self.mechanics.ultimate_resources.insert(
            owner.into(),
            UltimateResource {
                initial: build.initial_wish,
                maximum: 10.,
                cost: 8.,
            },
        );
        self.mechanics.triggers.extend(kit.triggers);
        self.mechanics
            .triggers
            .push(crate::characters::elation::aha::wish_after(
                owner,
                &config.finale,
            ));
        config.full = Some(build);
        self.install_aha_debt(owner, eidolons)
    }
}

impl AhaMoment {
    pub(crate) fn validate(
        &self,
        scene: &Scenario,
        star: Option<&AhaStar>,
        installed: bool,
    ) -> Result<Option<usize>, String> {
        let m = &scene.mechanics;
        let moment = self;
        let b = &moment.bonuses;
        if m.aha_moment.is_some() != installed
            || m.aha.is_some() != (installed && star.is_some())
            || (star.is_some_and(|s| s.extended_manifold)
                && m.currency_wars.len() != scene.allies.len())
            || (star.is_none() && moment.performers.is_empty())
            || moment.speed <= 0.
            || !moment.speed.is_finite()
            || !(10000. / moment.speed).is_finite()
            || moment.base_damage <= 0.
            || [
                moment.base_damage,
                star.map_or(0., |s| s.emanator_elation),
                star.map_or(0., |s| s.emanator_crit_damage),
                b.front_strength,
                b.back_strength,
                b.damage_bonus,
                b.lucky_hit_rate,
                b.lucky_hit_damage,
                b.break_efficiency,
                b.break_effect,
            ]
            .into_iter()
            .any(|v| !v.is_finite() || v < 0.)
            || scene
                .allies
                .iter()
                .chain(scene.waves.iter().flatten())
                .any(|u| u.id == MOMENT_AXIS)
            || m.memosprites.iter().any(|s| s.unit.id == MOMENT_AXIS)
            || m.traditional_summons.iter().any(|s| s.id == MOMENT_AXIS)
            || m.starskiff.as_ref().is_some_and(|s| s.id == MOMENT_AXIS)
            || m.opening_battle_event
                .as_ref()
                .is_some_and(|s| s.id == MOMENT_AXIS)
        {
            return Err("invalid or duplicate Aha moment or missing currency wars panels".into());
        }
        if let Some(id) = &moment.emanator_status {
            if id.trim().is_empty()
                || !m.modifier_definitions.contains_key(id)
                || m.status_rules
                    .get(id)
                    .is_some_and(|rule| rule.kind != StatusKind::Buff)
            {
                return Err(format!("expected a registered emanator buff {id:?}"));
            }
        }
        let ally = |id: &str| {
            let mut found = scene.participants().filter(|(_, u)| u.id == id);
            found
                .next()
                .filter(|_| !id.is_empty() && found.next().is_none())
                .ok_or_else(|| format!("expected unique Aha participant {id:?}"))
        };
        if let Some(source) = &moment.bonus_source {
            let (i, _) = ally(source)?;
            if i >= m.currency_wars.len() {
                return Err("missing Aha bonus source panel".into());
            }
        }
        for (owner, rules) in &m.elation_skills {
            ally(owner)?;
            if rules.extra_banger_turns > u8::MAX - 2
                || [
                    rules.borrow,
                    rules.fixed_punchlines,
                    rules.merrymaking,
                    rules.aha_speed_bonus,
                ]
                .into_iter()
                .any(|v| !v.is_finite() || v < 0.)
            {
                return Err(format!("invalid elation skill rules for {owner}"));
            }
        }
        let index = if let Some(star) = star {
            let (index, unit) = ally(&star.owner)?;
            if m.line_row(index) != Some(BattleRow::Front)
                || star.finale.is_empty()
                || (!installed && unit.actions.iter().any(|a| a.id == star.finale))
            {
                return Err("invalid front Aha or duplicate finale".into());
            }
            if installed {
                check_skill(unit, &star.finale)?;
            }
            Some(index)
        } else {
            None
        };
        for (id, value) in &moment.elation {
            ally(id)?;
            if !value.is_finite() || *value < 0. {
                return Err("invalid elation".into());
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        if let Some(s) = star {
            seen.insert(&s.owner);
        };
        let mut last = None;
        for p in &moment.performers {
            if !seen.insert(&p.owner) || last.is_some_and(|n| n >= p.number) {
                return Err("duplicate performer or invalid performance order".into());
            }
            last = Some(p.number);
            let (i, unit) = ally(&p.owner)?;
            if m.line_row(i).is_none() {
                return Err(format!("performer {:?} must be in a battle row", p.owner));
            }
            check_skill(unit, &p.action)?;
            if let Some(id) = &p.promoted_action {
                check_skill(unit, id)?;
            }
        }
        Ok(index)
    }
}

fn check_skill(unit: &Unit, id: &str) -> Result<(), String> {
    let mut actions = unit.actions.iter().filter(|a| a.id == id);
    if id.is_empty()
        || !actions
            .next()
            .is_some_and(|a| a.kind == ActionKind::Elation && a.sp_cost == 0 && a.energy_cost == 0.)
        || actions.next().is_some()
    {
        return Err(format!(
            "expected unique cost-free elation skill {:?}/{id}",
            unit.id
        ));
    }
    Ok(())
}

impl Scenario {
    /// 星神已在自身安装时接管时刻。剩余队伍只在有参演者时启用共享轴。
    pub(super) fn install_team_moment(&mut self, moment: Option<AhaMoment>) -> Result<(), String> {
        if let Some(moment) = moment.filter(|m| !m.performers.is_empty()) {
            self.enable_aha_moment(moment)?;
        }
        Ok(())
    }

    /// 未上阵星神时同样可以开启阿哈时刻。每场战斗最多一条共享轴。
    pub fn enable_aha_moment(&mut self, mut moment: AhaMoment) -> Result<(), String> {
        moment.performers.sort_by_key(|p| p.number);
        moment.validate(self, None, false)?;
        self.mechanics.aha_moment = Some(moment);
        Ok(())
    }
}
