//! 从一个 [`Effect`] 读取选人、攻击边界和子效果。分类只借用声明，保留表达式的求值时点。
//!
//! [`Effect::semantics`] 穷尽匹配所有效果。建场时按子效果的目标绑定分析整招，执行时
//! 只为当前节点绑定目标，攻击开始时沿剩余效果预告。声明检查和攻击收尾还需看到静态零次循环的子效果。
use super::{
    BounceSelection, Effect, EnemyTargetSelection, Expression, ModifierOptions, Target, TargetArea,
    TargetSelection, TargetSide,
};

/// 一个节点对外层动作的作用。内层列表沿用声明顺序，由各查询决定何时进入。
#[derive(Clone, Copy)]
pub(crate) enum EffectSemantics<'a> {
    /// 无需选敌、支援或延续攻击帧的叶节点。
    Other,
    Preparation,
    /// 选队员仅为子列表绑定上下文。重选敌人时没有子列表，后续效果改用新的敌方中心。
    TurnSelection(Option<&'a [Effect]>),
    Support(Target),
    /// 目标来自当前选区时，可以与同批接收者一起登记就绪顺序。
    Advance(Target),
    /// 状态接收者同时参与支援与选敌。带选项时，结果分支绑定到接收者。
    Modifier(Target, Option<&'a ModifierOptions>),
    /// 只要求主目标资格，不把动作归为对敌施放。概率分支沿用该目标。
    Targeted(Target, &'a [Effect]),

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
    /// 组末标记和零段削韧会推迟攻击收尾。
    ContinueFrame,
    /// 独立结算，参与选敌，允许外层攻击先收尾。
    Independent(Target),

    Segment(&'a [Effect]),
    Instance(&'a [Effect]),
    /// 连携和联合攻击各自统计命中。
    SeparateAttack(&'a [Effect]),
    Bounce(BounceSelection, &'a [Effect]),
    Volley {
        count: &'a Expression,
        opening: &'a [Effect],
        effects: &'a [Effect],
    },
    Selection {
        selection: &'a TargetSelection,
        effects: &'a [Effect],
        /// 普通选区为 None。带过滤条件的选区即使没有空集任务，也要延迟到执行时确认名单。
        empty: Option<&'a [Effect]>,
    },
    Enemies(EnemyTargetSelection, &'a [Effect]),
    ScoredEnemy {
        manual: bool,
        effects: &'a [Effect],
    },
    Conditional(&'a [Effect], &'a [Effect]),
    NamedTarget(&'a [Effect], &'a [Effect]),
    /// 重绑当前目标，空集分支仍使用外层目标。
    Retarget(&'a [Effect], &'a [Effect]),
    /// 声明检查和收尾仍需遍历，选敌时可以跳过。
    ZeroRepeat(&'a [Effect]),
    /// 条件允许时在当前绑定下执行，跳过时保留原主目标。
    OptionalSequence(&'a [Effect]),
    Sequence(&'a [Effect]),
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
            Damage { hits: 0, .. }
            | DynamicDamage { hits: 0, .. }
            | DynamicElementalDamage { hits: 0, .. } => S::ZeroHits,
            PerformerSequence => S::PerformerSequence,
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
            AttackFinish | DynamicElementalToughness { hits: 0, .. } => S::ContinueFrame,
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
            | DynamicInstantDot { target, .. }
            | InstantDot { target, .. }
            | ExtendDot { target, .. }
            | Detonate { target, .. }
            | DetonateRandom { target, .. } => S::Independent(*target),

            MakeTargetReady { target }
            | SetActionDistance { target, .. }
            | Advance { target, .. }
            | AdvanceAxes { target, .. }
            | AdvanceWithSummons { target, .. }
            | AdvanceByTurn { target, .. } => S::Advance(*target),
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
            AddAbility { target, .. }
            | RemoveAbility { target, .. }
            | BindNamedTarget { target, .. }
            | RemoveDots { target }
            | SetHiddenWeakness { target, .. }
            | ExitBreakState { target }
            | ResetToughness { target, .. }
            | ResetToughnessBars { target } => S::Targeted(*target, &[]),
            Chance {
                target, effects, ..
            } => S::Targeted(*target, effects),

            AttackInstance { effects } => S::Instance(effects),
            AttackSegment { effects } => S::Segment(effects),
            JointAttack { effects } | LinkedAttackInstance { effects, .. } => {
                S::SeparateAttack(effects)
            }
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
            WithTargets { selection, effects } => S::Selection {
                selection,
                effects,
                empty: None,
            },
            WithFilteredTargets {
                selection,
                effects,
                empty_effects,
                ..
            } => S::Selection {
                selection,
                effects,
                empty: Some(empty_effects),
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
                ..
            } => S::Conditional(then_effects, else_effects),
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
                max_count: Some(Expression::Constant { value: 0. }),
                effects,
                ..
            }
            | Repeat {
                count: Expression::Constant { value: 0. },
                effects,
            } => S::ZeroRepeat(effects),
            Repeat {
                count: Expression::Constant { .. },
                effects,
            }
            | WithDynamicScope { effects, .. }
            | DeferDeathSettlement { effects }
            | AtHitEnd { effects, .. }
            | WithDamageTag { effects, .. }
            | WithAttackTypeAlias { effects, .. } => S::Sequence(effects),
            DynamicChance { effects, .. }
            | Limited { effects, .. }
            | WithAttachedAbility { effects, .. }
            | RepeatWhile { effects, .. }
            | Repeat { effects, .. }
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
            | DeploySingleUseSummon { .. }
            | ResumeSummon
            | DismissSummon
            | ControlSummon { .. }
            | GainPunchlines { .. }
            | GainDynamicPunchlines { .. }
            | SpendPunchlines { .. }
            | ExtraMoment { .. }
            | GiveBanger { .. }
            | RequestElation { .. }
            | ReplayUltimateOrExtraTurn
            | CopyAction
            | GainBanger { .. }
            | BoostMomentSpeed { .. }
            | AdvanceMoment { .. }
            | EmanatorDamage { .. }
            | Linked { .. }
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
            | SetSharedPhaseThreshold { .. }
            | SetSharedPhase { .. }
            | ScheduleEvent { .. }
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
            | RequestExtraSkillFromCopy
            | RequestExtraTurn { .. }
            | RequestExtraTurnOrSave { .. }
            | RequestElationTurn { .. }
            | RequestOrdered { .. }
            | CancelOrdered { .. }
            | RequestAreaSkill { .. }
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

    /// 手动标记后的效果可能补充本次攻击。独立攻击在自己的帧内结算。
    pub(crate) fn can_extend_attack(&self) -> bool {
        fn extends(effect: &Effect, depth: u32) -> bool {
            // 超过执行上限的子树交给执行器报错，避免先派发攻击完成事件。
            if depth >= Effect::MAX_DEPTH {
                return true;
            }
            let node = effect.semantics();
            match node {
                EffectSemantics::Instance(_) | EffectSemantics::SeparateAttack(_) => false,
                EffectSemantics::ContinueFrame
                | EffectSemantics::Contribution(_)
                | EffectSemantics::Additional(_)
                // 评分先读取本次攻击已命中的敌人与状态。
                | EffectSemantics::ScoredEnemy { .. } => true,
                _ => node.starts_attack() || node.children().flatten().any(|child| extends(child, depth + 1)),
            }
        }
        extends(self, 0)
    }
}

impl<'a> EffectSemantics<'a> {
    /// 按声明顺序列出全部非空子列表，包括抵抗、失败和空选区分支。
    pub(crate) fn children(self) -> impl Iterator<Item = &'a [Effect]> {
        let (first, resisted, last): (&[Effect], &[Effect], &[Effect]) = match self {
            Self::Sequence(effects)
            | Self::OptionalSequence(effects)
            | Self::Targeted(_, effects)
            | Self::TurnSelection(Some(effects))
            | Self::Instance(effects)
            | Self::Segment(effects)
            | Self::SeparateAttack(effects)
            | Self::Bounce(_, effects)
            | Self::Enemies(_, effects)
            | Self::ScoredEnemy { effects, .. }
            | Self::ZeroRepeat(effects) => (effects, &[], &[]),
            Self::Conditional(first, last)
            | Self::NamedTarget(first, last)
            | Self::Retarget(first, last)
            | Self::Volley {
                opening: first,
                effects: last,
                ..
            } => (first, &[], last),
            Self::Selection { effects, empty, .. } => (effects, &[], empty.unwrap_or_default()),
            Self::Modifier(_, Some(options)) => (
                &options.on_success,
                &options.on_resisted,
                &options.on_failure,
            ),
            _ => (&[], &[], &[]),
        };
        [first, resisted, last]
            .into_iter()
            .filter(|list| !list.is_empty())
    }

    /// 返回新增状态的接收者。光环与移除状态的目标资格不同。
    pub(crate) fn added_modifier_target(self) -> Option<Target> {
        match self {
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
            Self::Support(target) => Some(target),
            _ => self
                .added_modifier_target()
                .or_else(|| self.batch_advance_target()),
        }
    }

    /// 可预告的直接命中。借用面板时仍能读取声明的落点。
    pub(crate) fn direct_attack_target(self) -> Option<Target> {
        match self {
            Self::Direct(target) | Self::Borrowed(target) => Some(target),
            _ => None,
        }
    }

    /// 逐人执行和空名单分支会恢复入口的主目标。直接沿用上下文的概率分支与外层共用绑定。
    pub(crate) fn scopes_targets(self) -> bool {
        match self {
            Self::Selection { .. }
            | Self::Enemies(..)
            | Self::ScoredEnemy { .. }
            | Self::TurnSelection(Some(_))
            | Self::NamedTarget(..)
            | Self::Retarget(..)
            | Self::Modifier(_, Some(_)) => true,
            Self::Targeted(target, effects) => {
                target != Target::ContextTarget && !effects.is_empty()
            }
            _ => false,
        }
    }

    /// 当前节点能否开启隐式攻击。监听器据此决定是否建立自己的攻击帧。
    pub(crate) fn starts_attack(self) -> bool {
        self.direct_attack_target().is_some()
            || matches!(
                self,
                Self::ZeroHits
                    | Self::Segment(_)
                    | Self::SplitAttack
                    | Self::PerformerSequence
                    | Self::DotAttack(_)
                    | Self::Bounce(..)
                    | Self::Volley { .. }
            )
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
            Self::Selection { .. } => current.primary_side() == Some(TargetSide::Opposing),
            Self::Bounce(BounceSelection::BoundFirst | BounceSelection::PreferUnhit, _)
            | Self::DotAttack(Target::AbilityTarget)
            | Self::Direct(Target::AbilityTarget) => true,
            _ => false,
        }
    }
}
