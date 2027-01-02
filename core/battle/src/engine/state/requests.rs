//! 请求在入队时固定来源，施放在结算点暂时交出执行权。
use super::*;

/// 选敌规则与动作的支付方式相互独立。
#[derive(Clone, Copy, PartialEq)]
pub(in crate::engine) enum TargetPolicy {
    Normal,
    /// 沿用关联攻击的主目标，失效时重新执行本动作的选人计划。
    FromAttack,
    /// 出队时无法执行的额外回合改为给持有者添加状态。
    SaveTurn(ModifierId),
    /// 队伍和行动者在本次额外回合内使用的暂借资源。
    ElationTurn {
        source: UnitId,
        bonus: ElationTurnBonus,
    },
    /// 复用终结技原主目标，目标失效时重新选取。
    ReplayUltimate,
    /// 交权者获得的可插入额外回合，恢复选招时保留来源。
    AssistTurn,
    /// 接续已开始的攻击。同一执行者只保留一个续放回合，普通额外回合独立排队。
    ResumeTurn,
    /// 按召唤物实例合并尚未执行的续击，保留首次请求的队列位置。
    ResumeSummon,
    /// 同一反击在队列中去重，原攻击者失效时取消。
    Counter,
    /// 同一代反击按攻击实例去重，保留同一动作内的不同攻击。
    AllyCounter {
        attack: u64,
        on_invalid: CounterFallback,
    },
    /// 优先使用原主目标，缺失或失效时从当前可选敌人中等概率重选。
    EnemyOrRandom,
    /// 副本派生的额外战技可重选敌人，不能再次派生。
    ExtraSkillFromCopy,
}

#[derive(Clone)]
/// 完整动作结束后等待调度的插入请求。
pub(in crate::engine) struct Pending {
    /// 本场执行者索引或回放中的执行者 ID。
    pub(in crate::engine) actor: UnitId,
    /// 本次请求的调度方式。
    pub(in crate::engine) kind: RequestKind,
    pub(in crate::engine) summon: Option<timeline::SummonRequest>,
    /// 登记时选定的当前动作表槽位。未选招的额外回合留空，传统召唤轴使用自己的零号槽。
    pub(in crate::engine) action: Option<ActionId>,
    /// 登记时的主目标实例，可能已经退场。
    pub(in crate::engine) primary_target: Option<UnitId>,
    pub(in crate::engine) target_policy: TargetPolicy,
    pub(in crate::engine) origin: Option<Arc<InsertOrigin>>,
}

/// 一条请求独享入队时的身份和目标。恢复点只引用施放编号，脚本游标始终由调用者持有。
#[derive(Clone)]
pub(in crate::engine) struct InsertOrigin {
    pub(in crate::engine) requester: UnitLife,
    pub(in crate::engine) performer: Option<UnitLife>,
    pub(in crate::engine) selected: Option<UnitLife>,
    pub(in crate::engine) rescue: Option<u64>,
    pub(in crate::engine) arguments: Vec<(crate::variables::VariableId, f64)>,
    pub(in crate::engine) attacker: Option<UnitLife>,
    pub(in crate::engine) attack: Option<u64>,
    pub(in crate::engine) resume: Option<u64>,
    pub(in crate::engine) primary: Option<UnitLife>,
    pub(in crate::engine) targets: Arc<[UnitLife]>,
}

/// 施放交给脚本执行时，记录从当前子列表返回后是否还有攻击任务。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::engine) enum CastPosition {
    #[default]
    Outside,
    Body,
    IndependentTail,
}

#[derive(Clone, Default)]
pub(in crate::engine) struct CastContext {
    pub(in crate::engine) position: CastPosition,
    pub(in crate::engine) id: Option<u64>,
    pub(in crate::engine) insert: Option<Arc<InsertOrigin>>,
    pub(in crate::engine) skill: Option<SkillSnapshot>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 作用域和条件分支沿用施放身份。响应、独立攻击和未结束的命中段不能操作外层施放。
    pub(in crate::engine) fn checkpoint_cast(&self, actor: UnitId) -> Option<u64> {
        if self.cast.position == CastPosition::Outside
            || self.event_depth != 0
            || self.in_target_response()
            || self.action_caster() != Some(actor)
            || !self.cast_is_current()
            || !self.attack.owns_cast(actor)
            || self.joint_damage.is_some()
        {
            return None;
        }
        self.cast.id
    }

    pub(in crate::engine) fn capture_insert(
        &self,
        requester: UnitId,
        bound: Option<UnitId>,
    ) -> Arc<InsertOrigin> {
        let attack = self
            .attack
            .snapshot()
            .or_else(|| self.event.attack_snapshot());
        let skill = self
            .cast
            .skill
            .as_ref()
            .filter(|s| s.attack.is_some() && s.attack == attack.map(|a| a.id));
        let primary = bound
            .or_else(|| skill.and_then(|s| s.primary.map(UnitLife::id)))
            .or(self.attack.original_target())
            .or(self.bound_target());
        let saved = skill.and_then(|s| s.selected.clone());
        let targets = saved.unwrap_or_else(|| {
            primary
                .into_iter()
                .chain(
                    self.attack
                        .targets()
                        .iter()
                        .copied()
                        .filter(|&i| Some(i) != primary),
                )
                .map(|i| self.unit_life(i))
                .collect()
        });
        Arc::new(InsertOrigin {
            requester: self.unit_life(requester),
            performer: None,
            selected: None,
            rescue: None,
            arguments: vec![],
            primary: bound
                .map(|i| self.unit_life(i))
                .or_else(|| skill.and_then(|s| s.primary))
                .or_else(|| primary.map(|i| self.unit_life(i))),
            targets,
            resume: self.cast.id,
            attack: attack.map(|a| a.id),
            attacker: attack
                .and_then(|_| {
                    self.attack
                        .owner()
                        .or_else(|| self.event.source.and_then(Source::unit))
                })
                .map(|i| self.unit_life(i)),
        })
    }

    /// 同步执行整批插入。调用方的游标、选人、攻击和本次施放的保护名单只在返回时恢复一次。
    pub(in crate::engine) fn suspend_cast<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let action = self.current_action.take();
        let summon = self.current_summon.take();
        let cast = std::mem::take(&mut self.cast);
        let execution = std::mem::take(&mut self.execution);
        let scopes = std::mem::take(&mut self.dynamic_scopes);
        let targets = std::mem::take(&mut self.action_targets);
        let protected = std::mem::take(&mut self.protected_allies);
        let resisted = std::mem::take(&mut self.resisted_controls);
        let reselect = self.turns.take_reselection();
        let result = self.with_fresh_attack(run);
        self.turns.clear_reselection();
        if reselect {
            self.turns.request_reselection();
        }
        self.resisted_controls = resisted;
        self.protected_allies = protected;
        self.action_targets = targets;
        self.dynamic_scopes = scopes;
        self.execution = execution;
        self.cast = cast;
        self.current_summon = summon;
        self.current_action = action;
        result
    }
}
