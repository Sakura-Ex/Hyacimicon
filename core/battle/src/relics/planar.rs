//! 位面饰品的实时属性变化。账号已经提供各套装无条件的常驻属性。

use super::{number, RelicLoadout};
use crate::{
    expression::Expression,
    mechanics::attributes::{Attribute, Layer, Read},
    model::{Scenario, UnitId},
    modifiers::{Property, PropertyChange},
};

/// 正门槛下，属性与门槛的比值截到 0～1 再向下取整，得到未达标的 0 或达标的 1。
/// 运行时按当前总值求值，变速或状态移除后无需另行维护开关。
fn threshold(stat: Attribute, minimum: f64, bonus: f64) -> Expression {
    let ratio = Expression::Divide {
        left: Box::new(Expression::Attribute {
            stat,
            read: Read::Total,
        }),
        right: Box::new(number(minimum)),
    };
    let bounded = Expression::Minimum {
        left: Box::new(number(1.0)),
        right: Box::new(Expression::Maximum {
            left: Box::new(number(0.0)),
            right: Box::new(ratio),
        }),
    };
    Expression::Multiply {
        left: Box::new(Expression::Floor {
            value: Box::new(bounded),
        }),
        right: Box::new(number(bonus)),
    }
}

fn live(target: Attribute, value: Expression) -> PropertyChange {
    PropertyChange {
        property: Property::Conversion {
            target,
            layer: Layer::Basic,
        },
        value,
    }
}

impl RelicLoadout<'_> {
    /// 触发门槛读实时面板，攻击和防御的百分比只乘角色加光锥的白值。
    pub(super) fn planar_properties(
        &self,
        scene: &Scenario,
        owner: UnitId,
        properties: &mut Vec<PropertyChange>,
    ) -> Result<(), String> {
        let base = |value: Option<&f64>, stat: &str| {
            value
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or_else(|| format!("missing or invalid base {stat} for relic wearer {owner}"))
        };
        // 太空封印站
        if self.counts.get("301") == Some(&2) {
            let attack = base(scene.mechanics.base_attack.get(&owner), "attack")?;
            properties.push(live(
                Attribute::Attack,
                threshold(Attribute::Speed, 120.0, 0.12 * attack),
            ));
        }
        // 筑城者的贝洛伯格
        if self.counts.get("304") == Some(&2) {
            let defense = base(scene.mechanics.base_defense.get(&owner), "defense")?;
            properties.push(live(
                Attribute::Defense,
                threshold(Attribute::EffectHit, 0.50, 0.15 * defense),
            ));
        }
        // 盗贼公国塔利亚
        if self.counts.get("307") == Some(&2) {
            properties.push(live(
                Attribute::BreakEffect,
                threshold(Attribute::Speed, 145.0, 0.20),
            ));
        }
        // 苍穹战线格拉默的两档共用一个增伤效果，达到高档时取较高值。
        if self.counts.get("311") == Some(&2) {
            properties.push(live(
                Attribute::DamageBonus,
                Expression::Maximum {
                    left: Box::new(threshold(Attribute::Speed, 135.0, 0.12)),
                    right: Box::new(threshold(Attribute::Speed, 160.0, 0.18)),
                },
            ));
        }
        Ok(())
    }
}
