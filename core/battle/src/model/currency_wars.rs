//! 货币战争 S2 角色面板。强度用点数，修正、增幅与概率用小数。
mod affix;
mod aha;
mod ashveil;
mod jade;
mod speed_equipment;

use crate::currency_wars::characters::destruction::blade;
pub use ashveil::*;
pub use jade::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum BattleRow {
    #[default]
    Front,
    Back,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct Strength {
    /// 当前星级的基础强度，100 点对应 1 倍。
    pub base: f64,
    /// 该站位全部强度增幅之和。
    pub bonus: f64,
}

impl Default for Strength {
    fn default() -> Self {
        Self {
            base: 100.0,
            bonus: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct CurrencyWarsPanel {
    pub row: BattleRow,
    pub front: Strength,
    pub back: Strength,
    pub base_correction: f64,
    pub eidolons: u8,
    pub correction_per_eidolon: f64,
    /// 各增幅字段分别累计同一乘区的加成。
    pub damage_bonus: f64,
    pub basic_bonus: f64,
    pub dot_bonus: f64,
    pub break_bonus: f64,
    pub lucky_hit_rate: f64,
    /// 幸运一击的额外伤害比例，1 表示额外 100%。
    pub lucky_hit_damage: f64,
    /// 开战独立倍率，等于 1 加上各来源的独立伤害增幅之和。
    pub independent_multiplier: f64,
    /// 每项对应一个独立减免来源。
    pub reductions: Vec<f64>,
}

impl Default for CurrencyWarsPanel {
    fn default() -> Self {
        Self {
            row: BattleRow::Front,
            front: Strength::default(),
            back: Strength::default(),
            base_correction: 0.0,
            eidolons: 0,
            correction_per_eidolon: 0.0,
            damage_bonus: 0.0,
            basic_bonus: 0.0,
            dot_bonus: 0.0,
            break_bonus: 0.0,
            lucky_hit_rate: 0.05,
            lucky_hit_damage: 1.0,
            independent_multiplier: 1.0,
            reductions: Vec::new(),
        }
    }
}

impl CurrencyWarsPanel {
    /// 按当前星级覆盖指定行的基础强度和两项修正。未指定的行与已有增幅保持原值。
    pub(crate) fn set_base(
        &mut self,
        front: Option<f64>,
        back: Option<f64>,
        base_correction: f64,
        correction_per_eidolon: f64,
    ) {
        if let Some(base) = front {
            self.front.base = base;
        }
        if let Some(base) = back {
            self.back.base = base;
        }
        self.base_correction = base_correction;
        self.correction_per_eidolon = correction_per_eidolon;
    }

    pub fn strength(&self) -> f64 {
        let stat = match self.row {
            BattleRow::Front => self.front,
            BattleRow::Back => self.back,
        };
        stat.base * (1.0 + stat.bonus)
    }

    pub(crate) fn retention(&self) -> f64 {
        self.reductions.iter().map(|r| 1.0 - r).product()
    }

    /// 仅统计本面板提供的减免。战斗快照还计入基础属性和当前生效的状态。
    pub fn damage_reduction(&self) -> f64 {
        1.0 - self.retention()
    }
}

impl super::Scenario {
    /// 独立的前台刃合成双天赋样例。调用方提供面板和常规动作，完整角色通过阵容安装。
    pub fn add_blade_front_talents(&mut self, owner: &str, stars: u8) -> Result<(), String> {
        self.assemble_individual(|scene| {
            scene.install_blade_front_talents(owner, blade::front(owner, stars)?)
        })
    }
}

impl super::CharacterSetup<'_> {
    pub(crate) fn install_blade_front_talents(
        &mut self,
        owner: &str,
        kit: blade::BladeFront,
    ) -> Result<(), String> {
        let index = self
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or_else(|| format!("missing Blade ally {owner:?}"))?;
        let unit = &mut self.allies[index];
        let m = &mut *self.mechanics;
        if m.ally_row(index) != BattleRow::Front
            || m.support_costs.contains_key(owner)
            || m.modifier_definitions.contains_key(&kit.damage_id)
            || m.dynamic_values
                .get(owner)
                .is_some_and(|vars| kit.variables.keys().any(|k| vars.contains_key(k)))
            || unit
                .actions
                .iter()
                .any(|a| kit.actions.iter().any(|new| new.id == a.id))
        {
            return Err(format!(
                "incompatible Blade front talent configuration for {owner:?}"
            ));
        }
        m.support_costs.insert(owner.into(), kit.support);
        m.dynamic_values
            .entry(owner.into())
            .or_default()
            .extend(kit.variables);
        m.modifier_definitions.insert(kit.damage_id, kit.damage);
        unit.actions.extend(kit.actions);
        m.triggers.extend(kit.triggers);
        Ok(())
    }
}
