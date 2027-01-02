//! 建场时解析状态引用，校验本地请求的动作名和类别，收集命中记录所需的声明。
use super::*;
use crate::expression::Expression;
use std::hash::{Hash, Hasher};

/// 同一场景声明按借用的切片定位（地址和长度）。场景在所有战斗分支结束前保持只读，
/// 临时构造或克隆的名称走按内容查询。定位信息不参与排序、事件身份或存档。
pub(super) struct Declaration<'a, T: ?Sized = str>(pub &'a T);
impl<T: ?Sized> Copy for Declaration<'_, T> {}
impl<T: ?Sized> Clone for Declaration<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: ?Sized> PartialEq for Declaration<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}
impl<T: ?Sized> Eq for Declaration<'_, T> {}
impl<T: ?Sized> Hash for Declaration<'_, T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutcomeScope {
    Outside,
    Each,
    Complete,
}

pub(super) struct References<'a, 'i> {
    names: &'i mut EventNames<'a>,
    index: &'i mut modifier_index::ModifierIndex<'a>,
    rules: &'a Mechanics,
    declared: usize,
    invalid_declaration: Option<String>,
    resource_depth: u32,
    outcome: OutcomeScope,
    effect_depth: u32,
    local: Vec<(&'a str, RequestKind)>,
    modifiers: Vec<(&'a str, bool)>,
    implants: Vec<(&'a [String], u32, u32)>,
}

impl<'a, 'i> References<'a, 'i> {
    /// 同一次遍历收集需要的状态特性与声明，检查完动作引用后再统一绑定。
    pub fn bind<'t>(
        s: &'a Scenario,
        declared: usize,
        index: &'i mut modifier_index::ModifierIndex<'a>,
        names: &'i mut EventNames<'a>,
        tables: impl Iterator<Item = &'t ActionTable<'a>>,
    ) -> Result<(), String>
    where
        'a: 't,
    {
        let mut refs = Self {
            names,
            declared,
            rules: &s.mechanics,
            invalid_declaration: None,
            resource_depth: 0,
            outcome: OutcomeScope::Outside,
            effect_depth: 0,
            index,
            modifiers: vec![],
            implants: vec![],
            local: vec![],
        };
        let m = &s.mechanics;
        for name in [
            action::EVENT_ORIGIN,
            action::OPENING_HP,
            action::OPENING_SHIELD,
            MOMENT_AXIS,
            starskiff::ACTION,
        ] {
            refs.names.bind(name);
        }
        if let Some(rule) = m.finale.as_ref().and_then(|f| f.designation.as_ref()) {
            refs.names.bind(&rule.action);
        }
        for name in m
            .shared_phases
            .keys()
            .chain(m.phase_members.values().flatten())
        {
            refs.names.bind(name);
        }
        for name in m.reporter_photos.values() {
            refs.names.bind(name);
        }
        for table in m.automatic_actions.values() {
            for rule in table.values() {
                if let Some(check) = &rule.compare_enemy_scores {
                    refs.names.bind(&check.attack);
                }
            }
        }
        for table in m.auto_blast_attacks.values() {
            for rule in table.values() {
                refs.names.bind(&rule.attack);
            }
        }
        for table in m.auto_marked_attacks.values() {
            for rule in table.values() {
                refs.names.bind(&rule.attack);
            }
        }
        for table in m.auto_healing.values() {
            for rule in table.values() {
                if let crate::model::AutoHeal::CompareAttack { attack, .. } = rule {
                    refs.names.bind(attack);
                }
            }
        }
        for name in m.modifier_definitions.keys() {
            refs.names.bind(name);
        }
        for name in Element::ALL.map(effects::break_status_id) {
            refs.names.bind(name);
        }
        for definition in m.modifier_definitions.values() {
            for change in &definition.properties {
                match change.property {
                    Property::HealingOnHit | Property::LimitedHealingOnHit { .. } => {
                        refs.index.has_hit_healing = true
                    }
                    Property::TeamMaxHpConversion => refs.index.has_team_hp_conversion = true,
                    Property::SkillOrUltimateCritRateAgainstSlowed
                    | Property::SkillOrUltimateCritDamageAgainstSlowed => {
                        refs.index.has_slow_crit = true
                    }
                    Property::HitBonus { filter, stat } => {
                        use crate::modifiers::{HitFilter, HitStat};
                        if matches!(filter, HitFilter::Break | HitFilter::SuperBreak)
                            && stat != HitStat::DefenseIgnore
                        {
                            return Err("break hits only support defense ignore".into());
                        }
                        change.value.validate_hit()?;
                    }
                    _ => {}
                }
                refs.expression(&change.value);
            }
        }
        for table in tables {
            refs.actions(table)?;
        }
        for instance in &m.event_instances {
            refs.names.bind(&instance.id);
            if let Some(speed) = &instance.speed {
                refs.expression(speed);
            }
        }
        for event in &m.scheduled_events {
            refs.names.bind(&event.id);
            refs.effects(&event.effects);
        }
        for (id, ability) in &m.ability_lifecycles {
            if id.trim().is_empty() {
                return Err("empty ability lifecycle name".into());
            }
            refs.names.bind_ability(id, ability);
            refs.effects(&ability.on_add);
            refs.effects(&ability.on_remove);
        }
        for action in m.control_actions.values() {
            refs.names.bind(&action.id);
            refs.effects(&action.effects);
        }
        if let Some(c) = &m.mind_control {
            refs.names.bind(&c.action.id);
            refs.effects(&c.action.effects);
        }
        if let Some(o) = &m.opening_battle_event {
            refs.names.bind(&o.action.id);
            refs.effects(&o.action.effects);
        }
        for a in &m.traditional_summons {
            refs.names.bind(&a.action.id);
            refs.effects(&a.action.effects);
        }
        for t in m
            .triggers
            .iter()
            .chain(m.priority_triggers.values().flatten())
        {
            refs.effects(&t.effects);
        }
        for (_, listener) in m.modifier_listeners() {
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
                PersistentResponse::Effects { id, effects, .. } => {
                    refs.names.bind(id);
                    refs.effects(effects);
                }
                PersistentResponse::Ordered { eligible, .. } => refs.condition(eligible),
                _ => {}
            }
        }
        for f in m.transformations.values() {
            refs.names.bind(&f.finisher);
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
            refs.names.bind(&r.ultimate);
            refs.effects(&r.finish);
        }
        for r in m.charge_sequences.values() {
            refs.names.bind(&r.ultimate);
            refs.effects(&r.finish);
        }
        for r in m.front_lethal_guards.values() {
            refs.effects(&r.after_payment);
        }
        for r in m.assist_skills.values() {
            refs.names.bind(&r.action);
            refs.effects(&r.self_effects);
            refs.effects(&r.other_effects);
            refs.effects(&r.partner_effects);
        }
        if let Some(r) = m.finale.as_ref().and_then(|f| f.reward.as_ref()) {
            refs.effects(&r.effects);
        }
        if let Some(error) = refs.invalid_declaration {
            return Err(error);
        }
        refs.index.bind(&refs.modifiers, &refs.implants)
    }

    fn actions(&mut self, actions: &ActionTable<'a>) -> Result<(), String> {
        for a in actions.iter() {
            self.names.bind(&a.id);
            self.effects(&a.effects);
        }
        for (name, kind) in self.local.drain(..) {
            actions.requested(name, kind)?;
        }
        Ok(())
    }
    fn expression(&mut self, e: &'a Expression) {
        use Expression::*;
        match e {
            TargetSkillProperty {
                skill: crate::expression::SkillSelector::Named(name),
                ..
            } => {
                self.names.bind(name);
            }
            Outcome { field } => {
                use OutcomeField::*;
                let single = match field {
                    Requested | Actual | Overflow | Underflow | Absorbed => true,
                    Count
                    | SuccessCount
                    | TotalRequested
                    | TotalActual
                    | TotalOverflow
                    | TotalUnderflow
                    | TotalAbsorbed
                    | StatusCount { .. } => false,
                };
                if self.outcome == OutcomeScope::Outside {
                    self.invalid_declaration
                        .get_or_insert_with(|| "no active effect outcome".into());
                } else if single && self.outcome != OutcomeScope::Each {
                    self.invalid_declaration
                        .get_or_insert_with(|| "single outcome field requires on_each".into());
                }
            }
            ResourceChange { .. } if self.resource_depth == 0 => {
                self.invalid_declaration
                    .get_or_insert_with(|| "no active resource result".into());
            }
            Resource { resource, .. } => {
                if let Err(e) = resource.validate_query(self.rules, self.declared) {
                    self.invalid_declaration.get_or_insert(e);
                }
            }
            When { condition, value } => {
                self.condition(condition);
                self.expression(value);
            }
            Event {
                field: EventValue::TargetAttackDamage,
            } => self.index.target_attack_damage = true,
            ModifierStacks { id, .. } | ModifierAggregate { id, .. } => {
                self.modifiers.push((id, false))
            }
            ModifierDynamicValue { variable, .. } => self.modifiers.push((&variable.id, false)),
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
            OutcomeSourceCurrent if self.outcome == OutcomeScope::Outside => {
                self.invalid_declaration
                    .get_or_insert_with(|| "OutcomeSourceCurrent requires a result branch".into());
            }
            ActionName { name } | HasAbility { id: name, .. } => {
                self.names.bind(name);
            }
            AppliedModifier { id } | RemovedModifier { id } => self.modifiers.push((id, false)),
            OutcomeIs { .. } if self.outcome != OutcomeScope::Each => {
                self.invalid_declaration
                    .get_or_insert_with(|| "OutcomeIs requires on_each".into());
            }
            BattleEventId { id, .. } => self.expression(id),
            CanFundFollowUp {
                action, available, ..
            } => {
                self.names.bind(action);
                self.expression(available);
            }
            Compare { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            GroupHitOwnedModifier { id, .. } | HadModifierBeforeDeath { id, .. } => {
                let hit = matches!(c, GroupHitOwnedModifier { .. });
                self.modifiers.push((id, hit));
                if let Some(key) = self.index.resolve(id) {
                    let marks = if hit {
                        &mut self.index.group_marks
                    } else {
                        &mut self.index.death_marks
                    };
                    if !marks.contains(&key) {
                        marks.push(key);
                    }
                }
            }
            FrontAttackHitModifier { id }
            | TeammateAttackHitModifier { id }
            | OwnerHasModifier { id, .. }
            | PhasingEnemyHasModifier { id }
            | HasModifierFrom { id, .. }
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
        if !list.is_empty() && self.effect_depth >= Effect::MAX_DEPTH {
            let message = if self.resource_depth >= Effect::MAX_DEPTH {
                "resource result nesting exceeds effect budget"
            } else {
                "effect nesting exceeds effect budget"
            };
            self.invalid_declaration
                .get_or_insert_with(|| message.into());
            return;
        }
        for e in list {
            match e {
                Request {
                    action: Some(action),
                    ..
                }
                | ScheduleEvent { id: action, .. }
                | ControlSummon { id: action, .. }
                | SetSharedPhase { key: action, .. }
                | SetSharedPhaseThreshold { key: action, .. }
                | DeploySingleUseSummon { action, .. }
                | RequestOrdered { action, .. }
                | CancelOrdered { action }
                | RequestAreaSkill { action }
                | RequestAttackInsert { action, .. }
                | RequestUniqueFollowUp { action, .. }
                | RequestLinkedFollowUp { action, .. }
                | RequestFollowUpOnAllyAttack { action }
                | RequestFollowUpOnOwnAttack { action }
                | RequestCounterOnAllyAttacked { action, .. }
                | RequestFrontCounterOnAllyAttacked { action, .. }
                | RequestReactiveFollowUp { action, .. }
                | RequestCounter { action, .. }
                | RequestDeathRattle { action, .. }
                | RequestUntargetedDeathRattle { action, .. }
                | AddAbility { id: action, .. }
                | RemoveAbility { id: action, .. }
                | WithAttachedAbility { id: action, .. } => {
                    self.names.bind(action);
                }
                _ => {}
            }
            match e {
                RequestAttackInsert { arguments, .. } => {
                    for value in arguments.values() {
                        self.expression(value);
                    }
                }
                WithCommittedHit { effect, .. }
                    if effect.outcome_kind() != Some(crate::model::OutcomeKind::Damage) =>
                {
                    self.invalid_declaration.get_or_insert_with(|| {
                        format!("WithCommittedHit does not support {}", effect.kind().name())
                    });
                    return;
                }
                WithResult { effect, .. } if effect.outcome_kind().is_none() => {
                    self.invalid_declaration.get_or_insert_with(|| {
                        format!("WithResult does not support {}", effect.kind().name())
                    });
                    return;
                }
                ChangeResource {
                    resource,
                    operation,
                    amount,
                    ..
                } => {
                    if let Err(e) =
                        resource.validate_update(self.rules, self.declared, *operation, amount)
                    {
                        self.invalid_declaration.get_or_insert(e);
                    }
                    self.expression(amount);
                }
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
                | DispelMatching {
                    limit: Some(value), ..
                }
                | DispelWith {
                    limit: Some(value), ..
                }
                | SetTimer {
                    remaining_av: value,
                    ..
                }
                | SetTimerSpeed { speed: value, .. }
                | SetNextTurnDistance { ratio: value, .. }
                | SetActionDistance {
                    fraction: value, ..
                }
                | SetLocalVariable { value, .. }
                | SetDynamicValue { value, .. }
                | SetModifierDynamicValue { value, .. }
                | SetModifierDynamicValueIfDefined { value, .. }
                | RegenerateEnergy { amount: value, .. }
                | UltimateResource { amount: value, .. }
                | SkillPoints { amount: value, .. }
                | TeamSkillPoints { amount: value, .. }
                | TeamShield { amount: value, .. }
                | DynamicEnergy { amount: value, .. }
                | TaggedEnergy { amount: value, .. }
                | GainDynamicPunchlines { amount: value }
                | SetMemospriteHp { amount: value, .. }
                | SupplyMemospriteHp { amount: value, .. }
                | DynamicHeal { amount: value, .. }
                | HealBy { amount: value, .. }
                | AvertDeath { hp: value }
                | PreventDeathHealPoints { amount: value, .. }
                | DynamicElationDamage { ratio: value, .. }
                | DynamicSplitElationDamage { ratio: value, .. }
                | DynamicInstantDot { ratio: value, .. }
                | ReduceToughnessRatio { ratio: value, .. }
                | ResetToughness {
                    value:
                        crate::model::ToughnessReset::Set(value)
                        | crate::model::ToughnessReset::Add(value),
                    ..
                }
                | DynamicToughness { amount: value, .. }
                | ElementalToughnessOnly { amount: value, .. }
                | AdditionalBreakDamage { ratio: value, .. }
                | AdditionalBreakDamageBy { ratio: value, .. }
                | DynamicElementalToughness { amount: value, .. }
                | FixedElementalToughness { amount: value, .. }
                | ConsumeHp {
                    cost: HpCost::Amount { value },
                    ..
                } => self.expression(value),
                AddAbility { variables, .. } => {
                    for (_, value) in variables {
                        self.expression(value);
                    }
                }
                ApplyModifier {
                    stacks, options, ..
                } => {
                    self.expression(stacks);
                    use crate::model::Chance as Probability;
                    if let Some(Probability::Fixed(rate) | Probability::Base(rate)) =
                        &options.chance
                    {
                        self.expression(rate);
                    }
                    for value in [
                        &options.max_stacks,
                        &options.stack_increment,
                        &options.duration_ticks,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        self.expression(value);
                    }
                    for (_, value) in &options.variables {
                        self.expression(value);
                    }
                }
                FormulaDamage { ratio, flat, .. }
                | ElementalDamage { ratio, flat, .. }
                | AdditionalDamage { ratio, flat, .. }
                | ElementalDamageBy { ratio, flat, .. }
                | AdditionalDamageBy { ratio, flat, .. }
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
                // 纯效果和额外战技在各自的请求入口检查动作、上下文与目标。
                Request {
                    action: Some(action),
                    target: Target::SelfUnit,
                    kind:
                        kind @ (RequestKind::FollowUp
                        | RequestKind::Ultimate
                        | RequestKind::FreeUltimate
                        | RequestKind::ExtraTurn),
                } => self.local.push((action, *kind)),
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
                | ApplyModifier { id, .. }
                | RequestExtraTurnOrSave { modifier: id, .. }
                | RedistributeModifier { id, .. }
                | AdvanceWithSummons {
                    after: Some(id), ..
                } => self.modifiers.push((id, true)),
                DispelWith { options, .. } => {
                    for id in &options.unless_holder_has {
                        self.modifiers.push((id, false));
                    }
                }
                SetModifierDynamicValue { variable, .. }
                | SetModifierDynamicValueIfDefined { variable, .. } => {
                    self.modifiers.push((&variable.id, false))
                }
                AddModifierStacks { id, .. }
                | RevokeModifier { id }
                | RemoveModifier { id, .. }
                | TransferModifier { id, .. } => self.modifiers.push((id, false)),
                _ => {}
            }
            for edge in e.semantics().edges() {
                let depth = self.resource_depth;
                let outer = self.outcome;
                let mut linked_start = None;
                match edge.role {
                    BranchRole::DirectOperation => {
                        // 执行器复用已进入的节点，直接操作与包装共用一层预算。
                        self.effects(edge.effects);
                        continue;
                    }
                    BranchRole::OutcomeEach => self.outcome = OutcomeScope::Each,
                    BranchRole::OutcomeComplete => self.outcome = OutcomeScope::Complete,
                    BranchRole::Body if matches!(e, AtHitEnd { .. }) => {
                        // 命中结束时才执行的任务可能晚于发起回调的返回。
                        self.names.bind_deferred(edge.effects);
                        self.outcome = OutcomeScope::Outside;
                    }
                    BranchRole::Linked => linked_start = Some(self.local.len()),
                    BranchRole::ResourceResult => {
                        self.resource_depth += 1;
                    }
                    BranchRole::Repeat(RepeatRule::Count(count)) => self.expression(count),
                    BranchRole::Repeat(RepeatRule::While(condition, limit)) => {
                        self.condition(condition);
                        if let Some(value) = limit {
                            self.expression(value);
                        }
                    }
                    BranchRole::Conditional(condition) | BranchRole::Filtered(condition) => {
                        self.condition(condition);
                        // 缺席队友提供的状态永远无法命中，保留另一条边的声明。
                        if matches!(condition,
                            Condition::HasModifier { id, .. } | Condition::HasModifierFrom { id, .. }
                                | Condition::HadModifierBeforeDeath { id, .. }
                                if self.index.resolve(id).is_none()
                        ) {
                            continue;
                        }
                    }
                    BranchRole::Body
                    | BranchRole::Optional
                    | BranchRole::Otherwise
                    | BranchRole::Selected
                    | BranchRole::Empty
                    | BranchRole::Success
                    | BranchRole::Resisted
                    | BranchRole::Failure
                    | BranchRole::Opening => {}
                }
                self.effect_depth += 1;
                self.effects(edge.effects);
                self.effect_depth -= 1;
                self.outcome = outer;
                self.resource_depth = depth;
                if let Some(start) = linked_start {
                    self.local.truncate(start);
                }
            }
        }
    }
}
