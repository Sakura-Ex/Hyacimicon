//! 绑定场景中不可变的名称引用。名称仅在装配时按内容解析。
use super::*;
use crate::expression::Expression;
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

/// 相同请求名可在不同动作表中对应不同槽位。
pub(super) type Requests<'a> = std::collections::HashMap<&'a str, Vec<Declaration<'a>>>;

pub(super) struct References<'a, 'i> {
    index: &'i modifier_index::ModifierIndex<'a>,
    pub target_attack_damage: bool,
    pub group_marks: Vec<ModifierId>,
    pub requests: Requests<'a>,
    local: Vec<&'a str>,
    pub modifiers: Vec<(&'a str, bool)>,
    pub implants: Vec<(&'a [String], u32, u32)>,
}
impl<'a, 'i> References<'a, 'i> {
    pub fn collect(
        s: &'a Scenario,
        index: &'i modifier_index::ModifierIndex<'a>,
    ) -> Result<Self, String> {
        let mut refs = Self {
            index,
            target_attack_damage: false,
            modifiers: vec![],
            implants: vec![],
            group_marks: vec![],
            requests: Requests::new(),
            local: vec![],
        };
        let m = &s.mechanics;
        for definition in m.modifier_definitions.values() {
            for change in &definition.properties {
                if let crate::modifiers::Property::HitBonus { filter, stat } = change.property {
                    use crate::modifiers::{HitFilter, HitStat};
                    if matches!(filter, HitFilter::Break | HitFilter::SuperBreak)
                        && stat != HitStat::DefenseIgnore
                    {
                        return Err("break hits only support defense ignore".into());
                    }
                    change.value.validate_hit()?;
                } else {
                    refs.expression(&change.value);
                }
            }
        }
        for u in s.allies.iter().chain(s.waves.iter().flatten()) {
            refs.actions(&u.actions)?;
        }
        for sprite in &m.memosprites {
            refs.actions(&sprite.unit.actions)?;
        }
        for event in &m.scheduled_events {
            refs.effects(&event.effects);
        }
        for action in m.control_actions.values() {
            refs.effects(&action.effects);
        }
        if let Some(c) = &m.mind_control {
            refs.effects(&c.action.effects);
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
            refs.actions(actions)?;
        }
        for t in m
            .triggers
            .iter()
            .chain(m.priority_triggers.values().flatten())
        {
            refs.effects(&t.effects);
        }
        for listener in m
            .modifier_triggers
            .values()
            .chain(m.modifier_target_triggers.values())
            .flatten()
        {
            refs.effects(&listener.effects);
        }
        for rule in m.insert_abilities.values().flat_map(|rules| rules.values()) {
            if let Some(c) = &rule.condition {
                refs.condition(c);
            }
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
            refs.actions(&f.entity_actions)?;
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
        Ok(refs)
    }

    fn actions(&mut self, actions: &'a [Action]) -> Result<(), String> {
        self.local.clear();
        for a in actions {
            self.effects(&a.effects);
        }
        for name in self.local.drain(..) {
            if !actions.iter().any(|a| a.id == name) {
                return Err(format!("unknown requested action {name}"));
            }
        }
        Ok(())
    }
    fn request(&mut self, name: &'a str) {
        self.requests
            .entry(name)
            .or_default()
            .push(Declaration(name));
    }
    fn expression(&mut self, e: &'a Expression) {
        use Expression::*;
        match e {
            Event {
                field: EventValue::TargetAttackDamage,
            } => self.target_attack_damage = true,
            ModifierStacks { id, .. } => self.modifiers.push((id, false)),
            Add { left, right }
            | Subtract { left, right }
            | Multiply { left, right }
            | Divide { left, right }
            | Minimum { left, right }
            | Maximum { left, right }
            | Test { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            Floor { value } | Negate { value } => self.expression(value),
            _ => {}
        }
    }

    fn condition(&mut self, c: &'a Condition) {
        use Condition::*;
        match c {
            CanFundFollowUp {
                action, available, ..
            } => {
                self.request(action);
                self.expression(available);
            }
            Compare { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            GroupHitOwnedModifier { id, .. } => {
                self.modifiers.push((id, true));
                if let Some(key) = self.index.resolve(id) {
                    if !self.group_marks.contains(&key) {
                        self.group_marks.push(key);
                    }
                }
            }
            FrontAttackHitModifier { id }
            | TeammateAttackHitModifier { id }
            | OwnerHasModifier { id, .. }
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
                EventSourceTrueDamage { amount: value, .. }
                | TrueDamage { amount: value, .. }
                | DerivedDamage { amount: value, .. }
                | SkillPointCapacity { amount: value, .. }
                | DynamicChance {
                    probability: value, ..
                }
                | SetScopedDynamicValue { value, .. }
                | PreselectedVolley { count: value, .. }
                | DynamicBounce { hits: value, .. }
                | AddModifier { stacks: value, .. }
                | Repeat { count: value, .. }
                | SetTimer {
                    remaining_av: value,
                    ..
                }
                | SetTimerSpeed { speed: value, .. }
                | SetLocalVariable { value, .. }
                | SetDynamicValue { value, .. }
                | RegenerateEnergy { amount: value, .. }
                | UltimateResource { amount: value, .. }
                | SkillPoints { amount: value, .. }
                | TeamSkillPoints { amount: value, .. }
                | TeamShield { amount: value, .. }
                | DynamicEnergy { amount: value, .. }
                | GainDynamicPunchlines { amount: value }
                | SetMemospriteHp { amount: value, .. }
                | SupplyMemospriteHp { amount: value, .. }
                | DynamicHeal { amount: value, .. }
                | HealBy { amount: value, .. }
                | DynamicInstantDot { ratio: value, .. }
                | ReduceToughnessRatio { ratio: value, .. }
                | ResetToughness {
                    value:
                        crate::model::ToughnessReset::Set(value)
                        | crate::model::ToughnessReset::Add(value),
                    ..
                }
                | DynamicToughness { amount: value, .. }
                | AdditionalBreakDamage { ratio: value, .. }
                | DynamicElementalToughness { amount: value, .. }
                | FixedElementalToughness { amount: value, .. }
                | ConsumeHp {
                    cost: HpCost::Amount { value },
                    ..
                } => self.expression(value),
                FormulaDamage { ratio, flat, .. }
                | ElementalDamage { ratio, flat, .. }
                | AdditionalDamage { ratio, flat, .. }
                | DynamicDamage { ratio, flat, .. }
                | DynamicElementalDamage { ratio, flat, .. }
                | LayeredShield {
                    amount: ratio,
                    max_total: flat,
                    ..
                } => {
                    self.expression(ratio);
                    self.expression(flat);
                }
                _ => {}
            }
            match e {
                Request {
                    action: Some(action),
                    target,
                    kind,
                } => {
                    self.request(action);
                    if *target == Target::SelfUnit && *kind == RequestKind::FollowUp {
                        self.local.push(action);
                    }
                }
                RequestOrdered { action, .. }
                | CancelOrdered { action }
                | RequestAreaSkill { action }
                | RequestUniqueFollowUp { action, .. }
                | RequestLinkedFollowUp { action, .. }
                | RequestFollowUpOnAllyAttack { action }
                | RequestFollowUpOnOwnAttack { action }
                | RequestReactiveFollowUp { action, .. }
                | RequestCounter { action }
                | RequestDeathRattle { action }
                | RequestUntargetedDeathRattle { action } => self.request(action),
                RequestCounterOnAllyAttacked {
                    action, on_queued, ..
                }
                | RequestFrontCounterOnAllyAttacked {
                    action, on_queued, ..
                } => {
                    self.request(action);
                    self.effects(on_queued);
                }
                ImplantRandomWeakness {
                    modifiers,
                    missing_weight,
                    attached_weight,
                    ..
                } => {
                    self.implants
                        .push((modifiers, *missing_weight, *attached_weight));
                }
                AddModifier { id, .. }
                | RedistributeModifier { id, .. }
                | AdvanceWithSummons {
                    after: Some(id), ..
                } => self.modifiers.push((id, true)),
                AddModifierStacks { id, .. }
                | RevokeModifier { id }
                | RemoveModifier { id, .. }
                | TransferModifier { id, .. } => self.modifiers.push((id, false)),
                LinkedAttackInstance { effects, .. } => {
                    let before = self.local.len();
                    self.effects(effects);
                    self.local.truncate(before);
                }
                WithTargets { effects, .. }
                | DynamicChance { effects, .. }
                | Chance { effects, .. }
                | Limited { effects, .. }
                | WithDynamicScope { effects, .. }
                | AttackSegment { effects }
                | JointAttack { effects }
                | AttackInstance { effects }
                | WithAttackTypeAlias { effects, .. }
                | ForEachAttackTarget { effects }
                | ChoosePartyMember { effects }
                | WithScoredEnemy { effects, .. }
                | WithEnemyTargets { effects, .. }
                | DynamicBounce { effects, .. }
                | Repeat { effects, .. } => self.effects(effects),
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
