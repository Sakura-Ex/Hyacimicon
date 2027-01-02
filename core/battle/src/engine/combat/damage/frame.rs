//! 攻击帧独占命中名单、累计值与分组。阶段回调和结算批次只持有 [`PendingHit`]。
//!
//! 已派发的前置响应和已结算的数值分别保留。预览从批次借用原命中，取消时直接丢弃预留。
//! 只有扣血路径可以消费预留，生成正式命中和组末受击资格。
use super::*;
use crate::engine::resolution_batch::BatchEntries;
use state::{AttackSnapshot, GroupSuperBreak};

mod finish;
mod responses;
mod scope;
pub(in crate::engine) use finish::AttackEnd;
pub(in crate::engine) use scope::{AttackRef, Attacks};

/// 帧的归属在创建时确定。手动标记只结束一组，保留原来的归属。
#[derive(Clone, Default, PartialEq, Eq)]
enum AttackBoundary {
    #[default]
    Action,
    Instance,
    /// 监听器中的普通伤害独立记录目标，完整攻击由显式实例负责收尾。
    Listener,
}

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
    source: HitSource,
    life: UnitLife,
}

impl PendingHit {
    pub(super) fn life(&self) -> UnitLife {
        self.life
    }

    pub(super) fn actor(&self) -> Option<UnitId> {
        self.source.actor().unit()
    }

    pub(super) fn source(&self) -> Source {
        self.source.event()
    }

    pub(super) fn binding(&self) -> HitSource {
        self.source
    }

    pub(super) fn belongs_to(&self, frame: &AttackFrame) -> bool {
        frame.key() == Some(self.attack)
    }
}

/// 组内在首次确认前按生命区分。已经确认的单位保留本组受击资格、顺序和累计。
#[derive(Clone)]
struct GroupTarget {
    life: UnitLife,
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
    fn index(&mut self, life: UnitLife) -> usize {
        if let Some(i) = self.entries.iter().enumerate().position(|(i, entry)| {
            entry.life == life || (entry.life.id() == life.id() && self.recipients.contains(&i))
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

    fn target(&mut self, life: UnitLife) -> &mut GroupTarget {
        let index = self.index(life);
        &mut self.entries[index]
    }

    fn confirm(&mut self, life: UnitLife) {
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

/// 开始时同时固定监听主体和伤害来源。切换付款者或监听者时，原帧仍沿用出手身份。
#[derive(Clone, Copy)]
struct UnitAttack {
    life: UnitLife,
    started_alive: bool,
    identity: effects::AttackIdentity,
    snapshot: AttackSnapshot,
    phase: AttackPhase,
}

/// 组末回调开始前先认领本组。回调中的附伤仍计入本组，受击通知结束后才可接续新组。
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttackPhase {
    Group,
    ClosingGroup,
    BetweenGroups,
    Completed,
}

impl UnitAttack {
    /// 手动标记后，实际确认的新命中和已登记的组末转化需要自己的组末结算。
    fn commit_to_group(&mut self) {
        if self.phase == AttackPhase::BetweenGroups {
            self.phase = AttackPhase::Group;
        }
    }
}

/// 嵌套攻击整帧切换。计数器按整场分配，命中与实际损血分别去重。
#[derive(Clone, Default)]
pub(in crate::engine) struct AttackFrame {
    unit: Option<UnitAttack>,
    axis: Option<usize>,
    track_groups: bool,
    group: HitGroup,
    /// 整次攻击只按单位计数。首次前置响应在直接命中确认前按生命去重。
    targets: Vec<UnitId>,
    /// 与 targets 同序。命中计数按编号去重，延后执行的插入绑定首次命中的生命。
    target_lives: Vec<UnitLife>,
    responses: Vec<(UnitLife, BattleEvent)>,
    hp_loss_targets: Vec<UnitId>,
    prior_modifiers: Vec<ModifierId>,
    any_follow_up: bool,
    original_target: Option<UnitLife>,
    original_hit: bool,
    opening_toughness_loss: f64,
    in_segment: bool,
    front_character_notified: bool,
    front_target_notified: bool,
    owner: Option<UnitId>,
    depth: u32,
    /// 按首次可转化的削韧顺序记录，每次攻击组收尾时取走。
    group_super_breaks: Vec<GroupSuperBreak>,
    /// 此帧由施放者的搭档执行。后续段仅在原出手实例仍可行动时继续。
    linked: bool,
    boundary: AttackBoundary,
    /// 动作直接攻击已通知的目标。实际受击前可能退场，故与命中名单分开。
    announced_targets: Vec<UnitId>,
    /// 逐人展开选人组时保留最低生命比例候选。独立攻击使用自己的名单。
    guard_candidate: Option<UnitId>,
    guard: FrontGuard,
    /// 收尾事件期间，仅攻击者的随机重选可以使用自己在监听器中新增的目标。
    listener_targets: Option<Vec<UnitId>>,
}

impl AttackFrame {
    fn new(track_groups: bool) -> Self {
        Self {
            track_groups,
            ..Self::default()
        }
    }

    fn key(&self) -> Option<AttackKey> {
        self.axis
            .map(AttackKey::Axis)
            .or_else(|| Some(AttackKey::Unit(self.owner?, self.unit?.snapshot.id)))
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

    pub(super) fn completed(&self) -> bool {
        self.unit
            .is_some_and(|unit| unit.phase == AttackPhase::Completed)
    }

    /// 主动作拥有连击的各个选段。独立攻击和响应各自收尾。
    pub(in crate::engine) fn owns_cast(&self, actor: UnitId) -> bool {
        self.boundary == AttackBoundary::Action && self.is_current(actor, 0) && !self.finishing()
    }

    pub(in crate::engine) fn listener(&self) -> bool {
        self.boundary == AttackBoundary::Listener
    }

    /// 动作可在最后一次手动收组后、纯资源和状态尾段前交还攻击帧。
    pub(in crate::engine) fn between_groups(&self) -> bool {
        self.boundary == AttackBoundary::Action
            && self
                .unit
                .is_some_and(|unit| unit.phase == AttackPhase::BetweenGroups)
    }

    pub(in crate::engine) fn guard_candidate(&self) -> Option<UnitId> {
        self.guard_candidate
    }

    pub(super) fn guard_offered(&self) -> bool {
        !matches!(self.guard, FrontGuard::Available)
    }

    pub(super) fn guards(&self, victim: UnitId) -> bool {
        matches!(self.guard, FrontGuard::Accepted(i) if i == victim)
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
        if self.completed() {
            self.original_target().filter(|_| self.original_hit)
        } else {
            self.group.primary
        }
    }

    pub(in crate::engine) fn is_current(&self, actor: UnitId, depth: u32) -> bool {
        self.depth == depth && self.owner == Some(actor)
    }

    pub(in crate::engine) fn snapshot(&self) -> Option<AttackSnapshot> {
        self.unit.map(|u| u.snapshot)
    }

    pub(in crate::engine) fn identity(&self) -> Option<effects::AttackIdentity> {
        self.unit.map(|u| u.identity)
    }

    pub(in crate::engine) fn targets(&self) -> &[UnitId] {
        &self.targets
    }

    pub(in crate::engine) fn original_target(&self) -> Option<UnitId> {
        self.original_target.map(UnitLife::id)
    }

    pub(in crate::engine) fn original_life(&self) -> Option<UnitLife> {
        self.original_target
    }

    pub(in crate::engine) fn attacker_life(&self) -> Option<UnitLife> {
        self.unit.map(|unit| unit.life)
    }

    pub(in crate::engine) fn target_lives(&self) -> &[UnitLife] {
        &self.target_lives
    }

    /// 只读投影已登记且仍有效的原命中。受击回调不传当前击，伤害预览才传入。
    pub(super) fn preview(
        &self,
        batch: &DamageBatch,
        current: Option<&PendingHit>,
    ) -> Option<(AttackSnapshot, Vec<UnitId>)> {
        let mut snapshot = self.snapshot()?;
        let mut targets = self.targets.clone();
        for pending in batch.pending_hits().chain(current) {
            if pending.belongs_to(self) {
                count_hit(&mut snapshot, &mut targets, pending.life.id());
            }
        }
        Some((snapshot, targets))
    }

    /// 同次攻击中，同一生命首次派发的事件由重入命中和后续组共用。
    fn claim_response(&mut self, pending: &PendingHit, event: BattleEvent) -> bool {
        !self.targets.contains(&pending.life.id())
            && self.responses.record_once((pending.life, event))
    }

    pub(in crate::engine) fn received_with_shield(
        &self,
        victim: UnitId,
        actor: UnitId,
        key: u32,
    ) -> bool {
        self.group.recipients.iter().any(|&i| {
            let entry = &self.group.entries[i];
            entry.life.id() == victim && entry.shields.contains(&(actor, key))
        })
    }

    pub(in crate::engine) fn hit_modifier(&self, key: ModifierId) -> bool {
        self.group.modifiers.contains(&key)
            || self.completed() && self.prior_modifiers.contains(&key)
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

    fn receipts(&self) -> Vec<Receipt> {
        self.group
            .recipients
            .iter()
            .map(|&i| {
                let entry = &self.group.entries[i];
                Receipt {
                    victim: entry.life.id(),
                    damage: entry.damage,
                    blocked: entry.blocked,
                }
            })
            .collect()
    }

    fn finish_follow_up(&mut self) -> bool {
        let hit = std::mem::take(&mut self.group.follow_up);
        self.any_follow_up |= hit;
        hit
    }

    fn next_group(&mut self) {
        if let Some(unit) = &mut self.unit {
            debug_assert!(unit.phase == AttackPhase::ClosingGroup);
            unit.phase = AttackPhase::BetweenGroups;
        }
        self.finish_follow_up();
        for id in self.group.modifiers.drain(..) {
            self.prior_modifiers.record_once(id);
        }
        self.group.number += 1;
        self.reset_group();
    }

    fn reset_group(&mut self) {
        self.group.follow_up = false;
        self.group.modifiers.clear();
        self.group.primary = None;
        self.group.recipients.clear();
        self.group.entries.clear();
        self.group.marks.clear();
    }
}

impl<F> State<'_, F> {
    /// 只在当前收尾事件内开放附加的随机重选候选。失败时也收回。
    pub(in crate::engine) fn with_finish_targets<T>(
        &mut self,
        dispatch: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = self
            .attack
            .active_mut()
            .listener_targets
            .replace(Vec::new());
        let result = dispatch(self);
        self.attack.active_mut().listener_targets = outer;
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
        let frame = state.attack.active_mut();
        debug_assert!(pending.belongs_to(frame) && pending.group == frame.group.number);
        let life = pending.life;
        let victim = life.id();
        if frame.track_groups && pending.actor() != Some(victim) {
            frame.group.confirm(life);
        }
        if let Some(index) = credit.companion {
            state.companions.record(index, victim, amount);
        }
        if credit.primary {
            frame.group.primary = Some(victim);
            frame.original_hit |= frame.original_target == Some(life);
        }
        for id in credit.modifiers {
            frame.group.modifiers.record_once(id);
        }
        for mark in credit.group_marks {
            frame.group.marks.record_once(mark);
        }
        // 独立轴没有单位攻击快照，沿用轴上的事件来源和标记。
        if let Some(unit) = &mut frame.unit {
            unit.commit_to_group();
            if count_hit(&mut unit.snapshot, &mut frame.targets, victim) {
                frame.target_lives.push(life);
                #[cfg(feature = "diagnostics")]
                if state.interval_trace && state.trace {
                    self.trace_target(state, pending.source(), victim, credit.trace_position);
                }
                if let Some(original) = credit.entanglement {
                    original.stack_entanglement(state);
                }
            }
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn record_block(&mut self, actor: Source, life: UnitLife) {
        if self.attack.track_groups
            && (matches!(actor, Source::Axis(_))
                || self.damage_attack_snapshot(true).is_some() && actor.unit() == self.attack.owner)
        {
            self.attack.active_mut().group.target(life).blocked = true;
        }
    }

    pub(super) fn record_follow_up(&mut self, actor: Source, ty: effects::HitType) {
        if !matches!(ty.original, AttackType::Dot | AttackType::TrueDamage)
            && ty.matches(AttackType::Insert)
            && self.attack.owner.map(Source::Unit) == Some(actor)
        {
            self.attack.active_mut().group.follow_up = true;
        }
    }

    /// 结算额与受击资格分开写入。未获受击资格的生命也可先承接附伤或分摊。
    pub(super) fn record_damage_totals(
        &mut self,
        actor: Option<Source>,
        life: UnitLife,
        kind: HitKind,
        amount: f64,
    ) -> Result<(f64, bool), String> {
        let victim = life.id();
        let mut target_total = amount;
        let in_attack = self.attack.unit.is_some()
            && self
                .attack
                .owner
                .zip(actor.and_then(Source::unit))
                .is_some_and(|(owner, source)| {
                    let ally = self.units[owner].ally;
                    ally != self.units[victim].ally && ally == self.units[source].ally
                });
        let on_axis = matches!(actor, Some(Source::Axis(i)) if self.attack.axis == Some(i));
        // 逐目标计入同次攻击引爆的持续伤害，整次攻击排除持续伤害。真伤保留单笔读数。
        if (in_attack || on_axis) && !matches!(kind, HitKind::Attack(AttackType::TrueDamage)) {
            if self.attack.track_groups {
                let total = &mut self.attack.active_mut().group.target(life).damage;
                *total = finite(*total + amount, "target attack damage")?;
                target_total = *total;
            }
            if !matches!(kind, HitKind::Attack(AttackType::Dot)) {
                if let Some(unit) = &mut self.attack.active_mut().unit {
                    unit.snapshot.damage_total += amount;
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
    pub(super) fn pending_totals(&self, batch: &DamageBatch) -> Vec<(UnitLife, f64)> {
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

impl<F: DamageFormula> State<'_, F> {
    /// 活着出手须保持存活。亡语和反伤可由已倒下的原生命发起。
    pub(in crate::engine) fn attack_source_current(&self) -> bool {
        self.attack.unit.is_none_or(|unit| {
            unit.life.same_life(self) && (!unit.started_alive || self.units[unit.life.id()].alive())
        })
    }
}
