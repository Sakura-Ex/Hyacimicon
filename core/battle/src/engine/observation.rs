//! 决策时投影可见的资源、行动条和单位快照。排期与合法性仍由行动轴和操作模块决定。
use super::*;
use std::sync::Arc;

/// 独占上一次的决策时回收容器。另一个分支仍在观察时从空缓冲开始。
#[derive(Clone, Default)]
pub(super) struct DecisionBuffers {
    pub(super) legal: Vec<Operation>,
    previous: Option<Arc<Decision>>,
}

impl DecisionBuffers {
    pub(super) fn reclaim(&mut self, decision: &mut Arc<Decision>) {
        if let Some(d) = Arc::get_mut(decision) {
            self.legal = std::mem::take(&mut d.legal);
            self.previous = Some(decision.clone());
        }
    }

    pub(super) fn into_units(self) -> Vec<UnitResult> {
        self.previous
            .and_then(Arc::into_inner)
            .map_or_else(Vec::new, |d| d.observation.units)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 在调用方需要完整面板时生成观测。复用前一个决策的存储和各列表容量。
    pub(super) fn decision(
        &self,
        point: DecisionPoint,
        id: u64,
        buffers: DecisionBuffers,
    ) -> Result<Arc<Decision>, String> {
        let DecisionBuffers { legal, previous } = buffers;
        if let Some(mut previous) = previous {
            if let Some(d) = Arc::get_mut(&mut previous) {
                d.id = id;
                d.point = point;
                d.legal = legal;
                d.observation = self.observation(Some(&mut d.observation))?;
                return Ok(previous);
            }
        }
        Ok(Arc::new(Decision {
            id,
            point,
            observation: self.observation(None)?,
            legal,
        }))
    }

    /// 只有独占的上一帧可以交还存储，内容按当前状态重建。
    pub(super) fn observation(
        &self,
        mut previous: Option<&mut Observation>,
    ) -> Result<Observation, String> {
        let (axis, units) = previous
            .as_mut()
            .map(|o| (std::mem::take(&mut o.axis), std::mem::take(&mut o.units)))
            .unwrap_or_default();
        let cycle_remaining_av = self.cycle_av();
        Ok(Observation {
            segment_index: self.segment.map(|s| s.index),
            now: self.timeline.now,
            cycle: self.timeline.cycle + 1,
            cycle_remaining_av,
            enemy_timeline_suspension: self.enemy_timeline_suspension,
            cycle_suspension: self.cycle_suspension,
            remaining_av: self.timeline.remaining_total(cycle_remaining_av),
            ally_skill_points: self.skill_points()[0],
            enemy_skill_points: self.skill_points()[1],
            axis: self.visible_axes(axis),
            units: self.unit_snapshots(units)?,
            #[cfg(feature = "diagnostics")]
            unit_details: if self.interval_trace {
                self.unit_details(
                    previous
                        .map(|o| std::mem::take(&mut o.unit_details))
                        .unwrap_or_default(),
                )
            } else {
                Vec::new()
            },
        })
    }

    fn visible_axes(&self, mut axis: Vec<AxisPosition>) -> Vec<AxisPosition> {
        // 沿用已分配的轴和名称容量。常见的一两条召唤轴直接保留字符串。
        let clock = &self.axes[COUNTDOWN];
        let visible_clock =
            matches!(clock.kind(), AxisKind::Independent(_)).then_some((COUNTDOWN, clock));
        let mut old = axis.drain(..).filter_map(|position| match position.id {
            EventId::Axis(name) => Some(name),
            _ => None,
        });
        let inline = [old.next(), old.next()];
        let extra: Vec<_> = old.collect();
        let mut names = inline.into_iter().flatten().chain(extra);
        axis.reserve(self.field.axes().len() - 1 + usize::from(visible_clock.is_some()));
        let unit_first = self.rules().unit_before_cycle;
        let ordered = visible_clock
            .filter(|_| !unit_first)
            .into_iter()
            .chain(self.axes_in_tie_order())
            .chain(visible_clock.filter(|_| unit_first));
        for (index, u) in ordered {
            let visibility = u
                .visibility()
                .unwrap_or_else(|| self.axis_visibility(u.id()));
            if visibility == AxisVisibility::Hidden {
                continue;
            }
            let waiting_av = self.axis_wait(index);
            let display_av = match waiting_av {
                Some(wait) => wait,
                None if matches!(u.kind(), AxisKind::Normal(_))
                    && u.owner_present(&self.units)
                    && (visibility == AxisVisibility::Persistent || u.speed == 0.) =>
                {
                    u.travel_av().unwrap_or(999.)
                }
                None => continue,
            };
            let (speed, remaining_distance) = if let AxisKind::Timer { slot, .. } = u.kind() {
                let timer = &self.timers[slot];
                (timer.speed, timer.speed * u.remaining())
            } else {
                (u.speed, u.remaining())
            };
            let id = if let EventId::Axis(name) = u.id() {
                let mut storage = names.next().unwrap_or_default();
                storage.clone_from(name);
                EventId::Axis(storage)
            } else {
                self.public_ids.axis(u.id())
            };
            axis.push(AxisPosition {
                id,
                event: self.visible_event(index),
                summon_owner: match u.kind() {
                    AxisKind::Summon { owner, .. } => Some(self.public_ids.unit(owner)),
                    _ => None,
                },
                remaining_distance,
                speed,
                waiting_av,
                display_av,
            });
        }
        self.project_countdowns(&mut axis);
        // 稳定排序保留同一时刻可行动对象的原始顺序。
        axis.sort_by(|a, b| a.display_av.total_cmp(&b.display_av));
        axis
    }

    // 入场列表按实例追加。同一实例可转阶段或换表，逐项覆盖动作并截去多余条目。
    #[cfg(feature = "diagnostics")]
    fn unit_details(&self, mut details: Vec<UnitDetails>) -> Vec<UnitDetails> {
        details.reserve(self.public_order.len() - details.len());
        for (slot, &id) in self.public_order.iter().enumerate() {
            let unit = &self.units[id];
            let mut actions = details
                .get_mut(slot)
                .map(|old| std::mem::take(&mut old.actions))
                .unwrap_or_default();
            let mut current = unit.spec.actions.iter();
            actions.truncate(current.len());
            for (old, action) in actions.iter_mut().zip(&mut current) {
                old.id.clone_from(&action.id);
                old.kind = action.kind;
                old.energy_cost = unit.energy_cost(action);
            }
            actions.extend(current.map(|action| ActionInfo {
                id: action.id.clone(),
                kind: action.kind,
                energy_cost: unit.energy_cost(action),
            }));
            let detail = UnitDetails {
                position: unit.position,
                max_energy: unit.spec.max_energy,
                max_toughness: unit.max_toughness,
                actions,
            };
            if slot == details.len() {
                details.push(detail)
            } else {
                details[slot] = detail
            }
        }
        details
    }
}
