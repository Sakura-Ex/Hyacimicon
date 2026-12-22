use crate::currency_wars::characters::erudition::jade_back::assembly::install_back;
use crate::model::{BattleRow, CurrencyWarsPanel, Scenario};
use std::collections::BTreeMap;

pub const JADE_BASIC: &str = "jade.basic";
pub const JADE_ULTIMATE: &str = "jade.ultimate";
pub const JADE_FOLLOW_UP: &str = "jade.follow_up";

/// 4.7 Add01_Jade_BPSkillSelect 的两项运行时输入。DamageCarry 使用 AI 标签值，
/// 不直接传入 GridFightRoleAutoWeight 的原始覆盖权重。
#[derive(Clone, Copy, Debug)]
pub struct JadeTargetScore {
    pub max_skill_tag_weight: f64,
    pub damage_carry: f64,
}

/// 按 4.7 图鉴新建基础面板，之后再叠加装备等增幅。生命、速度和能量由 Unit 提供。
pub fn jade_back_panel(stars: u8, eidolons: u8) -> Result<CurrencyWarsPanel, String> {
    if eidolons > 6 {
        return Err("Jade requires 0 to 6 eidolons".into());
    }
    let (front, back) = crate::currency_wars::characters::erudition::jade_back::strength(stars)?;
    let mut panel = CurrencyWarsPanel {
        row: BattleRow::Back,
        eidolons,
        base_correction: 0.75,
        correction_per_eidolon: 0.05,
        ..Default::default()
    };
    panel.front.base = front;
    panel.back.base = back;
    Ok(panel)
}

impl Scenario {
    /// 4.7 翡翠。先组好队伍、站位、量子面板和能量（通常为 70/140）。
    /// 普攻、终结技和追击由本入口提供，翡翠的动作列表应为空。
    pub fn add_jade_back(&mut self, owner: &str, stars: u8) -> Result<(), String> {
        self.add_jade_back_with_scores(owner, stars, &BTreeMap::new())
    }

    /// 按前台角色 ID 提供评分输入。开战和重签均在当前可选、有评分的角色中择优。
    /// 若当前无人有评分，沿用实际阵位顺序。
    pub fn add_jade_back_with_scores(
        &mut self,
        owner: &str,
        stars: u8,
        scores: &BTreeMap<String, JadeTargetScore>,
    ) -> Result<(), String> {
        self.assemble_individual(|scene| install_back(scene, owner, stars, None, scores))
    }

    /// 复现已观察到的收债人选择，仍在开战时施加战技。
    pub fn add_jade_back_with_collector(
        &mut self,
        owner: &str,
        stars: u8,
        collector: &str,
    ) -> Result<(), String> {
        self.assemble_individual(|scene| {
            install_back(scene, owner, stars, Some(collector), &BTreeMap::new())
        })
    }
}
