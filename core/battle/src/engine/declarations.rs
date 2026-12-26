//! 绑定场景中不可变的名称引用。名称仅在装配时按内容解析。
use super::*;
use std::hash::{Hash, Hasher};

/// 同一场景声明按借用的切片定位（地址和长度）。场景在所有战斗分支结束前保持只读，
/// 临时构造或克隆的名称走按内容查询。定位信息不参与排序、事件身份或存档。
#[derive(Clone, Copy)]
pub(super) struct Declaration<'a>(pub &'a str);
impl PartialEq for Declaration<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}
impl Eq for Declaration<'_> {}
impl Hash for Declaration<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state)
    }
}

pub(super) struct References<'a, 'i> {
    index: &'i modifier_index::ModifierIndex<'a>,
    pub modifiers: Vec<(&'a str, bool)>,
}
impl<'a, 'i> References<'a, 'i> {
    pub fn collect(s: &'a Scenario, index: &'i modifier_index::ModifierIndex<'a>) -> Self {
        let mut refs = Self {
            index,
            modifiers: vec![],
        };
        let m = &s.mechanics;
        for u in s.allies.iter().chain(s.waves.iter().flatten()) {
            refs.actions(&u.actions);
        }
        for sprite in &m.memosprites {
            refs.actions(&sprite.unit.actions);
        }
        if let Some(o) = &m.opening_battle_event {
            refs.effects(&o.action.effects);
        }
        for a in &m.traditional_summons {
            refs.effects(&a.action.effects);
        }
        for actions in m
            .enemy_phases
            .values()
            .flatten()
            .filter_map(|p| p.actions.as_deref())
        {
            refs.actions(actions);
        }
        for t in m
            .triggers
            .iter()
            .chain(m.priority_triggers.values().flatten())
        {
            refs.effects(&t.effects);
        }
        for l in &m.persistent_listeners {
            refs.condition(&l.condition);
            match &l.response {
                PersistentResponse::Effects { effects, .. } => refs.effects(effects),
                PersistentResponse::Ordered { eligible, .. } => refs.condition(eligible),
                _ => {}
            }
        }
        for f in m.transformations.values() {
            refs.actions(&f.entity_actions);
            refs.effects(&f.enter_effects);
            refs.effects(&f.end_effects);
            for c in f
                .required
                .values()
                .flatten()
                .chain(f.actions.iter().flat_map(|(_, v)| v))
                .chain(&f.renew_after_finisher)
            {
                refs.condition(c);
            }
        }
        for r in m.combo_sequences.values() {
            refs.effects(&r.finish);
        }
        for r in m.charge_sequences.values() {
            refs.effects(&r.finish);
        }
        for r in m.front_lethal_guards.values() {
            refs.effects(&r.after_payment);
        }
        for r in m.assist_skills.values() {
            refs.effects(&r.self_effects);
            refs.effects(&r.other_effects);
            refs.effects(&r.partner_effects);
        }
        if let Some(r) = m.finale.as_ref().and_then(|f| f.reward.as_ref()) {
            refs.effects(&r.effects);
        }
        refs
    }

    fn actions(&mut self, actions: &'a [Action]) {
        for a in actions {
            self.effects(&a.effects);
        }
    }
    fn condition(&mut self, c: &'a Condition) {
        use Condition::*;
        match c {
            FrontAttackHitModifier { id }
            | TeammateAttackHitModifier { id }
            | PhasingEnemyHasModifier { id }
            | HasModifier { id, .. } => self.modifiers.push((id, false)),
            Not { condition } => self.condition(condition),
            All { conditions } | Any { conditions } => {
                for c in conditions {
                    self.condition(c)
                }
            }
            _ => {}
        }
    }
    fn effects(&mut self, list: &'a [Effect]) {
        use Effect::*;
        for e in list {
            match e {
                AddModifier { id, .. }
                | AdvanceWithSummons {
                    after: Some(id), ..
                } => self.modifiers.push((id, true)),
                RevokeModifier { id }
                | RemoveModifier { id, .. }
                | TransferModifier { id, .. }
                | RedistributeModifier { id, .. } => self.modifiers.push((id, false)),
                LinkedAttackInstance { effects, .. }
                | WithTargets { effects, .. }
                | DynamicChance { effects, .. }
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
                } => self.effects(effects),
                PreselectedVolley {
                    opening, effects, ..
                }
                | RetargetAttackRandom {
                    effects: opening,
                    empty_effects: effects,
                } => {
                    self.effects(opening);
                    self.effects(effects);
                }
                Conditional {
                    condition,
                    then_effects,
                    else_effects,
                } => {
                    self.condition(condition);
                    // 缺席队友提供的状态永远无法命中，其专属效果也无需注册。
                    if !matches!(condition,Condition::HasModifier{id,..} if self.index.resolve(id).is_none())
                    {
                        self.effects(then_effects);
                    }
                    self.effects(else_effects);
                }
                _ => {}
            }
        }
    }
}
