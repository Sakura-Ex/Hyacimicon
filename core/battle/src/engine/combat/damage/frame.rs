//! 攻击帧独占命中名单、累计值与分组。阶段回调和结算批次只持有 [`PendingHit`]。
//!
//! 已派发的前置响应和已结算的数值分别保留。预览从批次借用原命中，取消时直接丢弃预留。
//! 只有扣血路径可以消费预留，生成正式命中和组末受击资格。
use super::*;
use crate::engine::resolution_batch::BatchEntries;
use state::{AttackBoundary, AttackSnapshot, GroupSuperBreak};

mod responses;

/// 独立轴沿用自己的事件身份，不占用单位攻击编号。
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttackKey {
    Unit(UnitId, u64),
    Axis(usize),
}

/// 预留不可复制，绑定攻击、分组、受击部位与共享生命池。
#[must_use]
pub(in crate::engine) struct PendingHit {
    attack: AttackKey,
    group: u32,
    source: Source,
    life: DamageLife,
}

impl PendingHit {
    pub(super) fn life(&self) -> DamageLife {
        self.life
    }

    pub(super) fn actor(&self) -> Option<UnitId> {
        match self.attack {
            AttackKey::Unit(actor, _) => Some(actor),
            AttackKey::Axis(_) => None,
        }
    }

    pub(super) fn source(&self) -> Source {
        self.source
    }

    pub(super) fn belongs_to(&self, frame: &AttackFrame) -> bool {
        frame.key() == Some(self.attack)
    }
}

/// 组内在首次确认前按生命区分。已经确认的单位保留本组受击资格、顺序和累计。
#[derive(Clone)]
struct GroupTarget {
    life: DamageLife,
    damage: f64,
    responded: bool,
    blocked: bool,
    shields: Vec<(UnitId, u32)>,
}

/// 第一次直接命中才将该条目索引追加到受击名单，附伤与分摊仅累计数值。
#[derive(Clone, Default)]
struct HitGroup {
    number: u32,
    entries: Vec<GroupTarget>,
    recipients: Vec<usize>,
    primary: Option<UnitId>,
    marks: Vec<(UnitId, ModifierId, bool)>,
    modifiers: Vec<ModifierId>,
    follow_up: bool,
}

impl HitGroup {
    fn index(&mut self, life: DamageLife) -> usize {
        if let Some(i) = self.entries.iter().enumerate().position(|(i, entry)| {
            entry.life == life || (entry.life.victim == life.victim && self.recipients.contains(&i))
        }) {
            return i;
        }
        self.entries.push(GroupTarget {
            life,
            damage: 0.,
            responded: false,
            blocked: false,
            shields: Vec::new(),
        });
        self.entries.len() - 1
    }

    fn target(&mut self, life: DamageLife) -> &mut GroupTarget {
        let index = self.index(life);
        &mut self.entries[index]
    }

    fn confirm(&mut self, life: DamageLife) {
        let index = self.index(life);
        self.recipients.record_once(index);
    }
}

/// 组末按首次确认顺序冻结。派发时另查单位是否存活。
pub(in crate::engine) struct Receipt {
    victim: UnitId,
    damage: f64,
    blocked: bool,
}

impl Receipt {
    pub(in crate::engine) fn victim(&self) -> UnitId {
        self.victim
    }
    pub(in crate::engine) fn damage(&self) -> f64 {
        self.damage
    }
    pub(in crate::engine) fn blocked(&self) -> bool {
        self.blocked
    }
}

/// 正式命中和预览使用同一条计数规则。预览只改动副本。
fn count_hit(snapshot: &mut AttackSnapshot, targets: &mut Vec<UnitId>, victim: UnitId) -> bool {
    let first = targets.record_once(victim);
    snapshot.hit_index += 1;
    snapshot.target_count = targets.len();
    first
}

/// 护卫只对本次提供的受击者生效。付款重入和后续段共用这次机会。
#[derive(Clone, Copy, Default)]
enum FrontGuard {
    #[default]
    Available,
    Offered(UnitId),
    Accepted(UnitId),
}

/// 嵌套攻击整帧切换。计数器按整场分配，命中与实际损血分别去重。
#[derive(Clone, Default)]
pub(in crate::engine) struct AttackFrame {
    snapshot: Option<AttackSnapshot>,
    axis: Option<usize>,
    track_groups: bool,
    group: HitGroup,
    /// 整次攻击只按单位计数。首次前置响应在直接命中确认前按生命去重。
    targets: Vec<UnitId>,
    responses: Vec<(DamageLife, BattleEvent)>,
    hp_loss_targets: Vec<UnitId>,
    prior_modifiers: Vec<ModifierId>,
    any_follow_up: bool,
    original_target: Option<UnitId>,
    original_hit: bool,
    opening_toughness_loss: f64,
    in_segment: bool,
    front_character_notified: bool,
    front_target_notified: bool,
    owner: Option<UnitId>,
    depth: u32,
    /// 分组结束事件可多次派发，完整攻击在尾部效果前或动作结束时只结算一次。
    completed: bool,
    /// 按首次可转化的削韧顺序记录，每次攻击组收尾时取走。
    group_super_breaks: Vec<GroupSuperBreak>,
    /// 此帧由施放者的搭档执行。后续段仅在原出手实例仍可行动时继续。
    linked: bool,
    boundary: AttackBoundary,
    /// 动作直接攻击已通知的目标。实际受击前可能退场，故与命中名单分开。
    announced_targets: Vec<UnitId>,
    /// 隐式攻击首次开启之前，各层当前效果与尚未执行的预告。
    pub(in crate::engine) preview: Vec<effects::AttackPreview>,
    /// 逐人展开选人组时保留最低生命比例候选。独立攻击使用自己的名单。
    guard_candidate: Option<UnitId>,
    guard: FrontGuard,
    /// 收尾事件期间，仅攻击者的随机重选可以使用自己在监听器中新增的目标。
    listener_targets: Option<Vec<UnitId>>,
}

impl AttackFrame {
    pub(in crate::engine) fn new(track_groups: bool) -> Self {
        Self {
            track_groups,
            ..Self::default()
        }
    }

    fn key(&self) -> Option<AttackKey> {
        self.axis
            .map(AttackKey::Axis)
            .or_else(|| Some(AttackKey::Unit(self.owner?, self.snapshot?.id)))
    }

    /// 独立攻击沿用场景的分组统计开关，拥有自己的受击和重选名单。
    pub(in crate::engine) fn nested(
        &self,
        actor: UnitId,
        depth: u32,
        linked: bool,
        boundary: AttackBoundary,
    ) -> Self {
        Self {
            owner: Some(actor),
            depth,
            linked,
            boundary,
            ..Self::new(self.track_groups)
        }
    }

    /// 动作付款前固定所属单位，后续子攻击通过独立帧切换来源。
    pub(in crate::engine) fn begin_cast(&mut self, actor: UnitId) {
        debug_assert!(self.snapshot.is_none() && self.axis.is_none());
        self.owner = Some(actor);
    }

    pub(in crate::engine) fn owner(&self) -> Option<UnitId> {
        self.owner
    }

    pub(in crate::engine) fn depth(&self) -> u32 {
        self.depth
    }

    pub(in crate::engine) fn linked(&self) -> bool {
        self.linked
    }

    pub(in crate::engine) fn completed(&self) -> bool {
        self.completed
    }

    pub(in crate::engine) fn complete(&mut self) -> bool {
        !std::mem::replace(&mut self.completed, true)
    }

    pub(in crate::engine) fn listener(&self) -> bool {
        self.boundary == AttackBoundary::Listener
    }

    pub(in crate::engine) fn manual(&self) -> bool {
        self.boundary == AttackBoundary::Manual
    }

    /// 弹射先开段再执行子效果。首次命中前的隐式攻击仍由动作负责收尾。
    pub(in crate::engine) fn mark_group_end(&mut self) -> bool {
        let Some(attack) = self.snapshot else {
            return false;
        };
        if self.boundary == AttackBoundary::Instance
            || (self.boundary == AttackBoundary::Action && attack.hit_index == 0)
        {
            return false;
        }
        self.boundary = AttackBoundary::Manual;
        true
    }

    pub(in crate::engine) fn claim_announcement(&mut self, victim: UnitId) -> bool {
        self.announced_targets.record_once(victim)
    }

    pub(in crate::engine) fn guard_candidate(&self) -> Option<UnitId> {
        self.guard_candidate
    }

    pub(in crate::engine) fn replace_guard_candidate(
        &mut self,
        target: Option<UnitId>,
    ) -> Option<UnitId> {
        std::mem::replace(&mut self.guard_candidate, target)
    }

    pub(super) fn guard_offered(&self) -> bool {
        !matches!(self.guard, FrontGuard::Available)
    }

    /// 护卫响应沿用本击提供的受击者，重选无法重定向保护。
    pub(in crate::engine) fn accept_guard(&mut self) {
        if let FrontGuard::Offered(victim) = self.guard {
            self.guard = FrontGuard::Accepted(victim);
        }
    }

    pub(super) fn guards(&self, victim: UnitId) -> bool {
        matches!(self.guard, FrontGuard::Accepted(i) if i == victim)
    }

    /// 同组、同一生命的同元素转化共享逐来源的数值，按首次削韧顺序结算。
    pub(in crate::engine) fn group_super_break(
        &mut self,
        life: DamageLife,
        element: Element,
    ) -> &mut GroupSuperBreak {
        let pending = &mut self.group_super_breaks;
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
        std::mem::take(&mut self.group_super_breaks)
    }

    pub(in crate::engine) fn finishing(&self) -> bool {
        self.listener_targets.is_some()
    }

    /// 只有原攻击者能从监听器追加的命中中随机选人，遍历与分摊始终查正式名单。
    pub(in crate::engine) fn listener_targets(&self, actor: UnitId) -> &[UnitId] {
        self.listener_targets
            .as_deref()
            .filter(|_| self.owner == Some(actor))
            .unwrap_or_default()
    }

    pub(in crate::engine) fn hit_primary(&self) -> Option<UnitId> {
        if self.completed {
            self.original_target.filter(|_| self.original_hit)
        } else {
            self.group.primary
        }
    }

    pub(in crate::engine) fn is_current(&self, actor: UnitId, depth: u32) -> bool {
        self.depth == depth && self.owner == Some(actor)
    }

    pub(in crate::engine) fn start(&mut self, id: u64, original: Option<UnitId>) {
        self.original_target = original;
        self.snapshot = Some(AttackSnapshot {
            id,
            toughness_loss: std::mem::take(&mut self.opening_toughness_loss),
            ..Default::default()
        });
    }

    pub(in crate::engine) fn snapshot(&self) -> Option<AttackSnapshot> {
        self.snapshot
    }

    pub(in crate::engine) fn targets(&self) -> &[UnitId] {
        &self.targets
    }

    pub(in crate::engine) fn original_target(&self) -> Option<UnitId> {
        self.original_target
    }

    pub(in crate::engine) fn record_toughness(&mut self, loss: f64) -> Result<(), String> {
        let total = match &mut self.snapshot {
            Some(snapshot) => &mut snapshot.toughness_loss,
            None => &mut self.opening_toughness_loss,
        };
        *total = finite(*total + loss, "attack toughness loss")?;
        Ok(())
    }

    /// 同一动态段或弹射段中的子命中沿用已有段号。
    pub(in crate::engine) fn begin_segment(&mut self) -> bool {
        if self.in_segment {
            return false;
        }
        let attack = self
            .snapshot
            .as_mut()
            .expect("attack started before segment");
        attack.segment_index += 1;
        self.in_segment = true;
        true
    }

    pub(in crate::engine) fn end_segment(&mut self) {
        self.in_segment = false;
    }

    /// 只读投影已登记且仍有效的原命中。受击回调不传当前击，伤害预览才传入。
    pub(super) fn preview(
        &self,
        batch: &DamageBatch,
        current: Option<&PendingHit>,
    ) -> Option<(AttackSnapshot, Vec<UnitId>)> {
        let mut snapshot = self.snapshot?;
        let mut targets = self.targets.clone();
        for pending in batch.pending_hits().chain(current) {
            if pending.belongs_to(self) {
                count_hit(&mut snapshot, &mut targets, pending.life.victim);
            }
        }
        Some((snapshot, targets))
    }

    /// 同次攻击中，同一生命首次派发的事件由重入命中和后续组共用。
    fn claim_response(&mut self, pending: &PendingHit, event: BattleEvent) -> bool {
        !self.targets.contains(&pending.life.victim)
            && self.responses.record_once((pending.life, event))
    }

    pub(in crate::engine) fn claim_hp_loss(
        &mut self,
        attack: Option<AttackSnapshot>,
        pool: UnitId,
    ) -> bool {
        if attack.zip(self.snapshot).is_some_and(|(a, b)| a.id == b.id) {
            self.hp_loss_targets.record_once(pool)
        } else {
            true
        }
    }

    pub(in crate::engine) fn claim_front(
        &mut self,
        character: Option<UnitId>,
        target: Option<UnitId>,
    ) -> (Option<UnitId>, Option<UnitId>) {
        let character = character.filter(|_| !self.front_character_notified);
        let target = target.filter(|_| !self.front_target_notified);
        self.front_character_notified |= character.is_some();
        self.front_target_notified |= target.is_some();
        (character, target)
    }

    pub(in crate::engine) fn received_with_shield(
        &self,
        victim: UnitId,
        actor: UnitId,
        key: u32,
    ) -> bool {
        self.group.recipients.iter().any(|&i| {
            let entry = &self.group.entries[i];
            entry.life.victim == victim && entry.shields.contains(&(actor, key))
        })
    }

    pub(in crate::engine) fn hit_modifier(&self, key: ModifierId) -> bool {
        self.group.modifiers.contains(&key) || self.completed && self.prior_modifiers.contains(&key)
    }

    pub(in crate::engine) fn hit_mark(
        &self,
        source: UnitId,
        key: ModifierId,
        follow_up: bool,
    ) -> bool {
        self.group.marks.contains(&(source, key, follow_up))
    }

    pub(in crate::engine) fn includes_follow_up(&self) -> bool {
        self.any_follow_up
    }

    /// 角色奖励和 AfterAttack 读取组末当时的分类，监听器追加的追击随后并入整次攻击。
    pub(in crate::engine) fn finish_follow_up(&mut self) -> bool {
        let hit = std::mem::take(&mut self.group.follow_up);
        self.any_follow_up |= hit;
        hit
    }

    fn receipts(&self) -> Vec<Receipt> {
        self.group
            .recipients
            .iter()
            .map(|&i| {
                let entry = &self.group.entries[i];
                Receipt {
                    victim: entry.life.victim,
                    damage: entry.damage,
                    blocked: entry.blocked,
                }
            })
            .collect()
    }

    fn next_group(&mut self) {
        self.finish_follow_up();
        for id in self.group.modifiers.drain(..) {
            self.prior_modifiers.record_once(id);
        }
        self.group.number += 1;
        self.group.primary = None;
        self.group.recipients.clear();
        self.group.entries.clear();
        self.group.marks.clear();
    }

    /// 动作结束后再复用存储。预留始终随当前命中或批次退出。
    pub(in crate::engine) fn clear_action(&mut self) {
        debug_assert!(self.depth == 0 && !self.in_segment && !self.finishing());
        self.next_group();
        self.group.number = 0;
        self.owner = None;
        self.snapshot = None;
        self.original_target = None;
        self.original_hit = false;
        self.completed = false;
        self.any_follow_up = false;
        self.opening_toughness_loss = 0.;
        self.group_super_breaks.clear();
        self.guard_candidate = None;
        self.guard = FrontGuard::Available;
        self.boundary = AttackBoundary::Action;
        self.targets.clear();
        self.responses.clear();
        self.hp_loss_targets.clear();
        self.announced_targets.clear();
        self.prior_modifiers.clear();
        self.front_character_notified = false;
        self.front_target_notified = false;
    }
}

impl<F> State<'_, F> {
    /// 只在当前收尾事件内开放附加的随机重选候选。失败时也收回。
    pub(in crate::engine) fn with_finish_targets<T>(
        &mut self,
        dispatch: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = self.attack.listener_targets.replace(Vec::new());
        let result = dispatch(self);
        self.attack.listener_targets = outer;
        result
    }

    /// 切换整个攻击帧。回到父帧时只向同一出手者的收尾重选开放监听器命中。
    pub(in crate::engine) fn with_attack_frame<T>(
        &mut self,
        frame: AttackFrame,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let listener = frame.boundary == AttackBoundary::Listener;
        let parent = std::mem::replace(&mut self.attack, frame);
        let result = run(self);
        let child = std::mem::replace(&mut self.attack, parent);
        if listener && self.attack.owner == child.owner {
            if let Some(extra) = &mut self.attack.listener_targets {
                for target in child.targets {
                    if !self.attack.targets.contains(&target) {
                        extra.record_once(target);
                    }
                }
            }
        }
        result
    }
}

impl DamageSettlement {
    /// 唯一的正式登记点。原命中在扣血时消费预留，资格和回放使用同一次首次确认判断。
    pub(super) fn confirm<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        credit: HitCredit,
        amount: f64,
    ) {
        let pending = credit.pending;
        let frame = &mut state.attack;
        debug_assert!(pending.belongs_to(frame) && pending.group == frame.group.number);
        let life = pending.life;
        let victim = life.victim;
        if frame.track_groups && pending.actor() != Some(victim) {
            frame.group.confirm(life);
        }
        if let Some(index) = credit.companion {
            state.companions.record(index, victim, amount);
        }
        if credit.primary {
            frame.group.primary = Some(victim);
            frame.original_hit |= frame.original_target == Some(victim);
        }
        for id in credit.modifiers {
            frame.group.modifiers.record_once(id);
        }
        for mark in credit.group_marks {
            frame.group.marks.record_once(mark);
        }
        // 独立轴没有单位攻击快照，沿用轴上的事件来源和标记。
        if let Some(snapshot) = &mut frame.snapshot {
            if count_hit(snapshot, &mut frame.targets, victim) {
                #[cfg(feature = "diagnostics")]
                if state.interval_trace && state.trace {
                    self.trace_target(state, pending.source, victim, credit.trace_position);
                }
                if let Some(status) = credit.entanglement.and_then(|r| r.get_mut(state)) {
                    status.add_stacks(1);
                }
            }
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn record_block(&mut self, actor: Source, life: DamageLife) {
        if self.attack.track_groups
            && (matches!(actor, Source::Axis(_))
                || self.damage_attack_snapshot(true).is_some() && actor.unit() == self.attack.owner)
        {
            self.attack.group.target(life).blocked = true;
        }
    }

    pub(super) fn record_follow_up(&mut self, actor: Source, ty: effects::HitType) {
        if !matches!(ty.original, AttackType::Dot | AttackType::TrueDamage)
            && ty.matches(AttackType::Insert)
            && self.attack.owner.map(Source::Unit) == Some(actor)
        {
            self.attack.group.follow_up = true;
        }
    }

    /// 结算额与受击资格分开写入。未获受击资格的生命也可先承接附伤或分摊。
    pub(super) fn record_damage_totals(
        &mut self,
        actor: Source,
        life: DamageLife,
        kind: HitKind,
        amount: f64,
    ) -> Result<(f64, bool), String> {
        let victim = life.victim;
        let mut target_total = amount;
        let in_attack = self.attack.snapshot.is_some()
            && self
                .attack
                .owner
                .zip(actor.unit())
                .is_some_and(|(owner, source)| {
                    let ally = self.units[owner].ally;
                    ally != self.units[victim].ally && ally == self.units[source].ally
                });
        let on_axis = matches!(actor, Source::Axis(i) if self.attack.axis == Some(i));
        // 逐目标计入同次攻击引爆的持续伤害，整次攻击排除持续伤害。真伤保留单笔读数。
        if (in_attack || on_axis) && !matches!(kind, HitKind::Attack(AttackType::TrueDamage)) {
            if self.attack.track_groups {
                let total = &mut self.attack.group.target(life).damage;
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

        Ok((target_total, joint))
    }
}
#[cfg(all(test, feature = "diagnostics"))]
impl AttackFrame {
    pub(super) fn original_hit(&self) -> bool {
        self.original_hit
    }

    pub(super) fn group_totals(&self) -> Vec<(UnitId, f64)> {
        self.receipts()
            .iter()
            .map(|r| (r.victim, r.damage))
            .collect()
    }

    /// 逐条检查尚未确认的生命和已承接的金额，排除只有前置响应的已撤销生命。
    pub(super) fn pending_totals(&self, batch: &DamageBatch) -> Vec<(DamageLife, f64)> {
        self.group
            .entries
            .iter()
            .enumerate()
            .filter(|(i, entry)| {
                !self.group.recipients.contains(i)
                    && batch.pending_hits().any(|p| p.life == entry.life)
            })
            .map(|(_, entry)| (entry.life, entry.damage))
            .collect()
    }
}
