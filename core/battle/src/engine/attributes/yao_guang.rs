//! 结界的来源面板沿用当前属性读取路径，分享给自身时也只转化一次。
use super::*;
use crate::characters::elation::yao_guang::FIELD;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn yao_attribute(
        &self,
        actor: usize,
        stat: Attribute,
        parent: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let unit = &self.units[actor];
        if !unit.ally
            || !matches!(
                stat,
                Attribute::Speed | Attribute::CritDamage | Attribute::Elation
            )
        {
            return Ok(0.);
        }
        let Some((owner, kit)) = self.yao_guang() else {
            return Ok(0.);
        };
        let field = self.units[owner]
            .modifiers
            .instances
            .iter()
            .any(|m| m.state.id == FIELD);
        let bonus = |i: usize| {
            let u = &self.units[i];
            let speed = u
                .axis
                .map_or(u.unmodified_speed, |axis| self.axes[axis].speed);
            let base = self
                .input
                .mechanics
                .base_speed
                .get(u.spec.id)
                .copied()
                .unwrap_or(u.spec.stats.speed);
            kit.bonus(
                stat,
                i == owner,
                speed,
                base,
                field,
                self.elation_promoted(owner),
            )
        };
        kit.with_field_share(stat, field, bonus(actor), || {
            // 只读分享前的爻光面板，保留当前转化路径的循环检查。
            let source = self.character_attribute(owner, stat)
                + self.shield_attribute(owner, stat)
                + bonus(owner);
            self.modified_attribute(owner, stat, Read::Total, parent, source)
        })
    }
}
