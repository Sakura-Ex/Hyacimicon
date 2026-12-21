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
    pub(in crate::model) fn lineup_jade(
        &mut self,
        i: usize,
        input: &crate::model::CharacterBuild,
        _: &crate::model::CharacterRegistration,
        team: &mut crate::model::lineup::Team,
    ) -> Result<(), String> {
        let panel = jade_back_panel(input.stars, input.eidolons)?;
        let target = &mut self.mechanics.currency_wars[i];
        target.front.base = panel.front.base;
        target.back.base = panel.back.base;
        target.base_correction = panel.base_correction;
        target.correction_per_eidolon = panel.correction_per_eidolon;
        let scores = self
            .allies
            .iter()
            .enumerate()
            .filter(|(index, _)| self.mechanics.line_row(*index) == Some(BattleRow::Front))
            .filter_map(|(_, unit)| {
                let score = team.input.scores.get(&unit.id)?;
                Some((
                    unit.id.clone(),
                    JadeTargetScore {
                        max_skill_tag_weight: score.max_skill_tag_weight,
                        damage_carry: score.damage_carry,
                    },
                ))
            })
            .collect();
        self.install_jade(&input.owner, input.stars, None, &scores)
    }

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
        self.assemble_individual(|scene| scene.install_jade(owner, stars, None, scores))
    }

    /// 复现已观察到的收债人选择，仍在开战时施加战技。
    pub fn add_jade_back_with_collector(
        &mut self,
        owner: &str,
        stars: u8,
        collector: &str,
    ) -> Result<(), String> {
        self.assemble_individual(|scene| {
            scene.install_jade(owner, stars, Some(collector), &BTreeMap::new())
        })
    }

    fn install_jade(
        &mut self,
        owner: &str,
        stars: u8,
        collector: Option<&str>,
        scores: &BTreeMap<String, JadeTargetScore>,
    ) -> Result<(), String> {
        let m = &mut self.mechanics;
        let index = self
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or_else(|| format!("missing Jade ally {owner:?}"))?;
        let in_row = |i, row| m.line_row(i) == Some(row);
        let jade = &self.allies[index];
        let energy = jade.max_energy;
        let eidolons = m.currency_wars.get(index).map_or(0, |p| p.eidolons);
        if !in_row(index, BattleRow::Back)
            || !jade.actions.is_empty()
            || !energy.is_finite()
            || energy <= 0.0
            || eidolons > 6
            || m.ultimate_resources.contains_key(owner)
        {
            return Err(format!(
                "incompatible Jade back configuration for {owner:?}"
            ));
        }
        // 这里只校验初始阵容。自动选人留到开战回调，按当时的实际阵位选取。
        let (index_in_roster, _) = self
            .allies
            .iter()
            .enumerate()
            .find(|(i, u)| {
                in_row(*i, BattleRow::Front)
                    && u.initial_hp > 0.0
                    && collector.is_none_or(|id| id == u.id)
            })
            .ok_or("Jade requires a living front character as Debt Collector")?;
        for id in scores.keys() {
            if !self
                .allies
                .iter()
                .enumerate()
                .any(|(i, u)| u.id == *id && in_row(i, BattleRow::Front))
            {
                return Err(format!("invalid Jade front candidate {id:?}"));
            }
        }
        let kit = crate::currency_wars::characters::erudition::jade_back::back(
            owner,
            stars,
            collector.map(|_| index_in_roster),
            energy,
            eidolons,
            scores,
        )?;
        if kit
            .modifiers
            .keys()
            .any(|id| m.modifier_definitions.contains_key(id))
            || m.dynamic_values
                .get(owner)
                .is_some_and(|vars| kit.variables.keys().any(|key| vars.contains_key(key)))
        {
            return Err(format!("conflicting Jade rules for {owner:?}"));
        }
        // 显式站位优先。保留调用方已组装的强度和修正，避免覆盖装备与手算面板。
        if let Some(panel) = m.currency_wars.get_mut(index) {
            panel.row = BattleRow::Back;
        }
        m.automatic_allies.insert(owner.into());
        m.dynamic_values
            .entry(owner.into())
            .or_default()
            .extend(kit.variables);
        m.modifier_definitions.extend(kit.modifiers);
        m.triggers.extend(kit.triggers);
        self.allies[index].actions.extend(kit.actions);
        Ok(())
    }
}
