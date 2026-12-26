//! 过滤仅贡献羁绊的成员，并将手写规则中的附加实体引用绑定到最终编号。
use super::*;

impl Rebinding {
    pub(super) fn bind_rules(&self, scene: &mut Scenario) -> Result<(), String> {
        let m = &mut scene.mechanics;
        macro_rules! rebind {
            ($kind:ident, $($field:ident,)+) => {$( self.$kind(&mut m.$field)?; )+};
        }
        crate::model::identity::unit_rule_fields!(rebind);

        for weights in m.target_scores.values_mut() {
            self.map(weights)?;
        }
        for actions in m.ally_target_weights.values_mut() {
            for weights in actions.values_mut() {
                self.map(weights)?;
            }
        }
        for actions in m.ally_preferences.values_mut() {
            for rule in actions.values_mut() {
                self.map(&mut rule.weights)?;
                if let Some((target, bonus)) = rule.promoted {
                    rule.promoted = self.lookup(target)?.map(|id| (id, bonus));
                }
            }
        }

        if let Some((owner, _)) = &mut m.challenge_reduction {
            *owner = self.required(*owner)?;
        }
        if let Some(rule) = &mut m.hp_occupation {
            rule.owner = self.required(rule.owner)?;
            self.set(&mut rule.excluded)?;
        }
        if let Some(rule) = &mut m.mind_control {
            rule.owner = self.required(rule.owner)?;
            self.effects(&mut rule.action.effects)?;
        }
        for link in &mut m.memosprite_status_links {
            link.memosprite = self.required(link.memosprite)?;
        }
        for rule in m.assist_skills.values_mut() {
            // partner_index 按伙伴名单的位置取值，删除一项会改变后面所有伙伴的效果。
            for partner in &mut rule.partners {
                *partner = self.required(*partner)?;
            }
            self.effects(&mut rule.self_effects)?;
            self.effects(&mut rule.other_effects)?;
            self.effects(&mut rule.partner_effects)?;
        }
        for rule in m.charge_sequences.values_mut() {
            self.effects(&mut rule.finish)?;
        }
        for rule in m.combo_sequences.values_mut() {
            self.effects(&mut rule.finish)?;
        }
        for guard in m.front_lethal_guards.values_mut() {
            self.effects(&mut guard.after_payment)?;
        }
        for form in m.transformations.values_mut() {
            self.actions(&mut form.entity_actions)?;
            self.effects(&mut form.enter_effects)?;
            self.effects(&mut form.end_effects)?;
        }
        for phases in m.enemy_phases.values_mut() {
            for phase in phases {
                if let Some(actions) = &mut phase.actions {
                    self.actions(actions)?;
                }
            }
        }
        if let Some(reward) = m.finale.as_mut().and_then(|f| f.reward.as_mut()) {
            self.effects(&mut reward.effects)?;
        }
        if let Some(event) = &mut m.opening_battle_event {
            self.effects(&mut event.action.effects)?;
        }
        for summon in &mut m.traditional_summons {
            self.effects(&mut summon.action.effects)?;
        }
        for unit in scene
            .allies
            .iter_mut()
            .chain(scene.waves.iter_mut().flatten())
            .chain(m.memosprites.iter_mut().map(|s| &mut s.unit))
        {
            self.actions(&mut unit.actions)?;
        }
        for triggers in std::iter::once(&mut m.triggers).chain(m.priority_triggers.values_mut()) {
            for mut trigger in std::mem::take(triggers) {
                if !self.event(&mut trigger.owner)? {
                    continue;
                }
                if let Some(subject) = &mut trigger.subject {
                    if !self.event(subject)? {
                        continue;
                    }
                }
                self.effects(&mut trigger.effects)?;
                triggers.push(trigger);
            }
        }
        for trigger in m.modifier_triggers.values_mut().flatten() {
            self.effects(&mut trigger.effects)?;
        }
        for mut listener in std::mem::take(&mut m.persistent_listeners) {
            if let Some(owner) = self.lookup(listener.owner)? {
                listener.owner = owner;
                if let PersistentResponse::Effects { effects, .. } = &mut listener.response {
                    self.effects(effects)?;
                }
                m.persistent_listeners.push(listener);
            }
        }
        Ok(())
    }

    /// 主人或主体不参战时整条监听失效，独立轴的筛选保持原样。
    fn event(&self, event: &mut EventId) -> Result<bool, String> {
        match event {
            EventId::Unit(id) | EventId::Timer { owner: id, .. } => {
                let Some(new) = self.lookup(*id)? else {
                    return Ok(false);
                };
                *id = new;
            }
            EventId::Axis(_) => {}
        }
        Ok(true)
    }

    fn actions(&self, actions: &mut [Action]) -> Result<(), String> {
        for action in actions {
            self.effects(&mut action.effects)?;
        }
        Ok(())
    }

    /// 手写动作也可直接指定队员或忆灵。必需目标消失时拒绝整队，排除名单仅保留留场者。
    fn effects(&self, effects: &mut [Effect]) -> Result<(), String> {
        use Effect::*;
        for effect in effects {
            match effect {
                SummonMemosprite { id }
                | SummonMemospriteAtHp { id, .. }
                | DismissMemosprite { id }
                | RequestLinkedFollowUp { memosprite: id, .. } => *id = self.required(*id)?,
                LinkedAttackInstance {
                    memosprite,
                    effects,
                } => {
                    *memosprite = self.required(*memosprite)?;
                    self.effects(effects)?;
                }
                AdvanceWithSummons { excluded, .. } => self.list(excluded)?,
                WithTargets { selection, effects } => {
                    if let TargetArea::Ally(i)
                    | TargetArea::AllyIncludingUnselectable(i)
                    | TargetArea::AllyBlast(i) = &mut selection.area
                    {
                        if i.index() >= self.input_allies {
                            return Err("selected ally index outside roster".into());
                        }
                        *i = self.required(*i)?;
                    }
                    self.effects(effects)?;
                }
                DynamicChance { effects, .. }
                | Chance { effects, .. }
                | Limited { effects, .. }
                | WithDynamicScope { effects, .. }
                | AttackSegment { effects }
                | AttackInstance { effects }
                | WithAttackTypeAlias { effects, .. }
                | ForEachAttackTarget { effects }
                | WithScoredEnemy { effects, .. }
                | WithEnemyTargets { effects, .. }
                | DynamicBounce { effects, .. }
                | Repeat { effects, .. }
                | RequestCounterOnAllyAttacked {
                    on_queued: effects, ..
                }
                | RequestFrontCounterOnAllyAttacked {
                    on_queued: effects, ..
                } => self.effects(effects)?,
                PreselectedVolley {
                    opening, effects, ..
                } => {
                    self.effects(opening)?;
                    self.effects(effects)?;
                }
                RetargetAttackRandom {
                    effects,
                    empty_effects,
                } => {
                    self.effects(effects)?;
                    self.effects(empty_effects)?;
                }
                Conditional {
                    then_effects,
                    else_effects,
                    ..
                } => {
                    self.effects(then_effects)?;
                    self.effects(else_effects)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
