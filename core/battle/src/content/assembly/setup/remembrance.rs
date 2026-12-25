use super::*;
use crate::content::characters::{destruction::phainon, remembrance::cyrene};
use crate::elements::Element;
use std::collections::BTreeMap;

/// 仅从装配端确认的参战名单产生。角色读取身份，装配端保留受益者的下标和联动资格。
pub(crate) struct Heir {
    index: usize,
    base_id: u32,
    front_phainon: bool,
}

impl Heir {
    pub(crate) fn index(&self) -> usize {
        self.index
    }

    pub(crate) fn base_id(&self) -> u32 {
        self.base_id
    }
}

impl Memosprite {
    pub(in crate::content::assembly) fn inherit_panel(&mut self, source: &CurrencyWarsPanel) {
        let mut panel = source.clone();
        if let BattlePosition::Line { row, .. } = self.position {
            panel.row = row;
        }
        self.currency_wars = Some(panel);
    }
}

impl CharacterSetup<'_> {
    /// 只允许当前主人登记自身的联动配置。
    pub(crate) fn register_link(&mut self, build: LinkBuild) -> Result<(), String> {
        let id = &self.allies[self.index].id;
        match self.mechanics.characters.links.entry(id.clone()) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(build);
                Ok(())
            }
            _ => Err(format!("duplicate link for {id:?}")),
        }
    }

    pub(crate) fn bind_resource_form(&mut self, form: UltimateForm) {
        self.mechanics
            .resource_forms
            .insert(self.allies[self.index].id.clone(), form);
    }

    pub(crate) fn add_team_reduction(&mut self, reduction: f64) {
        for panel in &mut self.mechanics.currency_wars {
            panel.reductions.push(reduction);
        }
    }

    pub(crate) fn cyrene_heirs(&self, team: &Team) -> Result<Vec<Heir>, String> {
        let ids = team.base_ids();
        if ids.get(self.owner()) != Some(&cyrene::BASE_ID) {
            return Err(format!(
                "expected Cyrene blessing source {:?}",
                self.owner()
            ));
        }
        Ok(self
            .participants()
            .filter_map(|(index, unit)| {
                let &base_id = ids.get(&unit.id)?;
                cyrene::blessings::is_heir(base_id).then(|| Heir {
                    index,
                    base_id,
                    front_phainon: cyrene::blessings::is_front_phainon(
                        base_id,
                        self.line_row(index),
                    ),
                })
            })
            .collect())
    }

    pub(crate) fn prepare_blessing_fire(&mut self, heir: &Heir) {
        if heir.front_phainon {
            let owner = &self.allies[heir.index].id;
            self.mechanics
                .prepare_element(owner, self.waves, Element::Fire);
        }
    }

    /// 标记和退场清理由受祝福者执行，阵亡事件的主体是昔涟。
    pub(crate) fn add_heir_blessing(
        &mut self,
        heir: Heir,
        mark: Effect,
        expire: Vec<Effect>,
        scale: f64,
    ) -> Result<(), String> {
        let owner = &self.allies[heir.index].id;
        let m = &mut self.mechanics;
        let listener =
            |executor: &str, event, subject: Option<&str>, action: Option<&str>, effects| Trigger {
                owner: executor.into(),
                event,
                subject: subject.map(str::to_owned),
                action: action.map(str::to_owned),
                effects,
                uses: 0,
                expires_on: None,
                duration: 0,
            };
        m.register_trigger(listener(
            owner,
            BattleEvent::BattleStart,
            None,
            None,
            vec![mark],
        ));
        if !expire.is_empty() {
            m.register_trigger(listener(
                owner,
                BattleEvent::Death,
                Some(&self.allies[self.index].id),
                None,
                expire,
            ));
        }
        if heir.front_phainon {
            let (definition, triggers) = phainon::blessing(scale);
            m.register_modifier(phainon::BURNING, definition, None)
                .map_err(|_| "duplicate Phainon blessing")?;
            let entity = format!("{owner}/khaslana");
            for trigger in triggers {
                let executor = if trigger.transformed { &entity } else { owner };
                m.register_trigger(listener(
                    executor,
                    trigger.event,
                    Some(executor),
                    trigger.action,
                    trigger.effects,
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn next_memosprite_slot(&self) -> usize {
        let m = &self.mechanics;
        m.ally_positions
            .iter()
            .chain(m.memosprites.iter().map(|s| &s.position))
            .filter_map(|p| match p {
                BattlePosition::Line { slot, .. } => Some(*slot),
                _ => None,
            })
            .max()
            .map_or(self.allies.len().max(8), |n| {
                self.allies.len().max(n.saturating_add(1))
            })
    }

    /// 登记一次前台保命。用当前角色的资源余额和使用标记判定，支付后同步忆灵状态。
    pub(crate) fn set_front_lethal_guard(
        &mut self,
        resource: VariableKey,
        used: VariableKey,
        cost: f64,
        after_payment: Vec<Effect>,
    ) -> Result<(), String> {
        let owner = self.owner().to_owned();
        if !cost.is_finite()
            || cost <= 0.
            || resource.name() == used.name()
            || self.value(resource.name()).is_none()
            || self.value(used.name()).is_none()
            || self.mechanics.front_lethal_guards.contains_key(&owner)
        {
            return Err(format!("invalid front lethal guard for {owner:?}"));
        }
        self.mechanics.front_lethal_guards.insert(
            owner,
            FrontLethalGuard {
                resource: resource.into(),
                used: used.into(),
                cost,
                after_payment,
            },
        );
        Ok(())
    }

    pub(crate) fn memosprite_conflict(&self, id: &str) -> bool {
        self.mechanics
            .memosprites
            .iter()
            .any(|s| s.owner == self.owner())
            || self.mechanics.memosprite_inheritance.contains_key(id)
            || self.mechanics.element_profiles.contains_key(id)
            || self.check_entity_id(id).is_err()
    }

    /// 监听随新忆灵一起登记。维持主人和忆灵监听交错的原始顺序。
    pub(crate) fn register_memosprite(
        &mut self,
        suffix: &str,
        stats: Stats,
        actions: Vec<Action>,
        position: BattlePosition,
        inheritance: Vec<MemospriteInheritance>,
        triggers: Vec<Trigger>,
    ) -> Result<MemospriteSetup<'_>, String> {
        let owner = &self.allies[self.index].id;
        let id = format!("{owner}/{suffix}");
        if self.memosprite_conflict(&id) {
            return Err(format!("conflicting memosprite {id:?}"));
        }
        if triggers.iter().any(|t| t.owner != *owner && t.owner != id) {
            return Err(format!("invalid trigger owner for memosprite {id:?}"));
        }
        let m = &mut *self.mechanics;
        let profile = m
            .element_profiles
            .get(owner)
            .ok_or_else(|| format!("missing element profile for {owner:?}"))?
            .clone();
        m.element_profiles.insert(id.clone(), profile);
        // 主人的防御由继承规则计入，忆灵自身的百分比加成按模板白值计算。
        m.base_defense.entry(id.clone()).or_insert(stats.defense);
        m.memosprite_inheritance.insert(id.clone(), inheritance);
        for trigger in triggers {
            m.register_trigger(trigger);
        }
        let index = m.memosprites.len();
        m.memosprites.push(Memosprite {
            owner: owner.clone(),
            unit: Unit {
                id,
                initial_hp: stats.max_hp,
                stats,
                initial_energy: 0.,
                max_energy: 0.,
                revival: None,
                actions,
            },
            position,
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
        Ok(MemospriteSetup {
            index,
            mechanics: m,
        })
    }
}

/// 仅在登记本人的新忆灵时提供其行动配置。
pub(crate) struct MemospriteSetup<'a> {
    index: usize,
    mechanics: &'a mut Mechanics,
}

impl MemospriteSetup<'_> {
    /// 让本忆灵通过专用补给恢复生命，普通治疗跳过它的结算和事件。
    pub(crate) fn set_supply_only(&mut self) {
        let id = self.mechanics.memosprites[self.index].unit.id.clone();
        self.mechanics.supply_only_memosprites.insert(id);
    }

    /// 本忆灵在场时，按指定倍率承担其他友方保留一点生命所需的超额损血。
    pub(crate) fn set_lethal_guard(&mut self, ratio: f64) {
        let id = self.mechanics.memosprites[self.index].unit.id.clone();
        self.mechanics.memosprite_lethal_guards.insert(id, ratio);
    }

    /// 为当前忆灵登记整套吐息规则。每段结束后按生命、主人资源和已完成回合数更新可选动作。
    pub(crate) fn set_breath_sequence(&mut self, sequence: BreathSequence) {
        let id = self.mechanics.memosprites[self.index].unit.id.clone();
        self.mechanics.breath_sequences.insert(id, sequence);
    }

    /// 忆灵的预选额外回合按自己的动作登记，主人和同名其他忆灵分别调度。
    pub(crate) fn set_extra_turn_priority(&mut self, action: &str, priority: InsertActionPriority) {
        let id = self.mechanics.memosprites[self.index].unit.id.clone();
        self.mechanics
            .set_insert_action_priority(&id, RequestKind::ExtraTurn, action, priority);
    }

    pub(crate) fn inherit_base_speed(&mut self, ratio: f64) {
        let m = &mut self.mechanics;
        let sprite = &m.memosprites[self.index];
        if let Some(&base) = m.base_speed.get(&sprite.owner) {
            m.base_speed
                .entry(sprite.unit.id.clone())
                .or_insert(base * ratio);
        }
    }

    pub(crate) fn set_automatic(&mut self) {
        let m = &mut self.mechanics;
        m.automatic_allies
            .insert(m.memosprites[self.index].unit.id.clone());
    }

    pub(crate) fn extra_turns_only(&mut self) {
        let m = &mut self.mechanics;
        let id = &m.memosprites[self.index].unit.id;
        m.inactive_turns.insert(id.clone());
        m.uninterruptible_extra_turns.insert(id.clone());
        m.turn_ticks_on_actor.insert(id.clone());
    }

    pub(crate) fn set_blessing_actions(
        &mut self,
        skill: &str,
        weights: BTreeMap<String, f64>,
        skip: &str,
        story: &str,
    ) {
        let m = &mut self.mechanics;
        let id = &m.memosprites[self.index].unit.id;
        m.ally_target_actions
            .entry(id.clone())
            .or_default()
            .insert(skill.into());
        m.ally_target_weights
            .entry(id.clone())
            .or_default()
            .entry(skill.into())
            .or_insert(weights);
        m.request_only_actions
            .entry(id.clone())
            .or_default()
            .insert(story.into());
        m.auto_skip_with_modifier
            .entry(id.clone())
            .or_default()
            .insert(skill.into(), skip.into());
    }
}
