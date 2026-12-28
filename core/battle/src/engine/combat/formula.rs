//! 公式读取本次命中、相关单位的状态和随机流，返回扣盾前的伤害。
use crate::engine::*;
use rng::HitRng;
use state::CombatUnit;

#[derive(Clone, Copy)]
pub(in crate::engine) enum HitKind {
    Attack(AttackType),
    Break,
    BreakDot,
    SuperBreak,
}

pub(in crate::engine) struct HitContext<'a> {
    pub source: super::DamageSource,
    pub victim: UnitId,
    pub action: crate::engine::EffectOrigin<'a>,
    pub kind: HitKind,
    pub direct_action: Option<ActionKind>,
    pub input: math::DamageInput,
    pub retention: f64,
    pub factor: f64,
    /// None 表示这次命中没有暴击资格。零暴击率仍保留资格。
    pub crit_rate: Option<f64>,
}

pub(in crate::engine) struct DamageResult {
    pub amount: f64,
    pub critical: bool,
    pub lucky_multiplier: Option<f64>,
    /// 本次命中是否携带灼烧标记，分摊时传给每个接收者。
    pub burn: bool,
    /// 命中前回调结束后固定分类，所有分摊份额沿用。击破伤害没有攻击类别。
    pub attack_type: Option<effects::HitType>,
}

impl DamageResult {
    pub(in crate::engine) fn plain(amount: f64) -> Self {
        Self {
            amount,
            critical: false,
            lucky_multiplier: None,
            burn: false,
            attack_type: None,
        }
    }
}

pub(in crate::engine) trait DamageFormula {
    /// 读取当前转换前面板，保留忆灵继承与临时状态，供战果和选友共用。
    fn strength_panel(
        &self,
        _actor: UnitId,
        _units: &[CombatUnit<'_>],
    ) -> Result<Option<CurrencyWarsPanel>, String> {
        Ok(None)
    }

    /// 读取结算时的有效强度，避免把队友转入的部分再次用于跨场成长。
    fn unconverted_strength(
        &self,
        actor: UnitId,
        units: &[CombatUnit<'_>],
    ) -> Result<Option<f64>, String> {
        self.strength_panel(actor, units)?
            .map(|panel| finite(panel.strength(), "unconverted currency wars strength"))
            .transpose()
    }

    fn register_form(&mut self, _entity: UnitId, _owner: UnitId) -> Result<(), String> {
        Ok(())
    }

    fn register_memosprite(
        &mut self,
        _actor: UnitId,
        _template: usize,
        _owner: UnitId,
        _units: &[CombatUnit<'_>],
        _rules: &[MemospriteInheritance],
    ) -> Result<(), String> {
        Ok(())
    }

    fn retention(&self, _actor: UnitId) -> f64 {
        1.0
    }

    fn snapshot_break_factor(
        &mut self,
        _actor: UnitId,
        _units: &[CombatUnit<'_>],
    ) -> Result<f64, String> {
        Ok(1.)
    }

    fn calculate(
        &mut self,
        hit: &HitContext<'_>,
        rng: &mut HitRng<'_>,
        units: &[CombatUnit<'_>],
    ) -> Result<DamageResult, String>;
}

#[derive(Clone)]
pub(in crate::engine) struct StandardDamage;

impl DamageFormula for StandardDamage {
    fn calculate(
        &mut self,
        hit: &HitContext<'_>,
        rng: &mut HitRng<'_>,
        _units: &[CombatUnit<'_>],
    ) -> Result<DamageResult, String> {
        let critical = match hit.crit_rate {
            Some(rate) => rng.roll_critical(hit.source.actor, hit.action, hit.victim, rate)?,
            None => false,
        };
        let amount = finite(
            math::damage_with_retention(&hit.input, critical, hit.retention)? * hit.factor,
            "mode damage",
        )?;
        Ok(DamageResult {
            critical,
            ..DamageResult::plain(amount)
        })
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn calculate_damage(
        &mut self,
        mut hit: HitContext<'_>,
    ) -> Result<DamageResult, String> {
        // 只把本次暴击率置零，保留货币战争幸运一击的独立判定。
        if hit.crit_rate.is_some()
            && self.units[hit.victim.index()]
                .modifiers
                .restricted(crate::model::Permission::ReceiveCritical)
        {
            hit.crit_rate = Some(0.);
        }
        // 装备增幅取自面板提供者。忆灵沿用主人件数。
        let panel = hit.source.panel;
        let modifiers = &self.units[panel.index()].modifiers;
        if modifiers.tracks_equipment_damage {
            let owner = if self.is_participating_character(panel) {
                self.owner_id(panel)
            } else {
                self.memosprite_owner(panel).unwrap_or(panel)
            };
            if let Some(&count) = self.units[owner.index()]
                .dynamic_values
                .get(&self.builtin_keys.equipment_count)
            {
                let pieces = count.min(3.) as u8;
                if pieces > 0 {
                    hit.factor *=
                        1. + modifiers.delta(Property::EquipmentDamageBonus { pieces })?;
                }
            }
        }
        let mut rng = HitRng {
            criticals: &mut self.criticals,
            lucky_hits: &mut self.lucky_hits,
            #[cfg(feature = "diagnostics")]
            recorded_random: &mut self.recorded_random,
        };
        let result = self.formula.calculate(&hit, &mut rng, &self.units)?;
        #[cfg(feature = "diagnostics")]
        if let Some(multiplier) = result.lucky_multiplier {
            trace!(
                self,
                "lucky_hit",
                hit.source.actor,
                Some(hit.victim),
                Some(hit.action.label()),
                Some(multiplier),
                None
            );
        }
        Ok(result)
    }
}
