//! 从一个 [`Effect`] 读取选人、攻击边界和子效果。分类只借用声明，保留表达式的求值时点。
//!
//! [`Effect::semantics`] 穷尽匹配所有效果。建场时按子效果的目标绑定分析整招，执行时
//! 只为当前节点绑定目标，攻击开始时沿剩余效果预告。声明检查和攻击收尾还需看到静态零次循环的子效果。
use super::{
    AttackType, BounceSelection, Condition, Effect, EnemyTargetSelection, Expression,
    FinalFormulaType, Mechanics, ModifierOptions, Resource, ResourceOperation, Target, TargetArea,
    TargetSelection, TargetSide,
};

/// 循环边保存表达式，静态分析只识别常量，执行器进入循环时才读取次数。
#[derive(Clone, Copy)]
pub(crate) enum RepeatRule<'a> {
    Count(&'a Expression),
    While(&'a Condition, Option<&'a Expression>),
}

impl RepeatRule<'_> {
    fn skips_body(self) -> bool {
        matches!(
            self,
            Self::Count(Expression::Constant { value: 0. })
                | Self::While(_, Some(Expression::Constant { value: 0. }))
        )
    }
}

/// 列表在父节点中的位置。即使分支为空，声明仍须检查条件或循环上限。
#[derive(Clone, Copy)]
pub(crate) enum BranchRole<'a> {
    Body,
    Optional,
    Conditional(&'a Condition),
    Otherwise,
    Selected,
    Filtered(&'a Condition),
    Empty,
    Success,
    Resisted,
    Failure,
    ResourceResult,
    DirectOperation,
    OutcomeEach,
    OutcomeComplete,
    Opening,
    Linked,
    Repeat(RepeatRule<'a>),
}

#[derive(Clone, Copy)]
pub(crate) struct EffectEdge<'a> {
    pub(crate) role: BranchRole<'a>,
    pub(crate) effects: &'a [Effect],
}

/// 一个节点对外层动作的作用。内层列表沿用声明顺序，由各查询决定何时进入。
#[derive(Clone, Copy)]
pub(crate) enum EffectSemantics<'a> {
    /// 无需选敌、支援或延续攻击帧的叶节点。
    Other,
    Preparation,
    /// 选队员仅为子列表绑定上下文。重选敌人时没有子列表，后续效果改用新的敌方中心。
    TurnSelection(Option<&'a [Effect]>),
    Support(Target),
    /// 资源定位决定结果列表沿用当前绑定，还是为接收者建立独立的目标作用域。
    ResourceResult(&'a Resource, &'a [Effect]),
    /// 增加笑点可同步执行压轴奖励。通用资源操作还持有自己的结果列表。
    PunchlineGain(Option<&'a [Effect]>),
    /// 目标来自当前选区时，可以与同批接收者一起登记就绪顺序。
    Advance(Target),
    /// 状态接收者同时参与支援与选敌。带选项时，结果分支绑定到接收者。
    Modifier(Target, Option<&'a ModifierOptions>),
    /// 引用一个目标，只在本节点使用。
    Reference(Target),
    /// 按名挂载或解除时同步执行能力定义中的任务，可继续向当前攻击提交命中。
    AbilityCallback(Target),
    Chance(Target, &'a [Effect]),

    Direct(Target),
    /// 已知直接落点，等面板提供者通过在场检查后再选敌。
    Borrowed(Target),
    /// 零段攻击仍建帧，没有可预告的落点。
    ZeroHits,
    PerformerSequence,
    SplitAttack,
    DotAttack(Target),
    /// 附伤与衍生伤害沿用当前攻击帧，命中全场时可作为群攻战技。
    Additional(Target),
    /// 削韧、击破与其他附伤延续攻击帧，单独出现时不算群攻战技。
    Contribution(Target),
    /// 组末标记、零段削韧和同步联动保留当前帧。
    ContinueFrame,
    /// 按即时持续伤害结算，公式和固定倍率共用选敌与攻击边界。
    InstantDot(Target),
    /// 独立结算，参与选敌，允许外层攻击先收尾。
    Independent(Target),

    Segment(&'a [Effect]),
    Instance(&'a [Effect]),
    /// 联合范围共享逐目标金额，子效果各自决定是否建立独立攻击。
    Joint(&'a [Effect]),
    Linked(&'a [Effect]),
    Bounce(BounceSelection, &'a [Effect]),
    Volley {
        count: &'a Expression,
        opening: &'a [Effect],
        effects: &'a [Effect],
    },
    Selection {
        selection: &'a TargetSelection,
        effects: &'a [Effect],
        /// 过滤条件与空名单分支一起声明。即使空分支没有任务，仍要等执行时确认名单。
        filter: Option<(&'a Condition, &'a [Effect])>,
    },
    Enemies(EnemyTargetSelection, &'a [Effect]),
    ScoredEnemy {
        manual: bool,
        effects: &'a [Effect],
    },
    Conditional(&'a Condition, &'a [Effect], &'a [Effect]),
    NamedTarget(&'a [Effect], &'a [Effect]),
    /// 重绑当前目标，空集分支仍使用外层目标。
    Retarget(&'a [Effect], &'a [Effect]),
    Repeat(RepeatRule<'a>, &'a [Effect]),
    /// 条件允许时在当前绑定下执行，跳过时保留原主目标。
    OptionalSequence(&'a [Effect]),
    Sequence(&'a [Effect]),
    /// 直接操作沿用当前绑定，逐笔回调另行绑定接收者，完成回调恢复外层绑定。
    WithResult(&'a Effect, &'a [Effect], &'a [Effect]),
}

/// 节点与当前攻击的关系。收尾、监听器开帧和命中预告共用这份判定。
enum AttackUse {
    /// 无需当前帧，独立攻击也由自己的帧收尾。
    Separate,
    /// 顺序、分支和循环取决于同步子任务。
    Children,
    /// 读取或更新当前帧，等待本节点返回。
    Continue,
    /// 可开启隐式攻击。已知直击落点时，开帧前就能读到它。
    Start { direct: Option<Target> },
}

mod targets;
pub(crate) use targets::{ActionTargets, EnemyTargets};

#[cfg(test)]
mod tests;

impl Effect {
    /// 同一条任务链允许执行的最大嵌套层数。静态选敌与攻击收尾遵循执行器的上限。
    pub(crate) const MAX_DEPTH: u32 = 64;
    /// 回合内暂停选人的分段标记。实际选择留给当前决策窗口。
    pub(crate) fn is_turn_selection(&self) -> bool {
        matches!(self.semantics(), EffectSemantics::TurnSelection(_))
    }

    /// 顶层手动评分选敌会为终结技开启独立选敌窗口。
    pub(crate) fn is_manual_segment(&self) -> bool {
        matches!(
            self.semantics(),
            EffectSemantics::ScoredEnemy { manual: true, .. }
        )
    }

    /// 读取当前节点的静态语义。新增效果时在这里确定目标、攻击归属与子列表。
    #[inline]
    pub(crate) fn semantics(&self) -> EffectSemantics<'_> {
        use Effect::*;
        use EffectSemantics as S;
        match self {
            WithResult {
                effect,
                on_each,
                on_complete,
            }
            | WithCommittedHit {
                effect,
                on_each,
                on_complete,
            } => S::WithResult(effect, on_each, on_complete),
            Damage { hits: 0, .. }
            | DynamicDamage { hits: 0, .. }
            | DynamicElementalDamage { hits: 0, .. } => S::ZeroHits,
            PerformerSequence => S::PerformerSequence,
            FormulaDamage {
                attack_type: AttackType::Dot,
                can_crit: false,
                final_formula: FinalFormulaType::Default,
                target,
                ..
            }
            | DynamicInstantDot { target, .. }
            | InstantDot { target, .. } => S::InstantDot(*target),
            Damage { target, .. }
            | DynamicDamage { target, .. }
            | DynamicElementalDamage { target, .. }
            | DynamicElationDamage {
                source: None,
                additional: false,
                target,
                ..
            }
            | FormulaDamage { target, .. }
            | ElementalDamage { target, .. }
            | ElationDamage { target, .. }
            | TraitDamage { target, .. }
            | FixedDamage { target }
            | MaxHpTrueDamage { target, .. } => S::Direct(*target),
            PerformerArea { .. } => S::Direct(Target::AllEnemies),
            DynamicElationDamage {
                source: Some(_),
                additional: false,
                target,
                ..
            }
            | ElationDamageBy {
                additional: false,
                target,
                ..
            }
            | ElementalDamageBy { target, .. } => S::Borrowed(*target),
            DynamicSplitElationDamage { .. } | SplitElationDamage { .. } => S::SplitAttack,
            DotAttack { target, .. } => S::DotAttack(*target),

            AdditionalDamage { target, .. }
            | AdditionalDamageBy { target, .. }
            | DerivedDamage { target, .. } => S::Additional(*target),
            CriticalAdditionalDamage { .. } => S::Contribution(Target::ContextTarget),
            AttackFinish
            | DynamicElementalToughness { hits: 0, .. }
            | EmanatorDamage { .. }
            | Linked { .. } => S::ContinueFrame,
            DynamicElationDamage {
                additional: true,
                target,
                ..
            }
            | ElationDamageBy {
                additional: true,
                target,
                ..
            }
            | ElationAdditionalDamage { target, .. }
            | AdditionalBreakDamage { target, .. }
            | AdditionalBreakDamageBy { target, .. }
            | Toughness { target, .. }
            | DynamicToughness { target, .. }
            | ElementalToughnessOnly { target, .. }
            | DynamicElementalToughness { target, .. }
            | FixedElementalToughness { target, .. }
            | ElementalToughness { target, .. }
            | ImaginaryToughness { target, .. } => S::Contribution(*target),
            SplitMomentDamage { .. } => S::Independent(Target::AllEnemies),
            TrueDamage { target, .. }
            | TriggerBreak { target, .. }
            | ReduceToughnessRatio { target, .. }
            | ExtendDot { target, .. }
            | Detonate { target, .. }
            | DetonateRandom { target, .. } => S::Independent(*target),

            MakeTargetReady { target }
            | SetActionDistance { target, .. }
            | Advance { target, .. }
            | AdvanceAxes { target, .. }
            | AdvanceWithSummons { target, .. }
            | AdvanceByTurn { target, .. } => S::Advance(*target),
            GainPunchlines { .. } | GainDynamicPunchlines { .. } => S::PunchlineGain(None),
            ChangeResource {
                resource: Resource::Punchlines,
                operation: ResourceOperation::Add | ResourceOperation::Set,
                on_result,
                ..
            } => S::PunchlineGain(Some(on_result)),
            ChangeResource {
                resource,
                on_result,
                ..
            } => S::ResourceResult(resource, on_result),
            TeamShield { .. } => S::Support(Target::AllAllies),
            Heal { target, .. }
            | DynamicHeal { target, .. }
            | HealBy { target, .. }
            | Shield { target, .. }
            | LayeredShield { target, .. }
            | Dispel { target, .. }
            | DispelLatest { target, .. }
            | DispelMatching { target, .. }
            | DispelWith { target, .. }
            | Energy { target, .. }
            | DynamicEnergy { target, .. }
            | TaggedEnergy { target, .. }
            | RegenerateEnergy { target, .. }
            | UltimateResource { target, .. }
            | ActivateUltimate { target }
            | FillUltimate { target }
            | Speed { target, .. }
            | SetNextTurnDistance { target, .. }
            | AdvanceNext { target, .. } => S::Support(*target),
            AddModifier { target, .. } => S::Modifier(*target, None),
            ApplyModifier {
                target, options, ..
            } => S::Modifier(*target, Some(options)),
            AddAbility { target, .. } | RemoveAbility { target, .. } => S::AbilityCallback(*target),
            BindNamedTarget { target, .. }
            | ClearShieldLayers { target, .. }
            | RemoveDots { target }
            | SetHiddenWeakness { target, .. }
            | ExitBreakState { target }
            | ResetToughness { target, .. }
            | ResetToughnessBars { target } => S::Reference(*target),
            Chance {
                target, effects, ..
            } => S::Chance(*target, effects),

            AttackInstance { effects } => S::Instance(effects),
            AttackSegment { effects } => S::Segment(effects),
            JointAttack { effects } => S::Joint(effects),
            LinkedAttackInstance { effects, .. } => S::Linked(effects),
            DynamicBounce {
                selection, effects, ..
            } => S::Bounce(*selection, effects),
            PreselectedVolley {
                count,
                opening,
                effects,
            } => S::Volley {
                count,
                opening,
                effects,
            },
            CaptureSkillTargets { selection, .. } => S::Selection {
                selection,
                effects: &[],
                filter: None,
            },
            WithTargets { selection, effects } => S::Selection {
                selection,
                effects,
                filter: None,
            },
            WithFilteredTargets {
                selection,
                effects,
                empty_effects,
                condition,
            } => S::Selection {
                selection,
                effects,
                filter: Some((condition, empty_effects)),
            },
            WithEnemyTargets { selection, effects } => S::Enemies(*selection, effects),
            WithScoredEnemy {
                manual, effects, ..
            } => S::ScoredEnemy {
                manual: *manual,
                effects,
            },
            Conditional {
                then_effects,
                else_effects,
                condition,
            } => S::Conditional(condition, then_effects, else_effects),
            WithNamedTarget {
                effects,
                empty_effects,
                ..
            } => S::NamedTarget(effects, empty_effects),
            RetargetAttackRandom {
                effects,
                empty_effects,
            } => S::Retarget(effects, empty_effects),
            PrepareSkill { .. } => S::Preparation,
            ChoosePartyMember { effects } => S::TurnSelection(Some(effects)),
            SelectNextEnemy { .. } => S::TurnSelection(None),
            ForEachAttackTarget { effects }
            | SummonEnemyWith {
                on_created: effects,
                ..
            } => S::Retarget(effects, &[]),
            RepeatWhile {
                condition,
                max_count,
                effects,
            } => S::Repeat(RepeatRule::While(condition, max_count.as_ref()), effects),
            Repeat { count, effects } => S::Repeat(RepeatRule::Count(count), effects),
            WithDynamicScope { effects, .. }
            | DeferDeathSettlement { effects }
            | AtHitEnd { effects, .. }
            | WithDamageTag { effects, .. }
            | WithAttackTypeAlias { effects, .. } => S::Sequence(effects),
            DynamicChance { effects, .. }
            | Limited { effects, .. }
            | WithAttachedAbility { effects, .. }
            | RequestCounterOnAllyAttacked {
                on_queued: effects, ..
            }
            | RequestFrontCounterOnAllyAttacked {
                on_queued: effects, ..
            } => S::OptionalSequence(effects),

            PendingTask { .. }
            | GuardAttackTarget
            | EventSourceTrueDamage { .. }
            | TransferModifier { .. }
            | RedistributeModifier { .. }
            | PreventDeathHeal { .. }
            | PreventDeathByHealer { .. }
            | PreventDeathHealBeforeDispel { .. }
            | PreventDeathHealPoints { .. }
            | AvertDeath { .. }
            | OpenDeathWindow
            | CloseDeathWindow
            | DeploySingleUseSummon { .. }
            | ResumeSummon
            | DismissSummon
            | ControlSummon { .. }
            | SpendPunchlines { .. }
            | ExtraMoment { .. }
            | GiveBanger { .. }
            | RequestElation { .. }
            | ReplayUltimateOrExtraTurn
            | CopyAction
            | GainBanger { .. }
            | BoostMomentSpeed { .. }
            | AdvanceMoment { .. }
            | ShareHp { .. }
            | SummonEnemy { .. }
            | SummonFirstAvailableEnemy { .. }
            | SummonEnemyAt { .. }
            | SummonMemosprite { .. }
            | SummonMemospriteAtHp { .. }
            | DismissMemosprite { .. }
            | RandomInteger { .. }
            | SuspendEnemyActions { .. }
            | SuspendCycleCountdown { .. }
            | SetScopedDynamicValue { .. }
            | ReleaseNamedTarget { .. }
            | ImplantRandomWeakness { .. }
            | AddModifierStacks { .. }
            | RevokeModifier { .. }
            | RemoveModifier { .. }
            | RemoveSelfModifier
            | SetSharedPhaseThreshold { .. }
            | SetSharedPhase { .. }
            | ScheduleEvent { .. }
            | AdvanceEvent { .. }
            | TransferEvent { .. }
            | RetireEvent { .. }
            | SetTimer { .. }
            | SetTimerSpeed { .. }
            | ActImmediately
            | TrackAttributePeak { .. }
            | SetLocalVariable { .. }
            | SetModifierDynamicValue { .. }
            | SetModifierDynamicValueIfDefined { .. }
            | SetDynamicValue { .. }
            | SetEnemyFormation { .. }
            | SkillPoints { .. }
            | TeamSkillPoints { .. }
            | SkillPointCapacity { .. }
            | RecoverSkillPoints { .. }
            | RefillSkillPoints { .. }
            | RestoreEventHp { .. }
            | RestoreEventHpPoints { .. }
            | PreventFormDeath { .. }
            | ResetHpLoss { .. }
            | ForceDefeatSelf
            | SetHpFraction { .. }
            | ConsumeHp { .. }
            | SetMemospriteHp { .. }
            | SupplyMemospriteHp { .. }
            | ContinueTurn
            | Request { .. }
            | CancelUltimate { .. }
            | RequestExtraSkillFromCopy
            | RequestExtraTurn { .. }
            | RequestExtraTurnOrSave { .. }
            | RequestElationTurn { .. }
            | RequestOrdered { .. }
            | CancelOrdered { .. }
            | RequestAreaSkill { .. }
            | RequestAttackInsert { .. }
            | ResolveAttackInserts
            | RequestUniqueFollowUp { .. }
            | RequestLinkedFollowUp { .. }
            | RequestFollowUpOnAllyAttack { .. }
            | RequestFollowUpOnOwnAttack { .. }
            | RequestReactiveFollowUp { .. }
            | RequestCounter { .. }
            | RequestDeathRattle { .. }
            | RequestUntargetedDeathRattle { .. } => S::Other,
        }
    }

    /// 手动收组后，只有剩余任务都能脱离当前攻击执行，动作才可先交付完整攻击。
    /// 只查同步回调是否可能进入。条件、循环次数、能力任务和随机流留给执行器。
    pub(crate) fn can_follow_attack(&self, rules: &Mechanics) -> bool {
        fn separate(effect: &Effect, rules: &Mechanics, depth: u32) -> bool {
            if depth >= Effect::MAX_DEPTH {
                return false;
            }
            let node = effect.semantics();
            if let EffectSemantics::WithResult(direct, each, complete) = node {
                return direct.outcome_kind().is_some()
                    && separate(direct, rules, depth)
                    && each
                        .iter()
                        .chain(complete)
                        .all(|child| separate(child, rules, depth + 1));
            }
            match node.attack_use() {
                AttackUse::Separate => true,
                AttackUse::Continue | AttackUse::Start { .. } => false,
                AttackUse::Children => {
                    // 压轴奖励来自场景配置，可能在结果列表之前同步命中。
                    let reward = matches!(node, EffectSemantics::PunchlineGain(_))
                        && rules.finale.as_ref().is_some_and(|f| f.reward.is_some());
                    !reward
                        && node
                            .children()
                            .flatten()
                            .all(|e| separate(e, rules, depth + 1))
                }
            }
        }
        separate(self, rules, 0)
    }
}

impl<'a> EffectSemantics<'a> {
    /// 穷尽列出静态边。动态能力按定义登记一次，避免递归展开循环引用。
    pub(crate) fn edges(self) -> impl Iterator<Item = EffectEdge<'a>> {
        use BranchRole as R;
        let edge = |role, effects| Some(EffectEdge { role, effects });
        let (first, second, third) = match self {
            Self::WithResult(effect, each, complete) => (
                edge(R::DirectOperation, std::slice::from_ref(effect)),
                edge(R::OutcomeEach, each),
                edge(R::OutcomeComplete, complete),
            ),
            Self::Sequence(body)
            | Self::Instance(body)
            | Self::Segment(body)
            | Self::Joint(body) => (edge(R::Body, body), None, None),
            Self::Linked(body) => (edge(R::Linked, body), None, None),
            Self::OptionalSequence(body) | Self::Chance(Target::ContextTarget, body) => {
                (edge(R::Optional, body), None, None)
            }
            Self::Repeat(rule, body) => (edge(R::Repeat(rule), body), None, None),
            Self::ResourceResult(_, body) | Self::PunchlineGain(Some(body)) => {
                (edge(R::ResourceResult, body), None, None)
            }
            Self::Chance(_, body)
            | Self::TurnSelection(Some(body))
            | Self::Bounce(_, body)
            | Self::Enemies(_, body)
            | Self::ScoredEnemy { effects: body, .. }
            | Self::Selection {
                effects: body,
                filter: None,
                ..
            } => (edge(R::Selected, body), None, None),
            Self::Conditional(condition, yes, no) => (
                edge(R::Conditional(condition), yes),
                edge(R::Otherwise, no),
                None,
            ),
            Self::Selection {
                effects,
                filter: Some((condition, empty)),
                ..
            } => (
                edge(R::Filtered(condition), effects),
                edge(R::Empty, empty),
                None,
            ),
            Self::NamedTarget(body, empty) | Self::Retarget(body, empty) => {
                (edge(R::Selected, body), edge(R::Empty, empty), None)
            }
            Self::Volley {
                opening, effects, ..
            } => (edge(R::Opening, opening), edge(R::Selected, effects), None),
            Self::Modifier(_, Some(options)) => (
                edge(R::Success, &options.on_success),
                edge(R::Resisted, &options.on_resisted),
                edge(R::Failure, &options.on_failure),
            ),
            Self::Other
            | Self::Preparation
            | Self::TurnSelection(None)
            | Self::PunchlineGain(None)
            | Self::Support(_)
            | Self::Advance(_)
            | Self::Modifier(_, None)
            | Self::Reference(_)
            | Self::AbilityCallback(_)
            | Self::Direct(_)
            | Self::Borrowed(_)
            | Self::ZeroHits
            | Self::PerformerSequence
            | Self::SplitAttack
            | Self::DotAttack(_)
            | Self::Additional(_)
            | Self::Contribution(_)
            | Self::ContinueFrame
            | Self::InstantDot(_)
            | Self::Independent(_) => (None, None, None),
        };
        [first, second, third].into_iter().flatten()
    }

    /// 攻击收尾依赖声明中的全部命中，包括静态零次循环的子效果。
    pub(crate) fn children(self) -> impl Iterator<Item = &'a [Effect]> {
        self.edges()
            .map(|edge| edge.effects)
            .filter(|items| !items.is_empty())
    }

    /// 返回新增状态的接收者。光环与移除状态的目标资格不同。
    pub(crate) fn added_modifier_target(self) -> Option<Target> {
        match self {
            Self::WithResult(effect, ..) => effect
                .outcome_kind()
                .and_then(|_| effect.semantics().added_modifier_target()),
            Self::Modifier(target, _) => Some(target),
            _ => None,
        }
    }

    /// 返回可按本轮就绪顺序合并的拉条目标。选区内须为唯一效果且指向当前接收者。
    pub(crate) fn batch_advance_target(self) -> Option<Target> {
        match self {
            Self::Advance(target) => Some(target),
            _ => None,
        }
    }

    /// 施放对象推断与实际队友检查共用这组支援目标。
    pub(crate) fn support_target(self) -> Option<Target> {
        match self {
            Self::WithResult(effect, ..) => effect
                .outcome_kind()
                .and_then(|_| effect.semantics().support_target()),
            Self::Support(target) => Some(target),
            Self::ResourceResult(resource, _) => resource.target(),
            _ => self
                .added_modifier_target()
                .or_else(|| self.batch_advance_target()),
        }
    }

    fn attack_use(self) -> AttackUse {
        match self {
            Self::Direct(target) | Self::Borrowed(target) => AttackUse::Start {
                direct: Some(target),
            },
            Self::ZeroHits
            | Self::Segment(_)
            | Self::SplitAttack
            | Self::PerformerSequence
            | Self::DotAttack(_)
            | Self::Bounce(..)
            | Self::Volley { .. } => AttackUse::Start { direct: None },
            // 同步回调的任务由运行时提供。评分需要当前攻击的命中名单和状态。
            Self::AbilityCallback(_)
            | Self::ScoredEnemy { .. }
            | Self::Additional(_)
            | Self::Contribution(_)
            | Self::ContinueFrame => AttackUse::Continue,
            Self::Instance(_)
            | Self::Linked(_)
            | Self::InstantDot(_)
            | Self::Independent(_)
            | Self::Other
            | Self::Preparation
            | Self::Advance(_)
            | Self::Support(_)
            | Self::Reference(_) => AttackUse::Separate,
            Self::PunchlineGain(_)
            | Self::TurnSelection(_)
            | Self::Modifier(..)
            | Self::ResourceResult(..)
            | Self::Chance(..)
            | Self::Joint(_)
            | Self::Selection { .. }
            | Self::Enemies(..)
            | Self::Conditional(..)
            | Self::NamedTarget(..)
            | Self::Retarget(..)
            | Self::Repeat(..)
            | Self::OptionalSequence(_)
            | Self::WithResult(..)
            | Self::Sequence(_) => AttackUse::Children,
        }
    }

    /// 可预告的直接命中。借用面板时仍能读取声明的落点。
    pub(crate) fn direct_attack_target(self) -> Option<Target> {
        if let Self::WithResult(effect, ..) = self {
            return effect
                .outcome_kind()
                .and_then(|_| effect.semantics().direct_attack_target());
        }
        match self.attack_use() {
            AttackUse::Start { direct } => direct,
            _ => None,
        }
    }

    /// 当前节点能否开启隐式攻击。监听器据此决定是否建立自己的攻击帧。
    pub(crate) fn starts_attack(self) -> bool {
        if let Self::WithResult(effect, ..) = self {
            return effect.outcome_kind().is_some() && effect.semantics().starts_attack();
        }
        matches!(self.attack_use(), AttackUse::Start { .. })
    }

    /// 当前选区是否直接用技能主目标定位。上下文、事件和固定队员中心沿用各自的绑定。
    pub(crate) fn primary_side(self) -> Option<TargetSide> {
        let Self::Selection { selection, .. } = self else {
            return None;
        };
        match (selection.side, selection.area) {
            (side, TargetArea::Primary) => Some(side),
            (TargetSide::Friendly, TargetArea::AbilityBlast) => Some(TargetSide::Friendly),
            (TargetSide::Opposing, TargetArea::Blast | TargetArea::Splash) => {
                Some(TargetSide::Opposing)
            }
            _ => None,
        }
    }

    /// 受控首击提前绑定当前节点确定会读的主目标。攻击只预看第一项，
    /// 条件、概率和借用面板的落点留到实际执行时读取。
    pub(crate) fn uses_primary_now(self) -> bool {
        let current = match self {
            Self::Instance(effects) | Self::Segment(effects) => {
                let Some(first) = effects.first() else {
                    return false;
                };
                first.semantics()
            }
            node => node,
        };
        match current {
            Self::WithResult(effect, ..) => {
                effect.outcome_kind().is_some() && effect.semantics().uses_primary_now()
            }
            Self::Selection { .. } => current.primary_side() == Some(TargetSide::Opposing),
            Self::Bounce(BounceSelection::BoundFirst | BounceSelection::PreferUnhit, _)
            | Self::DotAttack(Target::AbilityTarget)
            | Self::Direct(Target::AbilityTarget) => true,
            _ => false,
        }
    }
}
