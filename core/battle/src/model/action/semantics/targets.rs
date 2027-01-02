//! 建场时沿效果树追踪主目标、选区和施放范围。只读取声明，随机落点与实际命中数留给执行器。
use super::{
    Effect, EffectSemantics as Node, EnemyTargetSelection, Expression, Target, TargetArea,
    TargetSelection, TargetSide,
};
use crate::model::{Action, Resource, TargetPattern};

/// 按施放时的要求从宽到严排列。同一路径取较严者，普通条件分支取共同要求。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Primary {
    #[default]
    None,
    /// 起手可点名或沿用默认值，后面的选敌点再独立检查候选。
    Optional,
    /// 扩散中心、固定弹射起点等需要主目标，但不受单体嘲讽约束。
    Center,
    Tauntable,
}

/// 进入后续效果的两类路径。每类分别保留对起手目标的要求，避免空分支被合并掉。
#[derive(Clone, Copy)]
struct PrimaryPaths {
    original: Option<Primary>,
    reselected: Option<Primary>,
}

impl Default for PrimaryPaths {
    fn default() -> Self {
        Self {
            original: Some(Primary::None),
            reselected: None,
        }
    }
}

impl PrimaryPaths {
    fn require(&mut self, rule: Primary) {
        if let Some(primary) = &mut self.original {
            *primary = rule.max(*primary);
        }
        // 后段使用主目标时仍接受旧脚本的起手点名。
        if let Some(primary) = &mut self.reselected {
            *primary = rule.min(Primary::Optional).max(*primary);
        }
    }

    fn combine(a: Option<Primary>, b: Option<Primary>, preparing: bool) -> Option<Primary> {
        match (a, b) {
            (Some(a), Some(b)) => Some(if preparing { a.max(b) } else { a.min(b) }),
            _ => a.or(b),
        }
    }

    fn merge(&mut self, other: Self, preparing: bool) {
        self.original = Self::combine(self.original, other.original, preparing);
        self.reselected = Self::combine(self.reselected, other.reselected, preparing);
    }

    fn requirement(self, preparing: bool) -> Primary {
        // 初始只有原绑定。重选将全部路径转到新绑定，合并只会增加可达路径。
        Self::combine(self.original, self.reselected, preparing)
            .expect("at least one path reaches the end of the effect list")
    }

    fn optional(&mut self, mut skipped: Self, preparing: bool) {
        // 概率和次数受限的任务保留原来的选招要求，但只有执行路径会替换主目标。
        skipped.require(self.requirement(preparing));
        self.merge(skipped, preparing);
    }

    fn reselect(&mut self, preparing: bool) {
        self.reselected = Some(self.requirement(preparing));
        self.original = None;
    }
}

/// 动作槽缓存的对敌资格。施放时的主目标要求与整招的对敌、群攻分类分别计算。
#[derive(Clone, Copy, Default)]
pub(crate) struct EnemyTargets {
    primary: Primary,
    pub cast: bool,
    pub area: bool,
}

impl EnemyTargets {
    pub(crate) fn accepts_primary(self) -> bool {
        self.primary != Primary::None
    }

    pub(crate) fn requires_primary(self) -> bool {
        self.primary >= Primary::Center
    }

    pub(crate) fn tauntable(self) -> bool {
        self.primary == Primary::Tauntable
    }
}

/// 分支可能缺少声明，也可能给出不同的阵营或范围。合并时保留已有声明，冲突一旦出现就不再消失。
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Declared<T> {
    #[default]
    Empty,
    Known(T),
    Mixed,
}

impl<T: PartialEq> Declared<T> {
    fn merge(&mut self, other: Self) {
        if *self == Self::Empty {
            *self = other;
        } else if other != Self::Empty && *self != other {
            *self = Self::Mixed;
        }
    }
}

/// 动作槽缓存的选人资格与声明范围。对敌伤害、状态和其他对敌效果优先于附带支援。
#[derive(Default)]
pub(crate) struct ActionTargets {
    pub enemy: EnemyTargets,
    paths: PrimaryPaths,
    center: Declared<TargetSide>,
    attack: Declared<TargetPattern>,
    support: Declared<TargetPattern>,
    /// 主目标的支援效果随所在选人窗口确定阵营，声明可以出现在选区之前。
    primary_range: Declared<TargetPattern>,
}

impl Action {
    pub(crate) fn declared_targets(&self) -> ActionTargets {
        let mut result = ActionTargets::analyze(&self.effects);
        if let Some(selection) = self.preselection {
            let node = Node::Selection {
                selection: &selection,
                effects: &[],
                filter: None,
            };
            if let Some(side) = node.primary_side() {
                result.center.merge(Declared::Known(side));
                if side == TargetSide::Opposing {
                    let required = if selection.area == TargetArea::Primary {
                        Primary::Tauntable
                    } else {
                        Primary::Center
                    };
                    result.enemy.primary = result.enemy.primary.max(required);
                }
            }
        }
        result
    }

    /// 声明用友方主目标定位的动作。校验显式配置时还需合并所属单位的选友名单。
    pub(crate) fn targets_friendly_primary(&self) -> bool {
        self.declared_targets().center == Declared::Known(TargetSide::Friendly)
    }
    /// 强制标记只约束施放时绑定的敌方主目标。分段重选由各自的窗口处理。
    pub(crate) fn binds_enemy_at_cast(&self) -> bool {
        if !self.kind.is_active()
            || self.effects.iter().any(|effect| {
                matches!(
                    effect.semantics(),
                    Node::TurnSelection(_) | Node::ScoredEnemy { manual: true, .. }
                )
            })
        {
            return false;
        }
        let targets = self.declared_targets();
        targets.enemy.requires_primary()
            && matches!(
                targets.center,
                Declared::Empty | Declared::Known(TargetSide::Opposing)
            )
    }

    /// 从效果声明推断整招的单体、扩散或群体范围，供技能说明和分类使用。
    ///
    /// 先合并伤害、削韧、施加减益等对敌效果的范围，缺少对敌范围时再看支援效果。
    /// 例如，扩散施加减益并为自身回能时返回扩散。
    /// 查询会遍历条件分支，跳过次数为常量零的重复体。场上人数和实际命中次数均不影响结果。
    /// 对敌效果混合多个范围、弹射、预选齐射或缺少范围时返回 `None`。
    /// 依赖筛选结果的攻击也返回 `None`，例如在 [`Effect::WithFilteredTargets`] 中攻击 [`Target::ContextTarget`]。
    ///
    /// 选区范围见 [`TargetSelection::pattern`]，施放对象见 [`crate::model::SkillAudience`]。
    /// 要确定本次能否点名，请查询 [`crate::engine::BattleSession::legal_primary_targets`]。
    ///
    /// ```
    /// use battle_core::model::{Action, Effect, Target, TargetPattern};
    ///
    /// let mut action = Action::insert_effects("area", vec![
    ///     Effect::FixedDamage { target: Target::AllEnemies },
    ///     Effect::Energy { target: Target::SelfUnit, amount: 5. },
    /// ]);
    /// assert_eq!(action.target_pattern(), Some(TargetPattern::All));
    ///
    /// action.effects.push(Effect::FixedDamage { target: Target::AbilityTarget });
    /// assert_eq!(action.target_pattern(), None);
    /// ```
    pub fn target_pattern(&self) -> Option<TargetPattern> {
        let mut summary = self.declared_targets();
        match summary.center {
            Declared::Mixed => return None,
            Declared::Known(TargetSide::Friendly) => summary.support.merge(summary.primary_range),
            Declared::Empty | Declared::Known(TargetSide::Opposing) => {
                summary.attack.merge(summary.primary_range)
            }
        }
        let range = match summary.attack {
            Declared::Empty => summary.support,
            other => other,
        };
        match range {
            Declared::Known(pattern) => Some(pattern),
            Declared::Empty | Declared::Mixed => None,
        }
    }
}

/// 当前 ContextTarget 来自哪一类名单。普通全体敌人独立保留群攻战技资格。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aim {
    Other,
    Primary,
    Opposing,
    AllEnemies,
}

#[derive(Clone, Copy)]
struct Binding {
    aim: Aim,
    range: Declared<TargetPattern>,
}

impl Binding {
    const UNBOUND: Self = Self {
        aim: Aim::Other,
        range: Declared::Mixed,
    };
    const ALL_ENEMIES: Self = Self {
        aim: Aim::AllEnemies,
        range: Declared::Known(TargetPattern::All),
    };
    const OPPONENT: Self = Self {
        aim: Aim::Opposing,
        range: Declared::Known(TargetPattern::Single),
    };

    fn resolve(self, target: Target) -> Self {
        use Target::*;
        match target {
            ContextTarget => self,
            AbilityTarget => Self {
                aim: Aim::Primary,
                ..Self::OPPONENT
            },
            AllEnemies => Self::ALL_ENEMIES,
            EnemyLowestHp | EnemyRandomTaunt | EnemyRandomUniform => Self::OPPONENT,
            AllAllies | TeamAuraRecipients | ParticipantRoster | EnemyAuraRecipients
            | EnemyField => Self {
                aim: Aim::Other,
                range: Declared::Known(TargetPattern::All),
            },
            OwnedMemosprite
            | AbilityTargetMemosprite
            | MemospriteOwner
            | EnemySummoner
            | EventSource
            | EventTarget
            | SkillTrigger
            | SkillAttacker
            | SkillPrimary
            | InsertRequester
            | InsertAttacker
            | InsertPrimary
            | ActionCaster
            | AllyLowestHp
            | DefeatedSelf
            | SelfUnit => Self {
                aim: Aim::Other,
                range: Declared::Known(TargetPattern::Single),
            },
        }
    }

    fn selection(q: &TargetSelection, filtered: bool) -> Self {
        // 覆盖禁选单位的声明仍可面向全体，但不享有普通全体敌人的群攻战技资格。
        let pattern = q.pattern();
        let aim = match (q.side, q.area, pattern) {
            (TargetSide::Friendly, ..) => Aim::Other,
            (_, TargetArea::Primary, _) => Aim::Primary,
            (
                _,
                TargetArea::All
                | TargetArea::AllIncludingPendingDeath {
                    include_unselectable: false,
                },
                Some(TargetPattern::All),
            ) => Aim::AllEnemies,
            _ => Aim::Opposing,
        };
        let range = if filtered {
            Declared::Mixed
        } else {
            pattern.map_or(Declared::Mixed, Declared::Known)
        };
        Self { aim, range }
    }
}

impl ActionTargets {
    /// 同一个输入窗口只能绑定一个阵营的中心。未声明阵营时沿用动作的显式名单。
    pub(crate) fn primary_side(&self) -> Result<Option<TargetSide>, &'static str> {
        match self.center {
            Declared::Empty => Ok(None),
            Declared::Known(side) => Ok(Some(side)),
            Declared::Mixed => Err("conflicting primary target sides"),
        }
    }
    /// 只有准备技在输入阶段就需要覆盖全部条件分支的选敌要求。
    pub(crate) fn analyze(effects: &[Effect]) -> Self {
        let preparing = effects
            .first()
            .is_some_and(|e| matches!(e.semantics(), Node::Preparation));
        Self::analyze_scope(effects, Binding::UNBOUND, 0, preparing)
    }

    fn analyze_scope(effects: &[Effect], binding: Binding, depth: u32, preparing: bool) -> Self {
        let mut result = Self::default();
        result.visit(effects, binding, depth, preparing);
        result.enemy.primary = result.paths.requirement(preparing);
        result
    }

    fn require_primary(&mut self, aim: Aim) {
        if aim == Aim::Primary {
            self.paths.require(Primary::Tauntable);
        }
    }

    fn offensive(&mut self, binding: Binding) {
        self.require_primary(binding.aim);
        self.enemy.cast |= binding.aim != Aim::Other;
        self.attack.merge(binding.range);
    }

    /// 目标阵营决定范围的优先级，选人权限和攻击事件仍由具体效果决定。
    fn effect_range(&mut self, binding: Binding) {
        match binding.aim {
            Aim::Other => self.support.merge(binding.range),
            Aim::Primary => self.merge_primary_range(binding.range),
            Aim::Opposing | Aim::AllEnemies => self.attack.merge(binding.range),
        }
    }

    /// 预告只能沿用确定未被替换的主目标。独立选区内的重选在返回时已释放。
    pub(crate) fn may_reselect(&self) -> bool {
        self.paths.reselected.is_some()
    }

    fn merge_center(&mut self, side: Declared<TargetSide>) {
        if self.paths.original.is_some() {
            self.center.merge(side);
        }
        if self.may_reselect()
            && matches!(
                side,
                Declared::Known(TargetSide::Friendly) | Declared::Mixed
            )
        {
            self.center = Declared::Mixed;
        }
    }

    fn merge_primary_range(&mut self, range: Declared<TargetPattern>) {
        if self.paths.original.is_some() {
            self.primary_range.merge(range);
        }
        if self.may_reselect() {
            self.attack.merge(range);
        }
    }

    /// 逐人任务和空名单分支都恢复外层绑定，只有它们对入口的要求与作用范围传给外层。
    fn scoped(&mut self, child: Self) {
        self.paths.require(child.enemy.primary);
        self.merge_ranges(child);
    }

    /// 可能跳过的独立子任务只在准备技中要求预选它独有的主目标。
    fn scoped_optional(&mut self, child: Self, preparing: bool) {
        if preparing {
            self.paths.require(child.enemy.primary);
        }
        self.merge_ranges(child);
    }

    fn merge_ranges(&mut self, child: Self) {
        self.enemy.cast |= child.enemy.cast;
        self.enemy.area |= child.enemy.area;
        self.merge_center(child.center);
        self.attack.merge(child.attack);
        self.support.merge(child.support);
        self.merge_primary_range(child.primary_range);
    }

    fn scoped_alternatives(&mut self, yes: Self, no: Self, preparing: bool) {
        let (a, b) = (yes.enemy.primary, no.enemy.primary);
        self.paths
            .require(if preparing { a.max(b) } else { a.min(b) });
        self.merge_ranges(yes);
        self.merge_ranges(no);
    }

    fn visit(&mut self, effects: &[Effect], context: Binding, depth: u32, preparing: bool) {
        if depth >= Effect::MAX_DEPTH {
            return;
        }
        let visit = |summary: &mut Self, effects: &[Effect], binding| {
            summary.visit(effects, binding, depth + 1, preparing);
        };
        let branch = |effects: &[Effect], binding| {
            Self::analyze_scope(effects, binding, depth + 1, preparing)
        };
        for node in effects.iter().map(Effect::semantics) {
            match node {
                Node::WithResult(effect, each, complete) => {
                    if effect.outcome_kind().is_none() {
                        continue;
                    }
                    self.visit(std::slice::from_ref(effect), context, depth, preparing);
                    if matches!(
                        effect,
                        Effect::ChangeResource {
                            resource: Resource::Punchlines | Resource::SkillPoints { .. },
                            ..
                        }
                    ) {
                        let skipped = self.paths;
                        visit(self, each, context);
                        self.paths.optional(skipped, preparing);
                        visit(self, complete, context);
                        continue;
                    }
                    let direct = effect.semantics();
                    let binding = direct
                        .direct_attack_target()
                        .or_else(|| direct.support_target())
                        .map_or(Binding::UNBOUND, |target| context.resolve(target));
                    self.scoped_optional(branch(each, binding), preparing);
                    visit(self, complete, context);
                }
                Node::Direct(target) | Node::Borrowed(target) | Node::Additional(target) => {
                    let binding = context.resolve(target);
                    self.offensive(binding);
                    self.enemy.area |= binding.aim == Aim::AllEnemies;
                }
                Node::Contribution(target)
                | Node::InstantDot(target)
                | Node::Independent(target)
                | Node::DotAttack(target) => {
                    self.offensive(context.resolve(target));
                }
                Node::SplitAttack => self.offensive(Binding::ALL_ENEMIES),
                Node::Support(target) | Node::Advance(target) => {
                    self.effect_range(context.resolve(target))
                }
                Node::Modifier(target, options) => {
                    let binding = context.resolve(target);
                    self.require_primary(binding.aim);
                    self.enemy.cast |= binding.aim != Aim::Other;
                    self.effect_range(binding);
                    if let Some(options) = options {
                        // 抵抗是失败的子集，只有准备技会在执行前取抵抗分支独有的目标。
                        if !options.on_resisted.is_empty() {
                            self.scoped_optional(branch(&options.on_resisted, binding), preparing);
                        }
                        self.scoped_alternatives(
                            branch(&options.on_success, binding),
                            branch(&options.on_failure, binding),
                            preparing,
                        );
                    }
                }
                Node::Reference(target) | Node::AbilityCallback(target) => {
                    let binding = context.resolve(target);
                    self.require_primary(binding.aim);
                    self.effect_range(binding);
                }
                Node::ResourceResult(Resource::Unit { .. }, effects) => {
                    // 指定实例退场时跳过结算。存活时，回执中的当前目标指向该实例。
                    self.scoped_optional(branch(effects, Binding::UNBOUND), preparing);
                }
                Node::Chance(target, effects)
                | Node::ResourceResult(&Resource::Target { target, .. }, effects) => {
                    let binding = context.resolve(target);
                    if matches!(node, Node::Chance(..)) {
                        self.require_primary(binding.aim);
                    }
                    self.effect_range(binding);
                    // 沿用当前接收者时，重选会保留到同层后续效果。重新选人时逐人恢复。
                    if target == Target::ContextTarget {
                        let skipped = self.paths;
                        visit(self, effects, binding);
                        self.paths.optional(skipped, preparing);
                    } else {
                        self.scoped(branch(effects, binding));
                    }
                }
                Node::Conditional(_, yes, no) => {
                    // 两条路径都从同一绑定出发，分支执行的重选会影响后续同层效果。
                    let before = self.paths;
                    visit(self, yes, context);
                    let taken = std::mem::replace(&mut self.paths, before);
                    visit(self, no, context);
                    self.paths.merge(taken, preparing);
                }
                Node::NamedTarget(yes, no) => {
                    self.scoped_alternatives(
                        branch(yes, Binding::UNBOUND),
                        branch(no, context),
                        preparing,
                    );
                }
                Node::Selection {
                    selection,
                    effects,
                    filter,
                } => {
                    let binding = Binding::selection(selection, filter.is_some());
                    if let Some(side) = node.primary_side() {
                        self.merge_center(Declared::Known(side));
                        if side == TargetSide::Opposing {
                            self.paths.require(Primary::Center);
                            self.require_primary(binding.aim);
                        }
                    }
                    self.effect_range(binding);
                    self.scoped(branch(effects, binding));
                    if let Some((_, empty)) = filter {
                        self.scoped(branch(empty, context));
                    }
                }
                Node::Enemies(selection, effects) => {
                    let binding = match selection {
                        EnemyTargetSelection::All => Binding::ALL_ENEMIES,
                        EnemyTargetSelection::RandomUniform => Binding::OPPONENT,
                    };
                    self.scoped(branch(effects, binding));
                }
                Node::ScoredEnemy { manual, effects } => {
                    if manual && depth == 0 && !preparing {
                        self.require_primary(Aim::Primary);
                    }
                    self.scoped(branch(effects, Binding::OPPONENT));
                }
                Node::Bounce(_, effects) => {
                    if node.uses_primary_now() {
                        self.paths.require(Primary::Center);
                    }
                    self.attack = Declared::Mixed;
                    self.scoped(branch(effects, Binding::OPPONENT));
                }
                Node::Volley {
                    count,
                    opening,
                    effects,
                } => {
                    visit(self, opening, context);
                    if !matches!(count, Expression::Constant { value: 0. }) {
                        self.attack = Declared::Mixed;
                        self.scoped(branch(effects, Binding::OPPONENT));
                    }
                }
                Node::Retarget(effects, empty) => {
                    self.scoped(branch(effects, Binding::UNBOUND));
                    self.scoped(branch(empty, context));
                }
                Node::TurnSelection(Some(effects)) => {
                    self.scoped(branch(effects, Binding::UNBOUND))
                }
                Node::TurnSelection(None) => self.paths.reselect(preparing),
                Node::Repeat(rule, _) if rule.skips_body() => {}
                Node::Repeat(super::RepeatRule::Count(Expression::Constant { value }), effects) => {
                    let mut body = Self {
                        paths: self.paths,
                        ..Self::default()
                    };
                    visit(&mut body, effects, context);
                    let exit = body.paths;
                    // 每轮返回后，入口只可能多出重选过的敌方中心。合并两种入口检查
                    // 阵营与范围，再把实际出口交给后续效果，嵌套循环也只遍历一次。
                    if *value >= 2. {
                        self.paths.merge(exit, preparing);
                    }
                    self.merge_ranges(body);
                    self.paths = exit;
                }
                Node::Repeat(_, effects) | Node::OptionalSequence(effects) => {
                    let skipped = self.paths;
                    visit(self, effects, context);
                    self.paths.optional(skipped, preparing);
                }
                Node::Instance(effects)
                | Node::Segment(effects)
                | Node::Joint(effects)
                | Node::PunchlineGain(Some(effects))
                | Node::Linked(effects)
                | Node::ResourceResult(
                    Resource::SkillPoints { .. } | Resource::Punchlines,
                    effects,
                )
                | Node::Sequence(effects) => visit(self, effects, context),
                Node::PerformerSequence => self.attack = Declared::Mixed,
                Node::Other
                | Node::Preparation
                | Node::ZeroHits
                | Node::ContinueFrame
                | Node::PunchlineGain(None) => {}
            }
        }
    }
}
