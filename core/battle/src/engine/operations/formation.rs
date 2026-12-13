//! 选择时冻结名单，效果执行前再次检查存活。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn selectable(&self, actor: usize, i: usize) -> bool {
        let u = &self.units[i];
        u.alive()
            && !u.modifiers.restricted(Permission::Target)
            && match u.position {
                Some(BattlePosition::Beyond) => false,
                Some(BattlePosition::Support) => u.ally == self.units[actor].ally,
                _ => true,
            }
    }

    pub(in crate::engine) fn select_group(
        &mut self,
        actor: usize,
        action: &str,
        q: TargetSelection,
    ) -> Result<Vec<usize>, String> {
        use BattlePosition as P;
        use TargetArea as A;
        use TargetOrder as O;
        q.validate()?;
        if let A::Ally(i) | A::AllyBlast(i) = q.area {
            if !self.units[actor].ally || i >= self.input.allies.len() {
                return Err("selected ally index outside roster".into());
            }
        }
        let center = match q.area {
            A::Neighbors => Some(actor),
            A::AllyBlast(index) => Some(index),
            A::Blast | A::Splash => self.bound_target,
            _ => None,
        };
        if let A::AllyBlast(index) = q.area {
            if !self.selectable(actor, index) {
                return Ok(vec![]);
            }
        }
        let anchor = center.and_then(|i| self.units[i].position);
        let mut pool = Vec::new();
        for &i in &self.field_units {
            let u = &self.units[i];
            if !u.alive()
                || (q.exclude_self && i == actor)
                || (u.ally == self.units[actor].ally) != (q.side == TargetSide::Friendly)
            {
                continue;
            }
            if q.area != A::Beyond && !self.selectable(actor, i) {
                continue;
            }
            let Some(pos) = u.position else {
                continue;
            };
            let selected = match q.area {
                A::All => true,
                A::Ally(index) => u.ally && i == index,
                A::Support => pos == P::Support,
                A::Beyond => pos == P::Beyond,
                A::Row(row) => matches!(pos, P::Line { row: r, .. } if r == row),
                A::Slot { row, slot } => pos == P::Line { row, slot },
                A::AllyBlast(index) if i == index => true,
                A::Blast if center == Some(i) => true,
                A::Blast | A::Splash | A::Neighbors | A::AllyBlast(_) => match (pos, anchor) {
                    (
                        P::Line { row, slot },
                        Some(P::Line {
                            row: other,
                            slot: origin,
                        }),
                    ) => row == other && slot.abs_diff(origin) == 1,
                    _ => false,
                },
            };
            if !selected {
                continue;
            }
            let key = match q.order {
                O::LowestHp => u.hp,
                O::LowestHpRatio => u.hp / u.health.max_hp,
                O::HighestMaxHp => -u.health.max_hp,
                O::HighestAttack => -self.total(i, Attribute::Attack)?,
                O::Fastest => -u
                    .axis
                    .map_or(u.spec.stats.speed, |axis| self.axes[axis].speed),
                O::Formation | O::Random => 0.0,
            };
            let order = match pos {
                P::Line { row, slot } => (usize::from(row == BattleRow::Back), slot),
                P::Support => (2, i),
                P::Beyond => (3, i),
            };
            pool.push((
                key,
                matches!(q.area, A::Blast | A::AllyBlast(_)) && center != Some(i),
                order,
                i,
            ));
        }
        pool.sort_unstable_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.cmp(&b.2))
                .then(a.3.cmp(&b.3))
        });
        let mut ids: Vec<_> = pool.into_iter().map(|(_, _, _, i)| i).collect();
        let count = q.count.map_or(ids.len(), usize::from);
        if q.order != O::Random {
            ids.truncate(count);
            return Ok(ids);
        }
        let mut selected = Vec::new();
        for _ in 0..count {
            if ids.is_empty() {
                break;
            }
            let i = if ids.len() == 1 {
                ids[0]
            } else {
                self.draw_target(actor, action, &ids, rng::TargetDraw::Formation)?
            };
            selected.push(i);
            if !q.repeat {
                ids.retain(|&v| v != i);
            }
        }
        Ok(selected)
    }
}
