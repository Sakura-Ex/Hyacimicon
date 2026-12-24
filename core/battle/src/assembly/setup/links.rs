use crate::characters::remembrance::cyrene::blessings;
use crate::currency_wars::{
    characters::destruction::phainon::entry as phainon, soulglad, twin_dragons,
};
use crate::model::*;

impl Scenario {
    pub(in crate::assembly) fn apply_soulglad_promotion(
        &mut self,
        lineup: &mut [CharacterBuild],
        seed: u64,
    ) -> Result<(), String> {
        let m = &mut self.mechanics;
        if lineup.len() != self.allies.len()
            || (!m.ally_positions.is_empty() && m.ally_positions.len() != lineup.len())
            || lineup
                .iter()
                .zip(&self.allies)
                .any(|(b, a)| b.owner != a.id)
            || (!m.currency_wars.is_empty() && m.currency_wars.len() != lineup.len())
        {
            return Err("expected matching allies and panels for star promotion".into());
        }
        let Some(promotion) =
            soulglad::promotion(lineup, seed, |i| m.lineup_row(i, Some(&lineup[i])))
        else {
            return Ok(());
        };
        let i = promotion.index;
        let ally = &mut self.allies[i];
        let initial_hp = ally.initial_hp * promotion.hp_factor;
        let max_hp = ally.stats.max_hp * promotion.hp_factor;
        let speed = ally.stats.speed * promotion.speed_factor;
        if !initial_hp.is_finite() || !max_hp.is_finite() || !speed.is_finite() {
            return Err("non-finite Soulglad promotion stats".into());
        }
        ally.initial_hp = initial_hp;
        ally.stats.max_hp = max_hp;
        ally.stats.speed = speed;
        if m.currency_wars.is_empty() {
            m.currency_wars = lineup
                .iter()
                .enumerate()
                .map(|(j, build)| m.lineup_panel(j, Some(build)))
                .collect();
        }
        let panel = &mut m.currency_wars[i];
        panel.front.base = promotion.front_base;
        if let Some(base) = promotion.back_base {
            panel.back.base = base;
        }
        lineup[i].stars += 1;
        m.characters.soulglad_applied = true;
        Ok(())
    }

    /// 在整队事务内清理转化者的配置。调用方用返回的原下标同步队员、配置和装备。
    pub(in crate::assembly) fn convert_front_allies(
        &mut self,
        slots: &[Option<&CharacterBuild>],
        team: &mut TeamBuild,
    ) -> Result<Vec<usize>, String> {
        let m = &mut self.mechanics;
        let lengths_match = [
            m.currency_wars.len(),
            m.ally_positions.len(),
            m.opening_ally_shield_percent.len(),
            m.ally_damage_percent.len(),
        ]
        .into_iter()
        .all(|len| len == 0 || len == slots.len());
        let (converted, flame) = phainon::enter(
            slots,
            team.phainon_flame,
            lengths_match,
            |i| m.line_row(i),
            |i| {
                let unit = &self.allies[i];
                (!unit.actions.is_empty() && !waiting(&unit.actions))
                    || m.memosprites.iter().any(|s| s.owner == unit.id)
                    || m.traditional_summons.iter().any(|s| s.owner == unit.id)
                    || m.aha.as_ref().is_some_and(|star| star.owner == unit.id)
            },
        )?;
        if converted.is_empty() {
            return Ok(converted);
        }
        // 先固定原格号，再逆序删除。留场者的扩散距离仍按原格计算。
        if m.ally_positions.is_empty() {
            let mut next = [0; 2];
            m.ally_positions = (0..slots.len())
                .map(|i| {
                    let row = m.ally_row(i);
                    let slot = &mut next[usize::from(row == BattleRow::Back)];
                    let position = BattlePosition::Line { row, slot: *slot };
                    *slot += 1;
                    position
                })
                .collect();
        }
        m.validate_positions(slots.len())?;
        team.phainon_flame = flame;
        for &i in converted.iter().rev() {
            let id = &self.allies[i].id;
            m.ally_positions.remove(i);
            if !m.currency_wars.is_empty() {
                m.currency_wars.remove(i);
            }
            if !m.ally_damage_percent.is_empty() {
                m.ally_damage_percent.remove(i);
            }
            if !m.opening_ally_shield_percent.is_empty() {
                m.opening_ally_shield_percent.remove(i);
            }
            team.scores.remove(id);
            if team
                .twin_dragons
                .as_ref()
                .is_some_and(|p| p.imbibitor == *id || p.companion == *id)
            {
                team.twin_dragons = None;
            }
            for moment in team.moment.iter_mut().chain(&mut m.aha_moment) {
                moment.elation.remove(id);
                moment.performers.retain(|p| p.owner != *id);
            }
            if m.aha.is_none()
                && m.aha_moment
                    .as_ref()
                    .is_some_and(|a| a.performers.is_empty())
            {
                m.aha_moment = None;
            }
            for triggers in std::iter::once(&mut m.triggers).chain(m.priority_triggers.values_mut())
            {
                triggers.retain(|t| t.owner != *id && t.subject.as_ref() != Some(id));
            }
            m.insert_abilities.remove(id);
            m.insert_action_priorities.remove(id);
            m.element_profiles.remove(id);
            m.base_attack.remove(id);
            m.base_speed.remove(id);
            m.base_defense.remove(id);
            m.dynamic_values.remove(id);
            m.resources.remove(id);
            m.automatic_allies.remove(id);
            m.resource_forms.remove(id);
            m.resource_overflow.remove(id);
            m.ultimate_priority.remove(id);
            m.support_costs.remove(id);
            m.ally_target_actions.remove(id);
            m.enemy_target_modifiers.remove(id);
            m.skill_point_substitutes.remove(id);
            m.basic_enhancements.remove(id);
        }
        Ok(converted)
    }

    pub(in crate::assembly) fn team_link_setup(&mut self, team: &Team) -> TeamLinkSetup<'_> {
        // 队员可沿用手写模板的隐式站位，身份仍以本次装配的注册结果为准。
        let front_phainon = self.allies.iter().enumerate().find_map(|(i, unit)| {
            let &id = team.base_ids().get(&unit.id)?;
            blessings::is_front_phainon(id, self.mechanics.line_row(i)).then_some(unit.id.as_str())
        });
        TeamLinkSetup {
            allies: &self.allies,
            mechanics: &mut self.mechanics,
            front_phainon,
        }
    }
}

impl CharacterSetup<'_> {
    /// 每名实际前台受击者执行自己的扣血监听，效果中的响指请求另行指向克拉拉。
    pub(crate) fn add_front_hp_lost_triggers(&mut self, effects: Vec<Effect>) {
        for (i, unit) in self.allies.iter().enumerate() {
            if self.mechanics.line_row(i) == Some(BattleRow::Front) {
                self.mechanics.register_trigger(listener(
                    &unit.id,
                    BattleEvent::HpLost,
                    &unit.id,
                    effects.clone(),
                ));
            }
        }
    }
}

fn listener(executor: &str, event: BattleEvent, subject: &str, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: executor.into(),
        event,
        subject: Some(subject.into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

/// 装配端在全队完成后创建，供联动追加规则和补齐缺省值。
pub(crate) struct TeamLinkSetup<'a> {
    allies: &'a [Unit],
    mechanics: &'a mut Mechanics,
    front_phainon: Option<&'a str>,
}

impl TeamLinkSetup<'_> {
    /// 显式输入和角色自行确定的白值优先，多个速度光环可以共用同一份补全结果。
    pub(super) fn fill_ally_speeds(&mut self) {
        for (i, unit) in self.allies.iter().enumerate() {
            if !self.mechanics.roster_only.contains(&i) && unit.stats.speed > 0. {
                self.mechanics
                    .base_speed
                    .entry(unit.id.clone())
                    .or_insert(unit.stats.speed);
            }
        }
    }

    pub(crate) fn has_modifier(&self, id: &str) -> bool {
        self.mechanics.modifier_definitions.contains_key(id)
    }

    /// 仅为本次参战的前台白厄追加祝福，手写变身也可能声明同名变量。
    pub(crate) fn on_transformation_with_value(
        &mut self,
        key: &str,
        effect: impl FnOnce() -> Effect,
    ) {
        let Some(owner) = self.front_phainon else {
            return;
        };
        let m = &mut self.mechanics;
        if m.dynamic_values
            .get(owner)
            .is_some_and(|values| values.contains_key(key))
        {
            if let Some(rule) = m.transformations.get_mut(owner) {
                rule.enter_effects.push(effect());
            }
        }
    }

    pub(crate) fn link_memosprites(
        &mut self,
        shared: &[&str],
        mut link: impl FnMut(MemospriteLink<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        let m = &mut self.mechanics;
        for i in 0..m.memosprites.len() {
            let sprite = &m.memosprites[i];
            for &modifier in shared {
                if m.memosprite_status_links.iter().any(|other| {
                    other.memosprite == sprite.unit.id
                        && other.modifier == modifier
                        && other.direction == StatusLinkDirection::OwnerToSprite
                }) {
                    return Err(format!(
                        "duplicate memosprite status link for {} and {modifier}",
                        sprite.unit.id
                    ));
                }
                m.memosprite_status_links.push(MemospriteStatusLink {
                    memosprite: sprite.unit.id.clone(),
                    modifier: modifier.into(),
                    direction: StatusLinkDirection::OwnerToSprite,
                    mode: StatusLinkMode::Shared,
                });
            }
            link(MemospriteLink {
                index: i,
                mechanics: m,
            })?;
        }
        Ok(())
    }

    /// 装配端从原阵容绑定取执行者和主体。饮月移到羁绊位后，腾荒仍持有充能。
    pub(in crate::assembly) fn bind_twin_dragons(
        &mut self,
        lineup: &[CharacterBuild],
        pair: &TwinDragonsBuild,
        paths: &[ImbibitorLunaePath],
    ) -> Result<(), String> {
        use std::collections::btree_map::Entry;
        let effects = twin_dragons::charge_effects(lineup, pair, paths)?;
        let m = &mut self.mechanics;
        let values = m.dynamic_values.entry(pair.companion.clone()).or_default();
        let Entry::Vacant(entry) = values.entry(twin_dragons::CHARGE.into()) else {
            return Err("conflicting twin dragons charge".into());
        };
        entry.insert(twin_dragons::INITIAL_CHARGE);
        for (subject, effects) in [&pair.imbibitor, &pair.companion].into_iter().zip(effects) {
            m.register_trigger(listener(
                &pair.companion,
                BattleEvent::ActionEnd,
                subject,
                effects,
            ));
        }
        Ok(())
    }
}

/// 主人执行效果，监听主体限于这对主人和忆灵。
pub(crate) struct MemospriteLink<'a> {
    index: usize,
    mechanics: &'a mut Mechanics,
}

impl MemospriteLink<'_> {
    pub(crate) fn ids(&self) -> (&str, &str) {
        let sprite = &self.mechanics.memosprites[self.index];
        (&sprite.owner, &sprite.unit.id)
    }

    pub(crate) fn on_owner(&mut self, event: BattleEvent, effects: Vec<Effect>) {
        let (owner, _) = self.ids();
        self.mechanics
            .register_trigger(listener(owner, event, owner, effects));
    }

    pub(crate) fn on_sprite(&mut self, event: BattleEvent, effects: Vec<Effect>) {
        let (owner, id) = self.ids();
        self.mechanics
            .register_trigger(listener(owner, event, id, effects));
    }
}
