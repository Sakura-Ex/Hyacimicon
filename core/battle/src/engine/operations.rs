//! 合法操作、策略选择与动作入口的资源结算。
use super::*;

impl State<'_> {
    /// 从当前资源中扣除该动作费用，调用前已确认可支付。
    pub(super) fn pay(&mut self, actor: usize, action: &Action) {
        let side = self.side(actor);
        self.sp[side] -= action.sp_cost;
        self.units[actor].energy -= action.energy_cost;
        trace!(
            self,
            "energy_cost",
            actor,
            Some(actor),
            Some(&action.id),
            Some(action.energy_cost),
            None,
        );
    }

    /// Queue an insertion, deduplicating ultimates and like-for-like counters.
    pub(super) fn enqueue(&mut self, request: Pending) -> Result<(), String> {
        if request.summon.is_some() && request.kind != RequestKind::FollowUp {
            return Err("traditional summons cannot request selectable turns".into());
        }
        if (request.kind == RequestKind::Ultimate || request.is_counter)
            && self.pending.iter().any(|pending| {
                pending.actor == request.actor
                    && pending.kind == request.kind
                    && pending.is_counter == request.is_counter
                    && (!request.is_counter || pending.action == request.action)
            })
        {
            return Ok(());
        }
        if self.pending.len() + self.death_rattles.len() >= 10000 {
            return Err("pending action limit exceeded".into());
        }
        trace!(
            self,
            "request_queued",
            self.trace_actor(request.actor, request.summon),
            None,
            None,
            Some(self.units[request.actor].energy),
            None,
        );
        self.pending.push_back(request);
        Ok(())
    }

    /// Resolve a unique resource-free follow-up.
    pub(super) fn death_rattle_action_index(
        actions: &[Action],
        requested_action: &str,
    ) -> Result<usize, String> {
        let mut matches = actions
            .iter()
            .enumerate()
            .filter(|(_, action)| action.id == requested_action);
        let (action, skill) = matches
            .next()
            .ok_or_else(|| format!("unknown death rattle follow-up {requested_action:?}"))?;
        if matches.next().is_some() {
            return Err(format!(
                "ambiguous death rattle action {requested_action:?}"
            ));
        }
        if skill.kind != ActionKind::FollowUp
            || skill.sp_cost != 0
            || skill.sp_gain != 0
            || skill.energy_cost != 0.0
            || skill.energy_gain != 0.0
        {
            return Err(format!(
                "death rattle action {requested_action:?} must be a resource-free follow-up"
            ));
        }
        Ok(action)
    }

    /// Register a resource-free reaction for a permanently defeated unit.
    pub(super) fn enqueue_death_rattle(
        &mut self,
        owner: usize,
        source: usize,
        requested_action: &str,
    ) -> Result<(), String> {
        let action =
            Self::death_rattle_action_index(self.units[owner].spec.actions, requested_action)?;
        if !self.is_primary_enemy(owner, source) {
            trace!(
                self,
                "death_rattle_target_invalid",
                owner,
                Some(source),
                Some(requested_action),
                None,
                None
            );
            return Ok(());
        }
        if self
            .death_rattles
            .iter()
            .any(|pending| pending.owner == owner && pending.action == action)
        {
            return Ok(());
        }
        if self.pending.len() + self.death_rattles.len() >= 10000 {
            return Err("pending action limit exceeded".into());
        }
        trace!(
            self,
            "death_rattle_queued",
            owner,
            Some(source),
            Some(requested_action),
            None,
            None
        );
        self.death_rattles.push_back(PendingDeathRattle {
            owner,
            action,
            source,
        });
        Ok(())
    }

    /// 只生成当前合法操作；决策快照与倒计时收尾共用同一规则。
    pub(super) fn legal_operations(
        &self,
        point: DecisionPoint,
        actor: Option<usize>,
    ) -> Vec<Operation> {
        let mut legal = Vec::new();
        for (i, u) in self.units.iter().enumerate() {
            if !u.alive() || actor.is_some_and(|a| a != i) {
                continue;
            }
            if point == DecisionPoint::Insert
                && self
                    .pending
                    .iter()
                    .any(|p| p.actor == i && p.kind == RequestKind::Ultimate)
            {
                continue;
            }
            for (j, a) in u.spec.actions.iter().enumerate() {
                let correct = if point == DecisionPoint::Insert {
                    a.kind == ActionKind::Ultimate
                } else {
                    matches!(a.kind, ActionKind::Basic | ActionKind::Skill)
                };
                if correct && self.affordable(i, a) {
                    legal.push(Operation {
                        actor: i,
                        action: j,
                    });
                }
            }
        }
        if point == DecisionPoint::Insert {
            let rules = &self.input.mechanics;
            legal.sort_by(|a, b| {
                let priority = |op: &Operation| {
                    *rules
                        .ultimate_priority
                        .get(self.units[op.actor].spec.id)
                        .unwrap_or(&0)
                };
                let order = priority(a).cmp(&priority(b));
                (if rules.larger_priority_first {
                    order.reverse()
                } else {
                    order
                })
                .then(a.actor.cmp(&b.actor))
                .then(a.action.cmp(&b.action))
            });
        }
        for operation in &mut legal {
            operation.actor = self.observed_actor_index(operation.actor);
        }
        legal
    }

    /// 生成决策数据；该步骤只读当前状态，选招由调用方单独完成。
    pub(super) fn decision(&self, point: DecisionPoint, actor: Option<usize>, id: u64) -> Decision {
        let legal = self.legal_operations(point, actor);
        let mut axis: Vec<_> = self
            .active_axes()
            .map(|(_, u)| AxisPosition {
                id: u.id.to_owned(),
                summon_owner: u.summon().map(|_| self.units[u.owner].spec.id.to_owned()),
                remaining_distance: u.remaining,
                speed: u.speed,
                waiting_av: u.remaining / u.speed,
            })
            .collect();
        axis.sort_by(|a, b| a.waiting_av.total_cmp(&b.waiting_av));
        let observation = Observation {
            now: self.timeline.now,
            cycle: self.timeline.cycle + 1,
            cycle_remaining_av: self.timeline.remaining,
            remaining_av: self.timeline.remaining_total(),
            ally_skill_points: self.sp[0],
            enemy_skill_points: self.sp[1],
            axis,
            units: self.unit_snapshots(),
        };
        Decision {
            id,
            point,
            observation,
            legal,
        }
    }

    /// 执行一个完整动作，依次处理绑定、付费、效果、收益与结束事件。
    pub(super) fn act(
        &mut self,
        actor: usize,
        action_index: usize,
        prepaid: bool,
        primary_enemy: Option<usize>,
    ) -> Result<(), String> {
        self.execute_action(
            actor,
            &self.units[actor].spec.actions[action_index],
            None,
            prepaid,
            primary_enemy,
        )
    }
    pub(super) fn act_summon(&mut self, i: usize) -> Result<(), String> {
        let s = &self.summons[i];
        self.execute_action(self.axes[s.axis].owner, s.action, Some(i), false, None)
    }
    fn execute_action(
        &mut self,
        actor: usize,
        action: &Action,
        summon: Option<usize>,
        prepaid: bool,
        primary_enemy: Option<usize>,
    ) -> Result<(), String> {
        let starskiff = self.starskiff_actor() == Some(actor);
        // 普通选招已通过当前合法列表；排队请求在实际入口重新检查资源。
        // Bind once even when a nested conditional/loop is the first target use.
        self.bound_target = match primary_enemy {
            Some(target) => Some(target),
            None if starskiff => None,
            None => self
                .targets(actor, &action.id, Target::EnemyLowestHp)?
                .first()
                .copied(),
        };
        // The event uses the follow-up queue without becoming a character follow-up.
        self.current_action_kind =
            (!self.is_opening_event(actor) && !starskiff).then_some(action.kind);
        self.attack_owner = Some(actor);
        self.attack_targets.clear();
        if let Some(segment) = &mut self.attack_segment_targets {
            segment.clear();
        }
        let side = self.side(actor);
        if !prepaid {
            self.pay(actor, action);
        }
        self.actions += 1;
        self.dispatch(BattleEvent::ActionStart, Some(actor), Some(&action.id))?;
        self.dispatch(BattleEvent::BeforeSkillUse, Some(actor), Some(&action.id))?;
        trace!(
            self,
            "action",
            self.trace_actor(actor, summon),
            primary_enemy,
            Some(&action.id),
            None,
            None
        );
        if starskiff {
            self.starskiff_effects(actor, action)?;
        } else {
            self.summon_axis = summon;
            self.apply_effects(actor, &action.id, &action.effects)?;
            self.summon_axis = None;
        }
        if self.units[actor].alive() {
            self.sp[side] = self.sp[side]
                .saturating_add(action.sp_gain)
                .min(self.sp_max(side));
            self.units[actor].energy = (self.units[actor].energy + action.energy_gain)
                .min(self.units[actor].spec.max_energy);
        }
        self.dispatch(BattleEvent::ActionEnd, Some(actor), Some(&action.id))?;
        trace!(
            self,
            "action_end",
            self.trace_actor(actor, summon),
            None,
            Some(&action.id),
            None,
            None
        );
        self.bound_target = None;
        self.current_action_kind = None;
        self.attack_owner = None;
        self.attack_targets.clear();
        if let Some(segment) = &mut self.attack_segment_targets {
            segment.clear();
        }
        Ok(())
    }
}
