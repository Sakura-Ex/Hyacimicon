//! 逐命中计算属性、暴击和伤害，再分派命中与死亡事件。
use super::{DamageSequence, DamageSource};
use crate::engine::*;
use crate::model::AttackShareRecipient;
mod dots;
mod hit;
mod segment;
pub(in crate::engine) use segment::DamageBatch;

impl AttackType {
    /// 原类别或当前来源的别名匹配时，本次命中满足该类别。
    pub(in crate::engine) fn matches_attack_type(
        self,
        alias: Option<Self>,
        required: Self,
    ) -> bool {
        self == required || alias == Some(required)
    }
}

/// 命中名单可供同段预览，纠缠和联动在确认原命中有效后才生效。
#[derive(Default)]
pub(in crate::engine) struct HitCredit {
    entanglement: Option<u64>,
    companion: Option<usize>,
    /// 普通与追击可以同时成立。保留本击看见的施加者和类别，等原命中结算后再去重。
    group_marks: Vec<(UnitId, ModifierId, bool)>,
}

impl HitCredit {
    pub(in crate::engine) fn confirm<F: DamageFormula>(
        &self,
        state: &mut State<'_, F>,
        victim: UnitId,
        amount: f64,
    ) {
        for &mark in &self.group_marks {
            if !state.attack.group_marks.contains(&mark) {
                state.attack.group_marks.push(mark);
            }
        }
        if let Some(serial) = self.entanglement {
            // 同段回调可能驱散或重挂纠缠，只增加原实例的层数。
            if let Some(status) = state.units[victim.index()]
                .modifiers
                .instances
                .iter_mut()
                .find(|m| {
                    m.break_tick
                        .as_ref()
                        .is_some_and(|tick| tick.serial == serial)
                })
            {
                status.add_stacks(1);
            }
        }
        if let Some(index) = self.companion {
            state.character_record_hit(index, victim, amount);
        }
    }
}

/// 攻击倍率和固定值仍在原位置求值。仅逐击攻击加成跟随命中前的层数变化。
#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageBase {
    pub(in crate::engine) amount: f64,
    attack_ratio: f64,
    initial_bonus: f64,
}

impl From<f64> for DamageBase {
    fn from(amount: f64) -> Self {
        Self {
            amount,
            attack_ratio: 0.,
            initial_bonus: 0.,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn scaled_damage_base(
        &self,
        actor: UnitId,
        scale: Scale,
        ratio: f64,
        flat: f64,
    ) -> Result<DamageBase, String> {
        let amount = finite(self.scale(actor, scale)? * ratio + flat, "base damage")?;
        if !matches!(scale, Scale::Attack) || ratio == 0. {
            return Ok(amount.into());
        }
        let initial_bonus = self.units[actor.index()]
            .modifiers
            .delta(Property::HitAttackAddedRatio)?;
        Ok(DamageBase {
            amount,
            attack_ratio: ratio,
            initial_bonus,
        })
    }

    pub(in crate::engine) fn base_at_hit(
        &self,
        actor: UnitId,
        base: DamageBase,
    ) -> Result<f64, String> {
        if base.attack_ratio == 0. {
            return Ok(base.amount);
        }
        let bonus = self.units[actor.index()]
            .modifiers
            .delta(Property::HitAttackAddedRatio)?;
        if bonus == base.initial_bonus {
            return Ok(base.amount);
        }
        let white = self.base_attack_stat(actor);
        finite(
            base.amount + white * (bonus - base.initial_bonus) * base.attack_ratio,
            "base damage at hit",
        )
    }
}

enum DamageOrigin {
    /// 主动攻击携带待确认的命中登记，独立伤害与周期结算沿用直接扣血流程。
    Direct(Option<HitCredit>),
    Additional {
        counts_as_hit: bool,
    },
    /// 保留原目标，后续回调使其退场时一并取消旧生命的分摊。
    Shared {
        original: UnitId,
        recipient: Option<AttackShareRecipient>,
        from_additional: bool,
    },
}

impl state::CombatUnit<'_> {
    fn can_receive_share(&self, recipient: Option<AttackShareRecipient>) -> bool {
        self.alive()
            || (recipient == Some(AttackShareRecipient::AliveOrPendingZero) && self.pending_zero)
    }
}

/// 共生部位独立受击，死亡、复活和转阶段还要核对实际扣血的主体。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct DamageLife {
    victim: UnitId,
    target: (u32, u8),
    pool: UnitId,
    pool_life: (u32, u8),
}

impl DamageLife {
    /// 回调结束后，受击者仍在场且两者仍处于命中前的生命时才继续结算。
    pub(in crate::engine) fn is_current<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        state.units[self.victim.index()].alive() && self == state.damage_life(self.victim)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同时记录生命池主体。新旧主体的阶段和剩余复活次数可能恰好相同。
    pub(in crate::engine) fn damage_life(&self, victim: UnitId) -> DamageLife {
        let life = |id: UnitId| {
            let unit = &self.units[id.index()];
            (unit.phase, unit.revivals_left)
        };
        let pool = self.hp_recipient(victim);
        DamageLife {
            victim,
            target: life(victim),
            pool,
            pool_life: life(pool),
        }
    }

    /// 本击的加成与削韧判定计入匹配的隐藏弱点。只读计算结束后恢复可见性，
    /// 让后续回调和同段其他目标看到已经结算的命中。
    pub(in crate::engine) fn with_hit_weakness<T>(
        &mut self,
        victim: UnitId,
        element: Option<Element>,
        read: impl FnOnce(&Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let Some(element) = element else {
            return read(self);
        };
        let previous = self.units[victim.index()].secret_weakness;
        self.reveal_weakness(victim, element);
        let result = read(self);
        self.units[victim.index()].secret_weakness = previous;
        result
    }

    /// 监听器另起攻击时优先使用自己的帧。附伤可沿用触发事件中同一攻击的快照。
    fn damage_attack_snapshot(&self, additional: bool) -> Option<state::AttackSnapshot> {
        self.attack_snapshot().or_else(|| {
            if !additional {
                return None;
            }
            let frame = self.attack.snapshot?;
            self.event.attack_snapshot().filter(|a| a.id == frame.id)
        })
    }

    fn attack_guards(&self, source: Source, victim: UnitId, additional: bool) -> bool {
        self.attack.guarded_target == Some(victim)
            && self.attack.owner == source.unit()
            && !self.attack.completed
            && self.damage_attack_snapshot(additional).is_some()
    }

    /// 独立于选敌通知，保留每段与每个目标。嵌套结算切换生命后放弃原命中。
    pub(in crate::engine) fn before_damage_roll(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        kind: Option<AttackType>,
        additional: bool,
    ) -> Result<bool, String> {
        let counted = !additional && kind.is_some_and(|k| k != AttackType::Dot);
        self.before_damage_event(actor, victim, action, kind, additional, counted)
    }

    // 主动持续伤害与普通攻击都预览下一击，周期结算与引爆保持当前序号。
    fn before_damage_event(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        kind: Option<AttackType>,
        additional: bool,
        counted: bool,
    ) -> Result<bool, String> {
        let event = BattleEvent::BeforeDamage;
        if !self.listeners.observes(event) {
            return Ok(true);
        }
        let life = self.damage_life(victim);
        let source = Some(actor.into());
        // 命中前事件预览本击序号与目标数，实际记录等嵌套结算通过后再写入。
        let mut snapshot = self.damage_attack_snapshot(additional);
        if counted && self.attack.owner == Some(actor) {
            if let Some(next) = &mut snapshot {
                next.hit_index += 1;
                next.target_count =
                    self.attack.targets.len() + usize::from(!self.attack.targets.contains(&victim));
            }
        }
        let change = EventResult::PendingDamage {
            snapshot,
            kind: kind.map(|k| self.classify_hit(actor.into(), k)),
            additional,
        };
        self.dispatch_event(
            event,
            source,
            Some(action),
            None,
            EventContext {
                source,
                target: Some(victim),
                change,
            },
        )?;
        Ok(life.is_current(self))
    }

    /// 按攻击者与受击者之间的状态来源，计算额外易伤和减伤后保留的比例。
    fn pair_modifiers(&self, actor: Option<UnitId>, victim: UnitId) -> (f64, f64) {
        let mut vulnerability = 0.;
        let mut retention = 1.;
        let Some(actor) = actor else {
            return (vulnerability, retention);
        };
        let mut challenged = false;
        for mark in &self.units[actor.index()].modifiers.instances {
            if mark.state.source == victim {
                for &(property, value) in &mark.values {
                    if property == Property::VulnerabilityToSource {
                        challenged = true;
                        vulnerability += value * f64::from(mark.state.stacks);
                    }
                }
            }
        }
        let book = &self.units[victim.index()].modifiers;
        for mark in &book.instances {
            for &(property, value) in &mark.values {
                match property {
                    Property::VulnerabilityFromSource if mark.state.source == actor => {
                        vulnerability += value * f64::from(mark.state.stacks);
                    }
                    Property::ReductionOutsideTaunt
                        if !challenged && !book.reduction_disabled() =>
                    {
                        retention *= 1. - value;
                    }
                    _ => {}
                }
            }
        }
        (vulnerability, retention)
    }

    /// 将目标面板与当前状态合成同一个易伤乘区。
    fn target_vulnerability(&self, victim: UnitId, is_break: bool) -> Result<f64, String> {
        let defender = &self.units[victim.index()];
        let extra = self
            .input
            .mechanics
            .support_costs
            .get(&defender.spec.rule_id)
            .map_or(0.0, |cost| cost.extra(defender.health.max_hp));
        let break_bonus = if is_break {
            self.total(victim, Attribute::BreakVulnerability)?
        } else {
            0.
        };
        let low_hp = if defender.hp <= defender.health.max_hp * 0.5 {
            defender.modifiers.delta(Property::VulnerabilityBelowHalf)?
        } else {
            0.
        };
        let vulnerability = finite(
            self.total(victim, Attribute::Vulnerability)? + extra + break_bonus + low_hp,
            "combined vulnerability",
        )?;
        if vulnerability < -1.0 {
            return Err("combined vulnerability must be >= -1".into());
        }
        Ok(vulnerability)
    }

    /// 按实际攻击者登记命中，按面板持有者读取伤害属性。
    pub(in crate::engine) fn damage_hits(
        &mut self,
        source: impl Into<DamageSource>,
        action: crate::engine::EffectOrigin<'_>,
        base: impl Into<DamageBase>,
        sequence: DamageSequence,
        can_crit: bool,
        target: Target,
    ) -> Result<(), String> {
        let base = base.into();
        match sequence {
            DamageSequence::Attack(hits) => self.damage_sequence::<false>(
                source.into(),
                action,
                base,
                (hits, false, None),
                (can_crit, None),
                target,
            ),
            DamageSequence::Additional { counts_as_hit } => self.damage_sequence::<true>(
                source.into(),
                action,
                base,
                (1, counts_as_hit, None),
                (can_crit, None),
                target,
            ),
        }
    }

    /// 固定暴击参数只传给这一笔附伤，嵌套监听产生的新命中沿用各自动作的面板。
    pub(in crate::engine) fn critical_additional_damage(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        base: f64,
        crit_damage: f64,
    ) -> Result<(), String> {
        self.damage_sequence::<true>(
            actor.into(),
            action,
            base.into(),
            (1, false, None),
            (true, Some(crit_damage)),
            Target::ContextTarget,
        )
    }

    /// 动态段和按命中名单追加的伤害在外层选好目标，逐人求值后交给同一批次结算。
    pub(in crate::engine) fn hit_in_batch<const ADDITIONAL: bool>(
        &mut self,
        source: DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        base: DamageBase,
        can_crit: bool,
        batch: &mut DamageBatch,
    ) -> Result<(), String> {
        self.damage_sequence::<ADDITIONAL>(
            source,
            action,
            base,
            (1, false, Some(batch)),
            (can_crit, None),
            Target::ContextTarget,
        )
    }

    // 在循环前选定结算路径，普通伤害沿用原有的段和目标记录。
    fn damage_sequence<const ADDITIONAL: bool>(
        &mut self,
        source: DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        base: DamageBase,
        hits: (u8, bool, Option<&mut DamageBatch>),
        critical: (bool, Option<f64>),
        target: Target,
    ) -> Result<(), String> {
        if self.is_linked_actor(source.actor) {
            self.damage_targets::<ADDITIONAL, true>(source, action, base, hits, critical, target)
        } else {
            self.damage_targets::<ADDITIONAL, false>(source, action, base, hits, critical, target)
        }
    }

    fn damage_targets<const ADDITIONAL: bool, const LINKED: bool>(
        &mut self,
        source: DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        base: DamageBase,
        (hits, counts_as_hit, mut outer): (u8, bool, Option<&mut DamageBatch>),
        (can_crit, fixed_crit_damage): (bool, Option<f64>),
        target: Target,
    ) -> Result<(), String> {
        let DamageSource { actor, panel } = source;
        let factor = if self.units[actor.index()].ally && !self.is_opening_event(actor) {
            self.input.mechanics.ally_damage_factor
        } else {
            1.0
        };
        for _ in 0..hits {
            if LINKED && !self.can_act(actor) {
                break;
            }
            let segment = !ADDITIONAL && self.begin_segment();
            let mut victims = self.targets(actor, action, target)?;
            let guard = if ADDITIONAL {
                None
            } else {
                self.before_attack_hits(actor, action, victims.as_mut_slice())?;
                self.guard_candidate(actor, target, victims.as_mut_slice())
            };
            let mut local = DamageBatch::default();
            let batch = match outer.as_deref_mut() {
                Some(batch) => batch,
                None => {
                    local = self.damage_batch(victims.as_mut_slice());
                    &mut local
                }
            };
            for victim in victims {
                self.recheck_damage_batch(batch);
                if LINKED && !self.can_act(actor) {
                    break;
                }
                // An earlier recipient's callbacks can remove a later AoE target.
                if !self.units[victim.index()].alive() {
                    continue;
                }
                if !factor.is_finite() || factor < 0.0 {
                    return Err("ally_damage_factor must be finite and non-negative".into());
                }
                if !ADDITIONAL && !self.before_attack_damage(actor, victim, action, guard, batch)? {
                    continue;
                }
                let attack_type = self.hit_attack_type(actor);
                if !self.before_damage_roll(actor, victim, action, Some(attack_type), ADDITIONAL)? {
                    continue;
                }
                if LINKED && !self.can_act(actor) {
                    break;
                }
                let mut credit =
                    (!ADDITIONAL).then(|| self.record_attack_recipient(actor, victim, target));
                let snapshot = self
                    .modifier_snapshot
                    .as_deref()
                    .filter(|(e, _)| ADDITIONAL && Some(*e) == self.damage_context.element);
                let mut attacker = if panel != actor {
                    // 欢愉伤害按本击元素取穿透，借用者可缺省该元素的普通增伤。
                    self.attack_panel(panel, self.damage_context.element)?
                } else if let Some((_, stats)) = snapshot {
                    stats.clone()
                } else {
                    self.attack_stats(actor, self.damage_context.element)?
                };
                let victim_id = self.units[victim.index()].spec.rule_id;
                if !self.units[victim.index()].ally && self.elite_or_boss(victim_id) {
                    attacker.damage_bonus += self.units[panel.index()]
                        .modifiers
                        .delta(Property::DamageBonusAgainstElite)?;
                }
                let direct = !ADDITIONAL && self.event_depth == 0;
                let record = if direct {
                    action.action().and_then(|id| {
                        self.character_before_hit(actor, id, &mut attacker.damage_bonus)
                    })
                } else {
                    None
                };
                if can_crit {
                    attacker.crit_rate = self.total(panel, Attribute::CritRate)?;
                }
                attacker.crit_damage = self.total(panel, Attribute::CritDamage)?;
                let regarded = self.regarded_hit_attack_type(actor, attack_type);
                let modifiers = &self.units[panel.index()].modifiers;
                // 联合攻击会切换攻击帧的来源，动作类别仍归原施放者。
                let direct_action = self
                    .current_action
                    .filter(|_| {
                        direct
                            && self.attack.owner == Some(actor)
                            && self.action_caster() == Some(actor)
                    })
                    .map(|a| a.kind);
                if self.has_slow_crit
                    && can_crit
                    && matches!(
                        direct_action,
                        Some(ActionKind::Skill | ActionKind::Ultimate)
                    )
                    && self.units[victim.index()].modifiers.slowed()
                {
                    attacker.crit_rate +=
                        modifiers.delta(Property::SkillOrUltimateCritRateAgainstSlowed)?;
                    attacker.crit_damage +=
                        modifiers.delta(Property::SkillOrUltimateCritDamageAgainstSlowed)?;
                }
                if direct_action == Some(ActionKind::Skill) {
                    attacker.crit_damage += modifiers.delta(Property::SkillCritDamage)?;
                }
                let ultimate = attack_type.matches_attack_type(regarded, AttackType::Ultimate);
                let insert = attack_type.matches_attack_type(regarded, AttackType::Insert);
                let bonus =
                    self.with_hit_weakness(victim, self.damage_context.element, |state| {
                        let modifiers = &state.units[panel.index()].modifiers;
                        attacker.damage_bonus +=
                            modifiers.conditional_damage_bonus(|property| match property {
                                Property::DamageBonusAgainstDot(element) => {
                                    state.units[victim.index()].modifiers.has_dot(element)
                                }
                                Property::DamageBonusAtWeaknessCount { minimum } => {
                                    state.weakness_count(victim) >= u32::from(minimum)
                                }
                                Property::DamageBonusAgainstWeakness(element) => {
                                    let natural = state
                                        .input
                                        .mechanics
                                        .natural_weaknesses
                                        .get(&victim_id)
                                        .map_or(&[][..], Vec::as_slice);
                                    state.weakness_override(victim).is_some()
                                        || state.matches_weakness(victim, element, natural)
                                }
                                _ => false,
                            })?;
                        let ignore = modifiers.delta(Property::DefenseIgnorePerWeakness)?;
                        if ignore != 0. {
                            attacker.defense_ignore +=
                                ignore * f64::from(state.weakness_count(victim));
                        }
                        state.hit_bonuses(
                            source,
                            victim,
                            hit::HitRuleInput {
                                kind: HitKind::Attack(attack_type),
                                action: direct_action,
                                alias: regarded,
                                element: state.damage_context.element,
                                base_break_effect: 0.,
                            },
                        )
                    })?;
                let modifiers = &self.units[panel.index()].modifiers;
                if can_crit {
                    let bonus = modifiers.delta(Property::CritRateAgainstDebuffed)?;
                    if bonus != 0. && self.debuff_count(victim) > 0 {
                        attacker.crit_rate += bonus;
                    }
                }
                if ultimate {
                    attacker.resistance_penetration +=
                        modifiers.delta(Property::UltimateResistancePenetration)?;
                    attacker.damage_bonus += modifiers.delta(Property::UltimateDamageBonus)?;
                }
                if insert {
                    attacker.damage_bonus += modifiers.delta(Property::InsertDamageBonus)?;
                    attacker.crit_damage += modifiers.delta(Property::InsertCritDamage)?;
                }
                attacker.defense_ignore += bonus.defense_ignore;
                attacker.damage_bonus += bonus.damage;
                if can_crit {
                    attacker.crit_rate += bonus.crit_rate;
                    attacker.crit_damage += bonus.crit_damage;
                }
                if attack_type == AttackType::Elation {
                    self.elation_hit_stats(&mut attacker);
                }
                if let Some(damage) = fixed_crit_damage {
                    attacker.crit_rate = 1.;
                    attacker.crit_damage = damage;
                }
                let base = self.base_at_hit(actor, base)?;
                let base = if ADDITIONAL
                    || matches!(attack_type, AttackType::Dot | AttackType::TrueDamage)
                {
                    base
                } else {
                    base + self.units[victim.index()]
                        .modifiers
                        .source_delta(Property::HitBaseFromSource, actor)
                };
                let received_follow_up = insert || self.implicit_follow_up(actor);
                let recipient_input = |state: &Self, target: UnitId| -> Result<_, String> {
                    let (mut input, retention) = state.hit_input(
                        Some(source),
                        target,
                        base,
                        &attacker,
                        state.damage_context.element,
                    )?;
                    let recipient = &state.units[target.index()].modifiers;
                    if attack_type == AttackType::Elation {
                        input.vulnerability += recipient.delta(Property::ElationVulnerability)?;
                    }
                    if received_follow_up {
                        input.vulnerability += recipient.delta(Property::InsertVulnerability)?;
                        input.crit_damage += recipient.delta(Property::InsertCritDamageTaken)?;
                    }
                    if ultimate {
                        input.vulnerability += recipient.delta(Property::UltimateVulnerability)?;
                    }
                    Ok((input, retention))
                };
                let (input, retention) = recipient_input(self, victim)?;
                let mut result = self.calculate_damage(HitContext {
                    source,
                    victim,
                    action,
                    kind: HitKind::Attack(attack_type),
                    direct_action,
                    input,
                    retention,
                    factor,
                    crit_rate: can_crit.then_some(attacker.crit_rate),
                })?;
                self.split_hit::<ADDITIONAL>(
                    batch,
                    actor,
                    victim,
                    action,
                    &mut result,
                    |state, target, hit| {
                        let (input, retention) = recipient_input(state, target)?;
                        // 同一命中共用暴击和幸运判定，各承伤者单独结算防御与减伤。
                        let crit = if hit.critical {
                            1. + input.crit_damage
                        } else {
                            1.
                        };
                        let shared = state.calculate_damage(HitContext {
                            source,
                            victim: target,
                            action,
                            kind: HitKind::Attack(attack_type),
                            direct_action,
                            input,
                            retention,
                            factor: factor * crit * hit.lucky_multiplier.unwrap_or(1.),
                            crit_rate: None,
                        })?;
                        Ok(shared.amount)
                    },
                )?;
                if let Some(original) = &mut credit {
                    original.companion = record;
                }
                self.stage_hit(
                    batch,
                    actor.into(),
                    victim,
                    action,
                    result,
                    if ADDITIONAL {
                        DamageOrigin::Additional { counts_as_hit }
                    } else {
                        DamageOrigin::Direct(credit)
                    },
                )?;
            }
            self.finish_damage_batch(action, local)?;
            self.end_segment(actor, action, segment)?;
        }
        Ok(())
    }

    fn damage_distribution(
        &self,
        attacker: UnitId,
        victim: UnitId,
        additional: bool,
    ) -> Vec<(UnitId, f64, Option<AttackShareRecipient>)> {
        let rules = &self.input.mechanics;
        if rules.damage_shares.is_empty() && rules.team_damage_shares.is_empty() {
            return Vec::new();
        }
        for m in &self.units[victim.index()].modifiers.instances {
            let source = m.state.source;
            let id = m.state.id;
            let rule = &self.modifier_index[id];
            let guard = &self.units[source.index()];
            if let Some(ratio) = rule.share {
                // 收尾回调里另起的攻击可临时追加选人，限定分摊只看本次攻击原有的名单。
                let targets = &self.attack.targets;
                let count = self.attack.finished_len.unwrap_or(targets.len());
                let eligible = rule.attack_share.is_none()
                    || (self.damage_context.attack_type != Some(AttackType::Dot)
                        && self.attack.owner == Some(attacker)
                        && self.damage_attack_snapshot(additional).is_some()
                        && !self.attack.completed
                        && attacker != victim
                        && targets[..count].contains(&victim));
                if victim != source && eligible && guard.can_receive_share(rule.attack_share) {
                    return vec![(source, ratio, rule.attack_share)];
                }
            }
            if !guard.alive() {
                continue;
            }
            let Some(priority) = self.modifier_index[id].team_share else {
                continue;
            };
            if !self.units[victim.index()].on_row(BattleRow::Front) {
                continue;
            }
            let mut team: Vec<_> = self
                .entrants()
                .filter(|(i, unit)| {
                    *i != victim
                        && unit.alive()
                        && unit.on_row(BattleRow::Front)
                        && unit
                            .modifiers
                            .instances
                            .iter()
                            .any(|other| other.state.source == source && other.state.id == id)
                })
                .map(|(i, _)| (i, 0., None))
                .collect();
            let first = |i: UnitId| {
                matches!(
                    self.units[i.index()].position,
                    Some(BattlePosition::Line { slot: 0, .. })
                )
            };
            let count = team.len() as f64;
            let priority =
                priority.filter(|_| first(victim) || team.iter().any(|&(i, _, _)| first(i)));
            for (i, ratio, _) in &mut team {
                *ratio = match priority {
                    Some(weight) if first(*i) => weight,
                    Some(weight) => (1. - weight) / count,
                    None => 1. / (count + 1.),
                };
            }
            return team;
        }
        Vec::new()
    }

    fn barrier_blocks(&self, victim: UnitId, kind: HitKind) -> Result<bool, String> {
        Ok(
            !matches!(kind, HitKind::Attack(AttackType::Dot) | HitKind::BreakDot)
                && self.units[victim.index()]
                    .modifiers
                    .delta(Property::BlockDamageExcludeDot)?
                    > 0.,
        )
    }

    /// 分摊产生独立扣盾与损血事件，保留原攻击来源，不增加命中和选中次数。
    pub(in crate::engine) fn split_hit<const ADDITIONAL: bool>(
        &mut self,
        batch: &mut DamageBatch,
        source: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: &mut DamageResult,
        mut recalculate: impl FnMut(&mut Self, UnitId, &DamageResult) -> Result<f64, String>,
    ) -> Result<(), String> {
        // 后续目标的回调可能改变攻击者的别名。分配第一份伤害前固定整次命中的分类。
        let kind = self.hit_attack_type(source);
        hit.attack_type = Some(self.classify_hit(source.into(), kind));
        if self.attack_guards(source.into(), victim, ADDITIONAL) {
            return Ok(());
        }
        if self.barrier_blocks(victim, HitKind::Attack(kind))? {
            return Ok(());
        }
        let mut shares = self.damage_distribution(source, victim, ADDITIONAL);
        let mut remaining = 1.0_f64;
        for (target, ratio, _) in &mut shares {
            remaining -= *ratio;
            *ratio *= recalculate(self, *target, hit)?;
        }
        hit.amount *= remaining.max(0.);
        for (target, amount, recipient) in shares {
            let guard = &self.units[target.index()];
            if amount > 0. && guard.can_receive_share(recipient) {
                self.stage_hit(
                    batch,
                    source.into(),
                    target,
                    action,
                    DamageResult { amount, ..*hit },
                    DamageOrigin::Shared {
                        original: victim,
                        recipient,
                        from_additional: ADDITIONAL,
                    },
                )?;
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn guard_candidate(
        &self,
        actor: UnitId,
        selector: Target,
        victims: &[UnitId],
    ) -> Option<UnitId> {
        let event = BattleEvent::BeforeFrontCharacterDamage;
        if self.units[actor.index()].ally
            || !self.listeners.observes(event)
            || self.attack.guard_offered
            || !self.attack.is_current(actor, self.event_depth)
        {
            return None;
        }
        if selector == Target::ContextTarget && self.attack.guard_candidate.is_some() {
            return self.attack.guard_candidate;
        }
        let ratio = |i: UnitId| self.units[i.index()].hp / self.units[i.index()].health.max_hp;
        victims
            .iter()
            .copied()
            .filter(|&i| {
                self.is_participating_character(i)
                    && self.units[i.index()].alive()
                    && self.units[i.index()].on_row(BattleRow::Front)
            })
            .min_by(|&a, &b| ratio(a).total_cmp(&ratio(b)))
    }

    /// 在受击前回调确认目标仍存活后才提供抵挡机会，避免提前消耗充能。
    pub(in crate::engine) fn offer_attack_guard(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        victim: UnitId,
    ) -> Result<(), String> {
        let Some(attack) = self.attack_snapshot() else {
            return Ok(());
        };
        self.attack.guard_offered = true;
        self.dispatch_event(
            BattleEvent::BeforeFrontCharacterDamage,
            Some(victim.into()),
            Some(action),
            Some(Reaction::Guard),
            EventContext {
                source: Some(actor.into()),
                target: Some(victim),
                change: EventResult::Attack(attack),
            },
        )
    }

    pub(in crate::engine) fn record_attack_recipient(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        selector: Target,
    ) -> HitCredit {
        let mut credit = HitCredit::default();
        if self.attack.owner != Some(actor) {
            return credit;
        }
        // 直接选中的对象就是本击的主目标。弹射、扩散等上下文保留选人时的中心，
        // 子效果重新选敌只改变后续 AbilityTarget 的绑定。
        let primary = match selector {
            Target::AbilityTarget => true,
            Target::ContextTarget => self
                .target_context
                .frame
                .is_some_and(|f| f.from_primary && f.primary == Some(victim)),
            _ => false,
        };
        if primary && self.attack.finished_len.is_none() {
            self.attack.group_primary_hit = Some(victim);
            self.attack.original_hit |= self.attack.original_target == Some(victim);
        }
        if (self.has_attack_listener(BattleEvent::AfterAttack)
            || self.has_attack_listener(BattleEvent::AttackCompleted))
            && self.attack.finished_len.is_none()
            && self.units[actor.index()].ally
            && !self.is_opening_event(actor)
            && !self.units[victim.index()].ally
        {
            for m in &self.units[victim.index()].modifiers.instances {
                let id = m.state.id;
                if self.tracked_group_marks.contains(&id) {
                    let kind = self.hit_attack_type(actor);
                    let alias = self.regarded_hit_attack_type(actor, kind);
                    let follow_up = kind == AttackType::Insert
                        || alias == Some(AttackType::Insert)
                        || self.implicit_follow_up(actor);
                    let regular = kind == AttackType::Ultimate
                        || alias == Some(AttackType::Ultimate)
                        || (self.acting_unit() == Some(actor)
                            && self.current_action.is_some_and(|a| {
                                matches!(
                                    a.kind,
                                    ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
                                )
                            }));
                    for (matches, is_follow_up) in [(regular, false), (follow_up, true)] {
                        if matches {
                            credit.group_marks.push((m.state.source, id, is_follow_up));
                        }
                    }
                }
                if self.modifier_index[id].definition.is_some()
                    && !self.attack.hit_modifiers.contains(&id)
                {
                    self.attack.hit_modifiers.push(id);
                }
            }
        }
        if self.attack.insert_target(victim) {
            #[cfg(feature = "diagnostics")]
            if self.interval_trace {
                trace!(self, "hit_target", actor, Some(victim), None, None, None);
            }
            credit.entanglement = self.units[victim.index()]
                .modifiers
                .instances
                .iter()
                .filter_map(|status| status.break_tick.as_deref())
                .find(|tick| tick.element == Element::Quantum && tick.action != self.actions)
                .map(|tick| tick.serial);
        }
        if let Some(attack) = &mut self.attack.snapshot {
            attack.hit_index += 1;
            attack.target_count = self.attack.targets.len();
        }
        if let Some(segment) = &mut self.attack.segment_targets {
            if actor != victim && !segment.iter().any(|&(i, _)| i == victim) {
                segment.push((victim, 0.));
            }
        }
        credit
    }

    /// 普通命中、持续伤害快照和击破均按本次伤害的实际元素读取穿透。
    fn resistance_penetration(
        &self,
        actor: UnitId,
        element: Option<Element>,
    ) -> Result<f64, String> {
        let general = self.total(actor, Attribute::ResistancePenetration)?;
        let Some(element) = element else {
            return Ok(general);
        };
        let bonus = self.units[actor.index()]
            .modifiers
            .delta(Property::ElementResistancePenetration(element))?;
        finite(general + bonus, "combined resistance penetration")
    }

    /// 传统召唤物沿用主人面板，只有该轴实际出手时计入额外无视防御。
    fn attack_defense_ignore(&self, actor: UnitId) -> Result<f64, String> {
        let mut value = self.total(actor, Attribute::DefenseIgnore)?;
        if self
            .current_summon
            .is_some_and(|id| self.axes[self.summons[id.0].axis].unit() == actor)
        {
            value += self.units[actor.index()]
                .modifiers
                .delta(Property::SummonDefenseIgnore)?;
        }
        finite(value, "attack defense ignore")
    }

    /// 合并攻击者的实时面板与对应属性的增益。
    pub(in crate::engine) fn snapshot_attack(
        &self,
        actor: UnitId,
        element: Element,
    ) -> Result<Stats, String> {
        let mut stats = self.attack_stats(actor, Some(element))?;
        stats.attack = self.scale(actor, crate::model::Scale::Attack)?;
        Ok(stats)
    }
    fn attack_panel(&self, actor: UnitId, element: Option<Element>) -> Result<Stats, String> {
        let mut stats = self.units[actor.index()].spec.stats.clone();
        stats.defense_reduction = self.total(actor, Attribute::DefenseReduction)?;
        stats.defense_ignore = self.attack_defense_ignore(actor)?;
        stats.resistance_penetration = self.resistance_penetration(actor, element)?;
        stats.independent_multiplier = self.total(actor, Attribute::IndependentMultiplier)?;
        Ok(stats)
    }

    fn attack_stats(&self, actor: UnitId, element: Option<Element>) -> Result<Stats, String> {
        let mut stats = self.attack_panel(actor, element)?;
        stats.damage_bonus = self.total(actor, Attribute::DamageBonus)?;
        if self.memosprite_owner(actor).is_some()
            || self
                .current_summon
                .is_some_and(|id| self.axes[self.summons[id.0].axis].unit() == actor)
        {
            stats.damage_bonus += self.units[actor.index()]
                .modifiers
                .delta(Property::SummonDamageBonus)?;
        }
        Self::element_stats(
            stats,
            self.element_profiles.get(&self.owner_id(actor)),
            element,
        )
    }
    pub(in crate::engine) fn element_stats(
        mut stats: Stats,
        profile: Option<&crate::elements::ElementProfile>,
        element: Option<Element>,
    ) -> Result<Stats, String> {
        if let Some(element) = element {
            let source = profile.ok_or("missing attack element panel")?;
            stats.damage_bonus = finite(
                stats.damage_bonus
                    + source
                        .damage_bonus
                        .get(&element)
                        .ok_or("missing element damage bonus")?,
                "element damage bonus",
            )?;
        }
        Ok(stats)
    }

    /// 显式元素抗性优先。击破允许省略整张防御面板，已有面板则逐元素检查。
    fn element_resistance(
        &self,
        victim: UnitId,
        element: Element,
        is_break: bool,
    ) -> Result<f64, String> {
        let target = &self.units[victim.index()];
        let id = self.owner_id(victim);
        let Some(profile) = self.element_profiles.get(&id) else {
            if is_break {
                return Ok(target.spec.stats.resistance);
            }
            return Err("missing defense element panel".into());
        };
        if let Some(&value) = profile.resistance.get(&element) {
            return Ok(value);
        }
        if is_break {
            return Err(format!(
                "missing {} resistance for break target",
                element.name()
            ));
        }
        Err("missing element resistance".into())
    }

    /// Combine source inputs with the target's state and retained damage factor.
    pub(in crate::engine) fn hit_input(
        &self,
        source: Option<DamageSource>,
        victim: UnitId,
        base: f64,
        attacker: &Stats,
        element: Option<Element>,
    ) -> Result<(math::DamageInput, f64), String> {
        let unit = &self.units[victim.index()];
        let resistance = match element {
            Some(element) => self.element_resistance(victim, element, false)?,
            None => unit.spec.stats.resistance,
        };
        let (pair_bonus, pair_retention) = self.pair_modifiers(source.map(|s| s.actor), victim);
        let retention = self.incoming_retention(victim)? * pair_retention;
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.level,
            defense: self.effective_defense(victim)?,
            defense_reduction: attacker.defense_reduction
                + unit.modifiers.delta(Property::DefenseReductionTaken)?,
            defense_ignore: attacker.defense_ignore,
            resistance: self.resistance(victim, resistance, element)?,
            resistance_penetration: attacker.resistance_penetration,
            damage_bonus: attacker.damage_bonus
                + unit.modifiers.delta(Property::DamageBonusTaken)?,
            vulnerability: self.target_vulnerability(victim, false)?
                + pair_bonus
                + match source {
                    Some(s) => self.total(s.panel, Attribute::OutgoingVulnerability)?,
                    None => 0.,
                },
            toughness_broken: unit.toughness_broken,
            damage_reduction: 1.0 - retention,
            independent_multiplier: attacker.independent_multiplier,
            crit_damage: attacker.crit_damage
                + unit.modifiers.delta(Property::CritDamageTaken)?
                + source.map_or(0., |s| {
                    unit.modifiers
                        .source_delta(Property::CritDamageTakenFromSource, s.actor)
                }),
        };
        Ok((input, retention))
    }

    /// Apply damage and route hit and death callbacks using the current hit classification.
    /// 返回屏障判定后、护盾吸收前的伤害，供独立攻击逐目标报告。
    pub(in crate::engine) fn resolve_hit(
        &mut self,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
    ) -> Result<f64, String> {
        self.resolve_damage(actor, victim, action, hit, DamageOrigin::Direct(None))
    }

    /// 真实伤害使用已确定的数值，嵌套命中不继承外层元素。
    pub(in crate::engine) fn resolve_true_damage(
        &mut self,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        self.with_damage_context(
            state::DamageContext::new(None, AttackType::TrueDamage),
            |state| {
                state
                    .resolve_hit(actor, victim, action, DamageResult::plain(amount))
                    .map(|_| ())
            },
        )
    }

    fn resolve_damage(
        &mut self,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
        origin: DamageOrigin,
    ) -> Result<f64, String> {
        let (context, broken) = self.apply_hit(actor, victim, action, hit, origin)?;
        self.with_damage_context(Default::default(), |state| {
            state.settle_hp_loss(victim, context, action, &broken)
        })?;
        Ok(context
            .damage()
            .ok_or("missing resolved damage report")?
            .amount)
    }

    /// 在原始持续伤害扣血前通知监听者，分摊份额不重复派发。
    pub(in crate::engine) fn before_dot_hit(
        &mut self,
        source: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        kind: Option<AttackType>,
    ) -> Result<bool, String> {
        let event = BattleEvent::BeforeDotHit;
        if !self.listeners.observes(event) {
            return Ok(true);
        }
        let life = self.damage_life(victim);
        self.dispatch_event(
            event,
            Some(victim.into()),
            Some(action),
            None,
            EventContext {
                source: Some(source),
                target: Some(victim),
                // 技能持续伤害保留原类别及别名，击破持续伤害沿用击破分类。
                change: EventResult::PendingDamage {
                    snapshot: None,
                    kind: kind.map(|k| self.classify_hit(source, k)),
                    additional: false,
                },
            },
        )?;
        Ok(life.is_current(self))
    }

    fn apply_hit(
        &mut self,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        mut hit: DamageResult,
        origin: DamageOrigin,
    ) -> Result<(EventContext, Vec<shield::Layer>), String> {
        // 独立伤害和真实伤害直接结算，在此处取得本击的类别。
        let kind = *hit
            .attack_type
            .get_or_insert_with(|| self.classify_hit(actor, self.source_attack_type(actor)));
        // 分摊段可能在后续目标的回调中取消旧命中。只在原命中实际结算时公开。
        if !matches!(origin, DamageOrigin::Shared { .. }) {
            // 只累计本次攻击来源实际结算的直伤和计作命中的附伤。
            self.attack.insert_hit |= kind.original != AttackType::Dot
                && kind.matches(AttackType::Insert)
                && self.attack.owner.map(Source::Unit) == Some(actor)
                && matches!(
                    origin,
                    DamageOrigin::Direct(Some(_))
                        | DamageOrigin::Additional {
                            counts_as_hit: true
                        }
                );
            if let Some(element) = self.damage_context.element {
                self.reveal_weakness(victim, element);
            }
        }
        if let DamageOrigin::Direct(Some(credit)) = &origin {
            credit.confirm(self, victim, hit.amount);
        }
        let additional = matches!(
            origin,
            DamageOrigin::Additional { .. }
                | DamageOrigin::Shared {
                    from_additional: true,
                    ..
                }
        );
        let (mut report, broken) = self.apply_damage_in_attack(
            HitKind::Attack(kind.original),
            actor,
            victim,
            action,
            hit,
            additional,
        )?;
        match origin {
            DamageOrigin::Direct(_) => {}
            DamageOrigin::Shared { .. } => {
                report.shared = true;
                report.counts_as_hit = false;
            }
            DamageOrigin::Additional { counts_as_hit } => {
                report.additional = true;
                report.counts_as_hit = counts_as_hit;
            }
        }
        let context = EventContext {
            source: Some(actor),
            target: Some(victim),
            change: EventResult::Damage(report),
        };
        Ok((context, broken))
    }

    /// 击破和后续状态共用防御、抗性、易伤与货币战争击破增幅。
    pub(in crate::engine) fn break_amount(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        input: state::BreakPart,
        phase: super::BreakPhase,
    ) -> Result<f64, String> {
        use super::BreakPhase;
        let state::BreakPart {
            base,
            base_break_effect,
        } = input;
        // 初次击破随实际削韧公开，击破持续伤害还要等扣血前的回调通过。
        if matches!(phase, BreakPhase::Additional | BreakPhase::Super(_)) {
            self.reveal_weakness(victim, element);
        }
        let periodic = matches!(phase, BreakPhase::Periodic) && element.supports_dot();
        let unit = &self.units[victim.index()];
        let (kind, broken, retention) = match phase {
            BreakPhase::Initial => (HitKind::Break, true, 1.),
            BreakPhase::Additional => (
                HitKind::Break,
                unit.toughness_broken,
                self.incoming_retention(victim)?,
            ),
            BreakPhase::Periodic => (HitKind::Break, unit.toughness_broken, 1.),
            BreakPhase::Super(_) => (
                HitKind::SuperBreak,
                unit.toughness_broken,
                self.incoming_retention(victim)?,
            ),
        };
        let hit_ignore = self
            .with_hit_weakness(victim, Some(element), |state| {
                state.hit_bonuses(
                    actor.into(),
                    victim,
                    hit::HitRuleInput {
                        kind: if periodic { HitKind::BreakDot } else { kind },
                        action: None,
                        alias: None,
                        element: Some(element),
                        base_break_effect,
                    },
                )
            })?
            .defense_ignore;
        let unit = &self.units[victim.index()];
        let defense = self.effective_defense(victim)?;
        let (pair_bonus, pair_retention) = self.pair_modifiers(Some(actor), victim);
        let retention = retention * pair_retention;
        let mut vulnerability = self.target_vulnerability(victim, true)?
            + unit
                .modifiers
                .source_delta(Property::BreakVulnerabilityFromSource, actor)
            + pair_bonus
            + self.total(actor, Attribute::OutgoingVulnerability)?;
        if periodic {
            vulnerability += self.dot_vulnerability(victim)?;
        }
        let attacker = self.units[actor.index()].spec.stats;
        let resistance = self.element_resistance(victim, element, true)?;
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.level,
            defense,
            defense_reduction: self.total(actor, Attribute::DefenseReduction)?
                + unit.modifiers.delta(Property::DefenseReductionTaken)?,
            defense_ignore: self.attack_defense_ignore(actor)?
                + self.units[actor.index()]
                    .modifiers
                    .delta(Property::BreakDefenseIgnore)?
                + hit_ignore,
            resistance: self.resistance(victim, resistance, Some(element))?,
            resistance_penetration: self.resistance_penetration(actor, Some(element))?,
            damage_bonus: if matches!(phase, BreakPhase::Super(_)) {
                0.
            } else {
                self.units[actor.index()]
                    .modifiers
                    .delta(Property::BreakDamageBonus)?
                    .max(-1.)
            },
            vulnerability,
            toughness_broken: broken,
            damage_reduction: 0.0,
            independent_multiplier: if periodic {
                1. + self.team_dot_bonus(actor)?
            } else {
                1.
            },
            crit_damage: 0.0,
        };
        let amount = self
            .calculate_damage(HitContext {
                source: actor.into(),
                victim,
                action,
                kind,
                direct_action: None,
                input,
                retention,
                factor: match phase {
                    BreakPhase::Super(factor) => factor,
                    _ => 1.,
                },
                crit_rate: None,
            })?
            .amount;
        if amount < 0.0 {
            return Err("break damage must be non-negative".into());
        }
        Ok(amount)
    }

    /// 使用已计算的伤害扣盾和生命，返回同一次结算的数值与判定。
    pub(in crate::engine) fn apply_damage(
        &mut self,
        kind: HitKind,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
    ) -> Result<(DamageReport, Vec<shield::Layer>), String> {
        self.apply_damage_in_attack(kind, actor, victim, action, hit, false)
    }

    fn apply_damage_in_attack(
        &mut self,
        kind: HitKind,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
        additional: bool,
    ) -> Result<(DamageReport, Vec<shield::Layer>), String> {
        let mut amount = hit.amount;
        if let Source::Unit(actor) = actor {
            // 初始我方角色占据单位表前段。敌人、召唤物和开场事件使用原倍率。
            let percentages = &self.input.mechanics.ally_damage_percent;

            let real = matches!(kind, HitKind::Attack(AttackType::TrueDamage));
            if !real {
                let fatigue = self.units[actor.index()]
                    .modifiers
                    .delta(Property::Fatigue)?;
                amount *= (1. - fatigue).max(0.);
            }
            if !real && !percentages.is_empty() {
                if let Some(source) = self
                    .roster_position(actor)
                    .and_then(|index| percentages.get(index))
                {
                    amount *= f64::from(source.dealt) / 100.0;
                }
                if let Some(target) = self
                    .roster_position(victim)
                    .and_then(|index| percentages.get(index))
                {
                    amount *= f64::from(target.taken) / 100.0;
                }
                finite(amount, "unit damage")?;
            }
            self.notify_calculated_damage(listeners::CalculatedDamage {
                actor,
                victim,
                action,
                amount,
                real,
            })?;
        }
        if self.attack_guards(actor, victim, additional) {
            amount = 0.;
        }
        if amount > 0. && self.barrier_blocks(victim, kind)? {
            amount = 0.;
            // 收尾附伤由更深一层的监听器执行，事件携带所属攻击的编号。
            let in_group = self.attack_snapshot().is_some()
                || self
                    .event
                    .attack_snapshot()
                    .zip(self.attack.snapshot)
                    .is_some_and(|(event, frame)| event.id == frame.id);
            if (matches!(actor, Source::Axis(_)) || in_group && actor.unit() == self.attack.owner)
                && !self.attack.blocked_targets.contains(&victim)
            {
                self.attack.blocked_targets.push(victim);
            }
        }
        if amount > 0. && !self.input.mechanics.banger_guards.is_empty() {
            amount = self.apply_banger_guards(victim, action, amount)?;
        }
        let (absorbed, broken) = self.absorb_shields(victim, amount);
        let incoming = amount - absorbed;
        let pool = self.hp_recipient(victim);
        let unit = &self.units[pool.index()];
        let floor = unit
            .modifiers
            .damage_hp_floor(unit.health.max_hp)
            .min(unit.hp);
        let incoming = if floor > 0. {
            incoming.min(unit.hp - floor)
        } else {
            incoming
        };
        let guard = self.lethal_guard(pool, incoming);
        let protected = guard.is_some()
            || (incoming >= self.units[pool.index()].hp
                && self.units[pool.index()].alive()
                && (self.protected_allies.contains(&(pool, None))
                    || self.pay_front_guard(pool, action)?));
        let target = &mut self.units[pool.index()];
        let hp_loss = if protected {
            // 代偿、资源保命或同一行动内已免死时保留一点生命。
            let before = target.hp;
            target.hp = before.min(1.);
            before - target.hp
        } else {
            let loss = incoming.min(target.hp);
            target.hp = (target.hp - loss).max(floor);
            loss
        };
        // 同段余下的分摊份额不会再次触发致命伤害。
        let died = hp_loss > 0. && target.hp == 0.0;
        if let Some((i, cost)) = guard {
            self.pay_guard_cost(i, action, cost)?;
        }
        trace!(
            self,
            match kind {
                HitKind::Attack(_) => "damage",
                HitKind::Break | HitKind::BreakDot => "break_damage",
                HitKind::SuperBreak => "super_break_damage",
            },
            actor,
            Some(victim),
            Some(action.label()),
            Some(amount),
            Some(&hit)
        );
        trace!(
            self,
            "shield_absorbed",
            actor,
            Some(victim),
            Some(action.label()),
            Some(absorbed),
            None
        );
        trace!(
            self,
            "hp_loss",
            actor,
            Some(pool),
            Some(action.label()),
            Some(hp_loss),
            None
        );
        if let Some(rule) = self.occupation {
            if hp_loss > 0. && !self.units[victim.index()].ally && !rule.excluded.contains(&victim)
            {
                self.occupy_from_damage(actor, victim, hp_loss, rule.loss_ratio);
            }
        }
        let mut target_total = amount;
        // 逐目标收尾计入同次攻击引爆的持续伤害，整次攻击统计沿用原口径。
        // 两者都排除派生真伤，嵌套攻击使用独立的攻击帧。
        if !matches!(kind, HitKind::Attack(AttackType::TrueDamage))
            && self.attack.owner.is_some_and(|owner| {
                self.units[owner.index()].ally != self.units[victim.index()].ally
                    && actor.unit().is_some_and(|i| {
                        self.units[i.index()].ally == self.units[owner.index()].ally
                    })
            })
        {
            if let Some((_, total)) = self
                .attack
                .segment_targets
                .as_mut()
                .and_then(|targets| targets.iter_mut().find(|(i, _)| *i == victim))
            {
                *total = finite(*total + amount, "target attack damage")?;
                target_total = *total;
            }
            if !matches!(kind, HitKind::Attack(AttackType::Dot)) {
                if let Some(snapshot) = self.attack.snapshot.as_mut() {
                    snapshot.damage_total += amount;
                }
            }
        }
        let joint = if let Some((_, targets)) = self
            .joint_damage
            .as_mut()
            .filter(|(depth, _)| *depth == self.event_depth)
        {
            if let Some((_, sum)) = targets.iter_mut().find(|(id, _)| *id == victim) {
                *sum = finite(*sum + amount, "joint target damage")?;
                target_total = *sum;
            } else {
                targets.push((victim, amount));
                target_total = amount;
            }
            true
        } else {
            false
        };
        self.mark_reporter_hit(actor, victim, action)?;
        Ok((
            DamageReport {
                target_total,
                joint,
                attack: self.damage_attack_snapshot(additional),
                additional: false,
                shared: false,
                burn: hit.burn,
                break_damage: matches!(
                    kind,
                    HitKind::Break | HitKind::BreakDot | HitKind::SuperBreak
                ),
                counts_as_hit: matches!(kind, HitKind::Attack(k) if k != AttackType::Dot),
                dot_element: match kind {
                    HitKind::Attack(AttackType::Dot) => self.damage_context.element,
                    _ => None,
                },
                amount,
                absorbed,
                hp_loss,
                lethal: died,
                critical: hit.critical,
                lucky: hit.lucky_multiplier.is_some(),
                attack_type: hit.attack_type,
            },
            broken,
        ))
    }

    /// 护盾与溢出均不计入损血。此处同时覆盖普通、追加、真实、持续和击破伤害。
    fn occupy_from_damage(&mut self, source: Source, victim: UnitId, loss: f64, ratio: f64) {
        let Some(actor) = source.unit() else { return };
        let attacker = &self.units[actor.index()];
        // 传统召唤物直接使用主人。独立战斗事件没有角色归属，忆灵按主人检查。
        let actual = if self.is_participating_character(actor) {
            attacker
        } else if let Some(sprite) = self
            .input
            .mechanics
            .memosprites
            .iter()
            .find(|s| s.unit.id == attacker.spec.rule_id)
        {
            &self.units[sprite.owner.index()]
        } else {
            return;
        };
        if !actual.alive() && !actual.pending_zero {
            return;
        }
        let target = &mut self.units[victim.index()];
        // 每次占据量都小于等于刚损失的生命，因此不会再造成一次伤害或触发递归。
        target.occupied_hp = (target.occupied_hp + loss / target.health.max_hp * ratio).min(1.);
        target.apply_occupation_cap();
        trace!(
            self,
            "occupied_hp_ratio",
            source,
            Some(victim),
            None,
            Some(self.units[victim.index()].occupied_hp),
            None
        );
    }
}
