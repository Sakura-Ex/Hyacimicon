//! 从效果声明或动作槽生成选人计划。登记计划时保留规则，执行时才读取阵列和推进随机流。
use super::*;

use crate::engine::operations::formation::GroupPlan;

/// 单体绑定、按动作选人和选区共用入口。候选所属的阵列由当前动作或待执行的槽决定。
pub(in crate::engine) enum TargetPlan<'q> {
    /// 单个上下文引用。条件可读取已绑定的失效实例，效果另行复查资格。
    Reference(Target, TargetValidity),
    /// 施放、受控首读、分段及出队使用动作自身的选择限制。
    Primary(ActionId, PrimaryBinding),
    /// 即时按生命比例或随机选一人。弹射等独立抽取不受主动选人嘲讽影响。
    Pick(Pick<'q>),
    /// 先固定选区中心，再按条件与顺序选人。
    Group(GroupPlan<'q>),
}

/// 抽取前的候选范围。按入场顺序选人，只有组选择会先按阵位排序。
pub(in crate::engine) enum Pick<'q> {
    Lowest(TargetSide),
    Enemy(rng::TargetDraw),
    Random(rng::TargetDraw),
    FromList(&'q [UnitId], rng::TargetDraw),
}

impl<'q> TargetPlan<'q> {
    pub(in crate::engine) fn effect(
        target: Target,
        validity: TargetValidity,
    ) -> Result<Self, String> {
        use Target::*;
        Ok(match target {
            ParticipantRoster => return Err("participant_roster requires a modifier effect".into()),
            EnemyField => return Err("enemy_field requires a dynamic value write".into()),
            TeamAuraRecipients | EnemyAuraRecipients | DefeatedSelf => {
                return Err("target requires a compatible modifier effect".into());
            }
            AllAllies | AllEnemies => {
                let side = if target == AllAllies {
                    TargetSide::Friendly
                } else {
                    TargetSide::Opposing
                };
                Self::Group(GroupPlan::all(side, validity))
            }
            AllyLowestHp => Self::Pick(Pick::Lowest(TargetSide::Friendly)),
            EnemyLowestHp => Self::Pick(Pick::Lowest(TargetSide::Opposing)),
            EnemyRandomUniform => Self::Pick(Pick::Enemy(rng::TargetDraw::UniformEnemy)),
            EnemyRandomTaunt => Self::Pick(Pick::Enemy(rng::TargetDraw::TauntEnemy)),
            AbilityTarget
            | AbilityTargetMemosprite
            | ContextTarget
            | SelfUnit
            | OwnedMemosprite
            | MemospriteOwner
            | EnemySummoner
            | ActionCaster
            | EventSource
            | EventTarget => Self::Reference(target, validity),
        })
    }

    pub(super) fn random_enemy(draw: rng::TargetDraw) -> Self {
        Self::Pick(Pick::Random(draw))
    }

    pub(in crate::engine) fn draw_from(pool: &'q [UnitId], draw: rng::TargetDraw) -> Self {
        Self::Pick(Pick::FromList(pool, draw))
    }

    /// 首次实际求值才确定主目标。组选择的空集和单体失效都保留空名单。
    pub(in crate::engine) fn select<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(Targets, state::TargetFrame), String> {
        let selected = match self {
            Self::Group(plan) => return state.select_area(actor, action, plan),
            Self::Primary(id, binding) => binding.bind(state, actor, id, action)?,
            Self::Pick(pick) => pick.choose(state, actor, action)?,
            Self::Reference(target, validity) => {
                state.effect_binding(actor, action, target, validity)?
            }
        };
        Ok((
            Targets::from_iter(selected),
            state.target_scope(state.bound_target, 1),
        ))
    }

    pub(in crate::engine) fn first<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<Option<UnitId>, String> {
        Ok(self.select(state, actor, action)?.0.next())
    }
}

impl Pick<'_> {
    pub(super) fn choose<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<Option<UnitId>, String> {
        let query = state.active_targets(actor);
        if matches!(self, Self::Lowest(TargetSide::Opposing) | Self::Enemy(_)) {
            if let Some(source) = query.active_taunt_source() {
                return Ok(Some(source));
            }
        }
        let opponents: Targets;
        let (ids, draw) = match self {
            Self::Lowest(side) => {
                let ally = state.units[actor].ally == (side == TargetSide::Friendly);
                return Ok(state.lowest_hp_among(query.candidates(ally)));
            }
            Self::Enemy(draw) | Self::Random(draw) => {
                opponents = query.opponents().collect();
                (opponents.as_slice(), draw)
            }
            Self::FromList(ids, draw) => (ids, draw),
        };
        if ids.is_empty() {
            return Ok(None);
        }
        state.draw_target(actor, action, ids, draw).map(Some)
    }
}
