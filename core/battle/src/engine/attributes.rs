//! 战斗属性沿当前生效的状态读取。只在匹配的动态贡献上追溯来源。
use super::*;
use crate::expression::Expression;

struct Path<'a> {
    key: (usize, Attribute, Read),
    parent: Option<&'a Path<'a>>,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn total(&self, actor: usize, stat: Attribute) -> Result<f64, String> {
        self.attribute(actor, stat, Read::Total, None)
    }

    pub(super) fn evaluate(&self, owner: usize, value: &Expression) -> Result<f64, String> {
        self.formula(owner, value, None)
    }

    fn formula(
        &self,
        owner: usize,
        value: &Expression,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        value.evaluate_in(
            &|key| self.units[owner].dynamic_values.get(key).copied(),
            &|scope, key| self.dynamic_scopes.get(owner, scope, key),
            &|stat, read| self.attribute(owner, stat, read, path),
            &|| Ok(self.units[owner].spec.stats.max_hp),
        )
    }

    fn attribute(
        &self,
        actor: usize,
        stat: Attribute,
        read: Read,
        parent: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let unit = &self.units[actor];
        let stats = unit.spec.stats;
        let base = match stat {
            Attribute::Attack => stats.attack,
            Attribute::CritRate => stats.crit_rate,
            Attribute::CritDamage => stats.crit_damage,
            Attribute::DamageBonus => stats.damage_bonus,
            Attribute::HealingBonus => stats.healing_bonus,
            Attribute::BreakEffect => 0.0,
        };
        if !unit.modifiers.touches(stat) {
            return Ok(base);
        }
        let key = (actor, stat, read);
        let mut ancestor = parent;
        let mut depth = 0;
        while let Some(step) = ancestor {
            if step.key == key {
                return Err(format!(
                    "cyclic attribute conversion on {} {stat:?}",
                    unit.spec.id
                ));
            }
            depth += 1;
            if depth > 32 {
                return Err("attribute conversion chain exceeds 32 links".into());
            }
            ancestor = step.parent;
        }
        let path = Path { key, parent };
        let mut delta = 0.0;
        for instance in &unit.modifiers.instances {
            let stacks = f64::from(instance.state.stacks);
            for &(property, value) in &instance.values {
                if property.attribute() == Some(stat)
                    && !matches!(property, Property::Snapshot {layer, ..} if !layer.included(read))
                {
                    delta += value * stacks;
                }
            }
            // 只有实时转化不进入施加时的快照列表。
            if instance.values.len() == instance.definition.properties.len() {
                continue;
            }
            for change in &instance.definition.properties {
                if let Property::Conversion { target, layer } = change.property {
                    if stat == target && layer.included(read) {
                        delta += self.formula(instance.source_index, &change.value, Some(&path))?
                            * stacks;
                    }
                }
            }
        }
        finite(base + delta, "modified attribute")
    }
}
