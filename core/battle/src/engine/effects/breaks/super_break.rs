//! 每个属性削韧段独立判断，按本段开始时的转化来源顺序结算。
use super::*;

/// 削韧段开始时的转化来源和攻击侧乘区。目标防御、易伤和破韧状态逐笔读取。
pub(super) struct SuperBreakSnapshot {
    /// 本段伤害属性，用来选择抗性及抗性穿透。
    element: Element,
    /// 计入等级、削韧量、击破特攻及超击破增伤后的基础伤害。
    base: f64,
    /// 本段开始时玩法提供的击破伤害乘数。
    factor: f64,
    /// 技能自身的转化倍率，先于状态提供的倍率结算。
    skill: Option<f64>,
    /// 按状态实例顺序保留独立倍率，同一实例的层数合并计算。
    grants: Vec<f64>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 先固定本段转化资格和倍率，避免击破回调新增或移除的状态倒改本段。
    pub(super) fn super_break_snapshot(
        &mut self,
        actor: usize,
        victim: usize,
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
        if super_break.is_none() && grants.is_empty() {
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
        let factor = self.formula.snapshot_break_factor(actor, &self.units)?;
        Ok(Some(SuperBreakSnapshot {
            element,
            base,
            factor,
            skill: super_break,
            grants,
        }))
    }

    /// 按技能、各状态的顺序逐笔结算。目标死亡或复活后停止本段剩余伤害。
    pub(super) fn apply_super_break(
        &mut self,
        actor: usize,
        victim: usize,
        action: &str,
        snapshot: SuperBreakSnapshot,
    ) -> Result<(), String> {
        let lives = self.units[victim].revivals_left;
        for ratio in snapshot.skill.into_iter().chain(snapshot.grants) {
            let unit = &self.units[victim];
            if !unit.alive() || unit.revivals_left != lives {
                break;
            }
            let amount = self.break_amount(
                actor,
                victim,
                action,
                snapshot.element,
                finite(snapshot.base * ratio, "super break damage")?,
                BreakPhase::Super(snapshot.factor),
            )?;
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
            self.settle_hp_loss(victim, context, action, &broken)?;
        }
        Ok(())
    }
}
