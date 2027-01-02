//! 解析一次选区的实例来源、中心和实际覆盖格。单体沿用绑定，扩散按原格定位，
//! 群体按指定侧取候选。排序、限人数和随机抽取在此后执行，不改变覆盖格。
use super::*;
use crate::engine::operations::eligibility::TargetQuery;

/// 预判传入待执行动作类别，施放中的选区使用当前阵列。
pub(in crate::engine) struct GroupPlan<'q> {
    pub(super) selection: TargetSelection,
    pub(super) pending: Option<ActionKind>,
    pub(super) condition: Option<&'q Condition>,
    validity: TargetValidity,
}

impl<'q> GroupPlan<'q> {
    pub(super) fn new(
        selection: TargetSelection,
        pending: Option<ActionKind>,
        condition: Option<&'q Condition>,
    ) -> Self {
        let validity = if selection.area.includes_pending_death() {
            TargetValidity::IncludingPending
        } else {
            TargetValidity::Living
        };
        Self {
            selection,
            pending,
            condition,
            validity,
        }
    }

    /// 直接群攻保留原伤害范围内归零的单位。友方普通群体效果沿用存活名单。
    pub(in crate::engine::operations) fn all(side: TargetSide, validity: TargetValidity) -> Self {
        let mut plan = Self::new(TargetPattern::All.selection(side), None, None);
        if side == TargetSide::Opposing {
            plan.validity = validity;
        }
        plan
    }
}

/// 已定位的选区。选区决定从哪里取人，目标帧记录子效果读取的中心和原格。
pub(super) struct Area {
    pub(super) frame: state::TargetFrame,
    coverage: Coverage,
}

enum Coverage {
    /// 友方扩散失去合法中心时保留原帧，不再展开邻位。
    Empty,
    /// 单体在展开时就完成资格检查，缺失的绑定产生空名单。
    Single(Option<UnitId>),
    /// 以冻结的原格为中心。邻位资格与主动选择中心的资格相互独立。
    Blast {
        include_center: bool,
    },
    All {
        include_unselectable: bool,
    },
    AttackList,
    InsertList,
    SkillList,
    Participants,
    Row {
        row: BattleRow,
        roster: bool,
        include_unselectable: bool,
    },
    Slot(BattlePosition),
    Support,
    Beyond,
}

impl Area {
    pub(super) fn is_secondary(&self, id: UnitId) -> bool {
        matches!(
            self.coverage,
            Coverage::InsertList
                | Coverage::SkillList
                | Coverage::Blast {
                    include_center: true
                }
        ) && self.frame.primary != Some(id)
    }

    pub(super) fn is_slot(&self) -> bool {
        matches!(self.coverage, Coverage::Slot(_))
    }

    fn contains<F: DamageFormula>(
        &self,
        query: &TargetQuery<'_, '_, F>,
        id: UnitId,
        pos: BattlePosition,
        validity: TargetValidity,
    ) -> bool {
        use BattlePosition as P;
        let state = query.state;
        let unit = &state.units[id];
        let friendly = unit.ally == state.units[query.actor].ally;
        let included = match self.coverage {
            Coverage::Empty => return false,
            Coverage::Single(_) => return true,
            Coverage::Blast { include_center } => {
                return ((include_center && self.frame.primary == Some(id))
                    || adjacent(pos, self.frame.anchor))
                    && query.attack_target(id);
            }
            Coverage::All {
                include_unselectable: true,
            } => {
                return validity.accepts(state, id)
                    && pos != P::Beyond
                    && (pos != P::Support || friendly);
            }
            Coverage::All {
                include_unselectable: false,
            } => true,
            Coverage::AttackList => !friendly,
            Coverage::InsertList | Coverage::SkillList => true,
            Coverage::Participants => state.is_participating_character(id),
            Coverage::Row {
                row,
                roster,
                include_unselectable,
            } => {
                let on_row = unit.on_row(row) && (!roster || state.is_participating_character(id));
                if include_unselectable {
                    return on_row && unit.alive();
                }
                on_row
            }
            Coverage::Slot(position) => pos == position,
            Coverage::Support => pos == P::Support,
            Coverage::Beyond => return unit.alive() && pos == P::Beyond,
        };
        included && validity.accepts(state, id) && query.allowed(id)
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 预判和执行共用中心解析。只有显式指定上下文中心时，才沿用外层命中位置。
    pub(super) fn resolve_area(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        plan: &GroupPlan<'_>,
    ) -> Result<Area, String> {
        use Coverage as C;
        use TargetArea as A;
        let area = plan.selection.area;
        if let A::Ally(i) | A::AllyIncludingUnselectable(i) | A::AllyBlast(i) = area {
            if !self.units[actor].ally || i.index() >= self.input.allies.len() {
                return Err("selected ally index outside roster".into());
            }
        }
        let query = self.target_query(actor, plan.pending);
        let opposing = |&i: &UnitId| self.units[i].ally != self.units[actor].ally;
        let mut frame = self.target_scope(self.bound_target(), 1);
        let coverage = match area {
            A::Primary => {
                let primary = self
                    .effect_primary(actor, action, TargetValidity::Impact)
                    .filter(|i| opposing(i) == (plan.selection.side == TargetSide::Opposing));
                frame = self.target_scope(primary, 1);
                frame.from_primary = true;
                C::Single(primary)
            }
            A::Ally(i) | A::AllyIncludingUnselectable(i) => {
                let unit = &self.units[i];
                let eligible = if area == A::Ally(i) {
                    query.selectable(i)
                } else {
                    unit.alive() && unit.position != Some(BattlePosition::Beyond)
                };
                C::Single((unit.ally && eligible).then_some(i))
            }
            A::Blast | A::Splash => {
                frame = self.target_scope(self.bound_target().filter(opposing), 1);
                frame.from_primary = true;
                C::Blast {
                    include_center: area == A::Blast,
                }
            }
            A::ContextBlast | A::ContextSplash => {
                let center = self
                    .target_context()
                    .target
                    .filter(opposing)
                    .ok_or("context blast or splash requires an opposing context target")?;
                frame = self.target_scope(Some(center), 1);
                if let Some(outer) = self.target_context().frame {
                    if let Some(bounce) = outer.bounce.filter(|b| b.landing == center) {
                        frame.anchor = bounce.anchor;
                    } else if outer.primary == Some(center) {
                        frame.anchor = outer.anchor;
                    }
                    frame.bounce = outer.bounce;
                    frame.from_primary = outer.from_primary && outer.primary == Some(center);
                }
                C::Blast {
                    include_center: area == A::ContextBlast,
                }
            }
            A::AbilityBlast | A::AllyBlast(_) | A::ContextAllyBlast => {
                let center = match area {
                    A::AbilityBlast => self.bound_target().filter(|i| !opposing(i)),
                    A::AllyBlast(id) => Some(id),
                    _ => Some(
                        self.target_context()
                            .target
                            .filter(|i| !opposing(i))
                            .ok_or("context ally blast requires a friendly context target")?,
                    ),
                };
                frame = self.target_scope(center, 1);
                frame.from_primary = area == A::AbilityBlast;
                if center.is_some_and(|id| query.selectable(id)) {
                    C::Blast {
                        include_center: true,
                    }
                } else {
                    C::Empty
                }
            }
            A::EventSplash | A::Neighbors | A::AbilitySplash => {
                let center = match area {
                    A::EventSplash => self.event.target.filter(opposing),
                    A::Neighbors => Some(actor),
                    _ => self.bound_target().filter(|i| !opposing(i)),
                };
                frame = self.target_scope(center, 1);
                C::Blast {
                    include_center: false,
                }
            }
            A::All => C::All {
                include_unselectable: false,
            },
            A::AllIncludingUnselectable => C::All {
                include_unselectable: true,
            },
            A::AllIncludingPendingDeath {
                include_unselectable,
            } => C::All {
                include_unselectable,
            },
            A::AttackTargets | A::AttackTargetsIncludingPendingDeath => C::AttackList,
            A::SkillTargets => {
                let skill = self.skill_snapshot()?;
                frame = self.target_scope(
                    skill
                        .primary
                        .filter(|life| life.same_life(self))
                        .map(state::UnitLife::id),
                    1,
                );
                frame.anchor = skill.anchor;
                C::SkillList
            }
            A::InsertTargets => {
                frame = self.target_scope(
                    self.cast
                        .insert
                        .as_ref()
                        .ok_or("missing insert targets")?
                        .primary
                        .filter(|life| life.same_life(self))
                        .map(state::UnitLife::id),
                    1,
                );
                C::InsertList
            }
            A::Participants => C::Participants,
            A::Row(row)
            | A::RosterRow(row)
            | A::RowIncludingUnselectable(row)
            | A::RosterRowIncludingUnselectable(row) => C::Row {
                row,
                roster: matches!(area, A::RosterRow(_) | A::RosterRowIncludingUnselectable(_)),
                include_unselectable: matches!(
                    area,
                    A::RowIncludingUnselectable(_) | A::RosterRowIncludingUnselectable(_)
                ),
            },
            A::Slot { row, slot } => C::Slot(BattlePosition::Line { row, slot }),
            A::Support => C::Support,
            A::Beyond => C::Beyond,
        };
        if plan.selection.side == TargetSide::Opposing {
            frame.impact = match coverage {
                C::Single(_) if area == A::Primary => state::ContextImpact::Primary,
                C::Blast { .. }
                | C::InsertList
                | C::SkillList
                | C::Slot(_)
                | C::Participants
                | C::Row {
                    include_unselectable: false,
                    ..
                }
                | C::All {
                    include_unselectable: false,
                } => state::ContextImpact::Enemy,
                _ => state::ContextImpact::Reference,
            };
        }
        frame.include_pending_death = plan.validity == TargetValidity::IncludingPending;
        Ok(Area { frame, coverage })
    }

    /// 保留选区的原始遍历顺序。候选过滤和最终排序分开，筛选条件读取原始序号。
    pub(super) fn area_candidates<'s>(
        &'s self,
        actor: UnitId,
        plan: &GroupPlan<'_>,
        area: &'s Area,
    ) -> Result<impl Iterator<Item = (UnitId, BattlePosition)> + use<'s, 'a, F>, String> {
        let selection = plan.selection;
        let validity = plan.validity;
        let saved = match &area.coverage {
            Coverage::SkillList => Some(self.skill_snapshot()?.targets()),
            Coverage::InsertList => Some(
                self.cast
                    .insert
                    .as_ref()
                    .ok_or("missing insert targets")?
                    .targets
                    .as_ref(),
            ),
            _ => None,
        };
        let indices: &[UnitId] = match &area.coverage {
            Coverage::Single(target) => target.as_slice(),
            Coverage::SkillList | Coverage::InsertList => &[],
            Coverage::AttackList => self
                .finished_attack_recipients(actor)
                .ok_or("attack_targets requires a direct after_attack from self or an ally")?,
            _ => self
                .field
                .side(self.units[actor].ally == (selection.side == TargetSide::Friendly)),
        };
        let query = self.target_query(actor, plan.pending);
        let frozen = saved
            .unwrap_or_default()
            .iter()
            .filter(|life| life.living(self))
            .map(|life| life.id());
        Ok(indices.iter().copied().chain(frozen).filter_map(move |i| {
            let pos = self.units[i].position?;
            (!(selection.exclude_self && i == actor)
                && (saved.is_none()
                    || self.units[i].ally
                        == (self.units[actor].ally == (selection.side == TargetSide::Friendly)))
                && area.contains(&query, i, pos, validity))
            .then_some((i, pos))
        }))
    }
}
