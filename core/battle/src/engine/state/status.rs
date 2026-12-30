//! 状态安装、变更与摘除。纯计时同步已接收的镜像，层数与变量写完后再开放面板观察。
mod book;
mod install;
mod payment;
mod periodic;
mod removal;
use super::*;
use crate::{
    engine::effects::{Removals, SettledRemovals, StatusBatch, StatusWrite},
    expression::Expression,
    modifiers::{ModifierDefinition, ModifierInstance},
    variables::ValueKey,
};
pub(in crate::engine) use book::ActiveModifiers;
pub(in crate::engine) use install::StatusApplication;
pub(in crate::engine) use payment::Substitute;

/// 本人动作按配置补扣持有者的两种回合寿命。补扣没有施加者，也不产生自然回合事件。
const OWNER_TICKS: [BattleEvent; 2] = [BattleEvent::TurnStart, BattleEvent::TurnEnd];

/// 事件时钟已全部提交。回能和移除使用同一批旧实例，诊断另保留召唤轴到期记录。
#[derive(Default)]
pub(in crate::engine) struct Expirations {
    pub(in crate::engine) turn: crate::entries::Entries<listeners::TurnExpiry>,
    pub(in crate::engine) removals: Vec<SettledRemovals>,
    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) expired: Vec<(Source, ModifierId)>,
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    /// 同源续期保留快照，实例变量与时钟一起生效。独立副本沿用各自的值。
    pub(in crate::engine) fn extend_modifier(
        &mut self,
        original: ModifierRef,
        inputs: BTreeMap<ValueKey, f64>,
        kind: Option<StatusKind>,
    ) -> Result<StatusWrite, String> {
        let address = original.id();
        let existing = original
            .get_mut(self.state)
            .ok_or("missing modifier to extend")?;
        let key = existing.state.id;
        if !existing.extend_lifetime() {
            return Err(format!(
                "cannot extend permanent modifier {}",
                self.state.modifier_index[key].name
            ));
        }
        existing.dynamic_values.extend(inputs);
        let snapshot = StatusWrite::capture(
            address.holder,
            address.summon,
            existing,
            Some(existing.state.stacks),
            kind,
        );
        self.state.sync_modifier_clock(original, key);
        Ok(snapshot)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 普通赋值先求右值。条件赋值先定位键，缺键时跳过求值和写入。
    /// 变量按非共享实例独立保存，提交时统一更新实时转化和追击资格。
    pub(in crate::engine) fn set_modifier_value(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        variable: &ModifierVariable,
        value: &Expression,
        if_defined: bool,
    ) -> Result<(), String> {
        let mut context = self.effect_values(actor, action);
        let ((holder, index), amount) = if if_defined {
            let (holder, index) = context.modifier_position(actor, variable)?;
            if !context.units[holder].modifiers.instances[index]
                .dynamic_values
                .contains_key(&variable.key)
            {
                return Ok(());
            }
            ((holder, index), context.evaluate(actor, value)?)
        } else {
            let amount = context.evaluate(actor, value)?;
            (context.modifier_position(actor, variable)?, amount)
        };
        self.write_values(|write| {
            write.state.units[holder].modifiers.book.instances[index]
                .dynamic_values
                .insert(variable.key.clone(), amount);
            Ok(())
        })
    }

    /// 先把各实例的实际增量同步到已接收的镜像，提交面板后才逐笔通知。
    /// 轴状态独立计层，沿用轴自己的效果边界。
    pub(in crate::engine) fn add_modifier_stacks(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        (recipient, summon): (UnitId, Option<SummonId>),
        key: ModifierId,
        amount: u32,
        from_any_source: bool,
    ) -> Result<(), String> {
        let gains = self
            .effect_modifiers(recipient, summon)
            .add_existing_stacks(key, (!from_any_source).then_some(actor), amount);
        if summon.is_some() || gains.as_slice().is_empty() {
            return Ok(());
        }
        let mut batch = StatusBatch::default();
        if self.modifier_index[key]
            .definition
            .is_some_and(ModifierDefinition::tracks_hp)
        {
            batch.hp.push(recipient);
        }
        self.update_shared_links(recipient, key, gains.as_slice(), &mut batch.hp);
        batch.commit(self)?;
        self.publish_stack_gains(action, actor, recipient, key, gains.as_slice())
    }

    fn sync_modifier_clock(&mut self, original: ModifierRef, key: ModifierId) {
        let address = original.id();
        if address.summon.is_none() {
            self.sync_changed_lifetimes(address.holder, Some(key));
        }
    }

    /// 施加与周期回调可能已撤销或换掉原件。只有原安装仍在时才扣一次寿命。
    pub(in crate::engine) fn step_modifier_clock(
        &mut self,
        original: ModifierRef,
    ) -> Result<(), String> {
        let Some(instance) = original.get_mut(self) else {
            return Ok(());
        };
        let key = instance.state.id;
        let source = instance.state.source;
        if instance.step_lifetime() {
            self.expire_modifier(original, source)
        } else {
            self.sync_modifier_clock(original, key);
            Ok(())
        }
    }

    pub(in crate::engine) fn extend_buffs(&mut self, holder: UnitId) {
        self.extend_buff_clocks(holder, None);
    }

    /// 原生奖励延长全部适用增益。变身只补偿本回合将扣除的那一次，均不发布施加事件。
    pub(in crate::engine) fn extend_buff_clocks(
        &mut self,
        holder: UnitId,
        tick: Option<BattleEvent>,
    ) {
        for m in &mut self.units[holder].modifiers.book.instances {
            if self.modifier_index.inheritable_buff(m)
                && tick.is_none_or(|event| m.ticks_on(event, Some(holder), true))
            {
                m.extend_lifetime();
            }
        }
        self.sync_changed_lifetimes(holder, None);
    }

    /// 技能持续伤害和击破状态都由原持有者计时，按实际元素匹配并检查溢出。
    pub(in crate::engine) fn extend_dots(
        &mut self,
        holder: UnitId,
        element: Element,
        turns: u32,
    ) -> Result<(), String> {
        for m in &mut self.units[holder].modifiers.book.instances {
            if m.dot_element() == Some(element) {
                if let Some(left) = &mut m.state.remaining_ticks {
                    *left = left.checked_add(turns).ok_or("DOT lifetime overflow")?;
                }
            }
        }
        Ok(())
    }

    /// 先记录好活自然到期量，再推进监听和状态。任何一类时钟写入均在首个回调前提交。
    pub(in crate::engine) fn commit_event_clocks(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
    ) -> Result<Expirations, String> {
        let entry = self.listeners.by_event[event as usize];
        let unit = subject.and_then(Source::unit);
        let turn = unit.filter(|&i| {
            entry.ticks_turn
                && (event == BattleEvent::TurnEnd
                    || self.acting_unit() == Some(i)
                        && self.rules().turn_ticks_on_actor.contains(&self.rule_id(i)))
        });
        let notices = turn.map_or_else(crate::entries::Entries::default, |actor| {
            self.advance_turn_clocks(actor)
        });
        self.advance_listener_clocks(event, subject);
        if !entry.ticks_modifiers && turn.is_none() {
            return Ok(Expirations::default());
        }
        let extra = turn.is_some() && event == Action::END;
        let mut batch = StatusBatch::default();
        let mut groups = Vec::new();
        #[cfg(feature = "diagnostics")]
        let mut expired = Vec::new();
        let report = self.listeners.observes(ModifierMoment::Removed.event());
        let actor = subject.and_then(Source::unit);
        let linked = self.has_status_links();
        let extra_ticks = if extra { OWNER_TICKS.as_slice() } else { &[] };
        for index in 0..self.public_order.len() {
            let owner = self.public_order[index];
            let unit = &mut self.units[owner];
            let own = actor == Some(owner);
            if unit.absent && !(event == BattleEvent::TurnEnd && own) {
                continue;
            }
            let mut group = Removals::new(owner);
            let record = |m: &ModifierInstance<'_>| {
                group.record(m, report);
                #[cfg(feature = "diagnostics")]
                if self.trace {
                    expired.push((Source::Unit(owner), m.state.id));
                }
            };
            // 一个实例只声明一个寿命事件。实际时点和补扣合并匹配，按状态簿原顺序记录。
            let (count, tracks_hp) =
                unit.modifiers
                    .book
                    .tick(event, actor, own, extra_ticks, record);
            if count > 0 {
                if !group.is_empty() {
                    groups.push(group);
                }
                if tracks_hp {
                    batch.hp.push(owner);
                }
            }
        }
        if linked {
            for tick in std::iter::once(event).chain(extra_ticks.iter().copied()) {
                self.sync_status_clocks(tick, &mut batch.hp);
            }
        }
        // 传统召唤轴持有独立状态，使用真实轴主体，不借用主人的补扣或单位移除通知。
        for summon in &mut self.summons {
            let axis = summon.axis;
            if self.axes[axis].active(&self.units) {
                summon.modifiers.book.tick(
                    event,
                    actor,
                    subject == Some(Source::Axis(axis)),
                    &[],
                    |_m| {
                        #[cfg(feature = "diagnostics")]
                        if self.trace {
                            expired.push((TraceAxis(axis), _m.state.id));
                        }
                    },
                );
            }
        }
        Ok(Expirations {
            turn: notices,
            removals: batch.finish_group(self, groups)?,
            #[cfg(feature = "diagnostics")]
            expired,
        })
    }
}
