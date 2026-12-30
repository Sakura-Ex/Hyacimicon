//! 同一场战斗的攻击帧按作用域存放。命中末尾和延后死亡借用登记时的槽位。
//! 当前帧只开放只读访问。写入由各阶段的入口负责，恢复任务时不重放攻击收尾。
use super::*;

/// 只在包住登记与执行的结算范围内有效。无攻击的响应使用独立空帧。
#[derive(Clone, Copy)]
pub(in crate::engine) struct AttackRef(Option<usize>);

/// 每个槽位保存一份可写的累计。挂起的帧与当前帧同属本场，分支复制随战斗状态一起复制。
#[derive(Clone)]
pub(in crate::engine) struct Attacks {
    frames: Vec<AttackFrame>,
    active: usize,
    /// 最后一个被任务引用的槽位之后的下标。排空外层结算范围后统一释放。
    retaining: bool,
    retained: usize,
    serial: u64,
}

impl std::ops::Deref for Attacks {
    type Target = AttackFrame;

    fn deref(&self) -> &Self::Target {
        &self.frames[self.active]
    }
}

impl Attacks {
    pub(in crate::engine) fn new(track_groups: bool) -> Self {
        Self {
            frames: vec![AttackFrame::new(track_groups)],
            active: 0,
            retaining: false,
            retained: 0,
            serial: 0,
        }
    }

    pub(super) fn active_mut(&mut self) -> &mut AttackFrame {
        &mut self.frames[self.active]
    }

    /// 动作付款前固定所属单位，后续子攻击通过独立帧切换来源。
    pub(in crate::engine) fn begin_cast(&mut self, actor: UnitId) {
        let frame = self.active_mut();
        debug_assert!(frame.unit.is_none() && frame.axis.is_none());
        frame.owner = Some(actor);
    }

    pub(in crate::engine) fn complete(&mut self) -> bool {
        let frame = self.active_mut();
        !std::mem::replace(&mut frame.completed, true)
    }

    /// 弹射先开段再执行子效果。首次命中前的隐式攻击仍由动作负责收尾。
    pub(in crate::engine) fn mark_group_end(&mut self) -> bool {
        let frame = self.active_mut();
        let Some(attack) = frame.snapshot() else {
            return false;
        };
        if frame.boundary == AttackBoundary::Instance
            || (frame.boundary == AttackBoundary::Action && attack.hit_index == 0)
        {
            return false;
        }
        frame.boundary = AttackBoundary::Manual;
        true
    }

    pub(in crate::engine) fn claim_announcement(&mut self, victim: UnitId) -> bool {
        let frame = self.active_mut();
        frame.announced_targets.record_once(victim)
    }

    pub(in crate::engine) fn replace_guard_candidate(
        &mut self,
        target: Option<UnitId>,
    ) -> Option<UnitId> {
        let frame = self.active_mut();
        std::mem::replace(&mut frame.guard_candidate, target)
    }

    /// 护卫响应沿用本击提供的受击者，重选无法重定向保护。
    pub(in crate::engine) fn accept_guard(&mut self) {
        let frame = self.active_mut();
        if let FrontGuard::Offered(victim) = frame.guard {
            frame.guard = FrontGuard::Accepted(victim);
        }
    }

    /// 同组、同一生命的同元素转化共享逐来源的数值，按首次削韧顺序结算。
    pub(in crate::engine) fn group_super_break(
        &mut self,
        life: DamageLife,
        element: Element,
    ) -> &mut GroupSuperBreak {
        let frame = self.active_mut();
        let pending = &mut frame.group_super_breaks;
        let index = pending
            .iter()
            .position(|item| item.life == life && item.element == element)
            .unwrap_or_else(|| {
                pending.push(GroupSuperBreak {
                    life,
                    element,
                    skill: Vec::new(),
                    trace: Vec::new(),
                    team: Vec::new(),
                });
                pending.len() - 1
            });
        &mut pending[index]
    }

    pub(in crate::engine) fn take_group_super_breaks(&mut self) -> Vec<GroupSuperBreak> {
        let frame = self.active_mut();
        std::mem::take(&mut frame.group_super_breaks)
    }

    fn start(&mut self, original: Option<UnitId>, identity: effects::AttackIdentity) {
        self.serial += 1;
        let id = self.serial;
        let frame = self.active_mut();
        debug_assert!(frame.key().is_none());
        frame.original_target = original;
        frame.unit = Some(UnitAttack {
            identity,
            snapshot: AttackSnapshot {
                id,
                toughness_loss: std::mem::take(&mut frame.opening_toughness_loss),
                ..Default::default()
            },
        });
    }

    pub(in crate::engine) fn record_toughness(&mut self, loss: f64) -> Result<(), String> {
        let frame = self.active_mut();
        let total = match &mut frame.unit {
            Some(unit) => &mut unit.snapshot.toughness_loss,
            None => &mut frame.opening_toughness_loss,
        };
        *total = finite(*total + loss, "attack toughness loss")?;
        Ok(())
    }

    /// 同一动态段或弹射段中的子命中沿用已有段号。
    pub(in crate::engine) fn begin_segment(&mut self) -> bool {
        let frame = self.active_mut();
        if frame.in_segment {
            return false;
        }
        let attack = &mut frame
            .unit
            .as_mut()
            .expect("attack started before segment")
            .snapshot;
        attack.segment_index += 1;
        frame.in_segment = true;
        true
    }

    pub(in crate::engine) fn end_segment(&mut self) {
        let frame = self.active_mut();
        frame.in_segment = false;
    }

    pub(in crate::engine) fn claim_hp_loss(
        &mut self,
        attack: Option<AttackSnapshot>,
        pool: UnitId,
    ) -> bool {
        let frame = self.active_mut();
        if attack
            .zip(frame.snapshot())
            .is_some_and(|(a, b)| a.id == b.id)
        {
            frame.hp_loss_targets.record_once(pool)
        } else {
            true
        }
    }

    pub(in crate::engine) fn claim_front(
        &mut self,
        character: Option<UnitId>,
        target: Option<UnitId>,
    ) -> (Option<UnitId>, Option<UnitId>) {
        let frame = self.active_mut();
        let character = character.filter(|_| !frame.front_character_notified);
        let target = target.filter(|_| !frame.front_target_notified);
        frame.front_character_notified |= character.is_some();
        frame.front_target_notified |= target.is_some();
        (character, target)
    }

    /// 角色奖励和 AfterAttack 读取组末当时的分类，监听器追加的追击随后并入整次攻击。
    pub(in crate::engine) fn finish_follow_up(&mut self) -> bool {
        self.active_mut().finish_follow_up()
    }

    /// 动作结束后再复用存储。预留始终随当前命中或批次退出。
    pub(in crate::engine) fn clear_action(&mut self) {
        let frame = self.active_mut();
        debug_assert!(frame.depth == 0 && !frame.in_segment && !frame.finishing());
        frame.next_group();
        frame.group.number = 0;
        frame.owner = None;
        frame.unit = None;
        frame.original_target = None;
        frame.original_hit = false;
        frame.completed = false;
        frame.any_follow_up = false;
        frame.opening_toughness_loss = 0.;
        frame.group_super_breaks.clear();
        frame.guard_candidate = None;
        frame.guard = FrontGuard::Available;
        frame.boundary = AttackBoundary::Action;
        frame.targets.clear();
        frame.responses.clear();
        frame.hp_loss_targets.clear();
        frame.announced_targets.clear();
        frame.prior_modifiers.clear();
        frame.front_character_notified = false;
        frame.front_target_notified = false;
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 帧的施放者在动作或子攻击开始时绑定。首次出手时同时签发编号和事件身份。
    pub(in crate::engine) fn start_unit_attack(
        &mut self,
        original: Option<UnitId>,
    ) -> Result<(), String> {
        let actor = self.attack.owner().ok_or("missing attack owner")?;
        let identity = self.attack_identity(actor);
        self.attack.start(original, identity);
        Ok(())
    }

    /// 保存当前命中的归属。直接效果和付款沿用出手帧，监听器按触发事件认领。
    pub(in crate::engine) fn capture_attack(&mut self, event: EventContext) -> AttackRef {
        let frame = &self.attack;
        let attached = match frame.key() {
            None => false,
            Some(_) if frame.depth == self.event_depth => true,
            Some(AttackKey::Unit(_, id)) => event.attack_snapshot().is_some_and(|a| a.id == id),
            Some(AttackKey::Axis(axis)) => event.source == Some(Source::Axis(axis)),
        };
        if !attached {
            return AttackRef(None);
        }
        let slot = frame.active;
        self.attack.retained = self.attack.retained.max(slot + 1);
        AttackRef(Some(slot))
    }

    /// 任务能继续向根队列登记。仅最外层范围负责回收期间退出的攻击。
    pub(in crate::engine) fn with_retained_attacks<T>(
        &mut self,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if std::mem::replace(&mut self.attack.retaining, true) {
            return run(self);
        }
        let start = self.attack.frames.len();
        let result = run(self);
        self.attack.frames.truncate(start);
        self.attack.retained = 0;
        self.attack.retaining = false;
        result
    }

    /// 任务只切换活动槽位，后续同帧任务能读到本次新增的累计。
    pub(in crate::engine) fn with_captured_attack<T>(
        &mut self,
        attack: AttackRef,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let Some(slot) = attack.0 else {
            return self.with_attack_frame(AttackFrame::new(self.attack.track_groups), run);
        };
        let outer = std::mem::replace(&mut self.attack.active, slot);
        let result = run(self);
        self.attack.active = outer;
        result
    }

    pub(in crate::engine) fn with_unit_attack<T>(
        &mut self,
        actor: UnitId,
        linked: bool,
        boundary: AttackBoundary,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let frame = AttackFrame {
            owner: Some(actor),
            depth: self.event_depth,
            linked,
            boundary,
            ..AttackFrame::new(self.attack.track_groups)
        };
        self.with_attack_frame(frame, run)
    }

    /// 新攻击退出时只将同一出手者的监听器命中交给外层收尾重选。
    pub(super) fn with_attack_frame<T>(
        &mut self,
        frame: AttackFrame,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let slot = self.attack.frames.len();
        let parent = std::mem::replace(&mut self.attack.active, slot);
        self.attack.frames.push(frame);
        let result = run(self);
        self.attack.active = parent;
        let (outer, inner) = self.attack.frames.split_at_mut(slot);
        let parent = &mut outer[parent];
        let child = &inner[0];
        if child.boundary == AttackBoundary::Listener && parent.owner == child.owner {
            if let Some(extra) = &mut parent.listener_targets {
                for &target in &child.targets {
                    if !parent.targets.contains(&target) {
                        extra.record_once(target);
                    }
                }
            }
        }
        if slot >= self.attack.retained {
            self.attack.frames.truncate(slot);
        }
        result
    }
}
