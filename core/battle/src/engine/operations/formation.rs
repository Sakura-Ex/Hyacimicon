//! 选择时冻结名单，效果执行前再次检查存活。
use super::*;

struct Candidate {
    key: f64,
    secondary: bool,
    position: (usize, usize),
    index: usize,
}

impl Candidate {
    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        self.key
            .total_cmp(&other.key)
            .then(self.secondary.cmp(&other.secondary))
            .then(self.position.cmp(&other.position))
            .then(self.index.cmp(&other.index))
    }
}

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
    ) -> Result<Targets, String> {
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
                return Ok(Targets::One(None));
            }
        }
        let anchor = center.and_then(|i| self.units[i].position);
        let single = q.count == Some(1) && q.order != O::Random;
        let mut best = None;
        let mut pool = Vec::new();
        let ally = self.units[actor].ally == (q.side == TargetSide::Friendly);
        for &i in self.field_side(ally) {
            let u = &self.units[i];
            if (q.exclude_self && i == actor) || !u.alive() {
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
            let candidate = Candidate {
                key,
                secondary: matches!(q.area, A::Blast | A::AllyBlast(_)) && center != Some(i),
                position: order,
                index: i,
            };
            if single {
                if best
                    .as_ref()
                    .is_none_or(|current| candidate.compare(current).is_lt())
                {
                    best = Some(candidate);
                }
            } else {
                pool.push(candidate);
            }
        }
        if single {
            return Ok(Targets::One(best.map(|c| c.index)));
        }
        pool.sort_unstable_by(Candidate::compare);
        let count = q.count.map_or(pool.len(), usize::from);
        if q.order != O::Random {
            let ids: Vec<_> = pool.into_iter().take(count).map(|c| c.index).collect();
            return Ok(Targets::Many(ids.into_iter()));
        }
        let mut ids: Vec<_> = pool.into_iter().map(|c| c.index).collect();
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
        Ok(Targets::Many(selected.into_iter()))
    }
}
