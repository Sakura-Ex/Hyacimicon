//! 每段独立判断转化资格。普通来源逐段结算，攻击组来源保留到本组结束。
use super::*;
use crate::engine::state::{AttackBoundary, GroupSuperBreak};

/// 削韧段开始时的转化来源和攻击侧乘区。目标防御、易伤和破韧状态逐笔读取。
pub(super) struct SuperBreakSnapshot {
    /// 本段属性、基础伤害和动态加成读取前的击破特攻。
    part: BreakPart,
    /// 本段开始时玩法提供的击破伤害乘数。
    factor: f64,
    /// 技能自身的转化倍率，先于状态提供的倍率结算。
    skill: Option<f64>,
    /// 保留逐段和按组结算的倍率，同一实例的层数合并计算。
    grants: crate::modifiers::SuperBreakGrants,
    /// 资格在段开始时固定，回调通过后才写入攻击组。
    grouped: bool,
    personal: bool,
}

// 面板影响逐击无视防御，但不是攻击组的分组键。
fn accumulate(parts: &mut Vec<BreakPart>, mut next: BreakPart) -> Result<(), String> {
    if next.base == 0. {
        return Ok(());
    }
    if let Some(part) = parts
        .iter_mut()
        .find(|part| part.base_break_effect == next.base_break_effect)
    {
        part.base = finite(part.base + next.base, "group super break")?;
    } else {
        next.base = finite(next.base, "group super break")?;
        parts.push(next);
    }
    Ok(())
}

impl<F: DamageFormula> State<'_, F> {
    /// 先固定本段转化资格和倍率，避免击破回调新增或移除的状态倒改本段。
    pub(super) fn super_break_snapshot(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        reduction: f64,
        values: &mut BreakValues,
        super_break: Option<f64>,
        broken: bool,
    ) -> Result<Option<SuperBreakSnapshot>, String> {
        let modifiers = &self.units[actor].modifiers;
        let early = Property::SuperBreakBeforeBreak;
        if reduction == 0.
            || (!broken
                && modifiers.delta(early)? <= 0.
                && self.units[victim].modifiers.delta(early)? <= 0.)
        {
            return Ok(None);
        }
        let grants = modifiers.super_break_grants(broken)?;
        let super_break = super_break.filter(|&v| v > 0.);
        let personal = self.current_summon.is_none() && (grants.skill > 0. || grants.trace > 0.);
        let grouped = (personal || !grants.team.is_empty())
            && self.attack.is_current(actor, self.event_depth)
            && self.attack.boundary != AttackBoundary::Listener;
        let immediate = super_break.is_some() || !grants.segment.is_empty();
        if !immediate && !grouped {
            return Ok(None);
        }
        let profile = values.profile;
        let multiplier = values
            .conversion
            .read_at(CapturePoint::ToughnessSegment, |panel| {
                self.break_multiplier(panel, profile)
            })?;
        let bonus = self.total(actor, Attribute::SuperBreakBonus)?;
        let base = finite(
            profile.level_multiplier
                * (reduction / profile.stance_unit)
                * multiplier
                * (1. + bonus).max(0.),
            "super break base",
        )?;
        let bonus = modifiers.delta(Property::BreakDamageBonus)?;
        let factor = finite(
            self.formula.snapshot_break_factor(actor, &self.units)? * (1. + bonus).max(0.),
            "super break factor",
        )?;
        Ok(Some(SuperBreakSnapshot {
            part: BreakPart {
                element: values.element,
                base,
                base_break_effect: profile.break_effect,
            },
            factor,
            skill: super_break,
            grants,
            grouped,
            personal,
        }))
    }

    /// 按目标分别结算技能、行迹和队友提供的超击破。复活或转阶段后丢弃之前累计的伤害。
    pub(in crate::engine) fn finish_group_super_breaks(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        for item in std::mem::take(&mut self.attack.group_super_breaks) {
            let victim = item.life.victim;
            for parts in [item.skill, item.trace]
                .into_iter()
                .chain(item.team.into_iter().map(|(_, amount)| amount))
            {
                if !item.life.is_current(self) {
                    break;
                }
                if !parts.is_empty() {
                    self.deal_super_break(actor, victim, action, &parts, 1.)?;
                }
            }
        }
        Ok(())
    }

    /// 先登记攻击组转化，再逐笔结算技能和状态。受击者或主体死亡、复活或转阶段时停止本段剩余转化。
    pub(super) fn apply_super_break(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: EffectOrigin<'_>,
        snapshot: SuperBreakSnapshot,
    ) -> Result<(), String> {
        let life = self.damage_life(victim);
        if snapshot.grouped {
            let element = snapshot.part.element;
            let pending = &mut self.attack.group_super_breaks;
            let entry = if let Some(entry) = pending
                .iter_mut()
                .find(|item| item.life == life && item.element == element)
            {
                entry
            } else {
                let index = pending.len();
                pending.push(GroupSuperBreak {
                    life,
                    element,
                    skill: Vec::new(),
                    trace: Vec::new(),
                    team: Vec::new(),
                });
                &mut pending[index]
            };
            let collect = |parts: &mut Vec<BreakPart>, ratio| {
                accumulate(
                    parts,
                    BreakPart {
                        base: snapshot.part.base * snapshot.factor * ratio,
                        ..snapshot.part
                    },
                )
            };
            if snapshot.personal {
                collect(&mut entry.skill, snapshot.grants.skill)?;
                collect(&mut entry.trace, snapshot.grants.trace)?;
            }
            for (source, ratio) in snapshot.grants.team {
                if let Some((_, parts)) = entry.team.iter_mut().find(|(id, _)| *id == source) {
                    collect(parts, ratio)?;
                } else {
                    let mut parts = Vec::new();
                    collect(&mut parts, ratio)?;
                    entry.team.push((source, parts));
                }
            }
        }
        for ratio in snapshot.skill.into_iter().chain(snapshot.grants.segment) {
            if !life.is_current(self) {
                break;
            }
            self.deal_super_break(
                actor,
                victim,
                action,
                &[BreakPart {
                    base: finite(snapshot.part.base * ratio, "super break damage")?,
                    ..snapshot.part
                }],
                snapshot.factor,
            )?;
        }
        Ok(())
    }

    /// 每笔超击破单独读取目标防御和易伤，并在下一笔前完成损血回调。
    fn deal_super_break(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: EffectOrigin<'_>,
        parts: &[BreakPart],
        factor: f64,
    ) -> Result<(), String> {
        if !self.before_damage_roll(actor, victim, action, DamagePreview::Break)? {
            return Ok(());
        }
        // 各面板共用同一目标状态。只在合计后触发扣血、击败与结算回调。
        let mut amount = 0.;
        for part in parts {
            let damage =
                self.break_amount(actor, victim, action, *part, BreakPhase::Super(factor))?;
            amount = finite(amount + damage, "total super break damage")?;
        }
        self.resolve_hit(actor, victim, action, DamageOrigin::SuperBreak, amount)
            .map(drop)
    }
}
