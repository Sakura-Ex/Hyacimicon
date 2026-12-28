use super::*;
use crate::content::characters::{destruction::phainon, remembrance::cyrene};
use crate::content::prelude::ActionKey;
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
        let id = self.owner();
        match self.mechanics.characters.links.entry(id) {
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
            .insert(self.allies[self.index].id, form);
    }

    pub(crate) fn cyrene_heirs(&self, team: &Team) -> Result<Vec<Heir>, String> {
        let ids = team.base_ids();
        if ids.get(&self.owner()) != Some(&cyrene::BASE_ID) {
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
            let owner = self.allies[heir.index].id;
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
        let owner = self.allies[heir.index].id;
        let m = &mut self.mechanics;
        let listener =
            |executor: UnitId, event, subject: Option<UnitId>, action: Option<&str>, effects| {
                Trigger {
                    subject: subject.map(Into::into),
                    action: action.map(str::to_owned),
                    ..Trigger::new(executor, event, effects)
                }
            };
        let mut opening = vec![mark];
        if heir.front_phainon {
            let wait = cyrene::blessings::WAIT;
            opening.push(Effect::AddModifier {
                id: wait.into(),
                target: Target::SelfUnit,
                stacks: crate::expression::Expression::Constant { value: 1. },
            });
            m.auto_skip_with_modifier
                .entry(owner)
                .or_default()
                .insert(phainon::ULTIMATE.into(), wait.into());
        }
        m.register_trigger(listener(
            owner,
            BattleEvent::BattleStart,
            None,
            None,
            opening,
        ));
        if !expire.is_empty() {
            m.register_trigger(listener(
                owner,
                BattleEvent::Death,
                Some(self.allies[self.index].id),
                None,
                expire,
            ));
        }
        if heir.front_phainon {
            let (definition, triggers) = phainon::blessing(scale);
            m.register_modifier(phainon::BURNING, definition, None)
                .map_err(|_| "duplicate Phainon blessing")?;
            let entity = self.entities.transformations[&owner];
            for trigger in triggers {
                let executor = if trigger.transformed { entity } else { owner };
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
        let owner = self.owner();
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

    /// 返回已确认拥有忆灵的参战角色首次召唤的实例。联动可在主人安装前登记。
    pub(crate) fn memosprite_id(&self, owner: UnitId) -> UnitId {
        self.entities.memosprites[&owner]
    }

    /// 本人的首次忆灵身份在登记前后保持一致。
    pub(crate) fn next_memosprite_id(&self) -> UnitId {
        self.memosprite_id(self.owner())
    }

    /// 监听随新忆灵一起登记。维持主人和忆灵监听交错的原始顺序。
    pub(crate) fn register_memosprite(
        &mut self,
        id: UnitId,
        stats: Stats,
        actions: Vec<Action>,
        position: BattlePosition,
        inheritance: Vec<MemospriteInheritance>,
        triggers: Vec<Trigger>,
    ) -> Result<MemospriteSetup<'_>, String> {
        let owner = self.owner();
        if id != self.next_memosprite_id()
            || self.mechanics.memosprites.iter().any(|s| s.owner == owner)
            || self.mechanics.memosprite_inheritance.contains_key(&id)
            || self.mechanics.element_profiles.contains_key(&id)
        {
            return Err(format!("conflicting memosprite {id:?}"));
        }
        if triggers
            .iter()
            .any(|t| t.owner != owner.into() && t.owner != id.into())
        {
            return Err(format!("invalid trigger owner for memosprite {id:?}"));
        }
        let m = &mut *self.mechanics;
        let profile = m
            .element_profiles
            .get(&owner)
            .ok_or_else(|| format!("missing element profile for {owner:?}"))?
            .clone();
        m.element_profiles.insert(id, profile);
        // 主人的防御由继承规则计入，忆灵自身的百分比加成按模板白值计算。
        m.base_defense.entry(id).or_insert(stats.defense);
        m.memosprite_inheritance.insert(id, inheritance);
        for trigger in triggers {
            m.register_trigger(trigger);
        }
        let index = m.memosprites.len();
        m.memosprites.push(Memosprite {
            owner,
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
    /// 将忆灵自己的动作和选敌规则绑定到模板，重召时使用新实例的联动状态。
    pub(crate) fn auto_attack(&mut self, action: ActionKey, scoring: BlastScoring) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .break_blast_targets
            .entry(id)
            .or_default()
            .insert(action.into(), scoring);
        self.mechanics
            .auto_profiles
            .entry(id)
            .or_default()
            .priority_attacks
            .insert(action.into());
    }

    /// 让本忆灵通过专用补给恢复生命，普通治疗跳过它的结算和事件。
    pub(crate) fn set_supply_only(&mut self) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics.supply_only_memosprites.insert(id);
    }

    /// 本忆灵在场时，按指定倍率承担其他友方保留一点生命所需的超额损血。
    pub(crate) fn set_lethal_guard(&mut self, ratio: f64) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics.memosprite_lethal_guards.insert(id, ratio);
    }

    /// 为当前忆灵登记整套吐息规则。每段结束后按生命、主人资源和已完成回合数更新可选动作。
    pub(crate) fn set_breath_sequence(&mut self, sequence: BreathSequence) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics.breath_sequences.insert(id, sequence);
    }

    /// 忆灵的预选额外回合按自己的动作登记，主人和同名其他忆灵分别调度。
    pub(crate) fn set_extra_turn_priority(&mut self, action: &str, priority: InsertActionPriority) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .set_insert_action_priority(id, RequestKind::ExtraTurn, action, priority);
    }

    /// 按主人速度白值的指定比例设置忆灵白值，供百分比加速使用。
    pub(crate) fn inherit_base_speed(&mut self, ratio: f64) {
        let m = &mut self.mechanics;
        let sprite = &m.memosprites[self.index];
        if let Some(&base) = m.base_speed.get(&sprite.owner) {
            m.base_speed.entry(sprite.unit.id).or_insert(base * ratio);
        }
    }

    /// 登记完全自动行动的忆灵，在手动战斗中也由引擎决定动作。
    pub(crate) fn set_automatic(&mut self) {
        let m = &mut self.mechanics;
        m.automatic_allies.insert(m.memosprites[self.index].unit.id);
    }

    /// 将该忆灵的指定动作留给请求队列，普通选招时跳过。
    pub(crate) fn request_only(&mut self, action: ActionKey) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .request_only_actions
            .entry(id)
            .or_default()
            .insert(action.into());
    }

    /// 按忆灵身上是否持有指定状态限制动作。返回值表示该动作此前是否尚未登记限制。
    pub(crate) fn require_action_modifier(
        &mut self,
        action: &str,
        modifier: &str,
        active: bool,
    ) -> bool {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .action_modifier_requirements
            .entry(id)
            .or_default()
            .insert(action.into(), (modifier.into(), active))
            .is_none()
    }

    /// 为当前忆灵的指定动作登记优先攻击的敌方标记。
    pub(crate) fn prefer_enemy(&mut self, action: &str, modifier: &str) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .enemy_target_modifiers
            .entry(id)
            .or_default()
            .insert(action.into(), modifier.into());
    }

    /// 按主目标和相邻敌人的属性、韧性评分配置当前忆灵的自动选敌。
    pub(crate) fn prefer_weighted_blast(&mut self, action: ActionKey, scoring: BlastScoring) {
        let id = self.mechanics.memosprites[self.index].unit.id;
        self.mechanics
            .break_blast_targets
            .entry(id)
            .or_default()
            .insert(action.into(), scoring);
    }

    pub(crate) fn extra_turns_only(&mut self) {
        let m = &mut self.mechanics;
        let id = m.memosprites[self.index].unit.id;
        m.inactive_turns.insert(id);
        m.uninterruptible_extra_turns.insert(id);
        m.turn_ticks_on_actor.insert(id);
    }

    pub(crate) fn set_blessing_actions(
        &mut self,
        skill: &str,
        weights: BTreeMap<UnitId, f64>,
        granted: [&str; 2],
        story: &str,
    ) {
        let m = &mut self.mechanics;
        let id = m.memosprites[self.index].unit.id;
        m.ally_target_actions
            .entry(id)
            .or_default()
            .insert(skill.into());
        m.ally_target_weights
            .entry(id)
            .or_default()
            .entry(skill.into())
            .or_insert(weights);
        m.request_only_actions
            .entry(id)
            .or_default()
            .insert(story.into());
        let rule = m
            .ally_action_rules
            .entry(id)
            .or_default()
            .entry(skill.into())
            .or_default();
        rule.minimum_score = Some(5);
        rule.score_modifiers
            .extend(granted.map(|key| (key.to_owned(), -8., 1.)));
    }
}
