//! 生命池、护盾和损血的写权限。只有扣费重入时，护盾会随费用先于生命提交。

use super::*;
use crate::entries::Entries;
use shield::{Absorption, Layer, ShieldBook};

/// 主体归零时仍保持共享。只有部位单独倒下才停止接收同步，复活时再接回原池。
#[derive(Clone, Copy)]
pub(super) enum HpBinding {
    Independent,
    Shared(UnitId),
    AwaitingRevival(UnitId),
}

impl CombatUnit<'_> {
    pub(in crate::engine) fn hp_owner(&self) -> Option<UnitId> {
        match self.hp_binding {
            HpBinding::Shared(owner) => Some(owner),
            HpBinding::Independent | HpBinding::AwaitingRevival(_) => None,
        }
    }
}

/// 一次命中的预扣。未出现保命付款时，旧盾和生命一起提交。
/// 有付款时先交出已消耗的盾，回调中新授的护盾属于下一次命中。
#[must_use]
pub(in crate::engine) struct Impact {
    victim: UnitId,
    pool: UnitId,
    guard: Option<(state::UnitLife, f64)>,
    floor: Option<f64>,
    team: Option<ShieldBook>,
    personal: Option<ShieldBook>,
    hit: Absorption,
}

impl Impact {
    pub(in crate::engine) fn stage_shields<F: DamageFormula>(
        &mut self,
        write: &mut Writes<'_, '_, F>,
    ) {
        let unit = &mut write.state.units[self.victim];
        if let Some(book) = self.team.take() {
            write.state.team_shields[usize::from(unit.ally)] = book;
        }
        if let Some(book) = self.personal.take() {
            unit.balances.shields = book;
        }
    }

    /// 费用和命中资格已确认。快照随实际扣除返回，后续代偿不会重算原损失。
    fn commit<F: DamageFormula>(
        mut self,
        state: &mut State<'_, F>,
        source: Source,
    ) -> Result<Debit, String> {
        state.write_values(|write| {
            self.stage_shields(write);
            let pool = self.pool;
            let before = write.state.units[pool].hp;
            let (after, loss) = if let Some(floor) = self.floor {
                let change =
                    ValueChange::debit_to(before, self.hit.remaining, floor, ChangeReason::Damage);
                (change.after, -change.actual)
            } else {
                // 大数减去保底一点可能舍入回原值，直接保存保底生命。
                let after = before.min(1.);
                (after, before - after)
            };
            let zero = write.loss(pool, after, loss)?;
            let occupied = write.occupy(source, self.victim, pool, loss);
            Ok(Debit {
                pool,
                guard: self.guard,
                shields: self.hit,
                loss,
                zero,
                occupied,
            })
        })
    }
}

/// 同段其余分摊和回调使用本次实扣，后续生命变化不改写结果。
pub(in crate::engine) struct Debit {
    pub(in crate::engine) pool: UnitId,
    pub(in crate::engine) guard: Option<(state::UnitLife, f64)>,
    pub(in crate::engine) shields: Absorption,
    pub(in crate::engine) loss: f64,
    pub(in crate::engine) zero: bool,
    pub(in crate::engine) occupied: Option<f64>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 交给当前攻击帧决定是否采集该条生命本组的首次盾层快照。
    pub(in crate::engine) fn begin_group_response(&mut self, life: state::UnitLife) -> bool {
        let unit = &self.units[life.id()];
        let team = &self.team_shields[usize::from(unit.ally)];
        self.attack
            .begin_group_response(life, unit.shields.keyed_layers().chain(team.keyed_layers()))
    }

    pub(in crate::engine) fn team_shields(&self, ally: bool) -> &ShieldBook {
        &self.team_shields[usize::from(ally)]
    }

    /// 以扣盾后的余量判定致死与代偿，保命回调换命后取消余下的生命扣除。
    pub(in crate::engine) fn debit_impact(
        &mut self,
        charge: &mut combat::Charge<'_>,
        amount: f64,
        action: EffectOrigin<'_>,
    ) -> Result<Option<Debit>, String> {
        let victim = charge.victim();
        let unit = &self.units[victim];
        let copy = |book: &ShieldBook| (amount > 0. && book.total() > 0.).then(|| book.clone());
        let mut team = copy(self.team_shields(unit.ally));
        let mut personal = copy(&unit.shields);
        let hit = Absorption::resolve(amount, team.iter_mut().chain(&mut personal));
        let pool = self.hp_recipient(victim);
        let unit = &self.units[pool];
        let floor = unit
            .modifiers
            .damage_hp_floor(unit.health.max_hp)
            .max(f64::from(charge.nonlethal()))
            .min(unit.hp);
        let lethal = floor == 0. && hit.remaining >= unit.hp && unit.alive();
        let guard = if lethal {
            self.lethal_guard(pool, hit.remaining)
        } else {
            None
        };
        let protected =
            guard.is_some() || (lethal && self.protected_allies.contains(&(pool, None)));
        let mut impact = Impact {
            victim,
            pool,
            team,
            personal,
            hit,
            guard,
            floor: Some(floor),
        };
        let paid = lethal && !protected && self.pay_front_guard(pool, action, &mut impact)?;
        if paid && !charge.recheck(self, action)? {
            return Ok(None);
        }
        if protected || paid {
            impact.floor = None;
        }
        impact.commit(self, charge.actor()).map(Some)
    }

    /// 仅冷却计时。可用次数不参与盾量和面板计算。
    pub(in crate::engine) fn consume_immunity(
        &mut self,
        recipient: UnitId,
        cooldown: (UnitId, u32, u16),
    ) {
        self.units[recipient]
            .balances
            .shields
            .start_cooldown(cooldown);
    }

    /// 退场时与字段解绑、状态链接的注销在同一批内提交。
    pub(super) fn clear_team_shields(&mut self, source: UnitId) {
        let side = usize::from(self.units[source].ally);
        self.team_shields[side].remove_layers(
            |id| id == source || self.units[id].hp_owner() == Some(source),
            None,
        );
    }

    /// 恢复后的实际生命为正才撤销待判死。部位单独复活时接回主体的实时余额。
    pub(in crate::engine) fn commit_recovery(
        &mut self,
        target: UnitId,
        hp: f64,
    ) -> Result<(), String> {
        self.write_values(|write| {
            let unit = &mut write.state.units[target];
            if let HpBinding::AwaitingRevival(owner) = unit.hp_binding {
                unit.balances.hp_binding = HpBinding::Shared(owner);
            }
            let pool = unit.hp_owner().unwrap_or(target);
            if pool == target {
                unit.balances.hp = hp;
            }
            if write.state.units[pool].hp > 0. {
                write.state.clear_pending_death(target);
            }
            write.changed_pool(pool);
            Ok(())
        })
    }
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    /// 生命变化、累计损失和归零资格一起生效。
    fn loss(&mut self, pool: UnitId, after: f64, loss: f64) -> Result<bool, String> {
        let unit = &mut self.state.units[pool];
        unit.balances.hp = after;
        if loss > 0. {
            unit.balances.health.accumulated_hp_loss = finite(
                unit.health.accumulated_hp_loss + loss,
                "accumulated HP loss",
            )?;
        }
        let zero = loss > 0. && after == 0.;
        if zero {
            unit.zero_serial += 1;
        }
        unit.pending_zero |= zero;
        self.changed_pool(pool);
        Ok(zero)
    }

    pub(in crate::engine) fn consume_hp(
        &mut self,
        pool: UnitId,
        change: ValueChange,
    ) -> Result<bool, String> {
        self.loss(pool, change.after, -change.actual)
    }

    pub(in crate::engine) fn reset_loss(&mut self, actor: UnitId) {
        self.state.units[actor].balances.health.accumulated_hp_loss = 0.;
    }

    /// 单独击败的部位随本笔写入解绑。死亡清盾可能重算主体上限，不能把部位提前写活。
    pub(in crate::engine) fn defeat(&mut self, actor: UnitId) {
        let unit = &mut self.state.units[actor];
        unit.balances.hp = 0.;
        if let Some(owner) = unit.hp_owner() {
            unit.balances.hp_binding = if unit.revivals_left > 0 {
                HpBinding::AwaitingRevival(owner)
            } else {
                HpBinding::Independent
            };
        } else {
            self.changed_pool(actor);
        }
    }

    /// 实扣记在生命池主体。直接受击者和主体的排除声明均按场景编号检查。
    fn occupy(&mut self, source: Source, victim: UnitId, pool: UnitId, loss: f64) -> Option<f64> {
        let state = &mut self.state;
        let rule = state.occupation?;
        if loss <= 0.
            || state.units[pool].ally
            || rule.excluded.contains(&state.rule_id(victim))
            || rule.excluded.contains(&state.rule_id(pool))
        {
            return None;
        }
        let actor = source.unit()?;
        let owner = if state.is_participating_character(actor) {
            actor
        } else {
            state.declared_memosprite_owner(actor)?
        };
        if !state.units[owner].alive() && !state.units[owner].pending_zero {
            return None;
        }
        let target = &mut state.units[pool];
        target.balances.occupied_hp =
            (target.occupied_hp + loss / target.health.max_hp * rule.loss_ratio).min(1.);
        target.apply_occupation_cap();
        Some(target.occupied_hp)
    }

    pub(super) fn opening_shield(&mut self, target: UnitId, shield: f64) {
        self.state.units[target].balances.shields.opening = shield;
    }

    pub(in crate::engine) fn grant_shield(
        &mut self,
        recipient: UnitId,
        layer: Layer,
        cap: f64,
        mode: ShieldMode,
    ) -> Result<crate::engine::shield::Grant, String> {
        let actual = self.state.units[recipient]
            .balances
            .shields
            .grant(layer, cap, mode)?;
        finite(
            self.state.shield_total(&self.state.units[recipient]),
            "total shield",
        )?;
        Ok(actual)
    }

    pub(in crate::engine) fn grant_team_shield(
        &mut self,
        actor: UnitId,
        layer: Layer,
    ) -> Result<crate::engine::shield::Grant, String> {
        let ally = self.state.units[actor].ally;
        let actual = self.state.team_shields[usize::from(ally)].grant(
            layer,
            f64::MAX,
            ShieldMode::Replace,
        )?;
        for &id in self.state.field.side(ally) {
            finite(
                self.state.shield_total(&self.state.units[id]),
                "total shield",
            )?;
        }
        Ok(actual)
    }

    pub(in crate::engine) fn clear_shield_layers(
        &mut self,
        recipient: UnitId,
        source: UnitId,
        key: Option<u32>,
    ) {
        self.state.units[recipient]
            .balances
            .shields
            .remove_layers(|id| id == source, key);
    }

    pub(in crate::engine) fn tick_shields(&mut self, actor: UnitId) -> Entries<Layer> {
        self.state.units[actor].balances.shields.tick()
    }

    pub(in crate::engine) fn clear_shields(&mut self, target: UnitId) {
        self.state.units[target].balances.shields = Default::default();
        self.state.clear_team_shields(target);
    }
}

#[cfg(all(test, feature = "diagnostics"))]
impl CombatUnit<'_> {
    /// 为选人及监听测试装载指定的初始生命，跳过事件与死亡流程。
    pub(in crate::engine) fn fixture_hp(&mut self, value: f64) {
        self.balances.hp = value;
    }
}
