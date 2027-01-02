//! 决策和队列仅保存选择意图。恢复时重新核对原动作，再绑定目标、交付一次施放。
use super::*;

/// 可跨登记窗口保存。动作槽复用时仍以原定义判断取消及通知的对象。
#[derive(Clone)]
pub(in crate::engine) struct PlannedAction<'a> {
    op: BoundOperation,
    definition: &'a Action,
    target: Option<UnitId>,
    origin: Origin,
    insert_origin: Option<std::sync::Arc<state::InsertOrigin>>,
}

#[derive(Clone, Copy)]
enum Origin {
    Turn {
        user: UnitId,
        point: DecisionPoint,
    },
    Request {
        kind: RequestKind,
        binding: QueuedTarget,
        mode: CastMode,
        watch: Option<usize>,
    },
}

impl<'a> PlannedAction<'a> {
    pub(in crate::engine) fn operation(&self) -> BoundOperation {
        self.op
    }

    pub(in crate::engine) fn definition(&self) -> &'a Action {
        self.definition
    }

    pub(in crate::engine) fn target(&self) -> Option<UnitId> {
        self.target
    }

    pub(in crate::engine) fn extra_request(&self) -> bool {
        matches!(
            self.origin,
            Origin::Request {
                kind: RequestKind::ExtraTurn,
                ..
            }
        )
    }

    pub(in crate::engine) fn turn(&self) -> Option<(UnitId, DecisionPoint)> {
        match self.origin {
            Origin::Turn { user, point } => Some((user, point)),
            Origin::Request { .. } => None,
        }
    }

    /// 复放可以丢弃失效的锁定，指定追击可以重选。普通绑定失效必须在付款前取消。
    fn checked_target<F: DamageFormula>(&self, state: &State<'_, F>) -> Result<Option<UnitId>, ()> {
        let Some(target) = self.target else {
            return Ok(None);
        };
        let BoundOperation { actor, action } = self.op;
        // 有序监听器可给未声明友方中心的追击指定队友。该授权只属于登记的指令。
        let ordered_ally = matches!(self.origin, Origin::Request { watch: Some(i), .. }
            if state.listeners.persistent[i].ordered.is_some())
            && self.definition.kind == ActionKind::FollowUp
            && state.selection(actor, action).required_enemy_mark.is_none()
            && state.units[target].ally == state.units[actor].ally;
        let window = if ordered_ally {
            state.target_window(actor, action, SelectionRole::Ally)
        } else {
            state.opening_window(actor, action)
        };
        if window.retains(target)
            && self
                .insert_origin
                .as_ref()
                .and_then(|i| i.selected)
                .is_none_or(|life| life.same_life(state))
        {
            return Ok(Some(target));
        }
        match self.origin {
            Origin::Request {
                binding: QueuedTarget::Replay | QueuedTarget::ReselectEnemy | QueuedTarget::Reselect,
                ..
            } => Ok(None),
            _ => Err(()),
        }
    }
}

/// 交付结果指出由哪个回合收尾。追击和额外战技沿用当前回合。
pub(in crate::engine) enum Delivery<'a> {
    Cast {
        start: CastStart,
        turn: Option<TurnEnd<'a>>,
    },
    Prepared,
    Cancelled,
    ReplayedAsTurn,
}

/// 现场选招与预选动作在同一出口交回回合。助战记录随回合跨过分段暂停。
pub(in crate::engine) struct TurnEnd<'a> {
    pub(in crate::engine) user: UnitId,
    pub(in crate::engine) point: DecisionPoint,
    pub(in crate::engine) assist: Option<assist::AssistCast<'a>>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn plan_turn(
        &self,
        op: BoundOperation,
        user: UnitId,
        point: DecisionPoint,
        target: Option<UnitId>,
    ) -> PlannedAction<'a> {
        PlannedAction {
            op,
            target,
            definition: self.action_table(op.actor).get(op.action),
            origin: Origin::Turn { user, point },
            insert_origin: None,
        }
    }

    pub(in crate::engine) fn register_ultimate(
        &mut self,
        op: BoundOperation,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let BoundOperation { actor, action } = op;
        if self.action_table(actor).get(action).kind != ActionKind::Ultimate
            || target.is_some_and(|i| !self.opening_window(actor, action).contains(i))
        {
            return Err("invalid ultimate registration".into());
        }
        self.enqueue(Pending::for_action(
            actor,
            RequestKind::Ultimate,
            action,
            target,
        ))
    }

    /// 开始额外回合前先检查显式点名。开始监听可以补充资源，因此此处不付费、不抽取替代目标。
    pub(in crate::engine) fn plan_request(
        &mut self,
        request: &Pending,
    ) -> Result<Option<PlannedAction<'a>>, String> {
        let action = request.action.ok_or("request has no action slot")?;
        let actor = request.actor;
        let kind = request.kind;
        let definition = self.action_table(actor).get(action);
        let watch = self.request_watch(request);
        if let Some(index) = watch {
            if !self.watch_can_cast(index)? {
                trace!(self, "request_invalid", actor, None, definition.id.as_str());
                return Ok(None);
            }
        }
        let mut target = request.primary_target;
        if let Some(index) = watch.and_then(|i| self.listeners.persistent[i].ordered) {
            target = self.ordered_target(index, target)?;
            if target.is_none() {
                return Ok(None);
            }
        }
        let policy = request.target_policy;
        let mode = match kind {
            RequestKind::Ultimate | RequestKind::FollowUp => CastMode::Normal,
            RequestKind::ExtraTurn => CastMode::ExtraTurn,
            RequestKind::FreeUltimate => CastMode::FreeUltimate,
            RequestKind::ExtraSkill => CastMode::ExtraSkill {
                copy_can_repeat: policy == TargetPolicy::EnemyOrRandom,
            },
            RequestKind::InsertEffects => return Err("pure effects require an insertion".into()),
        };
        if mode == CastMode::FreeUltimate && definition.kind != ActionKind::Ultimate {
            return Err("free ultimate requires an ultimate action".into());
        }
        if self
            .basic_enhancement(actor)
            .is_some_and(|rule| rule.contains(&action))
            || self.selection(actor, action).preparation.is_some()
        {
            return Err("a selection control cannot be a requested action".into());
        }
        let plan = PlannedAction {
            op: BoundOperation { actor, action },
            definition,
            target,
            insert_origin: request.origin.clone(),
            origin: Origin::Request {
                kind,
                binding: policy.into(),
                mode,
                watch,
            },
        };
        if plan.checked_target(self).is_err() {
            trace!(self, "request_target_invalid", actor, target);
            return Ok(None);
        }
        Ok(Some(plan))
    }

    fn available_slot(&self, plan: &PlannedAction<'_>) -> Result<bool, String> {
        let admission = match plan.origin {
            Origin::Turn { user, point } => Admission::Turn(user, point),
            Origin::Request { mode, .. } => Admission::Request(mode),
        };
        self.can_use_slot(plan.op, plan.definition, admission)
    }

    /// 恢复、复制和受控普攻都要先确认仍是原动作。各窗口只声明本阶段需要的权限。
    pub(super) fn can_use_slot(
        &self,
        op: BoundOperation,
        definition: &Action,
        admission: Admission,
    ) -> Result<bool, String> {
        let BoundOperation { actor, action } = op;
        if !self.action_table(actor).still_binds(action, definition) {
            return Ok(false);
        }
        Ok(match admission {
            Admission::Turn(user, point) => {
                // 恢复只复查这次提交的操作，其他招式可能依赖已经失效的上下文。
                self.can_act(user)
                    && !self.turn_choice(Some(user), op).is_control()
                    && self
                        .turn_slots(user, point)
                        .any(|candidate| candidate == op)
                    && self.turn_slot_available(user, point, op, false)?
            }
            Admission::Request(mode) => {
                self.can_execute_request(actor) && self.affordable(actor, action, mode)?
            }
            Admission::Controlled(mode) | Admission::Recast(mode) => {
                self.can_act(actor)
                    && self
                        .action_targets(actor, action)
                        .opponents()
                        .next()
                        .is_some()
                    && if matches!(admission, Admission::Controlled(_)) {
                        self.action_available(actor, action, mode)?
                    } else {
                        self.affordable(actor, action, mode)?
                    }
            }
        })
    }

    pub(in crate::engine) fn can_resume(&self, plan: &PlannedAction<'_>) -> Result<bool, String> {
        Ok(self.available_slot(plan)? && plan.checked_target(self).is_ok())
    }

    /// 消费暂存的意图。可支付后才执行随机选择，费用回调不能把一次绑定改成另一名受益者。
    pub(in crate::engine) fn deliver(
        &mut self,
        plan: PlannedAction<'a>,
    ) -> Result<Delivery<'a>, String> {
        let BoundOperation { actor, action } = plan.op;
        if plan
            .insert_origin
            .as_ref()
            .and_then(|o| o.performer)
            .is_some_and(|life| !life.living(self))
        {
            return Ok(Delivery::Cancelled);
        }
        if !self.available_slot(&plan)? {
            if matches!(
                plan.origin,
                Origin::Request {
                    binding: QueuedTarget::Replay,
                    ..
                }
            ) {
                self.request_replay_turn(actor)?;
                return Ok(Delivery::ReplayedAsTurn);
            }
            trace!(self, "request_invalid", actor, None);
            return Ok(Delivery::Cancelled);
        }
        let Ok(mut target) = plan.checked_target(self) else {
            trace!(self, "request_target_invalid", actor, plan.target);
            return Ok(Delivery::Cancelled);
        };
        let (mode, user, point, insert, watch) = match plan.origin {
            Origin::Turn { user, point } => {
                (CastMode::for_turn(point), user, Some(point), None, None)
            }
            Origin::Request {
                kind, mode, watch, ..
            } => {
                let point = match kind {
                    RequestKind::ExtraTurn => Some(DecisionPoint::ExtraTurn),
                    RequestKind::Ultimate | RequestKind::FreeUltimate => {
                        Some(DecisionPoint::Insert)
                    }
                    _ => None,
                };
                (mode, actor, point, point.map(|_| kind), watch)
            }
        };
        if let Some(input) = self.selection(actor, action).preparation {
            self.preparing = Some(actor);
            let result = self.prepare_skill(actor, action, mode, target, input);
            self.preparing = None;
            result?;
            self.turns.request_reselection();
            self.settle_enemy_phases()?;
            return Ok(Delivery::Prepared);
        }
        if matches!(
            plan.origin,
            Origin::Request {
                binding: QueuedTarget::ReselectEnemy,
                ..
            }
        ) {
            target = self.select_primary(actor, action, PrimaryBinding::QueuedEnemy(target))?;
            if target.is_none() {
                trace!(
                    self,
                    "request_target_invalid",
                    actor,
                    plan.target,
                    plan.definition.id.as_str()
                );
                return Ok(Delivery::Cancelled);
            }
        }
        if matches!(
            plan.origin,
            Origin::Request {
                binding: QueuedTarget::Reselect,
                ..
            }
        ) && !self.opening_targets_available(actor, action)
        {
            return Ok(Delivery::Cancelled);
        }
        let mut cast = self.authorize_slot(plan.op, mode, target)?;
        let assist = self.assist_cast(actor, action, user);
        cast.opening = CastOpening {
            insert,
            assist,
            origin: plan.insert_origin,
        };
        let start = match point {
            Some(DecisionPoint::Insert) => self.cast_ultimate(cast)?,
            Some(_) => self.cast_turn(cast)?,
            _ => {
                if let Some(i) = watch {
                    self.listeners.persistent[i].running = true;
                }
                let result = self.with_insert_context(actor, cast.opening.origin.clone(), |s| {
                    if plan.definition.kind == ActionKind::FollowUp {
                        if let Some(condition) = s
                            .selection(actor, action)
                            .ability
                            .and_then(|rule| rule.condition.as_ref())
                        {
                            if !s.with_bound_target(cast.primary, |s| {
                                s.condition(actor, condition)
                            })? {
                                return Ok(None);
                            }
                        }
                    }
                    s.cast_slot(cast).map(Some)
                });
                if let Some(i) = watch {
                    self.listeners.persistent[i].running = false;
                }
                let Some(start) = result? else {
                    return Ok(Delivery::Cancelled);
                };
                start
            }
        };
        Ok(Delivery::Cast {
            start,
            turn: point.map(|point| TurnEnd {
                user,
                point,
                assist,
            }),
        })
    }
}

/// 预选登记与助战交权随授权移动。只有开始施放时才提交费用。
#[derive(Default)]
pub(super) struct CastOpening<'a> {
    pub(super) assist: Option<assist::AssistCast<'a>>,
    insert: Option<RequestKind>,
    pub(super) origin: Option<std::sync::Arc<state::InsertOrigin>>,
}

impl CastOpening<'_> {
    /// 预选在首次施放或作废时记录一次余额。副本先出手时，原动作保留付款权。
    pub(super) fn record_start<F: DamageFormula>(self, state: &mut State<'_, F>, actor: UnitId) {
        if let Some(kind) = self.insert {
            state.record_insert_start(actor, kind, true);
        }
    }
}

/// 操作模块外只能持有 [PlannedAction]。本次授权不提供复制或反序列化入口。
pub(super) struct AuthorizedCast<'a> {
    pub(super) actor: UnitId,
    pub(super) definition: &'a Action,
    pub(super) source: CastSource,
    pub(super) mode: CastMode,
    pub(super) primary: Option<UnitId>,
    pub(super) trace_target: Option<UnitId>,
    pub(super) opening: CastOpening<'a>,
}

pub(super) enum Admission {
    Turn(UnitId, DecisionPoint),
    Request(CastMode),
    Controlled(CastMode),
    Recast(CastMode),
}

impl CastMode {
    pub(in crate::engine::operations) fn for_turn(point: DecisionPoint) -> Self {
        if point == DecisionPoint::ExtraTurn {
            Self::ExtraTurn
        } else {
            Self::Normal
        }
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 预选回合在扣费或作废时记录余额，现场选招在回合开始时记录。
    pub(in crate::engine) fn record_insert_start(
        &mut self,
        _actor: UnitId,
        _kind: RequestKind,
        _preselected: bool,
    ) {
        trace!(
            self,
            if _kind == RequestKind::ExtraTurn {
                "extra_turn_start"
            } else {
                "ultimate_turn_start"
            },
            _actor,
            None,
            None,
            _preselected.then(|| self.units[_actor].request_balance(_kind))
        );
    }

    pub(super) fn force_basic(
        &mut self,
        actor: UnitId,
        id: ActionId,
        definition: &'a Action,
        mode: CastMode,
    ) -> Result<(), String> {
        // 登记期间阵列可能变化。群攻和后段才选敌的普攻只要求阵列内还有可攻击对象。
        let op = BoundOperation { actor, action: id };
        if !self.can_use_slot(op, definition, Admission::Controlled(mode))? {
            return Ok(());
        }
        // 选队员会暂停动作，首读资格随动作保留到重选敌人或动作收尾。
        self.await_controlled_primary();
        let cast = self.authorize_slot(op, mode, None)?;
        self.cast_turn(cast).map(|_| ())
    }

    /// 预选、交权和普通施放在此确定目标。后续付款监听只能影响效果的可达性。
    fn authorize_slot(
        &mut self,
        op: BoundOperation,
        mode: CastMode,
        submitted: Option<UnitId>,
    ) -> Result<AuthorizedCast<'a>, String> {
        let BoundOperation { actor, action: id } = op;
        let table = self.action_table(actor);
        let definition = table.get(id);
        let choices = &table.choices;
        let selection = self.selection(actor, id);
        if selection.preparation.is_some() {
            return Err("skill preparation cannot be cast".into());
        }
        if definition.kind == ActionKind::FollowUp
            && (choices
                .combo
                .is_some_and(|r| id == r.broken || id == r.intact)
                || choices
                    .charge
                    .is_some_and(|r| id == r.charge || id == r.release))
        {
            return Err("sequence choices require an active ultimate".into());
        }
        if (definition.kind == ActionKind::Elation) != (mode == CastMode::Moment)
            || (mode == CastMode::Moment
                && self.independents.moment_damage.is_none()
                && self.independents.active_elation.is_none()
                && !self
                    .rules()
                    .elation_skills
                    .contains_key(&self.rule_id(actor)))
        {
            return Err("elation skill requires the independent moment axis".into());
        }
        let (primary, trace_target) = if self.controlled_opening().pending()
            || selection.opening == action::Opening::AfterLaunch
            || (submitted.is_none()
                && (mode == CastMode::DeathRattle
                    || (mode.is_extra_skill() && !selection.opening.required())))
        {
            (None, None)
        } else {
            self.bind_opening(actor, id, submitted)?
        };
        Ok(AuthorizedCast {
            actor,
            definition,
            source: CastSource::Slot(id),
            mode,
            primary,
            trace_target,
            opening: CastOpening::default(),
        })
    }

    pub(in crate::engine) fn act_summon(
        &mut self,
        cast: timeline::SummonCast,
    ) -> Result<(), String> {
        let Some((owner, action)) = self.eligible_summon(cast)? else {
            return Ok(());
        };
        self.execute_external(
            owner,
            action,
            CastSource::Summon(cast),
            CastMode::Normal,
            None,
        )
    }

    pub(super) fn execute_controlled(
        &mut self,
        actor: UnitId,
        owner: UnitId,
        action: &'a Action,
        target: UnitId,
    ) -> Result<(), String> {
        self.execute_external(
            actor,
            action,
            CastSource::Controlled,
            CastMode::Controlled(owner),
            Some(target),
        )
    }

    /// 召唤轴和控制者提供的动作独立于当前角色表。仅压轴指定复用同名战技窗口。
    fn execute_external(
        &mut self,
        actor: UnitId,
        definition: &'a Action,
        source: CastSource,
        mode: CastMode,
        submitted: Option<UnitId>,
    ) -> Result<(), String> {
        let (profile, _) = self.resolve_profile(actor, definition, source);
        let primary = if let Some(id) = source
            .summon()
            .and_then(|id| self.summons[id.0].designation)
            .filter(|(owner, _)| *owner == self.rule_id(actor))
            .and_then(|(_, rule)| {
                self.action_table(actor)
                    .find(&rule.action, |a| a.kind == ActionKind::Skill)
            }) {
            if !self.opening_targets_available(actor, id) {
                return Ok(());
            }
            self.bind_opening(actor, id, submitted)?.0
        } else if profile.friendly_primary {
            submitted.or_else(|| self.lowest_hp_target(actor, self.units[actor].ally))
        } else {
            submitted
                .or_else(|| self.companion_target(actor, definition))
                .or_else(|| self.lowest_hp_target(actor, !self.units[actor].ally))
        };
        let cast = AuthorizedCast {
            actor,
            definition,
            source,
            mode,
            primary,
            trace_target: submitted,
            opening: CastOpening::default(),
        };
        self.try_execute_action(cast).map(|_| ())
    }

    /// 亡语按倒下时登记的伤害来源执行，不参加普通回合选招。
    pub(in crate::engine) fn cast_death_rattle(
        &mut self,
        pending: PendingDeathRattle,
    ) -> Result<(), String> {
        let PendingDeathRattle {
            owner: actor,
            action,
            source,
        } = pending;
        let cast = self.authorize_slot(
            BoundOperation { actor, action },
            CastMode::DeathRattle,
            source,
        )?;
        self.cast_slot(cast).map(|_| ())
    }

    pub(in crate::engine) fn cast_moment(
        &mut self,
        actor: UnitId,
        action: ActionId,
    ) -> Result<(), String> {
        let cast = self.authorize_slot(BoundOperation { actor, action }, CastMode::Moment, None)?;
        self.cast_slot(cast).map(|_| ())
    }

    pub(in crate::engine) fn cast_finisher(&mut self) -> Result<(), String> {
        let form = self.form.as_ref().ok_or("missing transformation")?;
        let op = BoundOperation {
            actor: form.entity,
            action: form.finisher(),
        };
        let cast = self.authorize_slot(op, CastMode::Normal, None)?;
        self.cast_slot(cast).map(|_| ())
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(super) fn test_cast(
        &mut self,
        op: BoundOperation,
        mode: CastMode,
        primary: Option<UnitId>,
    ) -> Result<AuthorizedCast<'a>, String> {
        self.authorize_slot(op, mode, primary)
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(in crate::engine) fn act(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
    ) -> Result<(), String> {
        let cast = self.authorize_slot(BoundOperation { actor, action }, mode, primary)?;
        self.cast_slot(cast).map(|_| ())
    }
}
