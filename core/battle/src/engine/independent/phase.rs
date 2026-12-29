//! 独立阶段持有唯一进度。单位状态用来展示进度和提供阶段属性。
use super::*;
use crate::engine::operations::Targets;
use crate::expression::Expression;
use crate::model::SharedPhase;

#[derive(Clone)]
pub(super) struct Phase {
    name: String,
    progress: ModifierId,
    active_mark: ModifierId,
    axis: Option<usize>,
    count: u32,
    threshold: u32,
    active: bool,
    /// 仅在开关状态变化时递增，区分回调中的往返切换与同状态刷新。
    revision: u64,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn spawn_phases(&mut self) -> Result<(), String> {
        let m = self.rules();
        for name in m.phase_members.values().flatten() {
            if !m.shared_phases.contains_key(name) {
                return Err(format!("unknown shared phase {name}"));
            }
        }
        for (i, (name, r)) in m.shared_phases.iter().enumerate() {
            if name.is_empty()
                || r.threshold == 0
                || r.gain.is_global()
                || r.exit.is_some_and(BattleEvent::is_global)
                || r.progress == r.active
                || r.speed.is_some_and(|s| !s.is_finite() || s <= 0.)
                || self.axes.iter().any(|a| a.named(name))
            {
                return Err(format!("invalid shared phase {name}"));
            }
            let progress = self.modifier_index.required(&r.progress)?;
            let active_mark = self.modifier_index.required(&r.active)?;
            for key in [progress, active_mark] {
                let entry = self.modifier_index[key];
                let definition = entry
                    .definition
                    .ok_or_else(|| format!("missing phase modifier definition {}", entry.name))?;
                if key == progress && (definition.max_stacks < r.threshold || r.threshold > 10_000)
                {
                    return Err(format!(
                        "shared phase {name} progress {} cannot represent threshold {}",
                        entry.name, r.threshold
                    ));
                }
            }
            let axis = r.speed.map(|s| {
                let (_, a) =
                    self.register_independent(name, s, IndependentAction::SharedPhase(i, r.enemy));
                self.axes[a].dormant = true;
                a
            });
            self.independents.phases.push(Phase {
                name: name.clone(),
                axis,
                progress,
                active_mark,
                count: 0,
                threshold: r.threshold,
                active: false,
                revision: 0,
            });
        }
        Ok(())
    }

    fn members(&self, i: usize, rule: &SharedPhase) -> impl Iterator<Item = UnitId> + '_ {
        let name = &self.independents.phases[i].name;
        let members = &self.rules().phase_members;
        self.field
            .side(!rule.enemy)
            .iter()
            .copied()
            .filter(move |&u| {
                let unit = &self.units[u];
                unit.alive()
                    && members
                        .get(&unit.spec.rule_id)
                        .is_some_and(|v| v.contains(name))
            })
    }

    fn has_active_member(&self, i: usize, mut members: impl Iterator<Item = UnitId>) -> bool {
        let mark = self.independents.phases[i].active_mark;
        members.any(|u| self.units[u].modifiers.contains(mark))
    }

    /// 阶段保存的是总进度。累加型状态只补足差额，复活后残留的旧进度按当前阶段重置。
    fn phase_mark(&mut self, i: usize, u: UnitId, key: ModifierId, n: u32) -> Result<(), String> {
        use crate::modifiers::StackMode;
        // 先前成员的状态回调可能已让后续成员退场。
        if !self.units[u].alive() {
            return Ok(());
        }
        let entry = self.modifier_index[key];
        let mode = entry
            .definition
            .ok_or("missing phase modifier definition")?
            .stack_mode;
        let source = (!mode.global()).then_some(u);
        let old = self.units[u]
            .modifiers
            .instances_from(source)
            .find(|m| m.state.id == key && m.link.is_none())
            .map_or(0, |m| m.state.stacks);
        if old == n {
            return Ok(());
        }
        let count = if old > n
            || (old > 0 && matches!(mode, StackMode::ExtendBySource | StackMode::Independent))
        {
            let revision = self.independents.phases[i].revision;
            self.effect_step(true, |state| {
                state.remove_modifier_from_targets(u, key, source, None, Targets::One(Some(u)))
            })?;
            // 独立叠层等模式先移除再写入。移除回调可能切换阶段或清空进度。
            let phase = &self.independents.phases[i];
            if phase.revision != revision || (key == phase.progress && phase.count != n) {
                return Ok(());
            }
            n
        } else if mode.accumulates() {
            n - old
        } else {
            n
        };
        if count == 0 {
            return Ok(());
        }
        let stacks = Expression::Constant {
            value: f64::from(count),
        };
        let summon = self.current_summon.take();
        let result = self.effect_step(true, |state| {
            state.add_modifier(u, entry.name.into(), key, &stacks, Target::SelfUnit)
        });
        self.current_summon = summon;
        result
    }

    pub(in crate::engine) fn phase_event(
        &mut self,
        event: BattleEvent,
        subject: Option<UnitId>,
    ) -> Result<(), String> {
        let Some(u) = subject else { return Ok(()) };
        for i in 0..self.independents.phases.len() {
            let phase = &self.independents.phases[i];
            let rule = &self.rules().shared_phases[&phase.name];
            if self.units[u].ally == rule.enemy {
                continue;
            }
            let members: Vec<_> = self.members(i, rule).collect();
            if members.is_empty() {
                self.pending.cancel_phase(i);
                self.set_phase(i, false);
                self.independents.phases[i].threshold = rule.threshold;
                continue;
            }
            let revision = phase.revision;
            let is_current = |state: &Self| state.independents.phases[i].revision == revision;
            let (active, progress) = (phase.active, phase.progress);
            if matches!(event, BattleEvent::EnemyEntered | BattleEvent::Revive) {
                // 部位随主体恢复在场状态。整组同步后再通知，复活事件本身仍只结算一次。
                self.sync_phase_members(i, &members, Some((u, event)))?;
                if !is_current(self) {
                    continue;
                }
            }
            let phase = &self.independents.phases[i];
            if active {
                if Some(event) == rule.exit
                    && members.contains(&u)
                    && self.sync_active_mark(i, u, false)?
                    && is_current(self)
                {
                    self.notify_member(i, u, false)?;
                }
                if is_current(self) && !self.has_active_member(i, members.into_iter()) {
                    self.pending.queue_phase(i, rule.priority)?;
                }
            } else if event == rule.gain {
                // 换波会撤销已经排队的切换。保留进度，新波次再次触发时可重新申请。
                if phase.count < phase.threshold {
                    let count = phase.count + 1;
                    self.independents.phases[i].count = count;
                    for m in members {
                        self.phase_mark(i, m, progress, count)?;
                        // 回调重设阶段或推进进度后，后续成员由新一轮同步负责。
                        if !is_current(self) || self.independents.phases[i].count != count {
                            break;
                        }
                    }
                }
                // 写入进度触发的 BuffApplied 回调可能改变门槛或切换阶段。
                let phase = &self.independents.phases[i];
                if !phase.active && phase.count >= phase.threshold {
                    self.pending.queue_phase(i, rule.priority)?
                }
            }
        }
        Ok(())
    }

    fn set_phase(&mut self, i: usize, active: bool) {
        let phase = &mut self.independents.phases[i];
        phase.count = 0;
        if phase.active != active {
            phase.active = active;
            phase.revision += 1;
        }
        if let Some(a) = phase.axis {
            self.axes[a].dormant = !active;
            self.axes[a].remaining = DISTANCE;
        }
    }

    /// 成员入场时先同步开关再补进度。整组切换时先清旧进度，再同步开关。
    fn sync_phase_members(
        &mut self,
        i: usize,
        members: &[UnitId],
        entry: Option<(UnitId, BattleEvent)>,
    ) -> Result<(), String> {
        let phase = &self.independents.phases[i];
        let (active, progress, revision) = (phase.active, phase.progress, phase.revision);
        let is_current = |state: &Self| state.independents.phases[i].revision == revision;
        // 先让全组状态一致，响应入口才可以观察队友。
        let gaining =
            entry.is_some_and(|(_, event)| event == self.rules().shared_phases[&phase.name].gain);
        let mut changed = Vec::new();
        for &member in members {
            if let Some((subject, event)) = entry {
                let revived_part =
                    event == BattleEvent::Revive && self.units[member].hp_owner == Some(subject);
                if member != subject && !revived_part {
                    continue;
                }
            } else if self.independents.phases[i].count == 0 {
                // 移除回调可能已为全组写入下一轮进度。仍需移除其余生效标记并通知退出。
                self.phase_mark(i, member, progress, 0)?;
                if !is_current(self) {
                    return Ok(());
                }
            }
            if self.sync_active_mark(i, member, active)? {
                changed.push(member);
            }
            if !is_current(self) {
                return Ok(());
            }
            // 移除回调可能已累计进度。入场事件本身还会加层时，交给下方统一写入。
            let phase = &self.independents.phases[i];
            if entry.is_some() && (active || !gaining || phase.count >= phase.threshold) {
                self.phase_mark(i, member, progress, phase.count)?;
                if !is_current(self) {
                    return Ok(());
                }
            }
        }
        for member in changed {
            self.notify_member(i, member, active)?;
            if !is_current(self) {
                break;
            }
        }
        Ok(())
    }

    fn sync_active_mark(&mut self, i: usize, u: UnitId, active: bool) -> Result<bool, String> {
        let mark = self.independents.phases[i].active_mark;
        let before = self.units[u].modifiers.contains(mark);
        self.phase_mark(i, u, mark, u32::from(active))?;
        Ok(before != active && self.units[u].modifiers.contains(mark) == active)
    }
    fn notify_member(&mut self, i: usize, u: UnitId, active: bool) -> Result<(), String> {
        let phase = &self.independents.phases[i];
        let unit = &self.units[u];
        if !unit.alive() || unit.modifiers.contains(phase.active_mark) != active {
            return Ok(());
        }
        let phases = &self.rules().shared_phases;
        let (key, _) = phases
            .get_key_value(&phase.name)
            .ok_or("missing shared phase")?;
        let event = if active {
            BattleEvent::SharedPhaseEntered
        } else {
            BattleEvent::SharedPhaseExited
        };
        self.dispatch(event, Some(u), Some(key.into()))
    }
    fn phase_index(&self, key: &str) -> Result<usize, String> {
        self.independents
            .phases
            .iter()
            .position(|p| p.name == key)
            .ok_or_else(|| format!("unknown shared phase {key}"))
    }
    pub(in crate::engine) fn set_phase_threshold(
        &mut self,
        key: &str,
        threshold: u32,
    ) -> Result<(), String> {
        let i = self.phase_index(key)?;
        let phase = &mut self.independents.phases[i];
        if !(1..=10_000).contains(&threshold)
            || self.modifier_index[phase.progress]
                .definition
                .is_none_or(|d| d.max_stacks < threshold)
        {
            return Err(format!(
                "invalid threshold {threshold} for shared phase {key}"
            ));
        }
        phase.threshold = threshold;
        // 生效期只改变下一轮门槛，保留已有的倒计时与待执行退出。
        if !phase.active {
            if phase.count >= threshold {
                self.pending
                    .queue_phase(i, self.rules().shared_phases[key].priority)?;
            } else {
                self.pending.cancel_phase(i);
            }
        }
        Ok(())
    }
    pub(in crate::engine) fn set_shared_phase(
        &mut self,
        key: &str,
        active: bool,
    ) -> Result<(), String> {
        let i = self.phase_index(key)?;
        self.pending.cancel_phase(i);
        self.apply_phase(i, active)
    }
    /// 换波撤销排队的切换。若最后一名成员已经退出，同步阶段开关并停表，
    /// 保留已派发的退出通知，让新波次第一次计数生效。
    pub(in crate::engine) fn discard_phase_request(&mut self, i: usize) {
        let phase = &self.independents.phases[i];
        if !phase.active {
            return;
        }
        let members = self.members(i, &self.rules().shared_phases[&phase.name]);
        if !self.has_active_member(i, members) {
            self.set_phase(i, false);
        }
    }

    pub(in crate::engine) fn switch_phase(&mut self, i: usize) -> Result<(), String> {
        self.apply_phase(i, !self.independents.phases[i].active)
    }
    fn apply_phase(&mut self, i: usize, active: bool) -> Result<(), String> {
        let rule = &self.rules().shared_phases[&self.independents.phases[i].name];
        let members: Vec<_> = self.members(i, rule).collect();
        self.set_phase(i, active && !members.is_empty());
        self.sync_phase_members(i, &members, None)
    }

    pub(super) fn expire_phase(&mut self, i: usize, axis: usize) -> Result<(), String> {
        self.axes[axis].dormant = true;
        let r = &self.rules().shared_phases[&self.independents.phases[i].name];
        self.pending.queue_phase(i, r.priority)
    }
}
