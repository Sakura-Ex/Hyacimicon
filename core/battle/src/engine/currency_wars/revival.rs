//! 货币战争的独立倒计时单位。与轮次共用一个轴位，复活只消耗自身剩余 AV。
use crate::engine::*;

#[derive(Clone)]
pub(in crate::engine) struct RevivalCountdown {
    axis: usize,
    charged: f64,
}

impl<F: DamageFormula> State<'_, F> {
    /// 在开场效果之前安装。队员各自保存次数，后续敌人和忆灵仅使用自己的显式配置。
    pub(in crate::engine) fn install_revival_countdown(&mut self) -> Result<(), String> {
        let s = self.input;
        if let Some(rule) = &s.mechanics.currency_wars_revival {
            for (i, unit) in self.units.iter_mut().take(s.allies.len()).enumerate() {
                if s.is_participant(i) && unit.spec.revival.is_none() {
                    unit.spec.revival = Some(rule);
                    unit.revivals_left = rule.charges;
                }
            }
        }
        // 兼容逐人配置的旧场景，覆盖补位、换波和稍后召唤的忆灵。
        let paid = s
            .participants()
            .map(|(_, unit)| unit)
            .chain(s.waves.iter().flatten())
            .chain(s.mechanics.memosprites.iter().map(|m| &m.unit))
            .any(|u| {
                u.revival
                    .as_ref()
                    .is_some_and(|r| r.charges > 0 && r.av_penalty != 0.)
            });
        if s.mechanics.currency_wars_revival.is_some() || paid {
            let name = self.axes[COUNTDOWN].id;
            let rules = &s.mechanics;
            if s.allies
                .iter()
                .chain(s.waves.iter().flatten())
                .any(|u| u.id == name)
                || rules.memosprites.iter().any(|m| m.unit.id == name)
                || rules.traditional_summons.iter().any(|m| m.id == name)
                || rules.transformations.values().any(|t| t.entity_id == name)
                || rules.starskiff.as_ref().is_some_and(|a| a.id == name)
                || rules
                    .opening_battle_event
                    .as_ref()
                    .is_some_and(|a| a.id == name)
            {
                return Err(format!("reserved countdown ID: {name}"));
            }
            let id = self
                .independents
                .register(IndependentAction::RevivalCountdown(RevivalCountdown {
                    axis: COUNTDOWN,
                    charged: 0.,
                }));
            self.axes[COUNTDOWN].kind = AxisKind::Independent(id);
            self.listeners.register(listeners::Subscription::AfterDeath(
                id,
                |state, id, target, action| state.revive_from_countdown(id, target, action),
            ));
        }
        Ok(())
    }

    pub(in crate::engine) fn revival_penalty(&self) -> f64 {
        if let AxisKind::Independent(id) = self.axes[COUNTDOWN].kind {
            if let IndependentAction::RevivalCountdown(clock) = self.independents.get(id) {
                return clock.charged;
            }
        }
        0.
    }

    /// 在保命、转阶段和死亡监听之后响应本次无法战斗。
    ///
    /// 返回真表示独立单位已经恢复生命并完成扣款，调用方随后统一派发复活事件。
    /// 免罚个人复活交回普通恢复流程。扣款直接改变轮次轴距离，允许暂停期间归零。
    pub(in crate::engine) fn revive_from_countdown(
        &mut self,
        id: IndependentId,
        target: usize,
        action: &str,
    ) -> Result<bool, String> {
        let Some(rule) = self.units[target].spec.revival else {
            return Ok(false);
        };
        let amount = rule.av_penalty;
        if amount == 0. {
            return Ok(false);
        }
        if !amount.is_finite() || amount < 0. {
            return Err("revival AV penalty must be finite and non-negative".into());
        }
        self.restore_reviving_unit(target, action)?;
        let IndependentAction::RevivalCountdown(clock) = self.independents.get_mut(id) else {
            unreachable!("revival listener")
        };
        let remaining = &mut self.axes[clock.axis].remaining;
        let applied = amount.min(*remaining);
        clock.charged = finite(clock.charged + applied, "cumulative revival AV penalty")?;
        *remaining -= applied;
        trace!(
            self,
            "revival_av_penalty",
            target,
            Some(target),
            Some(action),
            Some(applied),
            None
        );
        Ok(true)
    }
}
