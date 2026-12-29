//! 建场时沿效果树追踪主目标、选区和施放范围。只读取声明，随机落点与实际命中数留给执行器。
use super::{
    Effect, EffectSemantics as Node, EnemyTargetSelection, Expression, Target, TargetArea,
    TargetSelection, TargetSide,
};
use crate::model::{Action, TargetPattern};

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
    center: Declared<TargetSide>,
    attack: Declared<TargetPattern>,
    support: Declared<TargetPattern>,
    /// 主目标的支援效果随所在选人窗口确定阵营，声明可以出现在选区之前。
    primary_range: Declared<TargetPattern>,
}

impl Action {
    /// 声明用友方主目标定位的动作。校验显式配置时还需合并所属单位的选友名单。
    pub(crate) fn targets_friendly_primary(&self) -> bool {
        ActionTargets::analyze(&self.effects).center == Declared::Known(TargetSide::Friendly)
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
        let targets = ActionTargets::analyze(&self.effects);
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
        let mut summary = ActionTargets::analyze(&self.effects);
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
        let mut result = Self::default();
        result.visit(effects, Binding::UNBOUND, 0, preparing);
        result
    }

    fn require_primary(&mut self, aim: Aim) {
        if aim == Aim::Primary {
            self.enemy.primary = Primary::Tauntable;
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
            Aim::Primary => self.primary_range.merge(binding.range),
            Aim::Opposing | Aim::AllEnemies => self.attack.merge(binding.range),
        }
    }

    /// 普通攻击仅在所有分支都需要时预先选敌。选友入口在施放时确定，须覆盖任一可能的友方中心。
    fn alternatives(&mut self, yes: Self, no: Self, preparing: bool) {
        let (a, b) = (yes.enemy.primary, no.enemy.primary);
        let branch = if preparing { a.max(b) } else { a.min(b) };
        self.enemy.primary = self.enemy.primary.max(branch);

        self.enemy.cast |= yes.enemy.cast || no.enemy.cast;
        self.enemy.area |= yes.enemy.area || no.enemy.area;
        for branch in [yes, no] {
            self.center.merge(branch.center);
            self.attack.merge(branch.attack);
            self.support.merge(branch.support);
            self.primary_range.merge(branch.primary_range);
        }
    }

    fn visit(&mut self, effects: &[Effect], context: Binding, depth: u32, preparing: bool) {
        if depth >= Effect::MAX_DEPTH {
            return;
        }
        let visit = |summary: &mut Self, effects: &[Effect], binding| {
            summary.visit(effects, binding, depth + 1, preparing);
        };
        let branch = |effects: &[Effect], binding| {
            let mut result = Self::default();
            result.visit(effects, binding, depth + 1, preparing);
            result
        };
        let mut opening = None;
        for node in effects.iter().map(Effect::semantics) {
            match node {
                Node::Direct(target) | Node::Borrowed(target) | Node::Additional(target) => {
                    let binding = context.resolve(target);
                    self.offensive(binding);
                    self.enemy.area |= binding.aim == Aim::AllEnemies;
                }
                Node::Contribution(target)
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
                            self.alternatives(
                                branch(&options.on_resisted, binding),
                                Self::default(),
                                preparing,
                            );
                        }
                        self.alternatives(
                            branch(&options.on_success, binding),
                            branch(&options.on_failure, binding),
                            preparing,
                        );
                    }
                }
                Node::Targeted(target, effects) => {
                    let binding = context.resolve(target);
                    self.require_primary(binding.aim);
                    self.effect_range(binding);
                    visit(self, effects, binding);
                }
                Node::Conditional(yes, no) => {
                    self.alternatives(branch(yes, context), branch(no, context), preparing);
                }
                Node::NamedTarget(yes, no) => {
                    self.alternatives(
                        branch(yes, Binding::UNBOUND),
                        branch(no, context),
                        preparing,
                    );
                }
                Node::Selection {
                    selection,
                    effects,
                    empty,
                } => {
                    let binding = Binding::selection(selection, empty.is_some());
                    if let Some(side) = node.primary_side() {
                        self.center.merge(Declared::Known(side));
                        if side == TargetSide::Opposing {
                            self.enemy.primary = self.enemy.primary.max(Primary::Center);
                            self.require_primary(binding.aim);
                        }
                    }
                    self.effect_range(binding);
                    visit(self, effects, binding);
                    if let Some(empty) = empty {
                        // 空集分支没有重绑，沿用外层目标。
                        visit(self, empty, context);
                    }
                }
                Node::Enemies(selection, effects) => {
                    let binding = match selection {
                        EnemyTargetSelection::All => Binding::ALL_ENEMIES,
                        EnemyTargetSelection::RandomUniform => Binding::OPPONENT,
                    };
                    visit(self, effects, binding);
                }
                Node::ScoredEnemy { manual, effects } => {
                    if manual && depth == 0 && !preparing {
                        self.require_primary(Aim::Primary);
                    }
                    visit(self, effects, Binding::OPPONENT);
                }
                Node::Bounce(_, effects) => {
                    if node.uses_primary_now() {
                        self.enemy.primary = self.enemy.primary.max(Primary::Center);
                    }
                    self.attack = Declared::Mixed;
                    visit(self, effects, Binding::OPPONENT);
                }
                Node::Volley {
                    count,
                    opening,
                    effects,
                } => {
                    visit(self, opening, context);
                    if !matches!(count, Expression::Constant { value: 0. }) {
                        self.attack = Declared::Mixed;
                        visit(self, effects, Binding::OPPONENT);
                    }
                }
                Node::Retarget(effects, empty) => {
                    visit(self, effects, Binding::UNBOUND);
                    visit(self, empty, context);
                }
                Node::TurnSelection(Some(effects)) => visit(self, effects, Binding::UNBOUND),
                Node::TurnSelection(None) => {
                    // 首次重选后，后段只影响整招分类和起手能否接受点名。
                    if opening.is_none() {
                        opening = Some((
                            self.center,
                            std::mem::take(&mut self.primary_range),
                            std::mem::take(&mut self.enemy.primary),
                        ));
                        self.center = Declared::Known(TargetSide::Opposing);
                    }
                }
                Node::Instance(effects)
                | Node::Segment(effects)
                | Node::SeparateAttack(effects)
                | Node::Sequence(effects) => visit(self, effects, context),
                Node::PerformerSequence => self.attack = Declared::Mixed,
                Node::Other
                | Node::Preparation
                | Node::ZeroHits
                | Node::ContinueFrame
                | Node::ZeroRepeat(_) => {}
            }
        }
        if let Some((initial, primary_range, primary)) = opening {
            let later = self.enemy.primary.min(Primary::Optional);
            self.enemy.primary = primary.max(later);
            self.attack.merge(self.primary_range);
            self.primary_range = primary_range;
            if self.center != Declared::Mixed {
                self.center = initial;
            }
        }
    }
}
