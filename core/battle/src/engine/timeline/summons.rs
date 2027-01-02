//! 传统召唤物的登记轴在战斗内稳定。监听和施放保留来源，排期操作还须持有当前部署。
use super::axis::{AxisRef, Deployment};
use super::NaturalTurn;
use crate::engine::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Deployed(Deployment),
    Template,
}

/// 续动、受控出手和自行申请的追击绑定部署。即时副本只借用模板动作。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct SummonRequest {
    id: SummonId,
    binding: Binding,
}

impl SummonRequest {
    pub(in crate::engine) fn id(self) -> SummonId {
        self.id
    }

    pub(in crate::engine) fn bound_to(self, deployment: Deployment) -> bool {
        self.binding == Binding::Deployed(deployment)
    }

    pub(in crate::engine) fn inserted(self) -> SummonCast {
        SummonCast {
            request: self,
            natural: None,
        }
    }

    /// 变身只转移控制权。重新部署、永久退场和失去当前主人会使旧命令失效。
    pub(in crate::engine) fn owner<F>(self, state: &State<'_, F>) -> Option<UnitId> {
        let axis = &state.axes[state.summons[self.id.0].axis];
        match self.binding {
            Binding::Template => Some(axis.unit()),
            Binding::Deployed(deployment) => {
                (deployment.is_current(state) && axis.active(&state.units)).then(|| axis.unit())
            }
        }
    }
}

/// 在登记窗口、施放和延后到命中末尾的回调之间传递。只有自然行动可以消费原轴。
#[derive(Clone, Copy)]
pub(in crate::engine) struct SummonCast {
    request: SummonRequest,
    natural: Option<AxisRef>,
}

impl SummonCast {
    pub(in crate::engine) fn id(self) -> SummonId {
        self.request.id
    }
    pub(in crate::engine) fn request(self) -> SummonRequest {
        self.request
    }

    fn stale_turn<F>(self, state: &State<'_, F>) -> bool {
        self.natural
            .is_some_and(|schedule| !state.holds_turn(schedule))
    }

    pub(in crate::engine) fn axis<F>(self, state: &State<'_, F>) -> Option<usize> {
        let Binding::Deployed(deployment) = self.request.binding else {
            return None;
        };
        (!self.stale_turn(state) && deployment.is_current(state)).then_some(deployment.slot())
    }

    pub(in crate::engine) fn owner<F>(self, state: &State<'_, F>) -> Option<UnitId> {
        if self.stale_turn(state) {
            return None;
        }
        self.request.owner(state)
    }
}

impl NaturalTurn {
    pub(in crate::engine) fn summon_cast(self) -> Option<SummonCast> {
        Some(SummonCast {
            request: SummonRequest {
                id: self.summon()?,
                binding: Binding::Deployed(self.schedule().id()),
            },
            natural: Some(self.schedule()),
        })
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    fn deployed_summon(&self, id: SummonId) -> SummonRequest {
        let slot = self.summons[id.0].axis;
        SummonRequest {
            id,
            binding: Binding::Deployed(self.axes[slot].deployment(slot)),
        }
    }

    /// 监听器在进入回调时绑定一次。回调中重召不会改变前一层的执行来源。
    pub(in crate::engine) fn summon_listener(&self, id: SummonId) -> SummonCast {
        let request = self.deployed_summon(id);
        let natural = self
            .turns
            .natural_turn()
            .map(NaturalTurn::schedule)
            .filter(|schedule| request.bound_to(schedule.id()));
        SummonCast { request, natural }
    }

    pub(in crate::engine) fn resolve_summon(
        &self,
        cast: SummonCast,
    ) -> Option<(UnitId, &'a Action)> {
        Some((cast.owner(self)?, self.summons[cast.id().0].action))
    }

    /// 开放登记和正式出手都按当前部署的主人检查控制限制。
    pub(in crate::engine) fn eligible_summon(
        &self,
        cast: SummonCast,
    ) -> Result<Option<(UnitId, &'a Action)>, String> {
        let Some((owner, action)) = self.resolve_summon(cast) else {
            return Ok(None);
        };
        if self.units[owner]
            .modifiers
            .delta(Property::SummonRequiresUncontrolledOwner)?
            > 0.
            && !self.can_rescue(owner)
        {
            return Ok(None);
        }
        Ok(Some((owner, action)))
    }

    pub(in crate::engine) fn dismiss_acting_summon(&mut self) -> Result<(), String> {
        let cast = self.current_summon.ok_or("dismiss requires a summon")?;
        if cast.natural.is_some() {
            if let Some(owner) = cast.owner(self) {
                self.dismiss_summon(cast.id().0, owner);
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn deploy_single_use_summon(
        &mut self,
        owner: UnitId,
        action: &str,
        immediate: bool,
    ) -> Result<(), String> {
        let key = self.listeners.names.lookup(action);
        let mut template = None;
        for (index, summon) in self.summons.iter().enumerate() {
            let axis = summon.axis;
            if self.axes[axis].unit() != owner
                || Some(summon.action_name) != key
                || !summon.action.is_single_use_summon()
            {
                continue;
            }
            template = Some(SummonId(index));
            if immediate {
                break;
            }
            if self.axes[axis].dormant() {
                return self.set_summon_active(index, owner, true);
            }
        }
        let summon = template.ok_or_else(|| format!("missing single-use summon {action:?}"))?;
        self.enqueue_summon(
            owner,
            SummonRequest {
                id: summon,
                binding: Binding::Template,
            },
            state::TargetPolicy::Normal,
        )
    }

    fn enqueue_summon(
        &mut self,
        owner: UnitId,
        summon: SummonRequest,
        target_policy: state::TargetPolicy,
    ) -> Result<(), String> {
        self.enqueue(Pending {
            actor: owner,
            summon: Some(summon),
            kind: RequestKind::FollowUp,
            action: Some(ActionId(0)),
            primary_target: None,
            origin: None,
            target_policy,
        })
    }

    pub(in crate::engine) fn resume_summon(&mut self, actor: UnitId) -> Result<(), String> {
        // 旧部署撤下后不能替新部署申请续动。主人的新命令仍查找唯一在场的常驻召唤物。
        if self
            .current_summon
            .is_some_and(|cast| cast.owner(self) != Some(actor))
        {
            return Ok(());
        }
        let mut active = self.summons.iter().enumerate().filter(|(_, summon)| {
            let axis = &self.axes[summon.axis];
            axis.unit() == actor
                && axis.active(&self.units)
                && !summon.action.is_single_use_summon()
        });
        if let Some((index, _)) = active.next() {
            if active.next().is_some() {
                return Err("resume requires one active permanent summon".into());
            }
            self.enqueue_summon(
                actor,
                self.deployed_summon(SummonId(index)),
                state::TargetPolicy::ResumeSummon,
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn control_summon(
        &mut self,
        actor: UnitId,
        id: &str,
        active: bool,
        immediate: bool,
    ) -> Result<(), String> {
        let missing = || format!("unknown controlled summon {id}");
        let key = self.listeners.names.lookup(id).ok_or_else(missing)?;
        let index = self
            .summons
            .iter()
            .position(|summon| {
                let axis = &self.axes[summon.axis];
                axis.unit() == actor && axis.name() == Some(key)
            })
            .ok_or_else(missing)?;
        if !self.summons[index].controlled {
            return Err(format!("summon {id} is not controllable"));
        }
        self.set_summon_active(index, actor, active)?;
        if immediate && active {
            self.enqueue_summon(
                actor,
                self.deployed_summon(SummonId(index)),
                state::TargetPolicy::Normal,
            )?;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn the_next_turn_keeps_deployment_requests_but_rejects_the_previous_natural_cast() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let mut action = scene.allies[0].actions[0].clone();
        action.id = "follow".into();
        action.kind = ActionKind::FollowUp;
        action.sp_cost = 0;
        action.sp_gain = 0;
        action.energy_cost = 0.;
        action.energy_gain = 0.;
        scene
            .mechanics
            .traditional_summons
            .push(crate::model::TraditionalSummon {
                id: "summon".into(),
                owner: UnitId(0),
                speed: 400.,
                action,
            });
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.spawn_opening_summons().unwrap();
        let next = |state: &mut State<'_, StandardDamage>| {
            let axis::Next::Act(due) = state.advance_to_next_axis().unwrap() else {
                panic!("expected the summon to act")
            };
            let Some(timeline::AxisStart::Natural(turn)) = state.begin_axis_turn(due).unwrap()
            else {
                panic!("expected a natural turn")
            };
            turn.summon_cast().unwrap()
        };

        let first = next(&mut state);
        let listener = state.summon_listener(first.id());
        let request = first.request().inserted();
        assert!(state.resolve_summon(first).is_some());
        state.finish_natural_turn().unwrap();
        let second = next(&mut state);
        assert!(state.resolve_summon(first).is_none());
        assert!(listener.axis(&state).is_none());
        assert!(state.resolve_summon(request).is_some());
        assert!(state.resolve_summon(second).is_some());
        assert_eq!(request.axis(&state), second.axis(&state));
    }
}
