//! 每段独立判断转化资格。普通来源逐段结算，攻击组来源保留到本组结束。
use super::*;
use crate::engine::state::{AttackBoundary, GroupSuperBreak, SuperBreakPart};

/// 削韧段开始时的转化来源和攻击侧乘区。目标防御、易伤和破韧状态逐笔读取。
pub(super) struct SuperBreakSnapshot {
    /// 本段伤害属性，用来选择抗性及抗性穿透。
    element: Element,
    /// 计入等级、削韧量、击破特攻及超击破增伤后的基础伤害。
    base: f64,
    /// 命中门槛还会读取此刻的动态加成。
    base_break_effect: f64,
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
fn accumulate(
    parts: &mut Vec<SuperBreakPart>,
    base_break_effect: f64,
    base: f64,
) -> Result<(), String> {
    if base == 0. {
        return Ok(());
    }
    if let Some(part) = parts
        .iter_mut()
        .find(|part| part.base_break_effect == base_break_effect)
    {
        part.base = finite(part.base + base, "group super break")?;
    } else {
        parts.push(SuperBreakPart {
            base: finite(base, "group super break")?,
            base_break_effect,
        });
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
        mode: Reduction,
        broken: bool,
    ) -> Result<Option<SuperBreakSnapshot>, String> {
        let Reduction::Elemental {
            element,
            super_break,
            profile,
            ..
        } = mode
        else {
            return Ok(None);
        };
        let modifiers = &self.units[actor.index()].modifiers;
        let early = Property::SuperBreakBeforeBreak;
        if reduction == 0.
            || (!broken
                && modifiers.delta(early)? <= 0.
                && self.units[victim.index()].modifiers.delta(early)? <= 0.)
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
        let effect = self.break_effect(actor, profile)?;
        let bonus = self.total(actor, Attribute::SuperBreakBonus)?;
        let base = finite(
            profile.level_multiplier
                * (reduction / profile.stance_unit)
                * (1. + effect)
                * (1. + bonus).max(0.),
            "super break base",
        )?;
        let bonus = modifiers.delta(Property::BreakDamageBonus)?;
        let factor = finite(
            self.formula.snapshot_break_factor(actor, &self.units)? * (1. + bonus).max(0.),
            "super break factor",
        )?;
        Ok(Some(SuperBreakSnapshot {
            element,
            base_break_effect: profile.break_effect,
            base,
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        for item in std::mem::take(&mut self.attack.group_super_breaks) {
            let victim = item.victim;
            for parts in [item.skill, item.trace]
                .into_iter()
                .chain(item.team.into_iter().map(|(_, amount)| amount))
            {
                let unit = &self.units[victim.index()];
                if !unit.alive() || unit.revivals_left != item.lives || unit.phase != item.phase {
                    break;
                }
                if !parts.is_empty() {
                    self.deal_super_break(actor, victim, action, item.element, &parts, 1.)?;
                }
            }
        }
        Ok(())
    }

    /// 按技能、各状态的顺序逐笔结算。目标死亡或复活后停止本段剩余伤害。
    pub(super) fn apply_super_break(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        snapshot: SuperBreakSnapshot,
    ) -> Result<(), String> {
        let lives = self.units[victim.index()].revivals_left;
        let phase = self.units[victim.index()].phase;
        if snapshot.grouped {
            let (base, factor, element) = (snapshot.base, snapshot.factor, snapshot.element);
            let lives = self.units[victim.index()].revivals_left;
            let phase = self.units[victim.index()].phase;
            let pending = &mut self.attack.group_super_breaks;
            let entry = if let Some(entry) = pending.iter_mut().find(|item| {
                item.victim == victim
                    && item.lives == lives
                    && item.phase == phase
                    && item.element == element
            }) {
                entry
            } else {
                let index = pending.len();
                pending.push(GroupSuperBreak {
                    victim,
                    lives,
                    phase,
                    element,
                    skill: Vec::new(),
                    trace: Vec::new(),
                    team: Vec::new(),
                });
                &mut pending[index]
            };
            let collect = |parts: &mut Vec<SuperBreakPart>, ratio| {
                accumulate(parts, snapshot.base_break_effect, base * factor * ratio)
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
            let unit = &self.units[victim.index()];
            if !unit.alive() || unit.revivals_left != lives || unit.phase != phase {
                break;
            }
            self.deal_super_break(
                actor,
                victim,
                action,
                snapshot.element,
                &[SuperBreakPart {
                    base: finite(snapshot.base * ratio, "super break damage")?,
                    base_break_effect: snapshot.base_break_effect,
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
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        parts: &[SuperBreakPart],
        factor: f64,
    ) -> Result<(), String> {
        if !self.before_damage_roll(actor, victim, action, None, false)? {
            return Ok(());
        }
        // 各面板共用同一目标状态。只在合计后触发扣血、击败与结算回调。
        let mut amount = 0.;
        for part in parts {
            let damage = self.break_amount(
                actor,
                victim,
                action,
                element,
                part.base,
                BreakPhase::Super(factor),
                part.base_break_effect,
            )?;
            amount = finite(amount + damage, "total super break damage")?;
        }
        let (report, broken) = self.apply_damage(
            HitKind::SuperBreak,
            actor.into(),
            victim,
            action,
            DamageResult::plain(amount),
        )?;
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(victim),
            change: EventResult::Damage(report),
        };
        self.settle_hp_loss(victim, context, action, &broken)
    }
}
