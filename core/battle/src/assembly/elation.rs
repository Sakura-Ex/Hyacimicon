//! 组装星神★阿哈，并在整队联动后核对阿哈时刻。
use crate::characters::elation::aha::aha_keys;
use crate::model::*;

impl CharacterSetup<'_> {
    /// 登记唯一的压轴和共享轴，等后续队友装好技能再核对参演名单。
    pub(super) fn install_finale(
        &mut self,
        mut moment: AhaMoment,
        config: AhaStar,
        action: Action,
    ) -> Result<(), String> {
        moment.performers.sort_by_key(|p| p.number);
        if self.mechanics.aha_moment.is_some() || self.mechanics.aha.is_some() {
            return Err("duplicate Aha moment or star".into());
        }
        if self.allies[self.index()]
            .actions
            .iter()
            .any(|a| a.id == config.finale)
        {
            return Err("duplicate Aha finale".into());
        }
        self.add_action(action);
        self.mechanics.aha = Some(config);
        self.mechanics.aha_moment = Some(moment);
        Ok(())
    }

    /// 接管队伍的阿哈时刻，安装本体技能、形态压轴和欠债。
    /// 愿力上限十点，终结技消耗八点。一魂入场获得五点，开场笑点由战斗事件发放。
    pub(crate) fn install_aha_build(
        &mut self,
        mut build: AhaBuild,
        variant: Option<(u32, u8)>,
    ) -> Result<(), String> {
        let eidolons = build.eidolons;
        let mut moment = self
            .moment
            .take()
            .ok_or("Aha requires team moment settings")?;
        let index = self.index();
        let owner = self.owner().to_owned();
        let owner = owner.as_str();
        if moment
            .emanator_status
            .as_deref()
            .is_some_and(|id| id != aha_keys::EMANATOR.name())
            || build.carry_weights.values().any(|v| !v.is_finite())
            || self.has_ultimate_resource()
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
                    .element_profile(&u.id)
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
        for (id, definition) in kit.modifiers {
            self.register_modifier(id.name(), definition, None)
                .map_err(|id| format!("duplicate Aha status {id}"))?;
        }
        for (key, value) in kit.variables {
            if let Err(error) = self.set_variable(key, value) {
                if self.value(key.name()).is_some() {
                    return Err(format!("duplicate Aha variable {}", key.name()));
                }
                return Err(error);
            }
        }
        moment.emanator_status = Some(aha_keys::EMANATOR.into());
        let finale = if let Some((id, stars)) = variant {
            self.install_aha_front(id, stars, moment, build)?
        } else {
            let finale = crate::characters::elation::aha::base_finale();
            let id = finale.id;
            let action = finale.action(&build);
            let config = AhaStar {
                owner: owner.into(),
                build,
                finale: id.into(),
                extended_manifold: false,
                emanator_elation: 0.,
                emanator_crit_damage: 0.,
            };
            self.install_finale(moment, config, action)?;
            id
        };
        let unit = &mut self.allies[index];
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
        self.set_ally_target(aha_keys::SKILL.name(), None);
        self.register_resource(ResourceDefinition::paid(0., 10., 8.))?;
        self.add_opening(priority::EnterBattle::BeforeBattle, kit.opening);
        self.set_insert_ability_priority(aha_keys::FOLLOW_UP.name(), InsertAbilityPriority::Attack);
        self.add_triggers(kit.triggers);
        if self
            .mechanics
            .aha
            .as_ref()
            .is_none_or(|star| star.finale != finale.name())
        {
            return Err("missing Aha sequence".into());
        }
        let wish = crate::characters::elation::aha::wish_after(owner, finale);
        self.add_trigger(wish);
        self.install_aha_debt(eidolons)
    }
}

impl Scenario {
    /// 整队联动完成后，核对星神已登记的共享轴、参演动作和压轴。
    /// 无星神时，按参演编号排序并校验通过后写入共享轴。无人参演时跳过安装。
    pub(super) fn install_team_moment(&mut self, moment: Option<AhaMoment>) -> Result<(), String> {
        if let Some(mut moment) = moment.filter(|m| !m.performers.is_empty()) {
            moment.performers.sort_by_key(|p| p.number);
            moment.validate(self, false)?;
            self.mechanics.aha_moment = Some(moment);
        } else if let Some(moment) = &self.mechanics.aha_moment {
            moment.validate(self, true)?;
        }
        Ok(())
    }
}
